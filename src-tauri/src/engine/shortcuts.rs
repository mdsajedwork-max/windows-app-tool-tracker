//! Tier 2: Start menu shortcuts. Gives apps their executables (for usage matching and icons) and
//! an install folder when the registry has none.

use super::{norm, Engine};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

fn start_menus() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(a) = std::env::var_os("APPDATA") {
        v.push(PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(p) = std::env::var_os("ProgramData") {
        v.push(PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    v
}

fn lnks(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            lnks(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            out.push(p);
        }
    }
}

/// Shortcut path -> target exe, resolved with the shell (runs on its own STA thread).
pub fn resolve_all() -> HashMap<String, String> {
    std::thread::spawn(|| {
        let mut out = HashMap::new();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let Ok(link): windows::core::Result<IShellLinkW> =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            else {
                return out;
            };
            let Ok(file) = link.cast::<IPersistFile>() else {
                return out;
            };
            let mut files = Vec::new();
            for m in start_menus() {
                lnks(&m, &mut files);
            }
            for f in files {
                if file.Load(&HSTRING::from(f.as_os_str()), STGM_READ).is_err() {
                    continue;
                }
                let mut buf = [0u16; 520];
                if link.GetPath(&mut buf, std::ptr::null_mut(), 0).is_ok() {
                    let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
                    let target = String::from_utf16_lossy(&buf[..end]);
                    if target.to_lowercase().ends_with(".exe") {
                        out.insert(f.to_string_lossy().to_lowercase(), target);
                    }
                }
            }
            CoUninitialize();
        }
        out
    })
    .join()
    .unwrap_or_default()
}

/// Attaches shortcut targets to apps: by install folder, else by shortcut name.
pub fn enrich(engine: &Engine) {
    let map = resolve_all();
    let apps: Vec<(String, String, Option<String>)> = engine
        .apps
        .lock()
        .unwrap()
        .values()
        .map(|a| {
            (
                a.id.clone(),
                norm(&a.name),
                a.install_dir.as_ref().map(|d| d.to_lowercase()),
            )
        })
        .collect();
    for (lnk, target) in &map {
        let t = target.to_lowercase();
        if t.contains(r"\windows\") {
            continue;
        }
        let by_dir = apps
            .iter()
            .filter_map(|(id, _, d)| {
                d.as_ref()
                    .filter(|d| !d.is_empty() && t.starts_with(&format!("{d}\\")))
                    .map(|d| (id, d.len()))
            })
            .max_by_key(|x| x.1)
            .map(|x| x.0.clone());
        let id = by_dir.or_else(|| {
            let stem = norm(Path::new(lnk).file_stem()?.to_str()?);
            if stem.len() < 3 {
                return None;
            }
            apps.iter()
                .find(|(_, n, d)| d.is_none() && (n == &stem || n.starts_with(&stem)))
                .map(|x| x.0.clone())
        });
        if let Some(id) = id {
            let target = target.clone();
            engine.update(&id, |a| {
                if !a.exes.iter().any(|e| e.eq_ignore_ascii_case(&target)) {
                    a.exes.push(target.clone());
                }
                if a.install_dir.is_none() {
                    a.install_dir = Path::new(&target)
                        .parent()
                        .map(|p| p.to_string_lossy().to_string());
                }
            });
        }
    }
    *engine.shortcuts.lock().unwrap() = map;
}
