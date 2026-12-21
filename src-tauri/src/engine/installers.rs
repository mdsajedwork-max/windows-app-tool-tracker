//! Installer files on all fixed drives (.msi, .msix/.appx and setup .exe), tagged against the
//! inventory: installed, other version installed, or not installed. Runs without elevation.

use super::{norm, App, Engine, Source};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Installer {
    pub path: String,
    /// msi | msix | exe
    pub kind: String,
    pub size: u64,
    pub modified: i64,
    pub name: String,
    pub version: Option<String>,
    pub publisher: Option<String>,
    pub product_code: Option<String>,
    /// Filled when listed: installed | other | none.
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub app_id: Option<String>,
    #[serde(default)]
    pub app_name: Option<String>,
    #[serde(default)]
    pub app_version: Option<String>,
    /// keep | delete | review | system, with a one-line reason. Filled when listed.
    #[serde(default)]
    pub advice: String,
    #[serde(default)]
    pub reason: String,
}

static SCANNING: AtomicBool = AtomicBool::new(false);

fn file(engine: &Engine) -> std::path::PathBuf {
    engine.data_dir.join("installers.json")
}

pub fn load(engine: &Engine) -> Vec<Installer> {
    std::fs::read(file(engine))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save(engine: &Engine, list: &[Installer]) {
    if let Ok(b) = serde_json::to_vec(list) {
        let _ = std::fs::write(file(engine), b);
    }
}

/// Stored list (rescanned first when `refresh`), tagged against the current inventory.
pub fn list(engine: &Engine, refresh: bool) -> Vec<Installer> {
    let mut list = load(engine);
    if refresh && !SCANNING.swap(true, Ordering::SeqCst) {
        let t = Instant::now();
        list = scan(&list);
        save(engine, &list);
        SCANNING.store(false, Ordering::SeqCst);
        engine.log(&format!(
            "installers: {} files in {} ms",
            list.len(),
            t.elapsed().as_millis()
        ));
    }
    let apps: Vec<App> = engine.apps.lock().unwrap().values().cloned().collect();
    tag(&mut list, &apps);
    lock_company(&mut list, &apps, &engine.company.lock().unwrap());
    list
}

/// Setups of company-managed apps (and agent setups on a managed PC) are never removable.
pub fn lock_company(list: &mut [Installer], apps: &[App], c: &super::company::Company) {
    let managed: std::collections::HashSet<&str> = apps
        .iter()
        .filter(|a| a.flags.managed)
        .map(|a| a.id.as_str())
        .collect();
    for x in list.iter_mut() {
        if x.app_id.as_deref().is_some_and(|id| managed.contains(id)) || c.is_agent(&x.name) {
            x.advice = "company".into();
            x.reason = c.reason();
        }
    }
}

/// Company setups never; installer caches only in Pro mode.
pub fn may_recycle(x: &Installer, pro: bool) -> Result<(), String> {
    match x.advice.as_str() {
        "company" => Err(x.reason.clone()),
        "system" if !pro => Err("Installer cache: only removable in Pro mode.".into()),
        _ => Ok(()),
    }
}

/// Moves one listed installer to the Recycle Bin and drops it from the list.
pub fn recycle(engine: &Engine, path: &str) -> Result<(), String> {
    let x = list(engine, false)
        .into_iter()
        .find(|x| x.path.eq_ignore_ascii_case(path))
        .ok_or("not an installer in the list")?;
    may_recycle(&x, engine.pro())?;
    common::recycle(&x.path)?;
    let mut stored = load(engine);
    stored.retain(|s| !s.path.eq_ignore_ascii_case(path));
    save(engine, &stored);
    Ok(())
}

// ---------- finding files ----------

fn fixed_drives() -> Vec<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| format!("{}:\\", (b'A' + i) as char))
        .filter(|root| {
            let w: Vec<u16> = root.encode_utf16().chain([0]).collect();
            unsafe { GetDriveTypeW(PCWSTR(w.as_ptr())) == 3 } // DRIVE_FIXED
        })
        .collect()
}

const SKIP_DIRS: [&str; 5] = [
    "$recycle.bin",
    "system volume information",
    "node_modules",
    ".git",
    "windowsapps",
];

fn kind_of(ext: &str) -> Option<&'static str> {
    match ext {
        "msi" => Some("msi"),
        "msix" | "msixbundle" | "appx" | "appxbundle" => Some("msix"),
        "exe" => Some("exe"),
        _ => None,
    }
}

/// All installer files on fixed drives. Unchanged files (same size and time) keep their old metadata.
pub fn scan(prev: &[Installer]) -> Vec<Installer> {
    use rayon::prelude::*;
    let old: HashMap<String, &Installer> =
        prev.iter().map(|x| (x.path.to_lowercase(), x)).collect();
    let mut files: Vec<(String, &'static str, u64, i64)> = Vec::new();
    for root in fixed_drives() {
        let windows = format!("{root}windows").to_lowercase();
        let walk = jwalk::WalkDir::new(&root)
            .skip_hidden(false)
            .process_read_dir(move |_, dir, _, children| {
                let in_windows = dir.to_string_lossy().to_lowercase() == windows;
                children.retain(|c| {
                    let Ok(c) = c else { return false };
                    if !c.file_type.is_dir() {
                        return true;
                    }
                    let n = c.file_name.to_string_lossy().to_lowercase();
                    if in_windows {
                        n == "installer"
                    } else {
                        !SKIP_DIRS.contains(&n.as_str())
                    }
                });
            });
        for e in walk.into_iter().flatten() {
            if !e.file_type.is_file() {
                continue;
            }
            let p = e.path();
            let ext = p
                .extension()
                .map(|x| x.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let Some(kind) = kind_of(&ext) else { continue };
            let Ok(md) = e.metadata() else { continue };
            let modified = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            files.push((p.to_string_lossy().to_string(), kind, md.len(), modified));
        }
    }
    files
        .into_par_iter()
        .filter_map(|(path, kind, size, modified)| {
            if let Some(o) = old.get(&path.to_lowercase()) {
                if o.size == size && o.modified == modified {
                    return Some((*o).clone());
                }
            }
            let mut x = read(Path::new(&path), kind)?;
            x.size = size;
            x.modified = modified;
            Some(x)
        })
        .collect()
}

/// Metadata of one candidate; None when an .exe is not a setup program.
pub fn read(path: &Path, kind: &str) -> Option<Installer> {
    let stem = path.file_stem()?.to_string_lossy().to_string();
    // Packages inside an installed app's folder are parts of that app (sparse identity, add-ins).
    if kind == "msix"
        && path
            .to_string_lossy()
            .to_lowercase()
            .contains("\\program files")
    {
        return None;
    }
    let (fname, fver) = if kind == "msix" {
        let mut parts = stem.split('_');
        let n = parts.next().unwrap_or_default().to_string();
        let v = parts
            .next()
            .filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit()))
            .map(String::from);
        (n, v)
    } else {
        split_name(&stem)
    };
    let mut x = Installer {
        path: path.to_string_lossy().to_string(),
        kind: kind.into(),
        name: fname,
        version: fver,
        ..Default::default()
    };
    match kind {
        "msi" => {
            let p = msi_props(path);
            if let Some(n) = p.get("ProductName") {
                x.name = n.clone();
            }
            x.version = p.get("ProductVersion").cloned().or(x.version);
            x.publisher = p.get("Manufacturer").cloned();
            x.product_code = p.get("ProductCode").cloned();
        }
        "exe" => {
            let lname = stem.to_lowercase();
            let lp = x.path.to_lowercase();
            // Uninstallers (incl. NSIS ones in an `uninstall` folder) and GNU `install`.
            if lname.contains("unins") || lp.contains("\\uninstall\\") || lname == "install" {
                return None;
            }
            let named = has_word(&lname);
            let program_dir = lp.contains("\\program files") || lp.contains("\\windows\\");
            let vi = if named || !program_dir {
                version_info(path)
            } else {
                HashMap::new()
            };
            let vi_named = ["FileDescription", "ProductName", "OriginalFilename"]
                .iter()
                .filter_map(|k| vi.get(*k))
                .any(|v| {
                    let v = v.to_lowercase();
                    has_word(&v) && !v.contains("uninst")
                });
            if !(named || vi_named || pe_marker(path)) {
                return None;
            }
            let pn = vi
                .get("ProductName")
                .or(vi.get("FileDescription"))
                .filter(|s| !s.trim().is_empty());
            if let Some(n) = pn {
                x.name = n.trim().to_string();
            }
            if let Some(v) = vi
                .get("ProductVersion")
                .or(vi.get("FileVersion"))
                .map(|v| v.replace(", ", ".").replace(',', "."))
                .filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit()))
            {
                x.version = Some(v.trim().to_string());
            }
            x.publisher = vi.get("CompanyName").filter(|s| !s.is_empty()).cloned();
        }
        _ => {}
    }
    Some(x)
}

fn has_word(s: &str) -> bool {
    ["setup", "install", "redist", "bootstrap"]
        .iter()
        .any(|w| s.contains(w))
        && !s.contains("uninst")
}

/// `Git-2.47.1-64-bit` -> ("Git", "2.47.1"); `node-v20.11.0-x64` -> ("node", "20.11.0").
pub fn split_name(stem: &str) -> (String, Option<String>) {
    let c: Vec<char> = stem.chars().collect();
    let sep = |i: usize| i == 0 || "-_ .".contains(c[i - 1]);
    let start = (0..c.len()).find(|&i| {
        c[i].is_ascii_digit() && (sep(i) || (c[i - 1].eq_ignore_ascii_case(&'v') && sep(i - 1)))
    });
    let Some(i) = start else {
        return (stem.replace(['-', '_'], " ").trim().to_string(), None);
    };
    let end = (i..c.len())
        .find(|&j| !(c[j].is_ascii_digit() || c[j] == '.'))
        .unwrap_or(c.len());
    let ver: String = c[i..end]
        .iter()
        .collect::<String>()
        .trim_matches('.')
        .into();
    let mut name: String = c[..i].iter().collect();
    if name.to_lowercase().ends_with('v') {
        name.pop();
    }
    let name = name.replace(['-', '_', '.'], " ").trim().to_string();
    (
        if name.is_empty() { stem.into() } else { name },
        ver.contains('.').then_some(ver),
    )
}

/// WiX Burn bundle (`.wixburn` section) or NSIS data right after the last section.
fn pe_marker(path: &Path) -> bool {
    use super::needs::{u16_at, u32_at};
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut h = vec![0u8; 4096];
    let Ok(n) = f.read(&mut h) else { return false };
    h.truncate(n);
    let Some(pe) = u32_at(&h, 0x3C).map(|v| v as usize) else {
        return false;
    };
    if h.get(pe..pe + 4) != Some(b"PE\0\0") {
        return false;
    }
    let (Some(nsec), Some(optsz)) = (u16_at(&h, pe + 6), u16_at(&h, pe + 20)) else {
        return false;
    };
    let table = pe + 24 + optsz as usize;
    let mut end = 0u64;
    for i in 0..nsec.min(96) as usize {
        let s = table + i * 40;
        if h.get(s..s + 8) == Some(b".wixburn") {
            return true;
        }
        if let (Some(rsize), Some(raw)) = (u32_at(&h, s + 16), u32_at(&h, s + 20)) {
            end = end.max(raw as u64 + rsize as u64);
        }
    }
    let mut sig = [0u8; 16];
    end > 0
        && f.seek(SeekFrom::Start(end + 4)).is_ok()
        && f.read_exact(&mut sig).is_ok()
        && &sig[4..16] == b"NullsoftInst"
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Version resource strings of an exe (first language listed).
fn version_info(path: &Path) -> HashMap<String, String> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    let mut out = HashMap::new();
    let p = wide(&path.to_string_lossy());
    unsafe {
        let n = GetFileVersionInfoSizeW(PCWSTR(p.as_ptr()), None);
        if n == 0 || n > 4 << 20 {
            return out;
        }
        let mut buf = vec![0u8; n as usize];
        if GetFileVersionInfoW(PCWSTR(p.as_ptr()), None, n, buf.as_mut_ptr() as _).is_err() {
            return out;
        }
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        let q = wide(r"\VarFileInfo\Translation");
        let lang = if VerQueryValueW(buf.as_ptr() as _, PCWSTR(q.as_ptr()), &mut ptr, &mut len)
            .as_bool()
            && len >= 4
        {
            let t = std::slice::from_raw_parts(ptr as *const u16, 2);
            format!("{:04x}{:04x}", t[0], t[1])
        } else {
            "040904b0".into()
        };
        for k in [
            "ProductName",
            "FileDescription",
            "OriginalFilename",
            "ProductVersion",
            "FileVersion",
            "CompanyName",
        ] {
            let q = wide(&format!(r"\StringFileInfo\{lang}\{k}"));
            if VerQueryValueW(buf.as_ptr() as _, PCWSTR(q.as_ptr()), &mut ptr, &mut len).as_bool()
                && len > 1
            {
                let s = std::slice::from_raw_parts(ptr as *const u16, len as usize);
                let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
                out.insert(k.to_string(), String::from_utf16_lossy(&s[..end]));
            }
        }
    }
    out
}

/// ProductName, ProductVersion, Manufacturer and ProductCode from an MSI's Property table.
fn msi_props(path: &Path) -> HashMap<String, String> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::System::ApplicationInstallationAndServicing::*;
    let mut out = HashMap::new();
    let p = wide(&path.to_string_lossy());
    let q = wide("SELECT `Property`,`Value` FROM `Property`");
    unsafe {
        let mut db = MSIHANDLE::default();
        if MsiOpenDatabaseW(PCWSTR(p.as_ptr()), MSIDBOPEN_READONLY, &mut db) != 0 {
            return out;
        }
        let mut view = MSIHANDLE::default();
        if MsiDatabaseOpenViewW(db, PCWSTR(q.as_ptr()), &mut view) == 0
            && MsiViewExecute(view, MSIHANDLE::default()) == 0
        {
            let get = |rec: MSIHANDLE, i: u32| -> String {
                let mut buf = vec![0u16; 1024];
                let mut n = buf.len() as u32;
                if MsiRecordGetStringW(rec, i, Some(PWSTR(buf.as_mut_ptr())), Some(&mut n)) == 0 {
                    String::from_utf16_lossy(&buf[..n as usize])
                } else {
                    String::new()
                }
            };
            let mut rec = MSIHANDLE::default();
            while MsiViewFetch(view, &mut rec) == 0 {
                let k = get(rec, 1);
                if matches!(
                    k.as_str(),
                    "ProductName" | "ProductVersion" | "Manufacturer" | "ProductCode"
                ) {
                    out.insert(k, get(rec, 2));
                }
                MsiCloseHandle(rec);
            }
            MsiCloseHandle(view);
        }
        MsiCloseHandle(db);
    }
    out
}

// ---------- tagging ----------

/// Product name without versions, architectures, editions and installer words, for matching.
pub fn base(s: &str) -> String {
    let mut t = String::new();
    let mut depth = 0;
    for c in s.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            _ if depth == 0 => t.push(c),
            _ => {}
        }
    }
    const STOP: [&str; 9] = [
        "setup",
        "installer",
        "install",
        "windows",
        "win",
        "bit",
        "user",
        "edition",
        "for",
    ];
    let mut b: String = t
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !w.chars().any(|c| c.is_ascii_digit()))
        .filter(|w| !STOP.contains(&w.to_lowercase().as_str()))
        .collect::<Vec<_>>()
        .join(" ");
    b = norm(&b);
    for suf in ["usersetup", "setup", "installer"] {
        if b.len() > suf.len() + 2 && b.ends_with(suf) {
            b.truncate(b.len() - suf.len());
            break;
        }
    }
    b
}

fn nums(v: &str) -> Vec<u64> {
    let mut n: Vec<u64> = v
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse().ok())
        .collect();
    while n.last() == Some(&0) {
        n.pop();
    }
    n
}

/// Same numbers apart from trailing zeros (2.47.1 == 2.47.1.0, 3.0 != 3.0.24).
pub fn same_version(a: &str, b: &str) -> bool {
    let (x, y) = (nums(a), nums(b));
    !x.is_empty() && x == y
}

pub fn tag(list: &mut [Installer], apps: &[App]) {
    // Dev packages (npm, pip, ...) are never what a setup file installs; scoop/choco apps can be.
    // A portable entry that is itself a listed setup file (loose .exe in Downloads) installs nothing.
    let setups: std::collections::HashSet<String> =
        list.iter().map(|x| x.path.to_lowercase()).collect();
    let cands: Vec<(String, &App)> = apps
        .iter()
        .filter(
            |a| !matches!(&a.source, Source::Pkg { mgr, .. } if mgr != "scoop" && mgr != "choco"),
        )
        .filter(|a| !a.exes.iter().any(|e| setups.contains(&e.to_lowercase())))
        .map(|a| (base(&a.name), a))
        .filter(|(b, _)| b.len() >= 2)
        .collect();
    for x in list.iter_mut() {
        // `3.0.3 setup; runtime …`, `4.13.39+e6ff…` -> leading number only.
        x.version = x.version.take().and_then(|v| {
            let n: String = v
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            let n = n.trim_matches('.');
            (!n.is_empty()).then(|| n.to_string())
        });
        x.status = "none".into();
        x.app_id = None;
        x.app_name = None;
        x.app_version = None;
        let by_code = x.product_code.as_ref().and_then(|code| {
            apps.iter().find(|a| {
                matches!(&a.source, Source::Registry { key, .. } if key.eq_ignore_ascii_case(code))
            })
        });
        let found = by_code.map(|a| (a, true)).or_else(|| {
            let b = base(&x.name);
            if b.len() < 2 {
                return None;
            }
            let mut m: Vec<&App> = cands.iter().filter(|(c, _)| *c == b).map(|c| c.1).collect();
            if m.is_empty() {
                m = cands
                    .iter()
                    .filter(|(c, _)| {
                        c.len().min(b.len()) >= 5
                            && (c.starts_with(&b)
                                || b.starts_with(c.as_str())
                                || c.ends_with(&b)
                                || b.ends_with(c.as_str()))
                    })
                    .map(|c| c.1)
                    .collect();
            }
            // Short names: `vlc` setup -> "VLC media player" (first word), never a bare vendor name.
            const VENDORS: [&str; 7] = [
                "microsoft",
                "google",
                "adobe",
                "intel",
                "nvidia",
                "amd",
                "apple",
            ];
            if m.is_empty() && b.len() >= 3 && !VENDORS.contains(&b.as_str()) {
                m = cands
                    .iter()
                    .filter(|(_, a)| {
                        a.name
                            .split(|c: char| !c.is_alphanumeric())
                            .find(|w| !w.is_empty())
                            .map(norm)
                            == Some(b.clone())
                    })
                    .map(|c| c.1)
                    .collect();
            }
            let eq = |a: &&App| match (&x.version, &a.version) {
                (Some(v), Some(w)) => same_version(v, w),
                _ => true,
            };
            m.iter()
                .find(|a| eq(a))
                .map(|a| (*a, true))
                .or(m.first().map(|a| (*a, false)))
        });
        if let Some((a, same)) = found {
            x.status = if same { "installed" } else { "other" }.into();
            x.app_id = Some(a.id.clone());
            x.app_name = Some(a.name.clone());
            x.app_version = a.version.clone();
        }
    }
    advise(list);
}

/// Keep / delete / review / system advice: per product the newest of the user's own setups stays,
/// older versions, extra copies and temp-folder setups go; caches Windows and apps use are left alone.
pub fn advise(list: &mut [Installer]) {
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, x) in list.iter_mut().enumerate() {
        let p = x.path.to_lowercase();
        // Temp copies always go and never count as the newest setup of a product.
        if p.contains("\\appdata\\local\\temp\\") {
            x.advice = "delete".into();
            x.reason = "Left in a temp folder".into();
            continue;
        }
        if p.contains("\\windows\\")
            || p.contains("\\program files")
            || p.contains("\\programdata\\")
            || p.contains("\\package cache\\")
        {
            x.advice = "system".into();
            x.reason = "Used by Windows or the app to repair, update or uninstall".into();
            continue;
        }
        let key = x.app_id.clone().unwrap_or_else(|| base(&x.name));
        let key = if key.is_empty() { p } else { key };
        groups.entry(key).or_default().push(i);
    }
    let ver = |x: &Installer| x.version.as_deref().map(nums).unwrap_or_default();
    // Same version: the user's own copy (Downloads...) beats an app's updater copy in AppData.
    let app_copy = |x: &Installer| x.path.to_lowercase().contains("\\appdata\\");
    for (_, mut g) in groups {
        g.sort_by(|&a, &b| {
            ver(&list[b])
                .cmp(&ver(&list[a]))
                .then(app_copy(&list[a]).cmp(&app_copy(&list[b])))
                .then(list[b].modified.cmp(&list[a].modified))
        });
        let top = g[0];
        let (top_v, top_ver) = (
            ver(&list[top]),
            list[top].version.clone().unwrap_or_default(),
        );
        for &i in &g {
            let x = &mut list[i];
            let (advice, reason) = if i != top && ver(x) == top_v {
                (
                    "delete",
                    "Duplicate: another copy of this version is kept".to_string(),
                )
            } else if i != top {
                ("delete", format!("Older than {top_ver}, also on disk"))
            } else {
                let inst = x.app_version.clone().unwrap_or_default();
                match x.status.as_str() {
                    "installed" => ("keep", "Setup of the installed version".to_string()),
                    "other" if nums(&inst) > ver(x) => (
                        "review",
                        format!("Installed {inst} is newer; this setup is outdated"),
                    ),
                    "other" => (
                        "keep",
                        format!("Newer than installed {inst}: use it to update"),
                    ),
                    _ => (
                        "review",
                        "Not installed: keep only if you still need it".to_string(),
                    ),
                }
            };
            x.advice = advice.into();
            x.reason = reason;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names() {
        let s = |x: &str| split_name(x);
        assert_eq!(
            s("Git-2.47.1-64-bit"),
            ("Git".into(), Some("2.47.1".into()))
        );
        assert_eq!(
            s("node-v20.11.0-x64"),
            ("node".into(), Some("20.11.0".into()))
        );
        assert_eq!(
            s("python-3.12.4-amd64"),
            ("python".into(), Some("3.12.4".into()))
        );
        assert_eq!(
            s("npp.8.6.Installer.x64"),
            ("npp".into(), Some("8.6".into()))
        );
        assert_eq!(
            s("tool-setup-1.2.3"),
            ("tool setup".into(), Some("1.2.3".into()))
        );
        assert_eq!(s("ChromeSetup"), ("ChromeSetup".into(), None));
        assert_eq!(base("tool setup"), "tool");
        assert_eq!(base("ChromeSetup"), "chrome");
        assert_eq!(base("7-Zip 24.08 (x64)"), base("7-Zip"));
        assert_eq!(
            base("Microsoft Visual Studio Code (User)"),
            base("Microsoft Visual Studio Code")
        );
        assert!(same_version("2.47.1", "2.47.1.0"));
        assert!(!same_version("20.11.0", "22.12.0"));
    }

    #[test]
    fn detects_setups_only() {
        let d = std::env::temp_dir().join(format!("toolshed-inst-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let own = std::env::current_exe().unwrap();
        for n in [
            "tool-setup-1.2.3.exe",
            "plain.exe",
            "uninstall.exe",
            "unins000.exe",
        ] {
            std::fs::copy(&own, d.join(n)).unwrap();
        }
        let r = |n: &str| read(&d.join(n), "exe");
        // Version info (the test binary's own 0.1.0) wins over the file name.
        let x = r("tool-setup-1.2.3.exe").expect("named setup");
        assert_eq!(x.version.as_deref(), Some("0.1.0"));
        assert!(r("plain.exe").is_none());
        assert!(r("uninstall.exe").is_none());
        assert!(r("unins000.exe").is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    fn app(key: &str, name: &str, ver: &str) -> App {
        let mut a = App::new(
            Source::Registry {
                hive: "HKLM64".into(),
                key: key.into(),
            },
            name,
        );
        a.version = Some(ver.into());
        a
    }

    fn inst(name: &str, ver: &str, code: Option<&str>) -> Installer {
        Installer {
            name: name.into(),
            version: Some(ver.into()),
            product_code: code.map(String::from),
            ..Default::default()
        }
    }

    #[test]
    fn tagging() {
        let mut pip = App::new(
            Source::Pkg {
                mgr: "pip".into(),
                name: "click".into(),
                tool: None,
            },
            "click",
        );
        pip.version = Some("8.3.1".into());
        let blender = App::new(
            Source::Portable {
                path: r"C:\Tools\blender".into(),
            },
            "Blender",
        );
        let mut loose = App::new(
            Source::Portable {
                path: r"C:\D\vlc-3.0.exe".into(),
            },
            "vlc",
        );
        loose.exes = vec![r"C:\D\vlc-3.0.exe".into()];
        let apps = vec![
            app("7-Zip", "7-Zip 24.08 (x64)", "24.08"),
            app("Node", "Node.js", "22.12.0"),
            app("{ABC}", "Contoso Tool", "1.0"),
            app("GitHub CLI", "GitHub CLI", "2.60.0"),
            app("Lite", "Lite Wallpaper", "3.0.3"),
            app("VLC", "VLC media player", "3.0.24"),
            app("FF", "Mozilla Firefox (x64 en-US)", "162.0.1"),
            pip,
            blender,
            loose,
        ];
        let mut vlc = inst("vlc", "3.0", None);
        vlc.path = r"C:\D\vlc-3.0.exe".into();
        let mut l = vec![
            inst("7-Zip", "24.08", None),
            inst("Node.js", "20.11.0", None),
            inst("Whatever", "9", Some("{abc}")),
            inst("Git", "2.47.1", None),
            inst(
                "Office 16 Click-to-Run Localization Component",
                "16.0",
                None,
            ),
            inst("Lite Wallpaper", "3.0.3 setup; runtime 3cdb24", None),
            inst("Blender", "5.3.0", None),
            vlc,
            inst("vlc", "3.0.23", None),
            inst("Firefox", "18.05", None),
        ];
        tag(&mut l, &apps);
        let st: Vec<&str> = l.iter().map(|x| x.status.as_str()).collect();
        // The loose vlc-3.0.exe is matched to the installed VLC, never to its own portable entry.
        assert_eq!(
            st,
            [
                "installed",
                "other",
                "installed",
                "none",
                "none",
                "installed",
                "installed",
                "other",
                "other",
                "other"
            ]
        );
        assert_eq!(l[8].app_name.as_deref(), Some("VLC media player"));
        assert_eq!(l[1].app_version.as_deref(), Some("22.12.0"));
        assert_eq!(l[5].version.as_deref(), Some("3.0.3"));
    }

    #[test]
    fn advice() {
        let f = |path: &str,
                 name: &str,
                 ver: &str,
                 modified: i64,
                 status: &str,
                 app_ver: Option<&str>| Installer {
            path: path.into(),
            name: name.into(),
            version: Some(ver.into()),
            modified,
            status: status.into(),
            app_id: app_ver.map(|_| format!("id-{name}")),
            app_version: app_ver.map(String::from),
            ..Default::default()
        };
        let d = r"C:\Users\me\Downloads\";
        let mut l = vec![
            f(
                r"C:\Windows\Installer\1a2b.msi",
                "Git",
                "2.0",
                1,
                "installed",
                Some("2.0"),
            ),
            f(
                &format!("{d}figma-126.7.exe"),
                "Figma Agent",
                "126.7.10",
                1,
                "other",
                Some("126.13.7"),
            ),
            f(
                &format!("{d}figma-126.12.exe"),
                "Figma Agent",
                "126.12.8",
                2,
                "other",
                Some("126.13.7"),
            ),
            f(&format!("{d}tool.exe"), "Tool", "1.0", 1, "none", None),
            f(&format!("{d}tool (1).exe"), "Tool", "1.0", 5, "none", None),
            f(
                r"C:\Users\me\AppData\Local\Temp\x\setup.exe",
                "Temp Thing",
                "1.0",
                1,
                "none",
                None,
            ),
            f(
                &format!("{d}node-24.exe"),
                "Node.js",
                "24.14.0",
                1,
                "installed",
                Some("24.14.0"),
            ),
            f(
                &format!("{d}app-3.exe"),
                "App",
                "3.0",
                1,
                "other",
                Some("2.0"),
            ),
        ];
        advise(&mut l);
        let a: Vec<(&str, &str)> = l
            .iter()
            .map(|x| (x.advice.as_str(), x.reason.as_str()))
            .collect();
        assert_eq!(a[0].0, "system");
        assert_eq!(a[1], ("delete", "Older than 126.12.8, also on disk"));
        assert_eq!(
            a[2],
            (
                "review",
                "Installed 126.13.7 is newer; this setup is outdated"
            )
        );
        assert_eq!(
            a[3],
            ("delete", "Duplicate: another copy of this version is kept")
        );
        assert_eq!(
            a[4],
            ("review", "Not installed: keep only if you still need it")
        );
        assert_eq!(a[5], ("delete", "Left in a temp folder"));
        assert_eq!(a[6], ("keep", "Setup of the installed version"));
        assert_eq!(a[7], ("keep", "Newer than installed 2.0: use it to update"));

        // Real cases: per-user Package Cache, newest copy only in Temp, updater copy vs own download.
        let up = r"C:\Users\me\AppData\Local\canvid-updater\installer.exe";
        let mut l = vec![
            f(
                r"C:\Users\me\AppData\Local\Package Cache\{X}v3.12\test.msi",
                "Py Test",
                "3.12",
                1,
                "installed",
                Some("3.12"),
            ),
            f(
                r"C:\Users\me\AppData\Local\Temp\vlc-3.0.24.exe",
                "vlc",
                "3.0.24",
                9,
                "other",
                Some("3.0.24"),
            ),
            f(
                &format!("{d}vlc-3.0.23.exe"),
                "vlc",
                "3.0.23",
                1,
                "other",
                Some("3.0.24"),
            ),
            f(up, "Canvid", "2.3.3", 9, "installed", Some("2.3.3")),
            f(
                &format!("{d}Canvid-v2.3.3-win.exe"),
                "Canvid",
                "2.3.3",
                1,
                "installed",
                Some("2.3.3"),
            ),
        ];
        advise(&mut l);
        let a: Vec<&str> = l.iter().map(|x| x.advice.as_str()).collect();
        assert_eq!(a, ["system", "delete", "review", "delete", "keep"]);
    }

    #[test]
    fn company_and_mode_locks() {
        let mut vpn = App::new(
            Source::Registry {
                hive: "HKLM64".into(),
                key: "{V}".into(),
            },
            "Company VPN",
        );
        vpn.flags.managed = true;
        let mut l = vec![
            Installer {
                name: "Company VPN".into(),
                app_id: Some(vpn.id.clone()),
                advice: "keep".into(),
                ..Default::default()
            },
            Installer {
                name: "SentinelOne Installer".into(),
                advice: "review".into(),
                ..Default::default()
            },
            Installer {
                advice: "system".into(),
                ..Default::default()
            },
            Installer {
                advice: "delete".into(),
                ..Default::default()
            },
        ];
        let mut c = super::super::company::Company::default();
        lock_company(&mut l, &[vpn.clone()], &c);
        assert_eq!(l[0].advice, "company");
        assert_eq!(
            l[1].advice, "review",
            "agent names only lock on a managed PC"
        );
        c.managed_device = true;
        lock_company(&mut l, &[vpn], &c);
        assert_eq!(l[1].advice, "company");
        for pro in [false, true] {
            assert!(may_recycle(&l[0], pro).is_err());
            assert!(may_recycle(&l[1], pro).is_err());
            assert!(may_recycle(&l[3], pro).is_ok());
        }
        assert!(may_recycle(&l[2], false).is_err());
        assert!(may_recycle(&l[2], true).is_ok());
    }

    /// Tags against the installed app's real inventory (app must be stopped); also stores the list.
    #[test]
    #[ignore]
    fn installers_tagged_here() {
        let dir = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("Toolshed");
        let e = Engine::new(dir);
        let l = list(&e, true);
        let mut n: HashMap<&str, usize> = HashMap::new();
        for x in &l {
            *n.entry(x.status.as_str()).or_default() += 1;
        }
        println!("INST total {} {:?}", l.len(), n);
        let mut adv: HashMap<&str, (usize, u64)> = HashMap::new();
        for x in &l {
            let e = adv.entry(x.advice.as_str()).or_default();
            e.0 += 1;
            e.1 += x.size;
        }
        println!("ADV {adv:?}");
        for x in l.iter().filter(|x| x.advice != "system") {
            println!(
                "ADV {:7} {:40} {:14} {:>6} MB  {}",
                x.advice,
                x.name.chars().take(40).collect::<String>(),
                x.version.clone().unwrap_or_default(),
                x.size >> 20,
                x.reason
            );
        }
        for x in l
            .iter()
            .filter(|x| !x.path.to_lowercase().contains("\\windows\\installer"))
        {
            let p = x.path.to_lowercase();
            if p.contains("\\user_software")
                || p.contains("\\downloads")
                || p.contains("\\desktop")
                || x.status == "other"
            {
                println!(
                    "INST {:9} {:45} {:14} -> {:35} {}",
                    x.status,
                    x.name.chars().take(45).collect::<String>(),
                    x.version.clone().unwrap_or_default(),
                    x.app_name
                        .clone()
                        .unwrap_or_default()
                        .chars()
                        .take(35)
                        .collect::<String>(),
                    x.app_version.clone().unwrap_or_default()
                );
            }
        }
    }

    /// Real scan of this PC: `cargo test installers_here -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn installers_here() {
        let t = Instant::now();
        let l = scan(&[]);
        println!("{} installers in {:?}", l.len(), t.elapsed());
        let t = Instant::now();
        let again = scan(&l);
        println!("rescan {:?} ({} files)", t.elapsed(), again.len());
        let mut by: HashMap<String, usize> = HashMap::new();
        for x in &l {
            let top: Vec<&str> = x.path.splitn(4, '\\').take(3).collect();
            *by.entry(format!("{} {}", x.kind, top.join("\\")))
                .or_default() += 1;
        }
        let mut by: Vec<_> = by.into_iter().collect();
        by.sort_by(|a, b| b.1.cmp(&a.1));
        for (k, n) in by.iter().take(25) {
            println!("{n:5} {k}");
        }
        let lp = |x: &Installer| x.path.to_lowercase();
        for x in l
            .iter()
            .filter(|x| {
                !lp(x).contains("\\windows\\installer") && !lp(x).contains("\\program files")
            })
            .take(70)
        {
            println!(
                "{:5} {:40} {:16} {}",
                x.kind,
                x.name,
                x.version.clone().unwrap_or_default(),
                x.path
            );
        }
    }
}
