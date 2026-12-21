//! Tier 1: registry uninstall entries (machine 64-bit, machine 32-bit, current user).

use super::{App, Flags, ScanCtx, Scanner, Size, Source, UninstallKind};
use std::collections::HashMap;
use winreg::enums::*;
use winreg::{RegKey, HKEY};

pub const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
pub const HIVES: [(&str, HKEY, u32); 3] = [
    ("HKLM64", HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_64KEY),
    ("HKLM32", HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_32KEY),
    ("HKCU", HKEY_CURRENT_USER, KEY_READ),
];

pub fn open_hive(hive: &str) -> Option<RegKey> {
    let (_, root, flags) = HIVES.iter().find(|(h, ..)| *h == hive)?;
    RegKey::predef(*root)
        .open_subkey_with_flags(UNINSTALL, *flags)
        .ok()
}

pub struct RegistryScanner;

impl Scanner for RegistryScanner {
    fn tier(&self) -> u8 {
        1
    }
    fn source(&self) -> &'static str {
        "registry"
    }
    fn scan(&self, ctx: &ScanCtx) -> Result<(), String> {
        let parents = bundle_parents();
        let mut any = false;
        for (hive, ..) in HIVES {
            let Some(root) = open_hive(hive) else {
                continue;
            };
            any = true;
            for name in root.enum_keys().flatten() {
                if ctx.cancelled() {
                    return Ok(());
                }
                let Ok(k) = root.open_subkey(&name) else {
                    ctx.error(format!("{hive}\\{name}: unreadable"));
                    continue;
                };
                let stamp = k
                    .query_info()
                    .map(|i| {
                        ((i.last_write_time.dwHighDateTime as u64) << 32)
                            | i.last_write_time.dwLowDateTime as u64
                    })
                    .unwrap_or(0);
                let source = Source::Registry {
                    hive: hive.to_string(),
                    key: name.clone(),
                };
                let id = super::app_id(&source);
                if ctx.unchanged(&format!("reg|{hive}|{name}"), stamp) && ctx.keep(&id) {
                    continue;
                }
                match read_entry(&k, source, stamp, &parents) {
                    Some(app) => ctx.emit(app),
                    None => continue, // no DisplayName: not an app
                }
            }
        }
        if any {
            Ok(())
        } else {
            Err("registry uninstall keys unreadable".into())
        }
    }
}

/// Burn bundles register their child MSI packages as dependents: product code -> bundle key name.
fn bundle_parents() -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Ok(deps) =
        RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Classes\Installer\Dependencies")
    else {
        return out;
    };
    for provider in deps.enum_keys().flatten() {
        let Ok(p) = deps.open_subkey(&provider) else {
            continue;
        };
        let code: String = p.get_value("").unwrap_or_else(|_| provider.clone());
        let Ok(dependents) = p.open_subkey("Dependents") else {
            continue;
        };
        if let Some(bundle) = dependents
            .enum_keys()
            .flatten()
            .find(|b| b.starts_with('{'))
        {
            out.insert(code.to_uppercase(), bundle);
        }
    }
    out
}

fn s(k: &RegKey, v: &str) -> Option<String> {
    k.get_value::<String, _>(v)
        .ok()
        .map(|x| x.trim().trim_matches('"').to_string())
        .filter(|x| !x.is_empty())
}

fn exe_of(icon: &str) -> Option<String> {
    let p = icon.split(',').next()?.trim().trim_matches('"');
    let lower = p.to_lowercase();
    (lower.ends_with(".exe") && !lower.contains("unins") && !lower.contains("\\installer\\"))
        .then(|| p.to_string())
}

fn parse_date(d: &str) -> Option<i64> {
    if d.len() != 8 {
        return None;
    }
    let (y, m, dd): (i64, i64, i64) = (
        d[0..4].parse().ok()?,
        d[4..6].parse().ok()?,
        d[6..8].parse().ok()?,
    );
    if !(1..=12).contains(&m) || !(1..=31).contains(&dd) {
        return None;
    }
    // days from civil (Howard Hinnant)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + dd - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146097 + doe - 719468) * 86400)
}

fn read_entry(
    k: &RegKey,
    source: Source,
    stamp: u64,
    parents: &HashMap<String, String>,
) -> Option<App> {
    let name = s(k, "DisplayName")?;
    let Source::Registry { ref key, .. } = source else {
        unreachable!()
    };
    let key = key.clone();
    let mut app = App::new(source, name);
    app.publisher = s(k, "Publisher");
    app.version = s(k, "DisplayVersion");
    let icon = s(k, "DisplayIcon");
    app.icon_src = icon.clone();
    if let Some(e) = icon.as_deref().and_then(exe_of) {
        app.exes.push(e);
    }
    app.install_dir = s(k, "InstallLocation")
        .map(|d| d.trim_end_matches('\\').to_string())
        .or_else(|| {
            let e = app.exes.first()?;
            let dir = std::path::Path::new(e)
                .parent()?
                .to_string_lossy()
                .to_string();
            let l = dir.to_lowercase();
            (!l.contains(r"\windows\")
                && !l.contains("package cache")
                && !l.contains(r"\installer"))
            .then_some(dir)
        });
    if let Ok(kb) = k.get_value::<u32, _>("EstimatedSize") {
        app.size = Size::Estimated(kb as u64 * 1024);
    }
    app.installed = s(k, "InstallDate")
        .and_then(|d| parse_date(&d))
        .or_else(|| (stamp > 0).then(|| common::filetime_to_unix(stamp)));
    app.uninstall = match common::uninstall::command_for(k) {
        Some((_, true)) => UninstallKind::Silent,
        Some((_, false)) => UninstallKind::Interactive,
        None => UninstallKind::None,
    };
    let release = s(k, "ReleaseType").unwrap_or_default().to_lowercase();
    let lower = app.name.to_lowercase();
    app.flags = Flags {
        system: k.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1,
        update: release.contains("update")
            || release.contains("hotfix")
            || s(k, "ParentKeyName").is_some()
            || (lower.contains("(kb") && lower.contains(')')),
        protected: false,
        destructive: false,
        managed: false,
    };
    if let Some(bundle) = parents.get(&key.to_uppercase()) {
        if bundle != &key {
            app.parent = Some(super::app_id(&Source::Registry {
                hive: "HKLM64".into(),
                key: bundle.clone(),
            }));
        }
    }
    Some(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(parse_date("19700101"), Some(0));
        assert_eq!(parse_date("20240229"), Some(1709164800));
        assert_eq!(parse_date("2024"), None);
    }

    #[test]
    fn icon_exe() {
        assert_eq!(
            exe_of(r#""C:\Program Files\7-Zip\7zFM.exe",0"#).as_deref(),
            Some(r"C:\Program Files\7-Zip\7zFM.exe")
        );
        assert_eq!(exe_of(r"C:\Program Files\X\unins000.exe"), None);
    }

    /// Real registry: tier 1 must list apps quickly.
    #[test]
    fn scans_this_pc() {
        let e = crate::engine::tests::temp_engine();
        let t = std::time::Instant::now();
        let n = e.run_one(
            &RegistryScanner,
            &std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        );
        eprintln!("registry: {n} entries in {:?}", t.elapsed());
        assert!(n > 0);
    }
}
