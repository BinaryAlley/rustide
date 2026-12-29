//! The [`NavigationService`] type: the navigation history of the main window, what records its places and what goes
//! back to them (specs/shell/navigation-history.md).

use std::{collections::BTreeMap, path::Path};

use gpui::{App, AppContext as _, Context, Entity, Global, SharedString, Subscription};
use rustide_commands::CommandArguments;
use rustide_text::{ByteOffset, ChangedPlaces, LineIndex, TextPosition, TextSnapshot};
use rustide_workspace::{DocumentEdit, NavigationHistory, NavigationPlace};
use serde_json::{Value, json};

use crate::{
    CommandDispatcher, DocumentEdits, DocumentEntry, DocumentWell, DocumentWellEvent, SHOW_TOOL_WINDOW, ToolWindowId, ToolWindowNavigation, ToolWindowText,
    tool_window_in_use::ToolWindowInUse,
};

/// The main window's navigation service, which the extension point functions find.
struct MainNavigation(Entity<NavigationService>);

impl Global for MainNavigation {}

/// Which way Navigate Backward and Navigate Forward go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryDirection {
    /// To the place before the current one.
    Backward,
    /// To the place after the current one.
    Forward,
}

/// One row of the history list, newest place first, as the list and automation show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NavigationRow {
    /// The row's text (NAVHIST-012).
    pub(crate) text: String,
    /// Whether the row is the current place, which the list checks.
    pub(crate) is_current: bool,
    /// The row as automation shows it.
    pub(crate) state: Value,
}

/// A tool window that takes part in the history.
#[derive(Debug, Clone)]
struct ParticipatingToolWindow {
    /// Its title, which is its row's text.
    title: SharedString,
    /// How its selection is read and restored.
    navigation: ToolWindowNavigation,
}

/// The navigation history of the main window, and whether its list is open. Where the user is working, in the active
/// document or in a tool window, is the shell's `ToolWindowInUse`.
///
/// This is the navigation extension point. Its contract:
///
/// - A document editor reports each single caret movement with [`NavigationService::report_caret_movement`] and each edit with
///   [`NavigationService::report_edit`], from its own update, with positions it already has; the service never reads the editor back during the call. A
///   movement of 11 lines or more, or an edit that far from the current place, records a jump; every edit moves the document's places with their text
///   (NAVHIST-020, NAVHIST-023). Only reports from the active document record places; edits of any document move its places. The editor also implements
///   [`crate::DocumentView::caret_position`], [`crate::DocumentView::line_text`] and [`crate::DocumentView::go_to_position`], which the service calls outside
///   the editor's updates.
/// - A tool window takes part by registering a [`ToolWindowNavigation`] with its tool window ([`crate::RegisteredToolWindow::with_navigation`]). The shell
///   records it when it is shown or clicked into. A tool window that opens a document from its content calls
///   [`NavigationService::record_tool_window_activation`] first, so that the place left is the tool window with the item selected there (NAVHIST-024).
/// - Opening and activating documents, closing them and closing the solution are recorded by the shell itself.
///
/// Every call costs no more than storing a place; none waits on anything outside the frontend (NAVHIST-042).
#[derive(Debug)]
pub struct NavigationService {
    /// The places.
    history: NavigationHistory,
    /// The place of the last edit, or none (NAVHIST-043): a history of its own with one place at most, so that it follows its text as the others do.
    last_edit: NavigationHistory,
    /// Whether the history list is open.
    is_list_open: bool,
    /// Whether the service is going to a place, so that what that does is not recorded (NAVHIST-022).
    is_navigating: bool,
    /// The tool windows that take part, by identifier.
    tool_windows: BTreeMap<ToolWindowId, ParticipatingToolWindow>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// Removes a closed document's places.
    _subscription: Subscription,
}

impl NavigationService {
    /// Returns the main window's navigation service, or `None` before the shell's commands are registered.
    pub fn global(app: &App) -> Option<Entity<Self>> {
        app.try_global::<MainNavigation>().map(|main| main.0.clone())
    }

    /// Returns the history.
    pub const fn history(&self) -> &NavigationHistory {
        &self.history
    }

    /// Returns whether the history list is open.
    pub const fn is_list_open(&self) -> bool {
        self.is_list_open
    }

    /// Reports that the caret of the document at `path` moved from `from` to `to` in a single movement, such as a click,
    /// Page Down or Ctrl+End (NAVHIST-020).
    pub fn report_caret_movement(app: &mut App, path: &Path, from: TextPosition, to: TextPosition) {
        let Some(service) = Self::global(app) else { return };
        let this = service.read(app);
        if this.is_navigating || !this.is_active_document(path, app) {
            return;
        }
        let reached = NavigationPlace::Document { path: path.to_path_buf(), position: to };
        match this.tool_window_left(app) {
            Some(left) => Self::change(&service, app, |changed| changed.history.record_jump(Some(left), reached)),
            None => Self::change(&service, app, |changed| {
                changed.history.record_caret_movement(NavigationPlace::Document { path: path.to_path_buf(), position: from }, reached);
            }),
        }
    }

    /// Reports that `changes` made `after`, the text of the document at `path`, out of `before`, and that the main caret stands at `caret` now (NAVHIST-020,
    /// NAVHIST-023). Everybody who follows [`DocumentEdits`] is told too.
    pub fn report_edit(app: &mut App, path: &Path, before: &TextSnapshot, after: &TextSnapshot, changes: impl Into<ChangedPlaces>, caret: TextPosition) {
        Self::report_change(app, path, before, after, changes);
        let Some(service) = Self::global(app) else { return };
        let this = service.read(app);
        if this.is_navigating || !this.is_active_document(path, app) {
            return;
        }
        let place = NavigationPlace::Document { path: path.to_path_buf(), position: caret };
        let left = this.tool_window_left(app);
        Self::change(&service, app, |changed| {
            changed.last_edit.clear();
            changed.last_edit.record_jump(None, place.clone());
            match left {
                Some(left) => changed.history.record_jump(Some(left), place),
                None => changed.history.record_edit(place),
            }
        });
    }

    /// Reports that `changes` made `after`, the text of the document at `path`, out of `before`, without the user going anywhere: places follow it
    /// (NAVHIST-023), but it is none itself. Everybody who follows [`DocumentEdits`] is told too, as one edit however many places it has. The history takes
    /// them as one range.
    pub fn report_change(app: &mut App, path: &Path, before: &TextSnapshot, after: &TextSnapshot, changes: impl Into<ChangedPlaces>) {
        let changes = changes.into();
        let change = changes.whole;
        DocumentEdits::report_edit(app, path, &DocumentEdit::new(before, after, changes), after);
        let Some(service) = Self::global(app) else { return };
        let replaced = before.position_of(change.start)..before.position_of(change.old_end);
        let new_end = after.position_of(change.new_end);
        service.update(app, |this, _| {
            this.last_edit.map_through_edit(path, replaced.clone(), new_end);
            this.history.map_through_edit(path, replaced, new_end);
        });
    }

    /// Records that the user works in the tool window `id`, as showing it or clicking into it does (NAVHIST-024): a
    /// jump from where they were to the tool window with its selected item, or, when they were in it already, its
    /// place updated to the item selected now. Tool windows that do not take part record nothing. Either way the user
    /// works in the tool window from then on.
    pub fn record_tool_window_activation(app: &mut App, id: ToolWindowId) {
        if let Some(service) = Self::global(app) {
            Self::record_activation(&service, id, app);
        }
        ToolWindowInUse::enter(app, id);
    }

    /// Creates the service over `documents` and makes it the one the extension point functions find.
    pub(crate) fn create(app: &mut App, documents: &Entity<DocumentWell>) -> Entity<Self> {
        let service = app.new(|context: &mut Context<'_, Self>| {
            let subscription = context.subscribe(documents, |this, _, event: &DocumentWellEvent, context| match event {
                DocumentWellEvent::Closed(path) => {
                    DocumentEdits::note_closed(context, path);
                    this.changing(context, |changed| {
                        changed.last_edit.remove_document(path);
                        changed.history.remove_document(path);
                    });
                }
                DocumentWellEvent::ChangesDiscarded(path) => DocumentEdits::report_discarded(context, path),
                DocumentWellEvent::PathChanged { from, to } => this.changing(context, |changed| {
                    changed.last_edit.rename_document(from, to);
                    changed.history.rename_document(from, to);
                }),
                DocumentWellEvent::Activated(_) | DocumentWellEvent::ChangedOnDisk(_) => {}
            });
            Self {
                history: NavigationHistory::new(),
                last_edit: NavigationHistory::new(),
                is_list_open: false,
                is_navigating: false,
                tool_windows: BTreeMap::new(),
                documents: documents.clone(),
                _subscription: subscription,
            }
        });
        app.set_global(MainNavigation(service.clone()));
        service
    }

    /// Makes the tool window `id`, titled `title`, take part in the history through `navigation`.
    pub(crate) fn add_tool_window(app: &mut App, id: ToolWindowId, title: SharedString, navigation: ToolWindowNavigation) {
        if let Some(service) = Self::global(app) {
            service.update(app, |this, _| this.tool_windows.insert(id, ParticipatingToolWindow { title, navigation }));
        }
    }

    /// Returns where the user works now, as far as the history does not know it yet: the tool window they are in, with its
    /// selected item, when its activation was recorded, or the active document's caret. Returns `None` when neither exists,
    /// and when they went from a recorded tool window to one that does not take part, which adds nothing to the history.
    pub(crate) fn place_here(&self, app: &App) -> Option<NavigationPlace> {
        if ToolWindowInUse::current(app).is_some() && matches!(self.history.current(), Some(NavigationPlace::ToolWindow { .. })) {
            return self.tool_window_left(app);
        }
        self.documents.read(app).active().map(|entry| document_place(entry, app))
    }

    /// Records the jump to the document that was just opened or activated, from `left`, where the user was before
    /// (NAVHIST-020). Nothing is recorded while the service itself goes to a place.
    pub(crate) fn record_document_activation(app: &mut App, left: Option<NavigationPlace>) {
        let Some(service) = Self::global(app) else { return };
        let this = service.read(app);
        if this.is_navigating {
            return;
        }
        let Some(reached) = this.documents.read(app).active().map(|entry| document_place(entry, app)) else { return };
        Self::change(&service, app, |changed| changed.history.record_jump(left, reached));
    }

    /// Makes `position` in the document at `path` the current place, when the current place is in that document, such as when
    /// the document was opened to go there and has loaded now.
    pub(crate) fn update_document_place(app: &mut App, path: &Path, position: TextPosition) {
        if let Some(service) = Self::global(app) {
            let place = NavigationPlace::Document { path: path.to_path_buf(), position };
            Self::change(&service, app, |changed| changed.history.update_current(place));
        }
    }

    /// Empties the history and closes its list, as closing the solution or opening another one does (NAVHIST-037).
    pub(crate) fn clear(app: &mut App) {
        if let Some(service) = Self::global(app) {
            Self::change(&service, app, |changed| {
                changed.last_edit.clear();
                changed.history.clear();
                changed.is_list_open = false;
            });
        }
    }

    /// Goes one place backward or forward (NAVHIST-030, NAVHIST-031).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: there is no place that way, or the place cannot be reached.
    pub(crate) fn navigate(service: &Entity<Self>, direction: HistoryDirection, app: &mut App) -> Result<(), String> {
        let caret = service.read(app).place_here(app);
        let target = service.update(app, |this, _| match direction {
            HistoryDirection::Backward => this.history.navigate_backward(caret),
            HistoryDirection::Forward => this.history.navigate_forward(caret),
        });
        let target = target.ok_or_else(|| "The navigation history has no place to go to that way.".to_owned())?;
        Self::go_to_place(service, target, app)
    }

    /// Goes to the place of row `row` of the history list, counted from 0 at the top (NAVHIST-013).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: there is no such row, or its place cannot be reached.
    pub(crate) fn choose(service: &Entity<Self>, row: usize, app: &mut App) -> Result<(), String> {
        let count = service.read(app).history.places().len();
        let index = count.checked_sub(row.saturating_add(1)).ok_or_else(|| format!("The navigation history has no row {row}; it has {count} rows."))?;
        let caret = service.read(app).place_here(app);
        let target = service.update(app, |this, _| this.history.go_to(index, caret));
        let target = target.ok_or_else(|| format!("The navigation history has no row {row}."))?;
        Self::go_to_place(service, target, app)
    }

    /// Returns whether there is an edit to go back to (NAVHIST-044).
    pub(crate) fn has_last_edit(&self) -> bool {
        self.last_edit.current().is_some()
    }

    /// Goes to the place of the last edit, as a jump from where the user is (NAVHIST-043, NAVHIST-045).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: nothing was edited, or the place cannot be reached.
    pub(crate) fn go_to_last_edit(service: &Entity<Self>, app: &mut App) -> Result<(), String> {
        let this = service.read(app);
        let place = this.last_edit.current().cloned().ok_or_else(|| "Nothing was edited in an open document yet.".to_owned())?;
        let left = this.place_here(app);
        Self::go_to_place(service, place.clone(), app)?;
        Self::change(service, app, |changed| changed.history.record_jump(left, place));
        Ok(())
    }

    /// Opens the history list, or closes it when it is open (NAVHIST-010).
    pub(crate) fn toggle_list(&mut self, context: &mut Context<'_, Self>) {
        self.is_list_open = !self.is_list_open;
        context.notify();
    }

    /// Closes the history list (NAVHIST-013).
    pub(crate) fn close_list(&mut self, context: &mut Context<'_, Self>) {
        if self.is_list_open {
            self.is_list_open = false;
            context.notify();
        }
    }

    /// Returns the rows of the history list, newest place first, each with its text read from its document now
    /// (NAVHIST-011, NAVHIST-012, NAVHIST-042). The place in a document from a closed folder is there for an agent without the text of its line and without the
    /// character, which is counted in that text (MCPOPTIONS-054).
    pub(crate) fn rows(&self, app: &App) -> Vec<NavigationRow> {
        let well = self.documents.read(app);
        let current = self.history.current_index();
        self.history
            .places()
            .iter()
            .enumerate()
            .rev()
            .map(|(index, place)| {
                let is_current = current == Some(index);
                match place {
                    NavigationPlace::Document { path, position } => {
                        let entry = well.find(path);
                        let name = entry.map_or_else(|| SharedString::from(path.display().to_string()), |entry| entry.title(app));
                        let withheld = entry.and_then(|entry| entry.check_text(app).err());
                        let line_text = entry.filter(|_| withheld.is_none()).and_then(|entry| entry.line_text(position.line, app)).unwrap_or_default();
                        let text = place.row_text(&name, &line_text);
                        let mut state = json!({
                            "kind": "document",
                            "path": path.to_string_lossy(),
                            "line": position.line.get().saturating_add(1),
                            "character": withheld.is_none().then(|| character_number(&line_text, position.offset_in_line)),
                            "text": text,
                            "isCurrent": is_current,
                        });
                        if let Some((fields, words)) = state.as_object_mut().zip(withheld) {
                            fields.insert("withheld".to_owned(), words.into());
                        }
                        NavigationRow { text, is_current, state }
                    }
                    NavigationPlace::ToolWindow { tool_window, selected_item } => {
                        let title = self
                            .tool_windows
                            .get(&ToolWindowId::new(tool_window))
                            .map_or_else(|| SharedString::from(*tool_window), |known| known.title.clone());
                        let text = place.row_text(&title, "");
                        // The item of a line in a sensitive output tells how much there is (DEBUGRUN-082).
                        let id = ToolWindowId::new(tool_window);
                        let told_item =
                            selected_item.as_ref().map(|item| ToolWindowText::check_item(app, id, item).map_or_else(|withheld| withheld, |()| item.clone()));
                        let state =
                            json!({ "kind": "toolWindow", "toolWindow": tool_window, "selectedItem": told_item, "text": text, "isCurrent": is_current });
                        NavigationRow { text, is_current, state }
                    }
                }
            })
            .collect()
    }

    /// Returns the history as automation shows it (NAVHIST-041).
    pub(crate) fn to_json(&self, app: &App) -> Value {
        json!({
            "rows": self.rows(app).into_iter().map(|row| row.state).collect::<Vec<Value>>(),
            "canNavigateBackward": self.history.can_navigate_backward(),
            "canNavigateForward": self.history.can_navigate_forward(),
            "isListOpen": self.is_list_open,
            "lastEdit": self.last_edit_state(),
        })
    }

    /// Returns the place of the last edit as automation shows it (NAVHIST-045).
    fn last_edit_state(&self) -> Value {
        match self.last_edit.current() {
            Some(NavigationPlace::Document { path, position }) => json!({ "path": path.to_string_lossy(), "line": position.line.get().saturating_add(1) }),
            Some(NavigationPlace::ToolWindow { .. }) | None => Value::Null,
        }
    }

    /// Goes to `place` without recording anything (NAVHIST-022, NAVHIST-030): brings its document to the front and
    /// puts the caret there, or activates its tool window and selects its item again. The list closes.
    fn go_to_place(service: &Entity<Self>, place: NavigationPlace, app: &mut App) -> Result<(), String> {
        service.update(app, |this, context| {
            this.is_navigating = true;
            this.close_list(context);
        });
        let result = match place {
            NavigationPlace::Document { path, position } => Self::go_to_document(service, &path, position, app),
            NavigationPlace::ToolWindow { tool_window, selected_item } => {
                Self::go_to_tool_window(service, ToolWindowId::new(tool_window), selected_item.as_deref(), app);
                Ok(())
            }
        };
        service.update(app, |this, context| {
            this.is_navigating = false;
            context.notify();
        });
        result
    }

    /// Brings the document at `path` to the front and puts its caret at `position`. A closed document has no places
    /// (NAVHIST-036), so the document is open.
    fn go_to_document(service: &Entity<Self>, path: &Path, position: TextPosition, app: &mut App) -> Result<(), String> {
        let documents = service.read(app).documents.clone();
        documents
            .update(app, |well, context| {
                well.bring_into_view(path, context);
                well.activate(path, context)
            })
            .map_err(|error| error.to_string())?;
        if let Some(entry) = documents.read(app).find(path).cloned() {
            entry.go_to_position(position, app);
        }
        Ok(())
    }

    /// Shows the tool window `id` and selects `selected_item` in it again, when it still exists.
    fn go_to_tool_window(service: &Entity<Self>, id: ToolWindowId, selected_item: Option<&str>, app: &mut App) {
        let outcome = CommandDispatcher::run(SHOW_TOOL_WINDOW, &CommandArguments::default().with("toolWindow", id.as_str()), app);
        tracing::debug!(%id, ?outcome, "navigated to a tool window");
        let navigation = service.read(app).tool_windows.get(&id).map(|known| known.navigation.clone());
        if let (Some(item), Some(navigation)) = (selected_item, navigation)
            && let Err(error) = (navigation.select_item)(item, app)
        {
            tracing::debug!(%id, item, %error, "the item selected at a tool window's place is gone");
        }
    }

    /// Records the activation of the tool window `id`, unless it does not take part or the service itself goes there.
    fn record_activation(service: &Entity<Self>, id: ToolWindowId, app: &mut App) {
        let this = service.read(app);
        if this.is_navigating {
            return;
        }
        let Some(reached) = this.tool_window_place(id, app) else { return };
        if ToolWindowInUse::current(app) == Some(id) && this.tool_window_left(app).is_some() {
            Self::change(service, app, |changed| changed.history.update_current(reached));
            return;
        }
        let left = this.place_here(app);
        Self::change(service, app, |changed| changed.history.record_jump(left, reached));
    }

    /// Returns whether the document at `path` is the active one.
    fn is_active_document(&self, path: &Path, app: &App) -> bool {
        self.documents.read(app).active().is_some_and(|entry| entry.path() == path)
    }

    /// Returns the place of the tool window the user works in, with the item selected in it now, when that tool window is
    /// the current place of the history: the place they leave when they go to work in a document.
    fn tool_window_left(&self, app: &App) -> Option<NavigationPlace> {
        let id = ToolWindowInUse::current(app)?;
        let is_current = matches!(self.history.current(), Some(NavigationPlace::ToolWindow { tool_window, .. }) if *tool_window == id.as_str());
        if is_current { self.tool_window_place(id, app) } else { None }
    }

    /// Returns the place of the participating tool window `id`, with the item selected in it now.
    fn tool_window_place(&self, id: ToolWindowId, app: &App) -> Option<NavigationPlace> {
        let known = self.tool_windows.get(&id)?;
        Some(NavigationPlace::ToolWindow { tool_window: id.as_str(), selected_item: (known.navigation.selected_item)(app) })
    }

    /// Runs `change` on the service, then redraws what shows the history when whether it can go backward or forward,
    /// or whether its list is open, changed. Typing changes none of them, so it redraws nothing.
    fn change(service: &Entity<Self>, app: &mut App, change: impl FnOnce(&mut Self)) {
        service.update(app, |updated, context| updated.changing(context, change));
    }

    /// Runs `change`, then notifies the observers when what they show changed.
    fn changing(&mut self, context: &mut Context<'_, Self>, change: impl FnOnce(&mut Self)) {
        let before = self.shown_state();
        change(self);
        if self.shown_state() != before {
            context.notify();
        }
    }

    /// Returns what the main window shows of the service: whether it can go backward and forward and to the last edit, and whether the list is open.
    fn shown_state(&self) -> [bool; 4] {
        [self.history.can_navigate_backward(), self.history.can_navigate_forward(), self.has_last_edit(), self.is_list_open]
    }
}

/// Returns the place of the caret in the document of `entry`, at its start while it has no caret.
fn document_place(entry: &DocumentEntry, app: &App) -> NavigationPlace {
    NavigationPlace::Document {
        path: entry.path().to_path_buf(),
        position: entry.caret_position(app).unwrap_or_else(|| TextPosition::new(LineIndex::new(0), ByteOffset::new(0))),
    }
}

/// Returns the number, counted from 1, of the character at `offset` in `line_text`: the characters before it, plus one.
fn character_number(line_text: &str, offset: ByteOffset) -> usize {
    let mut end = offset.get().min(line_text.len());
    while !line_text.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    let before = line_text.get(..end).map_or(0, |before| before.chars().count());
    let past_end = offset.get().saturating_sub(line_text.len());
    before.saturating_add(past_end).saturating_add(1)
}
