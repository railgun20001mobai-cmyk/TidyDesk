//! 业务动作：分类/应用组/文件操作/菜单执行/对话框确认/设置项应用/拖拽重排。

use gpui::*;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::app::*;
use crate::config;
use crate::files::{self, FileItem, ItemKind, NewFileKind};
use crate::win32;

// ===== 对话框几何（渲染与点击命中共用） =====

#[derive(Clone, Debug, Default)]
pub struct DialogUI {
    pub box_rect: Rect,
    pub input: Option<Rect>,
    pub list: Option<Rect>,
    pub cancel: Rect,
    pub confirm: Rect,
    pub secondary: Option<Rect>,
    pub close: Option<Rect>,
}

pub fn dialog_box_rect(kind: &DialogKind, w: f32, h: f32) -> Rect {
    let (bw, bh): (f32, f32) = match kind {
        DialogKind::NewCategory { .. } | DialogKind::EditCategory { .. } => (540.0, 462.0),
        DialogKind::GroupView { .. } => (690.0, 520.0),
        DialogKind::DeleteFile { .. } => (430.0, 226.0),
        DialogKind::ConfirmDeleteGroup { .. } | DialogKind::ConfirmDeleteCategory { .. } => {
            (410.0, 208.0)
        }
        DialogKind::Rename { .. } | DialogKind::GroupRename { .. } => (390.0, 204.0),
        DialogKind::About => (380.0, 200.0),
    };
    let bw = bw.min((w - 40.0).max(200.0));
    let bh = bh.min((h - 40.0).max(120.0));
    Rect::new(((w - bw) / 2.0).round(), ((h - bh) / 2.0).round(), bw, bh)
}

pub fn dialog_ui(kind: &DialogKind, w: f32, h: f32) -> DialogUI {
    let b = dialog_box_rect(kind, w, h);
    let mut ui = DialogUI {
        box_rect: b,
        ..Default::default()
    };
    match kind {
        DialogKind::NewCategory { .. } | DialogKind::EditCategory { .. } => {
            ui.input = Some(Rect::new(b.x + 24.0, b.y + 78.0, b.w - 48.0, 34.0));
            ui.list = Some(Rect::new(
                b.x + 24.0,
                b.y + 144.0,
                b.w - 48.0,
                (b.h - 144.0 - 64.0).max(60.0),
            ));
            ui.confirm = Rect::new(b.right() - 24.0 - 84.0, b.bottom() - 24.0 - 32.0, 84.0, 32.0);
            ui.cancel = Rect::new(ui.confirm.x - 10.0 - 84.0, ui.confirm.y, 84.0, 32.0);
        }
        DialogKind::GroupView { .. } => {
            ui.close = Some(Rect::new(b.right() - 40.0, b.y + 12.0, 28.0, 28.0));
        }
        DialogKind::DeleteFile { .. } => {
            ui.confirm = Rect::new(b.right() - 24.0 - 96.0, b.bottom() - 24.0 - 32.0, 96.0, 32.0);
            ui.secondary = Some(Rect::new(ui.confirm.x - 8.0 - 96.0, ui.confirm.y, 96.0, 32.0));
            ui.cancel = Rect::new(ui.secondary.unwrap().x - 8.0 - 72.0, ui.confirm.y, 72.0, 32.0);
        }
        DialogKind::ConfirmDeleteGroup { .. } | DialogKind::ConfirmDeleteCategory { .. } => {
            ui.confirm = Rect::new(b.right() - 24.0 - 96.0, b.bottom() - 24.0 - 32.0, 96.0, 32.0);
            ui.cancel = Rect::new(ui.confirm.x - 10.0 - 84.0, ui.confirm.y, 84.0, 32.0);
        }
        DialogKind::Rename { .. } | DialogKind::GroupRename { .. } => {
            ui.input = Some(Rect::new(b.x + 24.0, b.y + 78.0, b.w - 48.0, 36.0));
            ui.confirm = Rect::new(b.right() - 24.0 - 84.0, b.bottom() - 24.0 - 32.0, 84.0, 32.0);
            ui.cancel = Rect::new(ui.confirm.x - 10.0 - 84.0, ui.confirm.y, 84.0, 32.0);
        }
        DialogKind::About => {
            ui.confirm = Rect::new(b.right() - 24.0 - 84.0, b.bottom() - 24.0 - 32.0, 84.0, 32.0);
            ui.cancel = ui.confirm;
        }
    }
    ui
}

/// 分类编辑对话框中的可见行：(路径, 显示名, 是否选中, 行矩形)
pub fn category_dialog_rows(
    app: &TidyApp,
    selected: &HashSet<String>,
    scroll: f32,
    list_rect: Rect,
) -> Vec<(String, String, bool, Rect)> {
    let mut all: Vec<&FileItem> = app.items.iter().collect();
    // 已选中的排最前
    all.sort_by_key(|it| if selected.contains(&it.file_path) { 0 } else { 1 });
    let mut out = Vec::new();
    for (i, it) in all.iter().enumerate() {
        let y = list_rect.y + i as f32 * 30.0 - scroll;
        let r = Rect::new(list_rect.x, y, list_rect.w, 30.0);
        if y + 30.0 <= list_rect.y || y >= list_rect.bottom() {
            continue;
        }
        out.push((
            it.file_path.clone(),
            if it.file_name.is_empty() { it.full_name.clone() } else { it.file_name.clone() },
            selected.contains(&it.file_path),
            r,
        ));
    }
    out
}

// ===== 配置与分类 =====

impl TidyApp {
    pub fn refresh_cfg_only(&mut self) {
        self.cfg = config::get();
        self.palette = crate::theme::Palette::for_theme(&self.cfg.theme);
        self.view = if self.cfg.view == "list" { ViewMode::List } else { ViewMode::Grid };
    }

    pub fn load_categories(&mut self) {
        let dir = config::default_dir_key();
        let classes = config::read_classes();
        let map = classes
            .get(&dir)
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        let mut order = self.cfg.class_order.clone();
        if order.is_empty() {
            order = map.keys().cloned().collect();
        } else {
            order.retain(|k| map.contains_key(k));
            for k in map.keys() {
                if !order.contains(k) {
                    order.push(k.clone());
                }
            }
        }
        let cats: Vec<(String, usize)> = order
            .into_iter()
            .filter_map(|k| {
                map.get(&k)
                    .map(|v| (k.clone(), v.as_array().map(|a| a.len()).unwrap_or(0)))
            })
            .collect();
        self.categories = cats;
        if self.current_class != "全部" && !self.categories.iter().any(|(n, _)| n == &self.current_class) {
            self.current_class = "全部".to_string();
        }
    }

    pub fn reload_items(&mut self) {
        // 配置可能刚被其他操作改过（排序、隐藏项、系统项等），重新取一份快照
        self.cfg = config::get();
        self.items = if let Some(cur) = self.dir_stack.last() {
            files::list_dir(&self.cfg, cur)
        } else {
            files::list_root(&self.cfg)
        };
        self.recompute_visible();
        // 清理已不存在的选中项
        let exist: HashSet<String> = self.items.iter().map(|i| i.file_path.clone()).collect();
        self.selected.retain(|p| exist.contains(p));
        if let Some(anchor) = &self.selection_anchor {
            if !exist.contains(anchor) {
                self.selection_anchor = None;
            }
        }
    }

    pub fn recompute_visible(&mut self) {
        let class_set: Option<HashSet<String>> = if self.current_class == "全部" {
            None
        } else {
            Some(self.class_member_paths(&self.current_class))
        };
        let q = self.search_query.trim().to_lowercase();
        let mut out = Vec::new();
        for (i, item) in self.items.iter().enumerate() {
            if let Some(set) = &class_set {
                if !set.contains(&item.file_path) {
                    continue;
                }
            }
            if !q.is_empty() && !item.matches(&q) {
                continue;
            }
            out.push(i);
        }
        self.visible = out;
    }

    pub fn class_member_paths(&self, class: &str) -> HashSet<String> {
        let dir = config::default_dir_key();
        let classes = config::read_classes();
        let mut out = HashSet::new();
        if let Some(arr) = classes
            .get(&dir)
            .and_then(|d| d.get(class))
            .and_then(|v| v.as_array())
        {
            for item in arr {
                if let Some(p) = item.get("filePath").and_then(|v| v.as_str()) {
                    out.insert(p.to_string());
                }
            }
        }
        out
    }

    pub fn current_dir_for_ops(&self) -> PathBuf {
        if let Some(cur) = self.dir_stack.last() {
            return PathBuf::from(cur);
        }
        if self.cfg.df_dir.is_empty() || self.cfg.df_dir == "desktop" {
            files::desktop_paths()
                .into_iter()
                .next()
                .unwrap_or_else(|| PathBuf::from("."))
        } else {
            PathBuf::from(&self.cfg.df_dir)
        }
    }

    pub fn current_order_key(&self) -> String {
        if let Some(cur) = self.dir_stack.last() {
            cur.clone()
        } else {
            files::root_key(&self.cfg)
        }
    }

    pub fn set_class(&mut self, name: String, cx: &mut Context<Self>) {
        if self.current_class == name {
            self.menu = None;
            return;
        }
        let mut names: Vec<String> = vec!["全部".into()];
        names.extend(self.categories.iter().map(|(n, _)| n.clone()));
        let cur_i = names.iter().position(|n| n == &self.current_class).unwrap_or(0);
        let tgt_i = names.iter().position(|n| n == &name).unwrap_or(0);
        self.page_dir = if tgt_i >= cur_i { 1.0 } else { -1.0 };
        self.pending_page_class = Some(name.clone());
        self.page_out = Some((Instant::now(), name));
        self.menu = None;
        cx.notify();
    }

    pub fn navigate_into(&mut self, path: String, cx: &mut Context<Self>) {
        self.dir_stack.push(path);
        self.current_class = "全部".into();
        self.selected.clear();
        self.scroll_y = 0.0;
        self.menu = None;
        self.search_query.clear();
        self.search_input.update(cx, |i, cx| i.set_text_silent("", cx));
        self.reload_items();
        self.page_in = Some((Instant::now(), 1.0));
        cx.notify();
    }

    pub fn go_up(&mut self, depth: usize, cx: &mut Context<Self>) {
        if depth >= self.dir_stack.len() {
            return;
        }
        let depth = depth.max(0);
        self.dir_stack.truncate(depth);
        self.current_class = "全部".into();
        self.selected.clear();
        self.scroll_y = 0.0;
        self.menu = None;
        self.reload_items();
        self.page_in = Some((Instant::now(), -1.0));
        cx.notify();
    }

    pub fn item_at_visible(&self, v: usize) -> Option<&FileItem> {
        self.visible.get(v).and_then(|i| self.items.get(*i))
    }

    pub fn item_json(item: &FileItem) -> Value {
        let mut v = json!({
            "filePath": item.file_path,
            "fileName": item.file_name,
            "fileType": item.file_type,
            "ico": item.icon,
            "isGroup": item.is_group,
        });
        if let Some(o) = v.as_object_mut() {
            if !item.full_name.is_empty() {
                o.insert("file".into(), json!(item.full_name));
            }
            if item.starred {
                o.insert("cl".into(), json!(true));
            }
        }
        v
    }

    pub fn set_starred(&mut self, path: &str, star: bool, cx: &mut Context<Self>) {
        let mut cl = config::read_cl();
        if let Some(o) = cl.as_object_mut() {
            o.insert(path.to_string(), json!(star));
        }
        config::write_cl(&cl);
        self.reload_items();
        cx.notify();
    }

    // ===== 打开 / 导航 =====

    pub fn open_item(&mut self, visible_idx: usize, cx: &mut Context<Self>) {
        let Some(item) = self.item_at_visible(visible_idx).cloned() else {
            return;
        };
        if item.is_group {
            self.open_group_view(item.group_id.clone().unwrap_or_default(), item.file_name.clone(), cx);
            return;
        }
        if item.sys_app {
            if let Some(clsid) = &item.clsid {
                win32::open_sys_folder(clsid);
            }
            self.hide_panel(cx);
            return;
        }
        if item.kind == ItemKind::Dir {
            self.navigate_into(item.file_path.clone(), cx);
            return;
        }
        win32::shell_open(&item.file_path);
        self.hide_panel(cx);
    }

    pub fn open_path_direct(&mut self, path: &str, is_dir: bool, cx: &mut Context<Self>) {
        if is_dir {
            self.navigate_into(path.to_string(), cx);
        } else {
            win32::shell_open(path);
            self.hide_panel(cx);
        }
    }

    pub fn open_group_view(&mut self, gid: String, name: String, cx: &mut Context<Self>) {
        let items = files::group_contents(&gid);
        self.dialog = Some(DialogState {
            kind: DialogKind::GroupView {
                gid,
                name,
                scroll: 0.0,
                selected: None,
                items,
            },
        });
        self.menu = None;
        self.settings_open = false;
        self.dialog_error = None;
        cx.notify();
    }

    pub fn refresh_group_view(&mut self) {
        if let Some(d) = self.dialog.as_mut() {
            if let DialogKind::GroupView { gid, items, .. } = &mut d.kind {
                *items = files::group_contents(gid);
            }
        }
    }

    // ===== 菜单构建 =====

    fn menu_def(label: &str, action: MenuAction) -> MenuItemDef {
        MenuItemDef {
            label: label.to_string(),
            action,
            danger: false,
            separator_before: false,
            disabled: false,
        }
    }

    pub fn show_menu_at(
        &mut self,
        pos: (f32, f32),
        items: Vec<MenuItemDef>,
        target: MenuTarget,
        group_gid: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.menu = Some(MenuState {
            pos,
            items,
            menu_rect: Rect::default(),
            target,
            group_gid,
        });
        let layout = self.compute_layout(self.view_w, self.view_h);
        if let Some(m) = self.menu.as_mut() {
            m.menu_rect = layout.menu_rect.unwrap_or_default();
        }
        cx.notify();
    }

    pub fn open_item_menu(&mut self, visible_idx: usize, pos: (f32, f32), cx: &mut Context<Self>) {
        let Some(item) = self.item_at_visible(visible_idx).cloned() else {
            return;
        };
        let mut items = Vec::new();
        if item.is_group {
            let gid = item.group_id.clone().unwrap_or_default();
            items.push(Self::menu_def("打开组", MenuAction::OpenGroup(gid.clone())));
            items.push(Self::menu_def("重命名", MenuAction::RenameGroup(gid.clone())));
            let mut del = Self::menu_def("解散组", MenuAction::DeleteGroup(gid.clone()));
            del.danger = true;
            del.separator_before = true;
            items.push(del);
            self.show_menu_at(pos, items, MenuTarget::Item(visible_idx), Some(gid), cx);
            return;
        }
        items.push(Self::menu_def("打开", MenuAction::Open));
        if item.sys_app {
            self.show_menu_at(pos, items, MenuTarget::Item(visible_idx), None, cx);
            return;
        }
        items.push(Self::menu_def("打开文件所在位置", MenuAction::OpenLocation));
        {
            let mut copy = Self::menu_def("复制", MenuAction::Copy);
            copy.separator_before = true;
            items.push(copy);
        }
        items.push(Self::menu_def("重命名", MenuAction::Rename));
        if item.edit_ico {
            items.push(Self::menu_def("恢复默认图标", MenuAction::RestoreIcon));
        } else {
            items.push(Self::menu_def("自定义图标", MenuAction::CustomIcon));
        }
        // 添加到组
        if let Some(map) = config::read_groups().as_object().cloned() {
            for (gid, g) in map {
                let gname = g.get("name").and_then(|v| v.as_str()).unwrap_or("应用组");
                items.push(Self::menu_def(
                    &format!("添加到组 · {gname}"),
                    MenuAction::AddToGroup(gid),
                ));
            }
        }
        if self.is_in_group_view() {
            if let Some(gid) = self.group_view_gid() {
                items.push(Self::menu_def(
                    "移出应用组",
                    MenuAction::RemoveFromGroup { gid, path: item.file_path.clone() },
                ));
            }
        }
        let star_label = if item.starred { "取消标星" } else { "标星" };
        items.push(Self::menu_def(star_label, MenuAction::Star(!item.starred)));
        {
            let mut del = Self::menu_def(
                "删除",
                MenuAction::DeleteFile { path: item.file_path.clone(), name: item.full_name.clone() },
            );
            del.danger = true;
            del.separator_before = true;
            items.push(del);
        }
        self.show_menu_at(pos, items, MenuTarget::Item(visible_idx), None, cx);
    }

    pub fn open_group_view_item_menu(&mut self, path: String, pos: (f32, f32), cx: &mut Context<Self>) {
        let Some(gid) = self.group_view_gid() else { return };
        let item = files::group_contents(&gid).into_iter().find(|i| i.file_path == path);
        let mut items = Vec::new();
        items.push(Self::menu_def("打开", MenuAction::Open));
        items.push(Self::menu_def("打开文件所在位置", MenuAction::OpenLocation));
        items.push(Self::menu_def(
            "移出应用组",
            MenuAction::RemoveFromGroup { gid: gid.clone(), path: path.clone() },
        ));
        if let Some(it) = &item {
            let star_label = if it.starred { "取消标星" } else { "标星" };
            items.push(Self::menu_def(star_label, MenuAction::Star(!it.starred)));
        }
        self.show_menu_at(pos, items, MenuTarget::GroupViewItem(path), Some(gid), cx);
    }

    pub fn open_blank_menu(&mut self, pos: (f32, f32), cx: &mut Context<Self>) {
        let can_paste = !self.clipboard_paths.is_empty() || !win32::get_clipboard_files().is_empty();
        let mut items = Vec::new();
        let mut paste = Self::menu_def("粘贴", MenuAction::Paste);
        paste.disabled = !can_paste;
        items.push(paste);
        let mut nf = Self::menu_def("新建文件夹", MenuAction::NewFile(NewFileKind::Folder));
        nf.separator_before = true;
        items.push(nf);
        items.push(Self::menu_def("新建文本文档", MenuAction::NewFile(NewFileKind::Txt)));
        items.push(Self::menu_def("新建 Word 文档", MenuAction::NewFile(NewFileKind::Docx)));
        items.push(Self::menu_def("新建 Excel 表格", MenuAction::NewFile(NewFileKind::Xlsx)));
        items.push(Self::menu_def("新建 PPT 演示文稿", MenuAction::NewFile(NewFileKind::Pptx)));
        items.push(Self::menu_def("新建应用组", MenuAction::NewGroup));
        self.show_menu_at(pos, items, MenuTarget::Blank, None, cx);
    }

    pub fn open_category_menu(&mut self, name: String, pos: (f32, f32), cx: &mut Context<Self>) {
        let mut items = Vec::new();
        items.push(Self::menu_def("编辑 / 重命名", MenuAction::EditCategory(name.clone())));
        {
            let mut up = Self::menu_def("上移", MenuAction::MoveCategory { name: name.clone(), dir: -1 });
            up.separator_before = true;
            items.push(up);
        }
        items.push(Self::menu_def("下移", MenuAction::MoveCategory { name: name.clone(), dir: 1 }));
        let mut del = Self::menu_def("删除分类", MenuAction::DeleteCategory(name.clone()));
        del.danger = true;
        del.separator_before = true;
        items.push(del);
        self.show_menu_at(pos, items, MenuTarget::Category(name), None, cx);
    }

    pub fn is_in_group_view(&self) -> bool {
        matches!(self.dialog.as_ref().map(|d| &d.kind), Some(DialogKind::GroupView { .. }))
    }

    pub fn group_view_gid(&self) -> Option<String> {
        match self.dialog.as_ref().map(|d| &d.kind) {
            Some(DialogKind::GroupView { gid, .. }) => Some(gid.clone()),
            _ => None,
        }
    }

    pub fn execute_menu_action(&mut self, action: MenuAction, cx: &mut Context<Self>) {
        let target = self.menu.as_ref().map(|m| m.target.clone()).unwrap_or(MenuTarget::Blank);
        let group_gid_ctx = self.menu.as_ref().and_then(|m| m.group_gid.clone());
        self.menu = None;
        match action {
            MenuAction::Close => {}
            MenuAction::Open => match &target {
                MenuTarget::Item(v) => self.open_item(*v, cx),
                MenuTarget::GroupViewItem(path) => {
                    let is_dir = Path::new(path).is_dir();
                    self.open_path_direct(path, is_dir, cx);
                }
                _ => {}
            },
            MenuAction::OpenLocation => {
                if let Some(p) = self.target_path(&target) {
                    win32::shell_show_in_explorer(&p);
                }
            }
            MenuAction::Copy => {
                let paths: Vec<String> = if let Some(p) = self.target_path(&target) {
                    if self.selected.contains(&p) {
                        let mut v: Vec<String> = Vec::new();
                        for &vi in &self.visible {
                            let ip = &self.items[vi].file_path;
                            if self.selected.contains(ip) {
                                v.push(ip.clone());
                            }
                        }
                        if v.is_empty() { vec![p] } else { v }
                    } else {
                        vec![p]
                    }
                } else {
                    Vec::new()
                };
                if !paths.is_empty() {
                    win32::set_clipboard_files(&paths);
                    self.clipboard_paths = paths;
                    crate::logging::info("file", format!("copy: {} 项", self.clipboard_paths.len()));
                }
            }
            MenuAction::Rename => {
                if let Some(p) = self.target_path(&target) {
                    let path = Path::new(&p);
                    let prefill = path
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();
                    self.open_rename_dialog(p, false, &prefill, cx);
                }
            }
            MenuAction::CustomIcon => {
                if let Some(p) = self.target_path(&target) {
                    if let Some(src) = rfd::FileDialog::new()
                        .add_filter("图片", &["png", "jpg", "jpeg", "bmp", "gif", "webp", "ico"])
                        .pick_file()
                    {
                        let src_s = src.to_string_lossy().to_string();
                        if let Some(out) = crate::icons::import_custom_icon(&src_s) {
                            config::set_icon(&p, Some(&out.to_string_lossy()));
                            self.reload_items();
                        }
                    }
                }
            }
            MenuAction::RestoreIcon => {
                if let Some(p) = self.target_path(&target) {
                    config::set_icon(&p, None);
                    self.reload_items();
                }
            }
            MenuAction::Star(flag) => {
                if let Some(p) = self.target_path(&target) {
                    self.set_starred(&p, flag, cx);
                }
            }
            MenuAction::AddToGroup(gid) => {
                if let Some(p) = self.target_path(&target) {
                    let paths: Vec<String> = if self.selected.contains(&p) && self.selected.len() > 1 {
                        self.selected.iter().cloned().collect()
                    } else {
                        vec![p]
                    };
                    self.add_paths_to_group(&gid, &paths);
                    self.reload_items();
                }
            }
            MenuAction::RemoveFromGroup { gid, path } => {
                self.remove_path_from_group(&gid, &path);
                if self.is_in_group_view() {
                    self.refresh_group_view();
                } else {
                    self.reload_items();
                }
            }
            MenuAction::OpenGroup(gid) => {
                let name = config::read_groups()
                    .get(&gid)
                    .and_then(|g| g.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("应用组")
                    .to_string();
                self.open_group_view(gid, name, cx);
            }
            MenuAction::RenameGroup(gid) => {
                let name = config::read_groups()
                    .get(&gid)
                    .and_then(|g| g.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                self.open_group_rename_dialog(gid, &name, cx);
            }
            MenuAction::DeleteGroup(gid) => {
                let name = config::read_groups()
                    .get(&gid)
                    .and_then(|g| g.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("应用组")
                    .to_string();
                self.dialog = Some(DialogState {
                    kind: DialogKind::ConfirmDeleteGroup { gid: gid.clone(), name },
                });
                self.dialog_error = None;
            }
            MenuAction::NewFile(kind) => {
                let dir = self.current_dir_for_ops();
                match files::create_new(&dir, kind) {
                    Ok(p) => {
                        crate::logging::info("file", format!("new: {}", p.display()));
                        self.reload_items();
                    }
                    Err(e) => {
                        crate::logging::error("file", format!("新建失败: {e}"));
                        self.dialog_error = Some(format!("新建失败: {e}"));
                    }
                }
            }
            MenuAction::NewGroup => {
                self.create_new_group(cx);
            }
            MenuAction::Paste => {
                self.do_paste();
            }
            MenuAction::DeleteFile { path, name } => {
                self.dialog = Some(DialogState {
                    kind: DialogKind::DeleteFile { path, name },
                });
                self.dialog_error = None;
            }
            MenuAction::EditCategory(name) => {
                self.open_edit_category_dialog(&name, cx);
            }
            MenuAction::DeleteCategory(name) => {
                self.dialog = Some(DialogState {
                    kind: DialogKind::ConfirmDeleteCategory { name },
                });
                self.dialog_error = None;
            }
            MenuAction::MoveCategory { name, dir } => {
                self.move_category(&name, dir);
            }
        }
        let _ = group_gid_ctx;
        cx.notify();
    }

    fn target_path(&self, target: &MenuTarget) -> Option<String> {
        match target {
            MenuTarget::Item(v) => self.item_at_visible(*v).map(|i| i.file_path.clone()),
            MenuTarget::GroupViewItem(p) => Some(p.clone()),
            _ => None,
        }
    }

    pub fn add_paths_to_group(&mut self, gid: &str, paths: &[String]) {
        let mut groups = config::read_groups();
        let mut changed = false;
        if let Some(arr) = groups
            .get_mut(gid)
            .and_then(|g| g.get_mut("files"))
            .and_then(|v| v.as_array_mut())
        {
            for p in paths {
                if arr
                    .iter()
                    .any(|f| f.get("filePath").and_then(|v| v.as_str()) == Some(p.as_str()))
                {
                    continue;
                }
                let item = files::item_for_path(p);
                arr.push(Self::item_json(&item));
                changed = true;
            }
        }
        if changed {
            config::write_groups(&groups);
        }
    }

    pub fn remove_path_from_group(&mut self, gid: &str, path: &str) {
        let mut groups = config::read_groups();
        let mut changed = false;
        if let Some(arr) = groups
            .get_mut(gid)
            .and_then(|g| g.get_mut("files"))
            .and_then(|v| v.as_array_mut())
        {
            let before = arr.len();
            arr.retain(|f| f.get("filePath").and_then(|v| v.as_str()) != Some(path));
            changed = arr.len() != before;
        }
        if changed {
            config::write_groups(&groups);
        }
    }

    pub fn create_new_group(&mut self, cx: &mut Context<Self>) {
        let mut groups = config::read_groups();
        let existing: Vec<String> = groups
            .as_object()
            .map(|m| {
                m.values()
                    .filter_map(|g| g.get("name").and_then(|v| v.as_str()).map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let mut name = "新建组".to_string();
        if existing.iter().any(|n| n == &name) {
            for i in 1..999 {
                let cand = format!("新建组-{}", i);
                if !existing.iter().any(|n| n == &cand) {
                    name = cand;
                    break;
                }
            }
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let mut gid = format!("g{}", now);
        let mut i = 0;
        while groups.get(&gid).is_some() {
            i += 1;
            gid = format!("g{}_{}", now, i);
        }
        if let Some(o) = groups.as_object_mut() {
            o.insert(gid.clone(), json!({"name": name, "files": []}));
        }
        config::write_groups(&groups);
        config::add_file_to_class(&self.current_class, &format!("__group__:{}", gid), &name);
        self.load_categories();
        self.reload_items();
        self.open_group_rename_dialog(gid, &name, cx);
    }

    pub fn do_paste(&mut self) {
        let target = self.current_dir_for_ops();
        let sources = if !self.clipboard_paths.is_empty() {
            self.clipboard_paths.clone()
        } else {
            win32::get_clipboard_files()
        };
        let mut n = 0;
        for src in sources {
            if files::copy_into(&src, &target).is_some() {
                n += 1;
            }
        }
        if n > 0 {
            crate::logging::info("file", format!("paste: {} 项 -> {}", n, target.display()));
            self.reload_items();
        }
    }

    pub fn move_category(&mut self, name: &str, dir: i32) {
        let mut names: Vec<String> = self.categories.iter().map(|(n, _)| n.clone()).collect();
        let Some(idx) = names.iter().position(|n| n == name) else { return };
        let new_idx = idx as i32 + dir;
        if new_idx < 0 || new_idx >= names.len() as i32 {
            return;
        }
        names.swap(idx, new_idx as usize);
        config::update("class_order", json!(names));
        self.refresh_cfg_only();
        self.load_categories();
    }

    // ===== 对话框开启 =====

    fn open_rename_dialog(&mut self, path: String, is_group: bool, prefill: &str, cx: &mut Context<Self>) {
        self.dialog = Some(DialogState {
            kind: DialogKind::Rename { path, is_group },
        });
        self.dialog_error = None;
        self.dialog_input.update(cx, |i, cx| i.set_text_silent(prefill, cx));
        self.needs_focus_dialog = true;
        self.menu = None;
        cx.notify();
    }

    pub fn open_group_rename_dialog(&mut self, gid: String, prefill: &str, cx: &mut Context<Self>) {
        self.dialog = Some(DialogState {
            kind: DialogKind::GroupRename { gid },
        });
        self.dialog_error = None;
        self.dialog_input.update(cx, |i, cx| i.set_text_silent(prefill, cx));
        self.needs_focus_dialog = true;
        self.menu = None;
        cx.notify();
    }

    pub fn open_new_category_dialog(&mut self, cx: &mut Context<Self>) {
        let selected = self.selected.clone();
        self.dialog = Some(DialogState {
            kind: DialogKind::NewCategory { selected, scroll: 0.0 },
        });
        self.dialog_error = None;
        self.dialog_input.update(cx, |i, cx| i.set_text_silent("", cx));
        self.needs_focus_dialog = true;
        self.menu = None;
        cx.notify();
    }

    pub fn open_edit_category_dialog(&mut self, name: &str, cx: &mut Context<Self>) {
        let selected = self.class_member_paths(name);
        self.dialog = Some(DialogState {
            kind: DialogKind::EditCategory {
                original: name.to_string(),
                selected,
                scroll: 0.0,
            },
        });
        self.dialog_error = None;
        self.dialog_input.update(cx, |i, cx| i.set_text_silent(name, cx));
        self.needs_focus_dialog = true;
        self.menu = None;
        cx.notify();
    }

    pub fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.settings_open = true;
        self.settings_scroll = 0.0;
        self.menu = None;
        self.dialog = None;
        self.needs_hotkey_prefill = true;
        cx.notify();
    }

    pub fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = None;
        self.dialog_error = None;
        self.needs_focus_dialog = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    // ===== 对话框确认 =====

    pub fn confirm_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dlg) = self.dialog.clone() else { return };
        match dlg.kind {
            DialogKind::Rename { path, is_group } => {
                let new_name = self.dialog_input.read(cx).text();
                if is_group {
                    // 兼容处理：按组重命名
                    return;
                }
                let old = PathBuf::from(&path);
                match files::rename_path(&old, &new_name) {
                    Ok(new_path) => {
                        self.replace_path_in_data(&path, &new_path, &new_name);
                        self.dialog = None;
                        self.dialog_error = None;
                        self.reload_items();
                        window.focus(&self.focus_handle, cx);
                        cx.notify();
                    }
                    Err(e) => {
                        self.dialog_error = Some(e);
                        cx.notify();
                    }
                }
            }
            DialogKind::GroupRename { gid } => {
                let new_name = self.dialog_input.read(cx).text().trim().to_string();
                if new_name.is_empty() {
                    self.dialog_error = Some("组名不能为空".into());
                    cx.notify();
                    return;
                }
                let mut groups = config::read_groups();
                if let Some(g) = groups.get_mut(&gid).and_then(|g| g.as_object_mut()) {
                    g.insert("name".into(), json!(new_name));
                }
                config::write_groups(&groups);
                config::rename_in_classes(&format!("__group__:{}", gid), &new_name);
                self.dialog = None;
                self.dialog_error = None;
                self.reload_items();
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            DialogKind::NewCategory { selected, .. } => {
                let name = self.dialog_input.read(cx).text().trim().to_string();
                if name.is_empty() || name == "全部" || name == "all" {
                    self.dialog_error = Some("分类名不能为空，且不能叫「全部」".into());
                    cx.notify();
                    return;
                }
                let dir = config::default_dir_key();
                let mut classes = config::read_classes();
                let exists = classes
                    .get(&dir)
                    .and_then(|d| d.get(&name))
                    .is_some();
                if exists {
                    self.dialog_error = Some("同名分类已存在".into());
                    cx.notify();
                    return;
                }
                let files_json = self.build_selected_json(&selected);
                if let Some(obj) = classes.as_object_mut() {
                    let d = obj.entry(dir).or_insert_with(|| json!({}));
                    if let Some(dm) = d.as_object_mut() {
                        dm.insert(name.clone(), files_json);
                    }
                }
                config::write_classes(&classes);
                let mut order = self.cfg.class_order.clone();
                if !order.contains(&name) {
                    order.push(name.clone());
                }
                config::update("class_order", json!(order));
                self.refresh_cfg_only();
                self.load_categories();
                self.dialog = None;
                self.dialog_error = None;
                self.reload_items();
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            DialogKind::EditCategory { original, selected, .. } => {
                let new_name = self.dialog_input.read(cx).text().trim().to_string();
                if new_name.is_empty() || new_name == "全部" || new_name == "all" {
                    self.dialog_error = Some("分类名不能为空，且不能叫「全部」".into());
                    cx.notify();
                    return;
                }
                let dir = config::default_dir_key();
                let mut classes = config::read_classes();
                let conflict = new_name != original
                    && classes
                        .get(&dir)
                        .and_then(|d| d.get(&new_name))
                        .is_some();
                if conflict {
                    self.dialog_error = Some("同名分类已存在".into());
                    cx.notify();
                    return;
                }
                let files_json = self.build_selected_json(&selected);
                if let Some(obj) = classes.as_object_mut() {
                    let d = obj.entry(dir).or_insert_with(|| json!({}));
                    if let Some(dm) = d.as_object_mut() {
                        if new_name != original {
                            dm.remove(&original);
                        }
                        dm.insert(new_name.clone(), files_json);
                    }
                }
                config::write_classes(&classes);
                let mut order = self.cfg.class_order.clone();
                if original != new_name {
                    if let Some(pos) = order.iter().position(|x| x == &original) {
                        order[pos] = new_name.clone();
                    } else if !order.contains(&new_name) {
                        order.push(new_name.clone());
                    }
                }
                config::update("class_order", json!(order));
                if self.current_class == original {
                    self.current_class = new_name.clone();
                }
                self.refresh_cfg_only();
                self.load_categories();
                self.dialog = None;
                self.dialog_error = None;
                self.reload_items();
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            DialogKind::ConfirmDeleteGroup { gid, .. } => {
                let mut groups = config::read_groups();
                if let Some(o) = groups.as_object_mut() {
                    o.remove(&gid);
                }
                config::write_groups(&groups);
                let gp = format!("__group__:{}", gid);
                config::remove_file_from_classes(&gp);
                config::remove_path_from_orders(&gp);
                self.dialog = None;
                self.reload_items();
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            DialogKind::ConfirmDeleteCategory { name } => {
                let dir = config::default_dir_key();
                let mut classes = config::read_classes();
                if let Some(dm) = classes.get_mut(&dir).and_then(|v| v.as_object_mut()) {
                    dm.remove(&name);
                }
                config::write_classes(&classes);
                let mut order = self.cfg.class_order.clone();
                order.retain(|x| x != &name);
                config::update("class_order", json!(order));
                if self.current_class == name {
                    self.current_class = "全部".into();
                }
                self.refresh_cfg_only();
                self.load_categories();
                self.dialog = None;
                self.reload_items();
                window.focus(&self.focus_handle, cx);
                cx.notify();
            }
            DialogKind::DeleteFile { .. } | DialogKind::GroupView { .. } | DialogKind::About => {}
        }
    }

    pub fn confirm_delete_file(&mut self, recycle: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dlg) = self.dialog.clone() else { return };
        let DialogKind::DeleteFile { path, .. } = dlg.kind else { return };
        let ok = if recycle {
            win32::move_to_recycle_bin(&path)
        } else {
            files::remove_permanently(Path::new(&path)).is_ok()
        };
        if ok {
            let dir = config::default_dir_key();
            let mut classes = config::read_classes();
            let mut dirty = false;
            if let Some(obj) = classes.as_object_mut() {
                for (_, map) in obj.iter_mut() {
                    if let Some(dm) = map.as_object_mut() {
                        for (_, list) in dm.iter_mut() {
                            if let Some(arr) = list.as_array_mut() {
                                let before = arr.len();
                                arr.retain(|x| x.get("filePath").and_then(|v| v.as_str()) != Some(path.as_str()));
                                if arr.len() != before {
                                    dirty = true;
                                }
                            }
                        }
                    }
                }
            }
            let _ = dir;
            if dirty {
                config::write_classes(&classes);
            }
            config::remove_path_from_orders(&path);
            self.dialog = None;
            self.reload_items();
            window.focus(&self.focus_handle, cx);
            crate::logging::info("file", format!("delete: {} (recycle={recycle})", path));
            cx.notify();
        } else {
            self.dialog_error = Some(if recycle {
                "移到回收站失败".into()
            } else {
                "删除失败".into()
            });
            cx.notify();
        }
    }

    fn build_selected_json(&self, selected: &HashSet<String>) -> Value {
        let mut arr = Vec::new();
        // 保持当前列表顺序
        for item in &self.items {
            if selected.contains(&item.file_path) {
                arr.push(Self::item_json(item));
            }
        }
        // 当前目录里没找到但本来就在分类里的（保留原条目）
        let present: HashSet<String> = self.items.iter().map(|i| i.file_path.clone()).collect();
        for p in selected {
            if !present.contains(p) {
                if let Ok(item) = std::fs::metadata(p) {
                    let _ = item;
                }
                arr.push(json!({"filePath": p, "fileName": Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), "fileType": ""}));
            }
        }
        Value::Array(arr)
    }

    fn replace_path_in_data(&mut self, old: &str, new: &str, new_name: &str) {
        // 1. 分类里的引用
        let dir = config::default_dir_key();
        let mut classes = config::read_classes();
        let mut dirty = false;
        if let Some(obj) = classes.as_object_mut() {
            for (_, map) in obj.iter_mut() {
                if let Some(dm) = map.as_object_mut() {
                    for (_, list) in dm.iter_mut() {
                        if let Some(arr) = list.as_array_mut() {
                            for item in arr.iter_mut() {
                                if item.get("filePath").and_then(|v| v.as_str()) == Some(old) {
                                    if let Some(o) = item.as_object_mut() {
                                        o.insert("filePath".into(), json!(new));
                                        if !new_name.is_empty() {
                                            o.insert("fileName".into(), json!(new_name));
                                        }
                                        dirty = true;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let _ = dir;
        if dirty {
            config::write_classes(&classes);
        }
        // 2. 排序表里的引用
        config::mutate(|cfg| {
            let mut changed = false;
            for arr in cfg.dir_order.values_mut() {
                for v in arr.iter_mut() {
                    if crate::order::item_path(v) == Some(old) {
                        *v = Value::String(new.to_string());
                        changed = true;
                    }
                }
            }
            changed
        });
    }

    // ===== 拖拽 / 排序 =====

    /// 当前显示顺序（返回 self.visible 下标列表）；拖动时把被拖条目移到 insert_at。
    pub fn display_order(&self) -> Vec<usize> {
        let n = self.visible.len();
        let base: Vec<usize> = (0..n).collect();
        let Some(press) = &self.press else { return base };
        if !press.dragging || press.insert_at.is_none() {
            return base;
        }
        if press.dragged_paths.is_empty() {
            return base;
        }
        let dragged_set: HashSet<&str> = press.dragged_paths.iter().map(|s| s.as_str()).collect();
        let mut dragged: Vec<usize> = Vec::new();
        let mut rest: Vec<usize> = Vec::new();
        for &v in &base {
            let p = self.visible.get(v).and_then(|i| self.items.get(*i)).map(|i| i.file_path.as_str());
            if p.map(|p| dragged_set.contains(p)).unwrap_or(false) {
                dragged.push(v);
            } else {
                rest.push(v);
            }
        }
        let at = press.insert_at.unwrap_or(rest.len()).min(rest.len());
        rest.splice(at..at, dragged);
        rest
    }

    /// 提交拖拽结果：按 preview 顺序重排 items 并保存 dir_order。
    pub fn commit_drop(&mut self, cx: &mut Context<Self>) {
        let order = self.display_order();
        let n = self.visible.len();
        if order.len() != n || order.iter().enumerate().all(|(i, &v)| i == v) {
            return;
        }
        let old_items = self.items.clone();
        let old_rects: Vec<(String, (f32, f32))> = {
            let layout = self.compute_layout(self.view_w, self.view_h);
            let mut v = Vec::new();
            for (pos, &vis_idx) in order.iter().enumerate() {
                if let Some(item) = old_items.get(self.visible[vis_idx]) {
                    if let Some(r) = layout.item_slot(pos) {
                        v.push((item.file_path.clone(), (r.x, r.y)));
                    }
                }
            }
            v
        };
        // 新可见顺序：按 order 排列的旧 item 下标
        let new_visible_items: Vec<usize> = order.iter().map(|&v| self.visible[v]).collect();
        let mut new_items = old_items.clone();
        let mut slots: Vec<usize> = self.visible.clone();
        slots.sort_unstable();
        for (slot, old_idx) in slots.iter().copied().zip(new_visible_items.iter().copied()) {
            new_items[slot] = old_items[old_idx].clone();
        }
        self.items = new_items;
        self.visible = slots;
        let all_paths: Vec<String> = self.items.iter().map(|i| i.file_path.clone()).collect();
        files::save_order(&self.current_order_key(), all_paths);
        // FLIP 动画：按路径记录旧矩形 -> 新位置偏移
        let new_layout = self.compute_layout(self.view_w, self.view_h);
        for (pos, &vis_idx) in order.iter().enumerate() {
            if let Some(item) = self.items.get(self.visible[pos]).cloned() {
                let _ = vis_idx;
                if let Some(old) = old_rects.iter().find(|(p, _)| p == &item.file_path) {
                    if let Some(new_r) = new_layout.item_slot(pos) {
                        let dx = old.1 .0 - new_r.x;
                        let dy = old.1 .1 - new_r.y;
                        if dx.abs() > 0.5 || dy.abs() > 0.5 {
                            self.anims.insert(
                                item.file_path.clone(),
                                FlipAnim { dx, dy, start: Instant::now(), dur_ms: 280 },
                            );
                        }
                    }
                }
            }
        }
        cx.notify();
    }

    pub fn tick_drag_autoscroll(&mut self, cx: &mut Context<Self>, dirty: &mut bool) {
        let point = if let Some(p) = &self.press {
            if p.dragging {
                Some(p.last)
            } else {
                None
            }
        } else if let Some(m) = &self.marquee {
            Some(m.current)
        } else {
            None
        };
        let Some((px, py)) = point else { return };
        let layout = self.compute_layout(self.view_w, self.view_h);
        if layout.max_scroll <= 0.0 {
            return;
        }
        if px < layout.content.x || px > layout.content.right() {
            return;
        }
        let mut delta = 0.0;
        let top = layout.content.y;
        let bottom = layout.content.bottom();
        if py < top + 36.0 {
            delta = -((top + 36.0 - py) / 36.0).clamp(0.2, 1.0) * 18.0;
        } else if py > bottom - 36.0 {
            delta = ((py - (bottom - 36.0)) / 36.0).clamp(0.2, 1.0) * 18.0;
        }
        if delta != 0.0 {
            let new_scroll = (self.scroll_y + delta).clamp(0.0, layout.max_scroll);
            if (new_scroll - self.scroll_y).abs() > 0.1 {
                self.scroll_y = new_scroll;
                *dirty = true;
                cx.notify();
            }
        }
    }

    pub fn update_scroll_clamp(&mut self) {
        let layout = self.compute_layout(self.view_w, self.view_h);
        self.scroll_y = self.scroll_y.clamp(0.0, layout.max_scroll);
    }

    // ===== 设置项 =====

    pub fn apply_settings_action(&mut self, action: SettingsAction, cx: &mut Context<Self>) {
        match action {
            SettingsAction::Close => {
                self.apply_settings_hotkey(cx);
                self.settings_open = false;
                self.settings_scroll = 0.0;
                self.needs_focus_root = true;
            }
            SettingsAction::SetTheme(t) => {
                config::update("theme", json!(t));
                self.refresh_cfg_only();
            }
            SettingsAction::SetView(v) => {
                config::update("view", json!(v));
                self.refresh_cfg_only();
            }
            SettingsAction::Scale(d) => {
                let new = (self.cfg.scale + d).clamp(50.0, 120.0);
                config::update("scale", json!(new));
                self.cfg.scale = new;
                self.update_scroll_clamp();
            }
            SettingsAction::SetPos(p) => {
                config::update("outPos", json!(p));
                self.cfg.out_pos = p;
                self.reapply_window_rect();
            }
            SettingsAction::SetTrigger(t) => {
                config::update("cf_type", json!(t));
                self.cfg.cf_type = t;
                self.needs_hotkey_prefill = true;
                crate::hotkey::apply(&self.cfg.cf_type, &self.cfg.cf_hotkey);
            }
            SettingsAction::SetOutType(v) => {
                config::update("out_cf_type", json!(v));
                self.cfg.out_cf_type = v;
            }
            SettingsAction::SetCornerSize(s) => {
                config::update("corner_size", json!(s));
                self.cfg.corner_size = s;
            }
            SettingsAction::ToggleHidden => {
                let v = !self.cfg.show_hidden_file;
                config::update("show_hidden_file", json!(v));
                self.refresh_cfg_only();
                self.reload_items();
            }
            SettingsAction::ToggleSysApps => {
                let v = !self.cfg.show_sys_app;
                config::update("show_sysApp", json!(v));
                self.refresh_cfg_only();
                self.reload_items();
            }
            SettingsAction::ToggleFdr => {
                let v = !self.cfg.fdr;
                config::update("fdr", json!(v));
                self.cfg.fdr = v;
            }
            SettingsAction::ToggleAutoStart => {
                let v = !self.cfg.auto_start;
                config::update("auto_start", json!(v));
                let ok = win32::set_autostart(v);
                crate::logging::info("autostart", format!("set {} ok={}", v, ok));
                self.cfg.auto_start = v;
            }
            SettingsAction::ToggleFullscreen => {
                let v = !self.cfg.full_screen;
                config::update("full_screen", json!(v));
                self.cfg.full_screen = v;
                self.reapply_window_rect();
            }
            SettingsAction::ToggleBlur => {
                let v = !self.cfg.blur_bg;
                config::update("blur_bg", json!(v));
                self.cfg.blur_bg = v;
            }
            SettingsAction::ClearCache => {
                crate::icons::clear_cache();
                crate::preview::clear_cache();
                self.reload_items();
            }
            SettingsAction::ApplyHotkey => {
                self.apply_settings_hotkey(cx);
            }
        }
        cx.notify();
    }

    pub fn apply_settings_hotkey(&mut self, cx: &mut Context<Self>) {
        let text = self.hotkey_input.read(cx).text();
        if self.cfg.cf_hotkey != text {
            config::update("cf_hotkey", json!(text.clone()));
            self.cfg.cf_hotkey = text.clone();
            crate::hotkey::apply(&self.cfg.cf_type, &text);
        }
    }

    pub fn reapply_window_rect(&mut self) {
        if !self.visible_window {
            return;
        }
        if let Some(hwnd) = self.hwnd() {
            let (x, y, w, h) = target_rect(&self.cfg);
            win32::set_window_rect(hwnd, x, y, w as i32, h as i32);
        }
    }

    pub fn selected_paths_ordered(&self) -> Vec<String> {
        let mut out = Vec::new();
        for &vi in &self.visible {
            let i = self.items[vi].file_path.clone();
            if self.selected.contains(&i) {
                out.push(i);
            }
        }
        out
    }
}
