//! The [`SettingsBox`] type: the box Breakpoint Settings (BREAKPOINT-030 to BREAKPOINT-036, BREAKPOINT-090 to BREAKPOINT-099). This file has what it holds and
//! what becomes of it; `settings_box_input.rs` has the pointer and the keys, and `settings_box_view.rs` the drawing.
//!
//! The box keeps nothing of the breakpoint itself: it shows what the breakpoint has and changes it only with the commands of `condition_commands.rs`, which
//! agents run too, or with what these do where no command can run. What it does keep is what the user is typing.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc, time::Duration};

use gpui::{AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, Focusable as _, Pixels, Subscription, Task, WeakEntity};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::EditorView;
use rustide_user_interface::{
    ActiveTheme, BreakpointId, BreakpointService, CommandDispatcher, ListedBreakpoint, REQUIRE_MATCHING_SOURCE, SettingsRegistry, TextField, TextFieldEvent,
    dialog_text_field_style,
};
use rustide_workspace::would_wait_for_itself;

use crate::{
    box_control::{BoxControl, BoxFocus, BoxList},
    breakpoint_target::file_name,
    condition_commands::{CONTINUE, MESSAGE, ON, SET_ACTION, SET_CONDITIONS, SET_DEPENDENCY, SET_ONCE_HIT, SettingsChange, read_action, read_conditions},
    condition_row::{ConditionComparison, ConditionKind, ConditionRow},
    row_argument::RowArgument,
    settings_box_input::OpenList,
};

/// How long "Saved" stands behind what was taken over (BREAKPOINT-092).
const SAVED_TIME: Duration = Duration::from_secs(2);

/// What an agent is told that would change a text box (BREAKPOINT-104).
const TYPED_BY_USER: &str = "Only the user types into the settings of a breakpoint. Use the commands that set what a breakpoint does.";

/// What a box says whose breakpoint is gone.
const NO_BREAKPOINT: &str = "The breakpoint is not there any more.";

/// What the box is opened for (BREAKPOINT-102).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoxStart {
    /// It shows what the breakpoint has.
    AsItIs,
    /// It has a condition to edit, unless there is one.
    Condition,
    /// It has a message to edit, unless there is one.
    Message,
    /// It has the list of the breakpoints to wait for, unless the breakpoint waits for one.
    Waiting,
}

/// A part of the settings that the box saves with a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SavedPart {
    /// A condition of this kind.
    Condition(ConditionKind),
    /// The message.
    Message,
}

/// The condition that is edited.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ConditionDraft {
    /// Its kind.
    kind: ConditionKind,
    /// Its comparison.
    comparison: ConditionComparison,
    /// The kind of the condition that it takes the place of, when that is another one.
    replaces: Option<ConditionKind>,
    /// Why its text could not be taken over.
    problem: Option<String>,
}

/// The message that is edited.
#[derive(Debug, Clone, PartialEq, Eq)]
struct MessageDraft {
    /// Whether the program goes on after it.
    should_go_on: bool,
    /// Why its text could not be taken over.
    problem: Option<String>,
}

/// "Saved" behind something that was taken over, until its time is up.
#[derive(Debug)]
struct SavedNote {
    /// What was taken over.
    part: SavedPart,
    /// Takes the note away.
    _end: Task<()>,
}

/// A condition as the box shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownCondition {
    /// The condition.
    pub(crate) row: ConditionRow,
    /// Whether it is edited.
    pub(crate) is_editing: bool,
    /// Why its text could not be taken over.
    pub(crate) problem: Option<String>,
}

/// The message as the box shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownMessage {
    /// Its text.
    pub(crate) text: String,
    /// Whether the program goes on after it.
    pub(crate) should_go_on: bool,
    /// Whether it is edited.
    pub(crate) is_editing: bool,
    /// Why its text could not be taken over.
    pub(crate) problem: Option<String>,
}

/// The box Breakpoint Settings of one breakpoint, which an editor holds as its embedded box.
#[derive(Debug)]
pub(crate) struct SettingsBox {
    /// The breakpoint.
    pub(crate) id: BreakpointId,
    /// The breakpoints.
    pub(crate) service: Entity<BreakpointService>,
    /// The editor that the box is in.
    pub(crate) editor: WeakEntity<EditorView>,
    /// The condition that is edited.
    condition: Option<ConditionDraft>,
    /// The text box of that condition.
    pub(crate) condition_field: Entity<TextField>,
    /// The message that is edited.
    message: Option<MessageDraft>,
    /// The text box of that message.
    pub(crate) message_field: Entity<TextField>,
    /// Whether the check box of BREAKPOINT-095 is checked while no breakpoint is chosen yet.
    has_empty_wait: bool,
    /// "Saved" behind a row.
    saved: Option<SavedNote>,
    /// The focus of the controls.
    pub(crate) focus: BoxFocus,
    /// The control that gets the focus with the next drawing.
    pub(crate) wanted_focus: Option<BoxControl>,
    /// The list that is open.
    pub(crate) list: Option<OpenList>,
    /// Where the controls with a list were drawn.
    pub(crate) places: Rc<RefCell<BTreeMap<BoxList, Bounds<Pixels>>>>,
    /// What takes a text over that loses the focus, with the window that it watches.
    pub(crate) focus_watch: Option<(AnyWindowHandle, [Subscription; 2])>,
    /// Whether something else is taking the place of the box, its document closes or Rustide ends, when no command can run for it.
    is_going: bool,
    /// The subscriptions to the breakpoints, the theme, the settings, the text boxes and the end of the editor.
    _subscriptions: [Subscription; 6],
}

/// Returns, for the arguments of a command, how it changes the settings of a breakpoint, or why it cannot.
type ReadPart = fn(&CommandArguments) -> Result<SettingsChange, String>;

/// Runs `command` with `arguments`, which changes the breakpoint.
///
/// # Errors
///
/// Returns what the command said when it changed nothing.
fn run_setting(command: CommandId, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    match CommandDispatcher::run(command, arguments, app) {
        CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => Err(message),
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } | CommandOutcome::Unknown => Ok(()),
    }
}

impl SettingsBox {
    /// Creates the box of the breakpoint `id` of `service` for `editor`.
    pub(crate) fn new(id: BreakpointId, service: &Entity<BreakpointService>, editor: &Entity<EditorView>, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let mut text_box = || context.new(|field_context| TextField::new("", style, field_context).keeping_focus().changed_by_user_only(TYPED_BY_USER));
        let (condition_field, message_field) = (text_box(), text_box());
        let focus = BoxFocus::new(&condition_field.focus_handle(context), &message_field.focus_handle(context), context);
        let subscriptions = [
            context.observe(service, |this, _, observer_context| this.follow_breakpoint(observer_context)),
            context.observe_global::<ActiveTheme>(|_, theme_context| Self::changed(theme_context)),
            context.observe_global::<SettingsRegistry>(|_, observer_context| observer_context.notify()),
            context.subscribe(&condition_field, |this, _, event: &TextFieldEvent, field_context| this.follow_condition_text(event, field_context)),
            context.subscribe(&message_field, |this, _, event: &TextFieldEvent, field_context| this.follow_message_text(event, field_context)),
            context.observe_release(editor, |this, _, release_context| this.finish_for_good(release_context)),
        ];
        Self {
            id,
            service: service.clone(),
            editor: editor.downgrade(),
            condition: None,
            condition_field,
            message: None,
            message_field,
            has_empty_wait: false,
            saved: None,
            focus,
            wanted_focus: Some(BoxControl::Conditions),
            list: None,
            places: Rc::default(),
            focus_watch: None,
            is_going: false,
            _subscriptions: subscriptions,
        }
    }

    /// Returns the breakpoint, or `None` once it was removed.
    pub(crate) fn listed<'app>(&self, app: &'app App) -> Option<&'app ListedBreakpoint> {
        self.service.read(app).get(self.id)
    }

    /// Returns the arguments that name the breakpoint to a command.
    ///
    /// # Errors
    ///
    /// Returns that it was removed.
    pub(crate) fn arguments(&self, app: &App) -> Result<CommandArguments, String> {
        self.listed(app).map(RowArgument::arguments_for_breakpoint).ok_or_else(|| NO_BREAKPOINT.to_owned())
    }

    /// Returns what the link says that names the place of the breakpoint (BREAKPOINT-099).
    pub(crate) fn location(&self, app: &App) -> String {
        let place = self.listed(app).map_or_default(place_text);
        if SettingsRegistry::get(app, &REQUIRE_MATCHING_SOURCE) { format!("{place}, Must match source") } else { place }
    }

    /// Returns the conditions that the breakpoint has.
    fn saved_conditions(&self, app: &App) -> Vec<ConditionRow> {
        self.listed(app).map_or_default(|listed| ConditionRow::all_of(&listed.breakpoint.settings))
    }

    /// Returns the conditions as the box shows them: those of the breakpoint, with the edited one in its place.
    pub(crate) fn conditions(&self, app: &App) -> Vec<ShownCondition> {
        let is_replaced = |kind| self.condition.as_ref().is_some_and(|draft| draft.kind == kind || draft.replaces == Some(kind));
        let saved = self.saved_conditions(app).into_iter().filter(|row| !is_replaced(row.kind));
        let mut shown: Vec<ShownCondition> = saved.map(|row| ShownCondition { row, is_editing: false, problem: None }).collect();
        shown.extend(self.condition.as_ref().map(|draft| ShownCondition { row: self.draft_row(draft, app), is_editing: true, problem: draft.problem.clone() }));
        shown.sort_by_key(|condition| condition.row.kind);
        shown
    }

    /// Returns `draft` with the text that is in its box.
    fn draft_row(&self, draft: &ConditionDraft, app: &App) -> ConditionRow {
        ConditionRow { kind: draft.kind, comparison: draft.comparison, text: self.condition_field.read(app).text().to_owned() }
    }

    /// Returns whether Add condition adds one now (BREAKPOINT-092).
    pub(crate) fn can_add_condition(&self, app: &App) -> bool {
        self.condition.is_none() && self.saved_conditions(app).len() == 1
    }

    /// Returns the message as the box shows it, or `None` when there is none.
    pub(crate) fn message(&self, app: &App) -> Option<ShownMessage> {
        if let Some(MessageDraft { should_go_on, problem }) = &self.message {
            let text = self.message_field.read(app).text().to_owned();
            return Some(ShownMessage { text, should_go_on: *should_go_on, is_editing: true, problem: problem.clone() });
        }
        let action = self.listed(app)?.breakpoint.settings.action.as_ref()?;
        Some(ShownMessage { text: action.message.text().to_owned(), should_go_on: action.should_go_on, is_editing: false, problem: None })
    }

    /// Returns whether the breakpoint is switched off once hit.
    pub(crate) fn is_disabled_once_hit(&self, app: &App) -> bool {
        self.listed(app).is_some_and(|listed| listed.breakpoint.settings.is_disabled_once_hit)
    }

    /// Returns whether the check box of BREAKPOINT-095 is checked although no breakpoint is chosen yet.
    pub(crate) const fn has_empty_wait(&self) -> bool {
        self.has_empty_wait
    }

    /// Returns the breakpoint that this one waits for.
    pub(crate) fn awaited<'app>(&self, app: &'app App) -> Option<&'app ListedBreakpoint> {
        self.service.read(app).get(self.listed(app)?.breakpoint.settings.waits_for?)
    }

    /// Returns the breakpoints that this one can wait for, by file and place: all others that do not wait for it, also through others (BREAKPOINT-095).
    pub(crate) fn awaitable<'app>(&self, app: &'app App) -> impl Iterator<Item = &'app ListedBreakpoint> {
        let (id, service) = (self.id, self.service.read(app));
        let awaited_by = |waiting| service.get(waiting).and_then(|listed| listed.breakpoint.settings.waits_for);
        service.all().iter().filter(move |listed| !would_wait_for_itself(id, listed.id, awaited_by))
    }

    /// Returns whether "Saved" stands behind `part` now.
    pub(crate) fn is_note_behind(&self, part: SavedPart) -> bool {
        self.saved.as_ref().is_some_and(|note| note.part == part)
    }

    /// Returns whether a text was typed that is not taken over, so that closing the box changes the breakpoint (BREAKPOINT-104).
    pub(crate) fn has_untaken_text(&self, app: &App) -> bool {
        self.conditions_to_save(app).is_some() || self.message_to_save(app).is_some()
    }

    /// Prepares the box for what it is opened for, and gives the focus to what that is about.
    ///
    /// # Errors
    ///
    /// Returns why another condition that is edited could not be taken over.
    pub(crate) fn start(&mut self, start: BoxStart, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.wanted_focus = Some(self.edited_control());
        match start {
            BoxStart::Condition if self.conditions(context).is_empty() => self.edit_new_condition(context)?,
            BoxStart::Message if self.message(context).is_none() => self.edit_message(context),
            BoxStart::Waiting => {
                self.has_empty_wait = self.awaited(context).is_none();
                self.wanted_focus = Some(BoxControl::List(BoxList::Awaited));
            }
            BoxStart::AsItIs | BoxStart::Condition | BoxStart::Message => {}
        }
        Self::changed(context);
        Ok(())
    }

    /// Returns the control that has the focus at first: a text that is edited, or else the first check box.
    pub(crate) const fn edited_control(&self) -> BoxControl {
        match (&self.condition, &self.message) {
            (Some(_), _) => BoxControl::ConditionText,
            (None, Some(_)) => BoxControl::MessageText,
            (None, None) => BoxControl::Conditions,
        }
    }

    /// Adds a condition to edit, of the first kind that the breakpoint has no condition of.
    ///
    /// # Errors
    ///
    /// Returns why the condition that is edited could not be taken over.
    pub(crate) fn edit_new_condition(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.end_condition(context)?;
        let saved = self.saved_conditions(context);
        if let Some(kind) = ConditionKind::ALL.into_iter().find(|kind| saved.iter().all(|row| row.kind != *kind)) {
            self.edit_condition(ConditionDraft { kind, comparison: kind.first_comparison(), replaces: None, problem: None }, "", context);
        }
        Ok(())
    }

    /// Edits the condition of `kind` that the breakpoint has.
    ///
    /// # Errors
    ///
    /// Returns why the condition that is edited could not be taken over.
    pub(crate) fn edit_saved_condition(&mut self, kind: ConditionKind, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.end_condition(context)?;
        if let Some(ConditionRow { comparison, text, .. }) = self.saved_conditions(context).into_iter().find(|row| row.kind == kind) {
            self.edit_condition(ConditionDraft { kind, comparison, replaces: None, problem: None }, &text, context);
        }
        Ok(())
    }

    /// Makes `draft` the condition that is edited, with `text` in its box.
    fn edit_condition(&mut self, draft: ConditionDraft, text: &str, context: &mut Context<'_, Self>) {
        self.condition = Some(draft);
        show_text(&self.condition_field, text, context);
        self.wanted_focus = Some(BoxControl::ConditionText);
        Self::changed(context);
    }

    /// Edits the message that the breakpoint has, or a new one.
    pub(crate) fn edit_message(&mut self, context: &mut Context<'_, Self>) {
        if self.message.is_none() {
            let (text, should_go_on) = self.message(context).map_or_else(|| (String::new(), true), |shown| (shown.text, shown.should_go_on));
            self.message = Some(MessageDraft { should_go_on, problem: None });
            show_text(&self.message_field, &text, context);
        }
        self.wanted_focus = Some(BoxControl::MessageText);
        Self::changed(context);
    }

    /// Drops the condition that is edited (BREAKPOINT-096).
    pub(crate) fn drop_condition(&mut self, context: &mut Context<'_, Self>) {
        self.condition = None;
        self.wanted_focus = Some(BoxControl::Conditions);
        Self::changed(context);
    }

    /// Drops the message that is edited.
    pub(crate) fn drop_message(&mut self, context: &mut Context<'_, Self>) {
        self.message = None;
        self.wanted_focus = Some(BoxControl::Actions);
        Self::changed(context);
    }

    /// Returns the conditions that the breakpoint has once the edited one is taken over, or `None` when that changes nothing or there is no text yet.
    fn conditions_to_save(&self, app: &App) -> Option<Vec<ConditionRow>> {
        let draft = self.condition.as_ref()?;
        let row = self.draft_row(draft, app);
        let mut rows = self.saved_conditions(app);
        if row.text.trim().is_empty() || (draft.replaces.is_none_or(|kind| kind == row.kind) && rows.contains(&row)) {
            return None;
        }
        rows.retain(|known| known.kind != row.kind && Some(known.kind) != draft.replaces);
        rows.push(row);
        Some(rows)
    }

    /// Returns the message that has to be saved, with whether the program goes on, or `None` when nothing has changed or there is no text yet.
    fn message_to_save(&self, app: &App) -> Option<(String, bool)> {
        let draft = self.message.as_ref()?;
        let text = self.message_field.read(app).text().to_owned();
        let known = self.listed(app).and_then(|listed| listed.breakpoint.settings.action.as_ref());
        let is_known = known.is_some_and(|action| action.message.text() == text && action.should_go_on == draft.should_go_on);
        (!text.trim().is_empty() && !is_known).then_some((text, draft.should_go_on))
    }

    /// Takes the text of the edited condition over (BREAKPOINT-033). An empty one stays as it is.
    ///
    /// # Errors
    ///
    /// Returns why it makes no sense. It is marked as wrong then.
    pub(crate) fn take_condition(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(draft) = &self.condition else { return Ok(()) };
        let kind = draft.kind;
        if self.condition_field.read(context).text().trim().is_empty() {
            return Ok(());
        }
        if let Some(rows) = self.conditions_to_save(context)
            && let Err(problem) = self.save_conditions(&rows, SavedPart::Condition(kind), context)
        {
            let marked = self.problem_of(&problem, context);
            if let Some(refused) = &mut self.condition {
                refused.problem = marked;
            }
            Self::changed(context);
            return Err(problem);
        }
        self.condition = None;
        Self::changed(context);
        Ok(())
    }

    /// Takes the text of the edited message over, as [`Self::take_condition`] does.
    ///
    /// # Errors
    ///
    /// Returns why it makes no sense. It is marked as wrong then.
    pub(crate) fn take_message(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.message.is_none() || self.message_field.read(context).text().trim().is_empty() {
            return Ok(());
        }
        if let Some((text, should_go_on)) = self.message_to_save(context)
            && let Err(problem) = self.save_message(&text, should_go_on, context)
        {
            let marked = self.problem_of(&problem, context);
            if let Some(refused) = &mut self.message {
                refused.problem = marked;
            }
            Self::changed(context);
            return Err(problem);
        }
        self.message = None;
        Self::changed(context);
        Ok(())
    }

    /// Ends editing a condition: its text is taken over, and an empty one is dropped.
    ///
    /// # Errors
    ///
    /// Returns why the text makes no sense. It gets the focus then.
    fn end_condition(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.take_condition(context).inspect_err(|_| self.wanted_focus = Some(BoxControl::ConditionText))?;
        self.condition = None;
        Ok(())
    }

    /// Takes over what is edited, so that the box can close, and drops empty texts (BREAKPOINT-098).
    ///
    /// # Errors
    ///
    /// Returns why a text makes no sense. It gets the focus then, and the box has to stay.
    pub(crate) fn finish(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.end_condition(context)?;
        self.take_message(context).inspect_err(|_| self.wanted_focus = Some(BoxControl::MessageText))?;
        self.message = None;
        Ok(())
    }

    /// Does what [`Self::finish`] does for something that is about to take the place of the box in its editor. What the user typed is the user's, whoever
    /// wants the place (BREAKPOINT-104).
    ///
    /// # Errors
    ///
    /// Returns why a text makes no sense. The box has to stay then.
    pub(crate) fn finish_for_another(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.is_going = true;
        let finished = self.finish(context);
        self.is_going = false;
        finished
    }

    /// Takes over what is edited, because the document closes or Rustide ends. A text that makes no sense is dropped (BREAKPOINT-098).
    pub(crate) fn finish_for_good(&mut self, context: &mut Context<'_, Self>) {
        self.is_going = true;
        for taken in [self.take_condition(context), self.take_message(context)] {
            if let Err(message) = taken {
                tracing::debug!(message, "a text in the settings of a breakpoint was dropped");
            }
        }
    }

    /// Returns `problem` for the row whose text caused it. One that an agent's command caused marks nothing that the user typed.
    fn problem_of(&self, problem: &str, app: &App) -> Option<String> {
        (self.is_going || !matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_))).then(|| problem.to_owned())
    }

    /// Changes the breakpoint as `command` with `arguments` does, which finds in them what `read` returns. While the box is going that is done without the
    /// command: its editor may be in use, and an ending Rustide runs none.
    ///
    /// # Errors
    ///
    /// Returns why nothing has changed.
    fn save(&self, command: CommandId, read: ReadPart, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        if !self.is_going {
            return run_setting(command, arguments, app);
        }
        let change = read(arguments)?;
        let mut settings = self.listed(app).ok_or(NO_BREAKPOINT)?.breakpoint.settings.clone();
        change(&mut settings);
        let id = self.id;
        self.service.update(app, |service, context| service.set_settings(vec![(id, settings)], context)).map_err(|error| error.to_string())
    }

    /// Makes `rows` all conditions of the breakpoint, and says so behind `part`.
    ///
    /// # Errors
    ///
    /// Returns what the command said when it changed nothing.
    fn save_conditions(&mut self, rows: &[ConditionRow], part: SavedPart, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.save(SET_CONDITIONS, read_conditions, &ConditionRow::add_to(rows, self.arguments(context)?), context)?;
        self.say_saved(part, context);
        Ok(())
    }

    /// Makes `text` the message of the breakpoint, after which the program goes on when it `should_go_on`.
    ///
    /// # Errors
    ///
    /// Returns what the command said when it changed nothing.
    fn save_message(&mut self, text: &str, should_go_on: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        let arguments = self.arguments(context)?.with(MESSAGE.name, text).with(CONTINUE.name, should_go_on.to_string());
        self.save(SET_ACTION, read_action, &arguments, context)?;
        self.say_saved(SavedPart::Message, context);
        Ok(())
    }

    /// Shows "Saved" behind `part` for a moment.
    fn say_saved(&mut self, part: SavedPart, context: &Context<'_, Self>) {
        let end = context.spawn(async move |this, task_context| {
            task_context.background_executor().timer(SAVED_TIME).await;
            let taken_away = this.update(task_context, |shown, update_context| {
                shown.saved = None;
                update_context.notify();
            });
            if taken_away.is_err() {
                tracing::debug!("the settings of a breakpoint closed before their note was taken away");
            }
        });
        self.saved = Some(SavedNote { part, _end: end });
    }

    /// Removes the condition of `kind` from the breakpoint.
    pub(crate) fn remove_condition(&mut self, kind: ConditionKind, context: &mut Context<'_, Self>) {
        let mut rows = self.saved_conditions(context);
        rows.retain(|row| row.kind != kind);
        self.change(SET_CONDITIONS, |arguments| ConditionRow::add_to(&rows, arguments), context);
        self.wanted_focus = Some(BoxControl::Conditions);
    }

    /// Presses the check box Conditions: it adds a condition to edit, or removes all conditions (BREAKPOINT-092).
    ///
    /// # Errors
    ///
    /// Returns why no condition could be added.
    pub(crate) fn toggle_conditions(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.conditions(context).is_empty() {
            return self.edit_new_condition(context);
        }
        self.condition = None;
        if !self.saved_conditions(context).is_empty() {
            self.change(SET_CONDITIONS, |arguments| arguments, context);
        }
        Self::changed(context);
        Ok(())
    }

    /// Presses the check box Actions: it shows a message to edit, or removes the message (BREAKPOINT-094).
    pub(crate) fn toggle_actions(&mut self, context: &mut Context<'_, Self>) {
        if self.message(context).is_none() {
            self.edit_message(context);
            return;
        }
        self.message = None;
        if self.message(context).is_some() {
            self.change(SET_ACTION, |arguments| arguments, context);
        }
        Self::changed(context);
    }

    /// Presses the check box Continue code execution, which is saved with the message, at once when that is taken over (BREAKPOINT-094).
    pub(crate) fn toggle_continue(&mut self, context: &mut Context<'_, Self>) {
        if let Some(draft) = &mut self.message {
            draft.should_go_on = !draft.should_go_on;
        } else if let Some(ShownMessage { text, should_go_on, .. }) = self.message(context)
            && let Err(message) = self.save_message(&text, !should_go_on, context)
        {
            tracing::debug!(message, "whether the program goes on was not saved");
        }
        Self::changed(context);
    }

    /// Presses the check box Disable breakpoint once hit.
    pub(crate) fn toggle_once_hit(&mut self, context: &mut Context<'_, Self>) {
        let is_on = !self.is_disabled_once_hit(context);
        self.change(SET_ONCE_HIT, |arguments| arguments.with(ON.name, is_on.to_string()), context);
    }

    /// Presses the check box Only enable when the following breakpoint is hit: it shows the list, or lets the breakpoint wait for none (BREAKPOINT-095).
    pub(crate) fn toggle_waiting(&mut self, context: &mut Context<'_, Self>) {
        if self.awaited(context).is_some() {
            self.change(SET_DEPENDENCY, |arguments| arguments, context);
        } else {
            self.has_empty_wait = !self.has_empty_wait;
            self.wanted_focus = self.has_empty_wait.then_some(BoxControl::List(BoxList::Awaited));
        }
        Self::changed(context);
    }

    /// Runs `command` for the breakpoint, with the arguments that `complete` makes of those that name it. The status bar says why when nothing changed.
    fn change(&self, command: CommandId, complete: impl FnOnce(CommandArguments) -> CommandArguments, app: &mut App) {
        let outcome = self.arguments(app).and_then(|arguments| run_setting(command, &complete(arguments), app));
        if let Err(message) = outcome {
            tracing::debug!(%command, message, "the settings of a breakpoint stay as they are");
        }
    }

    /// Chooses `kind`, `comparison` or both in the lists of the condition of the kind `row` (BREAKPOINT-093).
    ///
    /// # Errors
    ///
    /// Returns why that cannot be chosen. Nothing has changed then.
    pub(crate) fn choose(
        &mut self,
        row: ConditionKind,
        kind: Option<ConditionKind>,
        comparison: Option<ConditionComparison>,
        context: &mut Context<'_, Self>,
    ) -> Result<(), String> {
        let shown = self.conditions(context);
        let chosen = shown.iter().find(|condition| condition.row.kind == row).ok_or("The settings have no condition of that kind.")?;
        let new_kind = kind.unwrap_or(row);
        if new_kind != row && shown.iter().any(|condition| condition.row.kind == new_kind) {
            return Err("There is a condition of that kind already.".to_owned());
        }
        let kept = if new_kind == row { chosen.row.comparison } else { new_kind.first_comparison() };
        let new_comparison = comparison.unwrap_or(kept);
        if new_comparison.kind() != new_kind {
            return Err("A condition of that kind has no such comparison.".to_owned());
        }
        if let Some(draft) = self.condition.as_mut().filter(|draft| draft.kind == row) {
            (draft.kind, draft.comparison, draft.problem) = (new_kind, new_comparison, None);
            if new_kind != row {
                show_text(&self.condition_field, "", context);
            }
            self.wanted_focus = Some(BoxControl::ConditionText);
            Self::changed(context);
        } else if new_kind == row {
            let mut rows = self.saved_conditions(context);
            rows.iter_mut().filter(|known| known.kind == row).for_each(|known| known.comparison = new_comparison);
            self.save_conditions(&rows, SavedPart::Condition(row), context)?;
        } else {
            self.edit_condition(ConditionDraft { kind: new_kind, comparison: new_comparison, replaces: Some(row), problem: None }, "", context);
        }
        Ok(())
    }

    /// Follows the text box of the condition.
    fn follow_condition_text(&mut self, event: &TextFieldEvent, context: &mut Context<'_, Self>) {
        match event {
            TextFieldEvent::Changed => {
                if let Some(draft) = &mut self.condition {
                    draft.problem = None;
                }
                Self::changed(context);
            }
            TextFieldEvent::Submitted(_) => {
                let kind = self.condition.as_ref().map(|draft| draft.kind);
                if self.take_condition(context).is_ok() && self.condition.is_none() {
                    self.wanted_focus = kind.map(BoxControl::ConditionLink);
                }
            }
            TextFieldEvent::Cancelled => self.drop_condition(context),
        }
    }

    /// Follows the text box of the message.
    fn follow_message_text(&mut self, event: &TextFieldEvent, context: &mut Context<'_, Self>) {
        match event {
            TextFieldEvent::Changed => {
                if let Some(draft) = &mut self.message {
                    draft.problem = None;
                }
                Self::changed(context);
            }
            TextFieldEvent::Submitted(_) => {
                if self.take_message(context).is_ok() && self.message.is_none() {
                    self.wanted_focus = Some(BoxControl::MessageLink);
                }
            }
            TextFieldEvent::Cancelled => self.drop_message(context),
        }
    }

    /// Follows the breakpoint, whoever changes it.
    fn follow_breakpoint(&mut self, context: &mut Context<'_, Self>) {
        self.has_empty_wait &= self.awaited(context).is_none();
        Self::changed(context);
    }

    /// Draws the box anew and lets it have the place and the height that it needs now.
    fn changed(context: &mut Context<'_, Self>) {
        context.notify();
        let this = context.weak_entity();
        context.defer(move |app| Self::settle(&this, app));
    }

    /// Puts the box `this` below the line of its breakpoint, as high as its content is, or takes it away when the breakpoint is gone (BREAKPOINT-090).
    fn settle(this: &WeakEntity<Self>, app: &mut App) {
        let Some(shown) = this.upgrade() else { return };
        let Some(editor) = shown.read(app).editor.upgrade() else { return };
        let known = editor.read(app);
        let Some(there) = known.embedded_box().filter(|embedded| embedded.view.entity_id() == shown.entity_id()) else { return };
        let Some(wanted) = Self::embedded(&shown, app) else {
            editor.update(app, EditorView::remove_embedded_box);
            return;
        };
        let has_same_height = (wanted.height - there.height).abs() < f32::EPSILON;
        if has_same_height && known.embedded_place().is_some_and(|(line, _)| line == wanted.line) {
            return;
        }
        if let Err(message) = editor.update(app, |view, view_context| view.embed_box(wanted, view_context)) {
            tracing::debug!(message, "the settings of a breakpoint could not be moved");
        }
    }
}

/// Puts `text` into `field`, all of it selected, so that typing replaces it.
fn show_text(field: &Entity<TextField>, text: &str, app: &mut App) {
    field.update(app, |shown, context| {
        shown.set_text(text, context);
        shown.select_all(context);
    });
}

/// Returns what the box calls the place of `listed`, such as "Program.cs, Line: 55, Character: 5".
pub(crate) fn place_text(listed: &ListedBreakpoint) -> String {
    let breakpoint = &listed.breakpoint;
    format!("{}, Line: {}, Character: {}", file_name(&breakpoint.path), breakpoint.line(), breakpoint.column())
}
