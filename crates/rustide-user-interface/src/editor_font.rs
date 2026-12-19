//! The editor's font: the theme's family when it is installed, or the best fallback.

use gpui::{App, Font, Global, Pixels, SharedString, Window, font};
use rustide_theme::ThemeFonts;

/// The editor font family chosen among the installed fonts, worked out once per application.
#[derive(Debug, Clone)]
struct EditorFontFamily(SharedString);

impl Global for EditorFontFamily {}

/// Returns the editor's font, choosing its family among the fonts installed on first use. Whatever shows text as the editor does uses it.
pub fn editor_font(fonts: &ThemeFonts, window: &Window, app: &mut App) -> Font {
    if let Some(chosen) = app.try_global::<EditorFontFamily>() {
        return font(chosen.0.clone());
    }
    let installed = window.text_system().all_font_names();
    let family = SharedString::from(choose_family(fonts.editor_family, fonts.editor_fallback_families, &installed));
    app.set_global(EditorFontFamily(family.clone()));
    font(family)
}

/// Returns how wide a character of `font`, whose characters all have the same width, is at the size `size`.
pub fn character_width(font: &Font, size: Pixels, window: &Window) -> f32 {
    let text_system = window.text_system();
    text_system.advance(text_system.resolve_font(font), size, 'm').map_or_else(|_| f32::from(size) * 0.6, |advance| f32::from(advance.width))
}

/// Returns the family to draw the editor with: `preferred` when it is installed, else the first installed of
/// `fallbacks`, else an installed family whose name says it is monospaced, else `preferred`.
pub(crate) fn choose_family(preferred: &str, fallbacks: &[&str], installed: &[String]) -> String {
    let is_installed = |family: &str| installed.iter().any(|name| name.eq_ignore_ascii_case(family));
    if is_installed(preferred) {
        return preferred.to_owned();
    }
    if let Some(fallback) = fallbacks.iter().find(|fallback| is_installed(fallback)) {
        return (*fallback).to_owned();
    }
    installed.iter().find(|name| name.contains("Mono")).cloned().unwrap_or_else(|| preferred.to_owned())
}

#[cfg(test)]
#[path = "../tests/unit/editor_font.rs"]
mod tests;
