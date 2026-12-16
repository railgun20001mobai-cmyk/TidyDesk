//! 内嵌静态资源：文件类型图标（file_icos）、界面图标（imgs）与空表格模板。

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

pub struct Assets;

macro_rules! asset {
    ($name:literal) => {
        ($name, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/", $name)))
    };
}

const ASSETS: &[(&str, &[u8])] = &[
    asset!("file_icos/bat.png"),
    asset!("file_icos/cdn.png"),
    asset!("file_icos/css.png"),
    asset!("file_icos/dir.png"),
    asset!("file_icos/doc.png"),
    asset!("file_icos/docx.png"),
    asset!("file_icos/exe.png"),
    asset!("file_icos/htm.png"),
    asset!("file_icos/html.png"),
    asset!("file_icos/image.png"),
    asset!("file_icos/js.png"),
    asset!("file_icos/JSON.png"),
    asset!("file_icos/kzmb.png"),
    asset!("file_icos/lnk.png"),
    asset!("file_icos/m4a.png"),
    asset!("file_icos/mkv.png"),
    asset!("file_icos/mp3.png"),
    asset!("file_icos/mp4.png"),
    asset!("file_icos/pdf.png"),
    asset!("file_icos/pptx.png"),
    asset!("file_icos/rbs.png"),
    asset!("file_icos/rbs_f.png"),
    asset!("file_icos/script.png"),
    asset!("file_icos/txt.png"),
    asset!("file_icos/unkonw.png"),
    asset!("file_icos/wav.png"),
    asset!("file_icos/xls.png"),
    asset!("file_icos/xlsx.png"),
    asset!("file_icos/zip.png"),
    asset!("imgs/cl-active.png"),
    asset!("imgs/cl.png"),
    asset!("imgs/cl_w.png"),
    asset!("imgs/star-outline.svg"),
    asset!("imgs/star-filled.svg"),
    asset!("imgs/group.png"),
    asset!("theme_previews/light.png"),
    asset!("theme_previews/dark.png"),
    asset!("theme_previews/3z.png"),
    asset!("theme_previews/custom.png"),
    asset!("ed_logo.png"),
    asset!("icon.png"),
    asset!("zzz_bg.png"),
    asset!("fonts/fa-solid-900.ttf"),
];

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == "empty.xlsx" {
            return Ok(Some(Cow::Borrowed(include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/assets/empty.xlsx"
            )))));
        }
        Ok(ASSETS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}
