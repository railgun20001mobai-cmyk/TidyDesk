//! 图标提取与缓存：进程内用 IShellItemImageFactory 取图标并转 PNG 缓存。

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use windows::core::PCWSTR;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY,
};

/// 图标缓存目录：数据目录下的 desktopICO
pub fn cache_dir() -> PathBuf {
    let d = crate::config::data_dir().join("desktopICO");
    if !d.exists() {
        let _ = fs::create_dir_all(&d);
    }
    d
}

fn to_wide(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn path_hash(p: &str) -> String {
    let mut h = DefaultHasher::new();
    p.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn hbitmap_to_rgba(hbm: windows::Win32::Graphics::Gdi::HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut bm = BITMAP::default();
        if GetObjectW(
            HGDIOBJ(hbm.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut _ as *mut std::ffi::c_void),
        ) == 0
        {
            return None;
        }
        let w = bm.bmWidth;
        let h = bm.bmHeight;
        if w <= 0 || h <= 0 || w > 1024 || h > 1024 {
            return None;
        }

        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };

        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        let hdc = GetDC(None);
        let ok = GetDIBits(
            hdc,
            hbm,
            0,
            h as u32,
            Some(buf.as_mut_ptr() as *mut std::ffi::c_void),
            &mut bi,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, hdc);
        if ok == 0 {
            return None;
        }
        for px in buf.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        Some((w as u32, h as u32, buf))
    }
}

fn nearly_full(bbox: (u32, u32, u32, u32), w: u32, h: u32) -> bool {
    let bw = bbox.2 - bbox.0 + 1;
    let bh = bbox.3 - bbox.1 + 1;
    bw * 100 >= w * 88 && bh * 100 >= h * 88
}

fn alpha_bbox(img: &image::RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = img.dimensions();
    let pad = (w.min(h) / 40).max(2);
    if w <= pad * 2 || h <= pad * 2 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    let mut found = false;
    for (x, y, p) in img.enumerate_pixels() {
        if x < pad || y < pad || x + pad >= w || y + pad >= h {
            continue;
        }
        if p[3] > 8 {
            found = true;
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if !found {
        return None;
    }
    let bbox = (x0, y0, x1, y1);
    if nearly_full(bbox, w, h) {
        None
    } else {
        Some(bbox)
    }
}

fn opaque_pad_bbox(img: &image::RgbaImage) -> Option<(u32, u32, u32, u32)> {
    use std::collections::HashMap;
    let (w, h) = img.dimensions();
    if w < 16 || h < 16 {
        return None;
    }
    let inset = (w.min(h) / 8).max(2);
    let mut buckets: HashMap<(u8, u8, u8), (u64, u64, u64, u64, u64)> = HashMap::new();
    let mut add = |p: &image::Rgba<u8>| {
        let key = (p[0] >> 4, p[1] >> 4, p[2] >> 4);
        let e = buckets.entry(key).or_insert((0, 0, 0, 0, 0));
        e.0 += p[0] as u64;
        e.1 += p[1] as u64;
        e.2 += p[2] as u64;
        e.3 += p[3] as u64;
        e.4 += 1;
    };
    for x in 0..w {
        for y in 0..h {
            if x < inset || x + inset >= w || y < inset || y + inset >= h {
                add(img.get_pixel(x, y));
            }
        }
    }
    let (sr, sg, sb, sa, n) = buckets.into_values().max_by_key(|v| v.4)?;
    if n == 0 {
        return None;
    }
    let bg = [(sr / n) as i32, (sg / n) as i32, (sb / n) as i32, (sa / n) as i32];
    if bg[3] < 200 || (bg[0] + bg[1] + bg[2]) < 3 * 170 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    let mut found = false;
    let pad = (w.min(h) / 40).max(2);
    for (x, y, p) in img.enumerate_pixels() {
        if x < pad || y < pad || x + pad >= w || y + pad >= h {
            continue;
        }
        let d = (p[0] as i32 - bg[0])
            .abs()
            .max((p[1] as i32 - bg[1]).abs())
            .max((p[2] as i32 - bg[2]).abs())
            .max((p[3] as i32 - bg[3]).abs());
        if d > 40 {
            found = true;
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if !found {
        return None;
    }
    let bbox = (x0, y0, x1, y1);
    if nearly_full(bbox, w, h) {
        None
    } else {
        Some(bbox)
    }
}

fn trim_and_fit(img: image::RgbaImage) -> image::RgbaImage {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return img;
    }
    let Some((x0, y0, x1, y1)) = alpha_bbox(&img).or_else(|| opaque_pad_bbox(&img)) else {
        return img;
    };
    let bw = x1 - x0 + 1;
    let bh = y1 - y0 + 1;
    let cropped = image::imageops::crop_imm(&img, x0, y0, bw, bh).to_image();
    let target = (w.min(h) as f32 * 0.88).max(1.0);
    let scale = target / bw.max(bh) as f32;
    let nw = ((bw as f32 * scale).round() as u32).clamp(1, w);
    let nh = ((bh as f32 * scale).round() as u32).clamp(1, h);
    let resized = image::imageops::resize(&cropped, nw, nh, image::imageops::FilterType::Lanczos3);
    let mut canvas = image::RgbaImage::new(w, h);
    let ox = ((w - nw) / 2) as i64;
    let oy = ((h - nh) / 2) as i64;
    image::imageops::overlay(&mut canvas, &resized, ox, oy);
    canvas
}

pub fn extract_png(path: &str, size: i32) -> Option<Vec<u8>> {
    unsafe {
        let wide = to_wide(path);
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let hbm = factory
            .GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY)
            .ok()?;

        let rgba = hbitmap_to_rgba(hbm);
        let _ = DeleteObject(HGDIOBJ(hbm.0));
        let (w, h, data) = rgba?;

        let img = trim_and_fit(image::RgbaImage::from_raw(w, h, data)?);
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut out, image::ImageFormat::Png)
            .ok()?;
        Some(out.into_inner())
    }
}

fn has_opaque_white_bg(img: &image::RgbaImage) -> bool {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return false;
    }
    let pts = [
        (0, 0),
        (w - 1, 0),
        (0, h - 1),
        (w - 1, h - 1),
        (w / 2, 0),
        (w / 2, h - 1),
    ];
    let mut white = 0;
    for (x, y) in pts {
        let p = img.get_pixel(x, y);
        if p[0] >= 245 && p[1] >= 245 && p[2] >= 245 && p[3] >= 245 {
            white += 1;
        }
    }
    white >= 4
}

pub fn extract_png_best(path: &str, size: i32) -> Option<Vec<u8>> {
    let primary = size.clamp(16, 256);
    let fallback = 64.min(primary);
    let candidates: Vec<i32> = if fallback < primary {
        vec![primary, fallback]
    } else {
        vec![primary]
    };
    for candidate in candidates {
        if let Some(png) = extract_png(path, candidate) {
            let white_bg = image::load_from_memory(&png)
                .map(|d| has_opaque_white_bg(&d.to_rgba8()))
                .unwrap_or(false);
            if !white_bg || candidate == fallback {
                return Some(png);
            }
        }
    }
    None
}

/// 取得（必要时生成）图标缓存文件，返回绝对路径。
pub fn icon_file(src_path: &str, size: i32) -> Option<PathBuf> {
    let size = size.clamp(16, 256);
    let dir = cache_dir();
    let out = dir.join(format!(
        "{}.png",
        path_hash(&format!("{}@s{}v1", src_path, size))
    ));

    let need = match (fs::metadata(&out), fs::metadata(src_path)) {
        (Ok(o), Ok(s)) => match (o.modified(), s.modified()) {
            (Ok(ot), Ok(st)) => st > ot,
            _ => false,
        },
        (Ok(_), Err(_)) => false,
        (Err(_), _) => true,
    };
    if !need {
        return Some(out);
    }

    let png = extract_png_best(src_path, size)?;
    fs::write(&out, png).ok()?;
    Some(out)
}

/// 导入自定义图标：缩放成 256px 内的 PNG 存到 custom_ico 目录，返回文件路径。
pub fn import_custom_icon(src: &str) -> Option<PathBuf> {
    let img = image::open(src).ok()?;
    let img = img.resize(256, 256, image::imageops::FilterType::Lanczos3);
    let dir = crate::config::data_dir().join("custom_ico");
    fs::create_dir_all(&dir).ok()?;
    let out = dir.join(format!("{}.png", path_hash(&format!("ico:{}", src))));
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).ok()?;
    fs::write(&out, buf.into_inner()).ok()?;
    Some(out)
}

pub fn clear_cache() {
    let dir = cache_dir();
    if let Ok(entries) = fs::read_dir(&dir) {
        for e in entries.flatten() {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// 把用户填写的 `file://` 或旧 asset URL 转成本地路径（兼容旧配置里的 ico 值）
pub fn normalize_icon_value(raw: &str) -> String {
    if raw.starts_with("http://asset.localhost/") {
        let rest = raw.trim_start_matches("http://asset.localhost/");
        return rest.to_string();
    }
    if let Some(p) = raw.strip_prefix("file:///") {
        return p.replace('/', "\\");
    }
    raw.to_string()
}

#[allow(dead_code)]
pub fn cache_entry_count() -> usize {
    let dir = cache_dir();
    fs::read_dir(&dir)
        .map(|it| it.flatten().filter(|e| Path::new(&e.path()).is_file()).count())
        .unwrap_or(0)
}
