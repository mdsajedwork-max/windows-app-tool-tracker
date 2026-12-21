//! Elevated helper. Started by the app with one UAC prompt:
//!   toolshed-helper.exe <pipe-name> <user-sid> <parent-pid> <profile-dir>
//! Serves a fixed set of requests (common::protocol::Req) on a named pipe only that user can open.
//! Exits after 10 minutes without requests or when the app exits.
#![windows_subsystem = "windows"]

mod mft;
mod ops;
mod usage;

use common::protocol::{read_msg, write_msg, Req, Resp};
use std::collections::HashMap;
use std::fs::File;
use std::os::windows::io::FromRawHandle;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::HSTRING;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::{
    OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE,
};

const IDLE: u64 = 600;

static LAST: AtomicU64 = AtomicU64::new(0);
static CANCELS: OnceLock<Mutex<HashMap<u64, Arc<AtomicBool>>>> = OnceLock::new();

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn cancel_flag(op: u64) -> Arc<AtomicBool> {
    CANCELS
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .entry(op)
        .or_default()
        .clone()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 {
        return;
    }
    let (pipe, sid, parent, profile) = (
        args[1].clone(),
        args[2].clone(),
        args[3].parse::<u32>().unwrap_or(0),
        args[4].clone(),
    );
    if !pipe.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || !sid.starts_with("S-1-") {
        return;
    }
    LAST.store(now(), Ordering::Relaxed);

    // Exit with the app.
    std::thread::spawn(move || unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, parent) {
            WaitForSingleObject(h, INFINITE);
        }
        std::process::exit(0);
    });
    // Exit when idle.
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(20));
        if now().saturating_sub(LAST.load(Ordering::Relaxed)) > IDLE {
            std::process::exit(0);
        }
    });

    let name = HSTRING::from(format!(r"\\.\pipe\{pipe}"));
    // Only this user may connect; medium integrity label so the unelevated app can write to it.
    let sddl = HSTRING::from(format!("D:P(A;;GA;;;{sid})S:(ML;;NW;;;ME)"));
    let mut sd = PSECURITY_DESCRIPTOR::default();
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &sddl,
            SDDL_REVISION_1,
            &mut sd,
            None,
        )
        .is_err()
        {
            return;
        }
    }
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: false.into(),
    };
    let mut first = true;
    loop {
        let flags = if first {
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE
        } else {
            PIPE_ACCESS_DUPLEX
        };
        first = false;
        let h = unsafe {
            CreateNamedPipeW(
                &name,
                flags,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                1 << 16,
                1 << 16,
                0,
                Some(&sa),
            )
        };
        if h.is_invalid() {
            break;
        }
        let connected = unsafe { ConnectNamedPipe(h, None) };
        if connected.is_err()
            && unsafe { windows::Win32::Foundation::GetLastError() }
                != windows::Win32::Foundation::ERROR_PIPE_CONNECTED
        {
            continue;
        }
        let profile = profile.clone();
        let sid = sid.clone();
        let raw = h.0 as isize;
        std::thread::spawn(move || {
            let mut f = unsafe { File::from_raw_handle(raw as _) };
            if let Ok(req) = read_msg::<_, Req>(&mut f) {
                LAST.store(now(), Ordering::Relaxed);
                handle(req, &mut f, &sid, &profile);
                LAST.store(now(), Ordering::Relaxed);
            }
        });
    }
    unsafe {
        let _ = LocalFree(Some(HLOCAL(sd.0)));
    }
}

fn handle(req: Req, f: &mut File, sid: &str, profile: &str) {
    let mut send = |r: Resp| {
        let _ = write_msg(f, &r);
    };
    match req {
        Req::Ping => send(Resp::Ok),
        Req::Cancel { op } => {
            cancel_flag(op).store(true, Ordering::Relaxed);
            send(Resp::Ok)
        }
        Req::ScanVolumes {
            op,
            dirs,
            exclude,
            profile: _,
        } => {
            let cancel = cancel_flag(op);
            // Low CPU and I/O priority so the PC stays responsive during the deep scan.
            unsafe {
                use windows::Win32::System::Threading::{
                    GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
                };
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
            }
            let r = mft::scan_all(
                &dirs,
                &exclude,
                profile,
                &cancel,
                &mut |done, total, phase| {
                    send(Resp::Progress {
                        done,
                        total,
                        phase: phase.to_string(),
                    })
                },
            );
            send(r)
        }
        Req::ReadUsage => send(usage::read(sid)),
        Req::Uninstall { op, hive, key } => {
            let cancel = cancel_flag(op);
            let r = ops::uninstall(&hive, &key, &cancel, &mut |on| {
                send(Resp::NeedsInput { on })
            });
            send(r)
        }
        Req::ChocoUninstall { op, id } => {
            let cancel = cancel_flag(op);
            send(ops::choco_uninstall(&id, &cancel))
        }
        Req::RestorePoint { desc } => send(ops::restore_point(&desc)),
        Req::Recycle { path, profile: _ } => send(ops::recycle(&path, profile)),
    }
}
