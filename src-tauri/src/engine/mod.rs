//! Inventory engine: data model, scanners, merge, streaming to the UI.

pub mod appx;
pub mod backup;
pub mod cache;
pub mod company;
pub mod deep;
pub mod icons;
pub mod installers;
pub mod junk;
pub mod links;
pub mod needs;
pub mod pkgs;
pub mod recorder;
pub mod registry;
pub mod shortcuts;
pub mod usage;
pub mod watch;
pub mod wsl;

use crossbeam_channel::{unbounded, Receiver, Sender};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ---------- model ----------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind")]
pub enum Source {
    Registry {
        hive: String,
        key: String,
    },
    Appx {
        family: String,
        full_name: String,
    },
    Pkg {
        mgr: String,
        name: String,
        tool: Option<String>,
    },
    Wsl {
        name: String,
    },
    Portable {
        path: String,
    },
}

impl Source {
    /// The scanner that owns entries of this source (used for removal diffs).
    pub fn scanner(&self) -> &str {
        match self {
            Source::Registry { .. } => "registry",
            Source::Appx { .. } => "appx",
            Source::Pkg { mgr, .. } => mgr,
            Source::Wsl { .. } => "wsl",
            Source::Portable { .. } => "portable",
        }
    }
    fn native_id(&self) -> String {
        match self {
            Source::Registry { hive, key } => {
                let class = if hive == "HKCU" { "user" } else { "machine" };
                format!("reg|{class}|{}", key.to_lowercase())
            }
            Source::Appx { family, .. } => format!("appx|{}", family.to_lowercase()),
            Source::Pkg { mgr, name, .. } => format!("pkg|{mgr}|{}", name.to_lowercase()),
            Source::Wsl { name } => format!("wsl|{}", name.to_lowercase()),
            Source::Portable { path } => format!("portable|{}", path.to_lowercase()),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(tag = "t", content = "v")]
pub enum Size {
    #[default]
    Unknown,
    Estimated(u64),
    Measured(u64),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub enum Confidence {
    High,
    Low,
    #[default]
    Unknown,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Signal {
    pub kind: String,
    pub at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct LastUsed {
    pub at: Option<i64>,
    pub confidence: Confidence,
    pub signals: Vec<Signal>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub enum UninstallKind {
    Silent,
    Interactive,
    PkgMgr,
    Recycle,
    #[default]
    None,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Flags {
    pub system: bool,
    pub update: bool,
    pub protected: bool,
    /// Removing it destroys user data (WSL distro).
    pub destructive: bool,
    /// Deployed or enforced by the user's organization: never removable.
    #[serde(default)]
    pub managed: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct App {
    pub id: String,
    pub parent: Option<String>,
    pub name: String,
    pub publisher: Option<String>,
    pub version: Option<String>,
    pub source: Source,
    pub install_dir: Option<String>,
    pub exes: Vec<String>,
    pub icon_src: Option<String>,
    pub size: Size,
    pub installed: Option<i64>,
    pub last_used: LastUsed,
    pub uninstall: UninstallKind,
    pub flags: Flags,
    pub tag: Option<String>,
    pub unlocked: bool,
    /// Ids of apps this one needs (Store framework dependencies).
    #[serde(default)]
    pub uses: Vec<String>,
    /// Runtimes its files show it needs: vc-x64, webview2, dotnet:<framework>:<major>.
    #[serde(default)]
    pub needs: Vec<String>,
}

/// Stable id: FNV-1a of the source's native id. Display names never feed it.
pub fn app_id(source: &Source) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in source.native_id().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

impl App {
    pub fn new(source: Source, name: impl Into<String>) -> App {
        App {
            id: app_id(&source),
            parent: None,
            name: name.into(),
            publisher: None,
            version: None,
            source,
            install_dir: None,
            exes: vec![],
            icon_src: None,
            size: Size::Unknown,
            installed: None,
            last_used: LastUsed::default(),
            uninstall: UninstallKind::None,
            flags: Flags::default(),
            tag: None,
            unlocked: false,
            uses: vec![],
            needs: vec![],
        }
    }
}

/// Lowercase letters and digits only, for fuzzy name comparisons.
pub fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

// ---------- events to the UI ----------

#[derive(Serialize, Clone, Debug)]
#[serde(tag = "t")]
pub enum Ev {
    Upsert {
        app: App,
    },
    Remove {
        id: String,
    },
    Tier {
        tier: u8,
        state: String,
        ms: u64,
        count: usize,
    },
    Error {
        source: String,
        msg: String,
    },
    Deep {
        done: u64,
        total: u64,
        phase: String,
    },
    Elevation {
        state: String,
    },
    Queue {
        id: String,
        name: String,
        state: String,
        msg: Option<String>,
    },
    Leftovers {
        app: App,
        folders: Vec<(String, u64)>,
    },
    /// Restore progress for one imported entry; idx usize::MAX + "finished" ends the run.
    Restore {
        idx: usize,
        state: String,
        msg: Option<String>,
    },
}

pub type Sink = Box<dyn Fn(Vec<Ev>) + Send + Sync>;

/// Collects events and flushes them in batches: every `every` or at `max` items.
pub fn coalesce(rx: Receiver<Ev>, every: Duration, max: usize, flush: impl Fn(Vec<Ev>)) {
    let mut buf = Vec::new();
    let mut deadline = Instant::now() + every;
    loop {
        let wait = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(wait) {
            Ok(ev) => {
                buf.push(ev);
                if buf.len() >= max {
                    flush(std::mem::take(&mut buf));
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                if !buf.is_empty() {
                    flush(buf);
                }
                return;
            }
        }
        if Instant::now() >= deadline {
            if !buf.is_empty() {
                flush(std::mem::take(&mut buf));
            }
            deadline = Instant::now() + every;
        }
    }
}

// ---------- engine ----------

pub struct Engine {
    pub apps: Mutex<HashMap<String, App>>,
    pub cache: cache::Cache,
    pub data_dir: PathBuf,
    tx: Sender<Ev>,
    sink: Arc<Mutex<Option<Sink>>>,
    cancel: Mutex<Arc<AtomicBool>>,
    dirty: Mutex<HashSet<String>>,
    /// Start-menu shortcut path (lowercase) -> target exe.
    pub shortcuts: Mutex<HashMap<String, String>>,
    /// Children of leftover roots from the last deep scan: (path, size).
    pub leftover_folders: Mutex<Vec<(String, u64)>>,
    pub scanning: AtomicBool,
    /// Recorded launches and Windows launch counts, per app.
    pub usage: recorder::UsageStore,
    /// What the user's organization enforces on this PC.
    pub company: Mutex<company::Company>,
}

pub trait Scanner: Send + Sync {
    fn tier(&self) -> u8;
    fn source(&self) -> &'static str;
    fn scan(&self, ctx: &ScanCtx) -> Result<(), String>;
}

pub struct ScanCtx<'a> {
    pub engine: &'a Engine,
    pub source: &'static str,
    pub cancel: Arc<AtomicBool>,
    seen: Mutex<HashSet<String>>,
    pub count: std::sync::atomic::AtomicUsize,
}

impl<'a> ScanCtx<'a> {
    pub fn new(engine: &'a Engine, source: &'static str, cancel: Arc<AtomicBool>) -> Self {
        ScanCtx {
            engine,
            source,
            cancel,
            seen: Default::default(),
            count: Default::default(),
        }
    }
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    pub fn emit(&self, app: App) {
        self.seen.lock().unwrap().insert(app.id.clone());
        self.count.fetch_add(1, Ordering::Relaxed);
        self.engine.upsert(app);
    }
    /// Keeps an existing entry without re-reading it. False if it is not in the inventory.
    pub fn keep(&self, id: &str) -> bool {
        if self.engine.apps.lock().unwrap().contains_key(id) {
            self.seen.lock().unwrap().insert(id.to_string());
            self.count.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            false
        }
    }
    /// Keeps every entry of this source (the whole source is unchanged).
    pub fn keep_all(&self) {
        let ids: Vec<String> = self
            .engine
            .apps
            .lock()
            .unwrap()
            .values()
            .filter(|a| a.source.scanner() == self.source)
            .map(|a| a.id.clone())
            .collect();
        self.count.fetch_add(ids.len(), Ordering::Relaxed);
        self.seen.lock().unwrap().extend(ids);
    }
    /// True if `key`'s stamp equals the stored one; stores the new stamp either way.
    pub fn unchanged(&self, key: &str, stamp: u64) -> bool {
        let old = self.engine.cache.stamp(key);
        if old != Some(stamp) {
            self.engine.cache.set_stamp(key, stamp);
        }
        old == Some(stamp)
    }
    pub fn error(&self, msg: impl Into<String>) {
        self.engine.send(Ev::Error {
            source: self.source.to_string(),
            msg: msg.into(),
        });
    }
    fn finish(&self) {
        if self.cancelled() {
            return;
        }
        let seen = self.seen.lock().unwrap();
        let gone: Vec<String> = self
            .engine
            .apps
            .lock()
            .unwrap()
            .values()
            .filter(|a| a.source.scanner() == self.source && !seen.contains(&a.id))
            .map(|a| a.id.clone())
            .collect();
        for id in gone {
            self.engine.remove(&id);
        }
    }
}

pub fn scanners() -> Vec<Box<dyn Scanner>> {
    let mut v: Vec<Box<dyn Scanner>> = vec![
        Box::new(registry::RegistryScanner),
        Box::new(appx::AppxScanner),
        Box::new(wsl::WslScanner),
    ];
    v.extend(pkgs::all());
    v
}

pub fn log(data_dir: &std::path::Path, line: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data_dir.join("log.txt"))
    {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let _ = writeln!(f, "{t} {line}");
    }
}

impl Engine {
    pub fn new(data_dir: PathBuf) -> Arc<Engine> {
        std::fs::create_dir_all(&data_dir).ok();
        let cache = cache::Cache::open(&data_dir.join("cache.redb"));
        let apps = cache.load_apps();
        let usage = recorder::UsageStore::load(&cache);
        let (tx, rx) = unbounded();
        let sink: Arc<Mutex<Option<Sink>>> = Default::default();
        let s2 = sink.clone();
        std::thread::spawn(move || {
            coalesce(rx, Duration::from_millis(32), 500, |batch| {
                if let Some(f) = s2.lock().unwrap().as_ref() {
                    f(batch);
                }
            })
        });
        Arc::new(Engine {
            apps: Mutex::new(apps),
            cache,
            data_dir,
            tx,
            sink,
            cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            dirty: Default::default(),
            shortcuts: Default::default(),
            leftover_folders: Default::default(),
            scanning: AtomicBool::new(false),
            usage,
            company: Mutex::new(company::read()),
        })
    }

    /// Pro mode: protected items can be unlocked and installer caches recycled. Basic by default.
    pub fn pro(&self) -> bool {
        self.cache.meta("pro_mode").is_some()
    }

    pub fn send(&self, ev: Ev) {
        let _ = self.tx.send(ev);
    }

    pub fn log(&self, line: &str) {
        log(&self.data_dir, line);
    }

    /// Connects the UI and sends it the whole current inventory first.
    pub fn attach(&self, sink: Sink) {
        let all: Vec<Ev> = self
            .apps
            .lock()
            .unwrap()
            .values()
            .map(|a| Ev::Upsert { app: a.clone() })
            .collect();
        for chunk in all.chunks(500) {
            sink(chunk.to_vec());
        }
        *self.sink.lock().unwrap() = Some(sink);
    }

    /// Merges a scanned entry with what is known (deep-scan sizes, last used, tags) and notifies if changed.
    pub fn upsert(&self, mut app: App) {
        let mut apps = self.apps.lock().unwrap();
        if let Some(old) = apps.get(&app.id) {
            if matches!(old.size, Size::Measured(_)) && !matches!(app.size, Size::Measured(_)) {
                app.size = old.size.clone();
            }
            if app.last_used.signals.is_empty() {
                app.last_used = old.last_used.clone();
            }
            for e in &old.exes {
                if !app.exes.contains(e) {
                    app.exes.push(e.clone());
                }
            }
            if app.install_dir.is_none() {
                app.install_dir = old.install_dir.clone();
            }
            if app.needs.is_empty() {
                app.needs = old.needs.clone();
            }
        }
        let (tag, unlocked) = self.cache.tag(&app.id);
        app.tag = tag;
        app.unlocked = unlocked;
        app.flags.protected |= crate::cleanup::is_protected(&app);
        app.flags.managed = self.company.lock().unwrap().is_managed(&app);
        if apps.get(&app.id) == Some(&app) {
            return;
        }
        apps.insert(app.id.clone(), app.clone());
        drop(apps);
        self.dirty.lock().unwrap().insert(app.id.clone());
        self.send(Ev::Upsert { app });
    }

    /// Changes one entry in place and notifies if it changed.
    pub fn update(&self, id: &str, f: impl FnOnce(&mut App)) {
        let mut apps = self.apps.lock().unwrap();
        let Some(a) = apps.get_mut(id) else { return };
        let before = a.clone();
        f(a);
        if *a != before {
            let app = a.clone();
            drop(apps);
            self.dirty.lock().unwrap().insert(id.to_string());
            self.send(Ev::Upsert { app });
        }
    }

    pub fn remove(&self, id: &str) {
        if self.apps.lock().unwrap().remove(id).is_some() {
            self.cache.delete_app(id);
            self.send(Ev::Remove { id: id.to_string() });
        }
    }

    pub fn get(&self, id: &str) -> Option<App> {
        self.apps.lock().unwrap().get(id).cloned()
    }

    /// Writes changed entries to the cache.
    pub fn persist(&self) {
        let ids: Vec<String> = self.dirty.lock().unwrap().drain().collect();
        let apps = self.apps.lock().unwrap();
        let list: Vec<&App> = ids.iter().filter_map(|id| apps.get(id)).collect();
        self.cache.put_apps(&list);
        self.cache.flush();
    }

    /// Cancels any running scan and returns a fresh cancel flag.
    fn new_cancel(&self) -> Arc<AtomicBool> {
        let mut c = self.cancel.lock().unwrap();
        c.store(true, Ordering::Relaxed);
        *c = Arc::new(AtomicBool::new(false));
        c.clone()
    }

    pub fn cancel_scan(&self) {
        self.cancel.lock().unwrap().store(true, Ordering::Relaxed);
    }

    /// Full scan of tiers 1-3, in order, each tier's scanners in parallel.
    pub fn scan(self: &Arc<Self>) {
        let cancel = self.new_cancel();
        let me = self.clone();
        std::thread::spawn(move || me.run_tiers(scanners(), cancel));
    }

    pub fn run_tiers(&self, list: Vec<Box<dyn Scanner>>, cancel: Arc<AtomicBool>) {
        self.scanning.store(true, Ordering::Relaxed);
        *self.company.lock().unwrap() = company::read();
        for tier in 1..=3u8 {
            let mine: Vec<&Box<dyn Scanner>> = list.iter().filter(|s| s.tier() == tier).collect();
            if mine.is_empty() {
                continue;
            }
            self.send(Ev::Tier {
                tier,
                state: "running".into(),
                ms: 0,
                count: 0,
            });
            let t = Instant::now();
            let count: usize = {
                use rayon::prelude::*;
                mine.par_iter()
                    .map(|s| self.run_one(s.as_ref(), &cancel))
                    .sum()
            };
            if tier == 2 {
                shortcuts::enrich(self);
            }
            if cancel.load(Ordering::Relaxed) {
                self.send(Ev::Tier {
                    tier,
                    state: "cancelled".into(),
                    ms: t.elapsed().as_millis() as u64,
                    count,
                });
                break;
            }
            let ms = t.elapsed().as_millis() as u64;
            self.log(&format!("tier {tier}: {count} items in {ms} ms"));
            self.send(Ev::Tier {
                tier,
                state: "done".into(),
                ms,
                count,
            });
            self.persist();
        }
        if !cancel.load(Ordering::Relaxed) {
            needs::detect(self);
            usage::apply_unelevated(self);
            self.persist();
        }
        self.scanning.store(false, Ordering::Relaxed);
    }

    /// Runs one scanner; a failing source is reported and never stops the others.
    pub fn run_one(&self, s: &dyn Scanner, cancel: &Arc<AtomicBool>) -> usize {
        let ctx = ScanCtx::new(self, s.source(), cancel.clone());
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.scan(&ctx)));
        match r {
            Ok(Ok(())) => ctx.finish(),
            Ok(Err(e)) => ctx.error(e),
            Err(_) => ctx.error("scanner crashed"),
        }
        ctx.count.load(Ordering::Relaxed)
    }

    /// Re-runs only the scanner(s) for one source (watchers, verify after uninstall).
    pub fn rescan_source(&self, source: &str) {
        let cancel = Arc::new(AtomicBool::new(false));
        for s in scanners().into_iter().filter(|s| s.source() == source) {
            self.run_one(s.as_ref(), &cancel);
        }
        if source == "registry" || source == "appx" {
            shortcuts::enrich(self);
        }
        self.persist();
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn temp_engine() -> Arc<Engine> {
        let dir = std::env::temp_dir().join(format!(
            "toolshed-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        Engine::new(dir)
    }

    #[test]
    fn id_stable_across_name_and_version() {
        let s = Source::Registry {
            hive: "HKLM64".into(),
            key: "{ABC}".into(),
        };
        let mut a = App::new(s.clone(), "Python 3.12.1 (64-bit)");
        let b = App::new(s, "Python 3.12.4 (64-bit)");
        a.version = Some("3.12.1".into());
        assert_eq!(a.id, b.id);
        let other = App::new(
            Source::Registry {
                hive: "HKLM64".into(),
                key: "{DEF}".into(),
            },
            "Python 3.11",
        );
        assert_ne!(a.id, other.id);
        // 32/64-bit registry views of the same key are the same machine-wide entry.
        assert_eq!(
            app_id(&Source::Registry {
                hive: "HKLM32".into(),
                key: "{abc}".into()
            }),
            a.id
        );
    }

    #[test]
    fn coalescer_batches_without_loss() {
        let (tx, rx) = unbounded();
        let batches = Arc::new(Mutex::new(Vec::<usize>::new()));
        let b2 = batches.clone();
        let h = std::thread::spawn(move || {
            coalesce(rx, Duration::from_millis(32), 500, |b| {
                b2.lock().unwrap().push(b.len())
            })
        });
        for i in 0..10_000 {
            tx.send(Ev::Remove { id: i.to_string() }).unwrap();
        }
        drop(tx);
        h.join().unwrap();
        let b = batches.lock().unwrap();
        assert_eq!(b.iter().sum::<usize>(), 10_000);
        assert!(b.len() <= 25, "{} batches", b.len());
    }

    struct Slow;
    impl Scanner for Slow {
        fn tier(&self) -> u8 {
            1
        }
        fn source(&self) -> &'static str {
            "slow"
        }
        fn scan(&self, ctx: &ScanCtx) -> Result<(), String> {
            for i in 0..1000 {
                if ctx.cancelled() {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(10));
                ctx.emit(App::new(
                    Source::Portable {
                        path: format!("x{i}"),
                    },
                    "x",
                ));
            }
            Ok(())
        }
    }

    #[test]
    fn cancel_within_200ms() {
        let e = temp_engine();
        let cancel = Arc::new(AtomicBool::new(false));
        let (e2, c2) = (e.clone(), cancel.clone());
        let h = std::thread::spawn(move || e2.run_tiers(vec![Box::new(Slow)], c2));
        std::thread::sleep(Duration::from_millis(100));
        let t = Instant::now();
        cancel.store(true, Ordering::Relaxed);
        h.join().unwrap();
        assert!(
            t.elapsed() < Duration::from_millis(200),
            "{:?}",
            t.elapsed()
        );
    }

    struct Flaky;
    impl Scanner for Flaky {
        fn tier(&self) -> u8 {
            1
        }
        fn source(&self) -> &'static str {
            "portable"
        }
        fn scan(&self, ctx: &ScanCtx) -> Result<(), String> {
            for i in 0..5 {
                if i == 2 {
                    ctx.error("entry 2 unreadable");
                    continue;
                }
                ctx.emit(App::new(
                    Source::Portable {
                        path: format!("p{i}"),
                    },
                    format!("p{i}"),
                ));
            }
            Ok(())
        }
    }

    struct Broken;
    impl Scanner for Broken {
        fn tier(&self) -> u8 {
            1
        }
        fn source(&self) -> &'static str {
            "wsl"
        }
        fn scan(&self, _: &ScanCtx) -> Result<(), String> {
            panic!("boom")
        }
    }

    #[test]
    fn errors_are_isolated() {
        let e = temp_engine();
        e.run_tiers(
            vec![Box::new(Flaky), Box::new(Broken)],
            Arc::new(AtomicBool::new(false)),
        );
        assert_eq!(e.apps.lock().unwrap().len(), 4);
    }
}
