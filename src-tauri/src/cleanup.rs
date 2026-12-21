//! Cleanup: protected list, uninstall plan, serial uninstall queue, verify, log, leftovers.

use crate::engine::{norm, App, Engine, Ev, Size, Source};
use crate::helper_ipc::Elevation;
use common::protocol::{Req, Resp};
use serde::Serialize;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Runtimes, drivers and system parts that break other software when removed.
const PROTECTED: &[&str] = &[
    "microsoft visual c++",
    "microsoft .net",
    ".net runtime",
    ".net desktop runtime",
    "asp.net core",
    "windows sdk",
    "windows software development kit",
    "webview2",
    "microsoft edge",
    "app installer",
    "microsoft update health",
    "windows driver",
    "directx",
    "nvidia graphics driver",
    "nvidia physx",
    "realtek",
    "intel(r) management engine",
    "intel(r) serial io",
    "intel(r) chipset",
    "amd chipset",
    "amd software",
    "microsoft gameinput",
    "windows pc health check",
    "microsoft windows desktop runtime",
    "vs_",
    "vcredist",
    "microsoft odbc driver",
    "microsoft ole db driver",
];

pub fn is_protected(app: &App) -> bool {
    let n = app.name.to_lowercase();
    app.flags.system || PROTECTED.iter().any(|p| n.contains(p))
}

/// Why this app may not be removed now, or None. Company-managed: never, in any mode.
/// Protected: only in Pro mode and after the user unlocked it.
pub fn block(engine: &Engine, a: &App) -> Option<String> {
    if a.flags.managed {
        return Some(engine.company.lock().unwrap().reason());
    }
    if a.flags.protected && !(a.unlocked && engine.pro()) {
        return Some("Protected: runtime, driver or system component.".into());
    }
    None
}

#[derive(Serialize)]
pub struct PlanItem {
    id: String,
    name: String,
    size: u64,
    warning: Option<String>,
}

#[derive(Serialize)]
pub struct Plan {
    items: Vec<PlanItem>,
    blocked: Vec<PlanItem>,
    total: u64,
    restore_point: bool,
}

fn size_of(a: &App) -> u64 {
    match a.size {
        Size::Measured(s) | Size::Estimated(s) => s,
        Size::Unknown => 0,
    }
}

fn machine_wide(a: &App) -> bool {
    matches!(&a.source, Source::Registry { hive, .. } if hive != "HKCU")
        || matches!(&a.source, Source::Pkg { mgr, .. } if mgr == "choco")
}

pub fn plan(engine: &Engine, ids: &[String]) -> Plan {
    let mut items = Vec::new();
    let mut blocked = Vec::new();
    let edges = crate::engine::links::edges(engine);
    for id in ids {
        let Some(a) = engine.get(id) else { continue };
        let mut warning: Option<String> = if a.flags.destructive {
            Some("Deletes everything stored inside this distro.".into())
        } else if a.uninstall == crate::engine::UninstallKind::Interactive {
            Some("Opens its own uninstaller window.".into())
        } else if a.uninstall == crate::engine::UninstallKind::None {
            Some("No uninstall command registered.".into())
        } else {
            None
        };
        // Apps that depend on it and are not being removed with it.
        let users: Vec<String> = crate::engine::links::split(engine, &edges, id)
            .0
            .into_iter()
            .filter(|l| !ids.contains(&l.id))
            .map(|l| l.name)
            .collect();
        if !users.is_empty() {
            let mut w = format!(
                "Used by {}",
                users.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
            );
            if users.len() > 3 {
                w += &format!(" and {} more", users.len() - 3);
            }
            w.push('.');
            warning = Some(match warning {
                Some(x) => format!("{w} {x}"),
                None => w,
            });
        }
        let item = PlanItem {
            id: a.id.clone(),
            name: a.name.clone(),
            size: size_of(&a),
            warning,
        };
        if let Some(why) = block(engine, &a) {
            blocked.push(PlanItem {
                warning: Some(why),
                ..item
            });
        } else {
            items.push(item);
        }
    }
    let machine = ids
        .iter()
        .filter_map(|id| engine.get(id))
        .filter(|a| machine_wide(a) && block(engine, a).is_none())
        .count();
    Plan {
        total: items.iter().map(|i| i.size).sum(),
        restore_point: machine > 1,
        items,
        blocked,
    }
}

#[derive(Default)]
pub struct Queue {
    items: Mutex<VecDeque<String>>,
    running: AtomicBool,
    cancel: Mutex<Arc<AtomicBool>>,
}

fn queue_ev(engine: &Engine, a: &App, state: &str, msg: Option<String>) {
    engine.send(Ev::Queue {
        id: a.id.clone(),
        name: a.name.clone(),
        state: state.into(),
        msg,
    });
}

impl Queue {
    pub fn start(self: &Arc<Self>, engine: Arc<Engine>, elev: Arc<Elevation>, ids: Vec<String>) {
        {
            let mut q = self.items.lock().unwrap();
            for id in ids {
                if let Some(a) = engine.get(&id) {
                    if let Some(why) = block(&engine, &a) {
                        queue_ev(&engine, &a, "skipped", Some(why));
                        continue;
                    }
                    queue_ev(&engine, &a, "waiting", None);
                    q.push_back(id);
                }
            }
        }
        if self.running.swap(true, Ordering::SeqCst) {
            return; // already processing; new items were appended
        }
        *self.cancel.lock().unwrap() = Arc::new(AtomicBool::new(false));
        let me = self.clone();
        std::thread::spawn(move || {
            loop {
                let next = me.items.lock().unwrap().pop_front();
                let Some(id) = next else { break };
                let cancel = me.cancel.lock().unwrap().clone();
                if let Some(a) = engine.get(&id) {
                    run_item(&engine, &elev, &a, &cancel);
                }
            }
            me.running.store(false, Ordering::SeqCst);
        });
    }

    /// The running item finishes; the rest are skipped.
    pub fn cancel(&self, engine: &Engine) {
        self.cancel.lock().unwrap().store(true, Ordering::Relaxed);
        for id in self.items.lock().unwrap().drain(..) {
            if let Some(a) = engine.get(&id) {
                queue_ev(engine, &a, "skipped", Some("cancelled".into()));
            }
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

/// Outcome of running the removal command: (exit code, timed out, how it was run).
type Ran = Result<(Option<i32>, bool, String), String>;

fn run_item(engine: &Arc<Engine>, elev: &Elevation, a: &App, cancel: &Arc<AtomicBool>) {
    queue_ev(engine, a, "running", None);
    let ran = remove(engine, elev, a, cancel);
    let (state, msg, how) = match ran {
        Err(e) => ("failed", Some(e), String::new()),
        Ok((_, true, how)) => ("failed", Some("timed out".into()), how),
        Ok((code, false, how)) => {
            if still_installed(engine, a) {
                (
                    "failed",
                    Some(format!(
                        "still installed{}",
                        code.map(|c| format!(" (exit code {c})"))
                            .unwrap_or_default()
                    )),
                    how,
                )
            } else if matches!(code, Some(3010) | Some(1641)) {
                ("done", Some("restart needed".into()), how)
            } else {
                ("done", None, how)
            }
        }
    };
    queue_ev(engine, a, state, msg.clone());
    engine.cache.add_log(
        now_ms(),
        &serde_json::json!({
            "at": now_ms() / 1000, "id": a.id, "name": a.name, "version": a.version,
            "source": a.source.scanner(), "how": how, "result": state, "msg": msg,
        }),
    );
    if state == "done" {
        let folders = leftovers(engine, a, &elev.profile);
        if !folders.is_empty() {
            engine.send(Ev::Leftovers {
                app: a.clone(),
                folders,
            });
        }
    }
}

fn on_path(cmd: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|d| {
        ["exe", "cmd", "bat"]
            .iter()
            .any(|x| d.join(format!("{cmd}.{x}")).exists())
    })
}

fn local(engine: &Engine, a: &App, cmd: &str, cancel: &AtomicBool) -> Ran {
    let r = common::uninstall::run(cmd, common::uninstall::DEFAULT_TIMEOUT, cancel, |on| {
        queue_ev(engine, a, if on { "input" } else { "running" }, None)
    })
    .map_err(|e| e.to_string())?;
    Ok((r.code, r.timed_out, cmd.to_string()))
}

fn via_helper(engine: &Engine, elev: &Elevation, a: &App, req: Req) -> Ran {
    let h = elev.get(engine).map_err(|e| {
        if e == "declined" {
            "needs admin: use Open vendor uninstaller".to_string()
        } else {
            e
        }
    })?;
    let r = h
        .request(&req, |r| {
            if let Resp::NeedsInput { on } = r {
                queue_ev(engine, a, if *on { "input" } else { "running" }, None);
            }
        })
        .map_err(|e| e.to_string())?;
    match r {
        Resp::Finished { code, timed_out } => Ok((code, timed_out, "elevated helper".into())),
        Resp::Err { msg } => Err(msg),
        _ => Err("unexpected helper reply".into()),
    }
}

fn op_id() -> u64 {
    now_ms()
}

fn remove(engine: &Engine, elev: &Elevation, a: &App, cancel: &AtomicBool) -> Ran {
    match &a.source {
        Source::Registry { hive, key } => {
            if hive == "HKCU" {
                let k = crate::engine::registry::open_hive("HKCU")
                    .and_then(|r| r.open_subkey(key).ok())
                    .ok_or("not installed")?;
                let (cmd, _) = common::uninstall::command_for(&k).ok_or("no uninstall command")?;
                match local(engine, a, &cmd, cancel) {
                    // ERROR_ELEVATION_REQUIRED: the uninstaller asks for admin.
                    Err(e) if e.contains("740") => via_helper(
                        engine,
                        elev,
                        a,
                        Req::Uninstall {
                            op: op_id(),
                            hive: hive.clone(),
                            key: key.clone(),
                        },
                    ),
                    r => r,
                }
            } else {
                via_helper(
                    engine,
                    elev,
                    a,
                    Req::Uninstall {
                        op: op_id(),
                        hive: hive.clone(),
                        key: key.clone(),
                    },
                )
            }
        }
        Source::Appx { full_name, .. } => crate::engine::appx::remove(full_name)
            .map(|_| (Some(0), false, "PackageManager".into())),
        Source::Wsl { name } => {
            if !common::is_safe_pkg_name(name) {
                return Err("unexpected distro name".into());
            }
            local(engine, a, &format!("wsl.exe --unregister {name}"), cancel)
        }
        Source::Portable { path } => {
            common::recycle(path).map(|_| (Some(0), false, "Recycle Bin".into()))
        }
        Source::Pkg { mgr, name, tool } => {
            if !common::is_safe_pkg_name(name) {
                return Err("unexpected package name".into());
            }
            let (bin, cmd) = match mgr.as_str() {
                "npm" => ("npm", format!("cmd.exe /c npm uninstall -g {name}")),
                "cargo" => ("cargo", format!("cargo.exe uninstall {name}")),
                "scoop" => ("scoop", format!("cmd.exe /c scoop uninstall {name}")),
                "dotnet" => ("dotnet", format!("dotnet.exe tool uninstall -g {name}")),
                "vscode" => (
                    "code",
                    format!("cmd.exe /c code --uninstall-extension {name}"),
                ),
                "pip" => {
                    let tool = tool.clone().ok_or("no Python found for this package")?;
                    let py = tool.trim_end_matches(" --user-site");
                    let bin = if py.starts_with("py ") { "py" } else { "" };
                    (bin, format!("{py} -m pip uninstall -y {name}"))
                }
                "go" => {
                    let exe = a.exes.first().ok_or("no file")?;
                    return common::recycle(exe).map(|_| (Some(0), false, "Recycle Bin".into()));
                }
                "choco" => {
                    return via_helper(
                        engine,
                        elev,
                        a,
                        Req::ChocoUninstall {
                            op: op_id(),
                            id: name.clone(),
                        },
                    )
                }
                _ => return Err("unknown package manager".into()),
            };
            if !bin.is_empty() && !on_path(bin) {
                return Err(format!("{bin} is not available"));
            }
            local(engine, a, &cmd, cancel)
        }
    }
}

/// Re-reads the app's source and reports whether it is still there.
fn still_installed(engine: &Engine, a: &App) -> bool {
    let present = match &a.source {
        Source::Portable { path } => Path::new(path).exists(),
        Source::Pkg { mgr, .. } if mgr == "go" => {
            a.exes.first().is_some_and(|e| Path::new(e).exists())
        }
        Source::Registry { hive, key } => {
            crate::engine::registry::open_hive(hive).is_some_and(|r| r.open_subkey(key).is_ok())
        }
        s => {
            engine.rescan_source(s.scanner());
            return engine.get(&a.id).is_some();
        }
    };
    if !present {
        engine.remove(&a.id);
    }
    present
}

/// A folder name (normalised) that belongs to an app name (normalised): equal, or a prefix of 4+ chars.
pub fn name_matches(folder: &str, name: &str) -> bool {
    folder.len() >= 3 && (folder == name || (folder.len() >= 4 && name.starts_with(folder)))
}

/// Folders an uninstalled app may have left behind. Listed for the user; never deleted automatically.
pub fn leftovers(engine: &Engine, a: &App, profile: &str) -> Vec<(String, u64)> {
    let name = norm(&a.name);
    let publisher = a.publisher.as_deref().map(norm).unwrap_or_default();
    let others = engine.apps.lock().unwrap();
    let publisher_shared = others.values().any(|o| {
        o.id != a.id && o.publisher.as_deref().map(norm).as_deref() == Some(publisher.as_str())
    });
    let used_dirs: Vec<String> = others
        .values()
        .filter(|o| o.id != a.id)
        .filter_map(|o| o.install_dir.as_ref().map(|d| d.to_lowercase()))
        .collect();
    drop(others);

    let deep = engine.leftover_folders.lock().unwrap().clone();
    let candidates: Vec<(String, Option<u64>)> = if deep.is_empty() {
        common::leftover_roots(profile)
            .iter()
            .flat_map(|r| {
                std::fs::read_dir(r)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|e| e.path().is_dir())
                    .map(|e| (e.path().to_string_lossy().to_string(), None))
            })
            .collect()
    } else {
        deep.into_iter().map(|(p, s)| (p, Some(s))).collect()
    };
    let mut out: Vec<(String, u64)> = Vec::new();
    let mut push = |p: String, s: Option<u64>| {
        let lower = p.to_lowercase();
        if Path::new(&p).exists()
            && common::is_safe_leftover(&p, profile)
            && !used_dirs
                .iter()
                .any(|d| d == &lower || d.starts_with(&format!("{lower}\\")))
            && !out.iter().any(|(x, _)| x.eq_ignore_ascii_case(&p))
        {
            let size = s.unwrap_or_else(|| {
                jwalk::WalkDir::new(&p)
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e.metadata().ok())
                    .filter(|m| m.is_file())
                    .map(|m| m.len())
                    .sum()
            });
            out.push((p, size));
        }
    };
    if let Some(d) = &a.install_dir {
        push(d.clone(), None);
    }
    for (p, s) in candidates {
        let f = norm(
            Path::new(&p)
                .file_name()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_default()
                .as_str(),
        );
        let by_name = name_matches(&f, &name);
        let by_publisher = !publisher.is_empty() && !publisher_shared && f == publisher;
        if by_name || by_publisher {
            push(p, s);
        }
    }
    out
}

/// Moves a leftover folder to the Recycle Bin (through the helper when it is outside the user's profile).
pub fn delete_leftover(engine: &Engine, elev: &Elevation, path: &str) -> Result<(), String> {
    if !common::is_safe_leftover(path, &elev.profile) {
        return Err("not an allowed leftover folder".into());
    }
    if !elev.profile.is_empty()
        && path
            .to_lowercase()
            .starts_with(&format!("{}\\", elev.profile.to_lowercase()))
    {
        return common::recycle(path);
    }
    let h = elev.get(engine)?;
    match h
        .request(
            &Req::Recycle {
                path: path.into(),
                profile: elev.profile.clone(),
            },
            |_| {},
        )
        .map_err(|e| e.to_string())?
    {
        Resp::Ok => Ok(()),
        Resp::Err { msg } => Err(msg),
        _ => Err("unexpected helper reply".into()),
    }
}

pub fn restore_point(engine: &Engine, elev: &Elevation) -> Result<(), String> {
    let h = elev.get(engine)?;
    match h
        .request(
            &Req::RestorePoint {
                desc: format!("{}: before uninstalling apps", common::APP_NAME),
            },
            |_| {},
        )
        .map_err(|e| e.to_string())?
    {
        Resp::Ok => Ok(()),
        Resp::Err { msg } => Err(msg),
        _ => Err("unexpected helper reply".into()),
    }
}

/// Runs the app's own uninstaller unelevated (Windows asks for admin itself if it needs it).
pub fn open_vendor_uninstaller(a: &App) -> Result<(), String> {
    let Source::Registry { hive, key } = &a.source else {
        return Err("only for installed programs".into());
    };
    let k = crate::engine::registry::open_hive(hive)
        .and_then(|r| r.open_subkey(key).ok())
        .ok_or("not installed")?;
    let cmd: String = k
        .get_value("UninstallString")
        .map_err(|_| "no uninstall command")?;
    let (prog, args) = common::uninstall::split_command(&cmd);
    use windows::core::HSTRING;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let r = unsafe {
        ShellExecuteW(
            None,
            &HSTRING::from("open"),
            &HSTRING::from(prog),
            &HSTRING::from(args),
            None,
            SW_SHOWNORMAL,
        )
    };
    if r.0 as usize > 32 {
        Ok(())
    } else {
        Err("could not start the uninstaller".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::tests::temp_engine;

    #[test]
    fn runtimes_are_protected() {
        let a = App::new(
            Source::Registry {
                hive: "HKLM64".into(),
                key: "{X}".into(),
            },
            "Microsoft Visual C++ 2015-2022 Redistributable (x64)",
        );
        assert!(is_protected(&a));
        let b = App::new(
            Source::Registry {
                hive: "HKLM64".into(),
                key: "{Y}".into(),
            },
            "7-Zip 24.08 (x64)",
        );
        assert!(!is_protected(&b));
    }

    #[test]
    fn plan_blocks_protected_and_sums() {
        let e = temp_engine();
        let mut a = App::new(
            Source::Registry {
                hive: "HKLM64".into(),
                key: "{A}".into(),
            },
            "7-Zip",
        );
        a.size = Size::Estimated(100);
        let mut b = App::new(
            Source::Registry {
                hive: "HKLM64".into(),
                key: "{B}".into(),
            },
            "Foo",
        );
        b.size = Size::Measured(50);
        let c = App::new(
            Source::Registry {
                hive: "HKLM64".into(),
                key: "{C}".into(),
            },
            "Microsoft Visual C++ 2015",
        );
        for x in [&a, &b, &c] {
            e.upsert(x.clone());
        }
        let p = plan(&e, &[a.id.clone(), b.id.clone(), c.id.clone()]);
        assert_eq!(
            (p.items.len(), p.blocked.len(), p.total, p.restore_point),
            (2, 1, 150, true)
        );
        e.cache.set_unlocked(&c.id, true);
        e.upsert(c.clone());
        assert_eq!(
            plan(&e, &[c.id.clone()]).items.len(),
            0,
            "Basic ignores an unlock"
        );
        e.cache.set_meta("pro_mode", Some(1));
        assert_eq!(
            plan(&e, &[c.id.clone()]).items.len(),
            1,
            "Pro + unlock makes it removable"
        );
        // Company-deployed: blocked in Pro too, even if unlocked.
        e.company
            .lock()
            .unwrap()
            .codes
            .insert(crate::engine::company::code("{D}"));
        let d = App::new(
            Source::Registry {
                hive: "HKLM64".into(),
                key: "{D}".into(),
            },
            "Company VPN",
        );
        e.upsert(d.clone());
        e.cache.set_unlocked(&d.id, true);
        e.upsert(d.clone());
        let p = plan(&e, &[d.id.clone()]);
        assert_eq!((p.items.len(), p.blocked.len()), (0, 1));
        assert!(p.blocked[0]
            .warning
            .as_deref()
            .unwrap()
            .contains("company-managed"));
    }
}
