//! Searching the Solution Explorer's tree: when a search starts, what it shows while it runs, and what brings the full tree back.
//!
//! A search examines the tree in parts on the background executor. Whenever it has found enough that is new, it hands the UI thread results that are ready to
//! be shown, so the UI thread never does work that grows with the solution (SESEARCH-065). Dropping its task stops it.

use std::{mem, sync::Arc, time::Duration};

use gpui::{AnyWindowHandle, App, AppContext as _, BackgroundExecutor, Context, Entity, Focusable as _, Pixels, Point, Subscription, Task, Window};
use rustide_commands::CommandId;
use rustide_user_interface::{
    ActiveTheme, BackgroundDrop, CommandDispatcher, RowHighlight, Setting, SettingsRegistry, TextField, TextFieldEvent, TextFieldStyle, ToolbarButtonBounds,
    TooltipMemory, drop_in_background, to_color, to_pixels,
};
use rustide_workspace::{NodeKey, SearchQuery, SearchedTree};
use serde_json::{Value, json};

use crate::{
    SolutionExplorer,
    expansion::Expansion,
    explorer_commands::{SEARCH_WITHIN_EXTERNAL_ITEMS, SEARCH_WITHIN_FILE_CONTENTS},
    explorer_tree::ExplorerTree,
    search_history::{SearchHistory, SearchHistoryDirection, SearchPlace},
    shown_tree::ShownTree,
    visible_rows::VisibleRows,
};

/// How long the search for a text of medium length waits after the last change to it (SESEARCH-030).
const PAUSE: Duration = Duration::from_secs(1);

/// The most characters of a text that is searched for only when the user asks for it, because so much contains a text that short (SESEARCH-030).
const LONGEST_ON_REQUEST: usize = 3;

/// The most characters of a text that is searched for after [`PAUSE`]. A longer one is searched for at every change (SESEARCH-030).
const LONGEST_AFTER_PAUSE: usize = 5;

/// How long a search runs before the progress line shows (SESEARCH-068).
const PROGRESS_DELAY: Duration = Duration::from_millis(200);

/// How many nodes a search examines before it can be stopped: about a millisecond's work.
const NODES_PER_PART: usize = 4_000;

/// What the tree shows instead of rows when nothing matches (SESEARCH-045).
const NO_MATCHES_MESSAGE: &str = "No matching items";

/// The options in the search box's list, in their order (SESEARCH-012).
pub(crate) const SEARCH_OPTION_COMMANDS: [CommandId; 2] = [SEARCH_WITHIN_FILE_CONTENTS, SEARCH_WITHIN_EXTERNAL_ITEMS];

/// Whether "Search within external items" is on (SESEARCH-017).
pub(crate) const SEARCHES_EXTERNAL_ITEMS: Setting<bool> = Setting {
    name: "solution-explorer.search-within-external-items",
    default: false,
    description: "Whether a search in the Solution Explorer also covers the files that projects use without containing them.",
};

/// The search of one Solution Explorer: the search box, the search that runs, the results shown and the searches before.
#[derive(Debug)]
pub(crate) struct ExplorerSearch {
    /// The text field of the search box.
    pub(crate) field: Entity<TextField>,
    /// Whether the text field has the focus in the window it is drawn in.
    pub(crate) is_focused: bool,
    /// The window whose focus `is_focused` follows, and the subscriptions to it.
    focus_watch: Option<(AnyWindowHandle, [Subscription; 2])>,
    /// Whether the text field gets the focus, with all its text selected, at the next render, where a window is at hand.
    pub(crate) is_focus_requested: bool,
    /// Whether the option list is open.
    pub(crate) is_option_list_open: bool,
    /// The option highlighted in the list.
    pub(crate) highlighted_option: RowHighlight,
    /// What the search for the changed text waits for, if it was not searched for yet.
    waiting: Option<SearchWait>,
    /// The search that runs.
    running: Option<RunningSearch>,
    /// What the last search found, or has found so far.
    results: Option<ExplorerTree>,
    /// The search that brings the results up to date with the solution, while one runs.
    update: Option<Task<()>>,
    /// The full trees and searches that Back, Forward and Home move through.
    history: SearchHistory,
    /// What a search covers, as the settings said last.
    scope: SearchScope,
    /// How far the full tree was scrolled when results took its place.
    full_tree_scroll: Point<Pixels>,
    /// What keeps the tooltips of the box away once the user has used it (SESEARCH-010).
    pub(crate) tooltips: Entity<TooltipMemory>,
    /// The subscriptions to the text field, the tooltips and the settings.
    _subscriptions: [Subscription; 3],
}

/// What a search covers besides the items of the solution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SearchScope {
    /// Whether it covers the files that projects use without containing them (SESEARCH-071).
    has_external_items: bool,
}

/// What starts the search for a changed text (SESEARCH-030).
#[derive(Debug)]
enum SearchWait {
    /// The end of this pause, or Enter.
    Pause {
        /// What searches once the pause has passed.
        _task: Task<()>,
    },
    /// Enter alone.
    Enter,
}

/// A search that was started and has not finished.
#[derive(Debug)]
struct RunningSearch {
    /// What is searched for.
    query: SearchQuery,
    /// Whether the results shown are its own rather than those of the search before it.
    is_shown: bool,
    /// Whether the results shown until it has its own are those of the same search, which is run again because an option changed.
    is_repeated: bool,
    /// Whether it has run long enough for the progress line.
    takes_long: bool,
    /// The search itself.
    _search: Task<()>,
    /// What sets `takes_long`.
    _delay: Task<()>,
}

impl ExplorerSearch {
    /// Creates a search box without text, and no search.
    pub(crate) fn new(context: &mut Context<'_, SolutionExplorer>) -> Self {
        let theme = ActiveTheme::of(context);
        let style = TextFieldStyle {
            caret: to_color(theme.colors.search_box_caret),
            caret_width: to_pixels(theme.metrics.editor_caret_width),
            selection: to_color(theme.colors.search_box_selection_fill),
        };
        let field = context.new(|field_context| TextField::new("", style, field_context));
        let field_subscription = context.subscribe(&field, |explorer, _, event: &TextFieldEvent, event_context| match event {
            TextFieldEvent::Changed => explorer.search_text_changed(event_context),
            // The search box handles Enter and Esc before the text field sees them.
            TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
        });
        let tooltips = context.new(|_| TooltipMemory::new(ToolbarButtonBounds::default()));
        let tooltip_subscription = context.observe(&tooltips, |_, _, tooltip_context| tooltip_context.notify());
        let settings_subscription = context.observe_global::<SettingsRegistry>(SolutionExplorer::search_settings_changed);
        Self {
            field,
            is_focused: false,
            focus_watch: None,
            is_focus_requested: false,
            is_option_list_open: false,
            highlighted_option: RowHighlight::default(),
            waiting: None,
            running: None,
            results: None,
            update: None,
            history: SearchHistory::new(),
            scope: SearchScope::from_settings(context),
            full_tree_scroll: Point::default(),
            tooltips,
            _subscriptions: [field_subscription, tooltip_subscription, settings_subscription],
        }
    }

    /// Returns the results shown instead of the full tree, if any.
    pub(crate) const fn results(&self) -> Option<&ExplorerTree> {
        self.results.as_ref()
    }

    /// Returns the results shown instead of the full tree, if any, to change what is selected or expanded in them.
    pub(crate) const fn results_mut(&mut self) -> Option<&mut ExplorerTree> {
        self.results.as_mut()
    }

    /// Returns whether a search runs.
    pub(crate) const fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Returns whether a search has run long enough for the progress line (SESEARCH-068).
    pub(crate) fn takes_long(&self) -> bool {
        self.running.as_ref().is_some_and(|running| running.takes_long)
    }

    /// Returns whether there is a search to clear: one that runs, or the results of one.
    pub(crate) const fn is_active(&self) -> bool {
        self.running.is_some() || self.results.is_some()
    }

    /// Returns the history of the searches.
    pub(crate) const fn history(&self) -> &SearchHistory {
        &self.history
    }

    /// Forgets every search, as closing the solution does (SESEARCH-099).
    pub(crate) fn forget_history(&mut self) {
        self.history = SearchHistory::new();
    }

    /// Remembers which node is selected in the results as that of the current place, unless the results shown are still those of another search.
    fn remember_selected(&mut self) {
        let are_current = self.running.as_ref().is_none_or(|running| running.is_shown || running.is_repeated);
        if let Some(selected) = self.results.as_ref().filter(|_| are_current).and_then(ExplorerTree::selected_key) {
            self.history.remember_selected(selected);
        }
    }

    /// Returns what was searched for last, unless it was cleared.
    fn query(&self) -> Option<&SearchQuery> {
        match &self.running {
            Some(running) => Some(&running.query),
            None => self.results.as_ref().and_then(ExplorerTree::searched).map(SearchedTree::query),
        }
    }
}

impl SearchScope {
    /// Returns what a search covers as the user's settings are now.
    fn from_settings(app: &App) -> Self {
        Self { has_external_items: SettingsRegistry::get(app, &SEARCHES_EXTERNAL_ITEMS) }
    }
}

impl SolutionExplorer {
    /// Returns the text in the search box.
    pub(crate) fn search_text<'app>(&self, app: &'app App) -> &'app str {
        self.search.field.read(app).text()
    }

    /// Reacts to a change the user made to the text: closes the option list, takes the tooltip away (SESEARCH-010, SESEARCH-016), and searches for the text
    /// now, after a pause or not before the user asks for it, depending on its length (SESEARCH-030). Nothing waits when the text says the same as what was
    /// searched for last (SESEARCH-032).
    fn search_text_changed(&mut self, context: &mut Context<'_, Self>) {
        self.close_search_options(context);
        TooltipMemory::keep_away(&self.search.tooltips, context);
        let query = SearchQuery::parse(self.search_text(context));
        let length = query.as_ref().map_or(0, |changed| changed.text().chars().count());
        if query.as_ref() == self.search.query() || length == 0 || length > LONGEST_AFTER_PAUSE {
            self.search_now(context);
            return;
        }
        context.notify();
        if length <= LONGEST_ON_REQUEST {
            self.search.waiting = Some(SearchWait::Enter);
            return;
        }
        let pause = context.background_executor().timer(PAUSE);
        let search = context.spawn(async move |explorer, task_context| {
            pause.await;
            if explorer.update(task_context, Self::search_now).is_err() {
                tracing::debug!("the Solution Explorer was gone before its search started");
            }
        });
        self.search.waiting = Some(SearchWait::Pause { _task: search });
    }

    /// Searches for `text`, as if the user had typed it and pressed Enter (SESEARCH-080).
    pub(crate) fn search_for(&mut self, text: &str, context: &mut Context<'_, Self>) {
        self.search.field.update(context, |field, field_context| field.set_text(text, field_context));
        self.search_now(context);
    }

    /// Searches for the text in the search box without waiting, unless it says the same as what was searched for last (SESEARCH-032). Without any text the full
    /// tree comes back (SESEARCH-031).
    pub(crate) fn search_now(&mut self, context: &mut Context<'_, Self>) {
        self.search.waiting = None;
        let query = SearchQuery::parse(self.search_text(context));
        if query.as_ref() != self.search.query() {
            match query {
                // Without a solution nothing is searched, so there is nothing to go back to either.
                Some(query) if self.full_tree.is_some() => {
                    self.search.history.record_search(query.clone());
                    self.run_search(query, false, context);
                }
                Some(_) => {}
                None => self.end_search(context),
            }
        }
        context.notify();
    }

    /// Does what Enter in the search box does (SESEARCH-021): searches for changed text at once, or does with the selected result what Enter does in the tree.
    pub(crate) fn submit_search(&mut self, context: &mut Context<'_, Self>) {
        let query = SearchQuery::parse(self.search_text(context));
        if query.as_ref() != self.search.query() {
            self.search_now(context);
            return;
        }
        self.search.waiting = None;
        if self.search.results.is_some() && !self.search.is_running() {
            self.activate_selected(context);
        }
        context.notify();
    }

    /// Empties the search box and brings the full tree back (SESEARCH-060).
    pub(crate) fn clear_search(&mut self, context: &mut Context<'_, Self>) {
        self.search.waiting = None;
        self.search.field.update(context, |field, field_context| field.set_text("", field_context));
        self.end_search(context);
        context.notify();
    }

    /// Goes to the place before or after the current one in the search history (SESEARCH-093).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: there is no place that way.
    pub(crate) fn go_in_search_history(&mut self, direction: SearchHistoryDirection, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.search.remember_selected();
        let place = self.search.history.go(direction).cloned().ok_or_else(|| "The search history has no place to go to that way.".to_owned())?;
        self.show_place(place, context);
        Ok(())
    }

    /// Shows the full tree as a new place after the search shown, or only drops the text in the search box when the full tree is shown already (SESEARCH-094,
    /// SESEARCH-098).
    pub(crate) fn go_home(&mut self, context: &mut Context<'_, Self>) {
        self.search.remember_selected();
        self.search.history.record_home();
        self.show_place(SearchPlace::FullTree, context);
    }

    /// Returns why going home does nothing, when the full tree is shown and the search box is empty (SETOOL-020).
    pub(crate) fn check_can_go_home(&self, app: &App) -> Result<(), String> {
        if self.search.history.is_at_search() || !self.search_text(app).is_empty() { Ok(()) } else { Err("The whole solution is shown already.".to_owned()) }
    }

    /// Shows `place`, which is the current one of the search history. Text that was not searched for yet gives way to the text of the place (SESEARCH-096 to
    /// SESEARCH-098).
    fn show_place(&mut self, place: SearchPlace, context: &mut Context<'_, Self>) {
        self.search.waiting = None;
        let text = match &place {
            SearchPlace::FullTree => "",
            SearchPlace::Search { query, .. } => query.text(),
        };
        self.search.field.update(context, |field, field_context| field.set_text(text, field_context));
        match place {
            SearchPlace::FullTree => self.show_full_tree(context),
            SearchPlace::Search { query, .. } => self.run_search(query, false, context),
        }
        context.notify();
    }

    /// Leaves the search, if there is one, for the full tree it was started from, and keeps it ahead in the search history (SESEARCH-095).
    fn end_search(&mut self, context: &mut Context<'_, Self>) {
        if self.search.history.is_at_search() {
            self.search.remember_selected();
            self.search.history.go(SearchHistoryDirection::Back);
        }
        self.show_full_tree(context);
    }

    /// Runs the shown search again when one of its options was turned on or off (SESEARCH-013). Its results are the same as long as no project has external
    /// files (SESEARCH-071, SESEARCH-074).
    fn search_settings_changed(&mut self, context: &mut Context<'_, Self>) {
        let scope = SearchScope::from_settings(context);
        if scope == self.search.scope {
            return;
        }
        self.search.scope = scope;
        if let Some(query) = self.search.query().cloned() {
            self.run_search(query, true, context);
        }
        context.notify();
    }

    /// Returns whether the search option `command` is on (SESEARCH-017).
    pub(crate) fn is_search_option_on(&self, command: CommandId) -> bool {
        command == SEARCH_WITHIN_EXTERNAL_ITEMS && self.search.scope.has_external_items
    }

    /// Opens the option list with nothing highlighted, or closes it when it is open.
    pub(crate) fn toggle_search_options(&mut self, context: &mut Context<'_, Self>) {
        if self.search.is_option_list_open {
            TooltipMemory::keep_away(&self.search.tooltips, context);
        }
        self.search.is_option_list_open = !self.search.is_option_list_open;
        self.search.highlighted_option = RowHighlight::default();
        context.notify();
    }

    /// Closes the option list, if it is open.
    pub(crate) fn close_search_options(&mut self, context: &mut Context<'_, Self>) {
        if self.search.is_option_list_open {
            self.toggle_search_options(context);
        }
    }

    /// Clears the search before the node whose key is `key` is selected, when the results do not have it and the tree beneath them does (SESEARCH-055).
    pub(crate) fn clear_search_hiding(&mut self, key: &str, context: &mut Context<'_, Self>) {
        let key = NodeKey::from(key);
        let is_hidden = self.search.results().is_some_and(|results| results.find(&key).is_none());
        if is_hidden && self.base_tree().is_some_and(|tree| tree.find(&key).is_some()) {
            self.clear_search(context);
        }
    }

    /// Brings the results up to date when they are those of an older tree than the one the solution has now (SESEARCH-056). The results shown stay until the
    /// new ones are complete. Only one search does this at a time; when it ends it comes back here for what changed meanwhile.
    pub(crate) fn update_results(&mut self, context: &mut Context<'_, Self>) {
        if self.search.is_running() || self.search.update.is_some() {
            return;
        }
        let shown = self.base_tree().zip(self.search.results());
        if shown.is_some_and(|(base, results)| !Arc::ptr_eq(base.solution_tree(), results.solution_tree())) {
            self.find_results_again(context);
        }
    }

    /// Searches the tree beneath the results shown for them again, and shows what is found once it is complete, in place of an update under way.
    fn find_results_again(&mut self, context: &mut Context<'_, Self>) {
        self.search.update = None;
        let Some((base, results)) = self.base_tree().zip(self.search.results()) else { return };
        let (tree, included) = (base.solution_tree(), base.filtered_included().cloned());
        let Some(query) = results.searched().map(SearchedTree::query) else { return };
        let mut searched = match included {
            Some(included) => SearchedTree::within(Arc::clone(tree), query.clone(), included),
            None => SearchedTree::new(Arc::clone(tree), query.clone()),
        };
        let expansion = results.expansion().clone();
        let executor = context.background_executor().clone();
        self.search.update = Some(context.spawn(async move |explorer, task_context| {
            let part_executor = executor.clone();
            let part_expansion = expansion.clone();
            let found = executor.spawn(async move {
                while !searched.is_finished() {
                    searched = examine_part(&part_executor, searched).await;
                }
                BackgroundDrop::new(VisibleRows::new(ShownTree::Results(Arc::new(searched)), &part_expansion), part_executor)
            });
            let Some(rows) = found.await.take() else { return };
            if explorer.update(task_context, |this, update_context| this.show_updated_results(rows, &expansion, update_context)).is_err() {
                tracing::debug!("the Solution Explorer was gone before its results were up to date");
            }
        }));
    }

    /// Returns the message the tree shows instead of rows: that nothing matches, once no more can be found (SESEARCH-045, SESEARCH-057).
    pub(crate) fn search_message(&self, app: &App) -> Option<&'static str> {
        let is_empty = self.search.results().is_some_and(|results| results.rows().row_count() == 0);
        (is_empty && self.search.update.is_none() && !self.solution.read(app).is_loading()).then_some(NO_MATCHES_MESSAGE)
    }

    /// Returns the search as state (SESEARCH-081, SESEARCH-082).
    pub(crate) fn search_state(&self, app: &App) -> Value {
        let searched = self.search.results().and_then(ExplorerTree::searched);
        let status = match (&self.search.waiting, self.search.is_running(), searched.is_some()) {
            (Some(SearchWait::Pause { .. }), ..) => "waiting",
            (Some(SearchWait::Enter), ..) => "waitingForEnter",
            (None, true, _) => "running",
            (None, false, true) => "finished",
            (None, false, false) => "idle",
        };
        let options = SEARCH_OPTION_COMMANDS.map(|command| {
            json!({
                "command": command.as_str(),
                "label": search_option_label(command, app),
                "isOn": self.is_search_option_on(command),
                "isImplemented": CommandDispatcher::is_implemented(app, command),
            })
        });
        json!({
            "text": self.search_text(app),
            "resultsFor": searched.map(|found| found.query().text()),
            "status": status,
            "matchCount": searched.map_or(0, SearchedTree::match_count),
            "message": self.search_message(app),
            "options": options,
            "isOptionListOpen": self.search.is_option_list_open,
            "highlightedOption": self.search.highlighted_option.row(),
            "back": self.search.history.neighbor(SearchHistoryDirection::Back).map(SearchPlace::to_json),
            "forward": self.search.history.neighbor(SearchHistoryDirection::Forward).map(SearchPlace::to_json),
        })
    }

    /// Follows the focus of the text field in `window`, where it is drawn, and gives it the focus when a command asked for that (SESEARCH-020).
    pub(crate) fn follow_search_focus(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let focus_handle = self.search.field.focus_handle(context);
        if self.search.focus_watch.as_ref().is_none_or(|(watched, _)| *watched != window.window_handle()) {
            let subscriptions = [
                context.on_focus(&focus_handle, window, |this, _, _| this.search.is_focused = true),
                context.on_blur(&focus_handle, window, |this, _, _| this.search.is_focused = false),
            ];
            self.search.focus_watch = Some((window.window_handle(), subscriptions));
        }
        if mem::take(&mut self.search.is_focus_requested) {
            window.focus(&focus_handle, context);
            self.search.field.update(context, TextField::select_all);
        }
        // The subscriptions tell the rest: that the focus went away because the Solution Explorer is no longer drawn.
        self.search.is_focused = focus_handle.is_focused(window);
    }

    /// Starts a search for `query`, stopping the one that runs. What is shown stays until it has found something or has finished (SESEARCH-067). It
    /// `is_again` when the same search is shown or running already.
    fn run_search(&mut self, query: SearchQuery, is_again: bool, context: &mut Context<'_, Self>) {
        let stopped = self.search.running.take();
        let is_repeated = is_again && stopped.is_none_or(|running| running.is_shown || running.is_repeated);
        self.search.update = None;
        let Some(base) = self.base_tree() else { return };
        let (tree, included) = (Arc::clone(base.solution_tree()), base.filtered_included().cloned());
        let mut searched = match included {
            Some(included) => SearchedTree::within(tree, query.clone(), included),
            None => SearchedTree::new(tree, query.clone()),
        };
        let executor = context.background_executor().clone();
        let delay = executor.timer(PROGRESS_DELAY);
        let search = context.spawn(async move |explorer, task_context| {
            loop {
                let mut found = executor.spawn(find_more(executor.clone(), searched)).await;
                let Some((rest, rows)) = found.take() else { break };
                let is_finished = rest.is_none();
                let shown = explorer.update(task_context, |this, update_context| this.show_results(rows, is_finished, update_context));
                let (Some(rest), Ok(())) = (rest, shown) else { break };
                searched = rest;
            }
        });
        let slow = context.spawn(async move |explorer, task_context| {
            delay.await;
            let marked = explorer.update(task_context, |this, update_context| {
                if let Some(running) = &mut this.search.running {
                    running.takes_long = true;
                    update_context.notify();
                }
            });
            if marked.is_err() {
                tracing::debug!("the Solution Explorer was gone before its search took long");
            }
        });
        self.search.running = Some(RunningSearch { query, is_shown: false, is_repeated, takes_long: false, _search: search, _delay: slow });
    }

    /// Shows `rows`, what the running search has found so far, or all of it when it `is_finished`. The first time they replace what was shown, from the top;
    /// then they are added to it.
    fn show_results(&mut self, rows: VisibleRows, is_finished: bool, context: &mut Context<'_, Self>) {
        self.search.remember_selected();
        let Some(running) = &mut self.search.running else { return };
        let is_first = !mem::replace(&mut running.is_shown, true);
        match &mut self.search.results {
            Some(results) if !is_first => drop_in_background(results.replace_rows(rows, &Expansion::all()), context),
            shown => {
                let replaced = shown.replace(ExplorerTree::results(rows));
                let tree_view = self.tree_view.read(context);
                if replaced.is_none() {
                    self.search.full_tree_scroll = tree_view.scroll_offset();
                }
                tree_view.set_scroll_offset(Point::default());
                if let Some(replaced) = replaced {
                    drop_in_background(replaced, context);
                }
            }
        }
        if is_finished {
            self.search.running = None;
            self.select_result();
        }
        self.follow_selection(context);
        self.refresh_rows(context);
        self.update_results(context);
        self.select_new_item(context);
    }

    /// Shows `rows`, the results for the solution as it is now, in place of the older ones. They were built with `expansion` expanded.
    fn show_updated_results(&mut self, rows: VisibleRows, expansion: &Expansion, context: &mut Context<'_, Self>) {
        self.search.update = None;
        let Some(results) = &mut self.search.results else { return };
        let had_matches = results.rows().row_count() > 0;
        let replaced = results.replace_rows(rows, expansion);
        results.select_beside_gone(&replaced);
        if !had_matches {
            self.select_result();
        }
        self.follow_selection(context);
        self.refresh_rows(context);
        drop_in_background(replaced, context);
        self.update_results(context);
        self.select_new_item(context);
    }

    /// Selects the node that was selected when this search was shown before, if the results have it, or else the topmost match (SESEARCH-046, SESEARCH-096).
    /// What the user has selected in the results already stays.
    fn select_result(&mut self) {
        let Some(results) = self.search.results.as_mut().filter(|results| results.last_selected().is_none()) else { return };
        let selected_before = self.search.history.selected().and_then(|key| results.find(key));
        if let Some(node_id) = selected_before.or_else(|| results.searched().and_then(SearchedTree::first_match)) {
            results.select(node_id);
        }
    }

    /// Stops the search and shows the full tree again, with the node selected that was selected in the results (SESEARCH-061). Without a search nothing
    /// changes.
    fn show_full_tree(&mut self, context: &mut Context<'_, Self>) {
        self.search.running = None;
        self.search.update = None;
        let Some(results) = self.search.results.take() else { return };
        if let Some(tree) = self.base_tree_mut()
            && let Some(node_id) = results.selected_key().and_then(|key| tree.find(key))
        {
            tree.select(node_id);
        }
        self.follow_selection(context);
        self.refresh_rows(context);
        let selected_row = self.base_tree().and_then(ExplorerTree::selected_row);
        let tree_view = self.tree_view.read(context);
        tree_view.set_scroll_offset(self.search.full_tree_scroll);
        if let Some(row) = selected_row {
            tree_view.scroll_to_row(row);
        }
        drop_in_background(results, context);
    }

    /// Brings the search up to date when the tree beneath it changed, such as when the pending changes filter rebuilt it or the provider changed what it names
    /// as changed (GITLINK-024). A search that runs starts again. Results that are shown keep what is selected and collapsed in them (SESEARCH-056). Nothing
    /// happens when no search is shown or runs.
    pub(crate) fn refresh_search_for_base(&mut self, context: &mut Context<'_, Self>) {
        match self.search.running.as_ref().map(|running| running.query.clone()) {
            Some(query) => self.run_search(query, true, context),
            None => self.find_results_again(context),
        }
    }
}

/// Returns the label of the search option `command`.
pub(crate) fn search_option_label(command: CommandId, app: &App) -> &'static str {
    CommandDispatcher::command(app, command).map_or("", |option| option.label)
}

/// Goes on with `searched` until it has found something, at least twice as much as before, or has finished, and returns the visible rows of what it found, with
/// everything expanded. The search is returned too unless it has finished. Because each result is twice the one before it, showing the results of a search on
/// the way takes no longer than showing them at its end.
async fn find_more(executor: BackgroundExecutor, mut searched: SearchedTree) -> BackgroundDrop<(Option<SearchedTree>, VisibleRows)> {
    let wanted = searched.match_count().saturating_mul(2).max(1);
    while !searched.is_finished() && searched.match_count() < wanted {
        searched = examine_part(&executor, searched).await;
    }
    let (rest, found) = if searched.is_finished() { (None, searched) } else { (Some(searched.clone()), searched) };
    BackgroundDrop::new((rest, VisibleRows::new(ShownTree::Results(Arc::new(found)), &Expansion::all())), executor)
}

/// Goes on with `searched` for a part of the tree, in a task of its own, so that a search that is stopped ends soon.
async fn examine_part(executor: &BackgroundExecutor, mut searched: SearchedTree) -> SearchedTree {
    executor
        .spawn(async move {
            searched.advance(NODES_PER_PART);
            searched
        })
        .await
}
