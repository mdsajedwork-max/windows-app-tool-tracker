//! Last-used signals and how they are matched to apps.
//! UserAssist (no admin, Explorer launches only) -> low confidence.
//! BAM and Prefetch (from the elevated helper, every exe run) -> high confidence.

use super::recorder::{Pf, Ua};
use super::{Confidence, Engine, LastUsed, Signal, Source};
use std::collections::HashMap;
use std::path::Path;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

pub enum Target {
    Path(String),
    ExeName(String),
    AppxFamily(String),
}

pub struct Sig {
    pub kind: &'static str,
    pub target: Target,
    pub at: i64,
    /// Launch count (UserAssist, Prefetch); 0 when the source has none.
    pub runs: u32,
    /// UserAssist: times brought to the front, and time in focus.
    pub focus_n: u32,
    pub focus_ms: u64,
    /// Prefetch: last run times, newest first.
    pub times: Vec<i64>,
}

impl Sig {
    pub fn new(kind: &'static str, target: Target, at: i64) -> Sig {
        Sig {
            kind,
            target,
            at,
            runs: 0,
            focus_n: 0,
            focus_ms: 0,
            times: vec![],
        }
    }
}

/// Finds the inventory app an exe path belongs to: exact exe, else the longest install folder that contains it.
pub struct Matcher {
    index: Vec<(String, Option<String>, Vec<String>, Option<String>)>,
}

impl Matcher {
    pub fn new(engine: &Engine) -> Matcher {
        let index = engine
            .apps
            .lock()
            .unwrap()
            .values()
            .map(|a| {
                let fam = match &a.source {
                    Source::Appx { family, .. } => Some(family.to_lowercase()),
                    _ => None,
                };
                let dir = a
                    .install_dir
                    .as_ref()
                    .map(|d| format!("{}\\", d.trim_end_matches('\\').to_lowercase()))
                    .filter(|d| d.len() > 4);
                (
                    a.id.clone(),
                    dir,
                    a.exes.iter().map(|e| e.to_lowercase()).collect(),
                    fam,
                )
            })
            .collect();
        Matcher { index }
    }

    pub fn ids(&self, t: &Target) -> Vec<&str> {
        match t {
            Target::Path(p) => self.path(p).into_iter().collect(),
            Target::ExeName(n) => self
                .index
                .iter()
                .filter(|x| {
                    x.2.iter().any(|e| {
                        Path::new(e)
                            .file_name()
                            .is_some_and(|f| f.to_string_lossy() == *n)
                    })
                })
                .map(|x| x.0.as_str())
                .collect(),
            Target::AppxFamily(f) => {
                let f = f.to_lowercase();
                self.index
                    .iter()
                    .filter(|x| x.3.as_deref() == Some(f.as_str()))
                    .map(|x| x.0.as_str())
                    .collect()
            }
        }
    }

    /// The single best app for an exe path.
    pub fn path(&self, p: &str) -> Option<&str> {
        let p = p.to_lowercase();
        if let Some(x) = self.index.iter().find(|x| x.2.contains(&p)) {
            return Some(&x.0);
        }
        self.index
            .iter()
            .filter_map(|x| {
                x.1.as_ref()
                    .filter(|d| p.starts_with(d.as_str()))
                    .map(|d| (x.0.as_str(), d.len()))
            })
            .max_by_key(|x| x.1)
            .map(|x| x.0)
    }
}

const KNOWN_FOLDERS: &[(&str, &str)] = &[
    (
        "{6D809377-6AF0-444B-8957-A3773F02200E}",
        r"C:\Program Files",
    ),
    (
        "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}",
        r"C:\Program Files (x86)",
    ),
    ("{F38BF404-1D43-42F2-9305-67DE0B28FC23}", r"C:\Windows"),
    (
        "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}",
        r"C:\Windows\System32",
    ),
    (
        "{D65231B0-B2F1-4857-A4CE-A8E7C6EA7D27}",
        r"C:\Windows\SysWOW64",
    ),
];

fn rot13(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='z' => (((c as u8 - b'a' + 13) % 26) + b'a') as char,
            'A'..='Z' => (((c as u8 - b'A' + 13) % 26) + b'A') as char,
            _ => c,
        })
        .collect()
}

/// UserAssist entries: exe paths, shortcut paths (resolved through the shortcut map) and Store app ids.
pub fn user_assist(shortcuts: &HashMap<String, String>) -> Vec<Sig> {
    let mut out = Vec::new();
    let Ok(ua) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist")
    else {
        return out;
    };
    let programs = std::env::var("APPDATA")
        .map(|a| format!(r"{a}\Microsoft\Windows\Start Menu\Programs"))
        .unwrap_or_default();
    let common = std::env::var("ProgramData")
        .map(|a| format!(r"{a}\Microsoft\Windows\Start Menu\Programs"))
        .unwrap_or_default();
    for guid in ua.enum_keys().flatten() {
        let Ok(count) = ua.open_subkey(format!(r"{guid}\Count")) else {
            continue;
        };
        for (name, val) in count.enum_values().flatten() {
            if val.bytes.len() < 68 {
                continue;
            }
            let ft = u64::from_le_bytes(val.bytes[60..68].try_into().unwrap());
            if ft == 0 {
                continue;
            }
            // Bytes 4..8: launch count (often left at 0 by current Windows). 8..12: focus count. 12..16: focus time in ms.
            let runs = u32::from_le_bytes(val.bytes[4..8].try_into().unwrap());
            let focus_n = u32::from_le_bytes(val.bytes[8..12].try_into().unwrap());
            let focus_ms = u32::from_le_bytes(val.bytes[12..16].try_into().unwrap()) as u64;
            let at = common::filetime_to_unix(ft);
            let mut path = rot13(&name);
            for (g, real) in KNOWN_FOLDERS.iter().chain(
                [
                    ("{A77F5D77-2E2B-44C3-A6A2-ABA601054A51}", programs.as_str()),
                    ("{0139D44E-6AFE-49F2-8690-3DAFCAE6FFB8}", common.as_str()),
                ]
                .iter(),
            ) {
                if let Some(rest) = path.strip_prefix(g) {
                    path = format!("{real}{rest}");
                    break;
                }
            }
            let lower = path.to_lowercase();
            let target = if lower.ends_with(".lnk") {
                match shortcuts.get(&lower) {
                    Some(t) => Target::Path(t.clone()),
                    None => continue,
                }
            } else if lower.ends_with(".exe") && path.contains('\\') {
                Target::Path(path)
            } else if let Some((fam, _)) = path.split_once('!') {
                Target::AppxFamily(fam.to_string())
            } else {
                continue;
            };
            out.push(Sig {
                runs,
                focus_n,
                focus_ms,
                ..Sig::new("UserAssist", target, at)
            });
        }
    }
    out
}

pub fn apply_unelevated(engine: &Engine) {
    let sc = engine.shortcuts.lock().unwrap().clone();
    apply(engine, user_assist(&sc));
}

/// Matches signals to apps and sets last-used: most recent date wins, confidence = best signal kind.
/// Launch counts go to the usage store (several entries for one app: the largest, not the sum,
/// since an exe and its shortcut can both count the same launch).
pub fn apply(engine: &Engine, sigs: Vec<Sig>) {
    let m = Matcher::new(engine);
    let mut found: HashMap<String, Vec<Signal>> = HashMap::new();
    let mut ua: HashMap<String, Ua> = HashMap::new();
    let mut pf: HashMap<String, Pf> = HashMap::new();
    for s in &sigs {
        for id in m.ids(&s.target) {
            found.entry(id.to_string()).or_default().push(Signal {
                kind: s.kind.to_string(),
                at: s.at,
            });
            if s.kind == "UserAssist" && (s.runs > 0 || s.focus_ms > 0) {
                let u = ua.entry(id.to_string()).or_default();
                u.runs = u.runs.max(s.runs);
                u.focus_n = u.focus_n.max(s.focus_n);
                u.focus_ms = u.focus_ms.max(s.focus_ms);
                u.last = u.last.max(s.at);
            }
            if s.kind == "Prefetch" && s.runs > 0 && pf.get(id).is_none_or(|p| p.runs < s.runs) {
                pf.insert(
                    id.to_string(),
                    Pf {
                        runs: s.runs,
                        times: s.times.clone(),
                    },
                );
            }
        }
    }
    for (id, u) in ua {
        engine.usage.set_windows(&id, Some(u), None);
    }
    for (id, p) in pf {
        engine.usage.set_windows(&id, None, Some(p));
    }
    let kinds: Vec<&str> = sigs.iter().map(|s| s.kind).collect();
    for (id, mut list) in found {
        engine.update(&id, |a| {
            // Replace signals of the kinds just read, keep the others.
            a.last_used
                .signals
                .retain(|x| !kinds.contains(&x.kind.as_str()));
            list.sort_by_key(|s| std::cmp::Reverse(s.at));
            let mut seen = Vec::new();
            for s in list {
                if !seen.contains(&s.kind) {
                    seen.push(s.kind.clone());
                    a.last_used.signals.push(s);
                }
            }
            a.last_used = combine(&a.last_used.signals);
        });
    }
}

/// Toolshed saw the app start or run: its own last-used signal.
pub fn mark_seen(engine: &Engine, id: &str, at: i64) {
    engine.update(id, |a| {
        a.last_used.signals.retain(|s| s.kind != "Toolshed");
        a.last_used.signals.push(Signal {
            kind: "Toolshed".into(),
            at,
        });
        a.last_used = combine(&a.last_used.signals);
    });
}

pub fn combine(signals: &[Signal]) -> LastUsed {
    let at = signals.iter().map(|s| s.at).max();
    let confidence = if signals
        .iter()
        .any(|s| matches!(s.kind.as_str(), "BAM" | "Prefetch" | "Toolshed"))
    {
        Confidence::High
    } else if signals.is_empty() {
        Confidence::Unknown
    } else {
        Confidence::Low
    };
    LastUsed {
        at,
        confidence,
        signals: signals.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rot() {
        assert_eq!(rot13("P:\\Hfref"), "C:\\Users");
    }

    #[test]
    fn confidence_rules() {
        let s = |k: &str, at| Signal { kind: k.into(), at };
        assert_eq!(combine(&[]).confidence, Confidence::Unknown);
        assert_eq!(combine(&[s("UserAssist", 5)]).confidence, Confidence::Low);
        let c = combine(&[s("UserAssist", 9), s("BAM", 5)]);
        assert_eq!(
            (c.confidence, c.at),
            (Confidence::High, Some(9)),
            "most recent wins"
        );
    }
}
