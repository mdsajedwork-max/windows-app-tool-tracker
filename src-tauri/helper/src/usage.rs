//! Usage history that needs admin: BAM (last run, full path) and Prefetch (run count, last 8 run times).

use common::protocol::{Prefetch, Resp};
use windows::core::HSTRING;
use windows::Wdk::Storage::FileSystem::{RtlDecompressBufferEx, RtlGetCompressionWorkSpaceSize};
use windows::Win32::Storage::FileSystem::{GetVolumeInformationW, QueryDosDeviceW};
use winreg::enums::*;
use winreg::RegKey;

pub fn read(sid: &str) -> Resp {
    let devices = device_map();
    Resp::Usage {
        bam: bam(sid, &devices),
        prefetch: prefetch(&devices),
    }
}

fn bam(sid: &str, devices: &[(String, String)]) -> Vec<(String, i64)> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut out = Vec::new();
    for base in [
        r"SYSTEM\CurrentControlSet\Services\bam\State\UserSettings",
        r"SYSTEM\CurrentControlSet\Services\bam\UserSettings",
    ] {
        let Ok(k) = hklm.open_subkey(format!(r"{base}\{sid}")) else {
            continue;
        };
        for (name, val) in k.enum_values().flatten() {
            if val.bytes.len() < 8 || !name.starts_with(r"\Device\") {
                continue;
            }
            let ft = u64::from_le_bytes(val.bytes[..8].try_into().unwrap());
            if ft == 0 {
                continue;
            }
            if let Some(p) = from_device(&name, devices) {
                out.push((p, common::filetime_to_unix(ft)));
            }
        }
    }
    out
}

/// \Device\HarddiskVolume3\Program Files\x.exe -> C:\Program Files\x.exe
fn from_device(p: &str, devices: &[(String, String)]) -> Option<String> {
    devices.iter().find_map(|(dev, letter)| {
        let head = p.get(..dev.len())?;
        let rest = &p[dev.len()..];
        (head.eq_ignore_ascii_case(dev) && rest.starts_with('\\'))
            .then(|| format!("{letter}{rest}"))
    })
}

fn device_map() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for l in b'A'..=b'Z' {
        let drive = format!("{}:", l as char);
        let mut buf = [0u16; 512];
        let n = unsafe { QueryDosDeviceW(&HSTRING::from(&drive), Some(&mut buf)) };
        if n > 0 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
            out.push((String::from_utf16_lossy(&buf[..end]), drive));
        }
    }
    out
}

/// (volume serial as 8 hex digits, "C:") for every mounted drive.
fn volume_serials() -> Vec<(String, String)> {
    (b'A'..=b'Z')
        .filter_map(|l| {
            let mut serial = 0u32;
            unsafe {
                GetVolumeInformationW(
                    &HSTRING::from(format!("{}:\\", l as char)),
                    None,
                    Some(&mut serial),
                    None,
                    None,
                    None,
                )
            }
            .ok()?;
            Some((format!("{serial:08x}"), format!("{}:", l as char)))
        })
        .collect()
}

fn prefetch(devices: &[(String, String)]) -> Vec<Prefetch> {
    let Ok(rd) = std::fs::read_dir(r"C:\Windows\Prefetch") else {
        return vec![];
    };
    let serials = volume_serials();
    let now = common::now();
    rd.flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let stem = name.strip_suffix(".pf")?;
            let exe = stem[..stem.rfind('-')?].to_lowercase();
            let modified = e
                .metadata()
                .ok()?
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_secs() as i64;
            let mut pf = Prefetch {
                exe,
                modified,
                ..Default::default()
            };
            // A file that cannot be read or parsed still gives its modified time.
            if let Some((runs, times, path)) = std::fs::read(e.path())
                .ok()
                .and_then(|b| decompress(&b))
                .and_then(|raw| parse(&raw, &pf.exe, now))
            {
                pf.runs = runs;
                pf.times = times;
                pf.path = path.and_then(|p| resolve(&p, &serials, devices));
            }
            Some(pf)
        })
        .collect()
}

/// Windows 10+ stores Prefetch files as "MAM" + XPRESS Huffman; older files are plain.
pub fn decompress(b: &[u8]) -> Option<Vec<u8>> {
    if b.len() < 8 {
        return None;
    }
    if &b[0..3] != b"MAM" {
        return Some(b.to_vec());
    }
    let size = u32::from_le_bytes(b[4..8].try_into().ok()?) as usize;
    if size > 64 << 20 {
        return None;
    }
    // Bit 0x80 of the 4th byte: a 4-byte checksum follows the size.
    let data = if b[3] & 0x80 != 0 {
        b.get(12..)?
    } else {
        &b[8..]
    };
    const XPRESS_HUFF: u16 = 4;
    let (mut ws, mut frag) = (0u32, 0u32);
    unsafe { RtlGetCompressionWorkSpaceSize(XPRESS_HUFF, &mut ws, &mut frag) }
        .ok()
        .ok()?;
    let work = vec![0u8; ws as usize];
    let mut out = vec![0u8; size];
    let mut got = 0u32;
    unsafe {
        RtlDecompressBufferEx(
            XPRESS_HUFF,
            &mut out,
            data,
            &mut got,
            Some(work.as_ptr() as _),
        )
    }
    .ok()
    .ok()?;
    out.truncate(got as usize);
    Some(out)
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// Prefetch versions 26 (Win8.1), 30 and 31 (Win10/11): (run count, run times newest first, exe path as stored).
pub fn parse(b: &[u8], exe: &str, now: i64) -> Option<(u32, Vec<i64>, Option<String>)> {
    if !matches!(u32_at(b, 0)?, 26 | 30 | 31) || b.get(4..8)? != b"SCCA" {
        return None;
    }
    let mut times: Vec<i64> = (0..8)
        .filter_map(|i| {
            Some(u32_at(b, 0x80 + i * 8)? as u64 | (u32_at(b, 0x84 + i * 8)? as u64) << 32)
        })
        .filter(|&ft| ft > 0)
        .map(common::filetime_to_unix)
        .filter(|&t| t > 946_684_800 && t < now + 86_400)
        .collect();
    times.sort_unstable_by(|a, b| b.cmp(a));
    // The run count sits at 0xD0, or at 0xC8 in the shorter (216-byte) file-information layout,
    // which starts the metrics array at 0x12C instead of 0x130+.
    let metrics = u32_at(b, 0x54)?;
    let (first, second) = if metrics >= 0x130 {
        (0xD0, 0xC8)
    } else {
        (0xC8, 0xD0)
    };
    let plausible =
        |o| u32_at(b, o).filter(|&n| n > 0 && n as usize >= times.len() && n < 10_000_000);
    let runs = plausible(first).or_else(|| plausible(second))?;
    let suffix = format!("\\{exe}");
    let path = strings(b)
        .into_iter()
        .find(|s| s.to_lowercase().ends_with(&suffix));
    Some((runs, times, path))
}

/// The file-name strings section: NUL-separated UTF-16 paths of everything the exe loaded.
fn strings(b: &[u8]) -> Vec<String> {
    let (Some(off), Some(len)) = (u32_at(b, 0x64), u32_at(b, 0x68)) else {
        return vec![];
    };
    let Some(raw) = b.get(off as usize..(off as usize).saturating_add(len as usize)) else {
        return vec![];
    };
    let u: Vec<u16> = raw
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    u.split(|&c| c == 0)
        .filter(|s| !s.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// \VOLUME{<created>-<serial>}\PROGRAM FILES\X.EXE or \DEVICE\HARDDISKVOLUME3\... -> C:\PROGRAM FILES\X.EXE
pub fn resolve(
    p: &str,
    serials: &[(String, String)],
    devices: &[(String, String)],
) -> Option<String> {
    const VOL: &str = "\\VOLUME{";
    if p.get(..VOL.len())
        .is_some_and(|h| h.eq_ignore_ascii_case(VOL))
    {
        let close = p.find('}')?;
        let serial = p[VOL.len()..close].rsplit('-').next()?.to_lowercase();
        let letter = &serials.iter().find(|(s, _)| *s == serial)?.1;
        return Some(format!("{letter}{}", &p[close + 1..]));
    }
    from_device(p, devices)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(b: &mut [u8], o: usize, v: &[u8]) {
        b[o..o + v.len()].copy_from_slice(v);
    }

    #[test]
    fn parses_record_and_resolves_path() {
        let mut b = vec![0u8; 0x200];
        put(&mut b, 0, &30u32.to_le_bytes());
        put(&mut b, 4, b"SCCA");
        put(&mut b, 0x54, &0x130u32.to_le_bytes());
        let ft = |unix: u64| (unix + 11_644_473_600) * 10_000_000;
        put(&mut b, 0x80, &ft(1_700_000_000).to_le_bytes());
        put(&mut b, 0x88, &ft(1_700_086_400).to_le_bytes());
        put(&mut b, 0xD0, &5u32.to_le_bytes());
        let s: Vec<u8> = "\\VOLUME{01d0-ABCD1234}\\TOOLS\\NODE.EXE\0"
            .encode_utf16()
            .flat_map(|c| c.to_le_bytes())
            .collect();
        put(&mut b, 0x64, &0x140u32.to_le_bytes());
        put(&mut b, 0x68, &(s.len() as u32).to_le_bytes());
        put(&mut b, 0x140, &s);

        let (runs, times, path) =
            parse(&decompress(&b).unwrap(), "node.exe", 1_800_000_000).unwrap();
        assert_eq!(runs, 5);
        assert_eq!(times, vec![1_700_086_400, 1_700_000_000], "newest first");
        let serials = vec![("abcd1234".to_string(), "D:".to_string())];
        assert_eq!(
            resolve(&path.unwrap(), &serials, &[]).as_deref(),
            Some(r"D:\TOOLS\NODE.EXE")
        );
        let devices = vec![(r"\Device\HarddiskVolume3".to_string(), "C:".to_string())];
        assert_eq!(
            resolve(r"\DEVICE\HARDDISKVOLUME3\X\A.EXE", &[], &devices).as_deref(),
            Some(r"C:\X\A.EXE")
        );

        b[0] = 17; // unknown version
        assert!(parse(&b, "node.exe", 1_800_000_000).is_none());
    }

    /// Real Prefetch folder (run elevated): most files must parse.
    #[test]
    #[ignore]
    fn reads_this_pc() {
        let all = prefetch(&device_map());
        let parsed = all.iter().filter(|p| p.runs > 0).count();
        for p in all.iter().filter(|p| p.runs > 0).take(5) {
            eprintln!(
                "{} runs={} times={:?} path={:?}",
                p.exe,
                p.runs,
                p.times.len(),
                p.path
            );
        }
        eprintln!("{parsed}/{} parsed", all.len());
        assert!(parsed * 2 > all.len());
    }
}
