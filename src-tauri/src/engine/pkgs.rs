//! Tier 3: package managers, read from their own files (never by running their CLIs).

use super::{App, ScanCtx, Scanner, Size, Source, UninstallKind};
use std::path::{Path, PathBuf};

pub struct Pkg {
    mgr: &'static str,
    scan: fn(&ScanCtx) -> Result<(), String>,
}

impl Scanner for Pkg {
    fn tier(&self) -> u8 {
        3
    }
    fn source(&self) -> &'static str {
        self.mgr
    }
    fn scan(&self, ctx: &ScanCtx) -> Result<(), String> {
        (self.scan)(ctx)
    }
}

pub fn all() -> Vec<Box<dyn Scanner>> {
    [
        Pkg {
            mgr: "npm",
            scan: |c| npm(c, &npm_root()),
        },
        Pkg {
            mgr: "pip",
            scan: pip,
        },
        Pkg {
            mgr: "cargo",
            scan: |c| cargo(c, &home().join(".cargo")),
        },
        Pkg {
            mgr: "scoop",
            scan: |c| {
                scoop(
                    c,
                    &[home().join("scoop"), PathBuf::from(r"C:\ProgramData\scoop")],
                )
            },
        },
        Pkg {
            mgr: "choco",
            scan: |c| choco(c, Path::new(r"C:\ProgramData\chocolatey")),
        },
        Pkg {
            mgr: "dotnet",
            scan: |c| dotnet(c, &home().join(r".dotnet\tools\.store")),
        },
        Pkg {
            mgr: "go",
            scan: |c| go(c, &go_bin()),
        },
        Pkg {
            mgr: "vscode",
            scan: |c| vscode(c, &home().join(r".vscode\extensions")),
        },
    ]
    .into_iter()
    .map(|p| Box::new(p) as Box<dyn Scanner>)
    .collect()
}

pub fn home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn env_path(var: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_default()
}

/// Root folders of every package manager (for the watcher and the portable-tool exclude list).
pub fn roots() -> Vec<(&'static str, PathBuf)> {
    vec![
        ("npm", npm_root().join("node_modules")),
        ("cargo", home().join(".cargo")),
        ("scoop", home().join(r"scoop\apps")),
        ("choco", PathBuf::from(r"C:\ProgramData\chocolatey\lib")),
        ("dotnet", home().join(r".dotnet\tools")),
        ("go", go_bin()),
        ("vscode", home().join(r".vscode\extensions")),
        ("pip", env_path("APPDATA").join("Python")),
    ]
}

/// Modified time of a folder in seconds; a folder's time changes when entries are added or removed.
fn stamp(p: &Path) -> Option<u64> {
    let m = std::fs::metadata(p).ok()?.modified().ok()?;
    Some(m.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos() as u64)
}

/// If the folder is unchanged since the last scan, keeps all entries of the source and returns true.
fn skip_if_unchanged(ctx: &ScanCtx, key: &str, dirs: &[&Path]) -> bool {
    let s = dirs
        .iter()
        .map(|d| stamp(d).unwrap_or(0))
        .fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(b));
    let has_entries = ctx
        .engine
        .apps
        .lock()
        .unwrap()
        .values()
        .any(|a| a.source.scanner() == ctx.source);
    if ctx.unchanged(key, s) && has_entries {
        ctx.keep_all();
        return true;
    }
    false
}

fn pkg(
    mgr: &str,
    name: &str,
    version: Option<String>,
    dir: Option<&Path>,
    tool: Option<String>,
) -> App {
    let mut a = App::new(
        Source::Pkg {
            mgr: mgr.into(),
            name: name.into(),
            tool,
        },
        name,
    );
    a.version = version;
    a.publisher = Some(mgr.into());
    a.install_dir = dir.map(|d| d.to_string_lossy().to_string());
    a.uninstall = UninstallKind::PkgMgr;
    if let Some(d) = dir {
        if let Ok(m) = std::fs::metadata(d) {
            a.installed = m
                .created()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64);
        }
    }
    a
}

fn json(p: &Path) -> Option<serde_json::Value> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

// ---- npm ----

pub fn npm_root() -> PathBuf {
    if let Ok(rc) = std::fs::read_to_string(home().join(".npmrc")) {
        for line in rc.lines() {
            if let Some(v) = line.trim().strip_prefix("prefix=") {
                return PathBuf::from(v.trim());
            }
        }
    }
    env_path("APPDATA").join("npm")
}

pub fn npm(ctx: &ScanCtx, prefix: &Path) -> Result<(), String> {
    let nm = prefix.join("node_modules");
    if !nm.exists() || skip_if_unchanged(ctx, "npm", &[&nm]) {
        return Ok(());
    }
    let mut dirs = Vec::new();
    for e in std::fs::read_dir(&nm).map_err(|e| e.to_string())?.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.starts_with('.') {
            continue;
        }
        if n.starts_with('@') {
            for s in std::fs::read_dir(e.path()).into_iter().flatten().flatten() {
                dirs.push((format!("{n}/{}", s.file_name().to_string_lossy()), s.path()));
            }
        } else {
            dirs.push((n, e.path()));
        }
    }
    for (name, dir) in dirs {
        let v =
            json(&dir.join("package.json")).and_then(|j| j["version"].as_str().map(String::from));
        let mut a = pkg("npm", &name, v, Some(&dir), None);
        a.flags.protected = name == "npm" || name == "corepack";
        ctx.emit(a);
    }
    Ok(())
}

// ---- pip ----

fn pip(ctx: &ScanCtx) -> Result<(), String> {
    // System Pythons found in tier 1 (registry) plus per-user site-packages.
    let mut sites: Vec<(PathBuf, String)> = Vec::new();
    for a in ctx.engine.apps.lock().unwrap().values() {
        if a.name.starts_with("Python 3") && matches!(a.source, Source::Registry { .. }) {
            if let Some(d) = &a.install_dir {
                let py = Path::new(d).join("python.exe");
                if py.exists() {
                    sites.push((
                        Path::new(d).join(r"Lib\site-packages"),
                        format!("\"{}\"", py.display()),
                    ));
                }
            }
        }
    }
    for base in [
        env_path("APPDATA").join("Python"),
        env_path("LOCALAPPDATA").join(r"Programs\Python"),
    ] {
        for e in std::fs::read_dir(&base).into_iter().flatten().flatten() {
            let v = e.file_name().to_string_lossy().to_string(); // Python312
            let site = e.path().join("site-packages");
            let lib_site = e.path().join(r"Lib\site-packages");
            if let Some(ver) = v
                .strip_prefix("Python")
                .filter(|s| s.len() >= 2 && s.chars().all(|c| c.is_ascii_digit()))
            {
                let launcher = format!("py -{}.{}", &ver[..1], &ver[1..]);
                if site.exists() {
                    sites.push((site, format!("{launcher} --user-site")));
                } else if lib_site.exists() {
                    sites.push((lib_site, launcher));
                }
            }
        }
    }
    sites.sort();
    sites.dedup_by(|a, b| a.0 == b.0);
    let dirs: Vec<&Path> = sites.iter().map(|s| s.0.as_path()).collect();
    if sites.is_empty() || skip_if_unchanged(ctx, "pip", &dirs) {
        return Ok(());
    }
    for (site, tool) in &sites {
        pip_site(ctx, site, tool);
    }
    Ok(())
}

pub fn pip_site(ctx: &ScanCtx, site: &Path, tool: &str) {
    for e in std::fs::read_dir(site).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        let Some(stem) = n.strip_suffix(".dist-info") else {
            continue;
        };
        let Some((name, ver)) = stem.rsplit_once('-') else {
            continue;
        };
        let mut a = pkg(
            "pip",
            name,
            Some(ver.to_string()),
            Some(&e.path()),
            Some(tool.to_string()),
        );
        a.flags.protected = matches!(name.to_lowercase().as_str(), "pip" | "setuptools");
        ctx.emit(a);
    }
}

// ---- cargo ----

pub fn cargo(ctx: &ScanCtx, cargo_home: &Path) -> Result<(), String> {
    let f = cargo_home.join(".crates2.json");
    if !f.exists() || skip_if_unchanged(ctx, "cargo", &[&f]) {
        return Ok(());
    }
    let j = json(&f).ok_or("unreadable .crates2.json")?;
    let bin = cargo_home.join("bin");
    for (k, v) in j["installs"].as_object().into_iter().flatten() {
        let mut parts = k.split(' ');
        let (Some(name), ver) = (parts.next(), parts.next()) else {
            continue;
        };
        let mut a = pkg("cargo", name, ver.map(String::from), None, None);
        a.exes = v["bins"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|b| b.as_str())
            .map(|b| bin.join(b).to_string_lossy().to_string())
            .collect();
        a.size = Size::Estimated(
            a.exes
                .iter()
                .filter_map(|e| std::fs::metadata(e).ok())
                .map(|m| m.len())
                .sum(),
        );
        ctx.emit(a);
    }
    Ok(())
}

// ---- scoop ----

pub fn scoop(ctx: &ScanCtx, roots: &[PathBuf]) -> Result<(), String> {
    let apps: Vec<PathBuf> = roots
        .iter()
        .map(|r| r.join("apps"))
        .filter(|p| p.exists())
        .collect();
    let refs: Vec<&Path> = apps.iter().map(|p| p.as_path()).collect();
    if apps.is_empty() || skip_if_unchanged(ctx, "scoop", &refs) {
        return Ok(());
    }
    for dir in &apps {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let cur = e.path().join("current");
            let m = json(&cur.join("manifest.json"));
            let mut a = pkg(
                "scoop",
                &name,
                m.as_ref()
                    .and_then(|j| j["version"].as_str().map(String::from)),
                Some(&cur),
                None,
            );
            a.flags.protected = name == "scoop";
            ctx.emit(a);
        }
    }
    Ok(())
}

// ---- chocolatey ----

pub fn choco(ctx: &ScanCtx, root: &Path) -> Result<(), String> {
    let lib = root.join("lib");
    if !lib.exists() || skip_if_unchanged(ctx, "choco", &[&lib]) {
        return Ok(());
    }
    for e in std::fs::read_dir(&lib)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let id = e.file_name().to_string_lossy().to_string();
        let nuspec =
            std::fs::read_to_string(e.path().join(format!("{id}.nuspec"))).unwrap_or_default();
        let tag = |t: &str| {
            nuspec
                .split(&format!("<{t}>"))
                .nth(1)
                .and_then(|s| s.split(&format!("</{t}>")).next())
                .map(|s| s.trim().to_string())
        };
        let mut a = pkg("choco", &id, tag("version"), Some(&e.path()), None);
        if let Some(t) = tag("title") {
            a.name = t;
        }
        a.flags.protected = id.eq_ignore_ascii_case("chocolatey");
        ctx.emit(a);
    }
    Ok(())
}

// ---- dotnet tools ----

pub fn dotnet(ctx: &ScanCtx, store: &Path) -> Result<(), String> {
    if !store.exists() || skip_if_unchanged(ctx, "dotnet", &[store]) {
        return Ok(());
    }
    for e in std::fs::read_dir(store)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let ver = std::fs::read_dir(e.path())
            .into_iter()
            .flatten()
            .flatten()
            .map(|v| v.file_name().to_string_lossy().to_string())
            .find(|v| !v.starts_with('.'));
        ctx.emit(pkg("dotnet", &name, ver, Some(&e.path()), None));
    }
    Ok(())
}

// ---- go ----

pub fn go_bin() -> PathBuf {
    std::env::var_os("GOBIN")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("GOPATH").map(|p| PathBuf::from(p).join("bin")))
        .unwrap_or_else(|| home().join(r"go\bin"))
}

pub fn go(ctx: &ScanCtx, bin: &Path) -> Result<(), String> {
    if !bin.exists() || skip_if_unchanged(ctx, "go", &[bin]) {
        return Ok(());
    }
    for e in std::fs::read_dir(bin).map_err(|e| e.to_string())?.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        let Some(stem) = n.strip_suffix(".exe") else {
            continue;
        };
        let mut a = pkg("go", stem, None, None, None);
        a.exes = vec![e.path().to_string_lossy().to_string()];
        a.size = Size::Estimated(e.metadata().map(|m| m.len()).unwrap_or(0));
        a.uninstall = UninstallKind::Recycle;
        ctx.emit(a);
    }
    Ok(())
}

// ---- VS Code extensions ----

pub fn vscode(ctx: &ScanCtx, ext_dir: &Path) -> Result<(), String> {
    let f = ext_dir.join("extensions.json");
    if !f.exists() || skip_if_unchanged(ctx, "vscode", &[&f]) {
        return Ok(());
    }
    let j = json(&f).ok_or("unreadable extensions.json")?;
    for x in j.as_array().into_iter().flatten() {
        let Some(id) = x["identifier"]["id"].as_str() else {
            continue;
        };
        let dir = x["relativeLocation"].as_str().map(|r| ext_dir.join(r));
        let mut a = pkg(
            "vscode",
            id,
            x["version"].as_str().map(String::from),
            dir.as_deref(),
            None,
        );
        a.publisher = id.split('.').next().map(String::from);
        ctx.emit(a);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::temp_engine;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    fn fixture(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("toolshed-fx-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn names(e: &crate::engine::Engine, mgr: &str) -> Vec<String> {
        let mut v: Vec<String> = e
            .apps
            .lock()
            .unwrap()
            .values()
            .filter(|a| a.source.scanner() == mgr)
            .map(|a| format!("{}@{}", a.name, a.version.clone().unwrap_or_default()))
            .collect();
        v.sort();
        v
    }

    #[test]
    fn npm_fixture() {
        let root = fixture("npm");
        for (dir, v) in [
            ("node_modules/typescript", "5.4.0"),
            ("node_modules/@vue/cli", "5.0.8"),
        ] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
            std::fs::write(
                root.join(dir).join("package.json"),
                format!(r#"{{"version":"{v}"}}"#),
            )
            .unwrap();
        }
        let e = temp_engine();
        let ctx = ScanCtx::new(&e, "npm", Arc::new(AtomicBool::new(false)));
        npm(&ctx, &root).unwrap();
        assert_eq!(names(&e, "npm"), vec!["@vue/cli@5.0.8", "typescript@5.4.0"]);
    }

    #[test]
    fn cargo_fixture() {
        let root = fixture("cargo");
        std::fs::write(
            root.join(".crates2.json"),
            r#"{"installs":{"ripgrep 14.1.0 (registry+https://x)":{"bins":["rg.exe"]}}}"#,
        )
        .unwrap();
        let e = temp_engine();
        let ctx = ScanCtx::new(&e, "cargo", Arc::new(AtomicBool::new(false)));
        cargo(&ctx, &root).unwrap();
        assert_eq!(names(&e, "cargo"), vec!["ripgrep@14.1.0"]);
    }

    #[test]
    fn scoop_choco_vscode_pip_fixtures() {
        let root = fixture("misc");
        std::fs::create_dir_all(root.join("scoop/apps/fzf/current")).unwrap();
        std::fs::write(
            root.join("scoop/apps/fzf/current/manifest.json"),
            r#"{"version":"0.50"}"#,
        )
        .unwrap();
        std::fs::create_dir_all(root.join("choco/lib/git")).unwrap();
        std::fs::write(
            root.join("choco/lib/git/git.nuspec"),
            "<package><metadata><version>2.45</version><title>Git</title></metadata></package>",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("code")).unwrap();
        std::fs::write(root.join("code/extensions.json"), r#"[{"identifier":{"id":"rust-lang.rust-analyzer"},"version":"0.3","relativeLocation":"ra"}]"#).unwrap();
        std::fs::create_dir_all(root.join("site/requests-2.31.0.dist-info")).unwrap();
        let e = temp_engine();
        let c = Arc::new(AtomicBool::new(false));
        scoop(&ScanCtx::new(&e, "scoop", c.clone()), &[root.join("scoop")]).unwrap();
        choco(&ScanCtx::new(&e, "choco", c.clone()), &root.join("choco")).unwrap();
        vscode(&ScanCtx::new(&e, "vscode", c.clone()), &root.join("code")).unwrap();
        pip_site(&ScanCtx::new(&e, "pip", c), &root.join("site"), "py -3.12");
        assert_eq!(names(&e, "scoop"), vec!["fzf@0.50"]);
        assert_eq!(names(&e, "choco"), vec!["Git@2.45"]);
        assert_eq!(names(&e, "vscode"), vec!["rust-lang.rust-analyzer@0.3"]);
        assert_eq!(names(&e, "pip"), vec!["requests@2.31.0"]);
    }

    #[test]
    fn missing_managers_are_silent() {
        let e = temp_engine();
        let ctx = ScanCtx::new(&e, "npm", Arc::new(AtomicBool::new(false)));
        assert!(npm(&ctx, Path::new(r"C:\definitely\missing")).is_ok());
        assert!(go(&ctx, Path::new(r"C:\definitely\missing")).is_ok());
    }
}
