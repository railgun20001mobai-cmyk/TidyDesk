//! 配置读写：沿用 easyDesktop 的 config.json / user_class.json / user_groups.json /
//! cl_data.json 数据格式，放在 exe 同目录（只读目录时退回 %APPDATA%\TidyDesk）。

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static CONFIG: OnceLock<Mutex<Config>> = OnceLock::new();
static EXE_DIR: OnceLock<PathBuf> = OnceLock::new();

/// 唯一版本来源：`Cargo.toml` 的 `version`。
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// 应用标识名称：所有落盘/系统项都带 TidyDesk 前缀，避免与 easyDesktop-tauri 混淆。
pub const APP_NAME: &str = "TidyDesk";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenInfo {
    pub w: i64,
    pub h: i64,
    pub x: i64,
    pub y: i64,
    #[serde(rename = "outPos")]
    pub out_pos: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreensWinInfo {
    pub w_pc: f64,
    pub h_pc: f64,
    pub infos: BTreeMap<String, ScreenInfo>,
}

impl Default for ScreensWinInfo {
    fn default() -> Self {
        Self {
            w_pc: 0.65,
            h_pc: 0.6,
            infos: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: String,
    pub theme: String,
    pub language: String,
    #[serde(rename = "themeChangeType")]
    pub theme_change_type: String,
    pub view: String,
    pub auto_start: bool,
    pub use_bg: bool,
    pub bg: String,
    pub ms_ef: i64,
    pub ign_update: String,
    pub width: i64,
    pub height: i64,
    pub full_screen: bool,
    pub fdr: bool,
    pub cf_type: String,
    pub cf_hotkey: String,
    pub corner_size: String,
    pub out_cf_type: String,
    #[serde(rename = "show_sysApp")]
    pub show_sys_app: bool,
    #[serde(deserialize_with = "de_f64_flexible")]
    pub scale: f64,
    pub df_dir: String,
    pub df_dir_name: String,
    pub of_s: bool,
    #[serde(rename = "outPos")]
    pub out_pos: String,
    pub imgpre: bool,
    #[serde(rename = "bgType")]
    pub bg_type: String,
    pub blur_bg: bool,
    pub blur_effect: i64,
    pub dir_order: BTreeMap<String, Vec<Value>>,
    pub class_order: Vec<String>,
    pub ico: BTreeMap<String, String>,
    pub dbc_action: String,
    pub show_hidden_file: bool,
    pub custom: Value,
    #[serde(rename = "screens_winInfo")]
    pub screens_win_info: ScreensWinInfo,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Config {
    fn default() -> Self {
        let (w, h) = crate::win32::screen_size();
        Self {
            version: APP_VERSION.to_string(),
            theme: "light".to_string(),
            language: "zh-CN".to_string(),
            theme_change_type: "1".to_string(),
            view: "block".to_string(),
            auto_start: false,
            use_bg: false,
            bg: String::new(),
            ms_ef: 0,
            ign_update: String::new(),
            width: (w as f64 * 0.65) as i64,
            height: (h as f64 * 0.55) as i64,
            full_screen: false,
            fdr: true,
            cf_type: "1".to_string(),
            cf_hotkey: "win+alt+z".to_string(),
            corner_size: "2".to_string(),
            out_cf_type: "2".to_string(),
            show_sys_app: false,
            scale: 80.0,
            df_dir: "desktop".to_string(),
            df_dir_name: "桌面".to_string(),
            of_s: true,
            out_pos: "1".to_string(),
            imgpre: true,
            bg_type: "3".to_string(),
            blur_bg: true,
            blur_effect: 30,
            dir_order: BTreeMap::new(),
            class_order: Vec::new(),
            ico: BTreeMap::new(),
            dbc_action: "1".to_string(),
            show_hidden_file: false,
            custom: json!({}),
            screens_win_info: ScreensWinInfo::default(),
            extra: Map::new(),
        }
    }
}

fn de_f64_flexible<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = Value::deserialize(deserializer)?;
    match v {
        Value::Number(n) => n
            .as_f64()
            .ok_or_else(|| serde::de::Error::custom("数字无法转换为 f64")),
        Value::String(s) => s
            .parse::<f64>()
            .map_err(|e| serde::de::Error::custom(format!("不是有效数字: {e}"))),
        _ => Err(serde::de::Error::custom("期望数字或数字字符串")),
    }
}

pub fn exe_dir() -> &'static PathBuf {
    EXE_DIR.get_or_init(|| {
        let dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        if dir_writable(&dir) {
            return dir;
        }
        let fallback = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join(APP_NAME);
        let _ = fs::create_dir_all(&fallback);
        if dir_writable(&fallback) {
            fallback
        } else {
            dir
        }
    })
}

/// 允许测试/调试覆盖数据目录（不写回系统配置）。
pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("TIDYDESK_DATA_DIR") {
        if !dir.trim().is_empty() {
            let p = PathBuf::from(dir);
            let _ = fs::create_dir_all(&p);
            if dir_writable(&p) {
                return p;
            }
        }
    }
    exe_dir().clone()
}

fn dir_writable(dir: &Path) -> bool {
    let probe = dir.join(".td_write_test");
    match fs::write(&probe, b"1") {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn corrupt_backup_path(path: &Path, stamp: &str) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "config".to_string());
    let ext = path
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    let mut candidate = path.with_file_name(format!("{}.corrupt-bak-{}{}", stem, stamp, ext));
    let mut i = 1;
    while candidate.exists() {
        candidate = path.with_file_name(format!("{}.corrupt-bak-{}-{}{}", stem, stamp, i, ext));
        i += 1;
    }
    candidate
}

fn read_json<T>(path: PathBuf, fallback: T) -> T
where
    T: DeserializeOwned,
{
    match fs::read_to_string(&path) {
        Ok(s) => match serde_json::from_str::<T>(&s) {
            Ok(v) => v,
            Err(e) => {
                let backup = corrupt_backup_path(&path, &crate::win32::file_timestamp_str());
                match fs::rename(&path, &backup) {
                    Ok(()) => crate::logging::warn(
                        "config",
                        format!(
                            "{} 解析失败: {}；已备份到 {}",
                            path.display(),
                            e,
                            backup.display()
                        ),
                    ),
                    Err(re) => crate::logging::error(
                        "config",
                        format!(
                            "{} 解析失败: {}；备份到 {} 也失败: {}",
                            path.display(),
                            e,
                            backup.display(),
                            re
                        ),
                    ),
                }
                fallback
            }
        },
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            crate::logging::warn("config", format!("读取 {} 失败: {}", path.display(), e));
            fallback
        }
        Err(_) => fallback,
    }
}

/// 原子写：先写 .tmp 再 rename。
pub fn write_json<T: Serialize + ?Sized>(path: &Path, data: &T) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(data)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    if let Err(e) = fs::write(&tmp, text) {
        crate::logging::error("config", format!("写入 {} 失败: {}", tmp.display(), e));
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp, path) {
        crate::logging::error("config", format!("替换 {} 失败: {}", path.display(), e));
        return Err(e);
    }
    Ok(())
}

pub fn init() {
    let dir = data_dir();
    let path = dir.join("config.json");
    let mut cfg = if path.exists() {
        read_json(path.clone(), Config::default())
    } else {
        let d = Config::default();
        let _ = write_json(&path, &d);
        d
    };
    cfg.version = APP_VERSION.to_string();
    let _ = CONFIG.set(Mutex::new(cfg));
}

pub fn get() -> Config {
    CONFIG
        .get()
        .and_then(|m| m.lock().ok())
        .map(|g| g.clone())
        .unwrap_or_else(Config::default)
}

/// 在锁内完成一次读改写；闭包返回 `true` 才落盘。
pub fn mutate<F>(f: F)
where
    F: FnOnce(&mut Config) -> bool,
{
    let Some(m) = CONFIG.get() else {
        return;
    };
    let Ok(mut g) = m.lock() else {
        return;
    };
    if f(&mut g) {
        let _ = write_json(&data_dir().join("config.json"), &*g);
    }
}

/// 按 top-level key 更新单个配置项（JSON 边界，未知键进 extra）。
pub fn update(part: &str, data: Value) {
    mutate(|cfg| {
        let mut value = match serde_json::to_value(&*cfg) {
            Ok(v) => v,
            Err(e) => {
                crate::logging::error("config", format!("更新 {} 前序列化失败: {e}", part));
                return false;
            }
        };
        let Some(o) = value.as_object_mut() else {
            crate::logging::error("config", "配置根节点不是对象，拒绝更新");
            return false;
        };
        o.insert(part.to_string(), data);
        match serde_json::from_value::<Config>(value) {
            Ok(next) => {
                *cfg = next;
                true
            }
            Err(e) => {
                crate::logging::error("config", format!("更新 {} 的类型不匹配: {e}", part));
                false
            }
        }
    });
}

pub fn set_dir_order(dir_key: &str, order: Vec<String>) {
    mutate(|cfg| {
        let values = order.into_iter().map(Value::String).collect();
        cfg.dir_order.insert(dir_key.to_string(), values);
        true
    });
}

pub fn remove_path_from_orders(file_path: &str) {
    mutate(|cfg| {
        let mut dirty = false;
        for arr in cfg.dir_order.values_mut() {
            let before = arr.len();
            arr.retain(|x| crate::order::item_path(x) != Some(file_path));
            dirty |= arr.len() != before;
        }
        dirty
    });
}

pub fn set_icon(path: &str, url: Option<&str>) {
    mutate(|cfg| match url {
        Some(u) => {
            cfg.ico.insert(path.to_string(), u.to_string());
            true
        }
        None => cfg.ico.remove(path).is_some(),
    });
}

// ===== 分类 / 分组 / 标星 =====

fn class_path() -> PathBuf {
    data_dir().join("user_class.json")
}

pub fn read_classes() -> Value {
    read_json(class_path(), json!({"desktop": {}}))
}

pub fn write_classes(data: &Value) {
    let _ = write_json(&class_path(), data);
}

fn cl_path() -> PathBuf {
    data_dir().join("cl_data.json")
}

pub fn read_cl() -> Value {
    read_json(cl_path(), json!({}))
}

pub fn write_cl(data: &Value) {
    let _ = write_json(&cl_path(), data);
}

pub fn add_file_to_class(class_name: &str, file_path: &str, display_name: &str) {
    if class_name.is_empty() || class_name == "全部" || class_name == "all" {
        return;
    }
    let dir = default_dir_key();
    let mut classes = read_classes();
    if let Some(obj) = classes.as_object_mut() {
        let d = obj.entry(dir).or_insert_with(|| json!({}));
        if let Some(dm) = d.as_object_mut() {
            let entry = dm.entry(class_name).or_insert_with(|| json!([]));
            if let Some(arr) = entry.as_array_mut() {
                let exists = arr
                    .iter()
                    .any(|x| x.get("filePath").and_then(|v| v.as_str()) == Some(file_path));
                if !exists {
                    arr.push(json!({
                        "filePath": file_path,
                        "fileName": display_name,
                        "fileType": "应用组",
                        "isGroup": true,
                    }));
                }
            }
        }
    }
    write_classes(&classes);
}

pub fn remove_file_from_classes(file_path: &str) {
    let mut classes = read_classes();
    let mut dirty = false;
    if let Some(obj) = classes.as_object_mut() {
        for (_, map) in obj.iter_mut() {
            if let Some(dm) = map.as_object_mut() {
                for (_, list) in dm.iter_mut() {
                    if let Some(arr) = list.as_array_mut() {
                        let before = arr.len();
                        arr.retain(|x| {
                            x.get("filePath").and_then(|v| v.as_str()) != Some(file_path)
                        });
                        if arr.len() != before {
                            dirty = true;
                        }
                    }
                }
            }
        }
    }
    if dirty {
        write_classes(&classes);
    }
}

pub fn rename_in_classes(file_path: &str, new_name: &str) {
    let mut classes = read_classes();
    let mut dirty = false;
    if let Some(obj) = classes.as_object_mut() {
        for (_, map) in obj.iter_mut() {
            if let Some(dm) = map.as_object_mut() {
                for (_, list) in dm.iter_mut() {
                    if let Some(arr) = list.as_array_mut() {
                        for item in arr.iter_mut() {
                            let same = item
                                .get("filePath")
                                .and_then(|v| v.as_str())
                                .map(|p| p == file_path)
                                .unwrap_or(false);
                            if same {
                                if let Some(o) = item.as_object_mut() {
                                    o.insert("fileName".into(), json!(new_name));
                                    dirty = true;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if dirty {
        write_classes(&classes);
    }
}

pub fn default_dir_key() -> String {
    let df = get().df_dir;
    if df.is_empty() {
        "desktop".to_string()
    } else {
        df
    }
}

/// 合并启动扫描到 dir_order，返回变化条数（0 = 未写盘）。
pub fn merge_desktop_order_paths(dir_key: &str, paths: Vec<String>) -> usize {
    let Some(m) = CONFIG.get() else {
        return 0;
    };
    let Ok(mut g) = m.lock() else {
        return 0;
    };
    let saved = crate::order::saved_paths(&g.dir_order, dir_key);
    let result = crate::order::merge_order(&saved, &paths);
    let changed = result.len() != saved.len() || result.iter().zip(saved.iter()).any(|(a, b)| a != b);
    if !changed {
        return 0;
    }
    g.dir_order.insert(
        dir_key.to_string(),
        result
            .iter()
            .map(|p| Value::String(p.clone()))
            .collect(),
    );
    let _ = write_json(&data_dir().join("config.json"), &*g);
    result.len()
}

fn groups_path() -> PathBuf {
    data_dir().join("user_groups.json")
}

pub fn read_groups() -> Value {
    read_json(groups_path(), json!({}))
}

pub fn write_groups(data: &Value) {
    let _ = write_json(&groups_path(), data);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_uses_package_version() {
        let cfg = Config::default();
        assert_eq!(cfg.version, APP_VERSION);
    }

    #[test]
    fn corrupt_backup_keeps_json_extension_and_timestamp() {
        let p = corrupt_backup_path(Path::new("C:/td/config.json"), "20261021-181500");
        let name = p.file_name().unwrap().to_string_lossy();
        assert_eq!(name, "config.corrupt-bak-20261021-181500.json");
    }

    #[test]
    fn missing_scale_falls_back_to_default() {
        let cfg: Config = serde_json::from_value(json!({})).unwrap();
        assert_eq!(cfg.scale, 80.0);
    }

    #[test]
    fn config_keeps_unknown_keys_and_accepts_string_scale() {
        let cfg: Config = serde_json::from_value(json!({
            "scale": "80",
            "show_sysApp": true,
            "auto_start_priority": true,
            "userTheme": { "primary": "#fff" },
            "dir_order": { "desktop": ["a", { "filePath": "b" }, 1, null] }
        }))
        .unwrap();
        assert_eq!(cfg.scale, 80.0);
        assert!(cfg.show_sys_app);
        assert_eq!(cfg.extra.get("auto_start_priority"), Some(&json!(true)));
        assert!(cfg.extra.get("userTheme").is_some());
        assert_eq!(cfg.dir_order["desktop"].len(), 4);
    }
}
