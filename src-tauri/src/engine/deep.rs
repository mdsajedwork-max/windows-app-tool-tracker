//! Tier 4 (deep): runs in the elevated helper. Real sizes, portable tools, leftover candidates,
//! BAM/Prefetch last-used. Falls back to reduced depth when UAC is declined.

use super::usage::{self, Sig, Target};
use super::{App, Engine, Ev, Size, Source, UninstallKind};
use crate::helper_ipc::Elevation;
use common::protocol::{Req, Resp};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

pub fn run(engine: &Arc<Engine>, elev: &Elevation) {
    let h = match elev.get(engine) {
        Ok(h) => h,
        Err(_) => {
            engine.send(Ev::Deep {
                done: 0,
                total: 0,
                phase: "unavailable".into(),
            });
            return;
        }
    };
    let t = std::time::Instant::now();

    if let Ok(Resp::Usage { bam, prefetch }) = h.request(&Req::ReadUsage, |_| {}) {
        let mut sigs: Vec<Sig> = bam
            .into_iter()
            .map(|(p, at)| Sig::new("BAM", Target::Path(p), at))
            .collect();
        sigs.extend(prefetch.into_iter().map(|p| {
            let at = p.times.first().copied().unwrap_or(p.modified);
            let target = match p.path {
                Some(path) => Target::Path(path),
                None => Target::ExeName(p.exe),
            };
            Sig {
                runs: p.runs,
                times: p.times,
                ..Sig::new("Prefetch", target, at)
            }
        }));
        usage::apply(engine, sigs);
    }

    let (dirs, mut exclude) = {
        let apps = engine.apps.lock().unwrap();
        let dirs: Vec<String> = apps
            .values()
            .filter_map(|a| a.install_dir.clone())
            .filter(|d| d.len() > 3)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let exclude: Vec<String> = dirs
            .iter()
            .map(|d| format!("{}\\", d.trim_end_matches('\\').to_lowercase()))
            .collect();
        (dirs, exclude)
    };
    exclude.extend(
        super::pkgs::roots()
            .into_iter()
            .map(|(_, p)| format!("{}\\", p.to_string_lossy().to_lowercase())),
    );
    let op = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64;
    let resp = h.request(
        &Req::ScanVolumes {
            op,
            dirs,
            exclude,
            profile: elev.profile.clone(),
        },
        |r| {
            if let Resp::Progress { done, total, phase } = r {
                engine.send(Ev::Deep {
                    done: *done,
                    total: *total,
                    phase: phase.clone(),
                });
            }
        },
    );
    match resp {
        Ok(Resp::Volumes {
            sizes,
            exes,
            folders,
            errors,
        }) => {
            apply_sizes(engine, &sizes);
            apply_portable(engine, &elev.profile, exes);
            *engine.leftover_folders.lock().unwrap() = folders;
            for e in errors {
                engine.send(Ev::Error {
                    source: "deep".into(),
                    msg: e,
                });
            }
        }
        Ok(Resp::Err { msg }) => engine.send(Ev::Error {
            source: "deep".into(),
            msg,
        }),
        Ok(_) => {}
        Err(e) => engine.send(Ev::Error {
            source: "deep".into(),
            msg: e.to_string(),
        }),
    }
    engine.persist();
    let ms = t.elapsed().as_millis() as u64;
    engine.log(&format!("tier 4 (deep): {ms} ms"));
    engine.send(Ev::Deep {
        done: 1,
        total: 1,
        phase: "done".into(),
    });
    engine.send(Ev::Tier {
        tier: 4,
        state: "done".into(),
        ms,
        count: 0,
    });
}

fn apply_sizes(engine: &Engine, sizes: &[(String, u64)]) {
    let by_dir: HashMap<String, u64> = sizes
        .iter()
        .map(|(d, s)| (d.trim_end_matches('\\').to_lowercase(), *s))
        .collect();
    let ids: Vec<(String, String)> = engine
        .apps
        .lock()
        .unwrap()
        .values()
        .filter_map(|a| {
            Some((
                a.id.clone(),
                a.install_dir
                    .as_ref()?
                    .trim_end_matches('\\')
                    .to_lowercase(),
            ))
        })
        .collect();
    for (id, dir) in ids {
        if let Some(&s) = by_dir.get(&dir) {
            engine.update(&id, |a| a.size = Size::Measured(s));
        }
    }
}

/// Groups executables found outside every known install location into portable apps:
/// one app per folder, or per exe when it sits loose in a general folder (Downloads, Desktop...).
/// ponytail: nested tool folders (tool\bin\x.exe + tool\y.exe) become two entries; group by top folder if that gets noisy.
pub fn group_portable(profile: &str, exes: Vec<(String, u64, u64)>) -> Vec<App> {
    let general: HashSet<String> = ["", r"\Downloads", r"\Desktop", r"\Documents"]
        .iter()
        .map(|s| format!("{profile}{s}").to_lowercase())
        .collect();
    let mut by_dir: HashMap<String, Vec<(String, u64, u64)>> = HashMap::new();
    for e in exes {
        let dir = Path::new(&e.0)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        by_dir.entry(dir).or_default().push(e);
    }
    let mut out = Vec::new();
    for (dir, list) in by_dir {
        if general.contains(&dir.to_lowercase()) || dir.len() <= 3 {
            for (path, size, _) in list {
                let name = Path::new(&path)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                let mut a = App::new(Source::Portable { path: path.clone() }, name);
                a.size = Size::Measured(size);
                a.exes = vec![path];
                a.uninstall = UninstallKind::Recycle;
                out.push(a);
            }
        } else {
            let name = Path::new(&dir)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| dir.clone());
            let mut a = App::new(Source::Portable { path: dir.clone() }, name);
            a.size = Size::Measured(list[0].2);
            a.install_dir = Some(dir);
            a.exes = list.into_iter().map(|e| e.0).collect();
            a.uninstall = UninstallKind::Recycle;
            out.push(a);
        }
    }
    out
}

fn apply_portable(engine: &Engine, profile: &str, exes: Vec<(String, u64, u64)>) {
    let apps = group_portable(profile, exes);
    let keep: HashSet<String> = apps.iter().map(|a| a.id.clone()).collect();
    let gone: Vec<String> = engine
        .apps
        .lock()
        .unwrap()
        .values()
        .filter(|a| a.source.scanner() == "portable" && !keep.contains(&a.id))
        .map(|a| a.id.clone())
        .collect();
    for id in gone {
        engine.remove(&id);
    }
    for a in apps {
        engine.upsert(a);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_grouping() {
        let p = r"C:\Users\me";
        let apps = group_portable(
            p,
            vec![
                (r"C:\Users\me\Downloads\putty.exe".into(), 10, 999),
                (r"C:\Tools\sysinternals\procmon.exe".into(), 5, 300),
                (r"C:\Tools\sysinternals\procexp.exe".into(), 5, 300),
            ],
        );
        let mut names: Vec<(String, u64)> = apps
            .iter()
            .map(|a| {
                (
                    a.name.clone(),
                    match a.size {
                        Size::Measured(s) => s,
                        _ => 0,
                    },
                )
            })
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec![("putty".into(), 10), ("sysinternals".into(), 300)]
        );
    }
}
