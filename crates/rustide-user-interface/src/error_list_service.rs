//! The [`ErrorListService`] type.

use std::{collections::BTreeSet, path::Path, rc::Rc, sync::Arc, time::Duration};

use gpui::{App, AppContext as _, Context, Entity, Global, Subscription, Task};
use rustide_language::DocumentDiagnostics;
use rustide_text::TextSnapshot;
use rustide_workspace::{EntryPlace, EntryProject, EntrySources, ErrorListEntryId, ListedEntry, LiveReport, Severity, SharedErrorList};
use serde_json::{Value, json};

use crate::{
    DocumentEdits, DocumentEditsEvent, ErrorListRows, ErrorListSource, FileAccess, ListRows as _, ListSelection, SelectionChange, Setting, SettingsRegistry,
    SolutionService, StatePart, StateRegistry, drop_in_background,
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
/// - Closing the solution empties the list and ends all runs. A feature stops its work before that; what it adds later is shown.
///
/// A view of the list observes the service ([`ErrorListService::global`]), which notifies when entries were published, when a severity is shown or hidden and
/// when others are selected, and draws [`ErrorListService::rows`] with [`ErrorListService::selection`]. It changes both with commands only.
///
/// The user interface thread never works with the list itself, only with snapshots of it, whose cost does not grow with the number of entries: the entries are
/// in the order of their severity first, so hiding a severity leaves out one range of them.
#[derive(Debug)]
pub struct ErrorListService {
    /// Tells the observers when other entries were published. It comes before `list`, so that it is dropped first.
    _following: Task<()>,
    /// Makes the entries follow what happened in the user interface, while there is something to follow.
    catching_up: Option<Task<()>>,
    /// The list.
    list: SharedErrorList,
    /// The names of the sources.
    sources: BTreeSet<&'static str>,
    /// Whose entries are shown.
    shown_sources: EntrySources,
    /// The entries selected.
    selection: ListSelection<ErrorListRows>,
    /// Tells the observers when a severity is shown or hidden.
    _subscription: Subscription,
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

    /// Returns the entries that are shown, as they were published last, in the order shown.
    pub fn rows(&self, app: &App) -> ErrorListRows {
        ErrorListRows::new(self.list.snapshot(), |severity| SettingsRegistry::get(app, shown_setting(severity)))
    }

    /// Returns which entries are selected (ERRORLIST-025).
    pub const fn selection(&self) -> &ListSelection<ErrorListRows> {
        &self.selection
    }

    /// Shows that `found` is wrong in the open document at `path`, whose text is `snapshot` now, in the place of what was wrong before (DIAG-051). This costs
    /// next to nothing however much was found.
    pub fn report_document(app: &mut App, path: &Path, snapshot: TextSnapshot, found: Arc<DocumentDiagnostics>) {
        let report = LiveReport { snapshot, found, project: only_project_of(app, path) };
        Self::change(app, |this, _| this.list.report_live(path, Some(report)));
    }

    /// Takes away what is shown as wrong in the document at `path`, which was closed: the entries of the builds count again (DIAG-054).
    pub fn close_document(app: &mut App, path: &Path) {
        Self::change(app, |this, _| this.list.report_live(path, None));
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
            // The user waits for it, unlike for places that follow an edit.
            this.catching_up = None;
            this.catch_up(Duration::ZERO, context);
            context.notify();
        });
    }

    /// Empties the list, as closing the solution does (ERRORLIST-036).
    pub(crate) fn clear(app: &mut App) {
        Self::change(app, |this, context| {
            drop_in_background((this.list.clear(), this.selection.clear()), context);
            context.notify();
        });
    }

    /// Selects the entry `id` in the way `change` says (ERRORLIST-025).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: no entry has that id.
    pub(crate) fn select(app: &mut App, id: ErrorListEntryId, change: SelectionChange) -> Result<(), String> {
        Self::global(app).update(app, |this, context| {
            let rows = this.rows(context);
            if rows.snapshot().entry(id).is_none() {
                return Err(format!("The Error List has no entry with the id {id}."));
            }
            let replaced = this.selection.select(&rows, id, change);
            drop_in_background((replaced, rows), context);
            context.notify();
            Ok(())
        })
    }

    /// Selects all entries shown (ERRORLIST-061).
    pub(crate) fn select_all(app: &mut App) {
        Self::global(app).update(app, |this, context| {
            let rows = this.rows(context);
            let replaced = this.selection.select_all(&rows);
            drop_in_background((replaced, rows), context);
            context.notify();
        });
    }

    /// Returns where the entry `id` points to now, or `None` when it names no file.
    pub(crate) fn place_of(app: &App, id: ErrorListEntryId) -> Option<EntryPlace> {
        app.try_global::<MainErrorList>()?.0.read(app).list.current_place(id)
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
            "The Error List: its entries from firstEntry on out of entryCount, in the order shown, each with its id, severity, code, description, project, file, lines and columns counted from 1, tool, source, the address of its documentation and whether it is selected, and withheld, the reason, where the description is not told; the number of errors, warnings and messages; which of these three are shown; the sources whose entries are shown (shownSources); the number of the build the list is of; and whether there were more entries than it keeps.",
            Rc::new(move |reader_app, part| service.read(reader_app).state(part, reader_app)),
        )
    }

    /// Creates the service, with no entries.
    fn new(context: &mut Context<'_, Self>) -> Self {
        let list = SharedErrorList::new();
        let changes = list.changes();
        let following = context.spawn(async move |service, task_context| {
            while changes.recv().await.is_ok() {
                if service.update(task_context, |_, update_context| update_context.notify()).is_err() {
                    break;
                }
            }
        });
        let subscription = context.observe_global::<SettingsRegistry>(|_, observer_context| observer_context.notify());
        Self {
            _following: following,
            catching_up: None,
            list,
            sources: BTreeSet::new(),
            shown_sources: EntrySources::default(),
            selection: ListSelection::default(),
            _subscription: subscription,
        }
    }

    /// Tells the list what happened in the user interface, and makes it follow in the background.
    fn change(app: &mut App, change: impl FnOnce(&mut Self, &mut Context<'_, Self>)) {
        let Some(service) = app.try_global::<MainErrorList>().map(|main| main.0.clone()) else { return };
        service.update(app, |this, context| {
            change(this, context);
            this.catch_up(FOLLOW_DELAY, context);
        });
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
        let positions = (part.start()..rows.row_count()).take(part.count());
        let entries = part.read_items(positions.filter_map(|position| rows.entry_at(position)).map(|listed| self.entry_state(listed, app)));
        json!({
            "entries": entries,
            "entryCount": rows.row_count(),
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
            "isSelected": self.selection.contains(listed.id),
        });
        if let Some((fields, words)) = state.as_object_mut().zip(withheld) {
            fields.insert("withheld".to_owned(), words.into());
        }
        state
    }
}

/// Returns the project of the file at `path`, or `None` when it is in none or in several (DIAG-052).
fn only_project_of(app: &App, path: &Path) -> Option<EntryProject> {
    let tree = SolutionService::main(app)?.read(app).tree()?;
    let projects = tree.projects_of(path);
    let [project] = projects.as_slice() else { return None };
    let project_path = tree.node(*project)?.path()?;
    Some(EntryProject { path: project_path.clone(), name: project_path.file_stem()?.to_string_lossy().into_owned() })
}

/// Makes the entries of `list` follow an edit of their document, a moment later, or puts them back to where they were reported when it was closed without
/// saving (ERRORLIST-033).
fn follow_edits(list: &SharedErrorList, event: DocumentEditsEvent<'_>) {
    match event {
        DocumentEditsEvent::Edited { path, edit, .. } => list.map_through_edit(path, edit.replaced.clone(), edit.new_end),
        // The places of a build are those of the files that it read (ERRORLIST-033).
        DocumentEditsEvent::Saved { .. } => {}
        DocumentEditsEvent::Discarded { path } => list.forget_edits(path),
    }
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
