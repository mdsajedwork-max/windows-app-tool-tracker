//! Export the app list to a file and restore it on another Windows: preview, then install the
//! entries the user picked (winget, package managers, setup files found on disk).

use super::{installers, norm, App, Engine, Ev, Source};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Method {
    /// `source` is winget or msstore.
    Winget {
        id: String,
        source: String,
    },
    Pkg {
        mgr: String,
        name: String,
    },
    Manual,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Entry {
    pub name: String,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    pub method: Method,
}

#[derive(Serialize, Deserialize)]
pub struct ExportFile {
    pub format: String,
    pub version: u32,
    pub created: u64,
    pub computer: String,
    pub apps: Vec<Entry>,
}

/// Managers Toolshed can install with, in restore order (after winget, which brings their runtimes).
const MANAGERS: &[&str] = &["npm", "pip", "cargo", "scoop", "dotnet", "vscode"];

// ---------- winget ----------

pub struct Row {
    pub name: String,
    pub id: String,
    pub source: String,
}

/// Parses `winget list` output (piped, so columns are not truncated) by the header's column offsets.
pub fn parse_winget_list(out: &str) -> Vec<Row> {
    let lines: Vec<&str> = out
        .lines()
        .map(|l| l.rsplit('\r').next().unwrap_or(l))
        .collect();
    let Some(h) = lines
        .iter()
        .position(|l| l.starts_with("Name") && l.contains(" Id ") && l.contains("Source"))
    else {
        return vec![];
    };
    let head: Vec<char> = lines[h].chars().collect();
    let col = |name: &str| {
        let s: String = head.iter().collect();
        s.find(&format!(" {name}"))
            .map(|b| s[..b].chars().count() + 1)
    };
    let (Some(id), Some(ver), Some(src)) = (col("Id"), col("Version"), col("Source")) else {
        return vec![];
    };
    let cell = |c: &[char], a: usize, b: usize| -> String {
        c.get(a.min(c.len())..b.min(c.len()))
            .map(|s| s.iter().collect::<String>().trim().to_string())
            .unwrap_or_default()
    };
    lines[h + 1..]
        .iter()
        .filter(|l| !l.starts_with("---"))
        .map(|l| l.chars().collect::<Vec<char>>())
        .filter(|c| c.len() > id)
        .map(|c| Row {
            name: cell(&c, 0, id),
            id: cell(&c, id, ver),
            source: cell(&c, src, c.len()),
        })
        .filter(|r| (r.source == "winget" || r.source == "msstore") && safe_id(&r.id))
        .collect()
}

pub fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() < 128
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c))
}

fn winget_rows() -> Vec<Row> {
    let out = std::process::Command::new("winget")
        .args([
            "list",
            "--accept-source-agreements",
            "--disable-interactivity",
        ])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output();
    match out {
        Ok(o) => parse_winget_list(&String::from_utf8_lossy(&o.stdout)),
        Err(_) => vec![],
    }
}

use std::os::windows::process::CommandExt;

// ---------- export ----------

/// The method for one app: package manager, winget row with the same name, or manual.
pub fn method_for(a: &App, winget: &[Row]) -> Method {
    if let Source::Pkg { mgr, name, .. } = &a.source {
        if MANAGERS.contains(&mgr.as_str()) && common::is_safe_pkg_name(name) {
            return Method::Pkg {
                mgr: mgr.clone(),
                name: name.clone(),
            };
        }
        return Method::Manual;
    }
    let n = norm(&a.name);
    winget
        .iter()
        .find(|r| norm(&r.name) == n)
        .map(|r| Method::Winget {
            id: r.id.clone(),
            source: r.source.clone(),
        })
        .unwrap_or(Method::Manual)
}

/// What gets exported: the user's own top-level apps, not Windows parts, runtimes, company apps,
/// Python libraries (only pip packages with a command), or Toolshed itself.
pub fn exportable(a: &App, company: &super::company::Company) -> bool {
    a.parent.is_none()
        && !a.flags.system
        && !a.flags.update
        && !a.flags.protected
        && !crate::cleanup::is_protected(a)
        && !a.flags.managed
        && !company.is_managed(a)
        && !a.name.eq_ignore_ascii_case("toolshed")
        && !matches!(a.source, Source::Wsl { .. })
        && !matches!(&a.source, Source::Pkg { mgr, .. } if mgr == "pip" && a.exes.is_empty())
}

pub fn entries(apps: &[App], winget: &[Row], company: &super::company::Company) -> Vec<Entry> {
    let mut out: Vec<Entry> = apps
        .iter()
        .filter(|a| exportable(a, company))
        .map(|a| (a, method_for(a, winget)))
        // Store apps winget cannot install come with Windows or the Store; nothing to restore.
        .filter(|(a, m)| !(matches!(a.source, Source::Appx { .. }) && *m == Method::Manual))
        .map(|(a, method)| Entry {
            name: a.name.clone(),
            publisher: a.publisher.clone(),
            version: a.version.clone(),
            method,
        })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out.dedup_by(|a, b| a.method != Method::Manual && a.method == b.method);
    out
}

fn documents() -> PathBuf {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    unsafe {
        if let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None) {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            if !s.is_empty() {
                return PathBuf::from(s);
            }
        }
    }
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Documents")
}

/// yyyy-mm-dd from unix seconds (UTC).
pub fn date(secs: u64) -> String {
    // Civil-from-days (Howard Hinnant).
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Writes the export file and returns its path.
pub fn export(engine: &Engine) -> Result<String, String> {
    let t = std::time::Instant::now();
    let apps: Vec<App> = engine.apps.lock().unwrap().values().cloned().collect();
    let winget = winget_rows();
    let computer = std::env::var("COMPUTERNAME").unwrap_or_default();
    let created = now();
    let file = ExportFile {
        format: "toolshed".into(),
        version: 1,
        created,
        computer: computer.clone(),
        apps: entries(&apps, &winget, &engine.company.lock().unwrap()),
    };
    let dir = documents().join("Toolshed");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe: String = computer
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let path = dir.join(format!("Toolshed apps {safe} {}.json", date(created)));
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    engine.log(&format!(
        "export: {} apps ({} winget rows) in {} ms",
        file.apps.len(),
        winget.len(),
        t.elapsed().as_millis()
    ));
    Ok(path.to_string_lossy().to_string())
}

// ---------- import ----------

#[derive(Serialize, Clone, Debug)]
pub struct Preview {
    pub idx: usize,
    pub name: String,
    pub publisher: Option<String>,
    pub version: Option<String>,
    /// winget | msstore | npm | pip | ... | setup | manual
    pub via: String,
    /// The id, package name or setup path.
    pub detail: String,
    /// installed | ready | setup | manual
    pub status: String,
}

struct Plan {
    entry: Entry,
    setup: Option<String>,
}

/// The imported file; restore only takes indexes into it.
static IMPORTED: Mutex<Vec<Plan>> = Mutex::new(Vec::new());

/// Unknown managers and unsafe ids or names become Manual.
pub fn sanitize(mut e: Entry) -> Entry {
    let ok = match &e.method {
        Method::Winget { id, source } => safe_id(id) && (source == "winget" || source == "msstore"),
        Method::Pkg { mgr, name } => {
            MANAGERS.contains(&mgr.as_str()) && common::is_safe_pkg_name(name)
        }
        Method::Manual => true,
    };
    if !ok {
        e.method = Method::Manual;
    }
    e
}

pub fn installed_here(e: &Entry, apps: &[App]) -> bool {
    let b = installers::base(&e.name);
    apps.iter().any(|a| match (&e.method, &a.source) {
        (
            Method::Pkg { mgr, name },
            Source::Pkg {
                mgr: m, name: n, ..
            },
        ) => mgr == m && name.eq_ignore_ascii_case(n),
        (Method::Pkg { .. }, _) | (_, Source::Pkg { .. }) => false,
        _ => !b.is_empty() && installers::base(&a.name) == b,
    })
}

/// The newest setup file on this PC with the same product name.
fn setup_for(e: &Entry, files: &[installers::Installer]) -> Option<String> {
    let b = installers::base(&e.name);
    files
        .iter()
        // Not Windows' own installer caches or company setups: only files the user downloaded.
        .filter(|x| {
            (x.kind == "exe" || x.kind == "msi") && x.advice != "system" && x.advice != "company"
        })
        .filter(|x| !b.is_empty() && installers::base(&x.name) == b)
        .max_by_key(|x| x.modified)
        .map(|x| x.path.clone())
}

pub fn preview(engine: &Engine, text: &str) -> Result<Vec<Preview>, String> {
    let f: ExportFile = serde_json::from_str(text).map_err(|_| "Not a Toolshed export file.")?;
    if f.format != "toolshed" || f.version != 1 {
        return Err("This file is from another app or a newer Toolshed.".into());
    }
    let apps: Vec<App> = engine.apps.lock().unwrap().values().cloned().collect();
    let files = installers::list(engine, false);
    let plans: Vec<Plan> = f
        .apps
        .into_iter()
        .map(sanitize)
        .map(|entry| {
            let setup = (entry.method == Method::Manual)
                .then(|| setup_for(&entry, &files))
                .flatten();
            Plan { entry, setup }
        })
        .collect();
    let rows = plans
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            let e = &p.entry;
            let (via, detail) = match (&e.method, &p.setup) {
                (Method::Winget { id, source }, _) => (source.clone(), id.clone()),
                (Method::Pkg { mgr, name }, _) => (mgr.clone(), name.clone()),
                (Method::Manual, Some(s)) => ("setup".into(), s.clone()),
                (Method::Manual, None) => ("manual".into(), String::new()),
            };
            let status = if installed_here(e, &apps) {
                "installed"
            } else {
                match via.as_str() {
                    "setup" => "setup",
                    "manual" => "manual",
                    _ => "ready",
                }
            };
            Preview {
                idx,
                name: e.name.clone(),
                publisher: e.publisher.clone(),
                version: e.version.clone(),
                via,
                detail,
                status: status.into(),
            }
        })
        .collect();
    *IMPORTED.lock().unwrap() = plans;
    Ok(rows)
}

// ---------- restore ----------

static CANCEL: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

fn send(engine: &Engine, idx: usize, state: &str, msg: Option<String>) {
    engine.send(Ev::Restore {
        idx,
        state: state.into(),
        msg,
    });
}

/// winget first (it brings runtimes like Node.js and Python), then package managers, then setups.
pub fn order(plans: &[(usize, Method, Option<String>)]) -> Vec<usize> {
    let rank = |m: &Method, s: &Option<String>| match (m, s) {
        (Method::Winget { .. }, _) => 0,
        (Method::Pkg { mgr, .. }, _) => 1 + MANAGERS.iter().position(|x| x == mgr).unwrap_or(9),
        (Method::Manual, Some(_)) => 20,
        (Method::Manual, None) => 30,
    };
    let mut v: Vec<(usize, usize)> = plans.iter().map(|(i, m, s)| (rank(m, s), *i)).collect();
    v.sort();
    v.into_iter().map(|(_, i)| i).collect()
}

pub fn start(engine: Arc<Engine>, idxs: Vec<usize>) -> Result<(), String> {
    let chosen: Vec<(usize, Entry, Option<String>)> = {
        let p = IMPORTED.lock().unwrap();
        idxs.iter()
            .filter_map(|&i| p.get(i).map(|x| (i, x.entry.clone(), x.setup.clone())))
            .filter(|(_, e, s)| e.method != Method::Manual || s.is_some())
            .collect()
    };
    if chosen.is_empty() {
        return Err("Nothing to install.".into());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut c = CANCEL.lock().unwrap();
        if c.as_ref().is_some_and(|c| !c.load(Ordering::Relaxed)) {
            return Err("A restore is already running.".into());
        }
        *c = Some(cancel.clone());
    }
    let keys: Vec<(usize, Method, Option<String>)> = chosen
        .iter()
        .map(|(i, e, s)| (*i, e.method.clone(), s.clone()))
        .collect();
    let ordered = order(&keys);
    for &i in &ordered {
        send(&engine, i, "waiting", None);
    }
    std::thread::spawn(move || {
        for i in ordered {
            let Some((_, e, setup)) = chosen.iter().find(|(x, ..)| *x == i) else {
                continue;
            };
            if cancel.load(Ordering::Relaxed) {
                send(&engine, i, "failed", Some("cancelled".into()));
                continue;
            }
            send(&engine, i, "running", None);
            let r = install(&engine, i, e, setup.as_deref(), &cancel);
            engine.log(&format!("restore: {} -> {:?}", e.name, r));
            match r {
                Ok(msg) => send(&engine, i, "done", msg),
                Err(msg) => send(&engine, i, "failed", Some(msg)),
            }
        }
        cancel.store(true, Ordering::Relaxed); // marks "not running" for the next start
        send(&engine, usize::MAX, "finished", None);
        engine.scan();
    });
    Ok(())
}

pub fn cancel() {
    if let Some(c) = CANCEL.lock().unwrap().as_ref() {
        c.store(true, Ordering::Relaxed);
    }
}

/// Machine and user PATH from the registry, so tools installed earlier in the queue are found.
fn refresh_path() {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let read = |hive, key: &str| -> String {
        winreg::RegKey::predef(hive)
            .open_subkey(key)
            .and_then(|k| k.get_value::<String, _>("Path"))
            .unwrap_or_default()
    };
    let machine = read(
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
    );
    let user = read(HKEY_CURRENT_USER, "Environment");
    let old = std::env::var("PATH").unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    let path: Vec<String> = format!("{machine};{user};{old}")
        .split(';')
        .map(expand)
        .filter(|p| !p.is_empty() && seen.insert(p.to_lowercase()))
        .collect();
    std::env::set_var("PATH", path.join(";"));
}

/// Expands %VAR% from this process's environment.
pub fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        match after.find('%') {
            Some(b) => {
                let name = &after[..b];
                out.push_str(&std::env::var(name).unwrap_or_else(|_| format!("%{name}%")));
                rest = &after[b + 1..];
            }
            None => {
                out.push_str(&rest[a..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// winget: no newer version available / already installed.
const WINGET_ALREADY: &[i32] = &[0x8A15_002B_u32 as i32, 0x8A15_0061_u32 as i32];

fn install(
    engine: &Engine,
    idx: usize,
    e: &Entry,
    setup: Option<&str>,
    cancel: &AtomicBool,
) -> Result<Option<String>, String> {
    let run = |cmd: &str, timeout: Duration| {
        common::uninstall::run(cmd, timeout, cancel, |on| {
            send(engine, idx, if on { "input" } else { "running" }, None)
        })
        .map_err(|err| err.to_string())
    };
    let check = |r: common::uninstall::RunResult, ok: &[i32]| match (r.timed_out, r.code) {
        (true, _) => Err("timed out".to_string()),
        (_, Some(0)) => Ok(None),
        (_, Some(c)) if ok.contains(&c) => Ok(Some("already installed".into())),
        (_, Some(3010)) | (_, Some(1641)) => Ok(Some("restart needed".into())),
        (_, c) => Err(format!(
            "failed (exit code {})",
            c.map(|c| format!("{c:#x}")).unwrap_or("?".into())
        )),
    };
    match &e.method {
        Method::Winget { id, source } => {
            let cmd = format!(
                "winget install --id {id} --exact --source {source} --silent --accept-package-agreements --accept-source-agreements --disable-interactivity"
            );
            check(run(&cmd, Duration::from_secs(1800))?, WINGET_ALREADY)
        }
        Method::Pkg { mgr, name } => {
            refresh_path();
            let (bin, cmd) = match mgr.as_str() {
                "npm" => ("npm", format!("cmd.exe /c npm install -g {name}")),
                "pip" if on_path("py") => ("py", format!("py -m pip install {name}")),
                "pip" => ("python", format!("python -m pip install {name}")),
                "cargo" => ("cargo", format!("cargo.exe install {name}")),
                "scoop" => ("scoop", format!("cmd.exe /c scoop install {name}")),
                "dotnet" => ("dotnet", format!("dotnet.exe tool install -g {name}")),
                "vscode" => (
                    "code",
                    format!("cmd.exe /c code --install-extension {name}"),
                ),
                _ => return Err("unknown package manager".into()),
            };
            if !on_path(bin) {
                return Err(format!("{bin} is not available: install it first"));
            }
            check(run(&cmd, Duration::from_secs(1800))?, &[])
        }
        Method::Manual => {
            let path = setup.ok_or("no setup file")?;
            open_and_wait(path, cancel)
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

/// Opens a setup file like a double-click (UAC when it needs admin) and waits up to 30 minutes.
fn open_and_wait(path: &str, cancel: &AtomicBool) -> Result<Option<String>, String> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    if !Path::new(path).is_file() {
        return Err("setup file is gone".into());
    }
    let file: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(|_| "setup was not started (declined?)".to_string())?;
        if info.hProcess.is_invalid() {
            return Ok(Some("started; finish it in its window".into()));
        }
        let start = std::time::Instant::now();
        let mut code = 0u32;
        loop {
            if WaitForSingleObject(info.hProcess, 500).0 == 0 {
                let _ = GetExitCodeProcess(info.hProcess, &mut code);
                break;
            }
            if cancel.load(Ordering::Relaxed) || start.elapsed() > Duration::from_secs(1800) {
                let _ = CloseHandle(info.hProcess);
                return Ok(Some("still running in its window".into()));
            }
        }
        let _ = CloseHandle(info.hProcess);
        match code {
            0 => Ok(None),
            3010 | 1641 => Ok(Some("restart needed".into())),
            c => Err(format!("setup exited with code {c}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "   - \r   \\ \r\
Name                       Id                                      Version   Available Source\n\
-------------------------------------------------------------------------------------------\n\
7-Zip 26.01 (x64 edition)  7zip.7zip                               26.01.00.0 26.06    winget\n\
Arke                       ARP\\User\\X64\\{3593FF9D}_is1             0.14.1              \n\
Some Store App             XPDM1ZW6815MQM                          1.0                 msstore\n\
Node.js                    OpenJS.NodeJS.24                        24.1.0              winget\n";

    #[test]
    fn parses_winget_list() {
        let r = parse_winget_list(LIST);
        let got: Vec<(&str, &str, &str)> = r
            .iter()
            .map(|r| (r.name.as_str(), r.id.as_str(), r.source.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("7-Zip 26.01 (x64 edition)", "7zip.7zip", "winget"),
                ("Some Store App", "XPDM1ZW6815MQM", "msstore"),
                ("Node.js", "OpenJS.NodeJS.24", "winget")
            ]
        );
    }

    fn reg(name: &str) -> App {
        App::new(
            Source::Registry {
                hive: "HKCU".into(),
                key: name.into(),
            },
            name,
        )
    }

    #[test]
    fn methods_and_validation() {
        let rows = parse_winget_list(LIST);
        let mut runtime = reg("Microsoft Visual C++ 2015");
        runtime.flags.protected = true;
        let npm = App::new(
            Source::Pkg {
                mgr: "npm".into(),
                name: "@fission-ai/openspec".into(),
                tool: None,
            },
            "@fission-ai/openspec",
        );
        let e = entries(
            &[
                reg("7-Zip 26.01 (x64 edition)"),
                reg("Arke"),
                runtime,
                npm,
                reg("Toolshed"),
                App::new(
                    Source::Pkg {
                        mgr: "pip".into(),
                        name: "urllib3".into(),
                        tool: None,
                    },
                    "urllib3",
                ),
                App::new(
                    Source::Appx {
                        family: "F".into(),
                        full_name: "F_1".into(),
                    },
                    "Feedback Hub",
                ),
            ],
            &rows,
            &Default::default(),
        );
        let got: Vec<(&str, &Method)> = e.iter().map(|e| (e.name.as_str(), &e.method)).collect();
        assert_eq!(
            got,
            [
                (
                    "7-Zip 26.01 (x64 edition)",
                    &Method::Winget {
                        id: "7zip.7zip".into(),
                        source: "winget".into()
                    }
                ),
                (
                    "@fission-ai/openspec",
                    &Method::Pkg {
                        mgr: "npm".into(),
                        name: "@fission-ai/openspec".into()
                    }
                ),
                ("Arke", &Method::Manual),
            ]
        );
        let bad = |m| {
            sanitize(Entry {
                name: "x".into(),
                publisher: None,
                version: None,
                method: m,
            })
            .method
        };
        assert_eq!(
            bad(Method::Winget {
                id: "a & calc".into(),
                source: "winget".into()
            }),
            Method::Manual
        );
        assert_eq!(
            bad(Method::Pkg {
                mgr: "evil".into(),
                name: "x".into()
            }),
            Method::Manual
        );
        assert_eq!(
            bad(Method::Pkg {
                mgr: "npm".into(),
                name: "--global x".into()
            }),
            Method::Manual
        );
        // Installed check: 7-Zip of another version counts as installed; packages by manager + name.
        let here = [reg("7-Zip 25.01 (x64 edition)")];
        assert!(installed_here(&e[0], &here));
        assert!(!installed_here(&e[1], &here));
    }

    #[test]
    fn restore_order() {
        let w = Method::Winget {
            id: "OpenJS.NodeJS".into(),
            source: "winget".into(),
        };
        let n = Method::Pkg {
            mgr: "npm".into(),
            name: "x".into(),
        };
        let v = Method::Pkg {
            mgr: "vscode".into(),
            name: "y".into(),
        };
        let o = order(&[
            (0, Method::Manual, Some("s.exe".into())),
            (1, v, None),
            (2, n, None),
            (3, w, None),
        ]);
        assert_eq!(o, [3, 2, 1, 0]);
        assert_eq!(date(0), "1970-01-01");
        assert_eq!(date(1_797_846_866), "2026-12-21");
        std::env::set_var("TS_X", "C:\\x");
        assert_eq!(expand("%TS_X%\\bin;%NOPE%"), "C:\\x\\bin;%NOPE%");
    }

    /// Exports this PC (app must be stopped): `cargo test backup_here -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn backup_here() {
        let dir = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("Toolshed");
        let e = Engine::new(dir);
        let path = export(&e).unwrap();
        println!("EXPORT {path}");
        let text = std::fs::read_to_string(&path).unwrap();
        for p in preview(&e, &text).unwrap() {
            println!("ROW {:9} {:8} {} | {}", p.status, p.via, p.name, p.detail);
        }
    }
}
