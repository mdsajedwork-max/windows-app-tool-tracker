//! App <-> elevated helper messages. One request per pipe connection; the helper answers with
//! zero or more progress messages and then exactly one final message.

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "t")]
pub enum Req {
    Ping,
    /// Deep disk scan. `dirs`: install folders to measure. `exclude`: lowercase path prefixes
    /// that are not portable-tool locations. `profile`: user profile folder.
    ScanVolumes {
        op: u64,
        dirs: Vec<String>,
        exclude: Vec<String>,
        profile: String,
    },
    /// BAM and Prefetch last-run data for the user the helper was started for.
    ReadUsage,
    /// Uninstall a registry entry. The helper reads the command from the registry itself.
    /// `hive`: "HKLM64" | "HKLM32" | "HKCU".
    Uninstall {
        op: u64,
        hive: String,
        key: String,
    },
    ChocoUninstall {
        op: u64,
        id: String,
    },
    RestorePoint {
        desc: String,
    },
    Recycle {
        path: String,
        profile: String,
    },
    Cancel {
        op: u64,
    },
}

/// One Prefetch file: every launch of one exe (direct or not).
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Prefetch {
    /// Lowercase exe file name, from the .pf file name.
    pub exe: String,
    /// Full exe path (drive letter resolved) when the file could be parsed.
    pub path: Option<String>,
    /// 0 when the file could not be parsed.
    pub runs: u32,
    /// Up to 8 most recent run times (unix seconds), newest first.
    pub times: Vec<i64>,
    /// File modified time: the last run when nothing else is known.
    pub modified: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "t")]
pub enum Resp {
    Progress {
        done: u64,
        total: u64,
        phase: String,
    },
    NeedsInput {
        on: bool,
    },
    /// sizes: (dir, bytes). exes: (path, bytes, size of its folder). folders: children of leftover roots (path, bytes).
    Volumes {
        sizes: Vec<(String, u64)>,
        exes: Vec<(String, u64, u64)>,
        folders: Vec<(String, u64)>,
        errors: Vec<String>,
    },
    /// bam: (exe path, last run unix seconds)
    Usage {
        bam: Vec<(String, i64)>,
        prefetch: Vec<Prefetch>,
    },
    Finished {
        code: Option<i32>,
        timed_out: bool,
    },
    Ok,
    Err {
        msg: String,
    },
}

impl Resp {
    pub fn is_final(&self) -> bool {
        !matches!(self, Resp::Progress { .. } | Resp::NeedsInput { .. })
    }
}

const MAX_MSG: u32 = 256 * 1024 * 1024;

pub fn write_msg<W: Write, T: Serialize>(w: &mut W, msg: &T) -> io::Result<()> {
    let body = serde_json::to_vec(msg)?;
    w.write_all(&(body.len() as u32).to_le_bytes())?;
    w.write_all(&body)?;
    w.flush()
}

pub fn read_msg<R: Read, T: for<'de> Deserialize<'de>>(r: &mut R) -> io::Result<T> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len);
    if len > MAX_MSG {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message too large",
        ));
    }
    let mut body = vec![0u8; len as usize];
    r.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let mut buf = Vec::new();
        write_msg(
            &mut buf,
            &Req::Uninstall {
                op: 7,
                hive: "HKLM64".into(),
                key: "{ABC}".into(),
            },
        )
        .unwrap();
        let back: Req = read_msg(&mut buf.as_slice()).unwrap();
        assert!(matches!(back, Req::Uninstall { op: 7, .. }));
    }
}
