//! Deep disk scan. NTFS volumes: read the raw $MFT sequentially and parse FILE records (this is how
//! WizTree gets a whole drive in seconds). Other volumes: folder walk.

use common::protocol::Resp;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::{FileExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::HSTRING;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, FILE_SHARE_READ, FILE_SHARE_WRITE,
};
use windows::Win32::System::Ioctl::{FSCTL_GET_NTFS_VOLUME_DATA, NTFS_VOLUME_DATA_BUFFER};
use windows::Win32::System::IO::DeviceIoControl;

const ROOT: u32 = 5;
const USED: u8 = 1;
const DIR: u8 = 2;
const DRIVE_FIXED: u32 = 3;

/// Lowercase path parts that are never portable-tool locations.
const BUILTIN_EXCLUDE: &[&str] = &[
    r":\windows\",
    r":\program files\",
    r":\program files (x86)\",
    r":\programdata\",
    r":\$recycle.bin\",
    r":\system volume information\",
    r":\recovery\",
    r":\windows.old\",
    r":\perflogs\",
    r":\msocache\",
    r":\$windows.~",
    r"\appdata\",
    r"\node_modules\",
    r"\.git\",
    r"\site-packages\",
    r"\target\debug\",
    r"\target\release\",
    r"\.cargo\",
    r"\.rustup\",
    r"\scoop\",
    r"\go\pkg\",
    r"\.vscode\",
    r"\obj\",
    r"\bin\debug\",
    r"\bin\release\",
    r"\.nuget\",
    r"\steamapps\",
    r"\windowsapps\",
    r"\.dotnet\",
    r"\.gradle\",
    r"\.m2\",
    r"\$sysreset\",
];

pub struct Tree {
    pub letter: char,
    parent: Vec<u32>,
    size: Vec<u64>,
    flags: Vec<u8>,
    /// Names kept only for folders and .exe files (all that paths are needed for).
    names: HashMap<u32, Box<str>>,
}

fn u16_at(b: &[u8], o: usize) -> usize {
    u16::from_le_bytes([b[o], b[o + 1]]) as usize
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// Applies the NTFS update-sequence fixups in place. False if the record is torn or not a FILE record.
fn fixup(rec: &mut [u8]) -> bool {
    if rec.len() < 48 || &rec[0..4] != b"FILE" {
        return false;
    }
    let (ofs, cnt) = (u16_at(rec, 4), u16_at(rec, 6));
    if ofs + cnt * 2 > rec.len() || cnt == 0 {
        return false;
    }
    let usn = [rec[ofs], rec[ofs + 1]];
    for k in 1..cnt {
        let pos = k * 512 - 2;
        if pos + 2 > rec.len() {
            break;
        }
        if rec[pos..pos + 2] != usn {
            return false;
        }
        rec[pos] = rec[ofs + k * 2];
        rec[pos + 1] = rec[ofs + k * 2 + 1];
    }
    true
}

/// Data runs of a non-resident attribute: (start cluster, cluster count).
fn data_runs(attr: &[u8]) -> Vec<(i64, u64)> {
    let mut p = u16_at(attr, 0x20);
    let mut lcn = 0i64;
    let mut out = Vec::new();
    while p < attr.len() && attr[p] != 0 {
        let h = attr[p];
        let (ln, on) = ((h & 0x0f) as usize, (h >> 4) as usize);
        p += 1;
        if p + ln + on > attr.len() || ln > 8 || on > 8 {
            break;
        }
        let mut len = 0u64;
        for i in 0..ln {
            len |= (attr[p + i] as u64) << (8 * i);
        }
        p += ln;
        if on > 0 {
            let mut off = 0i64;
            for i in 0..on {
                off |= (attr[p + i] as i64) << (8 * i);
            }
            let shift = 64 - 8 * on as u32;
            off = (off << shift) >> shift; // sign-extend
            lcn += off;
            out.push((lcn, len));
        }
        p += on;
    }
    out
}

impl Tree {
    fn ensure(&mut self, i: usize) {
        if i >= self.parent.len() {
            self.parent.resize(i + 1, u32::MAX);
            self.size.resize(i + 1, 0);
            self.flags.resize(i + 1, 0);
        }
    }

    fn parse_record(&mut self, idx: u32, rec: &mut [u8]) {
        if !fixup(rec) {
            return;
        }
        let rflags = u16_at(rec, 0x16);
        if rflags & 1 == 0 {
            return;
        }
        let base = (u64_at(rec, 0x20) & 0xffff_ffff_ffff) as u32;
        let target = if base != 0 { base } else { idx };
        self.ensure(target as usize);
        let t = target as usize;
        if base == 0 {
            self.flags[t] |= USED | if rflags & 2 != 0 { DIR } else { 0 };
        }
        let mut a = u16_at(rec, 0x14);
        let mut best_ns = u8::MAX;
        while a + 16 <= rec.len() {
            let ty = u32_at(rec, a);
            if ty == 0xffff_ffff {
                break;
            }
            let len = u32_at(rec, a + 4) as usize;
            if len < 16 || a + len > rec.len() {
                break;
            }
            let attr = &rec[a..a + len];
            let nonres = attr[8];
            match ty {
                0x30 if nonres == 0 => {
                    let c = u16_at(attr, 0x14);
                    if c + 0x42 <= attr.len() {
                        let parent = (u64_at(attr, c) & 0xffff_ffff_ffff) as u32;
                        let nlen = attr[c + 0x40] as usize;
                        let ns = attr[c + 0x41];
                        let rank = match ns {
                            1 | 3 => 0,
                            0 => 1,
                            _ => 2,
                        }; // Win32 > POSIX > DOS
                        if rank < best_ns && c + 0x42 + nlen * 2 <= attr.len() {
                            best_ns = rank;
                            self.parent[t] = parent;
                            let wide: Vec<u16> = attr[c + 0x42..c + 0x42 + nlen * 2]
                                .chunks(2)
                                .map(|x| u16::from_le_bytes([x[0], x[1]]))
                                .collect();
                            let name = String::from_utf16_lossy(&wide);
                            let keep = self.flags[t] & DIR != 0
                                || name.len() > 4
                                    && name[name.len() - 4..].eq_ignore_ascii_case(".exe");
                            if keep {
                                self.names.insert(target, name.into_boxed_str());
                            }
                        }
                    }
                }
                0x80 if attr[9] == 0 => {
                    if nonres == 0 {
                        self.size[t] = u32_at(attr, 0x10) as u64;
                    } else if attr.len() >= 0x38 && u64_at(attr, 0x10) == 0 {
                        self.size[t] = u64_at(attr, 0x30);
                    }
                }
                _ => {}
            }
            a += len;
        }
    }

    fn is_dir(&self, i: u32) -> bool {
        self.flags
            .get(i as usize)
            .is_some_and(|f| f & (USED | DIR) == USED | DIR)
    }

    /// Full path, or None if a parent is missing.
    pub fn path(&self, mut i: u32) -> Option<String> {
        let mut parts: Vec<&str> = Vec::new();
        for _ in 0..256 {
            if i == ROOT {
                let mut s = format!("{}:", self.letter);
                for p in parts.iter().rev() {
                    s.push('\\');
                    s.push_str(p);
                }
                return Some(s);
            }
            parts.push(self.names.get(&i)?.as_ref());
            i = *self.parent.get(i as usize)?;
        }
        None
    }

    /// Size of every folder including everything below it.
    fn totals(&self) -> Vec<u64> {
        let mut total = vec![0u64; self.parent.len()];
        for i in 0..self.parent.len() {
            let s = self.size[i];
            if s == 0 || self.flags[i] & (USED | DIR) != USED {
                continue;
            }
            let mut p = self.parent[i];
            for _ in 0..256 {
                let Some(t) = total.get_mut(p as usize) else {
                    break;
                };
                *t += s;
                if p == ROOT {
                    break;
                }
                p = self.parent[p as usize];
            }
        }
        total
    }
}

fn open_volume(letter: char) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
        .open(format!(r"\\.\{letter}:"))
}

pub fn read_volume(
    letter: char,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> io::Result<Tree> {
    let vol = open_volume(letter)?;
    let mut vd = NTFS_VOLUME_DATA_BUFFER::default();
    let mut got = 0u32;
    unsafe {
        DeviceIoControl(
            HANDLE(vol.as_raw_handle()),
            FSCTL_GET_NTFS_VOLUME_DATA,
            None,
            0,
            Some(&mut vd as *mut _ as _),
            std::mem::size_of::<NTFS_VOLUME_DATA_BUFFER>() as u32,
            Some(&mut got),
            None,
        )
        .map_err(io::Error::other)?;
    }
    let cluster = vd.BytesPerCluster as u64;
    let rs = vd.BytesPerFileRecordSegment as usize;
    let sector = (vd.BytesPerSector as usize).max(512);
    let total = vd.MftValidDataLength as u64;

    // Record 0 is $MFT itself; its $DATA runs say where the rest of the MFT is.
    let mut rec0 = vec![0u8; rs.max(sector)];
    vol.seek_read(&mut rec0, vd.MftStartLcn as u64 * cluster)?;
    let rec0 = &mut rec0[..rs];
    if !fixup(rec0) {
        return Err(io::Error::other("bad $MFT record"));
    }
    let mut runs = Vec::new();
    let mut a = u16_at(rec0, 0x14);
    while a + 16 <= rs {
        let ty = u32_at(rec0, a);
        let len = u32_at(rec0, a + 4) as usize;
        if ty == 0xffff_ffff || len < 16 || a + len > rs {
            break;
        }
        if ty == 0x80 && rec0[a + 8] == 1 && rec0[a + 9] == 0 {
            runs = data_runs(&rec0[a..a + len]);
            break;
        }
        a += len;
    }
    if runs.is_empty() {
        return Err(io::Error::other("no $MFT data runs"));
    }

    let mut tree = Tree {
        letter,
        parent: Vec::new(),
        size: Vec::new(),
        flags: Vec::new(),
        names: HashMap::new(),
    };
    let records = (total / rs as u64) as usize;
    tree.ensure(records.saturating_sub(1));
    let chunk = (4 << 20) as u64; // 4 MiB reads, a multiple of cluster and record size
    let mut buf = vec![0u8; chunk as usize];
    let mut idx: u64 = 0;
    let mut read_bytes = 0u64;
    'runs: for (lcn, clusters) in runs {
        let mut off = lcn as u64 * cluster;
        let mut left = clusters * cluster;
        while left > 0 {
            if cancel.load(Ordering::Relaxed) {
                return Err(io::Error::other("cancelled"));
            }
            let n = left.min(chunk) as usize;
            vol.seek_read(&mut buf[..n], off)?;
            for rec in buf[..n].chunks_exact_mut(rs) {
                if idx as usize >= records {
                    break 'runs;
                }
                tree.parse_record(idx as u32, rec);
                idx += 1;
            }
            off += n as u64;
            left -= n as u64;
            read_bytes += n as u64;
            progress(read_bytes.min(total), total);
        }
    }
    Ok(tree)
}

fn fixed_drives() -> Vec<(char, bool)> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(|i| {
            let letter = (b'A' + i as u8) as char;
            let root = HSTRING::from(format!(r"{letter}:\"));
            if unsafe { GetDriveTypeW(&root) } != DRIVE_FIXED {
                return None;
            }
            let mut fs = [0u16; 32];
            let ok = unsafe { GetVolumeInformationW(&root, None, None, None, None, Some(&mut fs)) }
                .is_ok();
            let end = fs.iter().position(|&c| c == 0).unwrap_or(0);
            Some((letter, ok && String::from_utf16_lossy(&fs[..end]) == "NTFS"))
        })
        .collect()
}

fn excluded(lower: &str, exclude: &[String]) -> bool {
    BUILTIN_EXCLUDE.iter().any(|e| lower.contains(e))
        || exclude.iter().any(|e| lower.starts_with(e.as_str()))
}

pub fn scan_all(
    dirs: &[String],
    exclude: &[String],
    profile: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64, &str),
) -> Resp {
    let roots: Vec<String> = common::leftover_roots(profile)
        .iter()
        .map(|r| r.to_lowercase())
        .collect();
    let mut sizes = Vec::new();
    let mut exes = Vec::new();
    let mut folders = Vec::new();
    let mut errors = Vec::new();
    for (letter, ntfs) in fixed_drives() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let prefix = format!("{}:\\", letter.to_ascii_lowercase());
        let mine: Vec<&String> = dirs
            .iter()
            .filter(|d| d.to_lowercase().starts_with(&prefix))
            .collect();
        let phase = format!("{letter}:");
        let tree = if ntfs {
            read_volume(letter, cancel, &mut |d, t| progress(d, t, &phase))
        } else {
            Err(io::Error::other("not NTFS"))
        };
        match tree {
            Ok(tree) => {
                let total = tree.totals();
                let mut dir_index: HashMap<String, u32> = HashMap::new();
                for i in 0..tree.parent.len() as u32 {
                    if tree.is_dir(i) {
                        if let Some(p) = tree.path(i) {
                            dir_index.insert(p.to_lowercase(), i);
                        }
                    } else if tree.flags[i as usize] & USED != 0 && tree.names.contains_key(&i) {
                        if let Some(p) = tree.path(i) {
                            if !excluded(&p.to_lowercase(), exclude) {
                                let dir_total = total
                                    .get(tree.parent[i as usize] as usize)
                                    .copied()
                                    .unwrap_or(0);
                                exes.push((p, tree.size[i as usize], dir_total));
                            }
                        }
                    }
                }
                for d in &mine {
                    if let Some(&i) = dir_index.get(&d.trim_end_matches('\\').to_lowercase()) {
                        sizes.push(((*d).clone(), total[i as usize]));
                    }
                }
                for (p, &i) in &dir_index {
                    if let Some((parent, _)) = p.rsplit_once('\\') {
                        if roots.iter().any(|r| r == parent) {
                            if let Some(full) = tree.path(i) {
                                folders.push((full, total[i as usize]));
                            }
                        }
                    }
                }
            }
            Err(e) => {
                if ntfs {
                    errors.push(format!(
                        "{letter}: file index unavailable ({e}), used folder walk"
                    ));
                }
                walk_fallback(letter, &mine, exclude, &mut sizes, &mut exes);
            }
        }
    }
    Resp::Volumes {
        sizes,
        exes,
        folders,
        errors,
    }
}

fn dir_size(dir: &str) -> u64 {
    jwalk::WalkDir::new(dir)
        .skip_hidden(false)
        .into_iter()
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

fn walk_fallback(
    letter: char,
    dirs: &[&String],
    exclude: &[String],
    sizes: &mut Vec<(String, u64)>,
    exes: &mut Vec<(String, u64, u64)>,
) {
    for d in dirs {
        sizes.push(((*d).clone(), dir_size(d)));
    }
    for e in jwalk::WalkDir::new(format!(r"{letter}:\"))
        .skip_hidden(false)
        .into_iter()
        .flatten()
    {
        let p = e.path().to_string_lossy().to_string();
        let lower = p.to_lowercase();
        if lower.ends_with(".exe") && !excluded(&lower, exclude) {
            let len = e.metadata().map(|m| m.len()).unwrap_or(0);
            exes.push((p, len, len)); // ponytail: folder size not walked on non-NTFS drives
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_decode() {
        // header 0x21: 1 length byte, 2 offset bytes. len=0x18, lcn=0x5634; then 0x11: len 0x10, off -0x10 (0xF0).
        let mut attr = vec![0u8; 0x40];
        attr[0x20] = 0x30;
        attr[0x30..0x38].copy_from_slice(&[0x21, 0x18, 0x34, 0x56, 0x11, 0x10, 0xF0, 0x00]);
        assert_eq!(data_runs(&attr), vec![(0x5634, 0x18), (0x5624, 0x10)]);
    }

    /// Needs admin. Compares the MFT size of this crate's folder with a folder walk.
    #[test]
    #[ignore]
    fn mft_matches_walk() {
        let dir = std::env::current_dir().unwrap();
        let letter = dir.to_string_lossy().chars().next().unwrap();
        let cancel = AtomicBool::new(false);
        let t = std::time::Instant::now();
        let tree = read_volume(letter, &cancel, &mut |_, _| {}).expect("run elevated");
        eprintln!("MFT read in {:?}", t.elapsed());
        let total = tree.totals();
        let want = dir.to_string_lossy().to_lowercase();
        let i = (0..tree.parent.len() as u32)
            .find(|&i| {
                tree.is_dir(i) && tree.path(i).map(|p| p.to_lowercase()) == Some(want.clone())
            })
            .unwrap();
        let walked = dir_size(&dir.to_string_lossy());
        let mft = total[i as usize];
        let diff = (mft as f64 - walked as f64).abs() / walked.max(1) as f64;
        assert!(diff < 0.01, "mft {mft} walk {walked}");
    }
}
