//! Tier 2: Store / AppX packages for the current user.

use super::{App, Flags, ScanCtx, Scanner, Source, UninstallKind};
use windows::core::HSTRING;
use windows::ApplicationModel::{Package, PackageSignatureKind};
use windows::Management::Deployment::PackageManager;

pub struct AppxScanner;

impl Scanner for AppxScanner {
    fn tier(&self) -> u8 {
        2
    }
    fn source(&self) -> &'static str {
        "appx"
    }
    fn scan(&self, ctx: &ScanCtx) -> Result<(), String> {
        let pm = PackageManager::new().map_err(|e| e.to_string())?;
        let pkgs = pm
            .FindPackagesByUserSecurityId(&HSTRING::new())
            .map_err(|e| e.to_string())?;
        for p in pkgs {
            if ctx.cancelled() {
                return Ok(());
            }
            match read(&p) {
                Ok(Some(app)) => ctx.emit(app),
                Ok(None) => {}
                Err(e) => ctx.error(e.to_string()),
            }
        }
        Ok(())
    }
}

fn read(p: &Package) -> windows::core::Result<Option<App>> {
    if p.IsResourcePackage()? {
        return Ok(None);
    }
    let id = p.Id()?;
    let family = id.FamilyName()?.to_string();
    let full_name = id.FullName()?.to_string();
    let framework = p.IsFramework()?;
    // Frameworks share a family across architectures and versions; key them by full name.
    let key = if framework {
        full_name.clone()
    } else {
        family.clone()
    };
    let name = p
        .DisplayName()
        .map(|s| s.to_string())
        .ok()
        .filter(|s| !s.is_empty() && !s.starts_with("ms-resource:"))
        .unwrap_or_else(|| id.Name().map(|s| s.to_string()).unwrap_or_default());
    let mut app = App::new(
        Source::Appx {
            family: key,
            full_name,
        },
        name,
    );
    app.publisher = p
        .PublisherDisplayName()
        .ok()
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());
    let v = id.Version()?;
    app.version = Some(format!(
        "{}.{}.{}.{}",
        v.Major, v.Minor, v.Build, v.Revision
    ));
    app.install_dir = p.InstalledPath().ok().map(|s| s.to_string());
    app.installed = p
        .InstalledDate()
        .ok()
        .map(|d| common::filetime_to_unix(d.UniversalTime as u64));
    app.icon_src = p
        .Logo()
        .ok()
        .and_then(|u| u.RawUri().ok())
        .map(|u| {
            u.to_string()
                .trim_start_matches("file:///")
                .replace('/', "\\")
        })
        .filter(|s| !s.is_empty());
    let system = p
        .SignatureKind()
        .map(|k| k == PackageSignatureKind::System)
        .unwrap_or(false);
    app.flags = Flags {
        system: system || framework,
        update: false,
        protected: framework || system,
        destructive: false,
        managed: false,
    };
    app.uninstall = UninstallKind::Silent;
    let _ = family;
    // Frameworks it declares (VCLibs, .NET Native, Windows App Runtime), keyed the same way as above.
    for d in p.Dependencies()? {
        let Ok(did) = d.Id() else { continue };
        let key = if d.IsFramework().unwrap_or(false) {
            did.FullName()
        } else {
            did.FamilyName()
        };
        if let Ok(k) = key {
            app.uses.push(super::app_id(&Source::Appx {
                family: k.to_string(),
                full_name: String::new(),
            }));
        }
    }
    Ok(Some(app))
}

/// Removes a package for the current user.
pub fn remove(full_name: &str) -> Result<(), String> {
    let pm = PackageManager::new().map_err(|e| e.to_string())?;
    let op = pm
        .RemovePackageAsync(&HSTRING::from(full_name))
        .map_err(|e| e.to_string())?;
    let r = op.get().map_err(|e| e.to_string())?;
    let code = r.ExtendedErrorCode().map_err(|e| e.to_string())?;
    if code.is_ok() {
        Ok(())
    } else {
        Err(r
            .ErrorText()
            .map(|t| t.to_string())
            .unwrap_or_else(|_| format!("{code:?}")))
    }
}
