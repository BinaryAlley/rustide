//! The [`ProfilerDocument`] type.

use std::path::{Path, PathBuf};

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription,
    Task, Window, div,
};
use rustide_user_interface::{ActiveTheme, DocumentView, to_color, to_pixels};
use serde_json::{Value, json};

use crate::memory_analysis::{MemoryAnalysis, NO_SESSION};

/// What the tab says.
const TITLE: &str = "Memory Profiler";

/// The document of the Memory Profiler in the tabs of the editor (MEMPROF-002). What it shows belongs to its [`MemoryAnalysis`].
pub(crate) struct ProfilerDocument {
    /// The identifier under which the document well keeps its tab.
    path: PathBuf,
    /// The focus handle of the view.
    focus_handle: FocusHandle,
    /// The subscription that draws the document again when the analysis changes.
    _observation: Subscription,
}

impl ProfilerDocument {
    /// Creates the document that shows `analysis`.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, context: &mut Context<'_, Self>) -> Self {
        let observation = context.observe(analysis, |_, _, observer_context| observer_context.notify());
        let path = analysis.read(context).path().to_path_buf();
        Self { path, focus_handle: context.focus_handle(), _observation: observation }
    }
}

impl Focusable for ProfilerDocument {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl DocumentView for ProfilerDocument {
    fn title(&self) -> SharedString {
        TITLE.into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        json!({ "kind": "memory-profiler" })
    }
}

impl Render for ProfilerDocument {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);

        div()
            .id("memory-profiler")
            .debug_selector(|| "memory-profiler".to_owned())
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .p(to_pixels(theme.metrics.list_cell_inset))
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .child(div().debug_selector(|| "memory-profiler-message".to_owned()).child(NO_SESSION))
    }
}
