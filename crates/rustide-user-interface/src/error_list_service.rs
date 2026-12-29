//! The [`ErrorListService`] type.

use std::{
    borrow::Cow,
    collections::{BTreeSet, HashSet},
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Weak},
    time::Duration,
};

use gpui::{App, AppContext as _, ClipboardItem, Context, Entity, Global, Subscription, Task};
use rustide_commands::CommandOrigin;
use rustide_language::DocumentDiagnostics;
use rustide_text::TextSnapshot;
use rustide_workspace::{EntryPlace, EntrySources, ErrorListEntryId, ErrorListSnapshot, ListedEntry, LiveReport, Severity, SharedErrorList, SolutionTree};
use serde_json::{Value, json};

use crate::{
    ColumnSorting, CommandDispatcher, DocumentEdits, DocumentEditsEvent, DocumentEntry, DocumentWell, ERROR_COLUMNS_SETTING, ErrorColumn, ErrorGrouping,
    ErrorListRows, ErrorListSource, ErrorRowKey, FileAccess, FilterValue, ListRows as _, ListScope, ListSelection, ProjectUsedLast, ScopeDocument,
    SelectionChange, Setting, SettingsRegistry, SolutionService, SortDirection, StatePart, StateRegistry,
    clipboard_history::copy_to_clipboard,
    drop_in_background,
    error_filters::{ErrorFilters, FilterChange},
    error_grouping::ERROR_GROUPING_SETTING,
    error_list_arrangement::ErrorListArrangement,
    error_list_column::all_fields,
    error_list_help::help_address,
    error_list_rows::shown_severities,
    error_list_view::{ChosenErrorView, ErrorListShowing, WINDOW_TITLE},
    projects_of_documents::ProjectsOfDocuments,
    tool_window_in_use::ToolWindowInUse,
};

/// How long the edits of documents are collected before the entries follow them.
const FOLLOW_DELAY: Duration = Duration::from_millis(250);

/// Whether the Error List shows errors (ERRORLIST-012).
pub(crate) const SHOW_ERRORS: Setting<bool> = Setting { name: "error-list.show-errors", default: true, description: "Whether the Error List shows errors." };

/// Whether the Error List shows warnings (ERRORLIST-012).
pub(crate) const SHOW_WARNINGS: Setting<bool> =
    Setting { name: "error-list.show-warnings", default: true, description: "Whether the Error List shows warnings." };

/// Whether the Error List shows messages (ERRORLIST-012).
pub(crate) const SHOW_MESSAGES: Setting<bool> =
    Setting { name: "error-list.show-messages", default: true, description: "Whether the Error List shows messages." };

/// The application's Error List service.
struct MainErrorList(Entity<ErrorListService>);

impl Global for MainErrorList {}

/// The entries of the Error List, which of them are selected and which severities are shown, whether or not the window is open (specs/build/error-list.md).
///
/// This is the Error List extension point. Its contract:
///
/// - A feature that finds errors asks once for a source with its own name ([`ErrorListService::source`]) and adds its entries with it, on a thread of its own.
///   It replaces only its own entries, and others never touch them.
/// - An editor that learns what is wrong in its document while the user types tells it with [`ErrorListService::report_document`] each time that it learns
///   something else, on the user interface thread, and ends that with [`ErrorListService::close_document`]. These entries have the source "Live Analysis"
///   (DIAG-050). They are shown a moment later, at most four times a second, and which entries of a build they hide is decided by the list (DIAG-052,
///   DIAG-053).
/// - What a source publishes can be read at once. The window and the state `error-list.entries` show it in the order of ERRORLIST-015.
/// - Places follow the edits of open documents by themselves. The list does that in the background, a moment after the edit.
/// - Closing the solution takes away what the sources added and ends all runs. A feature stops its work before that; what it adds later is shown. What was told
///   of documents that stay open stays (DIAG-051).
///
/// A view of the list observes the service ([`ErrorListService::global`]), which notifies when entries were published, when a severity is shown or hidden and
/// when others are selected, and draws [`ErrorListService::rows`] with [`ErrorListService::selection`]. It changes both with commands only.
///
/// The user interface thread never works with the list itself, only with snapshots of it, whose cost does not grow with the number of entries: the entries are
/// in the order of their severity first, so hiding a severity leaves out one range of them. What else the user chooses to see of them, such as a scope
/// (ERRORLIST-019), is worked out in rounds on a background thread, one at a time (ERRORLIST-040): the rows before stay until a round is done, another choice
/// drops the round under way, and entries that arrive while one runs are taken in by the next.
#[derive(Debug)]
pub struct ErrorListService {
    /// Tells the observers when other entries were published. It comes before `list`, so that it is dropped first.
    _following: Task<()>,
    /// Makes the entries follow what happened in the user interface, while there is something to follow.
    catching_up: Option<Task<()>>,
    /// The list.
    list: SharedErrorList,
    /// The projects of the open documents in which something is wrong.
    projects: ProjectsOfDocuments,
    /// The names of the sources.
    sources: BTreeSet<&'static str>,
    /// Whose entries are shown.
    shown_sources: EntrySources,
    /// The entries selected.
    selection: ListSelection<ErrorListRows>,
    /// The scope (ERRORLIST-019). It is the entire solution each time Rustide starts.
    scope: ListScope,
    /// The text of the search box, as it was typed (ERRORLIST-022).
    search: String,
    /// On whose behalf it was searched for.
    searched_by: CommandOrigin,
    /// The columns that the entries are sorted by, the one that decides first at the front (ERRORLIST-016).
    sortings: Vec<(ErrorColumn, SortDirection)>,
    /// The values of the columns that are hidden (ERRORLIST-020), as the last round had them.
    filters: ErrorFilters,
    /// What the user did to them since, in its order. The next round does it.
    filter_changes: Vec<FilterChange>,
    /// The keys of the groups that are collapsed (ERRORLIST-021).
    collapsed: HashSet<u64>,
    /// Where the entry selected last stands, for when it goes (ERRORLIST-027).
    kept_place: Option<KeptPlace>,
    /// The entry that was selected because it took the place of one that has gone. The next key goes to it instead of on from it (ERRORLIST-027).
    unvisited: Option<ErrorListEntryId>,
    /// The entries whose details are shown (ERRORLIST-029). A round lets go of those that are gone.
    detailed: HashSet<ErrorListEntryId>,
    /// The open documents, once the shell has them.
    documents: Option<Entity<DocumentWell>>,
    /// The file of the active document when the documents were looked at last.
    active_path: Option<PathBuf>,
    /// The open documents when the scope asked for them last.
    open: Vec<ScopeDocument>,
    /// The tree of the solution when the scope asked for it last, to see whether it is another one now.
    tree_seen: Option<Weak<SolutionTree>>,
    /// The severities and the columns shown and the grouping when the settings were looked at last.
    shown_seen: ([Option<Severity>; 3], Vec<ErrorColumn>, ErrorGrouping),
    /// The rows that the last round came to, or `None` while the severities alone decide what is shown.
    arranged: Option<ErrorListRows>,
    /// The title of the window with these rows.
    title: String,
    /// The round that runs.
    round: Option<Task<()>>,
    /// Whether the entries have changed since the round that runs took them.
    is_round_outdated: bool,
    /// Follow the settings, and once the shell has them the documents, the solution and where the user works.
    subscriptions: Vec<Subscription>,
}

/// Where the entry selected last stood when the rows were looked at last.
#[derive(Debug, Clone, Copy)]
struct KeptPlace {
    /// The entry.
    entry: ErrorListEntryId,
    /// The position of its row.
    position: usize,
    /// Whether it was found while typing.
    is_live: bool,
}

impl ErrorListService {
    /// Returns the source `name` of the entries that a feature adds.
    ///
    /// # Errors
    ///
    /// Returns the name when a feature has that source already.
    pub fn source(app: &mut App, name: &'static str) -> Result<ErrorListSource, &'static str> {
        Self::global(app).update(app, |this, _| if this.sources.insert(name) { Ok(ErrorListSource::new(name, this.list.clone())) } else { Err(name) })
    }

    /// Returns the service of `app`, for a view that shows the list.
    pub fn global(app: &mut App) -> Entity<Self> {
        if let Some(main) = app.try_global::<MainErrorList>() {
            return main.0.clone();
        }
        let service = app.new(Self::new);
        app.set_global(MainErrorList(service.clone()));
        DocumentEdits::follow(app, Rc::new(|event, follower_app| Self::change(follower_app, |this, _| follow_edits(&this.list, event))));
        service
    }

    /// Returns the entries that are shown, in the order shown: as they were published last, or as the last round had them.
    pub fn rows(&self, app: &App) -> ErrorListRows {
        self.arranged.clone().unwrap_or_else(|| plain_rows(self.list.snapshot(), app))
    }

    /// Returns the scope (ERRORLIST-019).
    pub const fn scope(&self) -> ListScope {
        self.scope
    }

    /// Returns the title of the window, which names the scope of the rows that there are now (ERRORLIST-019).
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Chooses `scope`.
    pub(crate) fn set_scope(app: &mut App, scope: ListScope) {
        Self::global(app).update(app, |this, context| {
            if this.scope != scope {
                this.scope = scope;
                this.arrange_afresh(context);
            }
        });
    }

    /// Returns the text of the search box.
    pub fn search(&self) -> &str {
        &self.search
    }

    /// Returns whether Clear All Filters has something to take back: a scope, a search, the filter of a column or a hidden severity (ERRORLIST-020).
    pub fn has_filters_to_clear(&self, app: &App) -> bool {
        !self.is_unfiltered() || shown_now(app).contains(&None)
    }

    /// Shows only the entries with `text` in a column shown, on behalf of whoever runs this. An empty one shows all.
    pub(crate) fn set_search(app: &mut App, text: &str) {
        Self::global(app).update(app, |this, context| {
            let origin = CommandDispatcher::origin(context);
            if this.search != text || this.searched_by != origin {
                text.clone_into(&mut this.search);
                this.searched_by = origin;
                this.arrange_afresh(context);
            }
        });
    }

    /// Returns the columns that the entries are sorted by, the one that decides first at the front (ERRORLIST-016).
    pub fn sortings(&self) -> Vec<ColumnSorting> {
        self.sortings.iter().map(|(column, direction)| ColumnSorting { column: column.id(), direction: *direction }).collect()
    }

    /// Returns the columns that the entries are sorted by, as automation shows them.
    pub fn sorting_state(&self) -> Value {
        self.sortings.iter().map(|(column, direction)| json!({ "column": column.id(), "direction": direction.name() })).collect()
    }

    /// Sorts the entries by `column`, or no longer by it when `direction` is `None`. `is_added` keeps the other columns that they are sorted by, before it.
    pub(crate) fn sort(app: &mut App, column: ErrorColumn, direction: Option<SortDirection>, is_added: bool) {
        Self::global(app).update(app, |this, context| {
            let mut sortings = if is_added { this.sortings.clone() } else { Vec::new() };
            let known = sortings.iter().position(|(sorted, _)| *sorted == column);
            match (known, direction) {
                (Some(index), Some(next)) => {
                    if let Some((_, current)) = sortings.get_mut(index) {
                        *current = next;
                    }
                }
                (Some(index), None) => {
                    sortings.remove(index);
                }
                (None, Some(next)) => sortings.push((column, next)),
                (None, None) => {}
            }
            if this.sortings != sortings {
                this.sortings = sortings;
                this.arrange_afresh(context);
            }
        });
    }

    /// Shows every entry again: of the entire solution, whatever its text and its severity (ERRORLIST-020).
    pub(crate) fn clear_filters(app: &mut App) {
        for severity in [Severity::Error, Severity::Warning, Severity::Message] {
            SettingsRegistry::set(app, shown_setting(severity), true);
        }
        Self::set_scope(app, ListScope::EntireSolution);
        Self::set_search(app, "");
        Self::global(app).update(app, |this, context| {
            this.filter_changes.clear();
            if !mem::take(&mut this.filters).is_empty() || this.round.is_some() {
                this.arrange_afresh(context);
            }
        });
    }

    /// Shows or hides the entries with `value` in `column`, or all that there are when it is `None` (ERRORLIST-020).
    ///
    /// # Errors
    ///
    /// Returns that no entry has the value.
    pub(crate) fn set_column_filter(app: &mut App, column: ErrorColumn, value: Option<String>, is_shown: bool) -> Result<(), String> {
        Self::global(app).update(app, |this, context| {
            if let Some(text) = &value {
                let is_known = |entries: &[ListedEntry]| entries.iter().any(|listed| column.text(listed) == text.as_str());
                if !this.filters.hides_value(column, text) && !is_known(this.list.snapshot().entries()) {
                    return Err(format!("No entry has the value \"{text}\" in the column \"{}\".", column.id()));
                }
            }
            this.filter_changes.push(FilterChange { column, value, is_shown });
            this.arrange_afresh(context);
            Ok(())
        })
    }

    /// Returns the column that the entries are grouped by, if any (ERRORLIST-021).
    pub fn grouping(app: &App) -> ErrorGrouping {
        SettingsRegistry::get(app, &ERROR_GROUPING_SETTING)
    }

    /// Returns the ids of the columns of which something is hidden, left to right (ERRORLIST-020).
    pub fn filtered_columns(&self) -> Vec<&'static str> {
        self.filters.columns().map(ErrorColumn::id).collect()
    }

    /// Returns whether something of `column` is hidden.
    pub fn is_filtered(&self, column: ErrorColumn) -> bool {
        self.filters.columns().any(|filtered| filtered == column)
    }

    /// Works out in the background which values the entries have in `column`, for the list in which the user hides them (ERRORLIST-020).
    pub fn filter_values(&self, column: ErrorColumn, app: &App) -> Task<Vec<FilterValue>> {
        let (snapshot, filters) = (self.list.snapshot(), self.filters.clone());
        app.background_executor().spawn(async move { filters.values(column, &snapshot) })
    }

    /// Makes the scope follow `documents`, the open solution and where the user works.
    pub(crate) fn follow_documents(app: &mut App, documents: &Entity<DocumentWell>) {
        Self::global(app).update(app, |service, context| {
            service.documents = Some(documents.clone());
            service.subscriptions.push(context.observe(documents, |this, _, observer_context| this.follow_open_documents(observer_context)));
            service.subscriptions.push(context.observe_global::<ProjectUsedLast>(|this, observer_context| {
                if this.scope == ListScope::CurrentProject {
                    this.arrange_afresh(observer_context);
                }
            }));
            service.subscriptions.push(context.observe_global::<ToolWindowInUse>(|_, observer_context| {
                if ToolWindowInUse::current(observer_context).is_none() {
                    ProjectUsedLast::use_document(observer_context);
                }
            }));
            if let Some(solution) = SolutionService::main(context) {
                service.subscriptions.push(context.observe(&solution, |this, _, observer_context| this.follow_solution(observer_context)));
            }
        });
    }

    /// Returns which entries are selected (ERRORLIST-025).
    pub const fn selection(&self) -> &ListSelection<ErrorListRows> {
        &self.selection
    }

    /// Shows that `found` is wrong in the open document at `path`, whose text is `snapshot` now, in the place of what was wrong before (DIAG-051). This costs
    /// next to nothing however much was found, and however many projects the solution has while its tree stays the same.
    pub fn report_document(app: &mut App, path: &Path, snapshot: TextSnapshot, found: Arc<DocumentDiagnostics>) {
        Self::change(app, |this, context| {
            let tree = SolutionService::main(context).and_then(|solution| solution.read(context).tree());
            let project = tree.and_then(|current| this.projects.only_project_of(path, &current));
            this.list.report_live(path, Some(LiveReport { snapshot, found, project }));
        });
    }

    /// Takes away what is shown as wrong in the document at `path`, which was closed: the entries of the builds count again (DIAG-054).
    pub fn close_document(app: &mut App, path: &Path) {
        Self::change(app, |this, _| {
            this.projects.forget(path);
            this.list.report_live(path, None);
        });
    }

    /// Returns whose entries are shown.
    pub const fn shown_sources(&self) -> EntrySources {
        self.shown_sources
    }

    /// Shows the entries of `sources` from now on (DIAG-055).
    pub(crate) fn show_sources(app: &mut App, sources: EntrySources) {
        Self::global(app).update(app, |this, context| {
            this.shown_sources = sources;
            this.list.show_sources(sources);
            this.catch_up_at_once(context);
            context.notify();
        });
    }

    /// Empties the list, as closing the solution does (ERRORLIST-036), except for what is wrong in documents that stay open (DIAG-051).
    pub(crate) fn clear(app: &mut App) {
        Self::change(app, |this, context| {
            // Until it is worked out what is shown of the entries that stay, none are: those that the user has hidden must not show in between.
            let nothing = plain_rows(ErrorListSnapshot::default(), context);
            drop_in_background((this.list.clear(), this.selection.clear(), this.arranged.replace(nothing)), context);
            (this.kept_place, this.unvisited) = (None, None);
            this.arrange_afresh(context);
            this.catch_up_at_once(context);
        });
    }

    /// Selects the entry `id` in the way `change` says (ERRORLIST-025).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: no entry has that id.
    pub(crate) fn select(app: &mut App, id: ErrorListEntryId, change: SelectionChange) -> Result<(), String> {
        Self::global(app).update(app, |this, context| {
            if this.list.snapshot().entry(id).is_none() {
                return Err(unknown_entry(id));
            }
            this.select_row(ErrorRowKey::Entry(id), change, context);
            Ok(())
        })
    }

    /// Selects the row of the group that commands call `identity` in the way `change` says (ERRORLIST-021).
    ///
    /// # Errors
    ///
    /// Returns that there is no such group.
    pub(crate) fn select_group(app: &mut App, identity: &str, change: SelectionChange) -> Result<(), String> {
        Self::global(app).update(app, |this, context| {
            let key = this.group_key(identity, context)?;
            this.select_row(ErrorRowKey::Group(key), change, context);
            Ok(())
        })
    }

    /// Selects the row `key` in the way `change` says.
    fn select_row(&mut self, key: ErrorRowKey, change: SelectionChange, context: &mut Context<'_, Self>) {
        let rows = self.rows(context);
        let replaced = self.selection.select(&rows, key, change);
        drop_in_background((replaced, rows), context);
        self.unvisited = None;
        self.follow_selected(context);
        context.notify();
    }

    /// Takes note of where the entry selected last stands. When it was found while typing and has gone, and nothing else is selected, this selects the entry
    /// that has taken its place, or the last one when there is none below (ERRORLIST-027). It is called whenever there are other rows.
    fn follow_selected(&mut self, context: &mut Context<'_, Self>) {
        let rows = self.rows(context);
        if let Some(key) = self.selection.current(&rows) {
            self.kept_place = rows.position(key).and_then(|position| {
                let listed = rows.entry_at(position)?;
                Some(KeptPlace { entry: listed.id, position, is_live: listed.is_live() })
            });
        } else if let Some(gone) = self.kept_place.take().filter(|kept| kept.is_live && rows.snapshot().entry(kept.entry).is_none())
            && !self.selection.keys().any(|key| rows.position(key).is_some())
        {
            let entry_in = |position: usize| Some((rows.entry_at(position)?, position));
            let below = (gone.position..rows.row_count()).find_map(entry_in);
            let in_its_place = below.or_else(|| (0..gone.position.min(rows.row_count())).rev().find_map(entry_in));
            if let Some((listed, position)) = in_its_place {
                self.kept_place = Some(KeptPlace { entry: listed.id, position, is_live: listed.is_live() });
                self.unvisited = Some(listed.id);
                let replaced = self.selection.select(&rows, ErrorRowKey::Entry(listed.id), SelectionChange::Only);
                drop_in_background(replaced, context);
            }
        }
        drop_in_background(rows, context);
    }

    /// Returns the key of the group that commands call `identity`, or that there is none.
    fn group_key(&self, identity: &str, app: &App) -> Result<u64, String> {
        let rows = self.rows(app);
        let group = rows.groups().iter().find(|group| group.identity == identity);
        group.map(|known| known.key).ok_or_else(|| format!("The Error List has no group called \"{identity}\"."))
    }

    /// Collapses the group that commands call `identity`, or expands it (ERRORLIST-021).
    ///
    /// # Errors
    ///
    /// Returns that there is no such group.
    pub(crate) fn toggle_group(app: &mut App, identity: &str) -> Result<(), String> {
        Self::global(app).update(app, |this, context| {
            let key = this.group_key(identity, context)?;
            if !this.collapsed.remove(&key) {
                this.collapsed.insert(key);
            }
            this.arrange_afresh(context);
            Ok(())
        })
    }

    /// Shows the details of the entry `id` below its row, or hides them (ERRORLIST-029).
    ///
    /// # Errors
    ///
    /// Returns that no entry has the id, that it has nothing more to show, or why its description is not told to whoever runs this.
    pub(crate) fn toggle_details(app: &mut App, id: ErrorListEntryId) -> Result<(), String> {
        Self::global(app).update(app, |this, context| {
            let snapshot = this.list.snapshot();
            let listed = snapshot.entry(id).ok_or_else(|| unknown_entry(id))?;
            // Whether there are details tells something of the description.
            if let Some(reason) = Self::withheld_description(listed, context) {
                return Err(reason);
            }
            if !listed.entry.has_explanation() {
                return Err("The entry has no more to show than its row does.".to_owned());
            }
            if !this.detailed.remove(&id) {
                this.detailed.insert(id);
            }
            this.arrange_afresh(context);
            Ok(())
        })
    }

    /// Selects all entries shown (ERRORLIST-061).
    pub(crate) fn select_all(app: &mut App) {
        Self::global(app).update(app, |this, context| {
            let rows = this.rows(context);
            let replaced = this.selection.select_all(&rows);
            drop_in_background((replaced, rows), context);
            this.unvisited = None;
            this.follow_selected(context);
            context.notify();
        });
    }

    /// Returns where the entry `id` points to now, or `None` when it names no file.
    pub(crate) fn place_of(app: &App, id: ErrorListEntryId) -> Option<EntryPlace> {
        app.try_global::<MainErrorList>()?.0.read(app).list.current_place(id)
    }

    /// Returns whether entries were selected last, some of which may be gone since.
    pub(crate) fn has_selected(app: &App) -> bool {
        Self::global_if_any(app).is_some_and(|service| service.read(app).selection.count() > 0)
    }

    /// Returns the entry selected last, when it still is and is shown.
    pub(crate) fn current_entry(app: &App) -> Option<ErrorListEntryId> {
        let service = Self::global_if_any(app)?.read(app);
        service.selection.current_selected(&service.rows(app))?.entry()
    }

    /// Returns the entry shown after the one selected last, or before it unless `is_forward`, that has a place. Without one selected it is the first or the
    /// last of them. When that one was selected only because it took the place of an entry that has gone, it is itself the next one. `None` means that there
    /// is no further one (ERRORLIST-027).
    pub(crate) fn entry_beside(app: &App, is_forward: bool) -> Option<ErrorListEntryId> {
        let service = Self::global_if_any(app)?.read(app);
        let rows = service.rows(app);
        let from = service.selection.current(&rows).and_then(|key| rows.position(key));
        let with_place = |position: usize| rows.entry_at(position).filter(|listed| listed.entry.place.is_some()).map(|listed| listed.id);
        if is_forward {
            let is_unvisited = from.and_then(|position| rows.entry_at(position)).is_some_and(|listed| service.unvisited == Some(listed.id));
            (from.map_or(0, |position| position.saturating_add(usize::from(!is_unvisited)))..rows.row_count()).find_map(with_place)
        } else {
            (0..from.unwrap_or_else(|| rows.row_count())).rev().find_map(with_place)
        }
    }

    /// Copies the selected entries that are shown, one line each, with the visible columns behind tabs, under a line with the headings when there are several
    /// (ERRORLIST-045).
    ///
    /// # Errors
    ///
    /// Returns that none is selected.
    pub(crate) fn copy_selected(app: &App) -> Result<(), String> {
        let service = Self::global_if_any(app).ok_or_else(|| NOTHING_SELECTED.to_owned())?.read(app);
        let (rows, columns) = (service.rows(app), columns_now(app));
        let line = |position: usize| {
            let listed = rows.entry_at(position)?;
            let cell = |column: &ErrorColumn| in_one_cell(&if *column == ErrorColumn::Description { told(listed, app) } else { column.text(listed) });
            Some(columns.iter().map(cell).collect::<Vec<_>>().join("\t"))
        };
        let mut lines: Vec<String> = service.selection.positions(&rows).into_iter().filter_map(line).collect();
        if lines.is_empty() {
            return Err(NOTHING_SELECTED.to_owned());
        }
        if lines.len() > 1 {
            lines.insert(0, columns.iter().map(|column| column.label()).collect::<Vec<_>>().join("\t"));
        }
        copy_to_clipboard(ClipboardItem::new_string(lines.join("\n")), app);
        Ok(())
    }

    /// Copies all that is known of the entry `id`, in one line (ERRORLIST-045).
    ///
    /// # Errors
    ///
    /// Returns that no entry has the id.
    pub(crate) fn copy_row(app: &App, id: ErrorListEntryId) -> Result<(), String> {
        let rows = Self::global_if_any(app).ok_or_else(|| unknown_entry(id))?.read(app).rows(app);
        let listed = rows.snapshot().entry(id).ok_or_else(|| unknown_entry(id))?;
        let fields: Vec<String> = all_fields(listed, &told(listed, app)).iter().map(|field| in_one_cell(field)).collect();
        copy_to_clipboard(ClipboardItem::new_string(fields.join("\t")), app);
        Ok(())
    }

    /// Returns the address of the page about the code of the entry `id` (ERRORLIST-030).
    ///
    /// # Errors
    ///
    /// Returns that no entry has the id, or that there is no page.
    pub(crate) fn help_address_of(app: &App, id: ErrorListEntryId) -> Result<String, String> {
        let snapshot = Self::global_if_any(app).ok_or_else(|| unknown_entry(id))?.read(app).list.snapshot();
        let listed = snapshot.entry(id).ok_or_else(|| unknown_entry(id))?;
        help_address(&listed.entry).ok_or_else(|| "No documentation page is known for this entry.".to_owned())
    }

    /// Returns whether a page about the code of `listed` is known, so that the code is a link (ERRORLIST-030).
    pub fn has_help(listed: &ListedEntry) -> bool {
        help_address(&listed.entry).is_some()
    }

    /// Returns the service, if the program has it.
    fn global_if_any(app: &App) -> Option<&Entity<Self>> {
        app.try_global::<MainErrorList>().map(|list| &list.0)
    }

    /// Registers the long state `error-list.entries` (ERRORLIST-060).
    ///
    /// # Errors
    ///
    /// Returns the identifier when the state is already registered.
    pub(crate) fn register_state(app: &mut App) -> Result<(), &'static str> {
        let service = Self::global(app);
        StateRegistry::register_long(
            app,
            "error-list.entries",
            "The Error List: its entries from firstEntry on out of entryCount, in the order shown, each with its id, severity, code, description, project, file, lines and columns counted from 1, tool, source, the address of its documentation and whether it is selected, isShowingDetails where the entry came with an explanation, whether that stands below the row, and withheld, the reason, where the description is not told; the number of errors, warnings and messages; which of these three are shown; the sources whose entries are shown (shownSources); the scope; the text of the search box; the columns of which some values are hidden (filters); the columns that the entries are sorted by with their directions (sorting), the one that decides first at the front; the column that they are grouped by (grouping) or null, whose collapsed groups keep their entries here; whether another choice of what is shown is still being worked out (isArranging), until which the entries are those from before; the number of the build the list is of; and whether there were more entries than it keeps.",
            Rc::new(move |reader_app, part| service.read(reader_app).state(part, reader_app)),
        )
    }

    /// Creates the service, with no entries.
    fn new(context: &mut Context<'_, Self>) -> Self {
        let list = SharedErrorList::new();
        let changes = list.changes();
        let following = context.spawn(async move |service, task_context| {
            while changes.recv().await.is_ok() {
                if service.update(task_context, Self::follow_entries).is_err() {
                    break;
                }
            }
        });
        let subscription = context.observe_global::<SettingsRegistry>(Self::follow_settings);
        Self {
            _following: following,
            catching_up: None,
            list,
            projects: ProjectsOfDocuments::default(),
            sources: BTreeSet::new(),
            shown_sources: EntrySources::default(),
            selection: ListSelection::default(),
            scope: ListScope::default(),
            search: String::new(),
            searched_by: CommandOrigin::User,
            sortings: Vec::new(),
            filters: ErrorFilters::default(),
            filter_changes: Vec::new(),
            collapsed: HashSet::new(),
            kept_place: None,
            unvisited: None,
            detailed: HashSet::new(),
            documents: None,
            active_path: None,
            open: Vec::new(),
            tree_seen: None,
            shown_seen: (shown_now(context), columns_now(context), SettingsRegistry::get(context, &ERROR_GROUPING_SETTING)),
            arranged: None,
            title: WINDOW_TITLE.to_owned(),
            round: None,
            is_round_outdated: false,
            subscriptions: vec![subscription],
        }
    }

    /// Returns whether the severities alone decide what is shown, for which nothing has to be worked out.
    fn is_plain(&self) -> bool {
        self.is_unfiltered() && self.sortings.is_empty() && self.detailed.is_empty() && self.shown_seen.2.column().is_none()
    }

    /// Returns whether nothing but the severities narrows the list.
    fn is_unfiltered(&self) -> bool {
        self.scope == ListScope::EntireSolution && self.search.is_empty() && self.filters.is_empty() && self.filter_changes.is_empty()
    }

    /// Shows the entries that were published.
    fn follow_entries(&mut self, context: &mut Context<'_, Self>) {
        if self.is_plain() {
            self.follow_selected(context);
            context.notify();
        } else if self.round.is_some() {
            self.is_round_outdated = true;
        } else {
            self.start_round(context);
        }
    }

    /// Shows or hides the severities as the settings say, and searches the columns that they show.
    fn follow_settings(&mut self, context: &mut Context<'_, Self>) {
        let now = (shown_now(context), columns_now(context), SettingsRegistry::get(context, &ERROR_GROUPING_SETTING));
        if self.shown_seen != now {
            self.shown_seen = now;
            self.arrange_afresh(context);
        }
    }

    /// Takes note of the document that is used, and shows other entries when the scope means other documents now.
    fn follow_open_documents(&mut self, context: &mut Context<'_, Self>) {
        let Some(documents) = self.documents.clone() else { return };
        let active = documents.read(context).active().map(|entry: &DocumentEntry| entry.path().to_path_buf());
        if active != self.active_path {
            if active.is_some() {
                ProjectUsedLast::use_document(context);
            }
            self.active_path = active;
        }
        if !self.is_plain() && ScopeDocument::open_in(&documents, context) != self.open {
            self.arrange_afresh(context);
        }
    }

    /// Shows other entries when the solution has another tree and the scope asks for it.
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        if self.scope != ListScope::CurrentProject {
            return;
        }
        let tree = SolutionService::main(context).and_then(|solution| solution.read(context).tree());
        if tree.as_ref().map(Arc::as_ptr) != self.tree_seen.as_ref().map(Weak::as_ptr) {
            self.arrange_afresh(context);
        }
    }

    /// Works out what is shown again because the user chose something else, which drops the round under way.
    fn arrange_afresh(&mut self, context: &mut Context<'_, Self>) {
        self.round = None;
        if self.is_plain() {
            drop_in_background(self.arranged.take(), context);
            WINDOW_TITLE.clone_into(&mut self.title);
            self.follow_selected(context);
        } else {
            self.start_round(context);
        }
        context.notify();
    }

    /// Starts a round in the background that works out what is shown of the entries.
    ///
    /// What the user chose to see is read once whoever runs this has ended: closing a solution does, while the solution cannot be read (ERRORLIST-036).
    fn start_round(&mut self, context: &mut Context<'_, Self>) {
        self.round = Some(context.spawn(async move |service, task_context| {
            let started = service.update(task_context, |this, update_context| {
                this.is_round_outdated = false;
                (this.list.snapshot(), this.chosen_view(update_context), this.filter_changes.clone())
            });
            let Ok((snapshot, mut chosen, changes)) = started else { return };
            let working = task_context.background_spawn(async move {
                for change in changes {
                    chosen.showing.filters.apply(change, &snapshot);
                }
                let (title, shown, view) = (chosen.title(), chosen.showing.shown, chosen.resolve());
                let arrangement = Arc::new(ErrorListArrangement::new(&snapshot, &view));
                (title, ErrorListRows::arranged(snapshot, shown, arrangement), view.showing.filters)
            });
            let (title, rows, filters) = working.await;
            let applied = service.update(task_context, |this, update_context| {
                this.round = None;
                // Another choice would have dropped this round, so these are the changes that it has made.
                this.filter_changes.clear();
                this.filters = filters;
                this.title = title;
                let listed = this.list.snapshot();
                this.detailed.retain(|id| listed.entry(*id).is_some());
                let shown = (!this.is_plain()).then_some(rows);
                drop_in_background(mem::replace(&mut this.arranged, shown), update_context);
                this.follow_selected(update_context);
                if this.is_round_outdated {
                    this.start_round(update_context);
                }
                update_context.notify();
            });
            if applied.is_err() {
                tracing::debug!("the Error List was gone before its entries were arranged");
            }
        }));
    }

    /// Returns what the user chose to see, as it is now.
    fn chosen_view(&mut self, context: &Context<'_, Self>) -> ChosenErrorView {
        let documents = self.documents.as_ref().map_or_else(Vec::new, |open| ScopeDocument::open_in(open, context));
        self.open.clone_from(&documents);
        let tree = SolutionService::main(context).and_then(|solution| solution.read(context).tree());
        self.tree_seen = tree.as_ref().map(Arc::downgrade);
        let selected_project = ProjectUsedLast::of_selected_item(context).map(Path::to_path_buf);
        let check = FileAccess::of(context, self.searched_by).for_listed_texts(context);
        let showing = ErrorListShowing {
            shown: shown_now(context),
            search: self.search.to_lowercase(),
            is_told: Box::new(move |path| check(path).is_ok()),
            columns: columns_now(context),
            filters: self.filters.clone(),
            grouping: SettingsRegistry::get(context, &ERROR_GROUPING_SETTING),
            collapsed: self.collapsed.clone(),
            detailed: self.detailed.clone(),
            sortings: self.sortings.clone(),
        };
        ChosenErrorView { scope: self.scope, documents, tree, selected_project, showing }
    }

    /// Tells the list what happened in the user interface, and makes it follow in the background.
    fn change(app: &mut App, change: impl FnOnce(&mut Self, &mut Context<'_, Self>)) {
        let Some(service) = app.try_global::<MainErrorList>().map(|main| main.0.clone()) else { return };
        service.update(app, |this, context| {
            change(this, context);
            this.catch_up(FOLLOW_DELAY, context);
        });
    }

    /// Makes the entries follow what is pending now, because the user waits for it, unlike for places that follow an edit.
    fn catch_up_at_once(&mut self, context: &mut Context<'_, Self>) {
        self.catching_up = None;
        self.catch_up(Duration::ZERO, context);
    }

    /// Makes the entries follow what is pending after `delay`, unless that is under way.
    fn catch_up(&mut self, delay: Duration, context: &mut Context<'_, Self>) {
        if self.catching_up.is_some() || !self.list.has_pending_changes() {
            return;
        }
        let list = self.list.clone();
        self.catching_up = Some(context.spawn(async move |service, task_context| {
            task_context.background_executor().timer(delay).await;
            task_context.background_spawn(async move { list.publish_pending_changes() }).await;
            let caught_up = service.update(task_context, |this, update_context| {
                this.catching_up = None;
                this.catch_up(FOLLOW_DELAY, update_context);
            });
            if caught_up.is_err() {
                tracing::debug!("the Error List was gone before its entries followed the edits");
            }
        }));
    }

    /// Returns the entries in `part` of those shown, what is selected and what is hidden. The work for it depends on the number of those entries only
    /// (LONGSTATE-030).
    fn state(&self, part: StatePart, app: &App) -> Value {
        let rows = self.rows(app);
        let snapshot = rows.snapshot();
        // Until the entries of other sources are published, those shown are the ones from before (ERRORLIST-060).
        let is_arranging = self.round.is_some() || snapshot.sources() != self.shown_sources;
        let positions = (part.start()..rows.entry_count()).take(part.count());
        let entries = part.read_items(positions.filter_map(|position| rows.listed_entry(position)).map(|listed| self.entry_state(listed, app)));
        json!({
            "entries": entries,
            "entryCount": rows.entry_count(),
            "firstEntry": part.start(),
            "counts": {
                "errors": count_state(&rows, Severity::Error),
                "warnings": count_state(&rows, Severity::Warning),
                "messages": count_state(&rows, Severity::Message),
            },
            "showsErrors": rows.shows(Severity::Error),
            "showsWarnings": rows.shows(Severity::Warning),
            "showsMessages": rows.shows(Severity::Message),
            "shownSources": self.shown_sources.name(),
            "scope": self.scope.name(),
            "search": self.search,
            "filters": self.filtered_columns(),
            "sorting": self.sorting_state(),
            "grouping": self.shown_seen.2.column().map(ErrorColumn::id),
            "isArranging": is_arranging,
            "buildNumber": snapshot.run_number(),
            "hasLeftOutEntries": snapshot.left_out_count() > 0,
        })
    }

    /// Returns why the description of `listed` is not told to whoever reads it now: it is about a file in a closed folder and can hold words of it
    /// (MCPOPTIONS-054). `None` means that it is told.
    pub fn withheld_description(listed: &ListedEntry, app: &App) -> Option<String> {
        FileAccess::now(app).check_listed_text(app, &listed.entry.place.as_ref()?.path).err()
    }

    /// Returns what automation shows of `listed`.
    fn entry_state(&self, listed: &ListedEntry, app: &App) -> Value {
        let entry = &listed.entry;
        let withheld = Self::withheld_description(listed, app);
        let place = entry.place.as_ref();
        let (start, end) = (place.and_then(|known| known.start), place.and_then(|known| known.end));
        let mut state = json!({
            "id": listed.id.get(),
            "severity": severity_name(entry.severity),
            "code": entry.code,
            "description": withheld.is_none().then_some(&entry.description),
            "project": entry.project.as_ref().map(|project| &project.name),
            "file": place.map(|known| known.path.display().to_string()),
            "line": start.map(|position| position.line),
            "column": start.and_then(|position| position.column),
            "endLine": end.map(|position| position.line),
            "endColumn": end.and_then(|position| position.column),
            "tool": entry.tool,
            "source": listed.source,
            "helpAddress": entry.help_address,
            "isSelected": self.selection.contains(ErrorRowKey::Entry(listed.id)),
        });
        if let Some(fields) = state.as_object_mut() {
            if let Some(words) = withheld {
                fields.insert("withheld".to_owned(), words.into());
            } else if entry.has_explanation() {
                fields.insert("isShowingDetails".to_owned(), self.detailed.contains(&listed.id).into());
            }
        }
        state
    }
}

/// Returns the rows of `snapshot` while the severities alone decide which entries are shown.
fn plain_rows(snapshot: ErrorListSnapshot, app: &App) -> ErrorListRows {
    let has_further_lines = columns_now(app).contains(&ErrorColumn::Description);
    ErrorListRows::new(snapshot, has_further_lines, |severity| SettingsRegistry::get(app, shown_setting(severity)))
}

/// Makes the entries of `list` follow an edit of their document, a moment later, or puts them back to where they were reported when it was closed without
/// saving (ERRORLIST-033).
fn follow_edits(list: &SharedErrorList, event: DocumentEditsEvent<'_>) {
    match event {
        DocumentEditsEvent::Edited { path, edit, .. } => list.map_through_edit(path, edit.clone()),
        // The places of a build are those of the files that it read (ERRORLIST-033).
        DocumentEditsEvent::Saved { .. } => {}
        DocumentEditsEvent::Discarded { path } => list.forget_edits(path),
    }
}

/// Why a command does nothing that acts on what is selected.
pub(crate) const NOTHING_SELECTED: &str = "No entry is selected.";

/// Returns why nothing is done with the entry `id`, which there is not.
fn unknown_entry(id: ErrorListEntryId) -> String {
    format!("The Error List has no entry with the id {id}.")
}

/// Returns the description of `listed`, or what stands in its place for somebody who is not told it (MCPOPTIONS-054).
fn told<'list>(listed: &'list ListedEntry, app: &App) -> Cow<'list, str> {
    ErrorListService::withheld_description(listed, app).map_or(Cow::Borrowed(&listed.entry.description), Cow::Owned)
}

/// Returns `text` as one cell of a line whose cells tabs divide: a line break or a tab in it is a space.
fn in_one_cell(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ")
}

/// Returns the severities that the settings show, in the order of their entries.
fn shown_now(app: &App) -> [Option<Severity>; 3] {
    shown_severities(|severity| SettingsRegistry::get(app, shown_setting(severity)))
}

/// Returns the columns that the settings show, left to right.
fn columns_now(app: &App) -> Vec<ErrorColumn> {
    ErrorColumn::shown(&SettingsRegistry::get(app, &ERROR_COLUMNS_SETTING))
}

/// Returns what automation calls `severity`.
pub const fn severity_name(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Message => "message",
    }
}

/// Returns the setting that says whether entries of `severity` are shown.
pub(crate) const fn shown_setting(severity: Severity) -> &'static Setting<bool> {
    match severity {
        Severity::Error => &SHOW_ERRORS,
        Severity::Warning => &SHOW_WARNINGS,
        Severity::Message => &SHOW_MESSAGES,
    }
}

/// Returns the number of entries of `severity` as its button shows it: those that the filters leave, hiding the severity included, and all (ERRORLIST-011).
fn count_state(rows: &ErrorListRows, severity: Severity) -> Value {
    json!({ "shown": rows.shown_count(severity), "total": rows.snapshot().count(severity) })
}
