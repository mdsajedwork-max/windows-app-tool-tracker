//! Runs an uninstaller and waits for it and every process it starts (a job object tracks them,
//! because many uninstallers copy themselves to temp, start the copy and exit at once).

use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM};
use windows::Win32::System::JobObjects::*;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
};
use winreg::RegKey;

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);

/// The command to run for an uninstall registry key, and whether it runs silently.
pub fn command_for(k: &RegKey) -> Option<(String, bool)> {
    if let Ok(q) = k.get_value::<String, _>("QuietUninstallString") {
        if !q.trim().is_empty() {
            return Some((q, true));
        }
    }
    let u: String = k.get_value("UninstallString").ok()?;
    let msi: u32 = k.get_value("WindowsInstaller").unwrap_or(0);
    if msi == 1 || u.to_lowercase().contains("msiexec") {
        if let Some(code) = guid_in(&u) {
            return Some((format!("MsiExec.exe /X{code} /qn /norestart"), true));
        }
    }
    (!u.trim().is_empty()).then_some((u, false))
}

fn guid_in(s: &str) -> Option<&str> {
    let start = s.find('{')?;
    let end = start + s[start..].find('}')?;
    (end - start == 37).then(|| &s[start..=end])
}

/// Splits a Windows command line into program and the raw rest.
pub fn split_command(cmd: &str) -> (String, String) {
    let cmd = cmd.trim();
    if let Some(rest) = cmd.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return (rest[..end].to_string(), rest[end + 1..].trim().to_string());
        }
    }
    if let Some(i) = cmd.to_lowercase().find(".exe") {
        let end = i + 4;
        return (cmd[..end].to_string(), cmd[end..].trim().to_string());
    }
    match cmd.split_once(' ') {
        Some((p, a)) => (p.to_string(), a.trim().to_string()),
        None => (cmd.to_string(), String::new()),
    }
}

pub struct RunResult {
    pub code: Option<i32>,
    pub timed_out: bool,
}

/// Runs `cmd` and waits until it and all processes it started have exited, or `timeout`.
/// `on_input(true)` is called when one of them shows a visible window, `false` when none does.
/// `cancel` stops waiting early (the uninstaller keeps running).
pub fn run(
    cmd: &str,
    timeout: Duration,
    cancel: &AtomicBool,
    mut on_input: impl FnMut(bool),
) -> std::io::Result<RunResult> {
    let (prog, args) = split_command(cmd);
    unsafe {
        let job = CreateJobObjectW(None, None).map_err(std::io::Error::other)?;
        let mut child = Command::new(&prog).raw_arg(&args).spawn()?;
        // ponytail: process may spawn a child before it is assigned (microseconds); CREATE_SUSPENDED + resume if that ever matters.
        let _ = AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()));
        let start = Instant::now();
        let mut code = None;
        let mut showing = false;
        let result = loop {
            if code.is_none() {
                if let Ok(Some(st)) = child.try_wait() {
                    code = st.code();
                }
            }
            let pids = job_pids(job);
            if code.is_some() && pids.is_empty() {
                break RunResult {
                    code,
                    timed_out: false,
                };
            }
            let vis = has_visible_window(&pids);
            if vis != showing {
                showing = vis;
                on_input(vis);
            }
            if start.elapsed() > timeout || cancel.load(Ordering::Relaxed) {
                break RunResult {
                    code,
                    timed_out: start.elapsed() > timeout,
                };
            }
            std::thread::sleep(Duration::from_millis(400));
        };
        if showing {
            on_input(false);
        }
        let _ = CloseHandle(job);
        Ok(result)
    }
}

unsafe fn job_pids(job: HANDLE) -> Vec<u32> {
    #[repr(C)]
    struct List {
        assigned: u32,
        in_list: u32,
        ids: [usize; 256],
    }
    let mut list = List {
        assigned: 0,
        in_list: 0,
        ids: [0; 256],
    };
    let ok = QueryInformationJobObject(
        Some(job),
        JobObjectBasicProcessIdList,
        &mut list as *mut _ as _,
        std::mem::size_of::<List>() as u32,
        None,
    );
    if ok.is_err() {
        return vec![];
    }
    list.ids[..list.in_list.min(256) as usize]
        .iter()
        .map(|&p| p as u32)
        .collect()
}

fn has_visible_window(pids: &[u32]) -> bool {
    if pids.is_empty() {
        return false;
    }
    struct Ctx<'a> {
        pids: &'a [u32],
        found: bool,
    }
    unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
        let ctx = &mut *(lp.0 as *mut Ctx);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if ctx.pids.contains(&pid) && IsWindowVisible(hwnd).as_bool() {
            ctx.found = true;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut ctx = Ctx { pids, found: false };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut _ as isize));
    }
    ctx.found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits() {
        assert_eq!(
            split_command(r#""C:\Program Files\X\unins000.exe" /SILENT"#),
            (r"C:\Program Files\X\unins000.exe".into(), "/SILENT".into())
        );
        assert_eq!(
            split_command(r"C:\Program Files\X\uninst.exe /S"),
            (r"C:\Program Files\X\uninst.exe".into(), "/S".into())
        );
        assert_eq!(
            split_command("MsiExec.exe /X{A} /qn"),
            ("MsiExec.exe".into(), "/X{A} /qn".into())
        );
    }

    #[test]
    fn finds_guid() {
        assert_eq!(
            guid_in("MsiExec.exe /I{23170F69-40C1-2702-2408-000001000000}"),
            Some("{23170F69-40C1-2702-2408-000001000000}")
        );
        assert_eq!(guid_in("foo {short}"), None);
    }

    #[test]
    fn waits_for_children() {
        // cmd starts a second cmd that outlives the first; run() must wait for both.
        let cancel = AtomicBool::new(false);
        let t = Instant::now();
        let r = run(
            r#"cmd.exe /c start /b cmd /c ping -n 2 127.0.0.1 >nul"#,
            Duration::from_secs(20),
            &cancel,
            |_| {},
        )
        .unwrap();
        assert!(!r.timed_out);
        assert!(t.elapsed() >= Duration::from_millis(800));
    }
}
