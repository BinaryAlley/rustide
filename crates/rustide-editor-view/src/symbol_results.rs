//! The [`SymbolResults`] type: what the Find Symbol Results window holds, which places are selected and which projects are collapsed.

use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
};

use gpui::{App, Context, Entity, Global};
use rustide_commands::{CommandArguments, CommandId};
use rustide_language::SymbolLocation;
use rustide_user_interface::{
    ListRows as _, ListSelection, SelectionChange, SolutionService, StatusMessage, drop_in_background, main_document_well, open_at_name,
};
use rustide_workspace::{SolutionTree, SourcePosition};

use crate::{
    symbol_results_rows::{MISCELLANEOUS_PROJECT, SymbolResultEntry, SymbolResultGroup, SymbolResultKey, SymbolResultsRows},
    symbol_results_window::show_with_titles,
};

/// Opens the place of a row of the results window (GODEF-014).
pub(crate) const OPEN_RESULT: CommandId = CommandId::new("symbol-results.open");
/// Collapses or expands a project's rows in the results window (GODEF-014).
pub(crate) const TOGGLE_GROUP: CommandId = CommandId::new("symbol-results.toggle-group");
/// Selects a row of the results window (GODEF-014).
pub(crate) const SELECT_RESULT: CommandId = CommandId::new("symbol-results.select");
/// The placeholder of the results window's scope box (GODEF-016).
pub(crate) const SCOPE: CommandId = CommandId::new("symbol-results.scope");
/// The placeholder of the results window's Copy button (GODEF-016).
pub(crate) const COPY: CommandId = CommandId::new("symbol-results.copy");
/// The placeholder of the results window's Previous Location button (GODEF-016).
pub(crate) const PREVIOUS_LOCATION: CommandId = CommandId::new("symbol-results.previous-location");
/// The placeholder of the results window's Next Location button (GODEF-016).
pub(crate) const NEXT_LOCATION: CommandId = CommandId::new("symbol-results.next-location");
/// The placeholder of the results window's Clear All Filters button (GODEF-016).
pub(crate) const CLEAR_ALL_FILTERS: CommandId = CommandId::new("symbol-results.clear-all-filters");
/// The placeholder of the results window's Keep Results button (GODEF-016).
pub(crate) const KEEP_RESULTS: CommandId = CommandId::new("symbol-results.keep-results");
/// The placeholder of the results window's List View button (GODEF-016).
pub(crate) const LIST_VIEW: CommandId = CommandId::new("symbol-results.list-view");
/// The placeholder of the results window's Group by box (GODEF-016).
pub(crate) const GROUP_BY: CommandId = CommandId::new("symbol-results.group-by");
/// The placeholder of the results window's search box (GODEF-016).
pub(crate) const SEARCH: CommandId = CommandId::new("symbol-results.search");

/// The application's Find Symbol Results state.
struct MainSymbolResults(Entity<SymbolResults>);

impl Global for MainSymbolResults {}

/// The places the Find Symbol Results window shows, which of them are selected and which projects are collapsed (GODEF-004, GODEF-014).
#[derive(Debug, Default)]
pub(crate) struct SymbolResults {
    /// The short name of the symbol the results are for.
    symbol: String,
    /// All places, in group order.
    entries: Arc<[SymbolResultEntry]>,
    /// All groups, in the order they show.
    groups: Arc<[SymbolResultGroup]>,
    /// The projects whose places are collapsed.
    collapsed: HashSet<String>,
    /// The rows selected among the rows shown.
    selection: ListSelection<SymbolResultsRows>,
    /// The rows shown now.
    rows: SymbolResultsRows,
    /// Counts how often new results replaced the old ones, so that the window knows when to scroll to the top.
    generation: u64,
}

impl SymbolResults {
    /// Returns the results of `app`.
    pub(crate) fn global(app: &App) -> Option<Entity<Self>> {
        app.try_global::<MainSymbolResults>().map(|main| main.0.clone())
    }

    /// Makes `results` the results [`Self::global`] returns.
    pub(crate) fn set_global(app: &mut App, results: &Entity<Self>) {
        app.set_global(MainSymbolResults(results.clone()));
    }

    /// Replaces the results with `locations` of `symbol`, grouped by the project each file belongs to in `context`'s solution, and selects nothing.
    pub(crate) fn set_results(&mut self, symbol: String, locations: &[SymbolLocation], context: &mut Context<'_, Self>) {
        let tree = SolutionService::main(context).and_then(|solution| solution.read(context).tree());
        let (entries, groups) = grouped_entries(locations, |path| project_name(tree.as_deref(), path));
        self.symbol = symbol;
        self.entries = Arc::from(entries);
        self.groups = Arc::from(groups);
        self.collapsed.clear();
        let discarded = self.selection.clear();
        self.rows = SymbolResultsRows::new(Arc::clone(&self.entries), Arc::clone(&self.groups), &self.collapsed);
        self.generation = self.generation.wrapping_add(1);
        drop_in_background(discarded, context);
        context.notify();
    }

    /// Collapses the group of `project` when it is expanded and expands it when it is collapsed.
    ///
    /// # Errors
    ///
    /// Returns an error when the results have no group of that name.
    pub(crate) fn toggle_group(&mut self, project: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.groups.iter().any(|group| group.project == project) {
            return Err(format!("the results have no group called {project}"));
        }
        if !self.collapsed.remove(project) {
            self.collapsed.insert(project.to_owned());
        }
        self.rows = SymbolResultsRows::new(Arc::clone(&self.entries), Arc::clone(&self.groups), &self.collapsed);
        context.notify();
        Ok(())
    }

    /// Selects the row named by `row` or `group` in the way `change` says. A place whose group is collapsed is not among the rows shown, so its group is
    /// expanded first (GODEF-014).
    ///
    /// # Errors
    ///
    /// Returns an error when neither or both are given, or when there is no such place or group.
    pub(crate) fn select(&mut self, row: Option<usize>, group: Option<&str>, change: SelectionChange, context: &mut Context<'_, Self>) -> Result<(), String> {
        let key = match (row, group) {
            (Some(row), None) => {
                let entry = self.entries.get(row).ok_or_else(|| format!("the results have no row {row}"))?;
                if self.collapsed.remove(&entry.project) {
                    self.rows = SymbolResultsRows::new(Arc::clone(&self.entries), Arc::clone(&self.groups), &self.collapsed);
                }
                SymbolResultKey::Location(row)
            }
            (None, Some(project)) => {
                let index = self.groups.iter().position(|each| each.project == project).ok_or_else(|| format!("the results have no group called {project}"))?;
                SymbolResultKey::Group(index)
            }
            (Some(_), Some(_)) => return Err("write either row or group, not both".to_owned()),
            (None, None) => return Err("write row or group".to_owned()),
        };
        let rows = self.rows.clone();
        let discarded = self.selection.select(&rows, key, change);
        drop_in_background((discarded, rows), context);
        context.notify();
        Ok(())
    }

    /// Returns the entry that opening `row` should go to, or the selected place when `row` is `None`.
    ///
    /// # Errors
    ///
    /// Returns an error when there is no such row or no place is selected.
    pub(crate) fn entry_to_open(&self, row: Option<usize>) -> Result<SymbolResultEntry, String> {
        let index = match row {
            Some(row) => row,
            None => self
                .selection
                .current_selected(&self.rows)
                .and_then(|key| match key {
                    SymbolResultKey::Location(index) => Some(index),
                    SymbolResultKey::Group(_) => None,
                })
                .ok_or_else(|| "no result is selected".to_owned())?,
        };
        self.entries.get(index).cloned().ok_or_else(|| format!("the results have no row {index}"))
    }

    /// Returns the short name of the symbol the results are for.
    pub(crate) fn symbol(&self) -> &str {
        &self.symbol
    }

    /// Returns the text of the window's tab for the results: the symbol and what was looked for (GODEF-004).
    pub(crate) fn tab_title(&self) -> String {
        format!("'{}' implementations", self.symbol)
    }

    /// Returns the title bar's text for the results: what the tab says, and the scope (GODEF-004).
    pub(crate) fn title(&self) -> String {
        format!("{} - Entire solution", self.tab_title())
    }

    /// Returns all places, in group order.
    pub(crate) fn entries(&self) -> &[SymbolResultEntry] {
        &self.entries
    }

    /// Returns all groups, in the order they show.
    pub(crate) fn groups(&self) -> &[SymbolResultGroup] {
        &self.groups
    }

    /// Returns whether the group of `project` is collapsed.
    pub(crate) fn is_collapsed(&self, project: &str) -> bool {
        self.collapsed.contains(project)
    }

    /// Returns the rows shown now.
    pub(crate) fn rows(&self) -> SymbolResultsRows {
        self.rows.clone()
    }

    /// Returns which rows are selected.
    pub(crate) fn selection(&self) -> &ListSelection<SymbolResultsRows> {
        &self.selection
    }

    /// Returns how often new results replaced the old ones.
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// Returns whether the row `key` is selected and among the rows shown: a place whose group is collapsed is not on the screen, so it is not (GODEF-014).
    pub(crate) fn is_selected(&self, key: SymbolResultKey) -> bool {
        self.selection.contains(key) && self.rows.position(key).is_some()
    }

    /// Returns the position among all entries of the place that was selected last, or `None` when nothing is selected, the row that was selected last is a
    /// heading, or its group is collapsed (GODEF-014).
    pub(crate) fn selected_location(&self) -> Option<usize> {
        match self.selection.current_selected(&self.rows)? {
            SymbolResultKey::Location(index) => Some(index),
            SymbolResultKey::Group(_) => None,
        }
    }
}

/// Returns the entries and groups of `locations`: one group per project, ordered by project name ignoring case with [`MISCELLANEOUS_PROJECT`] last, and
/// within each group the order of `locations`.
pub(crate) fn grouped_entries(locations: &[SymbolLocation], mut project_of: impl FnMut(&Path) -> String) -> (Vec<SymbolResultEntry>, Vec<SymbolResultGroup>) {
    let mut by_project: HashMap<String, Vec<SymbolResultEntry>> = HashMap::new();
    // Finding the project of a file looks at every project of the solution, so each file is asked for once, however many places it holds.
    let mut project_of_file: HashMap<&Path, String> = HashMap::new();
    for location in locations {
        let project = project_of_file.entry(location.path.as_path()).or_insert_with(|| project_of(&location.path)).clone();
        by_project.entry(project.clone()).or_default().push(SymbolResultEntry::new(location, project));
    }
    let mut names: Vec<String> = by_project.keys().cloned().collect();
    names.sort_by(|first, second| compare_projects(first, second));
    let mut entries = Vec::with_capacity(locations.len());
    let mut groups = Vec::with_capacity(names.len());
    for name in names {
        let Some(mut of_project) = by_project.remove(&name) else { continue };
        let first = entries.len();
        let count = of_project.len();
        entries.append(&mut of_project);
        groups.push(SymbolResultGroup { project: name, first, count });
    }
    (entries, groups)
}

/// Orders project names by their names ignoring case, with [`MISCELLANEOUS_PROJECT`] last.
fn compare_projects(first: &str, second: &str) -> Ordering {
    let first_miscellaneous = first == MISCELLANEOUS_PROJECT;
    let second_miscellaneous = second == MISCELLANEOUS_PROJECT;
    first_miscellaneous.cmp(&second_miscellaneous).then_with(|| first.to_lowercase().cmp(&second.to_lowercase())).then_with(|| first.cmp(second))
}

/// Returns the name of the project that holds `path` in `tree`, or [`MISCELLANEOUS_PROJECT`] when none does.
fn project_name(tree: Option<&SolutionTree>, path: &Path) -> String {
    let Some(tree) = tree else { return MISCELLANEOUS_PROJECT.to_owned() };
    tree.project_of(path).and_then(|id| tree.node(id)).map_or_else(|| MISCELLANEOUS_PROJECT.to_owned(), |node| node.text().to_owned())
}

/// Shows `locations` of `symbol` in the Find Symbol Results window, or says in the status bar why it could not (GODEF-004).
pub(crate) fn show_results(app: &mut App, symbol: String, locations: &[SymbolLocation]) {
    let Some(results) = SymbolResults::global(app) else {
        StatusMessage::set(app, "The Find Symbol Results window is not available.".to_owned());
        return;
    };
    results.update(app, |this, context| this.set_results(symbol, locations, context));
    let (tab_title, title) = (results.read(app).tab_title(), results.read(app).title());
    if let Err(message) = show_with_titles(app, tab_title, title) {
        StatusMessage::set(app, message);
    }
}

/// Runs the `symbol-results.open` command: opens the place of `row`, or the selected place, with the caret before the name (GODEF-014).
///
/// # Errors
///
/// Returns why no place could be opened: no results, no such row, no selection or no document well.
pub(crate) fn open_result(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let results = SymbolResults::global(app).ok_or_else(|| "The Find Symbol Results window is not available.".to_owned())?;
    let row = match arguments.get("row") {
        Some(text) => Some(text.parse::<usize>().map_err(|_| format!("row {text} is not a whole number"))?),
        None => None,
    };
    let entry = results.read(app).entry_to_open(row)?;
    let name =
        SourcePosition { line: entry.start_line, column: Some(entry.start_column) }..SourcePosition { line: entry.end_line, column: Some(entry.end_column) };
    let documents = main_document_well(app).ok_or_else(|| "No document well is open.".to_owned())?;
    open_at_name(&documents, &entry.path, name, app)
}

/// Runs the `symbol-results.toggle-group` command (GODEF-014).
///
/// # Errors
///
/// Returns why the group could not be toggled: no results, no `project` argument or no such group.
pub(crate) fn toggle_group(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let results = SymbolResults::global(app).ok_or_else(|| "The Find Symbol Results window is not available.".to_owned())?;
    let project = arguments.get("project").ok_or_else(|| "project is required".to_owned())?.to_owned();
    results.update(app, |this, context| this.toggle_group(&project, context))
}

/// Runs the `symbol-results.select` command (GODEF-014).
///
/// # Errors
///
/// Returns why the row could not be selected: no results, bad arguments or no such place or group.
pub(crate) fn select_result(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let results = SymbolResults::global(app).ok_or_else(|| "The Find Symbol Results window is not available.".to_owned())?;
    let change = match arguments.get("selection") {
        Some(name) => SelectionChange::from_name(name).ok_or_else(|| format!("{name} is not a selection change"))?,
        None => SelectionChange::Only,
    };
    let row = match arguments.get("row") {
        Some(text) => Some(text.parse::<usize>().map_err(|_| format!("row {text} is not a whole number"))?),
        None => None,
    };
    let group = arguments.get("group").map(str::to_owned);
    results.update(app, |this, context| this.select(row, group.as_deref(), change, context))
}

#[cfg(test)]
#[path = "../tests/unit/symbol_results.rs"]
mod tests;
