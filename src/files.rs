//! 文件扫描、排序、文件操作与检索（纯 Rust 后端，不依赖 Tauri）。

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::config::{self, Config};
use crate::win32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Dir,
    Exe,
    File,
}

#[derive(Clone, Debug)]
pub struct FileItem {
    pub file_path: String,
    pub file_name: String,
    pub full_name: String,
    pub file_type: String,
    /// 界面展示用的中文类型名（对齐 easyDesktop getFileType 的映射）
    pub type_label: String,
    pub kind: ItemKind,
    /// 绝对路径 PNG、`file_icos/xxx.png` 或 `imgs/xxx.png`
    pub icon: String,
    pub preview: Option<String>,
    pub is_group: bool,
    pub group_id: Option<String>,
    pub group_icons: Vec<String>,
    pub item_count: usize,
    pub starred: bool,
    pub sys_app: bool,
    pub clsid: Option<String>,
    #[allow(dead_code)]
    pub real_path: Option<String>,
    pub edit_ico: bool,
    pub py: String,
    pub sx: String,
}

impl FileItem {
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        self.file_name.to_lowercase().contains(&q)
            || self.full_name.to_lowercase().contains(&q)
            || self.file_type.to_lowercase().contains(&q)
            || self.py.contains(&q)
            || self.sx.contains(&q)
    }

}

pub fn build_pinyin(name: &str) -> (String, String) {
    use pinyin::ToPinyin;
    let mut py = String::with_capacity(name.len() * 3);
    let mut sx = String::with_capacity(name.len());
    for ch in name.chars() {
        match ch.to_pinyin() {
            Some(p) => {
                py.push_str(p.plain());
                sx.push_str(p.first_letter());
            }
            None => {
                for lc in ch.to_lowercase() {
                    if lc.is_alphanumeric() {
                        py.push(lc);
                        sx.push(lc);
                    }
                }
            }
        }
    }
    (py, sx)
}

pub fn desktop_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(u) = std::env::var("USERPROFILE") {
        v.push(PathBuf::from(u).join("Desktop"));
    }
    if let Ok(p) = std::env::var("PUBLIC") {
        v.push(PathBuf::from(p).join("Desktop"));
    }
    v
}

pub fn root_key(cfg: &Config) -> String {
    if cfg.df_dir.is_empty() {
        "desktop".to_string()
    } else {
        cfg.df_dir.clone()
    }
}

pub fn root_dirs(cfg: &Config) -> Vec<PathBuf> {
    let key = root_key(cfg);
    if key == "desktop" {
        desktop_paths()
    } else {
        vec![PathBuf::from(&key)]
    }
}

fn icon_for(ext: &str, is_dir: bool) -> String {
    let name = if is_dir {
        "dir.png"
    } else {
        match ext.to_lowercase().as_str() {
            ".lnk" => "lnk.png",
            ".txt" => "txt.png",
            ".pdf" => "pdf.png",
            ".doc" | ".docx" => "docx.png",
            ".xls" | ".xlsx" => "xlsx.png",
            ".ppt" | ".pptx" => "pptx.png",
            ".zip" | ".rar" | ".7z" => "zip.png",
            ".json" => "JSON.png",
            ".exe" => "exe.png",
            ".jpg" | ".jpeg" | ".png" | ".gif" | ".bmp" | ".webp" => "image.png",
            ".mp3" | ".wav" | ".m4a" | ".flac" => "mp3.png",
            ".mp4" | ".mkv" | ".avi" | ".mov" => "mp4.png",
            ".js" | ".ts" => "js.png",
            ".html" | ".htm" => "html.png",
            ".css" => "css.png",
            ".bat" | ".cmd" => "bat.png",
            ".ps1" | ".py" | ".rs" | ".java" => "script.png",
            ".url" => "unkonw.png",
            _ => "unkonw.png",
        }
    };
    format!("file_icos/{}", name)
}

/// 对齐 easyDesktop `getFileType()` 的展示类型文案
pub fn type_label_for(file_type: &str, is_dir: bool) -> String {
    const SCRIPT_TYPES: &[&str] = &[
        "py", "java", "c", "cpp", "h", "hpp", "cs", "php", "rb", "go", "swift", "kt", "m", "pl",
        "r", "sh", "bash", "zsh", "lua", "scala", "groovy", "dart", "rs", "jl", "hs", "f", "f90",
        "f95", "v", "vhd", "clj", "ex", "exs", "elm", "purs", "erl", "hrl", "fs", "fsx", "fsi",
        "ml", "mli", "pas", "pp", "d", "nim", "cr", "cbl", "cob", "ada", "adb", "ads",
    ];
    if is_dir || file_type == "文件夹" || file_type == "dir" {
        return "文件夹".to_string();
    }
    if file_type == "SteamGame" {
        return "Steam游戏".to_string();
    }
    if file_type == "应用组" {
        return "应用组".to_string();
    }
    let e = file_type.trim_start_matches('.').to_lowercase();
    if SCRIPT_TYPES.contains(&e.as_str()) {
        return format!("{}脚本文件", e);
    }
    let label = match e.as_str() {
        "doc" | "docx" => "文档",
        "xls" | "xlsx" => "电子表格",
        "ppt" | "pptx" => "演示文稿",
        "pdf" => "PDF文件",
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" => "图片",
        "mp4" | "mkv" | "avi" | "mov" => "视频",
        "mp3" | "wav" | "m4a" | "flac" => "音频",
        "psd" | "fig" => "设计稿",
        "sql" => "数据库",
        "json" => "配置文件",
        "zip" | "rar" | "7z" => "压缩文件",
        "exe" => "应用程序",
        "lnk" => "快捷方式",
        _ => {
            return if e.is_empty() {
                "文件".to_string()
            } else {
                format!("{}文件", e)
            };
        }
    };
    label.to_string()
}

fn is_custom_icon_value(s: &str) -> bool {
    s.starts_with("file_icos/") || s.starts_with("imgs/")
}

fn resolve_custom_icon(raw: &str) -> String {
    let v = crate::icons::normalize_icon_value(raw);
    if is_custom_icon_value(&v) {
        v
    } else {
        v
    }
}

fn build_item(path: &Path, is_dir: bool, cfg: &Config) -> (ItemKind, FileItem) {
    let file_name_full = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| file_name_full.clone());

    let mut real_path: Option<String> = None;
    let mut ext = if is_dir {
        "dir".to_string()
    } else {
        path.extension()
            .map(|s| format!(".{}", s.to_string_lossy()))
            .unwrap_or_default()
    };

    if ext == ".lnk" {
        if let Some(target) = win32::resolve_lnk(&path.to_string_lossy()) {
            let tp = PathBuf::from(&target);
            ext = if tp.is_dir() {
                "dir".to_string()
            } else {
                tp.extension()
                    .map(|s| format!(".{}", s.to_string_lossy()))
                    .unwrap_or_default()
            };
            real_path = Some(target);
        }
    }

    let kind = if is_dir || ext == "dir" {
        ItemKind::Dir
    } else if ext == ".exe" || ext == ".url" || ext.eq_ignore_ascii_case(".lnk") {
        ItemKind::Exe
    } else {
        ItemKind::File
    };

    let path_str = path.to_string_lossy().to_string();
    let custom = cfg.ico.get(&path_str).map(|s| resolve_custom_icon(s));
    let has_custom = custom.is_some();
    let icon = match custom {
        Some(c) => c,
        None => {
            let want_real = kind == ItemKind::Exe
                && (ext.eq_ignore_ascii_case(".exe")
                    || ext.eq_ignore_ascii_case(".url")
                    || file_name_full.to_lowercase().ends_with(".lnk"));
            if want_real {
                crate::icons::icon_file(&path_str, 128)
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| icon_for(&ext, false))
            } else {
                icon_for(&ext, is_dir || ext == "dir")
            }
        }
    };

    let preview = if cfg.imgpre && kind == ItemKind::File && crate::preview::is_image_ext(&ext) {
        crate::preview::thumb_file(&path_str).map(|p| p.to_string_lossy().to_string())
    } else {
        None
    };

    let file_type = if is_dir || ext == "dir" {
        "文件夹".to_string()
    } else if ext.eq_ignore_ascii_case(".url") {
        match fs::read(path) {
            Ok(b) if String::from_utf8_lossy(&b).to_lowercase().contains("steam://") => {
                "SteamGame".to_string()
            }
            _ => ext.clone(),
        }
    } else {
        ext.clone()
    };

    let display_name = if kind == ItemKind::Dir {
        file_name_full.clone()
    } else {
        stem
    };
    let type_label = type_label_for(&file_type, is_dir || ext == "dir");
    let (py, sx) = build_pinyin(&format!("{} {}", display_name, file_name_full));

    let item = FileItem {
        file_path: path_str,
        file_name: display_name,
        full_name: file_name_full,
        file_type,
        type_label,
        kind,
        icon,
        preview,
        is_group: false,
        group_id: None,
        group_icons: Vec::new(),
        item_count: 0,
        starred: false,
        sys_app: false,
        clsid: None,
        real_path,
        edit_ico: has_custom,
        py,
        sx,
    };
    (kind, item)
}

fn star_of(path: &str) -> bool {
    config::read_cl()
        .get(path)
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

/// 为任意已存在路径构造条目（应用组添加成员时用）
pub fn item_for_path(path_str: &str) -> FileItem {
    let p = Path::new(path_str);
    let cfg = config::get();
    let (_, mut item) = build_item(p, p.is_dir(), &cfg);
    item.starred = star_of(path_str);
    item
}

fn normalize_group_ico(raw: &str) -> String {
    if raw.is_empty() {
        "file_icos/dir.png".to_string()
    } else {
        crate::icons::normalize_icon_value(raw)
    }
}

/// 桌面根目录下的应用组伪条目
pub fn group_items() -> Vec<FileItem> {
    let groups = config::read_groups();
    let Some(map) = groups.as_object() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (gid, g) in map {
        let name = g
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("应用组")
            .to_string();
        let files = g
            .get("files")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let icons: Vec<String> = files
            .iter()
            .filter_map(|f| f.get("ico").and_then(|v| v.as_str()))
            .map(normalize_group_ico)
            .take(4)
            .collect();
        let (py, sx) = build_pinyin(&format!("{} 应用组", name));
        out.push(FileItem {
            file_path: format!("__group__:{}", gid),
            file_name: name.clone(),
            full_name: name,
            file_type: "应用组".to_string(),
            type_label: "应用组".to_string(),
            kind: ItemKind::Exe,
            icon: icons
                .first()
                .cloned()
                .unwrap_or_else(|| "file_icos/dir.png".to_string()),
            preview: None,
            is_group: true,
            group_id: Some(gid.clone()),
            group_icons: icons,
            item_count: files.len(),
            starred: false,
            sys_app: false,
            clsid: None,
            real_path: None,
            edit_ico: false,
            py,
            sx,
        });
    }
    out
}

pub fn grouped_paths() -> HashSet<String> {
    let mut out = HashSet::new();
    let groups = config::read_groups();
    if let Some(map) = groups.as_object() {
        for g in map.values() {
            if let Some(files) = g.get("files").and_then(|v| v.as_array()) {
                for f in files {
                    if let Some(p) = f.get("filePath").and_then(|v| v.as_str()) {
                        out.insert(p.to_string());
                    }
                }
            }
        }
    }
    out
}

/// 系统软件伪条目定义（显示名, CLSID）
pub const SYS_APP_DEFS: [(&str, &str); 3] = [
    ("此电脑", "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"),
    ("控制面板", "::{26EE0668-A00A-44D7-9371-BEB064C98683}"),
    ("回收站", "::{645FF040-5081-101B-9F08-00AA002F954E}"),
];

/// 只有真实桌面文件/文件夹/快捷方式可以加入应用组；
/// 系统软件伪条目（此电脑/控制面板/回收站）与应用组伪路径都不可作为成员
pub fn can_join_group(path: &str) -> bool {
    !path.starts_with("__group__:") && !SYS_APP_DEFS.iter().any(|(name, _)| *name == path)
}

/// 系统项（此电脑 / 控制面板 / 回收站）
pub fn sys_items() -> Vec<FileItem> {
    SYS_APP_DEFS.iter()
        .map(|(name, clsid)| {
            let icon = crate::icons::icon_file(clsid, 128)
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "file_icos/dir.png".to_string());
            let (py, sx) = build_pinyin(name);
            FileItem {
                file_path: name.to_string(),
                file_name: name.to_string(),
                full_name: "explorer.exe".to_string(),
                file_type: ".exe".to_string(),
                type_label: "应用程序".to_string(),
                kind: ItemKind::Exe,
                icon,
                preview: None,
                is_group: false,
                group_id: None,
                group_icons: Vec::new(),
                item_count: 0,
                starred: false,
                sys_app: true,
                clsid: Some(clsid.to_string()),
                real_path: None,
                edit_ico: false,
                py,
                sx,
            }
        })
        .collect()
}

fn scan_dirs(dirs: &[PathBuf], show_hidden: bool, cfg: &Config) -> (Vec<FileItem>, Vec<FileItem>, Vec<FileItem>) {
    let mut exes = Vec::new();
    let mut dir_items = Vec::new();
    let mut files = Vec::new();
    for dir in dirs {
        let entries = match fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let name = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if name == "desktop.ini" {
                continue;
            }
            if !show_hidden && win32::is_hidden(&p) {
                continue;
            }
            let is_dir = p.is_dir();
            let (kind, item) = build_item(&p, is_dir, cfg);
            match kind {
                ItemKind::Exe => exes.push(item),
                ItemKind::Dir => dir_items.push(item),
                ItemKind::File => files.push(item),
            }
        }
    }
    (exes, dir_items, files)
}

/// 扫描一个视图：根目录（桌面 / 默认目录）或普通目录，并应用排序与标星置顶。
pub fn scan_view(cfg: &Config, dirs: &[PathBuf], is_root: bool, dir_key: &str) -> Vec<FileItem> {
    let (mut exes, mut dir_items, mut files) = scan_dirs(dirs, cfg.show_hidden_file, cfg);
    let mut extra = Vec::new();
    if is_root {
        if cfg.show_sys_app {
            extra.extend(sys_items());
        }
        extra.extend(group_items());
        let grouped = grouped_paths();
        if !grouped.is_empty() {
            exes.retain(|x| !grouped.contains(&x.file_path));
            dir_items.retain(|x| !grouped.contains(&x.file_path));
            files.retain(|x| !grouped.contains(&x.file_path));
        }
    }

    let mut all: Vec<FileItem> = Vec::new();
    all.extend(extra);
    all.extend(exes);
    all.extend(dir_items);
    all.extend(files);

    let saved = crate::order::saved_paths(&cfg.dir_order, dir_key);
    let paths: Vec<String> = all.iter().map(|x| x.file_path.clone()).collect();
    let ordered = if saved.is_empty() {
        paths
    } else {
        crate::order::merge_order(&saved, &paths)
    };
    let mut result: Vec<FileItem> = Vec::with_capacity(all.len());
    for path in &ordered {
        if let Some(pos) = all.iter().position(|x| x.file_path == *path) {
            result.push(all.remove(pos));
        }
    }
    result.extend(all);

    let cl = config::read_cl();
    let is_star = |item: &FileItem| -> bool {
        cl.get(&item.file_path)
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    };
    for item in result.iter_mut() {
        item.starred = is_star(item);
    }
    let mut starred = Vec::new();
    let mut normal = Vec::new();
    for item in result {
        if item.starred {
            starred.push(item);
        } else {
            normal.push(item);
        }
    }
    starred.extend(normal);
    starred
}

/// 读取根目录（默认桌面）列表
pub fn list_root(cfg: &Config) -> Vec<FileItem> {
    let key = root_key(cfg);
    scan_view(cfg, &root_dirs(cfg), true, &key)
}

/// 读取任意目录列表
pub fn list_dir(cfg: &Config, path: &str) -> Vec<FileItem> {
    scan_view(cfg, &[PathBuf::from(path)], false, path)
}

/// 读取应用组内成员列表
pub fn group_contents(gid: &str) -> Vec<FileItem> {
    let groups = config::read_groups();
    let files = groups
        .get(gid)
        .and_then(|g| g.get("files"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let cfg = config::get();
    files
        .iter()
        .filter_map(|v| {
            let path = v.get("filePath").and_then(|x| x.as_str())?.to_string();
            let p = Path::new(&path);
            let (_, mut item) = build_item(p, p.is_dir(), &cfg);
            item.file_name = v
                .get("fileName")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string())
                .unwrap_or(item.file_name);
            item.file_type = v
                .get("fileType")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string())
                .unwrap_or(item.file_type);
            item.type_label = type_label_for(&item.file_type, item.kind == ItemKind::Dir);
            item.starred = star_of(&path);
            Some(item)
        })
        .collect()
}

pub fn copy_into(src: &str, target_dir: &Path) -> Option<String> {
    let sp = Path::new(src);
    let name = sp.file_name()?.to_string_lossy().to_string();
    let (stem, ext) = match sp.extension() {
        Some(e) => (
            name.trim_end_matches(&format!(".{}", e.to_string_lossy())).to_string(),
            format!(".{}", e.to_string_lossy()),
        ),
        None => (name.clone(), String::new()),
    };
    let mut target = target_dir.join(&name);
    let mut i = 1;
    while target.exists() {
        let suffix = if i == 1 {
            " - 副本".to_string()
        } else {
            format!(" - 副本{}", i)
        };
        target = target_dir.join(format!("{}{}{}", stem, suffix, ext));
        i += 1;
        if i > 999 {
            break;
        }
    }
    let ok = if sp.is_dir() {
        copy_dir_recursive(sp, &target).is_ok()
    } else {
        fs::copy(sp, &target).is_ok()
    };
    if ok {
        Some(target.to_string_lossy().to_string())
    } else {
        None
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)?.flatten() {
        let p = e.path();
        let t = dst.join(e.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &t)?;
        } else {
            fs::copy(&p, &t)?;
        }
    }
    Ok(())
}

fn unique_path(dir: &Path, base_name: &str, ext: &str) -> PathBuf {
    let mut candidate = dir.join(format!("{}{}", base_name, ext));
    let mut i = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{} ({}){}", base_name, i, ext));
        i += 1;
        if i > 999 {
            break;
        }
    }
    candidate
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NewFileKind {
    Folder,
    Txt,
    Docx,
    Xlsx,
    Pptx,
}

/// 新建文件/文件夹，返回新路径
pub fn create_new(dir: &Path, kind: NewFileKind) -> std::io::Result<PathBuf> {
    match kind {
        NewFileKind::Folder => {
            let p = unique_path(dir, "新建文件夹", "");
            fs::create_dir_all(&p)?;
            Ok(p)
        }
        NewFileKind::Txt => {
            let p = unique_path(dir, "新建文本文档", ".txt");
            fs::write(&p, b"")?;
            Ok(p)
        }
        NewFileKind::Xlsx => {
            let p = unique_path(dir, "新建工作表", ".xlsx");
            fs::write(&p, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/empty.xlsx")))?;
            Ok(p)
        }
        NewFileKind::Docx => {
            let p = unique_path(dir, "新建文档", ".docx");
            write_minimal_docx(&p)?;
            Ok(p)
        }
        NewFileKind::Pptx => {
            let p = unique_path(dir, "新建演示文稿", ".pptx");
            write_minimal_pptx(&p)?;
            Ok(p)
        }
    }
}

fn zip_add(zw: &mut zip::ZipWriter<fs::File>, name: &str, data: &[u8]) -> std::io::Result<()> {
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored);
    zw.start_file(name, opts)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    zw.write_all(data)?;
    Ok(())
}

fn write_minimal_docx(path: &Path) -> std::io::Result<()> {
    let file = fs::File::create(path)?;
    let mut zw = zip::ZipWriter::new(file);
    zip_add(
        &mut zw,
        "[Content_Types].xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#,
    )?;
    zip_add(
        &mut zw,
        "_rels/.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
    )?;
    zip_add(
        &mut zw,
        "word/document.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p/><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#,
    )?;
    zw.finish()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    Ok(())
}

fn write_minimal_pptx(path: &Path) -> std::io::Result<()> {
    let file = fs::File::create(path)?;
    let mut zw = zip::ZipWriter::new(file);
    zip_add(
        &mut zw,
        "[Content_Types].xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/></Types>"#,
    )?;
    zip_add(
        &mut zw,
        "_rels/.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/></Relationships>"#,
    )?;
    zip_add(
        &mut zw,
        "ppt/presentation.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#,
    )?;
    zip_add(
        &mut zw,
        "ppt/_rels/presentation.xml.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/></Relationships>"#,
    )?;
    zip_add(
        &mut zw,
        "ppt/slideMasters/slideMaster1.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/></p:sldMaster>"#,
    )?;
    zip_add(
        &mut zw,
        "ppt/slides/slide1.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld></p:sld>"#,
    )?;
    zip_add(
        &mut zw,
        "ppt/slides/_rels/slide1.xml.rels",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/></Relationships>"#,
    )?;
    zip_add(
        &mut zw,
        "ppt/slideLayouts/slideLayout1.xml",
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" type="blank"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld></p:sldLayout>"#,
    )?;
    zw.finish()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    Ok(())
}

/// 校验并重命名文件/文件夹；成功返回新路径
pub fn rename_path(old: &Path, new_name: &str) -> Result<String, String> {
    let new_name = new_name.trim();
    if new_name.is_empty() {
        return Err("文件名不能为空".into());
    }
    if new_name.chars().any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')) {
        return Err("文件名包含非法字符".into());
    }
    let parent = old.parent().ok_or_else(|| "无法获取父目录".to_string())?;
    // 原版行为：重命名输入的是不含扩展名的显示名，自动保留原扩展名；
    // 目录不补扩展名；输入已带相同扩展名时不重复补。
    let is_dir = old.is_dir();
    let ext = old
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let final_name = if is_dir
        || ext.is_empty()
        || new_name.to_lowercase().ends_with(&ext.to_lowercase())
    {
        new_name.to_string()
    } else {
        format!("{}{}", new_name, ext)
    };
    let target = parent.join(&final_name);
    if target == old {
        return Ok(target.to_string_lossy().to_string());
    }
    if target.exists() {
        return Err("同名文件已存在".into());
    }
    fs::rename(old, &target).map_err(|e| format!("重命名失败: {e}"))?;
    Ok(target.to_string_lossy().to_string())
}

pub fn remove_permanently(path: &Path) -> Result<(), String> {
    let res = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    res.map_err(|e| format!("删除失败: {e}"))
}

/// 保存顺序（dir_order），传当前完整列表路径顺序
pub fn save_order(dir_key: &str, paths: Vec<String>) {
    config::set_dir_order(dir_key, paths);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::collections::BTreeMap;

    #[test]
    fn pinyin_full_and_initials() {
        let (py, sx) = build_pinyin("微信");
        assert_eq!(py, "weixin");
        assert_eq!(sx, "wx");
        let (py, sx) = build_pinyin("PDF阅读");
        assert_eq!(py, "pdfyuedu");
        assert_eq!(sx, "pdfyd");
        let (py, sx) = build_pinyin("A-1_文档");
        assert_eq!(py, "a1wendang");
        assert_eq!(sx, "a1wd");
    }

    #[test]
    fn order_merge_rules() {
        let paths: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        assert_eq!(crate::order::merge_order(&[], &paths), paths);
        let saved: Vec<String> = ["b", "gone", "a"].iter().map(|s| s.to_string()).collect();
        assert_eq!(
            crate::order::merge_order(&saved, &paths),
            vec!["b", "a", "c"]
        );
        let orders: BTreeMap<String, Vec<Value>> =
            BTreeMap::from([("desktop".to_string(), vec![json!("a"), json!({"filePath":"b"}), json!(1), json!(null)])]);
        assert_eq!(
            crate::order::saved_paths(&orders, "desktop"),
            vec!["a".to_string(), "b".to_string()]
        );
    }

    #[test]
    fn matches_query_case_insensitive_and_pinyin() {
        let item = FileItem {
            file_path: "C:/x/微信.lnk".into(),
            file_name: "微信".into(),
            full_name: "微信.lnk".into(),
            file_type: ".lnk".into(),
            type_label: "快捷方式".into(),
            kind: ItemKind::Exe,
            icon: String::new(),
            preview: None,
            is_group: false,
            group_id: None,
            group_icons: vec![],
            item_count: 0,
            starred: false,
            sys_app: false,
            clsid: None,
            real_path: None,
            edit_ico: false,
            py: "weixin".into(),
            sx: "wx".into(),
        };
        assert!(item.matches("微"));
        assert!(item.matches("WX"));
        assert!(item.matches("weixin"));
        assert!(!item.matches("qq"));
        assert!(item.matches("  "));
    }

    #[test]
    fn type_icon_mapping() {
        assert_eq!(icon_for(".txt", false), "file_icos/txt.png");
        assert_eq!(icon_for("dir", true), "file_icos/dir.png");
        assert_eq!(icon_for(".unknown", false), "file_icos/unkonw.png");
    }

    #[test]
    fn group_membership_excludes_sys_and_group_pseudo_paths() {
        for (name, _) in SYS_APP_DEFS {
            assert!(!can_join_group(name));
        }
        assert!(!can_join_group("__group__:g1"));
        assert!(can_join_group(r"C:\Users\x\Desktop\7-Zip.lnk"));
        assert!(can_join_group("D:/files/doc.txt"));
    }

    #[test]
    fn create_rename_copy_remove_roundtrip() {
        let base = std::env::temp_dir().join(format!("tidydesk_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        let folder = create_new(&base, NewFileKind::Folder).unwrap();
        assert!(folder.is_dir());
        assert_eq!(folder.file_name().unwrap().to_string_lossy(), "新建文件夹");
        let folder2 = create_new(&base, NewFileKind::Folder).unwrap();
        assert_eq!(folder2.file_name().unwrap().to_string_lossy(), "新建文件夹 (2)");

        let txt = create_new(&base, NewFileKind::Txt).unwrap();
        assert!(txt.exists());
        let docx = create_new(&base, NewFileKind::Docx).unwrap();
        assert!(docx.exists() && docx.metadata().unwrap().len() > 100);
        let xlsx = create_new(&base, NewFileKind::Xlsx).unwrap();
        assert!(xlsx.exists() && xlsx.metadata().unwrap().len() > 100);
        let pptx = create_new(&base, NewFileKind::Pptx).unwrap();
        assert!(pptx.exists() && pptx.metadata().unwrap().len() > 100);

        // 重命名：非法字符报错；与原版一致自动保留原扩展名；目标已存在报错
        assert!(rename_path(&txt, "新的名字.txt").is_ok());
        assert!(rename_path(&base.join("新的名字.txt"), "a/b").is_err());
        let kept_ext = rename_path(&base.join("新的名字.txt"), "改个名字").unwrap();
        assert!(kept_ext.ends_with("改个名字.txt"));
        let txt_b = create_new(&base, NewFileKind::Txt).unwrap();
        assert!(rename_path(&txt_b, "改个名字").is_err());

        // 复制重名自动加“ - 副本”
        let renamed = base.join("改个名字.txt");
        let copied = copy_into(&renamed.to_string_lossy(), &base);
        assert!(copied.is_some());
        let copied2 = copy_into(&renamed.to_string_lossy(), &base);
        assert!(copied2.unwrap().contains("副本"));

        // 删除
        assert!(renamed.exists());
        remove_permanently(&renamed).unwrap();
        assert!(!renamed.exists());

        let _ = fs::remove_dir_all(&base);
    }
}
