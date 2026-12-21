//! "Used by" / "Uses": which inventory apps depend on which, and why. Computed on demand
//! (a few hundred apps, a few ms) so it is never stale.

use super::{norm, App, Engine, Source};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Link {
    pub id: String,
    pub name: String,
    pub why: String,
}

/// Every dependency: (user, used, reason).
pub fn edges(engine: &Engine) -> Vec<(String, String, String)> {
    let apps: Vec<App> = engine.apps.lock().unwrap().values().cloned().collect();
    let mut out = Vec::new();
    let mut hosts: HashMap<(String, Option<String>), Option<String>> = HashMap::new();
    for a in &apps {
        if let Source::Pkg { mgr, tool, .. } = &a.source {
            let h = hosts
                .entry((mgr.clone(), tool.clone()))
                .or_insert_with(|| host(mgr, tool.as_deref(), &apps))
                .clone();
            if let Some(h) = h {
                out.push((a.id.clone(), h, pkg_why(mgr).to_string()));
            }
        }
        for u in &a.uses {
            out.push((a.id.clone(), u.clone(), "Store framework it needs".into()));
        }
        for k in &a.needs {
            for r in runtime(k, &apps) {
                out.push((a.id.clone(), r, need_why(k)));
            }
        }
    }
    out.extend(resolve_records(&installer_records(), &apps));
    out.extend(known(&apps));
    for (child, l) in engine.usage.app_launchers() {
        let n = if l.n == 1 {
            "once".to_string()
        } else {
            format!("{} times", l.n)
        };
        let why = if l.terminal {
            format!("ran it from its terminal {n}")
        } else {
            format!("started it {n}")
        };
        out.push((l.id.unwrap(), child, why));
    }
    out
}

fn pkg_why(mgr: &str) -> &'static str {
    match mgr {
        "npm" => "npm package that runs on it",
        "pip" => "Python package installed in it",
        "cargo" => "cargo tool built with it",
        "dotnet" => ".NET tool that runs on it",
        "go" => "Go tool built with it",
        "vscode" => "VS Code extension",
        "scoop" => "installed through Scoop",
        "choco" => "installed through Chocolatey",
        _ => "package",
    }
}

/// The tool a package manager's packages run on (Node.js for npm, the matching Python for pip...).
pub fn host(mgr: &str, tool: Option<&str>, apps: &[App]) -> Option<String> {
    // Prefer the visible top-level entry over hidden installer components with similar names.
    let find = |f: &dyn Fn(&str) -> bool| {
        apps.iter()
            .filter(|a| !matches!(&a.source, Source::Pkg { mgr: m, .. } if m == mgr))
            .filter(|a| f(&norm(&a.name)))
            .min_by_key(|a| (a.parent.is_some(), a.flags.system))
            .map(|a| a.id.clone())
    };
    match mgr {
        "npm" => find(&|n| n.starts_with("nodejs")),
        "cargo" => find(&|n| {
            n.starts_with("rustup")
                || n.strip_prefix("rust")
                    .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
        }),
        "dotnet" => find(&|n| n.contains("netsdk")),
        "go" => find(&|n| n.starts_with("goprogramminglanguage")),
        "vscode" => {
            find(&|n| n.starts_with("microsoftvisualstudiocode") || n == "visualstudiocode")
        }
        "scoop" => find(&|n| n == "scoop"),
        "choco" => find(&|n| n.starts_with("chocolatey")),
        "pip" => {
            let t = tool?.trim();
            if let Some(exe) = t.strip_prefix('"').and_then(|s| s.split('"').next()) {
                // "C:\...\Python312\python.exe": the app installed in that folder.
                let dir = Path::new(exe).parent()?.to_string_lossy().to_lowercase();
                apps.iter()
                    .filter(|a| {
                        a.install_dir
                            .as_ref()
                            .is_some_and(|d| d.trim_end_matches('\\').to_lowercase() == dir)
                    })
                    .min_by_key(|a| (a.parent.is_some(), a.flags.system))
                    .map(|a| a.id.clone())
            } else {
                // "py -3.12 --user-site": Python 3.12.x
                let v = t
                    .split_whitespace()
                    .nth(1)?
                    .trim_start_matches('-')
                    .replace('.', "");
                find(&|n| n.starts_with(&format!("python{v}")))
            }
        }
        _ => None,
    }
}

fn need_why(key: &str) -> String {
    match key.split(':').collect::<Vec<_>>()[..] {
        ["dotnet", _, major] => format!(".NET {major} app that runs on it"),
        ["webview2"] => "shows its windows with it (WebView2)".into(),
        _ => "needs the Visual C++ runtime".into(),
    }
}

/// The top-level entry among several matches (a bundle over its MSI parts).
fn top<'a>(it: impl Iterator<Item = &'a App>) -> Option<&'a App> {
    it.min_by_key(|a| (a.parent.is_some(), a.flags.system))
}

/// Installed runtime apps a `needs` key (see `needs.rs`) points to.
pub fn runtime(key: &str, apps: &[App]) -> Vec<String> {
    let desktop = || {
        apps.iter()
            .filter(|a| !matches!(a.source, Source::Pkg { .. }))
    };
    let parts: Vec<&str> = key.split(':').collect();
    match parts[..] {
        ["webview2"] => {
            top(desktop().filter(|a| norm(&a.name).starts_with("microsoftedgewebview2")))
                .map(|a| a.id.clone())
                .into_iter()
                .collect()
        }
        ["dotnet", fw, major] => {
            let kind: &[&str] = match fw {
                "Microsoft.NETCore.App" => &["microsoftnetruntime", "microsoftnetcoreruntime"],
                "Microsoft.WindowsDesktop.App" => &["microsoftwindowsdesktopruntime"],
                "Microsoft.AspNetCore.App" => &["microsoftaspnetcore"],
                _ => return vec![],
            };
            let v = format!("{major}.");
            desktop()
                .filter(|a| kind.iter().any(|k| norm(&a.name).starts_with(k)))
                .filter(|a| {
                    a.version.as_deref().is_some_and(|x| x.starts_with(&v))
                        || a.name.contains(&format!(" {v}"))
                })
                .map(|a| a.id.clone())
                .collect()
        }
        _ => {
            // vc-x64 / vc-x86 / vc-arm64: the 2015-2022 (v14) redistributable of that architecture.
            let Some(arch) = key.strip_prefix("vc-") else {
                return vec![];
            };
            top(desktop().filter(|a| {
                let n = a.name.to_lowercase();
                n.contains("visual c++")
                    && (n.contains("redistributable") || n.contains("runtime"))
                    && !n.contains("debug")
                    && !n.contains("uwp")
                    && n.contains(arch)
                    && ["v14", "2015", "2017", "2019", "2022"]
                        .iter()
                        .any(|y| n.contains(y))
            }))
            .map(|a| a.id.clone())
            .into_iter()
            .collect()
        }
    }
}

/// Windows Installer dependency records: (provider key, its product code if any, dependents).
fn installer_records() -> Vec<(String, Option<String>, Vec<String>)> {
    let Ok(deps) =
        RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Classes\Installer\Dependencies")
    else {
        return vec![];
    };
    deps.enum_keys()
        .flatten()
        .filter_map(|provider| {
            let p = deps.open_subkey(&provider).ok()?;
            let code = p.get_value::<String, _>("").ok().filter(|c| !c.is_empty());
            let dependents: Vec<String> = p
                .open_subkey("Dependents")
                .ok()?
                .enum_keys()
                .flatten()
                .collect();
            Some((provider, code, dependents))
        })
        .collect()
}

/// A product that registered itself as a dependent of another (a runtime it needs). Its own bundle
/// parts are left out (they show as its children).
/// ponytail: `VS.{…}` dependents link to every installed Visual Studio; read each instance's state.json if several matter.
fn resolve_records(
    records: &[(String, Option<String>, Vec<String>)],
    apps: &[App],
) -> Vec<(String, String, String)> {
    let by_key: HashMap<String, &App> = apps
        .iter()
        .filter_map(|a| match &a.source {
            Source::Registry { key, .. } => Some((key.to_uppercase(), a)),
            _ => None,
        })
        .collect();
    let vs: Vec<&App> = apps
        .iter()
        .filter(|a| matches!(a.source, Source::Registry { .. }) && a.parent.is_none())
        .filter(|a| {
            let n = norm(&a.name);
            n.starts_with("visualstudio")
                && !n.starts_with("visualstudiocode")
                && !n.contains("installer")
        })
        .collect();
    let mut out = Vec::new();
    for (provider, code, dependents) in records {
        let used = match code.as_ref().and_then(|c| by_key.get(&c.to_uppercase())) {
            Some(a) => Some(*a),
            // Providers registered by name only, e.g. "Microsoft.VC.Redist.x64,v14.20".
            None => {
                let p = provider.to_lowercase();
                p.split_once("redist.")
                    .filter(|_| p.contains("vc.redist.") || p.contains("vc,redist."))
                    .and_then(|(_, rest)| {
                        runtime(
                            &format!("vc-{}", rest.split(',').next().unwrap_or("")),
                            apps,
                        )
                        .pop()
                    })
                    .and_then(|id| apps.iter().find(|a| a.id == id))
            }
        };
        let Some(used) = used else { continue };
        for d in dependents {
            let users: Vec<&App> = if d.to_uppercase().starts_with("VS.") {
                vs.clone()
            } else {
                by_key.get(&d.to_uppercase()).copied().into_iter().collect()
            };
            for user in users {
                if user.id != used.id && used.parent.as_deref() != Some(user.id.as_str()) {
                    out.push((
                        user.id.clone(),
                        used.id.clone(),
                        "lists it as a requirement".into(),
                    ));
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Well-known tools and the apps that call them: (tool, consumer name prefix, reason). Normalised names.
/// ponytail: hand-kept list of hard requirements and primary features; recorded launches fill the long tail.
const KNOWN: &[(&str, &str, &str)] = &[
    ("git", "githubcli", "uses Git for repositories"),
    (
        "git",
        "microsoftvisualstudiocode",
        "uses Git for source control",
    ),
    ("git", "visualstudiocode", "uses Git for source control"),
    ("git", "gitpython", "Python library that runs Git"),
    ("git", "tortoisegit", "Git client that runs Git"),
    ("git", "sourcetree", "Git client that runs Git"),
    (
        "windowssubsystemforlinux",
        "dockerdesktop",
        "runs its engine in WSL",
    ),
];

fn known(apps: &[App]) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for (tool, consumer, why) in KNOWN {
        let is_tool = |a: &&App| {
            let n = norm(&a.name);
            !matches!(a.source, Source::Pkg { .. } | Source::Wsl { .. })
                && (n == *tool || (tool.len() > 8 && n.starts_with(tool)))
        };
        let Some(t) = top(apps.iter().filter(is_tool)) else {
            continue;
        };
        for a in apps
            .iter()
            .filter(|a| a.id != t.id && norm(&a.name).starts_with(consumer))
        {
            out.push((a.id.clone(), t.id.clone(), why.to_string()));
        }
    }
    out
}
/// (used by, uses) for one app, from `edges`. One entry per app, reasons joined.
pub fn split(
    engine: &Engine,
    edges: &[(String, String, String)],
    id: &str,
) -> (Vec<Link>, Vec<Link>) {
    fn add(list: &mut Vec<Link>, engine: &Engine, other: &str, why: &str) {
        if let Some(l) = list.iter_mut().find(|l| l.id == other) {
            if !l.why.contains(why) {
                l.why = format!("{}, {why}", l.why);
            }
        } else if let Some(a) = engine.get(other) {
            list.push(Link {
                id: a.id,
                name: a.name,
                why: why.to_string(),
            });
        }
    }
    let (mut used_by, mut uses) = (Vec::new(), Vec::new());
    for (user, used, why) in edges {
        if user == used {
            continue;
        }
        if used == id {
            add(&mut used_by, engine, user, why);
        }
        if user == id {
            add(&mut uses, engine, used, why);
        }
    }
    used_by.sort_by_key(|l| l.name.to_lowercase());
    uses.sort_by_key(|l| l.name.to_lowercase());
    (used_by, uses)
}

pub fn for_app(engine: &Engine, id: &str) -> (Vec<Link>, Vec<Link>) {
    split(engine, &edges(engine), id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::recorder::Launcher;

    fn reg(name: &str, dir: Option<&str>) -> App {
        let mut a = App::new(
            Source::Registry {
                hive: "HKLM64".into(),
                key: name.into(),
            },
            name,
        );
        a.install_dir = dir.map(String::from);
        a
    }
    fn pkg(mgr: &str, name: &str, tool: Option<&str>) -> App {
        App::new(
            Source::Pkg {
                mgr: mgr.into(),
                name: name.into(),
                tool: tool.map(String::from),
            },
            name,
        )
    }

    /// Diagnostic on this PC's real cache (app must be closed): which apps get links, from which source.
    #[test]
    #[ignore]
    fn this_pc_links() {
        let dir = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("Toolshed");
        let e = crate::engine::Engine::new(dir);
        let t = std::time::Instant::now();
        crate::engine::needs::detect(&e);
        eprintln!("needs pass: {} ms", t.elapsed().as_millis());
        let mut counts: HashMap<String, Vec<String>> = HashMap::new();
        for a in e.apps.lock().unwrap().values() {
            for n in &a.needs {
                counts.entry(n.clone()).or_default().push(a.name.clone());
            }
        }
        for (k, v) in &counts {
            eprintln!("need {k}: {} e.g. {:?}", v.len(), &v[..v.len().min(6)]);
        }
        let edges = edges(&e);
        let mut by_why: HashMap<String, usize> = HashMap::new();
        for (_, _, w) in &edges {
            *by_why
                .entry(w.split(' ').take(2).collect::<Vec<_>>().join(" "))
                .or_default() += 1;
        }
        eprintln!(
            "apps={} edges={} by reason={by_why:?}",
            e.apps.lock().unwrap().len(),
            edges.len()
        );
        let mut targets: HashMap<String, usize> = HashMap::new();
        for (_, used, _) in &edges {
            *targets
                .entry(e.get(used).map(|a| a.name).unwrap_or_default())
                .or_default() += 1;
        }
        eprintln!("apps that have users: {targets:?}");
        for name in [
            "Git",
            "Microsoft Edge WebView2 Runtime",
            "@fission-ai/openspec",
        ] {
            let Some(id) = e
                .apps
                .lock()
                .unwrap()
                .values()
                .find(|a| a.name == name)
                .map(|a| a.id.clone())
            else {
                continue;
            };
            let (by, uses) = for_app(&e, &id);
            let log = e.usage.get(&id);
            eprintln!(
                "USED BY {name}: {:?}",
                by.iter()
                    .map(|l| format!("{} ({})", l.name, l.why))
                    .collect::<Vec<_>>()
            );
            eprintln!(
                "USES {name}: {:?} | launches: {:?} | started by: {:?}",
                uses.iter().map(|l| l.name.clone()).collect::<Vec<_>>(),
                log.days.values().map(|d| (d.d, d.i)).collect::<Vec<_>>(),
                log.by
                    .values()
                    .map(|l| (l.name.clone(), l.n))
                    .collect::<Vec<_>>()
            );
        }
        eprintln!(
            "recorded launchers: {:?}",
            e.usage
                .app_launchers()
                .iter()
                .map(|(c, l)| (e.get(c).map(|a| a.name), l.name.clone(), l.n))
                .collect::<Vec<_>>()
        );
        let names: Vec<String> = e
            .apps
            .lock()
            .unwrap()
            .values()
            .filter(|a| {
                let n = norm(&a.name);
                [
                    "git",
                    "python",
                    "java",
                    "jdk",
                    "visualstudiocode",
                    "dotnet",
                    "net",
                    "visualc",
                    "powershell",
                    "docker",
                    "wsl",
                    "rust",
                    "go",
                ]
                .iter()
                .any(|k| {
                    n.starts_with(k)
                        || n.contains("visualc")
                        || n.contains("netsdk")
                        || n.contains("netruntime")
                })
            })
            .map(|a| {
                format!(
                    "{} [{}] dir={:?} exes={:?}",
                    a.name,
                    a.source.scanner(),
                    a.install_dir,
                    a.exes
                )
            })
            .collect();
        for n in names.iter().take(40) {
            eprintln!("  {n}");
        }
    }

    #[test]
    fn package_hosts() {
        let node = reg("Node.js", None);
        let rustdesk = reg("RustDesk", None);
        let rustup = reg("Rustup: the Rust toolchain installer", None);
        let py = reg("Python 3.12.4 (64-bit)", Some(r"C:\Python312"));
        let mut py_part = reg(
            "Python 3.12.4 Core Interpreter (64-bit)",
            Some(r"C:\Python312"),
        );
        py_part.parent = Some(py.id.clone());
        let apps = vec![rustdesk, py_part, node.clone(), rustup.clone(), py.clone()];
        assert_eq!(host("npm", None, &apps), Some(node.id));
        assert_eq!(host("cargo", None, &apps), Some(rustup.id), "not RustDesk");
        assert_eq!(
            host("pip", Some(r#""C:\Python312\python.exe""#), &apps),
            Some(py.id.clone()),
            "top-level entry, not its part"
        );
        assert_eq!(
            host("pip", Some("py -3.12 --user-site"), &apps),
            Some(py.id)
        );
        assert_eq!(host("go", None, &apps), None);
    }

    #[test]
    fn used_by_and_uses() {
        let e = crate::engine::tests::temp_engine();
        let node = reg("Node.js", None);
        let ts = pkg("npm", "typescript", None);
        let code = reg("Microsoft Visual Studio Code", None);
        let mut store = App::new(
            Source::Appx {
                family: "WhatsApp_x".into(),
                full_name: "WhatsApp_x".into(),
            },
            "WhatsApp",
        );
        let fw = App::new(
            Source::Appx {
                family: "VCLibs_1_x64".into(),
                full_name: "VCLibs_1_x64".into(),
            },
            "VCLibs",
        );
        store.uses = vec![fw.id.clone()];
        for a in [&node, &ts, &code, &store, &fw] {
            e.upsert(a.clone());
        }
        e.usage.launch(
            &node.id,
            1_800_000_000,
            false,
            Some(Launcher {
                name: code.name.clone(),
                id: Some(code.id.clone()),
                ..Default::default()
            }),
        );

        let (used_by, uses) = for_app(&e, &node.id);
        let names: Vec<&str> = used_by.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, vec!["Microsoft Visual Studio Code", "typescript"]);
        assert!(used_by[0].why.contains("started it once"));
        assert!(uses.is_empty());
        assert_eq!(for_app(&e, &ts.id).1[0].name, "Node.js");
        assert_eq!(for_app(&e, &fw.id).0[0].name, "WhatsApp");
    }

    #[test]
    fn runtime_keys_and_records() {
        let vc = reg(
            "Microsoft Visual C++ v14 Redistributable (x64) - 14.50.35719",
            None,
        );
        let mut vc_part = reg(
            "Microsoft Visual C++ 2022 X64 Minimum Runtime - 14.50.35719",
            None,
        );
        vc_part.parent = Some(vc.id.clone());
        let old_vc = reg(
            "Microsoft Visual C++ 2013 Redistributable (x64) - 12.0.40664",
            None,
        );
        let mut net8 = reg("Microsoft .NET Runtime - 8.0.34 (x64)", None);
        net8.version = Some("8.0.34".into());
        let mut desk6 = reg("Microsoft Windows Desktop Runtime - 6.0.36 (x64)", None);
        desk6.version = Some("6.0.36".into());
        let wv = reg("Microsoft Edge WebView2 Runtime", None);
        let vs = reg("Visual Studio Build Tools 2022", None);
        let code = reg("Microsoft Visual Studio Code (User)", None);
        let apps = vec![
            vc_part.clone(),
            old_vc,
            vc.clone(),
            net8.clone(),
            desk6,
            wv.clone(),
            vs.clone(),
            code,
        ];
        assert_eq!(
            runtime("vc-x64", &apps),
            [vc.id.clone()],
            "top-level v14 bundle, not its part or 2013"
        );
        assert!(runtime("vc-x86", &apps).is_empty());
        assert_eq!(runtime("dotnet:Microsoft.NETCore.App:8", &apps), [net8.id]);
        assert!(
            runtime("dotnet:Microsoft.WindowsDesktop.App:8", &apps).is_empty(),
            "6 does not serve 8"
        );
        assert_eq!(runtime("webview2", &apps), [wv.id]);

        let records = vec![
            (
                "Microsoft.VC.Redist.x64,v14.20".to_string(),
                None,
                vec!["VS.{AEF703B8-D2CC-4343-915C-F54A30B90937}".to_string()],
            ),
            // The bundle's own part: shown as its child, not a "used by".
            (
                "VC,redist.x64,amd64,14.50,bundle".to_string(),
                Some(vc_part.id.clone()),
                vec![vc.id.clone()],
            ),
        ];
        let e = resolve_records(&records, &apps);
        assert_eq!(
            e,
            [(vs.id, vc.id, "lists it as a requirement".to_string())],
            "VS, not VS Code; bundle part skipped"
        );
    }

    #[test]
    fn known_integrations() {
        let e = crate::engine::tests::temp_engine();
        let git = reg("Git", Some(r"C:\Program Files\Git"));
        let gh = reg("GitHub CLI", None);
        let gp = pkg("pip", "gitpython", None);
        let gp2 = pkg("pip", "git_python", None);
        let other = reg("GitKraken", None);
        for a in [&git, &gh, &gp, &gp2, &other] {
            e.upsert(a.clone());
        }
        let names: Vec<String> = for_app(&e, &git.id).0.into_iter().map(|l| l.name).collect();
        assert_eq!(names, ["git_python", "GitHub CLI", "gitpython"]);
        assert!(for_app(&e, &gh.id).0.is_empty(), "GitHub CLI is not Git");
    }
}
