//! Icons.

use gpui::{App, Img, InteractiveElement as _, SharedString, Styled, Window, img};
use rustide_theme::LogicalPixels;
use rustide_workspace::{FileKind, ProjectKind, Severity};

use crate::{ActiveTheme, to_pixels};

/// The pixel sizes icons are exported at, smallest first. Sizes 8, 10 and 12 serve icons drawn at half of 16 logical pixels, such as the status glyphs of
/// tree rows, at the 100%, 125% and 150% display scales.
const EXPORTED_SIZES: [u16; 8] = [8, 10, 12, 16, 20, 24, 32, 48];

/// The size icons are drawn at, in logical pixels.
const ICON_SIZE: f32 = 16.0;

/// The pixel sizes the pictures of the kinds of projects are exported at, smallest first.
const EXPORTED_PICTURE_SIZES: [u16; 5] = [28, 35, 42, 56, 84];

/// Returns the asset path of the icon `name` drawn for a display whose scale factor is `scale_factor`: the smallest
/// exported size that is at least as large as the icon in physical pixels, or the largest one.
pub fn icon_asset_path(name: &str, scale_factor: f32) -> String {
    let wanted = ICON_SIZE * scale_factor;
    let size = EXPORTED_SIZES.iter().copied().find(|size| f32::from(*size) >= wanted).unwrap_or(48);
    format!("icons/{size}/{name}.png")
}

/// Returns the icon `name`, 16 logical pixels square, at the resolution of `window`'s display. Tests find where it is drawn as `icon-` and its name.
pub fn icon(name: &str, window: &Window) -> Img {
    icon_of_size(name, LogicalPixels::new(ICON_SIZE), window)
}

/// Returns the icon `name` as [`icon`] does, but with sides of `size`, for what is zoomed.
pub fn icon_of_size(name: &str, size: LogicalPixels, window: &Window) -> Img {
    let path = icon_asset_path(name, window.scale_factor() * size.get() / ICON_SIZE);
    img(SharedString::from(path)).debug_selector(|| format!("icon-{name}")).size(to_pixels(size)).flex_none()
}

/// Returns the asset path of the picture `name` of a kind of project that is `size` physical pixels wide: that of the smallest exported size that is at least
/// as large, or of the largest one.
fn project_kind_picture_path(name: &str, size: f32) -> String {
    let exported = EXPORTED_PICTURE_SIZES.iter().copied().find(|known| f32::from(*known) >= size).unwrap_or(84);
    format!("icons/project-kinds/{exported}/{name}.png")
}

/// Returns the picture `name` of a kind of project, or the mark of a language that is laid over one, at the size of such pictures and at the resolution of
/// `window`'s display (NEWPROJ-070). Tests find where it is drawn as `project-kind-` and its name.
pub fn project_kind_picture(name: &str, window: &Window, app: &App) -> Img {
    let size = ActiveTheme::of(app).metrics.project_kind_picture_size;
    let path = project_kind_picture_path(name, window.scale_factor() * size.get());
    img(SharedString::from(path)).debug_selector(|| format!("project-kind-{name}")).size(to_pixels(size)).flex_none()
}

/// Returns the name of the icon a file of `kind` shows, in lists of files such as the tab list (DOCWELL-030).
pub const fn file_icon(kind: FileKind) -> &'static str {
    match kind {
        FileKind::CSharp => "csharp-file",
        FileKind::Json => "json-file",
        FileKind::Yaml => "yaml-file",
        FileKind::Image => "image-file",
        FileKind::Markdown => "markdown-file",
        FileKind::Http => "http-file",
        FileKind::Xml | FileKind::Razor | FileKind::Web | FileKind::Other => "file",
    }
}

/// Returns the name of the icon a project of `kind` shows, in lists such as the navigation bar's project list (DOCWELL-042).
pub const fn project_icon(kind: ProjectKind) -> &'static str {
    match kind {
        ProjectKind::CSharp => "csharp-project",
        ProjectKind::Web => "web-project",
        ProjectKind::Test => "test-project",
        ProjectKind::Container => "container-project",
        ProjectKind::Other => "project-reference",
    }
}

/// The name of the icon of a project that failed to load, whatever its kind (SETREE-042).
pub const FAILED_PROJECT_ICON: &str = "failed-project";

/// The name of the icon of a project that the user has unloaded (SETREE-042).
pub const UNLOADED_PROJECT_ICON: &str = "unloaded-project";

/// Returns the name of the glyph of an error, a warning or a message, wherever one is listed (THEMEDARK-216).
pub const fn severity_icon(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Message => "message",
    }
}

#[cfg(test)]
#[path = "../tests/unit/icon.rs"]
mod tests;
