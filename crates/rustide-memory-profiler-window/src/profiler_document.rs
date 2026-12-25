//! The [`ProfilerDocument`] type.

use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Task, Window, div,
};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, DocumentView, ToolbarButton, ToolbarItem, command_tooltip, to_color, to_pixels, tool_window_toolbar};
use serde_json::{Value, json};

use crate::{
    memory_analysis::{MemoryAnalysis, NO_SESSION},
    profiled_session::{ProfiledSession, SessionConnection},
    profiler_commands::DETACH,
    program_list::{NOT_LISTED, ProgramList},
    table_view::TableView,
};

/// The document of the Memory Profiler in the tabs of the editor (MEMPROF-002). What it shows belongs to its [`MemoryAnalysis`].
pub(crate) struct ProfilerDocument {
    /// The identifier under which the document well keeps its tab.
    path: PathBuf,
    /// What the tab says.
    title: SharedString,
    /// What is shown.
    analysis: Entity<MemoryAnalysis>,
    /// The table in view.
    table: Entity<TableView>,
    /// The subscription that draws the document again when the analysis changes.
    _observation: Subscription,
}

impl ProfilerDocument {
    /// Creates the document that shows `analysis`.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, context: &mut Context<'_, Self>) -> Self {
        let observation = context.observe(analysis, |this, observed, observer_context| {
            this.title = observed.read(observer_context).title().into();
            observer_context.notify();
        });
        let table = context.new(|table_context| TableView::new(analysis, table_context));
        let shown = analysis.read(context);
        let (path, title) = (shown.path().to_path_buf(), shown.title().into());
        Self { path, title, analysis: analysis.clone(), table, _observation: observation }
    }

    /// Returns the choice of a program: what this is for, the list, and what is not in it (MEMPROF-004, MEMPROF-011, MEMPROF-012).
    fn render_programs(&self, programs: &ProgramList, theme: &Theme) -> AnyElement {
        let gap = to_pixels(theme.metrics.list_cell_inset);
        let line = |selector: &'static str, text: String| div().debug_selector(|| selector.to_owned()).flex_none().p(gap).child(text);
        let problem = programs.problem().map(|text| line("memory-profiler-problem", text.to_owned()));
        let note = line("memory-profiler-note", NOT_LISTED.to_owned()).text_color(to_color(theme.colors.text_secondary));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(line("memory-profiler-message", NO_SESSION.to_owned()))
            .children(problem)
            .child(div().flex_1().min_h_0().child(self.table.clone()))
            .child(note)
            .into_any_element()
    }
}

/// Returns the bar of `session`: the program at the left and the buttons at the right (MEMPROF-020).
fn render_session_bar(session: &ProfiledSession, theme: &Theme, app: &App) -> AnyElement {
    let program = session.memory.program();
    let ending = match session.connection() {
        SessionConnection::Attached => "",
        SessionConnection::Detached => " (detached)",
        SessionConnection::Ended => " (ended)",
    };
    let name = format!("{} ({}){ending}", program.name, program.process_id);
    let gap = to_pixels(theme.metrics.list_cell_inset);
    div()
        .flex_none()
        .flex()
        .items_center()
        .border_b_1()
        .border_color(to_color(theme.colors.pane_border))
        .child(div().debug_selector(|| "memory-profiler-program".to_owned()).flex_1().min_w_0().px(gap).truncate().child(name))
        .child(tool_window_toolbar(session_items(session, app), app))
        .into_any_element()
}

/// Returns the buttons of the bar of `session`.
pub(crate) fn session_items(session: &ProfiledSession, app: &App) -> Vec<ToolbarItem> {
    let detach = session.can_detach().then(|| ToolbarButton::new(DETACH, "detach-all", command_tooltip(DETACH, app)).with_text("Detach"));
    detach.map(ToolbarItem::Button).into_iter().collect()
}

impl Focusable for ProfilerDocument {
    fn focus_handle(&self, app: &App) -> FocusHandle {
        self.table.focus_handle(app)
    }
}

impl DocumentView for ProfilerDocument {
    fn title(&self) -> SharedString {
        self.title.clone()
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
        let analysis = self.analysis.read(context);
        let bar = analysis.session().map(|session| render_session_bar(session, &theme, context));
        let programs = analysis.programs().map(|programs| self.render_programs(programs, &theme));
        div()
            .id("memory-profiler")
            .debug_selector(|| "memory-profiler".to_owned())
            .size_full()
            .flex()
            .flex_col()
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .children(bar)
            .children(programs)
    }
}
