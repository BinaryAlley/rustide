//! The [`UndoService`] type: what Undo and Redo can do right now, and which of their lists is open (specs/shell/undo-redo.md).

use std::{cmp::Ordering, ops::Range, path::Path, rc::Rc};

use gpui::{App, AppContext as _, Context, Entity, Global, SharedString, Subscription, WeakEntity};
use rustide_commands::AgentPermission;
use serde_json::{Value, json};

use crate::{
    DocumentWell, EditTarget, GlobalActions, StatePart, TextField, ToolWindowHistory, ToolWindowInUse, UndoDirection, global_action_plan::Steps, open_document,
    text_field_in_use::TextFieldInUse,
};

/// The main window's undo service, which the toolbar and the main window find.
struct MainUndo(Entity<UndoService>);

impl Global for MainUndo {}

/// The steps Undo and Redo can take now, and the list of them that is open under one of their toolbar buttons.
///
/// It keeps no steps itself: every document, every text field and some tool windows have a history, and this reads the one in use (UNDOREDO-010). Its observers
/// are told when Undo or Redo becomes enabled or disabled and when a list changes, not on every edit, so that the main window draws its toolbar again exactly
/// then.
#[derive(Debug)]
pub(crate) struct UndoService {
    /// The open list, if one is.
    open_list: Option<OpenList>,
    /// Whether there was something to undo, and to redo, when the observers were last told.
    shown: (bool, bool),
    /// The text field in use, or the history of the tool window in use, whose changes are followed.
    followed: Option<FollowedHistory>,
    /// Follow the documents and which text field and which tool window is in use.
    _subscriptions: Vec<Subscription>,
}

impl UndoService {
    /// Returns the main window's undo service, or `None` before the shell's commands are registered.
    pub(crate) fn global(app: &App) -> Option<Entity<Self>> {
        app.try_global::<MainUndo>().map(|main| main.0.clone())
    }

    /// Creates the service over `documents`, and makes it the main window's.
    pub(crate) fn create(app: &mut App, documents: &Entity<DocumentWell>) -> Entity<Self> {
        let service = app.new(|context: &mut Context<'_, Self>| {
            let subscriptions = vec![
                context.observe(documents, |this, _, context| this.refresh(context)),
                context.observe_global::<TextFieldInUse>(Self::refresh),
                context.observe_global::<ToolWindowInUse>(Self::refresh),
            ];
            Self { open_list: None, shown: (false, false), followed: None, _subscriptions: subscriptions }
        });
        app.set_global(MainUndo(service.clone()));
        service
    }

    /// Returns how many steps can be taken in `direction` in the history in use (UNDOREDO-013).
    pub(crate) fn step_count(direction: UndoDirection, app: &App) -> usize {
        EditTarget::with_history(app).map_or(0, |target| target.step_count(direction, app))
    }

    /// Returns whether Undo, or Redo, can do something in the history in use. For an agent from which that is kept it always can, and refuses when it runs, so
    /// that nobody learns from it whether the text was changed (DEBUGRUN-082).
    pub(crate) fn can_take(direction: UndoDirection, app: &App) -> bool {
        EditTarget::with_history(app).is_some_and(|target| target.check_steps(app).is_err() || target.step_count(direction, app) > 0)
    }

    /// Returns the names of the steps at the positions `range` of the list for `direction`, in the order of its rows (UNDOREDO-020).
    pub(crate) fn step_names(direction: UndoDirection, range: Range<usize>, app: &App) -> Vec<SharedString> {
        EditTarget::with_history(app).map_or_else(Vec::new, |target| target.step_names(direction, range, app))
    }

    /// Takes `count` steps at once in `direction`: in the open document at `path`, or in the history in use without one (UNDOREDO-061). Global actions among
    /// them change all their files. Returns the number of the operation when files on disk are written for that, which goes on then.
    ///
    /// # Errors
    ///
    /// Returns why nothing was taken: no such document is open, it has fewer steps than that (UNDOREDO-062), or one of the steps belongs to a global action
    /// that cannot be gone through now. An agent from which the steps are kept is told only that.
    pub(crate) fn take_steps(direction: UndoDirection, count: usize, path: Option<&str>, app: &mut App) -> Result<Option<u64>, String> {
        let Some(target) = Self::target(path, app)? else { return Err(nothing_to_take(direction)) };
        target.check_steps(app)?;
        let available = target.step_count(direction, app);
        let verb = direction.word().to_lowercase();
        match (available, count.cmp(&available)) {
            (0, _) => Err(nothing_to_take(direction)),
            (_, Ordering::Less | Ordering::Equal) => match target {
                EditTarget::Document(entry) => GlobalActions::take_steps(direction, count, &entry, app),
                EditTarget::TextField(_) | EditTarget::ToolWindow(_) | EditTarget::ToolWindowHistory(_) => {
                    target.take_steps(direction, count, app).map(|()| None)
                }
            },
            (1, Ordering::Greater) => Err(format!("There is only 1 step to {verb}.")),
            (_, Ordering::Greater) => Err(format!("There are only {available} steps to {verb}.")),
        }
    }

    /// Returns the permissions that an agent needs for what [`Self::take_steps`] does with the same values now.
    pub(crate) fn agent_needs(direction: UndoDirection, count: usize, path: Option<&str>, app: &App) -> Vec<&'static AgentPermission> {
        match Self::target(path, app) {
            Ok(Some(EditTarget::Document(entry))) => GlobalActions::agent_needs(direction, &Steps::Of { entry, count }, app),
            Ok(Some(EditTarget::TextField(_) | EditTarget::ToolWindow(_) | EditTarget::ToolWindowHistory(_)) | None) | Err(_) => Vec::new(),
        }
    }

    /// Returns whose steps are meant: those of the open document at `path`, or of the history in use without one, if there is any.
    ///
    /// # Errors
    ///
    /// Returns that no such document is open.
    fn target(path: Option<&str>, app: &App) -> Result<Option<EditTarget>, String> {
        let Some(path) = path else { return Ok(EditTarget::with_history(app)) };
        open_document(app, Path::new(path)).map(Box::new).map(EditTarget::Document).map(Some).ok_or_else(|| format!("{path} is not open."))
    }

    /// Returns whether the list for `direction` is open.
    pub(crate) fn is_list_open(&self, direction: UndoDirection) -> bool {
        self.selected_count(direction) > 0
    }

    /// Returns how many rows are selected in the list for `direction`: 0 while it is closed, and at least 1 while it is open.
    pub(crate) fn selected_count(&self, direction: UndoDirection) -> usize {
        self.open_list.as_ref().filter(|list| list.direction == direction).map_or(0, |list| list.selected_count)
    }

    /// Returns the count line of the list for `direction`, or `None` while it is closed (UNDOREDO-024).
    pub(crate) fn count_line(&self, direction: UndoDirection) -> Option<String> {
        match self.selected_count(direction) {
            0 => None,
            1 => Some(format!("{} 1 Action", direction.word())),
            count => Some(format!("{} {count} Actions", direction.word())),
        }
    }

    /// Opens the list for `direction` with its first row selected, closing the other one (UNDOREDO-020, UNDOREDO-022). A list that is open stays as it is.
    ///
    /// # Errors
    ///
    /// Returns why the list does not open: it would be empty, or its steps are kept from the agent that asks.
    pub(crate) fn open_list(&mut self, direction: UndoDirection, context: &mut Context<'_, Self>) -> Result<(), String> {
        EditTarget::with_history(context).map_or(Ok(()), |target| target.check_steps(context))?;
        if !self.is_list_open(direction) {
            let history = HistoryState::now(context).filter(|history| history.step_count(direction) > 0).ok_or_else(|| nothing_to_take(direction))?;
            self.open_list = Some(OpenList { direction, selected_count: 1, history });
            context.notify();
        }
        Ok(())
    }

    /// Closes the list for `direction`, if it is open, without doing anything else (UNDOREDO-028).
    pub(crate) fn close_list(&mut self, direction: UndoDirection, context: &mut Context<'_, Self>) {
        if self.is_list_open(direction) {
            self.open_list = None;
            context.notify();
        }
    }

    /// Selects the first `count` rows of the open list: at least one, and at most all of them (UNDOREDO-022, UNDOREDO-027).
    pub(crate) fn select(&mut self, count: usize, context: &mut Context<'_, Self>) {
        let Some(list) = &mut self.open_list else { return };
        let selected_count = count.min(list.history.step_count(list.direction)).max(1);
        if selected_count != list.selected_count {
            list.selected_count = selected_count;
            context.notify();
        }
    }

    /// Returns the steps for `direction` as automation shows them: those of `part`, and what the list shows (UNDOREDO-063). Of steps that are kept from whoever
    /// reads there are only the words that say so (DEBUGRUN-082, MCPOPTIONS-054).
    pub(crate) fn to_json(&self, direction: UndoDirection, part: StatePart, app: &App) -> Value {
        let target = EditTarget::with_history(app);
        let global_action = GlobalActions::last_name(direction, app).map(|told| told.map_or_else(|withheld| withheld, |name| name.to_string()));
        if let Some((kept, withheld)) = target.as_ref().and_then(|owner| Some((owner, owner.check_told_steps(app).err()?))) {
            return json!({
                "history": kept.to_json(),
                "withheld": withheld,
                "globalAction": global_action,
                "lastGlobalOperation": GlobalActions::last_operation(app),
            });
        }
        let step_count = target.as_ref().map_or(0, |owner| owner.step_count(direction, app));
        let range = part.start()..part.start().saturating_add(part.count()).min(step_count);
        let names = target.as_ref().filter(|_| !range.is_empty()).map_or_else(Vec::new, |owner| told_names(owner, direction, range.clone(), app));
        json!({
            "history": target.map(|owner| owner.to_json()),
            "stepCount": step_count,
            "firstStep": part.start(),
            "steps": part.read_items(names.iter().map(|name| json!({ "name": name.as_ref() }))),
            "isListOpen": self.is_list_open(direction),
            "selectedCount": self.selected_count(direction),
            "countLine": self.count_line(direction),
            "globalAction": global_action,
            "lastGlobalOperation": GlobalActions::last_operation(app),
        })
    }

    /// Follows the history in use: closes an open list whose steps are no longer those the user saw (UNDOREDO-028), and tells the observers when that happens
    /// or there comes to be something, or nothing, to undo or redo.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        self.follow_history(context);
        let history = HistoryState::now(context);
        let is_list_outdated = self.open_list.as_ref().is_some_and(|list| !history.as_ref().is_some_and(|now| now.is_same(&list.history)));
        if is_list_outdated {
            self.open_list = None;
        }
        let shown = history.map_or((false, false), |now| (now.undo_count > 0, now.redo_count > 0));
        if is_list_outdated || shown != self.shown {
            self.shown = shown;
            context.notify();
        }
    }

    /// Watches the text field in use, or else the history of the tool window in use, for changes; the document well tells of the documents' changes.
    fn follow_history(&mut self, context: &mut Context<'_, Self>) {
        if let Some(field) = TextFieldInUse::current(context) {
            let is_followed = matches!(&self.followed, Some(FollowedHistory::TextField { field: followed, .. }) if *followed == field);
            if !is_followed {
                let subscriptions = [
                    context.observe(&field, |this, _, observer_context| this.refresh(observer_context)),
                    context.observe_release(&field, |this, _, release_context| this.refresh(release_context)),
                ];
                self.followed = Some(FollowedHistory::TextField { field: field.downgrade(), _subscriptions: subscriptions });
            }
        } else if let Some(history) = ToolWindowHistory::in_use(context) {
            let is_followed = matches!(&self.followed, Some(FollowedHistory::ToolWindow { history: followed, .. }) if followed.is_same(&history));
            if !is_followed {
                let service = context.weak_entity();
                let refresh = move |app: &mut App| {
                    if service.update(app, Self::refresh).is_err() {
                        tracing::trace!("the steps of a tool window have changed after the undo service had gone");
                    }
                };
                let subscription = history.observe(Rc::new(refresh), context);
                self.followed = Some(FollowedHistory::ToolWindow { history, _subscription: subscription });
            }
        } else {
            self.followed = None;
        }
    }
}

/// The history whose changes are followed.
#[derive(Debug)]
enum FollowedHistory {
    /// That of a text field. This does not keep the field, which goes with its dialog and is not in use from then on.
    TextField {
        /// The field.
        field: WeakEntity<TextField>,
        /// The subscriptions to its changes and to its end.
        _subscriptions: [Subscription; 2],
    },
    /// That of a tool window.
    ToolWindow {
        /// The history.
        history: ToolWindowHistory,
        /// The subscription to its changes.
        _subscription: Subscription,
    },
}

/// A list of steps that is open.
#[derive(Debug)]
struct OpenList {
    /// Which of the two lists it is.
    direction: UndoDirection,
    /// How many rows are selected, from the first one down (UNDOREDO-022).
    selected_count: usize,
    /// The history it shows, as it was when the list opened.
    history: HistoryState,
}

/// A history as it was at one moment.
#[derive(Debug)]
struct HistoryState {
    /// What the history belongs to.
    target: EditTarget,
    /// How many steps could be undone.
    undo_count: usize,
    /// How many steps could be redone.
    redo_count: usize,
    /// The number that differs when the steps do while there are as many as before.
    version: u64,
}

impl HistoryState {
    /// Returns the history in use as it is now, or `None` when there is none.
    fn now(app: &App) -> Option<Self> {
        let target = EditTarget::with_history(app)?;
        let (undo_count, redo_count) = (target.step_count(UndoDirection::Undo, app), target.step_count(UndoDirection::Redo, app));
        let version = target.step_version(app);
        Some(Self { target, undo_count, redo_count, version })
    }

    /// Returns how many steps could be taken in `direction`.
    const fn step_count(&self, direction: UndoDirection) -> usize {
        match direction {
            UndoDirection::Undo => self.undo_count,
            UndoDirection::Redo => self.redo_count,
        }
    }

    /// Returns whether `other` is the same history with the same steps.
    fn is_same(&self, other: &Self) -> bool {
        self.target.is_same(&other.target) && (self.undo_count, self.redo_count, self.version) == (other.undo_count, other.redo_count, other.version)
    }
}

/// Returns the names of the steps of `target` at the positions `range` for whoever reads now. Those of global actions that changed a file in a closed folder
/// too are kept from agents, in every document (UNDOREDO-063).
fn told_names(target: &EditTarget, direction: UndoDirection, range: Range<usize>, app: &App) -> Vec<SharedString> {
    let mut names = target.step_names(direction, range.clone(), app);
    let EditTarget::Document(entry) = target else { return names };
    let withheld = GlobalActions::withheld_steps(direction, entry.view().entity_id(), app);
    if !withheld.is_empty() {
        for (name, step) in names.iter_mut().zip(entry.step_ids(direction, range, app)) {
            if let Some(words) = withheld.get(&step) {
                *name = words.clone().into();
            }
        }
    }
    names
}

/// Returns why no step can be taken in `direction`: there is none.
fn nothing_to_take(direction: UndoDirection) -> String {
    format!("There is nothing to {}.", direction.word().to_lowercase())
}

#[cfg(test)]
#[path = "../tests/unit/undo_service.rs"]
mod tests;
