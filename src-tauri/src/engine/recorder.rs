//! Usage recording. While Toolshed runs it watches process starts and counts, per app and day,
//! direct launches (from Start, Explorer, the taskbar or a terminal) and indirect ones (started by
//! another app, which is remembered), plus running time. Also holds Windows' own launch counts.

use super::cache::Cache;
use super::usage::Matcher;
use super::{links, Engine};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How often process starts are looked for; short tool calls need a fast poll.
pub const POLL: Duration = Duration::from_millis(250);
/// Running time and last-used marks are counted every this many polls (2 s).
const ACCOUNT_EVERY: u32 = 8;
const KEEP_DAYS: u32 = 400;

#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug, PartialEq)]
pub struct Day {
    /// direct launches
    pub d: u32,
    /// indirect launches
    pub i: u32,
    /// seconds running
    pub s: u32,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Launcher {
    pub name: String,
    pub id: Option<String>,
    pub n: u32,
    pub last: i64,
    /// Typed in a terminal hosted by this app (an editor's terminal): still a direct launch.
    pub terminal: bool,
}

/// UserAssist: launches from Explorer / Start, times brought to the front, time in focus.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Ua {
    pub runs: u32,
    #[serde(default)]
    pub focus_n: u32,
    pub focus_ms: u64,
    pub last: i64,
}

/// Prefetch: every launch, with the last 8 run times (newest first).
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Pf {
    pub runs: u32,
    pub times: Vec<i64>,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct UsageLog {
    #[serde(default)]
    pub days: BTreeMap<u32, Day>,
    #[serde(default)]
    pub by: BTreeMap<String, Launcher>,
    #[serde(default)]
    pub ua: Option<Ua>,
    #[serde(default)]
    pub pf: Option<Pf>,
}

/// Days since 1970 (UTC).
pub fn day_of(t: i64) -> u32 {
    (t.max(0) / 86_400) as u32
}

pub struct UsageStore {
    logs: Mutex<HashMap<String, UsageLog>>,
    dirty: Mutex<HashSet<String>>,
    /// When recording started on this PC.
    pub since: i64,
}

impl UsageStore {
    pub fn load(cache: &Cache) -> UsageStore {
        let since = match cache.meta("recording_since") {
            Some(v) => v as i64,
            None => {
                let n = common::now();
                cache.set_meta("recording_since", Some(n as u64));
                n
            }
        };
        let logs = cache
            .load_usage()
            .into_iter()
            .filter_map(|(k, v)| Some((k, serde_json::from_slice(&v).ok()?)))
            .collect();
        UsageStore {
            logs: Mutex::new(logs),
            dirty: Default::default(),
            since,
        }
    }

    fn with(&self, id: &str, f: impl FnOnce(&mut UsageLog)) {
        f(self.logs.lock().unwrap().entry(id.to_string()).or_default());
        self.dirty.lock().unwrap().insert(id.to_string());
    }

    pub fn launch(&self, id: &str, at: i64, direct: bool, launcher: Option<Launcher>) {
        self.with(id, |l| {
            let d = l.days.entry(day_of(at)).or_default();
            if direct {
                d.d += 1;
            } else {
                d.i += 1;
            }
            if let Some(x) = launcher {
                let key = format!(
                    "{}{}",
                    x.id.clone().unwrap_or_else(|| x.name.to_lowercase()),
                    if x.terminal { "|terminal" } else { "" }
                );
                let e =
                    l.by.entry(key)
                        .or_insert_with(|| Launcher { n: 0, ..x.clone() });
                e.n += 1;
                e.last = at;
                e.name = x.name;
            }
        });
    }

    pub fn running(&self, ids: &HashSet<String>, at: i64, secs: u32) {
        for id in ids {
            self.with(id, |l| l.days.entry(day_of(at)).or_default().s += secs);
        }
    }

    /// Windows' counts; `None` leaves the stored value.
    pub fn set_windows(&self, id: &str, ua: Option<Ua>, pf: Option<Pf>) {
        self.with(id, |l| {
            if ua.is_some() {
                l.ua = ua;
            }
            if pf.is_some() {
                l.pf = pf;
            }
        });
    }

    pub fn get(&self, id: &str) -> UsageLog {
        self.logs
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .unwrap_or_default()
    }

    /// (launched app id, launcher) for every launcher that is an inventory app.
    pub fn app_launchers(&self) -> Vec<(String, Launcher)> {
        let logs = self.logs.lock().unwrap();
        logs.iter()
            .flat_map(|(id, l)| {
                l.by.values()
                    .filter(|x| x.id.is_some())
                    .map(|x| (id.clone(), x.clone()))
            })
            .collect()
    }

    /// Writes changed logs, dropping days older than `KEEP_DAYS`.
    pub fn flush(&self, cache: &Cache) {
        let ids: Vec<String> = self.dirty.lock().unwrap().drain().collect();
        let cut = day_of(common::now()).saturating_sub(KEEP_DAYS);
        let rows: Vec<(String, Vec<u8>)> = {
            let mut logs = self.logs.lock().unwrap();
            ids.iter()
                .filter_map(|id| {
                    let l = logs.get_mut(id)?;
                    l.days.retain(|&d, _| d >= cut);
                    Some((id.clone(), serde_json::to_vec(l).ok()?))
                })
                .collect()
        };
        cache.put_usage(&rows);
    }
}

// ---------- launch classification ----------

/// Parents that mean "the user started it": the Windows shell and Store activation.
const SHELLS: &[&str] = &[
    "explorer.exe",
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "searchapp.exe",
    "shellexperiencehost.exe",
    "sihost.exe",
    "userinit.exe",
    "applicationframehost.exe",
];
/// Terminals and shells: whatever is typed there is a direct launch.
const TERMINALS: &[&str] = &[
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "bash.exe",
    "wsl.exe",
    "windowsterminal.exe",
    "openconsole.exe",
    "conhost.exe",
    "nu.exe",
];

pub struct Proc {
    /// Lowercase exe file name.
    pub name: String,
    pub path: Option<String>,
    /// FILETIME; 0 when the process could not be queried.
    pub created: u64,
    pub app: Option<String>,
    /// The interpreter app when `app` is a package script it runs (Node.js for an npm CLI).
    pub host: Option<String>,
    pub parent: u32,
}

#[derive(Debug, PartialEq)]
pub enum Launch {
    /// Not an inventory app, or a child of the same app (helper, renderer).
    Skip,
    /// Started by the user; `Some(app)` when typed in a terminal hosted by that app (an editor).
    Direct(Option<String>),
    /// Started by another program (the parent).
    Indirect,
}

/// `parent` and `grand` are the processes that started it, when still running.
pub fn classify(child: &Proc, parent: Option<&Proc>, grand: Option<&Proc>) -> Launch {
    let Some(app) = &child.app else {
        return Launch::Skip;
    };
    // Launcher already gone (Update.exe-style stubs, shortcuts run through a short-lived helper).
    let Some(p) = parent else {
        return Launch::Direct(None);
    };
    if p.app.as_ref() == Some(app) {
        return Launch::Skip;
    }
    if SHELLS.contains(&p.name.as_str()) {
        return Launch::Direct(None);
    }
    // Store apps are started by the activation service.
    if p.name == "svchost.exe"
        && child
            .path
            .as_deref()
            .is_some_and(|x| x.to_lowercase().contains(r"\windowsapps\"))
    {
        return Launch::Direct(None);
    }
    if TERMINALS.contains(&p.name.as_str()) {
        let host = grand
            .filter(|g| !SHELLS.contains(&g.name.as_str()) && !TERMINALS.contains(&g.name.as_str()))
            .and_then(|g| g.app.clone());
        return match host {
            // e.g. `npm run` going through cmd back into node: the same app again.
            Some(h) if &h == app => Launch::Skip,
            h => Launch::Direct(h),
        };
    }
    Launch::Indirect
}

// ---------- the watcher ----------

/// (pid, parent pid, lowercase exe name) of every running process.
fn snapshot() -> Vec<(u32, u32, String)> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    unsafe {
        let Ok(h) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(h, &mut e).is_ok();
        while ok {
            let end = e
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(e.szExeFile.len());
            out.push((
                e.th32ProcessID,
                e.th32ParentProcessID,
                String::from_utf16_lossy(&e.szExeFile[..end]).to_lowercase(),
            ));
            ok = Process32NextW(h, &mut e).is_ok();
        }
        let _ = CloseHandle(h);
    }
    out
}

/// Pids only (cheap check for "anything new?").
fn pids() -> Vec<u32> {
    use windows::Win32::System::ProcessStatus::EnumProcesses;
    let mut buf = vec![0u32; 4096];
    let mut got = 0u32;
    unsafe {
        if EnumProcesses(buf.as_mut_ptr(), (buf.len() * 4) as u32, &mut got).is_err() {
            return vec![];
        }
    }
    buf.truncate(got as usize / 4);
    buf
}

/// Full exe path and creation time (FILETIME); (None, 0) for processes we may not open.
fn query(pid: u32) -> (Option<String>, u64) {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (None, 0);
        };
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let path =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n)
                .ok()
                .map(|_| String::from_utf16_lossy(&buf[..n as usize]));
        let (mut c, mut x, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        let created = GetProcessTimes(h, &mut c, &mut x, &mut k, &mut u)
            .ok()
            .map(|_| (c.dwHighDateTime as u64) << 32 | c.dwLowDateTime as u64)
            .unwrap_or(0);
        let _ = CloseHandle(h);
        (path, created)
    }
}

/// Command line of a process; works on the user's own processes without admin.
fn cmdline(pid: u32) -> Option<String> {
    use windows::Wdk::System::Threading::{NtQueryInformationProcess, PROCESSINFOCLASS};
    use windows::Win32::Foundation::{CloseHandle, UNICODE_STRING};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    const PROCESS_COMMAND_LINE_INFORMATION: PROCESSINFOCLASS = PROCESSINFOCLASS(60);
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        // u64s keep the UNICODE_STRING header aligned; 64 KiB holds the longest command line.
        let mut buf = vec![0u64; 8192];
        let mut len = 0u32;
        let st = NtQueryInformationProcess(
            h,
            PROCESS_COMMAND_LINE_INFORMATION,
            buf.as_mut_ptr().cast(),
            (buf.len() * 8) as u32,
            &mut len,
        );
        let _ = CloseHandle(h);
        if st.is_err() {
            return None;
        }
        let us = &*(buf.as_ptr() as *const UNICODE_STRING);
        if us.Buffer.is_null() {
            return None;
        }
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(
            us.Buffer.0,
            us.Length as usize / 2,
        )))
    }
}

/// Arguments of a Windows command line (quotes grouped, not unescaped further).
fn args(cmd: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted) = (Vec::new(), String::new(), false);
    for ch in cmd.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The npm package whose script a node.exe command line runs.
pub fn script_pkg(engine: &Engine, m: &Matcher, cmd: &str) -> Option<String> {
    args(cmd).into_iter().skip(1).filter(|a| a.get(1..3) == Some(":\\") || a.get(1..3) == Some(":/")).find_map(|a| {
        let id = m.path(&a.replace('/', "\\"))?;
        let is_npm = matches!(engine.get(id)?.source, super::Source::Pkg { ref mgr, .. } if mgr == "npm");
        is_npm.then(|| id.to_string())
    })
}

fn launcher(engine: &Engine, id: Option<String>, exe: &str, terminal: bool) -> Launcher {
    let name = id
        .as_deref()
        .and_then(|i| engine.get(i))
        .map(|a| a.name)
        .unwrap_or_else(|| exe.to_string());
    Launcher {
        name,
        id,
        n: 0,
        last: 0,
        terminal,
    }
}

/// Polls running processes for the life of the app.
/// ponytail: 250 ms polling still misses processes that live shorter than one poll (a link needs one
/// sighting, so frequent callers are caught); ETW process events from the elevated helper would catch everything.
pub fn start(engine: Arc<Engine>) {
    let _ = std::thread::Builder::new()
        .name("recorder".into())
        .spawn(move || {
            let mut procs: HashMap<u32, Proc> = HashMap::new();
            let mut first = true;
            let mut flushed = Instant::now();
            let mut marked: Option<Instant> = None;
            let mut tick: u32 = 0;
            loop {
                tick = tick.wrapping_add(1);
                // EnumProcesses costs ~0.05 ms, the ToolHelp snapshot ~9 ms: snapshot only when a pid is new.
                let ids = pids();
                let snap = if first || ids.iter().any(|p| !procs.contains_key(p)) {
                    snapshot()
                } else {
                    vec![]
                };
                if !ids.is_empty() {
                    let alive: HashSet<u32> = ids.into_iter().collect();
                    procs.retain(|pid, _| alive.contains(pid));
                    // Most polls find nothing new: build the matcher only when needed.
                    let fresh: Vec<(u32, u32, String)> = snap
                        .into_iter()
                        .filter(|s| !procs.contains_key(&s.0))
                        .collect();
                    let m = (!fresh.is_empty()).then(|| Matcher::new(&engine));
                    // Record all new processes first, so a child seen together with its parent finds it.
                    let mut new = Vec::new();
                    for (pid, ppid, name) in fresh {
                        let m = m.as_ref().unwrap();
                        let (path, created) = query(pid);
                        let mut app = path.as_deref().and_then(|p| m.path(p)).map(String::from);
                        // node.exe running an npm package's script counts as that package.
                        let mut host = None;
                        if name == "node.exe" {
                            if let Some(pkg) = cmdline(pid).and_then(|c| script_pkg(&engine, m, &c))
                            {
                                host = app.replace(pkg);
                            }
                        }
                        procs.insert(
                            pid,
                            Proc {
                                name,
                                path,
                                created,
                                app,
                                host,
                                parent: ppid,
                            },
                        );
                        new.push(pid);
                    }
                    let now = common::now();
                    // Processes already running at startup only count toward running time.
                    if !first {
                        for pid in new {
                            let c = &procs[&pid];
                            let Some(app) = c.app.clone() else { continue };
                            // A parent must be older than its child (else the pid was reused).
                            let older = |p: &&Proc, than: u64| p.created <= than;
                            let parent = procs
                                .get(&c.parent)
                                .filter(|p| c.parent != pid && older(p, c.created));
                            let grand = parent
                                .and_then(|p| procs.get(&p.parent).filter(|g| older(g, p.created)));
                            let kind = classify(c, parent, grand);
                            if kind != Launch::Skip {
                                super::usage::mark_seen(&engine, &app, now);
                                if let Some(h) = &c.host {
                                    super::usage::mark_seen(&engine, h, now);
                                }
                            }
                            match kind {
                                Launch::Skip => {}
                                Launch::Direct(host) => engine.usage.launch(
                                    &app,
                                    now,
                                    true,
                                    host.map(|h| launcher(&engine, Some(h), "", true)),
                                ),
                                Launch::Indirect => {
                                    if let Some(p) = parent {
                                        engine.usage.launch(
                                            &app,
                                            now,
                                            false,
                                            Some(launcher(&engine, p.app.clone(), &p.name, false)),
                                        );
                                    }
                                }
                            }
                        }
                    }
                    first = false;
                    if tick % ACCOUNT_EVERY == 0 {
                        let running: HashSet<String> =
                            procs.values().filter_map(|p| p.app.clone()).collect();
                        engine.usage.running(
                            &running,
                            now,
                            (POLL.as_millis() as u32 * ACCOUNT_EVERY) / 1000,
                        );
                        // Apps left open for days still count as used; refreshed every 5 minutes.
                        if marked.is_none_or(|t: Instant| t.elapsed() > Duration::from_secs(300)) {
                            for id in running
                                .iter()
                                .chain(procs.values().filter_map(|p| p.host.as_ref()))
                            {
                                super::usage::mark_seen(&engine, id, now);
                            }
                            marked = Some(Instant::now());
                        }
                    }
                }
                if flushed.elapsed() > Duration::from_secs(60) {
                    engine.usage.flush(&engine.cache);
                    flushed = Instant::now();
                }
                std::thread::sleep(POLL);
            }
        });
}

// ---------- the report the preview pane shows ----------

#[derive(Serialize, Debug)]
pub struct Report {
    pub since: i64,
    pub d7: u32,
    pub i7: u32,
    pub d30: u32,
    pub i30: u32,
    pub secs30: u64,
    /// 12 weeks, oldest first: (direct, indirect).
    pub weeks: Vec<(u32, u32)>,
    pub launchers: Vec<Launcher>,
    pub ua: Option<Ua>,
    pub pf: Option<Pf>,
    /// Runs per week.
    pub rate: Option<f64>,
    pub basis: String,
    pub used_by: Vec<links::Link>,
    pub uses: Vec<links::Link>,
}

/// Runs per week from the best data available, and what it is based on.
pub fn rate(log: &UsageLog, since: i64, now: i64, installed: Option<i64>) -> (Option<f64>, String) {
    let span = day_of(now).saturating_sub(day_of(since));
    if span >= 7 {
        let n = span.min(30);
        let total: u32 = log
            .days
            .range(day_of(now).saturating_sub(n - 1)..)
            .map(|(_, d)| d.d + d.i)
            .sum();
        return (
            Some(total as f64 / n as f64 * 7.0),
            format!("recorded by Toolshed, last {n} days"),
        );
    }
    // Prefetch keeps the last 8 runs: runs over the time from the oldest of them until now.
    if let Some(p) = log.pf.as_ref().filter(|p| p.times.len() >= 2) {
        let oldest = *p.times.iter().min().unwrap();
        let secs = (now - oldest).max(86_400) as f64;
        return (
            Some(p.times.len() as f64 / secs * 604_800.0),
            format!("Windows Prefetch, last {} runs", p.times.len()),
        );
    }
    // Windows often leaves the launch count at 0 but keeps the focus count.
    if let (Some(u), Some(inst)) = (
        log.ua.as_ref().filter(|u| u.runs > 0 || u.focus_n > 0),
        installed,
    ) {
        let weeks = ((now - inst) as f64 / 604_800.0).max(1.0);
        let (n, what) = if u.runs >= u.focus_n {
            (u.runs, "launch")
        } else {
            (u.focus_n, "focus")
        };
        return (
            Some(n as f64 / weeks),
            format!("Windows {what} count since install (approx.)"),
        );
    }
    (None, "not enough data yet".into())
}

pub fn report(engine: &Engine, id: &str) -> Report {
    let log = engine.usage.get(id);
    let now = common::now();
    let today = day_of(now);
    let sum = |from: u32, to: u32| {
        log.days.range(from..=to).fold((0, 0, 0u64), |a, (_, d)| {
            (a.0 + d.d, a.1 + d.i, a.2 + d.s as u64)
        })
    };
    let (d7, i7, _) = sum(today.saturating_sub(6), today);
    let (d30, i30, secs30) = sum(today.saturating_sub(29), today);
    let weeks = (0..12u32)
        .rev()
        .map(|w| {
            let end = today.saturating_sub(w * 7);
            let (d, i, _) = sum(end.saturating_sub(6), end);
            (d, i)
        })
        .collect();
    let mut launchers: Vec<Launcher> = log.by.values().cloned().collect();
    launchers.sort_by(|a, b| b.n.cmp(&a.n));
    launchers.truncate(8);
    let installed = engine.get(id).and_then(|a| a.installed);
    let (rate, basis) = rate(&log, engine.usage.since, now, installed);
    let (used_by, uses) = links::for_app(engine, id);
    Report {
        since: engine.usage.since,
        d7,
        i7,
        d30,
        i30,
        secs30,
        weeks,
        launchers,
        ua: log.ua,
        pf: log.pf,
        rate,
        basis,
        used_by,
        uses,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, app: Option<&str>) -> Proc {
        Proc {
            name: name.into(),
            path: None,
            created: 0,
            app: app.map(String::from),
            host: None,
            parent: 0,
        }
    }

    #[test]
    #[ignore]
    fn snapshot_cost() {
        let t = Instant::now();
        let mut n = 0;
        for _ in 0..40 {
            n = snapshot().len();
        }
        eprintln!(
            "snapshot: {n} processes, {:.2} ms each",
            t.elapsed().as_secs_f64() * 1000.0 / 40.0
        );
        let t = Instant::now();
        for _ in 0..40 {
            n = pids().len();
        }
        eprintln!(
            "pids: {n} processes, {:.3} ms each",
            t.elapsed().as_secs_f64() * 1000.0 / 40.0
        );
    }

    #[test]
    fn npm_script_attribution() {
        use super::super::{App, Source};
        let e = crate::engine::tests::temp_engine();
        let mut node = App::new(
            Source::Registry {
                hive: "HKLM64".into(),
                key: "node".into(),
            },
            "Node.js",
        );
        node.install_dir = Some(r"C:\Program Files\nodejs".into());
        let mut spec = App::new(
            Source::Pkg {
                mgr: "npm".into(),
                name: "@fission-ai/openspec".into(),
                tool: None,
            },
            "@fission-ai/openspec",
        );
        spec.install_dir =
            Some(r"C:\Users\u\AppData\Roaming\npm\node_modules\@fission-ai\openspec".into());
        e.upsert(node);
        e.upsert(spec.clone());
        let m = Matcher::new(&e);
        // What openspec.ps1 runs: a forward-slash path joined onto the npm folder.
        let cmd = r#""C:\Program Files\nodejs\node.exe"  "C:\Users\u\AppData\Roaming\npm/node_modules/@fission-ai/openspec/bin/openspec.js" list --json"#;
        assert_eq!(script_pkg(&e, &m, cmd), Some(spec.id));
        assert_eq!(
            script_pkg(&e, &m, r#"node.exe C:\work\app\server.js"#),
            None,
            "a script outside any package"
        );
        assert_eq!(script_pkg(&e, &m, r#"node.exe -e "require('x')""#), None);
        assert_eq!(args(r#"a "b c" d"#), ["a", "b c", "d"]);
    }

    #[test]
    fn launch_classification() {
        let node = p("node.exe", Some("node"));
        assert_eq!(
            classify(&node, Some(&p("explorer.exe", None)), None),
            Launch::Direct(None)
        );
        assert_eq!(
            classify(&node, None, None),
            Launch::Direct(None),
            "launcher gone"
        );
        assert_eq!(
            classify(&node, Some(&p("code.exe", Some("vscode"))), None),
            Launch::Indirect
        );
        assert_eq!(
            classify(
                &node,
                Some(&p("pwsh.exe", Some("pwsh"))),
                Some(&p("code.exe", Some("vscode")))
            ),
            Launch::Direct(Some("vscode".into())),
            "editor terminal"
        );
        assert_eq!(
            classify(
                &node,
                Some(&p("pwsh.exe", None)),
                Some(&p("windowsterminal.exe", Some("wt")))
            ),
            Launch::Direct(None),
            "plain terminal"
        );
        assert_eq!(
            classify(
                &node,
                Some(&p("cmd.exe", None)),
                Some(&p("node.exe", Some("node")))
            ),
            Launch::Skip,
            "npm run through cmd"
        );
        assert_eq!(
            classify(
                &p("chrome.exe", Some("chrome")),
                Some(&p("chrome.exe", Some("chrome"))),
                None
            ),
            Launch::Skip,
            "own child"
        );
        assert_eq!(
            classify(
                &p("svchost.exe", None),
                Some(&p("services.exe", None)),
                None
            ),
            Launch::Skip,
            "not an app"
        );
        let mut store_app = p("whatsapp.exe", Some("wa"));
        store_app.path = Some(r"C:\Program Files\WindowsApps\WhatsApp_1\WhatsApp.exe".into());
        assert_eq!(
            classify(&store_app, Some(&p("svchost.exe", None)), None),
            Launch::Direct(None)
        );
    }

    #[test]
    fn store_buckets_and_persists() {
        let e = crate::engine::tests::temp_engine();
        let t = 1_800_000_000;
        let vs = Launcher {
            name: "VS Code".into(),
            id: Some("vscode".into()),
            ..Default::default()
        };
        e.usage.launch("node", t, false, Some(vs.clone()));
        e.usage.launch("node", t + 60, false, Some(vs));
        e.usage.launch("node", t + 120, true, None);
        e.usage.running(&["node".to_string()].into(), t, 2);
        let l = e.usage.get("node");
        assert_eq!(l.days[&day_of(t)], Day { d: 1, i: 2, s: 2 });
        assert_eq!(l.by["vscode"].n, 2);
        e.usage.flush(&e.cache);
        assert_eq!(
            UsageStore::load(&e.cache).get("node"),
            l,
            "survives a restart"
        );
        assert_eq!(e.usage.app_launchers().len(), 1);
    }

    #[test]
    fn rate_basis() {
        let now = 1_800_000_000;
        let day = 86_400;
        let mut log = UsageLog::default();
        assert_eq!(rate(&log, now, now, None).0, None);
        log.ua = Some(Ua {
            runs: 20,
            focus_n: 0,
            focus_ms: 0,
            last: now,
        });
        let (r, b) = rate(&log, now, now, Some(now - 10 * 7 * day));
        assert_eq!(
            (r, b.starts_with("Windows launch count")),
            (Some(2.0), true)
        );
        log.pf = Some(Pf {
            runs: 50,
            times: (0..8).map(|i| now - i * 3 * day - day).collect(),
        });
        let (r, b) = rate(&log, now, now, None);
        assert!(
            b.starts_with("Windows Prefetch") && (r.unwrap() - 8.0 / 22.0 * 7.0).abs() < 0.01,
            "{r:?} {b}"
        );
        // 14 days recorded: own data wins.
        for d in 0..14 {
            log.days.insert(day_of(now) - d, Day { d: 1, i: 1, s: 0 });
        }
        let (r, b) = rate(&log, now - 14 * day, now, None);
        assert_eq!(
            (r, b.starts_with("recorded by Toolshed")),
            (Some(14.0), true)
        );
    }
}
