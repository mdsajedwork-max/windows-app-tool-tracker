//! Local cache (redb): last inventory, change stamps, tags, uninstall log.

use super::App;
use redb::{Database, ReadableTable, TableDefinition};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

const VERSION: u64 = 1;
const META: TableDefinition<&str, u64> = TableDefinition::new("meta");
const APPS: TableDefinition<&str, &[u8]> = TableDefinition::new("apps");
const STAMPS: TableDefinition<&str, u64> = TableDefinition::new("stamps");
const TAGS: TableDefinition<&str, &str> = TableDefinition::new("tags");
const UNLOCKED: TableDefinition<&str, u8> = TableDefinition::new("unlocked");
const LOG: TableDefinition<u64, &[u8]> = TableDefinition::new("uninstall_log");
/// App id -> JSON usage log (recorded launches, Windows counts). Kept across version resets.
const USAGE: TableDefinition<&str, &[u8]> = TableDefinition::new("usage");

pub struct Cache {
    db: Database,
    /// Stamps live in memory (thousands are checked per scan) and are written by `flush`.
    stamps: Mutex<HashMap<String, u64>>,
    stamps_dirty: Mutex<bool>,
}

impl Cache {
    /// Opens the cache; a missing, corrupt or old-version cache is dropped and rebuilt.
    pub fn open(path: &Path) -> Cache {
        let db = match Database::create(path) {
            Ok(db) => db,
            Err(redb::DatabaseError::DatabaseAlreadyOpen) => {
                panic!("cache is open in another process")
            }
            Err(_) => {
                let _ = std::fs::remove_file(path);
                Database::create(path).expect("cannot create cache")
            }
        };
        let c = Cache {
            db,
            stamps: Default::default(),
            stamps_dirty: Mutex::new(false),
        };
        if c.version() != Some(VERSION) {
            c.reset();
        }
        if let Ok(r) = c.db.begin_read() {
            if let Ok(t) = r.open_table(STAMPS) {
                let mut s = c.stamps.lock().unwrap();
                for (k, v) in t.iter().into_iter().flatten().flatten() {
                    s.insert(k.value().to_string(), v.value());
                }
            }
        }
        c
    }

    fn write(&self) -> redb::WriteTransaction {
        let mut w = self.db.begin_write().unwrap();
        w.set_durability(redb::Durability::Eventual);
        w
    }

    /// Writes in-memory stamps.
    pub fn flush(&self) {
        let mut dirty = self.stamps_dirty.lock().unwrap();
        if !*dirty {
            return;
        }
        let w = self.write();
        {
            let mut t = w.open_table(STAMPS).unwrap();
            for (k, v) in self.stamps.lock().unwrap().iter() {
                let _ = t.insert(k.as_str(), *v);
            }
        }
        let _ = w.commit();
        *dirty = false;
    }

    fn version(&self) -> Option<u64> {
        let r = self.db.begin_read().ok()?;
        let t = r.open_table(META).ok()?;
        t.get("version").ok()??.value().into()
    }

    /// Drops inventory and stamps (tags and the uninstall log are kept) and writes the current version.
    fn reset(&self) {
        let w = self.db.begin_write().unwrap();
        for t in [APPS] {
            let _ = w.delete_table(t);
        }
        let _ = w.delete_table(STAMPS);
        {
            w.open_table(APPS).unwrap();
            w.open_table(STAMPS).unwrap();
            w.open_table(TAGS).unwrap();
            w.open_table(UNLOCKED).unwrap();
            w.open_table(LOG).unwrap();
            w.open_table(META)
                .unwrap()
                .insert("version", VERSION)
                .unwrap();
        }
        w.commit().unwrap();
    }

    pub fn load_apps(&self) -> HashMap<String, App> {
        let mut out = HashMap::new();
        let Ok(r) = self.db.begin_read() else {
            return out;
        };
        let Ok(t) = r.open_table(APPS) else {
            return out;
        };
        for (k, v) in t.iter().into_iter().flatten().flatten() {
            if let Ok(app) = serde_json::from_slice::<App>(v.value()) {
                out.insert(k.value().to_string(), app);
            }
        }
        out
    }

    pub fn put_apps(&self, apps: &[&App]) {
        if apps.is_empty() {
            return;
        }
        let w = self.write();
        {
            let mut t = w.open_table(APPS).unwrap();
            for a in apps {
                let _ = t.insert(a.id.as_str(), serde_json::to_vec(a).unwrap().as_slice());
            }
        }
        let _ = w.commit();
    }

    pub fn delete_app(&self, id: &str) {
        let w = self.write();
        {
            let _ = w.open_table(APPS).unwrap().remove(id);
        }
        let _ = w.commit();
    }

    pub fn stamp(&self, key: &str) -> Option<u64> {
        self.stamps.lock().unwrap().get(key).copied()
    }

    pub fn set_stamp(&self, key: &str, v: u64) {
        self.stamps.lock().unwrap().insert(key.to_string(), v);
        *self.stamps_dirty.lock().unwrap() = true;
    }

    /// (tag, unlocked) for an app.
    pub fn tag(&self, id: &str) -> (Option<String>, bool) {
        let Ok(r) = self.db.begin_read() else {
            return (None, false);
        };
        let tag = r
            .open_table(TAGS)
            .ok()
            .and_then(|t| t.get(id).ok().flatten().map(|v| v.value().to_string()));
        let unlocked = r
            .open_table(UNLOCKED)
            .ok()
            .and_then(|t| t.get(id).ok().flatten())
            .is_some();
        (tag, unlocked)
    }

    pub fn set_tag(&self, id: &str, tag: Option<&str>) {
        let w = self.db.begin_write().unwrap();
        {
            let mut t = w.open_table(TAGS).unwrap();
            let _ = match tag {
                Some(v) => t.insert(id, v).map(|_| ()),
                None => t.remove(id).map(|_| ()),
            };
        }
        let _ = w.commit();
    }

    pub fn set_unlocked(&self, id: &str, on: bool) {
        let w = self.db.begin_write().unwrap();
        {
            let mut t = w.open_table(UNLOCKED).unwrap();
            let _ = if on {
                t.insert(id, 1).map(|_| ())
            } else {
                t.remove(id).map(|_| ())
            };
        }
        let _ = w.commit();
    }

    /// Small persistent settings and markers ("recording_since", "autostart_off").
    pub fn meta(&self, key: &str) -> Option<u64> {
        let r = self.db.begin_read().ok()?;
        let t = r.open_table(META).ok()?;
        Some(t.get(key).ok()??.value())
    }

    pub fn set_meta(&self, key: &str, v: Option<u64>) {
        let w = self.write();
        {
            let mut t = w.open_table(META).unwrap();
            let _ = match v {
                Some(v) => t.insert(key, v).map(|_| ()),
                None => t.remove(key).map(|_| ()),
            };
        }
        let _ = w.commit();
    }

    pub fn load_usage(&self) -> Vec<(String, Vec<u8>)> {
        let Ok(r) = self.db.begin_read() else {
            return vec![];
        };
        let Ok(t) = r.open_table(USAGE) else {
            return vec![];
        };
        t.iter()
            .into_iter()
            .flatten()
            .flatten()
            .map(|(k, v)| (k.value().to_string(), v.value().to_vec()))
            .collect()
    }

    pub fn put_usage(&self, rows: &[(String, Vec<u8>)]) {
        if rows.is_empty() {
            return;
        }
        let w = self.write();
        {
            let mut t = w.open_table(USAGE).unwrap();
            for (k, v) in rows {
                let _ = t.insert(k.as_str(), v.as_slice());
            }
        }
        let _ = w.commit();
    }

    pub fn add_log(&self, at_ms: u64, entry: &serde_json::Value) {
        let w = self.db.begin_write().unwrap();
        {
            let mut t = w.open_table(LOG).unwrap();
            let mut k = at_ms;
            while t.get(k).ok().flatten().is_some() {
                k += 1;
            }
            let _ = t.insert(k, serde_json::to_vec(entry).unwrap().as_slice());
        }
        let _ = w.commit();
    }

    pub fn log(&self) -> Vec<serde_json::Value> {
        let Ok(r) = self.db.begin_read() else {
            return vec![];
        };
        let Ok(t) = r.open_table(LOG) else {
            return vec![];
        };
        let mut v: Vec<_> = t
            .iter()
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|(_, v)| serde_json::from_slice(v.value()).ok())
            .collect();
        v.reverse();
        v
    }

    #[cfg(test)]
    fn set_version(&self, v: u64) {
        let w = self.db.begin_write().unwrap();
        {
            w.open_table(META).unwrap().insert("version", v).unwrap();
        }
        w.commit().unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{App, Source};

    #[test]
    fn roundtrip_and_version_reset() {
        let dir = std::env::temp_dir().join(format!("toolshed-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("c.redb");
        let _ = std::fs::remove_file(&path);
        let app = App::new(
            Source::Wsl {
                name: "Ubuntu".into(),
            },
            "Ubuntu",
        );
        {
            let c = Cache::open(&path);
            c.put_apps(&[&app]);
            c.set_tag(&app.id, Some("keep"));
            c.set_stamp("k", 42);
            assert_eq!(c.load_apps().get(&app.id), Some(&app));
            assert_eq!(c.stamp("k"), Some(42));
            c.set_version(0);
        }
        let c = Cache::open(&path);
        assert!(c.load_apps().is_empty(), "old version must be dropped");
        assert_eq!(c.stamp("k"), None);
        assert_eq!(
            c.tag(&app.id).0.as_deref(),
            Some("keep"),
            "tags survive a rebuild"
        );
    }
}
