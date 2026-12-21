//! Uninstall, restore point and recycle, run elevated.

use common::protocol::Resp;
use common::uninstall;
use std::sync::atomic::AtomicBool;
use windows::Win32::System::Restore::*;
use winreg::enums::*;
use winreg::RegKey;

const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

pub fn uninstall(
    hive: &str,
    key: &str,
    cancel: &AtomicBool,
    on_input: &mut dyn FnMut(bool),
) -> Resp {
    if !common::is_safe_key_name(key) {
        return Resp::Err {
            msg: "bad key".into(),
        };
    }
    let (root, flags) = match hive {
        "HKLM64" => (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_64KEY),
        "HKLM32" => (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_32KEY),
        "HKCU" => (HKEY_CURRENT_USER, KEY_READ),
        _ => {
            return Resp::Err {
                msg: "bad hive".into(),
            }
        }
    };
    let k = match RegKey::predef(root).open_subkey_with_flags(format!(r"{UNINSTALL}\{key}"), flags)
    {
        Ok(k) => k,
        Err(_) => {
            return Resp::Err {
                msg: "not installed".into(),
            }
        }
    };
    let Some((cmd, _silent)) = uninstall::command_for(&k) else {
        return Resp::Err {
            msg: "no uninstall command".into(),
        };
    };
    match uninstall::run(&cmd, uninstall::DEFAULT_TIMEOUT, cancel, |on| on_input(on)) {
        Ok(r) => Resp::Finished {
            code: r.code,
            timed_out: r.timed_out,
        },
        Err(e) => Resp::Err { msg: e.to_string() },
    }
}

pub fn choco_uninstall(id: &str, cancel: &AtomicBool) -> Resp {
    if !common::is_safe_pkg_name(id) {
        return Resp::Err {
            msg: "bad package id".into(),
        };
    }
    match uninstall::run(
        &format!("choco.exe uninstall {id} -y"),
        uninstall::DEFAULT_TIMEOUT,
        cancel,
        |_| {},
    ) {
        Ok(r) => Resp::Finished {
            code: r.code,
            timed_out: r.timed_out,
        },
        Err(e) => Resp::Err { msg: e.to_string() },
    }
}

pub fn restore_point(desc: &str) -> Resp {
    let mut info = RESTOREPOINTINFOW {
        dwEventType: BEGIN_SYSTEM_CHANGE,
        dwRestorePtType: APPLICATION_UNINSTALL,
        llSequenceNumber: 0,
        szDescription: [0; 256],
    };
    for (i, c) in desc.encode_utf16().take(255).enumerate() {
        info.szDescription[i] = c;
    }
    let mut st = STATEMGRSTATUS::default();
    unsafe {
        if !SRSetRestorePointW(&info, &mut st).as_bool() {
            let code = { st.nStatus }.0;
            return Resp::Err {
                msg: format!("System Restore is off or failed (code {code})"),
            };
        }
        info.dwEventType = END_SYSTEM_CHANGE;
        info.llSequenceNumber = st.llSequenceNumber;
        let _ = SRSetRestorePointW(&info, &mut st);
    }
    Resp::Ok
}

/// Moves a leftover folder to the Recycle Bin, only if it is a safe leftover location.
pub fn recycle(path: &str, profile: &str) -> Resp {
    if !common::is_safe_leftover(path, profile) {
        return Resp::Err {
            msg: "not an allowed leftover folder".into(),
        };
    }
    match common::recycle(path) {
        Ok(()) => Resp::Ok,
        Err(msg) => Resp::Err { msg },
    }
}
