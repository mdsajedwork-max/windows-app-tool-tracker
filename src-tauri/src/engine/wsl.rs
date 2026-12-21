//! Tier 2: WSL distributions.

use super::{App, ScanCtx, Scanner, Size, Source, UninstallKind};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

pub struct WslScanner;

impl Scanner for WslScanner {
    fn tier(&self) -> u8 {
        2
    }
    fn source(&self) -> &'static str {
        "wsl"
    }
    fn scan(&self, ctx: &ScanCtx) -> Result<(), String> {
        let Ok(lxss) = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Lxss")
        else {
            return Ok(()); // WSL not installed
        };
        for guid in lxss.enum_keys().flatten() {
            let Ok(k) = lxss.open_subkey(&guid) else {
                continue;
            };
            let Ok(name) = k.get_value::<String, _>("DistributionName") else {
                continue;
            };
            let mut app = App::new(Source::Wsl { name: name.clone() }, name);
            app.publisher = Some("WSL".into());
            if let Ok(base) = k.get_value::<String, _>("BasePath") {
                let base = base.trim_start_matches(r"\\?\").to_string();
                if let Ok(m) = std::fs::metadata(format!(r"{base}\ext4.vhdx")) {
                    app.size = Size::Estimated(m.len());
                }
                app.install_dir = Some(base);
            }
            app.uninstall = UninstallKind::PkgMgr;
            app.flags.destructive = true;
            ctx.emit(app);
        }
        Ok(())
    }
}
