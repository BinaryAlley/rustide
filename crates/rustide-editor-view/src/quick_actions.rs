//! The quick actions at the caret (specs/editor/quick-actions.md): when the language service is asked for them, and when they go.

use std::{cell::Cell, collections::HashMap, ops::Range, rc::Rc, time::Duration};

use gpui::{AnyWindowHandle, App, Bounds, Context, FocusHandle, Pixels, Subscription, Task, Window};
use rustide_commands::CommandOrigin;
use rustide_editor::EditorModel;
use rustide_language::{LanguageServiceError, PendingQuickActions, QuickAction, QuickActionId, QuickActionKind, QuickActionList, QuickActionListId};
use rustide_text::{ByteOffset, LineIndex, TextVersion};
use rustide_user_interface::{CommandDispatcher, DocumentVisibility, LanguageHostStops, LanguageKnowledge, PopupFocus, StatusMessage, TextByReader};
use serde_json::{Value, json};

use crate::{
    AgentOperations, EditorView, pointed_quick_actions::PointedPlace, quick_action_failures::service_failure, selected_quick_action::SelectedQuickAction,
};

/// How long the caret must rest before the actions are asked for (QUICKACT-003).
const REST_TIME: Duration = Duration::from_millis(250);

/// The quick actions of an editor and the request for them.
#[derive(Debug, Default)]
pub(crate) struct QuickActions {
    /// What was asked for last, or is about to be.
    asked: Option<AskedActions>,
    /// Waits for the caret to rest and then for the answer. Dropping it cancels the request.
    task: Option<Task<()>>,
    /// What was offered last on the caret's line, which decides the glyph.
    offered: Option<OfferedActions>,
    /// The place under the pointer that is asked about in place of the caret (QUICKACT-005).
    pub(crate) pointed: Option<PointedPlace>,
    /// What was offered last at the pointer. It can be chosen from until the text changes.
    pub(crate) offered_at_pointer: Option<OfferedActions>,
    /// Where the glyph at the pointer belongs in the window, since its box was drawn last.
    pub(crate) bounds_at_pointer: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Where the link in that box was drawn last.
    pub(crate) link_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Whether the request has been sent.
    is_sent: bool,
    /// The command that waits for the answer to open the menu.
    wanted_menu: Option<WantedMenu>,
    /// The list whose menu is open.
    pub(crate) menu: Option<Rc<QuickActionList>>,
    /// The action whose row is selected in there, with its preview.
    pub(crate) selected: Option<SelectedQuickAction>,
    /// The action that is being applied.
    pub(crate) applied: Option<AppliedAction>,
    /// Whether the pointer is on the glyph.
    pub(crate) is_glyph_pointed: bool,
    /// How often the language host had stopped when this last looked.
    seen_stops: u64,
}

impl QuickActions {
    /// Closes the menu and gives up the preview of its selected row. Returns whether the menu was open.
    pub(crate) fn close_menu(&mut self) -> bool {
        self.selected = None;
        self.menu.take().is_some()
    }

    /// Returns whether the open menu shows what `offered` has.
    pub(crate) fn is_menu_of(&self, offered: &OfferedActions) -> bool {
        self.menu.as_ref().is_some_and(|menu| menu.id == offered.list.id)
    }

    /// Returns what was offered last, at the pointer or else at the caret.
    const fn last_offered(&mut self, is_at_pointer: bool) -> &mut Option<OfferedActions> {
        if is_at_pointer { &mut self.offered_at_pointer } else { &mut self.offered }
    }

    /// Returns what was offered with the list `list`, when that is known.
    fn offered_with(&self, list: QuickActionListId) -> Option<&OfferedActions> {
        [&self.offered, &self.offered_at_pointer].into_iter().flatten().find(|offered| offered.list.id == list)
    }

    /// Returns whether a command waits for an answer, which Escape gives up.
    pub(crate) const fn is_waited_for(&self) -> bool {
        self.wanted_menu.is_some() || self.applied.is_some()
    }
}

/// A menu that opens once the language service has answered.
#[derive(Debug)]
struct WantedMenu {
    /// The command that waits for it.
    command: WaitingCommand,
    /// The window, and what had the keyboard in there when the menu was asked for. It is noted when the editor is drawn next, since a command knows no window.
    asked_from: Option<(AnyWindowHandle, Option<FocusHandle>)>,
}

impl WantedMenu {
    /// Returns whether the keyboard is at another place now than when the menu was asked for, and not in `text` either, where the menu opens (QUICKACT-006).
    fn has_lost_keyboard(&self, text: &FocusHandle, app: &mut App) -> bool {
        let Some((window, asked_from)) = &self.asked_from else { return false };
        // A window that has closed has no keyboard to take.
        let focused = window.update(app, |_, shown, window_app| shown.focused(window_app)).ok().flatten();
        focused.is_some_and(|now| now != *text && asked_from.as_ref() != Some(&now))
    }
}

/// An action that was chosen and is being applied.
#[derive(Debug)]
pub(crate) struct AppliedAction {
    /// The command that applies it.
    pub(crate) command: WaitingCommand,
    /// Whether its changes are known and being made. The change itself moves the caret and the text then, and looks after files that are edited meanwhile.
    pub(crate) is_changing: bool,
    /// Asks for the changes and makes them. Dropping it cancels the request, or gives the change up.
    pub(crate) _task: Task<()>,
}

/// A command that goes on until the language service has answered. An agent reads its end as that of an operation; anyone else is told in the status bar.
#[derive(Debug)]
pub(crate) struct WaitingCommand {
    /// The number of the operation, for an agent.
    operation: Option<u64>,
    /// Whether the status bar says why it failed also when it was an agent's, since something on the screen went with it.
    is_seen: bool,
}

impl WaitingCommand {
    /// Starts one on behalf of whoever runs commands now.
    pub(crate) fn start(app: &mut App) -> Self {
        let is_of_agent = matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_));
        Self { operation: is_of_agent.then(|| AgentOperations::start(app)), is_seen: false }
    }

    /// Lets the status bar say why it failed also when it is an agent's.
    pub(crate) const fn mark_seen(&mut self) {
        self.is_seen = true;
    }

    /// Returns the number of its operation, if it has one.
    pub(crate) const fn operation(&self) -> Option<u64> {
        self.operation
    }

    /// Tells how it ended. What an agent reads of the reason is decided when it reads, in the status bar too (QUICKACT-030).
    pub(crate) fn end(self, outcome: Result<(), TextByReader>, app: &mut App) {
        if let (Some(_), true, Err(message)) = (self.operation, self.is_seen, &outcome) {
            StatusMessage::set_by_reader(app, message.clone());
        }
        match (self.operation, outcome) {
            (Some(operation), outcome) => AgentOperations::end_by_reader(app, operation, outcome),
            (None, Err(message)) => StatusMessage::set_by_reader(app, message),
            (None, Ok(())) => {}
        }
    }

    /// Tells an agent that it was given up for `reason`. A person has done that, and is not told.
    pub(crate) fn give_up(self, reason: &str, app: &mut App) {
        if let Some(operation) = self.operation {
            AgentOperations::end(app, operation, Err(reason.to_owned()));
        }
    }
}

/// What actions are asked for with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AskedActions {
    /// What is selected, empty for a caret.
    selection: Range<ByteOffset>,
    /// Whether that is the place under the pointer (QUICKACT-005).
    is_at_pointer: bool,
    /// The line of the main caret or the pointer.
    line: LineIndex,
    /// The version of the text.
    version: TextVersion,
    /// What the language services know, by the number of changes.
    knowledge: u64,
    /// The number of edits of other documents, which can change what is offered here.
    edits_elsewhere: u64,
    /// The run of the language service.
    service_run: u64,
}

impl AskedActions {
    /// Returns the version of the text.
    pub(crate) const fn version(&self) -> TextVersion {
        self.version
    }

    /// Returns the place under the pointer, or `None` for actions at the caret.
    fn position_at_pointer(&self) -> Option<ByteOffset> {
        self.is_at_pointer.then_some(self.selection.start)
    }

    /// Returns whether both are for the same selection in the same text, at the pointer or at the caret.
    fn is_same_place(&self, other: &Self) -> bool {
        self.selection == other.selection && self.is_at_pointer == other.is_at_pointer && self.version == other.version
    }
}

/// Actions that the language service has offered, at least one.
#[derive(Debug, Clone)]
pub(crate) struct OfferedActions {
    /// The place they are for.
    asked: AskedActions,
    /// The actions.
    list: Rc<QuickActionList>,
    /// Those that turned out not to be possible or to change nothing, and the sentence that says so (QUICKACT-010, QUICKACT-027).
    impossible: HashMap<QuickActionId, String>,
    /// Whether another list was asked for since, so that the language service does not know this one any more (QUICKACT-024).
    is_forgotten: bool,
}

impl OfferedActions {
    /// Returns the glyph that stands for them.
    pub(crate) fn glyph(&self) -> Option<QuickActionGlyph> {
        self.list.most_important_kind().map(QuickActionGlyph::of)
    }

    /// Returns the place under the pointer that they are for, or `None` for those at the caret.
    pub(crate) fn position_at_pointer(&self) -> Option<ByteOffset> {
        self.asked.position_at_pointer()
    }
}

/// Which glyph stands for what is offered (QUICKACT-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuickActionGlyph {
    /// There is a fix for an error.
    Error,
    /// There is a fix for something less.
    Fix,
    /// There are only refactorings.
    Refactoring,
}

impl QuickActionGlyph {
    /// Returns the glyph of a list whose most important action is of `kind`.
    const fn of(kind: QuickActionKind) -> Self {
        match kind {
            QuickActionKind::Error => Self::Error,
            QuickActionKind::Warning | QuickActionKind::Suggestion => Self::Fix,
            QuickActionKind::Refactoring => Self::Refactoring,
        }
    }

    /// Returns its name for automation.
    const fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Fix => "fix",
            Self::Refactoring => "refactoring",
        }
    }

    /// Returns the name of its icon.
    pub(crate) const fn icon(self) -> &'static str {
        match self {
            Self::Error => "quick-actions-error",
            Self::Fix => "quick-actions",
            Self::Refactoring => "quick-actions-refactoring",
        }
    }
}

impl EditorView {
    /// Lets go of the actions and of an open rename when the language host stops, while the returned subscription is kept (QUICKACT-026, RENAME-033).
    pub(crate) fn follow_host_stops(context: &mut Context<'_, Self>) -> Subscription {
        context.observe_global::<LanguageHostStops>(|this, stops_context| {
            this.follow_quick_actions(stops_context);
            this.follow_rename_box(stops_context);
        })
    }

    /// Asks for the actions at the caret once it has rested there, and takes the glyph away when it is not for this line or text any more (QUICKACT-003). While
    /// the box at the pointer tells what is wrong there, that place is asked about at once instead (QUICKACT-005). Costs next to nothing when nothing has
    /// changed.
    pub(crate) fn follow_quick_actions(&mut self, context: &mut Context<'_, Self>) {
        self.forget_actions_of_stopped_host(context);
        if self.visibility() != DocumentVisibility::Shown {
            return;
        }
        self.follow_pointed_place(context);
        let (Some(asked), Some(line)) = (self.place_of_actions(context), self.model().map(EditorModel::caret_line)) else {
            self.forget_quick_actions(context);
            return;
        };
        let actions = &mut self.quick_actions;
        let is_old = actions.offered.take_if(|offered| offered.asked.version != asked.version || offered.asked.line != line).is_some();
        actions.offered_at_pointer.take_if(|offered| offered.asked.version != asked.version);
        if is_old {
            context.notify();
        }
        if self.quick_actions.asked.as_ref() == Some(&asked) {
            return;
        }
        let is_same_place = self.quick_actions.asked.as_ref().is_some_and(|known| known.is_same_place(&asked));
        if !is_same_place {
            self.give_up_quick_actions("The caret or the text has changed.", context);
            self.quick_actions.close_menu();
        }
        // An open menu, and an action chosen from it, go on with the list that they have.
        if self.quick_actions.menu.is_none() && self.quick_actions.applied.is_none() {
            // The pointer has rested already when its box is open.
            let is_urgent = self.quick_actions.wanted_menu.is_some() || (asked.is_at_pointer && !is_same_place);
            let delay = if is_urgent { Duration::ZERO } else { REST_TIME };
            self.ask_for_actions(asked, delay, context);
        }
    }

    /// Drops everything that is known and asked for, and closes the menu.
    pub(crate) fn forget_quick_actions(&mut self, context: &mut Context<'_, Self>) {
        self.give_up_quick_actions("The document has no quick actions any more, or is not on the screen.", context);
        self.quick_actions.asked = None;
        self.quick_actions.task = None;
        self.quick_actions.is_sent = false;
        self.quick_actions.pointed = None;
        let had_actions = [self.quick_actions.offered.take(), self.quick_actions.offered_at_pointer.take()].iter().any(Option::is_some);
        if self.quick_actions.close_menu() || had_actions {
            context.notify();
        }
    }

    /// Drops what the language host offered before it stopped. It is not asked again until the caret moves or something else is known, so that a host that
    /// stops over this very request is not started again and again (QUICKACT-026).
    fn forget_actions_of_stopped_host(&mut self, context: &mut Context<'_, Self>) {
        let stops = LanguageHostStops::count(context);
        if self.quick_actions.seen_stops != stops {
            self.quick_actions.seen_stops = stops;
            self.give_up_quick_actions("The language host has stopped.", context);
            self.quick_actions.close_menu();
            self.quick_actions.task = None;
            self.quick_actions.is_sent = false;
            self.quick_actions.offered = None;
            self.quick_actions.offered_at_pointer = None;
            context.notify();
        }
    }

    /// Gives up the commands that wait for an answer, for `reason`, and the request for the changes of an action (QUICKACT-026). Changes that are being made
    /// go on.
    pub(crate) fn give_up_quick_actions(&mut self, reason: &str, app: &mut App) {
        let applied = self.quick_actions.applied.take_if(|applied| !applied.is_changing);
        self.end_given_up(applied, reason, app);
    }

    /// Does what [`Self::give_up_quick_actions`] does, and gives up changes that are being made too.
    pub(crate) fn give_up_all_of_quick_actions(&mut self, reason: &str, app: &mut App) {
        let applied = self.quick_actions.applied.take();
        self.end_given_up(applied, reason, app);
    }

    /// Ends the command that waits for the menu, and that of `applied`, for `reason`.
    fn end_given_up(&mut self, applied: Option<AppliedAction>, reason: &str, app: &mut App) {
        let applied = applied.map(|applied| applied.command);
        let wanted = self.quick_actions.wanted_menu.take().map(|wanted| wanted.command);
        for command in [wanted, applied].into_iter().flatten() {
            command.give_up(reason, app);
        }
    }

    /// Gives up everything that is under way because the user wants that, with the request for the list. The actions are asked for again only when the caret,
    /// the text or what the language services know has changed, or by the command (QUICKACT-026).
    pub(crate) fn cancel_quick_action_requests(&mut self, app: &mut App) {
        self.give_up_all_of_quick_actions("It was cancelled.", app);
        self.quick_actions.task = None;
        self.quick_actions.is_sent = false;
    }

    /// Notes what has the keyboard in `window` when a menu was asked for since the last time.
    pub(crate) fn note_keyboard_of_wanted_menu(&mut self, window: &Window, app: &App) {
        let Some(wanted) = self.quick_actions.wanted_menu.as_mut().filter(|wanted| wanted.asked_from.is_none()) else { return };
        let focused = window.focused(app);
        // The menu that the command was chosen from gives the keyboard back when it has closed.
        if !focused.as_ref().is_some_and(|focus| PopupFocus::is_popup(focus, app)) {
            wanted.asked_from = Some((window.window_handle(), focused));
        }
    }

    /// Checks that quick actions can be offered here (QUICKACT-020).
    ///
    /// # Errors
    ///
    /// Returns why not: the language has none, or the text cannot be changed.
    pub(crate) fn check_quick_actions(&self, app: &App) -> Result<(), String> {
        if !self.has_quick_actions() || self.model().is_none() {
            return Err("There are no quick actions for this file.".to_owned());
        }
        self.check_access(app)
    }

    /// Opens the menu with what is offered at the caret, or at the pointer while its box is open, or once that is known (QUICKACT-006). Returns the number of
    /// the operation that has started, if any.
    pub(crate) fn want_quick_action_menu(&mut self, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        if self.visibility() != DocumentVisibility::Shown {
            return Err("The document is not on the screen.".to_owned());
        }
        self.follow_quick_actions(context);
        let asked = self.place_of_actions(context).ok_or_else(|| "There are no quick actions for this file.".to_owned())?;
        self.give_up_quick_actions("The quick actions were asked for again.", context);
        context.notify();
        // What was offered before the services knew more is being asked for again, so the menu waits for that.
        if let Some(offered) = self.quick_actions.last_offered(asked.is_at_pointer).as_ref().filter(|offered| offered.asked == asked && !offered.is_forgotten) {
            let list = Rc::clone(&offered.list);
            self.quick_actions.menu = Some(list);
            return Ok(None);
        }
        let command = WaitingCommand::start(context);
        let operation = command.operation();
        self.quick_actions.wanted_menu = Some(WantedMenu { command, asked_from: None });
        if !self.quick_actions.is_sent {
            self.ask_for_actions(asked, Duration::ZERO, context);
        }
        Ok(operation)
    }

    /// Returns the list `list` with its place, when it is for the very place where the caret is now, or was offered at the pointer for the text as it is now.
    pub(crate) fn offered_actions(&self, list: QuickActionListId, app: &App) -> Option<(AskedActions, Rc<QuickActionList>)> {
        let offered = self.quick_actions.offered_with(list)?;
        let place = self.current_place_of(offered, app)?;
        Some((place, Rc::clone(&offered.list)))
    }

    /// Returns the place of `offered` with what is known now, or `None` when the caret or the text has moved on.
    fn current_place_of(&self, offered: &OfferedActions, app: &App) -> Option<AskedActions> {
        self.place_for(offered.position_at_pointer(), app).filter(|place| offered.asked.is_same_place(place))
    }

    /// Remembers that `action` of the list `list` is not possible, as `message` says, for as long as that list is offered (QUICKACT-027).
    pub(crate) fn mark_impossible(&mut self, list: QuickActionListId, action: QuickActionId, message: String) {
        let actions = &mut self.quick_actions;
        let mut known = [&mut actions.offered, &mut actions.offered_at_pointer].into_iter().flatten();
        if let Some(offered) = known.find(|offered| offered.list.id == list) {
            offered.impossible.insert(action, message);
        }
    }

    /// Returns the actions of the list `list` that turned out not to be possible, and why.
    pub(crate) fn impossible_actions(&self, list: QuickActionListId) -> HashMap<QuickActionId, String> {
        self.quick_actions.offered_with(list).map_or_default(|offered| offered.impossible.clone())
    }

    /// Returns the place to ask for, that at the pointer while its box is open and else that of the caret, or `None` when no action can be offered or applied
    /// here: the language has none, or the text cannot be changed.
    fn place_of_actions(&self, app: &App) -> Option<AskedActions> {
        self.place_for(self.pointed_place(), app)
    }

    /// Returns the place `pointed` under the pointer, or that of the caret for `None`, with all that is asked for with.
    pub(crate) fn place_for(&self, pointed: Option<ByteOffset>, app: &App) -> Option<AskedActions> {
        self.check_quick_actions(app).ok()?;
        let model = self.model()?;
        Some(AskedActions {
            selection: pointed.map_or_else(|| model.selection().range(), |position| position..position),
            is_at_pointer: pointed.is_some(),
            line: pointed.map_or_else(|| model.caret_line(), |position| model.snapshot().line_of(position)),
            version: model.version(),
            knowledge: LanguageKnowledge::change_count(app),
            edits_elsewhere: self.edits_elsewhere(app),
            service_run: self.service_run(),
        })
    }

    /// Asks for the actions of `asked` after `delay`, in place of any earlier request.
    fn ask_for_actions(&mut self, asked: AskedActions, delay: Duration, context: &mut Context<'_, Self>) {
        let resting = context.background_executor().timer(delay);
        let place = asked.clone();
        let task = context.spawn(async move |view, task_context| {
            resting.await;
            let sent = view.update(task_context, |this, _| {
                this.quick_actions.is_sent = true;
                this.request_actions(&asked)
            });
            let Ok(Some(request)) = sent else { return };
            let answer = request.await;
            if let Err(error) = view.update(task_context, |this, update_context| this.finish_actions(asked, answer, update_context)) {
                tracing::debug!(%error, "an editor closed before its quick actions were known");
            }
        });
        self.quick_actions.asked = Some(place);
        self.quick_actions.is_sent = false;
        self.quick_actions.task = Some(task);
    }

    /// Sends the request for `asked`, or returns `None` when the text is another one now. The language service forgets the lists before it.
    pub(crate) fn request_actions(&mut self, asked: &AskedActions) -> Option<PendingQuickActions> {
        let snapshot = self.model()?.snapshot();
        if snapshot.version() != asked.version {
            return None;
        }
        let request = self.language_document()?.find_quick_actions(&snapshot, asked.selection.clone());
        for offered in [&mut self.quick_actions.offered, &mut self.quick_actions.offered_at_pointer].into_iter().flatten() {
            offered.is_forgotten = true;
        }
        Some(request)
    }

    /// Takes the answer to the request for `asked`, shows the glyph for it, and opens the menu when a command waits for that and the keyboard has not gone
    /// elsewhere. The answer is dropped when the caret, the pointer or the text has moved on. At the pointer it is of use only with a fix for what is marked
    /// there; a command that waits then goes on with the caret (QUICKACT-005).
    fn finish_actions(&mut self, asked: AskedActions, answer: Result<QuickActionList, LanguageServiceError>, context: &mut Context<'_, Self>) {
        self.quick_actions.task = None;
        self.quick_actions.is_sent = false;
        if !self.place_of_actions(context).is_some_and(|place| place.is_same_place(&asked)) {
            return;
        }
        let outcome = match &answer {
            Ok(list) if list.actions.is_empty() => Err(TextByReader::new("No quick actions here")),
            Ok(_) => Ok(()),
            Err(error) => Err(service_failure("No quick actions", error)),
        };
        let list = answer.inspect_err(|error| tracing::debug!(%error, "the quick actions were not found")).ok();
        let pointed = asked.position_at_pointer();
        if let (Some(position), Some(found)) = (pointed, &list)
            && !self.has_fix_at(found, position)
        {
            self.quick_actions.offered_at_pointer = None;
            self.note_missing_fix(asked);
            self.go_on_at_caret(context);
            return;
        }
        let offered = list.filter(|found| !found.actions.is_empty()).map(|found| OfferedActions {
            asked,
            list: Rc::new(found),
            impossible: HashMap::new(),
            is_forgotten: false,
        });
        let shown = offered.as_ref().map(|offered| Rc::clone(&offered.list));
        *self.quick_actions.last_offered(pointed.is_some()) = offered;
        if let Some(wanted) = self.quick_actions.wanted_menu.take() {
            if outcome.is_ok() && wanted.has_lost_keyboard(&self.focus_handle, context) {
                wanted.command.give_up("The keyboard has gone to another place meanwhile.", context);
            } else {
                if shown.is_some() {
                    self.close_information(context);
                    self.close_parameter_info(context);
                }
                self.quick_actions.menu = shown;
                wanted.command.end(outcome, context);
            }
        }
        context.notify();
    }

    /// Lets the command that waits for a menu at the pointer, if there is one, wait for that at the caret, since nothing fixes what is marked at the pointer.
    fn go_on_at_caret(&mut self, context: &mut Context<'_, Self>) {
        context.notify();
        if self.quick_actions.wanted_menu.is_none() {
            return;
        }
        self.reveal_caret();
        match self.place_of_actions(context) {
            Some(asked) => self.ask_for_actions(asked, Duration::ZERO, context),
            None => self.give_up_quick_actions("There are no quick actions for this file.", context),
        }
    }

    /// Returns the line of the glyph in the margin, which it is and whether its menu is open, or `None` when there is none.
    pub(crate) fn quick_action_glyph(&self) -> Option<(LineIndex, QuickActionGlyph, bool)> {
        let offered = self.quick_actions.offered.as_ref()?;
        Some((offered.asked.line, offered.glyph()?, self.quick_actions.is_menu_of(offered)))
    }

    /// Returns what is offered at the caret, for automation, or `null` when nothing is (QUICKACT-018).
    pub(crate) fn quick_actions_state(&self, app: &App) -> Value {
        self.quick_actions.offered.as_ref().map_or(Value::Null, |offered| self.state_of_offered(offered, app))
    }

    /// Returns what is offered at the pointer, for automation, or `null` while there is no glyph (QUICKACT-005).
    pub(crate) fn quick_actions_at_pointer_state(&self, app: &App) -> Value {
        let shown = self.quick_actions.offered_at_pointer.as_ref().filter(|_| self.quick_action_glyph_at_pointer().is_some());
        let Some((offered, position)) = shown.and_then(|offered| Some((offered, offered.position_at_pointer()?))) else { return Value::Null };
        let mut state = self.state_of_offered(offered, app);
        if let Some(fields) = state.as_object_mut() {
            fields.insert("position".to_owned(), json!(position.get()));
        }
        state
    }

    /// Returns `offered` for automation.
    fn state_of_offered(&self, offered: &OfferedActions, app: &App) -> Value {
        let is_menu_open = self.quick_actions.is_menu_of(offered);
        let mut state = json!({
            "line": offered.asked.line.get().saturating_add(1),
            "glyph": offered.glyph().map(QuickActionGlyph::name),
            "isCurrent": self.current_place_of(offered, app).is_some(),
            "isMenuOpen": is_menu_open,
            "list": offered.list.id.get().to_string(),
            "actions": actions_state(&offered.list.actions, &offered.impossible),
        });
        // Only what is on the screen is there, so that whoever may not see it reads the same as without a preview.
        let selected = self.quick_actions.selected.as_ref().filter(|_| is_menu_open);
        if let (Some(preview), Some(fields)) = (selected.and_then(|selected| selected.state(app)), state.as_object_mut()) {
            fields.insert("preview".to_owned(), preview);
        }
        state
    }
}

/// Returns `actions` for automation, each with the actions of its submenu, and the sentence that says why it is not possible for those in `impossible`.
fn actions_state(actions: &[QuickAction], impossible: &HashMap<QuickActionId, String>) -> Vec<Value> {
    let kind_name = |kind| match kind {
        QuickActionKind::Error => "error",
        QuickActionKind::Warning => "warning",
        QuickActionKind::Suggestion => "suggestion",
        QuickActionKind::Refactoring => "refactoring",
    };
    actions
        .iter()
        .map(|action| {
            let mut entry = json!({
                "action": action.id.get(),
                "title": action.title,
                "group": action.group,
                "kind": kind_name(action.kind),
                "diagnostic": action.diagnostic.as_ref().map(|diagnostic| diagnostic.id.as_str()),
                "rows": actions_state(&action.children, impossible),
            });
            if let (Some(message), Some(fields)) = (impossible.get(&action.id), entry.as_object_mut()) {
                fields.insert("notPossible".to_owned(), json!(message));
            }
            entry
        })
        .collect()
}
