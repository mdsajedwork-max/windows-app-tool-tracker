//! Runtime requirements read from each desktop app's own files: the VC++ runtime (exe imports),
//! .NET (runtimeconfig.json) and WebView2 (bundled loader). Stored in `App.needs` after every scan;
//! `links` maps the keys to installed runtime apps.

use super::{Engine, Source};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path};
use std::time::Instant;

pub(super) fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
pub(super) fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// From the first bytes of a PE file: (machine, import directory RVA, sections as (va, span, raw offset, raw size)).
fn header(h: &[u8]) -> Option<(u16, u32, Vec<(u32, u32, u32, u32)>)> {
    let pe = u32_at(h, 0x3C)? as usize;
    if h.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let machine = u16_at(h, pe + 4)?;
    let nsec = u16_at(h, pe + 6)? as usize;
    let opt = pe + 24;
    let dirs = match u16_at(h, opt)? {
        0x10b => opt + 96,
        0x20b => opt + 112,
        _ => return None,
    };
    let import = u32_at(h, dirs + 8)?;
    let mut secs = Vec::new();
    let table = opt + u16_at(h, pe + 20)? as usize;
    for i in 0..nsec.min(96) {
        let s = table + i * 40;
        let (vsize, va, rsize, raw) = (
            u32_at(h, s + 8)?,
            u32_at(h, s + 12)?,
            u32_at(h, s + 16)?,
            u32_at(h, s + 20)?,
        );
        secs.push((va, vsize.max(rsize), raw, rsize));
    }
    Some((machine, import, secs))
}

/// Imported DLL names (lowercase) from the section holding the import directory.
fn names(sec: &[u8], va: u32, import: u32) -> Vec<String> {
    let mut out = Vec::new();
    let mut d = (import - va) as usize;
    while let Some(name) = u32_at(sec, d + 12) {
        if name == 0 || out.len() > 512 {
            break;
        }
        if let Some(s) = name.checked_sub(va).and_then(|o| sec.get(o as usize..)) {
            let end = s.iter().position(|&c| c == 0).unwrap_or(0);
            out.push(String::from_utf8_lossy(&s[..end]).to_lowercase());
        }
        d += 20;
    }
    out
}

/// (machine, imported DLLs) of a PE file; None for anything unreadable or malformed.
pub fn imports(path: &Path) -> Option<(u16, Vec<String>)> {
    let mut f = File::open(path).ok()?;
    let mut h = vec![0u8; 64 * 1024];
    let n = f.read(&mut h).ok()?;
    h.truncate(n);
    let (machine, import, secs) = header(&h)?;
    if import == 0 {
        return Some((machine, vec![]));
    }
    let &(va, _, raw, rsize) = secs
        .iter()
        .find(|s| import >= s.0 && import < s.0.saturating_add(s.1))?;
    if rsize > 32 << 20 {
        return None;
    }
    let mut sec = vec![0u8; rsize as usize];
    f.seek(SeekFrom::Start(raw as u64)).ok()?;
    f.read_exact(&mut sec).ok()?;
    Some((machine, names(&sec, va, import)))
}

fn arch(machine: u16) -> Option<&'static str> {
    match machine {
        0x8664 => Some("x64"),
        0x14c => Some("x86"),
        0xAA64 => Some("arm64"),
        _ => None,
    }
}

/// `vc-<arch>` when the exe imports the VC++ 2015-2022 runtime and does not ship it beside itself.
fn vc(exe: &Path) -> Option<String> {
    let (m, dlls) = imports(exe)?;
    let uses = dlls
        .iter()
        .any(|d| d.starts_with("vcruntime140") || d.starts_with("msvcp140"));
    let dir = exe.parent()?;
    let local = dir.join("vcruntime140.dll").exists() || dir.join("msvcp140.dll").exists();
    if !uses || local {
        return None;
    }
    Some(format!("vc-{}", arch(m)?))
}

/// `dotnet:<framework>:<major>` for each shared framework a runtimeconfig.json names.
fn dotnet(file: &Path, out: &mut Vec<String>) {
    let Ok(text) = std::fs::read_to_string(file) else {
        return;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return;
    };
    let o = &v["runtimeOptions"];
    let list = o["frameworks"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .chain(o.get("framework").cloned());
    for f in list {
        let (Some(name), Some(ver)) = (f["name"].as_str(), f["version"].as_str()) else {
            continue;
        };
        let major = ver.split('.').next().unwrap_or("");
        out.push(format!("dotnet:{name}:{major}"));
    }
}

/// True if `name` exists within `depth` levels under `dir`.
fn find(dir: &Path, name: &str, depth: u8) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut subs = Vec::new();
    for e in rd.flatten() {
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() {
            subs.push(e.path());
        } else if e.file_name().to_string_lossy().eq_ignore_ascii_case(name) {
            return true;
        }
    }
    depth > 0 && subs.iter().any(|s| find(s, name, depth - 1))
}

/// Runtime keys one app needs.
pub fn needs_of(dir: Option<&str>, exes: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    // A real app folder (C:\Program Files\X at least), never a shared root or Windows itself.
    let dir = dir.map(Path::new).filter(|d| {
        d.is_dir()
            && d.components()
                .filter(|c| matches!(c, Component::Normal(_)))
                .count()
                >= 2
            && !d
                .to_string_lossy()
                .to_lowercase()
                .starts_with(r"c:\windows")
    });
    let mut list: Vec<std::path::PathBuf> = exes.iter().map(|e| e.into()).collect();
    if let Some(d) = dir {
        if let Ok(rd) = std::fs::read_dir(d) {
            let mut runtimeconfigs = Vec::new();
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_lowercase();
                if n.ends_with(".exe") {
                    list.push(e.path());
                } else if n.ends_with(".runtimeconfig.json") {
                    runtimeconfigs.push(e.path());
                } else if e.file_type().is_ok_and(|t| t.is_dir()) {
                    // One level down for .NET apps that keep their binaries in a subfolder.
                    for s in std::fs::read_dir(e.path()).into_iter().flatten().flatten() {
                        if s.file_name()
                            .to_string_lossy()
                            .to_lowercase()
                            .ends_with(".runtimeconfig.json")
                        {
                            runtimeconfigs.push(s.path());
                        }
                    }
                }
            }
            for f in runtimeconfigs {
                dotnet(&f, &mut out);
            }
        }
        if find(d, "WebView2Loader.dll", 3) {
            out.push("webview2".into());
        }
    }
    list.sort();
    list.dedup();
    for exe in list.iter().take(8) {
        out.extend(vc(exe));
    }
    out.sort();
    out.dedup();
    out
}

/// Fills `needs` for every desktop app. Runs after each scan.
pub fn detect(engine: &Engine) {
    use rayon::prelude::*;
    let t = Instant::now();
    let apps: Vec<(String, Option<String>, Vec<String>)> = engine
        .apps
        .lock()
        .unwrap()
        .values()
        .filter(|a| matches!(a.source, Source::Registry { .. } | Source::Portable { .. }))
        .map(|a| (a.id.clone(), a.install_dir.clone(), a.exes.clone()))
        .collect();
    let found: Vec<(String, Vec<String>)> = apps
        .par_iter()
        .map(|(id, dir, exes)| (id.clone(), needs_of(dir.as_deref(), exes)))
        .collect();
    let with = found.iter().filter(|f| !f.1.is_empty()).count();
    for (id, n) in found {
        engine.update(&id, |a| a.needs = n);
    }
    engine.log(&format!(
        "needs: {with} of {} apps in {} ms",
        apps.len(),
        t.elapsed().as_millis()
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_own_imports() {
        let exe = std::env::current_exe().unwrap();
        let (m, dlls) = imports(&exe).expect("test binary is a PE file");
        assert_eq!(arch(m), Some("x64"));
        assert!(dlls.iter().any(|d| d == "kernel32.dll"), "{dlls:?}");
        // DLLs dumpbin /imports lists for it; Rust binaries use the UCRT but not vcruntime140.
        for want in [
            "ntdll.dll",
            "userenv.dll",
            "psapi.dll",
            "api-ms-win-crt-runtime-l1-1-0.dll",
        ] {
            assert!(
                dlls.iter().any(|d| d == want),
                "{want} missing from {dlls:?}"
            );
        }
        assert_eq!(vc(&exe), None);
    }

    #[test]
    fn malformed_is_none() {
        let b = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        for n in [0, 2, 0x40, 0x100, 0x180, 0x200] {
            let _ = header(&b[..n.min(b.len())]);
        }
        assert!(header(&b[..0x40]).is_none());
        assert!(header(b"MZ not a pe file").is_none());
        // Garbage import RVA past the section: no panic, no names.
        assert!(names(&[0u8; 8], 0x1000, 0x1000).is_empty());
    }

    #[test]
    fn dotnet_frameworks() {
        let d = std::env::temp_dir().join(format!("toolshed-needs-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("App.runtimeconfig.json");
        std::fs::write(&f, r#"{"runtimeOptions":{"tfm":"net8.0","frameworks":[{"name":"Microsoft.NETCore.App","version":"8.0.0"},{"name":"Microsoft.WindowsDesktop.App","version":"8.0.0"}]}}"#).unwrap();
        std::fs::write(d.join("WebView2Loader.dll"), b"").unwrap();
        let n = needs_of(Some(d.to_str().unwrap()), &[]);
        assert_eq!(
            n,
            [
                "dotnet:Microsoft.NETCore.App:8",
                "dotnet:Microsoft.WindowsDesktop.App:8",
                "webview2"
            ]
        );
        // Self-contained apps list includedFrameworks only: nothing needed.
        std::fs::write(&f, r#"{"runtimeOptions":{"includedFrameworks":[{"name":"Microsoft.NETCore.App","version":"8.0.0"}]}}"#).unwrap();
        std::fs::remove_file(d.join("WebView2Loader.dll")).unwrap();
        assert!(needs_of(Some(d.to_str().unwrap()), &[]).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
