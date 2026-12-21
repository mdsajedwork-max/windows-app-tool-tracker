//! Code shared by the app and the elevated helper: pipe protocol, uninstall runner, path safety.

pub mod protocol;
pub mod uninstall;

use std::path::Path;

pub const APP_NAME: &str = "Toolshed";

/// Windows FILETIME (100 ns since 1601) to unix seconds.
pub fn filetime_to_unix(ft: u64) -> i64 {
    (ft / 10_000_000) as i64 - 11_644_473_600
}

/// Current time, unix seconds.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// SID of the user running this process, as a string ("S-1-5-21-...").
pub fn current_user_sid() -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut len = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
        let mut buf = vec![0u8; len as usize];
        let ok = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr() as _), len, &mut len);
        let _ = CloseHandle(token);
        ok.ok()?;
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut s).ok()?;
        let out = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as _)));
        out
    }
}

/// Folders a leftover may live in. Only folders strictly below one of these may be recycled.
pub fn leftover_roots(profile: &str) -> Vec<String> {
    let mut roots = vec![
        r"C:\Program Files".to_string(),
        r"C:\Program Files (x86)".to_string(),
        r"C:\ProgramData".to_string(),
    ];
    if !profile.is_empty() {
        roots.push(format!(r"{profile}\AppData\Local"));
        roots.push(format!(r"{profile}\AppData\Local\Programs"));
        roots.push(format!(r"{profile}\AppData\Roaming"));
    }
    roots
}

/// Folders that must never be removed even if they sit under a leftover root.
const NEVER: &[&str] = &[
    "microsoft",
    "windows",
    "windowsapps",
    "common files",
    "package cache",
    "packages",
    "temp",
    "programs",
    "microsoft.net",
    "windows defender",
    "windows nt",
    "internet explorer",
    "regid.1991-06.com.microsoft",
    "ssh",
    "usoshared",
    "softwaredistribution",
];

/// True when `path` is a folder exactly one level below a leftover root and not a system folder.
pub fn is_safe_leftover(path: &str, profile: &str) -> bool {
    let p = Path::new(path);
    if path.contains("..") || !p.is_absolute() {
        return false;
    }
    let (Some(parent), Some(name)) = (p.parent(), p.file_name()) else {
        return false;
    };
    let name = name.to_string_lossy().to_lowercase();
    if NEVER.contains(&name.as_str()) {
        return false;
    }
    let parent = parent.to_string_lossy().to_lowercase();
    leftover_roots(profile)
        .iter()
        .any(|r| r.to_lowercase() == parent)
}

/// Moves a file or folder to the Recycle Bin. Callers check the path first.
pub fn recycle(path: &str) -> Result<(), String> {
    recycle_all(&[path])
}

/// Moves several files or folders to the Recycle Bin in one shell operation (much faster than
/// one call each). On error some may have moved: callers check which paths still exist.
pub fn recycle_all<S: AsRef<str>>(paths: &[S]) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
        SHFILEOPSTRUCTW,
    };
    if paths.is_empty() {
        return Ok(());
    }
    let mut from: Vec<u16> = Vec::new();
    for p in paths {
        from.extend(p.as_ref().encode_utf16());
        from.push(0);
    }
    from.push(0);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16,
        ..Default::default()
    };
    let r = unsafe { SHFileOperationW(&mut op) };
    if r == 0 && !op.fAnyOperationsAborted.as_bool() {
        Ok(())
    } else {
        Err(format!("could not move to Recycle Bin ({r})"))
    }
}

/// Package names passed to package-manager CLIs: only plain characters, so they cannot inject arguments.
pub fn is_safe_pkg_name(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "@/._+-".contains(c))
}

/// Registry key names passed to the helper: one level, no separators.
pub fn is_safe_key_name(s: &str) -> bool {
    !s.is_empty() && !s.contains('\\') && !s.contains('/') && s.len() < 256
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leftover_safety() {
        let prof = r"C:\Users\me";
        assert!(is_safe_leftover(r"C:\Program Files\7-Zip", prof));
        assert!(is_safe_leftover(r"C:\Users\me\AppData\Roaming\Foo", prof));
        assert!(!is_safe_leftover(r"C:\Program Files", prof));
        assert!(!is_safe_leftover(r"C:\Program Files\Common Files", prof));
        assert!(!is_safe_leftover(r"C:\Program Files\7-Zip\Lang", prof));
        assert!(!is_safe_leftover(r"C:\Windows\System32", prof));
        assert!(!is_safe_leftover(r"C:\Program Files\..\Windows", prof));
        assert!(!is_safe_leftover(
            r"C:\Users\me\AppData\Local\Microsoft",
            prof
        ));
    }

    #[test]
    fn pkg_names() {
        assert!(is_safe_pkg_name("@scope/pkg-1.0"));
        assert!(!is_safe_pkg_name("a & del x"));
        assert!(!is_safe_pkg_name("--global"));
    }
}
