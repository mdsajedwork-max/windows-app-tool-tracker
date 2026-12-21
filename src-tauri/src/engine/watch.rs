//! Live updates: registry change notifications, Store package events, package folder watchers,
//! and a rescan after the PC wakes from sleep. Each change re-runs only the affected scanner.

use super::Engine;
use crossbeam_channel::{unbounded, Sender};
use notify::{RecursiveMode, Watcher};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::ApplicationModel::{
    PackageCatalog, PackageInstallingEventArgs, PackageUninstallingEventArgs,
};
use windows::Foundation::TypedEventHandler;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Registry::{
    RegNotifyChangeKeyValue, HKEY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};

pub fn start(engine: Arc<Engine>) {
    let (tx, rx) = unbounded::<&'static str>();

    // Debounce: collect sources for 1 s after the first change, then rescan each once.
    let e = engine.clone();
    std::thread::spawn(move || {
        while let Ok(first) = rx.recv() {
            let mut set = HashSet::from([first]);
            let until = Instant::now() + Duration::from_secs(1);
            while let Ok(s) = rx.recv_deadline(until) {
                set.insert(s);
            }
            for s in set {
                e.rescan_source(s);
            }
        }
    });

    for (hive, ..) in super::registry::HIVES {
        registry(hive, tx.clone());
    }
    appx(tx.clone());
    folders(tx.clone());
    wake(tx);
}

fn registry(hive: &'static str, tx: Sender<&'static str>) {
    std::thread::spawn(move || {
        let Some(key) = super::registry::open_hive(hive) else {
            return;
        };
        let hkey = HKEY(key.raw_handle() as _);
        let Ok(ev) = (unsafe { CreateEventW(None, false, false, None) }) else {
            return;
        };
        loop {
            let r = unsafe {
                RegNotifyChangeKeyValue(
                    hkey,
                    true,
                    REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET,
                    Some(HANDLE(ev.0)),
                    true,
                )
            };
            if r.is_err() {
                return;
            }
            unsafe { WaitForSingleObject(ev, INFINITE) };
            let _ = tx.send("registry");
        }
    });
}

fn appx(tx: Sender<&'static str>) {
    std::thread::spawn(move || {
        let Ok(cat) = PackageCatalog::OpenForCurrentUser() else {
            return;
        };
        let t1 = tx.clone();
        let _a = cat.PackageInstalling(&TypedEventHandler::<
            PackageCatalog,
            PackageInstallingEventArgs,
        >::new(move |_, args| {
            if args
                .as_ref()
                .and_then(|a| a.IsComplete().ok())
                .unwrap_or(false)
            {
                let _ = t1.send("appx");
            }
            Ok(())
        }));
        let _b = cat.PackageUninstalling(&TypedEventHandler::<
            PackageCatalog,
            PackageUninstallingEventArgs,
        >::new(move |_, args| {
            if args
                .as_ref()
                .and_then(|a| a.IsComplete().ok())
                .unwrap_or(false)
            {
                let _ = tx.send("appx");
            }
            Ok(())
        }));
        // Keep the catalog and handlers alive.
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

fn folders(tx: Sender<&'static str>) {
    std::thread::spawn(move || {
        let roots = super::pkgs::roots();
        let paths: Vec<(&'static str, std::path::PathBuf)> =
            roots.into_iter().filter(|(_, p)| p.exists()).collect();
        let map = paths.clone();
        let mut w = match notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                for p in ev.paths {
                    if let Some((mgr, _)) = map.iter().find(|(_, root)| p.starts_with(root)) {
                        let _ = tx.send(mgr);
                    }
                }
            }
        }) {
            Ok(w) => w,
            Err(_) => return,
        };
        for (_, p) in &paths {
            let _ = w.watch(p, RecursiveMode::NonRecursive);
        }
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

/// A wall-clock jump much larger than the sleep means the PC was asleep: rescan tier 1.
fn wake(tx: Sender<&'static str>) {
    std::thread::spawn(move || loop {
        let before = std::time::SystemTime::now();
        std::thread::sleep(Duration::from_secs(10));
        if before.elapsed().unwrap_or_default() > Duration::from_secs(60) {
            let _ = tx.send("registry");
        }
    });
}
