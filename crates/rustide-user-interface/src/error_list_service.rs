//! The [`ErrorListService`] type.

use std::{collections::BTreeSet, ops::Range, path::Path, rc::Rc, time::Duration};

use gpui::{App, AppContext as _, Context, Entity, Global, Subscription, Task};
use rustide_text::TextPosition;
use rustide_workspace::{EntryPlace, ErrorListEntryId, ErrorListSnapshot, ListedEntry, Severity, SharedErrorList};
use serde_json::{Value, json};

use crate::{ErrorListSource, Setting, SettingsRegistry, StatePart, StateRegistry, drop_in_background};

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

/// The entries of the Error List, which of them is selected and which severities are shown, whether or not the window is open (specs/build/error-list.md).
///
/// This is the Error List extension point. Its contract:
///
/// - A feature that finds errors asks once for a source with its own name ([`ErrorListService::source`]) and adds its entries with it, on a thread of its own.
///   It replaces only its own entries, and others never touch them.
/// - What a source publishes can be read at once. The window and the state `error-list.entries` show it in the order of ERRORLIST-015.
/// - Places follow the edits of open documents by themselves. The list does that in the background, a moment after the edit.
/// - Closing the solution empties the list and ends all runs. A feature stops its work before that; what it adds later is shown.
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
    /// The entry selected last. It may be gone, and then no entry is selected.
    selected: Option<ErrorListEntryId>,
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
        Self::service(app).update(app, |this, _| if this.sources.insert(name) { Ok(ErrorListSource::new(name, this.list.clone())) } else { Err(name) })
    }

    /// Makes the entries in the document at `path` follow an edit of it, a moment later (ERRORLIST-033).
    pub(crate) fn map_through_edit(app: &mut App, path: &Path, replaced: &Range<TextPosition>, new_end: TextPosition) {
        Self::change(app, |list, _| list.map_through_edit(path, replaced.clone(), new_end));
    }

    /// Puts the entries in the document at `path` back to where they were reported, because it was closed without saving (ERRORLIST-033).
    pub(crate) fn forget_edits(app: &mut App, path: &Path) {
        Self::change(app, |list, _| list.forget_edits(path));
    }

    /// Empties the list, as closing the solution does (ERRORLIST-036).
    pub(crate) fn clear(app: &mut App) {
        Self::change(app, |list, context| {
            drop_in_background(list.clear(), context);
            context.notify();
        });
    }

    /// Selects the entry `id` (ERRORLIST-025).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: no entry has that id.
    pub(crate) fn select(app: &mut App, id: ErrorListEntryId) -> Result<(), String> {
        Self::service(app).update(app, |this, context| {
            if this.list.snapshot().entry(id).is_none() {
                return Err(format!("The Error List has no entry with the id {id}."));
            }
            this.selected = Some(id);
            context.notify();
            Ok(())
        })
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
        let service = Self::service(app);
        StateRegistry::register_long(
            app,
            "error-list.entries",
            "The Error List: its entries from firstEntry on out of entryCount, in the order shown, each with its id, severity, code, description, project, file, lines and columns counted from 1, tool, source, the address of its documentation and whether it is selected; the number of errors, warnings and messages; which of these three are shown; the number of the build the list is of; and whether there were more entries than it keeps.",
            Rc::new(move |reader_app, part| service.read(reader_app).state(part, reader_app)),
        )
    }

    /// Returns the service of `app`, which has none until it is needed.
    fn service(app: &mut App) -> Entity<Self> {
        if let Some(main) = app.try_global::<MainErrorList>() {
            return main.0.clone();
        }
        let service = app.new(|context: &mut Context<'_, Self>| {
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
            Self { _following: following, catching_up: None, list, sources: BTreeSet::new(), selected: None, _subscription: subscription }
        });
        app.set_global(MainErrorList(service.clone()));
        service
    }

    /// Tells the list what happened in the user interface, and makes it follow in the background.
    fn change(app: &mut App, change: impl FnOnce(&SharedErrorList, &mut Context<'_, Self>)) {
        let Some(service) = app.try_global::<MainErrorList>().map(|main| main.0.clone()) else { return };
        service.update(app, |this, context| {
            change(&this.list, context);
            this.catch_up(context);
        });
    }

    /// Makes the entries follow what is pending after [`FOLLOW_DELAY`], unless that is under way.
    fn catch_up(&mut self, context: &mut Context<'_, Self>) {
        if self.catching_up.is_some() || !self.list.has_pending_changes() {
            return;
        }
        let list = self.list.clone();
        self.catching_up = Some(context.spawn(async move |service, task_context| {
            task_context.background_executor().timer(FOLLOW_DELAY).await;
            task_context.background_spawn(async move { list.publish_pending_changes() }).await;
            let caught_up = service.update(task_context, |this, update_context| {
                this.catching_up = None;
                this.catch_up(update_context);
            });
            if caught_up.is_err() {
                tracing::debug!("the Error List was gone before its entries followed the edits");
            }
        }));
    }

    /// Returns the entries in `part` of those shown, what is selected and what is hidden. The work for it depends on the number of those entries only
    /// (LONGSTATE-030).
    fn state(&self, part: StatePart, app: &App) -> Value {
        let snapshot = self.list.snapshot();
        let shown = |severity: Severity, setting: &Setting<bool>| if SettingsRegistry::get(app, setting) { snapshot.range(severity) } else { 0..0 };
        let errors = shown(Severity::Error, &SHOW_ERRORS);
        let warnings = shown(Severity::Warning, &SHOW_WARNINGS);
        let messages = shown(Severity::Message, &SHOW_MESSAGES);
        let entry_count = errors.len().saturating_add(warnings.len()).saturating_add(messages.len());
        // Skipping takes no steps along a range, so the position of the part does not matter.
        let positions = errors.chain(warnings).chain(messages).skip(part.start()).take(part.count());
        let entries: Vec<Value> = positions.filter_map(|position| snapshot.entries().get(position)).map(|listed| self.entry_state(listed)).collect();
        json!({
            "entries": entries,
            "entryCount": entry_count,
            "firstEntry": part.start(),
            "counts": {
                "errors": count_state(&snapshot, Severity::Error),
                "warnings": count_state(&snapshot, Severity::Warning),
                "messages": count_state(&snapshot, Severity::Message),
            },
            "showsErrors": SettingsRegistry::get(app, &SHOW_ERRORS),
            "showsWarnings": SettingsRegistry::get(app, &SHOW_WARNINGS),
            "showsMessages": SettingsRegistry::get(app, &SHOW_MESSAGES),
            "buildNumber": snapshot.run_number(),
            "hasLeftOutEntries": snapshot.left_out_count() > 0,
        })
    }

    /// Returns what automation shows of `listed`.
    fn entry_state(&self, listed: &ListedEntry) -> Value {
        let entry = &listed.entry;
        let place = entry.place.as_ref();
        let (start, end) = (place.and_then(|known| known.start), place.and_then(|known| known.end));
        json!({
            "id": listed.id.get(),
            "severity": severity_name(entry.severity),
            "code": entry.code,
            "description": entry.description,
            "project": entry.project.as_ref().map(|project| &project.name),
            "file": place.map(|known| known.path.display().to_string()),
            "line": start.map(|position| position.line),
            "column": start.and_then(|position| position.column),
            "endLine": end.map(|position| position.line),
            "endColumn": end.and_then(|position| position.column),
            "tool": entry.tool,
            "source": listed.source,
            "helpAddress": entry.help_address,
            "isSelected": self.selected == Some(listed.id),
        })
    }
}

/// Returns what automation calls `severity`.
pub(crate) const fn severity_name(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Message => "message",
    }
}

/// Returns the number of entries of `severity` as its button shows it: those that the filters leave, and all. There are no filters yet, and hiding a severity
/// is none (ERRORLIST-011).
fn count_state(snapshot: &ErrorListSnapshot, severity: Severity) -> Value {
    let count = snapshot.count(severity);
    json!({ "shown": count, "total": count })
}
