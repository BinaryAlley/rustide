//! The [`PackagesDocument`] type.

use std::path::{Path, PathBuf};

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Task, Window,
    div,
};
use rustide_user_interface::{ActiveTheme, DocumentView, to_color, to_pixels};
use serde_json::{Value, json};

use crate::{packages_commands::PACKAGES_ICON, packages_window::PackagesWindow};

/// What the tab shows until the window is drawn (AGENTS.md rule 30).
const NOT_DRAWN: &str = "This window is not drawn yet. Its lists and commands work through automation.";

/// The document of a NuGet window in the tabs of the editor (NUGET-002). What it shows belongs to its [`PackagesWindow`].
pub(crate) struct PackagesDocument {
    /// The identifier under which the document well keeps its tab.
    path: PathBuf,
    /// What the tab says.
    title: SharedString,
    /// The keyboard focus of the document.
    focus: FocusHandle,
}

impl PackagesDocument {
    /// Creates the document that shows `window`.
    pub(crate) fn new(window: &Entity<PackagesWindow>, context: &mut Context<'_, Self>) -> Self {
        let shown = window.read(context);
        let (path, title) = (shown.path().to_path_buf(), format!("NuGet: {}", shown.project_name()).into());
        Self { path, title, focus: context.focus_handle() }
    }
}

impl DocumentView for PackagesDocument {
    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn tooltip(&self) -> SharedString {
        self.title.clone()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn icon_name(&self) -> &'static str {
        PACKAGES_ICON
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        json!({ "kind": "packages", "isDrawn": false })
    }
}

impl Focusable for PackagesDocument {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PackagesDocument {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        div()
            .id("packages")
            .debug_selector(|| "packages".to_owned())
            .track_focus(&self.focus)
            .size_full()
            .p(to_pixels(theme.metrics.list_cell_inset))
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.not_implemented_text))
            .child(NOT_DRAWN)
    }
}
