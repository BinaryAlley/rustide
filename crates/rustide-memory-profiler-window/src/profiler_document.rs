//! The [`ProfilerDocument`] type.

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Task, Window, div,
};
use rustide_commands::{CommandArguments, CommandId, Guarded};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, DocumentView, READ_PROGRAM_OUTPUT, ScrollArea, SplitAxis, ToolWindowTab, ToolbarButton, ToolbarItem, ViewSplit, ViewSplitBorder,
    ViewSplitLayout, ViewSplitStyle, command_tooltip, local_time_text, to_color, to_pixels, tool_window_tabs, tool_window_toolbar,
};
use serde_json::{Map, Value, json};

use crate::{
    allocations_view::AllocationsView,
    command_link::command_link,
    condition_commands::{SNAPSHOT_ON_CONDITION, STOP_CONDITION},
    dominator_view::DominatorView,
    graph_commands::{COLLECT_GARBAGE, END_PROGRAM},
    hanging_menu::{HangingMenu, MenuButtons},
    holding_view::{DrawnObject, HoldingView},
    memory_analysis::{MemoryAnalysis, NO_SESSION, TITLE},
    overview_view::OverviewView,
    profiled_session::{ProfiledSession, SessionConnection, SessionOrigin, sentence},
    profiler_commands::{DETACH, MOVE_SPLITTER, PROFILER_ICON},
    profiler_view::ProfilerView,
    program_list::{NOT_LISTED, ProgramList},
    session_page::SessionPage,
    similar_view::SimilarView,
    size_label::sizes_label,
    snapshot_commands::{SHOW_COMPARISON, SHOW_OBJECTS, SHOW_TYPES, SHOW_WHAT_HOLDS_IT, TAKE_SNAPSHOT, TAKE_SNAPSHOT_ICON},
    snapshot_files::{ADD_FILE, OPEN_FILE, OPEN_KEPT, kept_name},
    table_kind::TableKind,
    table_menu::{TableMenu, taking_rows},
    table_view::TableView,
    trail_block::Subject,
    trail_view::render_trail,
    values_view::ValuesView,
    view_commands::{
        OPEN_TAKING_MENU, SHOW_DOMINATORS, SHOW_GENERATIONS, SHOW_MERGED_PATHS, SHOW_OVERVIEW, SHOW_PATHS, SHOW_REFERRED_TO_BY, SHOW_REFERS_TO,
        SHOW_SIMILAR_RETENTION,
    },
};

/// How the trail and the view beside it divide the width of the document (MEMPROF-003).
const TRAIL_SPLIT: ViewSplitStyle = ViewSplitStyle {
    selector: "memory-profiler-splitter",
    command: MOVE_SPLITTER,
    layout: ViewSplitLayout::Fixed(SplitAxis::Row),
    border: |theme| ViewSplitBorder { thickness: theme.metrics.test_explorer_details_border, color: theme.colors.pane_border, upper_line: None },
};

/// The document of the Memory Profiler in the tabs of the editor (MEMPROF-002). What it shows belongs to its [`MemoryAnalysis`].
pub(crate) struct ProfilerDocument {
    /// The identifier under which the document well keeps its tab.
    path: PathBuf,
    /// What the tab says to whoever may read which program is profiled.
    title: SharedString,
    /// What is shown.
    analysis: Entity<MemoryAnalysis>,
    /// The table in view.
    table: Entity<TableView>,
    /// The first view of a snapshot.
    overview: Entity<OverviewView>,
    /// The drawing of what holds an object.
    holding: Entity<HoldingView>,
    /// The chart and the tree of the dominators.
    dominators: Entity<DominatorView>,
    /// The groups of similar objects.
    similar: Entity<SimilarView>,
    /// The values of an object above what it refers to (MEMPROF-081).
    values: Entity<ValuesView>,
    /// The allocations, in place of the page of the session (MEMPROF-090).
    allocations: Entity<AllocationsView>,
    /// The page of the session, which is shown while nothing of a snapshot is.
    page: Entity<SessionPage>,
    /// The border between the trail and the view. The share that it has is the one of the analysis.
    split: ViewSplit,
    /// The menu that hangs from Take Snapshot in the bar (MEMPROF-106).
    taking_menu: HangingMenu,
    /// The subscription that draws the document again when the analysis changes.
    _observation: Subscription,
}

impl ProfilerDocument {
    /// Creates the document that shows `analysis`.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, context: &mut Context<'_, Self>) -> Self {
        let observation = context.observe(analysis, |this, observed, observer_context| {
            let shown = observed.read(observer_context);
            this.title = shown.title().into();
            this.split.set_share(shown.snapshots_share());
            observer_context.notify();
        });
        let table = context.new(|table_context| TableView::new(analysis, table_context));
        let overview = context.new(|view_context| OverviewView::new(analysis, view_context));
        let holding = context.new(|view_context| HoldingView::new(analysis, DrawnObject::Present, view_context));
        let dominators = context.new(|view_context| DominatorView::new(analysis, &table, view_context));
        let similar = context.new(|view_context| SimilarView::new(analysis, &table, view_context));
        let values = context.new(|view_context| ValuesView::new(analysis, view_context));
        let allocations = context.new(|view_context| AllocationsView::new(analysis, view_context));
        let page = context.new(|page_context| SessionPage::new(analysis, page_context));
        let shown = analysis.read(context);
        let (path, title, split) = (shown.path().to_path_buf(), shown.title().into(), ViewSplit::new(TRAIL_SPLIT, shown.snapshots_share()));
        let taking_menu = HangingMenu::default();
        let analysis = analysis.clone();
        Self { path, title, analysis, table, overview, holding, dominators, similar, values, allocations, page, split, taking_menu, _observation: observation }
    }

    /// Gives the keyboard to the view that is shown now when it was in one that has gone (MEMPROF-069).
    fn keep_focus(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        let shown = self.focus_handle(context);
        let pages = [self.page.focus_handle(context), self.overview.focus_handle(context)];
        let others = [self.table.focus_handle(context), self.holding.focus_handle(context), self.allocations.focus_handle(context)];
        let views = pages.into_iter().chain(others).collect::<Vec<_>>();
        // The paths beside the groups can have the keyboard as long as they are shown.
        let is_similar = self.analysis.read(context).view() == Some(ProfilerView::Table(TableKind::Similar));
        let paths = if is_similar { Vec::new() } else { self.similar.read(context).path_focus(context) };
        let are_allocations_shown = self.analysis.read(context).are_allocations_shown();
        let beside = (!are_allocations_shown).then(|| self.allocations.read(context).beside_focus());
        if views.iter().chain(&paths).chain(&beside).any(|view| *view != shown && view.contains_focused(window, context)) {
            window.focus(&shown, context);
        }
    }

    /// Goes on to the next part of the document with Tab, and back with Shift+Tab (MEMPROF-069). A box in which a name is changed keeps the key.
    fn move_on_tab(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let modifiers = event.keystroke.modifiers;
        let is_back = modifiers.shift && modifiers.number_of_modifiers() == 1;
        if event.keystroke.key != "tab" || (modifiers.modified() && !is_back) {
            return;
        }
        let analysis = self.analysis.read(context);
        let snapshots = analysis.is_page_shown().then(|| self.page.focus_handle(context));
        let filter = analysis.table().map(|_| self.table.read(context).filter_focus(context));
        let view = analysis.view().map(|_| self.focus_handle(context));
        let are_allocations_shown = analysis.are_allocations_shown();
        let allocations = are_allocations_shown.then(|| [self.focus_handle(context), self.allocations.read(context).beside_focus()]);
        let mut parts: Vec<FocusHandle> = [snapshots.clone(), filter, view].into_iter().flatten().chain(allocations.into_iter().flatten()).collect();
        if is_back {
            parts.reverse();
        }
        let Some(present) = parts.iter().position(|part| part.is_focused(window)) else { return };
        let Some(next) = parts.iter().cycle().nth(present.saturating_add(1)) else { return };
        window.focus(next, context);
        if snapshots.as_ref() == Some(next) {
            self.page.update(context, |page, page_context| page.select_any(page_context));
        }
        context.stop_propagation();
    }

    /// Returns the columns of the table in view and their widths, as fields of its state (LISTCOL-012).
    pub(crate) fn columns_state(&self, app: &App) -> Map<String, Value> {
        self.table.read(app).columns_state(app)
    }

    /// Returns the trail of `session` and beside it its page or the view of what was opened (MEMPROF-003, MEMPROF-017).
    fn render_session(&self, session: &ProfiledSession, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let analysis = self.analysis.read(context);
        let view = if analysis.are_allocations_shown() {
            self.allocations.clone().into_any_element()
        } else if analysis.is_page_shown() {
            self.render_page(context)
        } else {
            self.render_view(theme, context)
        };
        self.split.render((render_trail(analysis, session, theme, context), view), |this: &mut Self| &mut this.split, theme, context)
    }

    /// Returns the page of the session, below the button that leads to a comparison while there is one.
    fn render_page(&self, app: &App) -> AnyElement {
        let tabs = view_tabs(self.analysis.read(app));
        let bar = (!tabs.is_empty()).then(|| tool_window_tabs(tabs, app));
        div().size_full().flex().flex_col().children(bar).child(div().flex_1().min_h_0().child(self.page.clone())).into_any_element()
    }

    /// Returns the view of the present subject, below its buttons and what it says about itself.
    fn render_view(&self, theme: &Theme, app: &App) -> AnyElement {
        let analysis = self.analysis.read(app);
        let line = analysis.line().map(|text| {
            let line = div().debug_selector(|| "memory-profiler-line".to_owned()).flex_none().p(to_pixels(theme.metrics.list_cell_inset));
            line.child(text)
        });
        // What is being looked for, or why it was not opened, stands below the line (MEMPROF-063).
        let news = if analysis.opening.is_some() { Some("The objects are being looked for...".to_owned()) } else { analysis.notice.clone() };
        let news = news.map(|text| {
            let notice = div().debug_selector(|| "memory-profiler-notice".to_owned()).flex_none().px(to_pixels(theme.metrics.list_cell_inset));
            notice.text_color(to_color(theme.colors.text_secondary)).child(text)
        });
        let shown = match analysis.view() {
            Some(ProfilerView::Overview) => Some(self.overview.clone().into_any_element()),
            Some(ProfilerView::WhatHoldsIt) => Some(self.holding.clone().into_any_element()),
            Some(ProfilerView::Table(TableKind::Dominators)) => Some(self.dominators.clone().into_any_element()),
            Some(ProfilerView::Table(TableKind::Similar)) => Some(self.similar.clone().into_any_element()),
            Some(ProfilerView::Table(_)) => analysis.table().map(|_| self.table.clone().into_any_element()),
            None => None,
        };
        let values = (analysis.view() == Some(ProfilerView::Table(TableKind::RefersTo))).then(|| self.values.clone());
        let part = shown.map(|element| div().flex_1().min_h_0().child(element));
        let view = div().size_full().flex().flex_col().child(tool_window_tabs(view_tabs(analysis), app));
        view.children(line).children(news).children(values).children(part).into_any_element()
    }

    /// Returns the choice of a program: what this is for, the list, and what is not in it (MEMPROF-004, MEMPROF-011, MEMPROF-012).
    fn render_programs(&self, programs: &ProgramList, theme: &Theme, app: &App) -> AnyElement {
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
            .children(self.render_kept(theme, app))
            .child(div().flex_none().flex().p(gap).child(command_link(OPEN_FILE, "link", "Open a snapshot file...", CommandArguments::default(), theme, app)))
            .into_any_element()
    }

    /// Returns the kept snapshots of earlier sessions below the programs, each with its program, when it was taken and its size, if there are any
    /// (MEMPROF-101).
    fn render_kept(&self, theme: &Theme, app: &App) -> Option<AnyElement> {
        let kept = &self.analysis.read(app).kept;
        if kept.is_empty() {
            return None;
        }
        let gap = to_pixels(theme.metrics.list_cell_inset);
        let rows = kept.iter().map(|stored| {
            let name = kept_name(stored);
            let link = command_link(OPEN_KEPT, &name, &stored.name, CommandArguments::default().with("kept", &name), theme, app);
            let facts = sizes_label(format!("memory-profiler-kept-{name}-facts"), |write| {
                format!("{}, {}, {}", stored.program, local_time_text(stored.taken_at).unwrap_or_default(), write(stored.bytes))
            });
            div().flex().gap(gap).child(link).child(facts.truncate().text_color(to_color(theme.colors.text_secondary)))
        });
        let place = div().debug_selector(|| "memory-profiler-kept".to_owned()).flex_1().min_h_0();
        let list = ScrollArea::new("memory-profiler-kept", place, div().px(gap).children(rows));
        let heading = div().flex_none().p(gap).child("Snapshots of earlier sessions");
        let part = div().flex_1().min_h_0().flex().flex_col().border_t_1().border_color(to_color(theme.colors.pane_border));
        Some(part.child(heading).child(list).into_any_element())
    }
}

/// Returns the bar of `session`: the program at the left and the buttons at the right (MEMPROF-020). `taking` has the button that takes a snapshot, and whether
/// its menu is open.
fn render_session_bar(session: &ProfiledSession, taking: (&MenuButtons, bool), theme: &Theme, app: &App) -> AnyElement {
    let program = session.memory.program();
    let ending = match session.connection() {
        _ if session.origin == SessionOrigin::File => " (from a file)",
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
        .child(tool_window_toolbar(session_items(session, taking, app), app))
        .into_any_element()
}

/// What the button that takes a snapshot says about it (MEMPROF-033).
const TAKE_SNAPSHOT_TOOLTIP: &str =
    "Take a snapshot of all objects of the program. The program collects its garbage first and stands still until it has told all of them.";

/// What the button that lets the program collect its garbage says about it (MEMPROF-024).
const COLLECT_GARBAGE_TOOLTIP: &str = "Let the program collect the garbage of all generations. It stands still until that is done.";

/// Returns the buttons of the bar of `session`. The one that takes a snapshot records in `buttons` where it is drawn, and its menu can be open.
fn session_items(session: &ProfiledSession, (buttons, is_menu_open): (&MenuButtons, bool), app: &App) -> Vec<ToolbarItem> {
    // Why it is dimmed takes the place of what it does (MEMPROF-037).
    let tooltip = session.take_refusal().unwrap_or_else(|| TAKE_SNAPSHOT_TOOLTIP.to_owned());
    let take = ToolbarButton::new(TAKE_SNAPSHOT, TAKE_SNAPSHOT_ICON, tooltip).with_text("Take Snapshot");
    let take = take.with_drop_down_menu(OPEN_TAKING_MENU, taking_rows()).drop_down_open(is_menu_open);
    let take = take.recording_bounds(Rc::clone(buttons.button(TableMenu::Taking)));
    let collect = session.memory.check_can_collect().map_or_else(|error| sentence(&error), |()| COLLECT_GARBAGE_TOOLTIP.to_owned());
    let collect = ToolbarButton::without_icon(COLLECT_GARBAGE, "Collect Garbage", collect);
    // While a condition is active the button ends it (MEMPROF-026).
    let is_active = session.condition.is_some();
    let command = if is_active { STOP_CONDITION } else { SNAPSHOT_ON_CONDITION };
    let condition = ToolbarButton::without_icon(command, "Snapshot on Condition", command_tooltip(command, app)).checked(is_active);
    let can_end = session.memory.check_can_end().is_ok();
    let end = can_end.then(|| ToolbarButton::new(END_PROGRAM, "stop-debugging", command_tooltip(END_PROGRAM, app)).with_text("End Program"));
    let detach = session.can_detach().then(|| ToolbarButton::new(DETACH, "detach-all", command_tooltip(DETACH, app)).with_text("Detach"));
    let add = ToolbarButton::new(ADD_FILE, "compare", command_tooltip(ADD_FILE, app)).with_text("Add from File");
    [Some(take), Some(collect), Some(condition), Some(add), detach, end].into_iter().flatten().map(ToolbarItem::Button).collect()
}

/// Returns the views that the present subject of `analysis` can have, and the comparison at the end while there is one
/// (MEMPROF-003, MEMPROF-064, MEMPROF-080).
pub(crate) fn view_tabs(analysis: &MemoryAnalysis) -> Vec<ToolWindowTab> {
    let table = ProfilerView::Table;
    let mut views: Vec<(CommandId, &'static str, ProfilerView)> = match analysis.trail.present().map(|block| &block.subject) {
        Some(Subject::Set { set, kind, .. }) => {
            let first = set.is_all().then_some((SHOW_OVERVIEW, "Overview", ProfilerView::Overview));
            let types = kind.is_none().then_some((SHOW_TYPES, "Types", table(TableKind::Types)));
            let others = [
                (SHOW_DOMINATORS, "Dominators", table(TableKind::Dominators)),
                (SHOW_SIMILAR_RETENTION, "Similar Retention", table(TableKind::Similar)),
                (SHOW_OBJECTS, "Objects", table(TableKind::Objects)),
                (SHOW_GENERATIONS, "Generations", table(TableKind::Generations)),
            ];
            first.into_iter().chain(types).chain(others).collect()
        }
        Some(Subject::Object { .. }) => {
            let is_merged = analysis.view() == Some(table(TableKind::MergedPaths));
            let paths = if is_merged { (SHOW_MERGED_PATHS, TableKind::MergedPaths) } else { (SHOW_PATHS, TableKind::PathSteps) };
            vec![
                (SHOW_WHAT_HOLDS_IT, "What Holds It", ProfilerView::WhatHoldsIt),
                (SHOW_REFERS_TO, "Refers To", table(TableKind::RefersTo)),
                (SHOW_REFERRED_TO_BY, "Referred To By", table(TableKind::ReferredToBy)),
                (paths.0, "Paths", table(paths.1)),
            ]
        }
        Some(Subject::Programs | Subject::Comparison(_)) | None => Vec::new(),
    };
    if analysis.comparison().is_some() {
        views.push((SHOW_COMPARISON, "Comparison", table(analysis.comparison_kind())));
    }
    let present = analysis.view();
    views.into_iter().map(|(command, label, view)| ToolWindowTab::new(command, label).selected(present == Some(view))).collect()
}
impl Focusable for ProfilerDocument {
    fn focus_handle(&self, app: &App) -> FocusHandle {
        let analysis = self.analysis.read(app);
        match analysis.view() {
            Some(ProfilerView::Overview) => self.overview.focus_handle(app),
            Some(ProfilerView::WhatHoldsIt) => self.holding.focus_handle(app),
            Some(ProfilerView::Table(_)) => self.table.focus_handle(app),
            None if analysis.are_allocations_shown() => self.allocations.focus_handle(app),
            None => self.page.focus_handle(app),
        }
    }
}

impl DocumentView for ProfilerDocument {
    fn title(&self) -> SharedString {
        TITLE.into()
    }

    fn guarded_title(&self) -> Option<Guarded<SharedString>> {
        Some(Guarded::new(self.title.clone(), Some(&READ_PROGRAM_OUTPUT)))
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn icon_name(&self) -> &'static str {
        PROFILER_ICON
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn loss_on_closing(&self, app: &App) -> Option<SharedString> {
        self.analysis.read(app).kept_snapshots_text().map(SharedString::from)
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        json!({ "kind": "memory-profiler" })
    }
}

impl Render for ProfilerDocument {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.keep_focus(window, context);
        let is_taking = self.analysis.read(context).menu == Some(TableMenu::Taking);
        let wanted = is_taking.then(|| (TableMenu::Taking, taking_rows()));
        self.taking_menu.follow(wanted, (|this: &mut Self| &mut this.taking_menu, &self.analysis), window, context);
        let theme = ActiveTheme::of(context);
        let analysis = self.analysis.read(context);
        let bar = analysis.session().map(|session| render_session_bar(session, (&self.taking_menu.buttons, is_taking), &theme, context));
        let programs = analysis.programs().map(|programs| self.render_programs(programs, &theme, context));
        let session = analysis.session().map(|shown| self.render_session(shown, &theme, context));
        let file_text = analysis.file_text.clone().map(|text| {
            let line = div().debug_selector(|| "memory-profiler-file".to_owned()).p(to_pixels(theme.metrics.list_cell_inset));
            line.child(text)
        });
        div()
            .id("memory-profiler")
            .debug_selector(|| "memory-profiler".to_owned())
            .capture_key_down(context.listener(Self::move_on_tab))
            .size_full()
            .flex()
            .flex_col()
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .children(bar)
            .children(programs)
            .children(file_text)
            .children(session)
            .children(self.taking_menu.popup())
    }
}
