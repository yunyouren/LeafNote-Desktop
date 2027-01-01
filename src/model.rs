//! Persistent note data and the per-window runtime view.
//!
//! The Win32 entry point still owns application orchestration, while these
//! types live here so persistence, workspace, input and theme code share one
//! explicit model boundary.

use super::*;

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Note {
    #[serde(default, skip_serializing_if = "files::Tabs::empty")]
    pub(crate) files: files::Tabs,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) group: String,
    #[serde(default, skip_serializing_if = "workspace::GroupMeta::is_default")]
    pub(crate) group_meta: workspace::GroupMeta,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) in_workspace: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) pages: Vec<panels::Page>,
    #[serde(default)]
    pub(crate) active: usize,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) text: String,
    pub(crate) top: bool,
    pub(crate) fold: bool,
    pub(crate) color: usize,
    pub(crate) alpha: u8,
    pub(crate) font: i32,
    #[serde(default)]
    pub(crate) style: Option<Style>,
    #[serde(default)]
    pub(crate) todo: bool,
    #[serde(default)]
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) markdown: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) smooth_edit: bool,
}

pub(crate) struct View {
    pub(crate) reader: files::Reader,
    pub(crate) dpi: i32,
    pub(crate) folded_size: Option<(i32, i32)>,
    pub(crate) panels: panels::State,
    pub(crate) title_edit: HWND,
    pub(crate) title_font: HFONT,
    pub(crate) title_auto: bool,
    pub(crate) studio: Option<std::process::Child>,
    pub(crate) targets: Vec<input::Target>,
    pub(crate) hits: Vec<(RECT, usize)>,
    pub(crate) hw: HWND,
    pub(crate) edit: HWND,
    pub(crate) brush: HBRUSH,
    pub(crate) font: HFONT,
    pub(crate) n: Note,
    pub(crate) editing: bool,
    pub(crate) input_frame: HWND,
    pub(crate) hover: bool,
    pub(crate) hot_tool: Option<i32>,
    pub(crate) pressed_tool: Option<i32>,
    pub(crate) preview: Option<Style>,
    pub(crate) markdown_preview: Option<usize>,
    pub(crate) scroll: usize,
    pub(crate) soft_start: usize,
    pub(crate) failed: bool,
    pub(crate) cache: Option<Shared>,
    pub(crate) hidden: bool,
    pub(crate) resizing: bool,
    pub(crate) drag: display::Drag,
    pub(crate) source: Option<ResizeImage>,
}
