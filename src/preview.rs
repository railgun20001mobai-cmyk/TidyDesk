//! 图片缩略图：把图片缩到最长边 192px 后缓存成 JPEG 文件，避免 gpui 直接解码原图
//! 造成常驻显存/内存暴涨。

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use crate::config;

const MAX_DIM: u32 = 192;

pub fn is_image_ext(ext: &str) -> bool {
    matches!(
        ext.trim_start_matches('.').to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp"
    )
}

fn thumb_hash(path: &str) -> String {
    let mut h = DefaultHasher::new();
    path.hash(&mut h);
    format!("{:016x}", h.finish())
}

pub fn thumb_file(path: &str) -> Option<PathBuf> {
    let src = Path::new(path);
    let meta = fs::metadata(src).ok()?;
    if meta.len() > 64 * 1024 * 1024 {
        return None;
    }
    let dir = config::data_dir().join("preview");
    fs::create_dir_all(&dir).ok()?;
    let out = dir.join(format!("{}.jpg", thumb_hash(path)));
    let need = match (fs::metadata(&out), meta.modified()) {
        (Ok(o), Ok(st)) => match (o.modified(), Ok::<_, std::io::Error>(st)) {
            (Ok(ot), Ok(st)) => st > ot,
            _ => false,
        },
        (Ok(_), _) => false,
        (Err(_), _) => true,
    };
    if !need {
        return Some(out);
    }

    let img = image::open(src).ok()?;
    let img = if img.width() > MAX_DIM || img.height() > MAX_DIM {
        img.thumbnail(MAX_DIM, MAX_DIM)
    } else {
        img
    };
    let mut buf: Vec<u8> = Vec::new();
    let mut quality = 80u8;
    loop {
        buf.clear();
        {
            let mut cur = std::io::Cursor::new(&mut buf);
            let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cur, quality);
            img.write_with_encoder(enc).ok()?;
        }
        if buf.len() / 1024 <= 80 || quality <= 40 {
            break;
        }
        quality = quality.saturating_sub(8);
    }
    fs::write(&out, &buf).ok()?;
    Some(out)
}

pub fn clear_cache() {
    let dir = config::data_dir().join("preview");
    if let Ok(it) = fs::read_dir(&dir) {
        for e in it.flatten() {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// 自定义背景图：按磨砂强度生成缓存（最长边 1280、高斯模糊）避免 GPUI 直接解码大图。
/// ms_ef <= 0 时直接返回原图路径。
pub fn bg_image_for(path: &str, ms_ef: i64) -> PathBuf {
    if ms_ef <= 0 {
        return PathBuf::from(path);
    }
    let src = Path::new(path);
    let Ok(meta) = fs::metadata(src) else { return PathBuf::from(path) };
    let dir = config::data_dir().join("preview");
    let _ = fs::create_dir_all(&dir);
    let mut h = DefaultHasher::new();
    path.hash(&mut h);
    ms_ef.hash(&mut h);
    let out = dir.join(format!("bg_{:016x}.jpg", h.finish()));
    let need = match (fs::metadata(&out), meta.modified()) {
        (Ok(o), Ok(st)) => match (o.modified(), Ok::<_, std::io::Error>(st)) {
            (Ok(ot), Ok(st)) => st > ot,
            _ => false,
        },
        (Ok(_), _) => false,
        (Err(_), _) => true,
    };
    if !need {
        return out;
    }
    let Ok(img) = image::open(src) else { return PathBuf::from(path) };
    let max_side = 1280u32;
    let img = if img.width() > max_side || img.height() > max_side {
        img.resize(max_side, max_side, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let radius = (ms_ef.clamp(0, 100) as f32) * 0.28;
    let img = if radius > 0.1 { img.blur(radius) } else { img };
    let mut buf: Vec<u8> = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 85);
    if img.write_with_encoder(enc).is_err() {
        return PathBuf::from(path);
    }
    if fs::write(&out, &buf).is_err() {
        return PathBuf::from(path);
    }
    out
}
