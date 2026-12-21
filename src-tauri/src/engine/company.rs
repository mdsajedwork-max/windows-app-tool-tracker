//! What the user's organization enforces on this PC: apps it deployed (Intune / Group Policy MSIs)
//! and, on a managed PC, security and device-management agents. Registry only, no admin needed.

use super::{App, Source};
use serde::Serialize;
use std::collections::HashSet;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

/// Security and device-management agents a company keeps on its PCs (lowercase name parts).
/// ponytail: fixed list; add products as they show up.
const AGENTS: &[&str] = &[
    "crowdstrike",
    "sentinelone",
    "sentinel agent",
    "intune management extension",
    "configuration manager client",
    "microsoft monitoring agent",
    "azure connected machine",
    "defender for endpoint",
    "zscaler",
    "netskope",
    "tanium",
    "qualys",
    "rapid7",
    "nessus agent",
    "forticlient",
    "globalprotect",
    "cisco secure client",
    "cisco anyconnect",
    "umbrella roaming",
    "sophos",
    "trend micro",
    "symantec endpoint",
    "trellix",
    "mcafee endpoint",
    "carbon black",
    "cylance",
    "bitdefender endpoint",
    "eset management agent",
    "kaseya",
    "ninjarmm",
    "connectwise",
    "datto rmm",
    "manageengine",
    "ivanti",
    "beyondtrust",
    "cyberark",
    "forcepoint",
    "digital guardian",
    "lansweeper",
];

#[derive(Serialize, Clone, Debug, Default)]
pub struct Company {
    /// Entra / domain joined or MDM enrolled.
    pub managed_device: bool,
    pub org: Option<String>,
    /// MSI product codes the organization deployed (lowercase, no braces).
    #[serde(skip)]
    pub codes: HashSet<String>,
}

pub fn code(s: &str) -> String {
    s.trim_matches(|c| c == '{' || c == '}').to_lowercase()
}

fn subkeys(k: &RegKey) -> Vec<String> {
    k.enum_keys().flatten().collect()
}

pub fn read() -> Company {
    let lm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut c = Company::default();
    let join = r"SYSTEM\CurrentControlSet\Control\CloudDomainJoin";
    let entra = lm.open_subkey(format!(r"{join}\JoinInfo")).is_ok();
    let mdm = lm
        .open_subkey(r"SOFTWARE\Microsoft\Enrollments")
        .map(|k| {
            subkeys(&k).iter().any(|s| {
                k.open_subkey(s)
                    .and_then(|e| e.get_value::<String, _>("ProviderID"))
                    .is_ok_and(|p| !p.is_empty())
            })
        })
        .unwrap_or(false);
    let domain = std::env::var("USERDNSDOMAIN")
        .ok()
        .filter(|d| !d.is_empty());
    c.managed_device = entra || mdm || domain.is_some();
    c.org = lm
        .open_subkey(format!(r"{join}\TenantInfo"))
        .ok()
        .and_then(|t| {
            subkeys(&t).into_iter().find_map(|s| {
                t.open_subkey(s)
                    .and_then(|k| k.get_value::<String, _>("DisplayName"))
                    .ok()
            })
        })
        .filter(|s| !s.is_empty())
        .or(domain);
    // MSIs assigned through MDM (Intune): EnterpriseDesktopAppManagement\<SID>\MSI\{code}.
    if let Ok(edam) = lm.open_subkey(r"SOFTWARE\Microsoft\EnterpriseDesktopAppManagement") {
        for sid in subkeys(&edam) {
            if let Ok(msi) = edam.open_subkey(format!(r"{sid}\MSI")) {
                c.codes.extend(subkeys(&msi).iter().map(|s| code(s)));
            }
        }
    }
    // Group Policy software installation.
    if let Ok(gp) =
        lm.open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Group Policy\AppMgmt")
    {
        for s in subkeys(&gp) {
            if let Ok(p) = gp
                .open_subkey(&s)
                .and_then(|k| k.get_value::<String, _>("Product ID"))
            {
                c.codes.insert(code(&p));
            }
        }
    }
    c
}

impl Company {
    pub fn is_agent(&self, name: &str) -> bool {
        let n = name.to_lowercase();
        self.managed_device && AGENTS.iter().any(|a| n.contains(a))
    }

    pub fn is_managed(&self, app: &App) -> bool {
        let deployed =
            matches!(&app.source, Source::Registry { key, .. } if self.codes.contains(&code(key)));
        deployed
            || self.is_agent(&app.name)
            || app.publisher.as_deref().is_some_and(|p| self.is_agent(p))
    }

    /// "Required by Contoso" / "Required by your organization".
    pub fn reason(&self) -> String {
        format!(
            "Required by {}: company-managed",
            self.org.as_deref().unwrap_or("your organization")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(key: &str, name: &str) -> App {
        App::new(
            Source::Registry {
                hive: "HKLM64".into(),
                key: key.into(),
            },
            name,
        )
    }

    #[test]
    fn managed_rules() {
        let mut c = Company::default();
        c.codes
            .insert(code("{15C7B361-A0B2-4E79-93E0-868B5000BA3F}"));
        assert_eq!(code("{{AbC}}"), "abc");
        let forti = reg("{15c7b361-a0b2-4e79-93e0-868b5000ba3f}", "Some VPN");
        let cs = reg("{X}", "CrowdStrike Windows Sensor");
        let vlc = reg("VLC", "VLC media player");
        // Personal PC: only deployed codes count, never names.
        assert!(c.is_managed(&forti));
        assert!(!c.is_managed(&cs));
        c.managed_device = true;
        assert!(c.is_managed(&cs));
        assert!(!c.is_managed(&vlc));
    }

    /// This PC's signals: `cargo test company_here -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn company_here() {
        let c = read();
        println!(
            "managed_device={} org={:?} codes={:?}",
            c.managed_device, c.org, c.codes
        );
        // Managed apps in the real stored inventory (app must be stopped: the cache is locked).
        let dir = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("Toolshed");
        let e = super::super::Engine::new(dir);
        for a in e.apps.lock().unwrap().values() {
            if c.is_managed(a) {
                println!("MANAGED {} | {:?}", a.name, a.publisher);
            }
        }
    }
}
