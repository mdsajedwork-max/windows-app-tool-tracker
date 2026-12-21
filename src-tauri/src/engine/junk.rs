//! Junk cleaner: folders left behind by uninstalled software, old temp files, crash dumps and
//! download caches. Each item is rated safe / review / company and cleaned to the Recycle Bin.

use super::company::Company;
use super::{norm, App, Engine};
use crate::cleanup;
use crate::helper_ipc::Elevation;
use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Clone, Debug, Default)]
pub struct Junk {
    pub path: String,
    pub name: String,
    /// leftover | temp | crash | cache
    pub group: String,
    pub size: u64,
    pub files: u64,
    /// Newest change inside, unix seconds.
    pub modified: u64,
    /// safe | review | company
    pub safety: String,
    pub reason: String,
    /// Outside the user's profile: needs admin, Pro mode only.
    pub machine: bool,
    /// Entries recycled one by one (temp, dumps, caches). Empty: `path` is a left-behind folder.
    #[serde(skip)]
    pub parts: Vec<String>,
}

/// The last scan; cleaning only accepts its paths. ponytail: a static, one engine per process.
static LAST: Mutex<Vec<Junk>> = Mutex::new(Vec::new());

const DAY: u64 = 86_400;
const PROGRAMS: &[&str] = &["exe", "dll", "sys", "msi"];
const DOCS: &[&str] = &[
    "doc", "docx", "xls", "xlsx", "ppt", "pptx", "pdf", "psd", "kdbx", "sav", "wallet", "pem",
    "pfx", "key",
];
/// Windows' own folders under AppData / ProgramData that no uninstall entry owns, and the
/// parents of the cache groups below (listed there instead).
const WINDOWS_OWN: &[&str] = &[
    "connecteddevicesplatform",
    "d3dscache",
    "crashdumps",
    "comms",
    "placeholdertilelogofolder",
    "publishers",
    "virtualstore",
    "peerdistrepub",
    "history",
    "temporaryinternetfiles",
    "elevateddiagnostics",
    "usoprivate",
    "windowsholographicdevices",
    "npmcache",
    "pip",
    "yarn",
    "nuget",
];

/// Name parts too common to tie a folder to an app ("dev.prism.manager" → only "prism" counts).
const GENERIC: &[&str] = &[
    "desktop", "launcher", "updater", "update", "services", "service", "manager", "data", "cache",
    "setup", "helper", "client", "apps", "local", "roaming", "user", "users", "common", "shared",
];

/// Folder names Windows and Visual Studio own (machine-wide), never left behind by an app.
fn windows_own(f: &str) -> bool {
    WINDOWS_OWN.contains(&f)
        || f.starts_with("windows")
        || f.starts_with("microsoft")
        || [
            "dotnet",
            "referenceassemblies",
            "msbuild",
            "modifiablewindowsapps",
            "uninstallinformation",
        ]
        .contains(&f)
}

/// Names that tie a folder to an installed app: name, publisher, first word of the name, exe names.
pub fn owners(apps: &[App]) -> Vec<String> {
    let mut o: Vec<String> = Vec::new();
    for a in apps {
        o.push(norm(&a.name));
        o.extend(a.publisher.as_deref().map(norm));
        o.extend(a.name.split_whitespace().next().map(norm));
        o.extend(
            a.exes
                .iter()
                .filter_map(|e| Path::new(e).file_stem().map(|s| norm(&s.to_string_lossy()))),
        );
    }
    o.retain(|n| n.len() >= 3);
    o.sort();
    o.dedup();
    o
}

/// True when the folder name belongs to one of the owners. Errs towards "owned": a skipped
/// folder only hides junk, a wrong match would offer an app's data for removal.
pub fn owned(folder_name: &str, owners: &[String]) -> bool {
    let f = norm(folder_name);
    let parts: Vec<String> = folder_name
        .split(['.', '-', '_', ' '])
        .map(norm)
        .filter(|s| s.len() >= 4 && !GENERIC.contains(&s.as_str()))
        .collect();
    owners.iter().any(|o| {
        cleanup::name_matches(&f, o)
            || (o.len() >= 5 && f.starts_with(o.as_str()))
            || (f.len() >= 5 && o.ends_with(f.as_str()))
            || parts.iter().any(|p| cleanup::name_matches(p, o) || p == o)
    })
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn secs(t: std::io::Result<SystemTime>) -> u64 {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn ago(days: u64) -> String {
    match days {
        0 => "today".into(),
        1 => "yesterday".into(),
        2..=59 => format!("{days} days ago"),
        60..=729 => format!("{} months ago", days / 30),
        _ => format!("{} years ago", days / 365),
    }
}

#[derive(Default, Debug)]
pub struct Stats {
    pub size: u64,
    pub files: u64,
    pub newest: u64,
    pub programs: bool,
    pub docs: bool,
}

/// Size, file count, newest change and what kinds of files a file or folder holds. Links are not followed.
pub fn stats(p: &Path) -> Stats {
    let mut s = Stats::default();
    let Ok(m) = std::fs::symlink_metadata(p) else {
        return s;
    };
    if m.is_file() {
        add(&mut s, p, &m);
    } else {
        walk(p, &mut s);
    }
    if s.files == 0 {
        s.newest = secs(m.modified());
    }
    s
}

fn add(s: &mut Stats, p: &Path, m: &std::fs::Metadata) {
    s.size += m.len();
    s.files += 1;
    s.newest = s.newest.max(secs(m.modified()));
    let ext = p
        .extension()
        .map(|x| x.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    s.programs |= PROGRAMS.contains(&ext.as_str());
    s.docs |= DOCS.contains(&ext.as_str());
}

/// Plain recursive read_dir: on Windows `DirEntry::metadata` comes from the directory listing
/// itself, so there is no extra open per file (jwalk's metadata() opens every file again).
fn walk(dir: &Path, s: &mut Stats) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        if m.is_symlink() {
            continue; // junctions point elsewhere
        } else if m.is_dir() {
            walk(&e.path(), s);
        } else {
            add(s, &e.path(), &m);
        }
    }
}

/// Safe when nothing about a left-behind folder suggests it is still wanted; Review with the reasons otherwise.
pub fn rate(machine: bool, s: &Stats, now: u64) -> (&'static str, String) {
    let age = now.saturating_sub(s.newest) / DAY;
    let mut why: Vec<String> = Vec::new();
    if machine {
        why.push("Machine-wide folder".into());
    }
    if s.programs {
        why.push("Contains programs".into());
    }
    if s.docs {
        why.push("Contains documents, keys or saves".into());
    }
    if age < 30 {
        why.push(format!("Changed {}", ago(age)));
    }
    if s.size > 1 << 30 {
        why.push("Larger than 1 GB".into());
    }
    if why.is_empty() {
        (
            "safe",
            format!("No installed app uses it; last changed {}", ago(age)),
        )
    } else {
        ("review", why.join(" · "))
    }
}

/// Folders one level under the leftover roots that no installed app uses or matches.
pub fn left_behind(
    roots: &[String],
    profile: &str,
    apps: &[App],
    company: &Company,
    now: u64,
) -> Vec<Junk> {
    let lowerset = |v: Vec<String>| -> Vec<String> {
        v.into_iter()
            .map(|d| d.trim_end_matches('\\').to_lowercase())
            .filter(|d| d.len() > 3)
            .collect()
    };
    let mut used = lowerset(apps.iter().filter_map(|a| a.install_dir.clone()).collect());
    used.extend(lowerset(
        super::pkgs::roots()
            .into_iter()
            .map(|(_, p)| p.to_string_lossy().to_string())
            .collect(),
    ));
    let owners = owners(apps);
    let home = format!("{}\\", profile.to_lowercase());
    // Cheap name checks first, one thread; then measure the few candidates in parallel.
    let mut seen = std::collections::HashSet::new();
    let mut cand: Vec<(PathBuf, String)> = Vec::new();
    for root in roots {
        for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
            let Ok(t) = e.file_type() else { continue };
            if !t.is_dir() || t.is_symlink() {
                continue; // junctions like "Application Data" point elsewhere
            }
            let path = e.path().to_string_lossy().to_string();
            let lower = path.to_lowercase();
            let name = e.file_name().to_string_lossy().to_string();
            let f = norm(&name);
            if !common::is_safe_leftover(&path, profile)
                || f.is_empty()
                || windows_own(&f)
                || used.iter().any(|d| {
                    d == &lower
                        || d.starts_with(&format!("{lower}\\"))
                        || lower.starts_with(&format!("{d}\\"))
                })
                || owned(&name, &owners)
                || !seen.insert(lower)
            {
                continue;
            }
            cand.push((e.path(), name));
        }
    }
    cand.into_par_iter()
        .map(|(p, name)| {
            let path = p.to_string_lossy().to_string();
            let machine = profile.is_empty() || !path.to_lowercase().starts_with(&home);
            let s = stats(&p);
            let (safety, reason) = if company.is_agent(&name) {
                ("company", company.reason())
            } else {
                rate(machine, &s, now)
            };
            Junk {
                path,
                name,
                group: "leftover".into(),
                size: s.size,
                files: s.files,
                modified: s.newest,
                safety: safety.into(),
                reason,
                machine,
                parts: vec![],
            }
        })
        .collect()
}

/// One item for a folder whose entries are garbage once older than `min_days`.
pub fn group(
    dir: &Path,
    name: &str,
    group: &str,
    reason: &str,
    min_days: u64,
    now: u64,
) -> Option<Junk> {
    let mut j = Junk {
        path: dir.to_string_lossy().to_string(),
        name: name.into(),
        group: group.into(),
        safety: "safe".into(),
        reason: reason.into(),
        ..Default::default()
    };
    let entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    let old: Vec<(PathBuf, Stats)> = entries
        .into_par_iter()
        .map(|p| {
            let s = stats(&p);
            (p, s)
        })
        .filter(|(_, s)| now.saturating_sub(s.newest) >= min_days * DAY)
        .collect();
    for (p, s) in old {
        j.size += s.size;
        j.files += s.files;
        j.modified = j.modified.max(s.newest);
        j.parts.push(p.to_string_lossy().to_string());
    }
    (!j.parts.is_empty()).then_some(j)
}

fn env(k: &str) -> PathBuf {
    PathBuf::from(std::env::var(k).unwrap_or_default())
}

pub fn scan(engine: &Engine, profile: &str) -> Vec<Junk> {
    let t = std::time::Instant::now();
    let now = now();
    let apps: Vec<App> = engine.apps.lock().unwrap().values().cloned().collect();
    let company = engine.company.lock().unwrap().clone();
    let local = env("LOCALAPPDATA");
    let wer = local.join(r"Microsoft\Windows\WER");
    let groups = [
        (
            env("TEMP"),
            "Temporary files",
            "temp",
            "Untouched for a week; programs recreate what they need",
            7,
        ),
        (
            local.join("CrashDumps"),
            "Crash dumps",
            "crash",
            "Memory dumps written when apps crashed",
            0,
        ),
        (
            wer.join("ReportArchive"),
            "Error reports (sent)",
            "crash",
            "Windows error reports already sent",
            0,
        ),
        (
            wer.join("ReportQueue"),
            "Error reports (queued)",
            "crash",
            "Windows error reports waiting to be sent",
            0,
        ),
        (
            local.join(r"npm-cache\_cacache"),
            "npm download cache",
            "cache",
            "Refilled on the next npm install",
            0,
        ),
        (
            local.join(r"pip\cache"),
            "pip download cache",
            "cache",
            "Refilled on the next pip install",
            0,
        ),
        (
            local.join(r"Yarn\Cache"),
            "Yarn download cache",
            "cache",
            "Refilled on the next yarn install",
            0,
        ),
        (
            local.join(r"NuGet\v3-cache"),
            "NuGet download cache",
            "cache",
            "Refilled on the next restore",
            0,
        ),
    ];
    let (mut out, found) = rayon::join(
        || {
            left_behind(
                &common::leftover_roots(profile),
                profile,
                &apps,
                &company,
                now,
            )
        },
        || {
            groups
                .par_iter()
                .filter_map(|(d, n, g, r, days)| group(d, n, g, r, *days, now))
                .collect::<Vec<_>>()
        },
    );
    out.extend(found);
    out.sort_by(|a, b| a.group.cmp(&b.group).then(b.size.cmp(&a.size)));
    engine.log(&format!(
        "junk: {} items in {} ms",
        out.len(),
        t.elapsed().as_millis()
    ));
    *LAST.lock().unwrap() = out.clone();
    out
}

/// Company items never; machine-wide folders only in Pro mode.
pub fn may_clean(j: &Junk, pro: bool) -> Result<(), String> {
    if j.safety == "company" {
        return Err(j.reason.clone());
    }
    if j.machine && !pro {
        return Err("Machine-wide folder: only removable in Pro mode.".into());
    }
    Ok(())
}

#[derive(Serialize)]
pub struct Cleaned {
    pub path: String,
    pub ok: bool,
    pub msg: String,
}

/// Moves items of the last scan to the Recycle Bin. Locked files in groups are skipped and counted.
pub fn clean(engine: &Engine, elev: &Elevation, paths: Vec<String>) -> Vec<Cleaned> {
    let pro = engine.pro();
    paths
        .into_iter()
        .map(|path| {
            let found = LAST
                .lock()
                .unwrap()
                .iter()
                .find(|j| j.path.eq_ignore_ascii_case(&path))
                .cloned();
            let r = match found {
                None => Err("Not in the last scan; scan again.".to_string()),
                Some(j) => may_clean(&j, pro).and_then(|_| {
                    if j.parts.is_empty() {
                        cleanup::delete_leftover(engine, elev, &j.path).map(|_| String::new())
                    } else {
                        // One shell call for the whole group; if a locked file stops it,
                        // the rest go one by one so only locked entries stay behind.
                        if common::recycle_all(&j.parts).is_err() {
                            for p in j.parts.iter().filter(|p| Path::new(p).exists()) {
                                let _ = common::recycle(p);
                            }
                        }
                        let skipped = j.parts.iter().filter(|p| Path::new(p).exists()).count();
                        Ok(match skipped {
                            0 => String::new(),
                            n => format!("{n} in use, skipped"),
                        })
                    }
                }),
            };
            if r.is_ok() {
                LAST.lock()
                    .unwrap()
                    .retain(|j| !j.path.eq_ignore_ascii_case(&path));
            }
            match r {
                Ok(msg) => Cleaned {
                    path,
                    ok: true,
                    msg,
                },
                Err(msg) => Cleaned {
                    path,
                    ok: false,
                    msg,
                },
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::Source;
    use super::*;
    use std::fs;

    fn old(p: &Path, days: u64) {
        let t = SystemTime::now() - std::time::Duration::from_secs(days * DAY);
        fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    #[test]
    fn finds_and_rates_left_behind() {
        let profile = std::env::temp_dir().join(format!("toolshed-junk-{}", std::process::id()));
        let roaming = profile.join(r"AppData\Roaming");
        for (dir, file, days) in [
            ("OldTool", "settings.ini", 200),
            ("OldGame", "game.exe", 200),
            ("Android", "x.ini", 200),
            ("Fresh", "a.ini", 1),
        ] {
            fs::create_dir_all(roaming.join(dir)).unwrap();
            let f = roaming.join(dir).join(file);
            fs::write(&f, b"x").unwrap();
            old(&f, days);
        }
        let studio = App::new(
            Source::Registry {
                hive: "HKLM64".into(),
                key: "AS".into(),
            },
            "Android Studio",
        );
        let p = profile.to_string_lossy().to_string();
        let roots = vec![roaming.to_string_lossy().to_string()];
        let mut got: Vec<(String, String)> =
            left_behind(&roots, &p, &[studio], &Company::default(), now())
                .into_iter()
                .map(|j| (j.name, j.safety))
                .collect();
        got.sort();
        fs::remove_dir_all(&profile).ok();
        assert_eq!(
            got,
            [
                ("Fresh".into(), "review".into()),
                ("OldGame".into(), "review".into()),
                ("OldTool".into(), "safe".into())
            ]
        );
    }

    #[test]
    fn ownership() {
        let app = |name: &str, exe: &str| {
            let mut a = App::new(
                Source::Registry {
                    hive: "HKCU".into(),
                    key: name.into(),
                },
                name,
            );
            a.exes = vec![exe.into()];
            a
        };
        let o = owners(&[
            app("VLC media player", r"C:\VLC\vlc.exe"),
            app("Prism", r"C:\P\prism.exe"),
            app("Claude", r"C:\C\claude.exe"),
            app("@fission-ai/openspec", r"C:\n\openspec.cmd"),
            app("BlueStacks Services", r"C:\B\HD-Player.exe"),
        ]);
        for f in [
            "vlc",
            "dev.prism.manager",
            "Claude-Data",
            "openspec",
            "HD-Player",
        ] {
            assert!(owned(f, &o), "{f} should be owned");
        }
        for f in ["Code", "Antigravity", "Voidstar", "ai.opencode.desktop"] {
            assert!(!owned(f, &o), "{f} should not be owned");
        }
        assert!(windows_own("windowsmail") && windows_own("msbuild") && !windows_own("voidstar"));
    }

    #[test]
    fn clean_rules() {
        let j = |safety: &str, machine| Junk {
            safety: safety.into(),
            machine,
            ..Default::default()
        };
        assert!(may_clean(&j("company", false), true).is_err());
        assert!(may_clean(&j("review", true), false).is_err());
        assert!(may_clean(&j("review", true), true).is_ok());
        assert!(may_clean(&j("safe", false), false).is_ok());
    }

    /// This PC's junk (app must be stopped): `cargo test junk_here -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn junk_here() {
        let dir = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("Toolshed");
        let e = Engine::new(dir);
        let profile = std::env::var("USERPROFILE").unwrap();
        let t = std::time::Instant::now();
        let list = scan(&e, &profile);
        println!("JUNK TIME {} ms", t.elapsed().as_millis());
        let t = std::time::Instant::now();
        scan(&e, &profile);
        println!("JUNK TIME again {} ms", t.elapsed().as_millis());
        for j in list {
            println!(
                "JUNK {:7} {:8} {:>10} {:>6} | {} | {} | {}",
                j.safety, j.group, j.size, j.files, j.name, j.reason, j.path
            );
        }
    }
}
