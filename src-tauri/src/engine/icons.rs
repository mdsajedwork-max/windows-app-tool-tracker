//! App icons, extracted on demand (visible rows only) and cached as PNG files.

use super::{App, Source};
use std::path::{Path, PathBuf};
use windows::core::HSTRING;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::SHDefExtractIconW;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

const SIZE: u32 = 32;

/// Path of the cached PNG for an app, extracting it first if needed. None when the app has no icon.
pub fn get(app: &App, dir: &Path) -> Option<PathBuf> {
    let out = dir.join(format!("{}.png", app.id));
    if out.exists() {
        return Some(out);
    }
    std::fs::create_dir_all(dir).ok()?;
    // Store apps ship a PNG logo: copy it into the cache (the asset scope only covers the cache).
    if let Source::Appx { .. } = app.source {
        let logo = app.icon_src.as_ref()?;
        std::fs::copy(logo, &out).ok()?;
        return Some(out);
    }
    let candidates = app
        .icon_src
        .iter()
        .map(|s| s.clone())
        .chain(app.exes.iter().cloned());
    for c in candidates {
        let (path, index) = match c.rsplit_once(',') {
            Some((p, i)) if i.trim().parse::<i32>().is_ok() => (
                p.trim().trim_matches('"').to_string(),
                i.trim().parse().unwrap(),
            ),
            _ => (c.trim().trim_matches('"').to_string(), 0),
        };
        if let Some(png) = extract(&path, index) {
            std::fs::write(&out, png).ok()?;
            return Some(out);
        }
    }
    None
}

fn extract(path: &str, index: i32) -> Option<Vec<u8>> {
    if !Path::new(path).exists() {
        return None;
    }
    let lower = path.to_lowercase();
    if lower.ends_with(".png") {
        return std::fs::read(path).ok();
    }
    unsafe {
        let mut icon = HICON::default();
        SHDefExtractIconW(&HSTRING::from(path), index, 0, Some(&mut icon), None, SIZE)
            .ok()
            .ok()?;
        if icon.is_invalid() {
            return None;
        }
        let png = icon_to_png(icon);
        let _ = DestroyIcon(icon);
        png
    }
}

unsafe fn icon_to_png(icon: HICON) -> Option<Vec<u8>> {
    let mut info = ICONINFO::default();
    GetIconInfo(icon, &mut info).ok()?;
    let dc = CreateCompatibleDC(None);
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE as i32,
            biHeight: -(SIZE as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut px = vec![0u8; (SIZE * SIZE * 4) as usize];
    let lines = GetDIBits(
        dc,
        info.hbmColor,
        0,
        SIZE,
        Some(px.as_mut_ptr() as _),
        &mut bmi,
        DIB_RGB_COLORS,
    );
    let mut mask = vec![0u8; (SIZE * SIZE * 4) as usize];
    let has_alpha = px.chunks(4).any(|p| p[3] != 0);
    if !has_alpha {
        GetDIBits(
            dc,
            info.hbmMask,
            0,
            SIZE,
            Some(mask.as_mut_ptr() as _),
            &mut bmi,
            DIB_RGB_COLORS,
        );
    }
    let _ = DeleteDC(dc);
    let _ = DeleteObject(info.hbmColor.into());
    let _ = DeleteObject(info.hbmMask.into());
    if lines == 0 {
        return None;
    }
    for (i, p) in px.chunks_mut(4).enumerate() {
        p.swap(0, 2); // BGRA -> RGBA
        if !has_alpha {
            p[3] = if mask[i * 4] == 0 { 255 } else { 0 };
        }
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, SIZE, SIZE);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().ok()?.write_image_data(&px).ok()?;
    }
    Some(out)
}
