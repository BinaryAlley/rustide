//! What the pointer and the keys do in the box Breakpoint Settings (BREAKPOINT-093 to BREAKPOINT-097).

use gpui::{App, AppContext as _, Context, Entity, KeyDownEvent, Pixels, Subscription, Window};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandParameter};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, DialogKey, MenuChoice, MenuPopup, MenuPopupEvent, RunCommandAction, move_focus, to_pixels};

use crate::{
    box_control::{BoxControl, BoxList},
    breakpoint_commands::{CONDITIONS, LABELS, SWITCH, TOGGLE},
    breakpoint_target::{CHARACTER, FILE, LINE},
    condition_commands::{AWAITED_CHARACTER, AWAITED_FILE, AWAITED_LINE, SET_DEPENDENCY},
    condition_row::{ConditionComparison, ConditionKind},
    row_argument::RowArgument,
    settings_box::{SettingsBox, ShownCondition, place_text},
    settings_box_commands::{CHOOSE, CLOSE, COMPARISON, KIND, ROW, SET_FILTER},
    window_commands::GO_TO_SOURCE,
};

/// What tests find the rows of an open list by, with the index of the row behind it.
const CHOICE_NAME: &str = "breakpoint-box-choice";

/// What the ids of the commands begin with that act on the text of the active document.
const DOCUMENT_PREFIXES: [&str; 2] = ["editor.", "quick-find."];

/// The other commands with a shortcut that works everywhere which act on that text, on its caret or on its breakpoints. Those that act on the text box in use,
/// such as Paste, are none of them.
const DOCUMENT_COMMANDS: [&str; 21] = [
    "edit.close-quick-info",
    "edit.collapse-to-definitions",
    "edit.find-all-references",
    "edit.go-to-base",
    "edit.go-to-definition",
    "edit.go-to-implementation",
    "edit.go-to-line",
    "edit.incremental-search",
    "edit.peek-definition",
    "edit.quick-find",
    "edit.quick-info",
    "edit.quick-replace",
    "edit.remove-and-sort-usings",
    "edit.rename",
    "edit.reverse-incremental-search",
    "edit.show-clipboard-history",
    TOGGLE.as_str(),
    SWITCH.as_str(),
    CONDITIONS.as_str(),
    LABELS.as_str(),
    "edit.format-document",
];

/// A list that is open.
#[derive(Debug)]
pub(crate) struct OpenList {
    /// Which one it is.
    list: BoxList,
    /// The popup that shows it.
    pub(crate) popup: Entity<MenuPopup>,
    /// Follows the list until it closes.
    _subscription: Subscription,
}

/// Returns whether `command` acts on the text of the active document, its caret or its breakpoints, so that its shortcut does nothing in the box
/// (BREAKPOINT-097).
fn acts_on_document(command: CommandId) -> bool {
    let id = command.as_str();
    DOCUMENT_COMMANDS.contains(&id) || DOCUMENT_PREFIXES.iter().any(|prefix| id.starts_with(prefix))
}

/// Runs `command` with `arguments` once what is under way in the box has ended, since the command may change the box itself.
fn run_later(command: CommandId, arguments: CommandArguments, app: &mut App) {
    app.defer(move |later_app| {
        let outcome = CommandDispatcher::run_for(later_app, CommandOrigin::User, |user_app| CommandDispatcher::run(command, &arguments, user_app));
        tracing::debug!(%command, ?outcome, "a control of the settings of a breakpoint was used");
    });
}

impl SettingsBox {
    /// Returns the controls that are shown and can be used, in the order in which Tab goes through them.
    pub(crate) fn controls(&self, app: &App) -> Vec<BoxControl> {
        let mut controls = vec![BoxControl::Location, BoxControl::Conditions];
        for ShownCondition { row, is_editing, .. } in self.conditions(app) {
            controls.extend([BoxList::Kind(row.kind), BoxList::Comparison(row.kind)].map(BoxControl::List));
            controls.extend(if is_editing {
                [BoxControl::ConditionText, BoxControl::ConditionCancel]
            } else {
                [BoxControl::ConditionLink(row.kind), BoxControl::ConditionCross(row.kind)]
            });
        }
        controls.extend(self.can_add_condition(app).then_some(BoxControl::AddCondition));
        controls.push(BoxControl::Actions);
        if let Some(message) = self.message(app) {
            controls.extend(if message.is_editing {
                [BoxControl::MessageText, BoxControl::MessageCancel]
            } else {
                [BoxControl::MessageLink, BoxControl::MessageCross]
            });
            controls.push(BoxControl::Continue);
        }
        controls.extend([BoxControl::OnceHit, BoxControl::Waits]);
        controls.extend((self.has_empty_wait() || self.awaited(app).is_some()).then_some(BoxControl::List(BoxList::Awaited)));
        controls.push(BoxControl::Close);
        controls
    }

    /// Does what a click on `control` does, and what Space and Enter do while it has the focus.
    pub(crate) fn press(&mut self, control: BoxControl, window: &mut Window, context: &mut Context<'_, Self>) {
        match control {
            BoxControl::Location => self.show_statement(context),
            BoxControl::Conditions => note(self.toggle_conditions(context)),
            BoxControl::List(list) => self.open_list(list, window, context),
            BoxControl::ConditionCancel => self.drop_condition(context),
            BoxControl::ConditionLink(kind) => note(self.edit_saved_condition(kind, context)),
            BoxControl::ConditionCross(kind) => self.remove_condition(kind, context),
            BoxControl::AddCondition => note(self.edit_new_condition(context)),
            BoxControl::Actions | BoxControl::MessageCross => self.toggle_actions(context),
            BoxControl::MessageLink => self.edit_message(context),
            BoxControl::MessageCancel => self.drop_message(context),
            BoxControl::Continue => self.toggle_continue(context),
            BoxControl::OnceHit => self.toggle_once_hit(context),
            BoxControl::Waits => self.toggle_waiting(context),
            BoxControl::Close => self.close_later(context),
            // A press in a text box is its own.
            BoxControl::ConditionText | BoxControl::MessageText => {}
        }
        context.notify();
    }

    /// Returns the arguments that name the file of the breakpoint.
    pub(crate) fn file_arguments(&self, app: &App) -> CommandArguments {
        let path = self.listed(app).map(|listed| listed.breakpoint.path.to_string_lossy().into_owned());
        path.into_iter().fold(CommandArguments::default(), |arguments, file| arguments.with(FILE, file))
    }

    /// Closes the box as its command does.
    fn close_later(&self, context: &mut Context<'_, Self>) {
        run_later(CLOSE, self.file_arguments(context), context);
    }

    /// Shows the statement of the breakpoint and gives the keyboard to the text (BREAKPOINT-099).
    fn show_statement(&self, context: &mut Context<'_, Self>) {
        let Ok(arguments) = self.arguments(context) else { return };
        run_later(GO_TO_SOURCE, arguments, context);
        let editor = self.editor.clone();
        context.defer(move |app| {
            if editor.update(app, |view, view_context| view.set_keyboard_inside(false, view_context)).is_err() {
                tracing::debug!("the document of the settings closed before the keyboard went to its text");
            }
        });
    }

    /// Returns the rows of `list`.
    fn choices_of(&self, list: BoxList, app: &App) -> Vec<MenuChoice> {
        match list {
            BoxList::Kind(kind) => self.kind_choices(kind, app),
            BoxList::Comparison(kind) => self.comparison_choices(kind, app),
            BoxList::Awaited => self.awaited_choices(app),
        }
    }

    /// Returns the comparisons that the condition of `kind` can have.
    fn comparison_choices(&self, kind: ConditionKind, app: &App) -> Vec<MenuChoice> {
        let chosen = self.conditions(app).into_iter().find(|condition| condition.row.kind == kind).map(|condition| condition.row.comparison);
        let row = |comparison: &ConditionComparison| MenuChoice {
            label: comparison.label().into(),
            is_checked: chosen == Some(*comparison),
            command: CHOOSE,
            arguments: self.file_arguments(app).with(ROW.name, kind.name()).with(COMPARISON.name, comparison.name()),
        };
        kind.comparisons().iter().map(row).collect()
    }

    /// Returns the kinds that the condition of `kind` can get, and the one that Rustide does not have yet.
    fn kind_choices(&self, kind: ConditionKind, app: &App) -> Vec<MenuChoice> {
        let used: Vec<ConditionKind> = self.conditions(app).iter().map(|condition| condition.row.kind).collect();
        let row = |shown: ConditionKind| MenuChoice {
            label: shown.label().into(),
            is_checked: shown == kind,
            command: CHOOSE,
            arguments: self.file_arguments(app).with(ROW.name, kind.name()).with(KIND.name, shown.name()),
        };
        let mut rows: Vec<MenuChoice> = ConditionKind::ALL.into_iter().filter(|shown| *shown == kind || !used.contains(shown)).map(row).collect();
        rows.push(MenuChoice { label: "Filter".into(), is_checked: false, command: SET_FILTER, arguments: CommandArguments::default() });
        rows
    }

    /// Returns the breakpoints that this one can wait for.
    fn awaited_choices(&self, app: &App) -> Vec<MenuChoice> {
        let Ok(own) = self.arguments(app) else { return Vec::new() };
        let chosen = self.awaited(app).map(|listed| listed.id);
        let names = [(AWAITED_FILE, FILE), (AWAITED_LINE, LINE), (AWAITED_CHARACTER, CHARACTER)];
        self.awaitable(app)
            .map(|listed| {
                let place = RowArgument::arguments_for_breakpoint(listed);
                let with_place = |arguments: CommandArguments, (awaited, name): (CommandParameter, &str)| {
                    place.get(name).into_iter().fold(arguments, |known, value| known.with(awaited.name, value))
                };
                MenuChoice {
                    label: place_text(listed).into(),
                    is_checked: chosen == Some(listed.id),
                    command: SET_DEPENDENCY,
                    arguments: names.into_iter().fold(own.clone(), with_place),
                }
            })
            .collect()
    }

    /// Opens `list` below its control.
    fn open_list(&mut self, list: BoxList, window: &mut Window, context: &mut Context<'_, Self>) {
        let choices = self.choices_of(list, context);
        let Some(place) = self.places.borrow().get(&list).copied().filter(|_| !choices.is_empty()) else { return };
        let popup = context.new(|popup_context| {
            MenuPopup::with_choices(choices, place.bottom_left(), window, popup_context).of_box(list_width(list, popup_context), CHOICE_NAME)
        });
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => this.end_list(popup_context),
        });
        self.list = Some(OpenList { list, popup, _subscription: subscription });
        context.notify();
    }

    /// Forgets the list, which has closed. In the row that is edited the text box gets the focus.
    fn end_list(&mut self, context: &mut Context<'_, Self>) {
        let edited = self.conditions(context).into_iter().find(|condition| condition.is_editing).map(|condition| condition.row.kind);
        if let Some(open) = self.list.take()
            && edited.is_some_and(|kind| [BoxList::Kind(kind), BoxList::Comparison(kind)].contains(&open.list))
        {
            self.wanted_focus = Some(BoxControl::ConditionText);
        }
        context.notify();
    }

    /// Does what the key of `event` says to the box (BREAKPOINT-096). It sees the keys before its controls do, but those of an open list and those that a text
    /// box has a meaning for.
    pub(crate) fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.list.is_some() {
            return;
        }
        let focused = self.focus.focused(window);
        match DialogKey::of(event) {
            Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)) => {
                let handles: Vec<_> = self.controls(context).into_iter().map(|control| self.focus.of(control).clone()).collect();
                move_focus(&handles, direction == DialogKey::NextControl, window, context);
            }
            Some(DialogKey::Confirm | DialogKey::Press | DialogKey::GiveUp) if focused.is_some_and(BoxControl::is_text_box) => return,
            Some(DialogKey::Confirm | DialogKey::Press) => {
                if let Some(control) = focused {
                    self.press(control, window, context);
                }
            }
            Some(DialogKey::GiveUp) => self.close_later(context),
            None => return,
        }
        context.stop_propagation();
        context.notify();
    }

    /// Watches the rows with the text boxes in `window`: a text is taken over when the focus leaves its row (BREAKPOINT-033). It stays while a list of the row
    /// is open and while the user works in another program. When the box comes from another window with its document, which floats or is docked now, the
    /// keyboard has left the rows there, so their texts are taken over too (DOCWELL-067).
    pub(crate) fn watch_focus(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let shown_in = window.window_handle();
        if self.focus_watch.as_ref().is_some_and(|(watched, _)| *watched == shown_in) {
            return;
        }
        let (condition_row, message_row) = (self.focus.condition_row.clone(), self.focus.message_row.clone());
        let subscriptions = [
            context.on_focus_out(&condition_row, window, |this, _, left_window, focus_context| {
                if this.list.is_none() && left_window.is_window_active() {
                    note(this.take_condition(focus_context));
                }
            }),
            context.on_focus_out(&message_row, window, |this, _, left_window, focus_context| {
                if left_window.is_window_active() {
                    note(this.take_message(focus_context));
                }
            }),
        ];
        if self.focus_watch.replace((shown_in, subscriptions)).is_some() {
            let shown = context.weak_entity();
            context.defer(move |app| {
                let taken = shown.update(app, |this, moved_context| {
                    if this.list.is_none() {
                        note(this.take_condition(moved_context));
                    }
                    note(this.take_message(moved_context));
                });
                if taken.is_err() {
                    tracing::debug!("the settings of a breakpoint closed as they came into another window");
                }
            });
        }
    }

    /// Gives the focus to the control that is to have it, if the focus is in the box, and to the first check box when the control that has it is gone.
    pub(crate) fn follow_focus(&mut self, window: &Window, context: &mut Context<'_, Self>) {
        let is_gone = self.list.is_none() && self.focus.focused(window).is_some_and(|control| !self.controls(context).contains(&control));
        let Some(wanted) = self.wanted_focus.take().or_else(|| is_gone.then_some(BoxControl::Conditions)) else { return };
        let focus = self.focus.clone();
        window.defer(context, move |focus_window, app| {
            if focus.is_inside(focus_window) {
                focus_window.focus(focus.of(wanted), app);
            }
        });
    }
}

/// Lets the shortcut of `action` do nothing when its command acts on the document (BREAKPOINT-097). Every other one goes on to where shortcuts run.
pub(crate) fn take_shortcut(action: &RunCommandAction, _: &mut Window, app: &mut App) {
    if !acts_on_document(action.command) {
        app.propagate();
    }
}

/// Writes down that a text which lost the focus makes no sense. The user sees why below its row.
fn note(outcome: Result<(), String>) {
    if let Err(message) = outcome {
        tracing::debug!(message, "a text in the settings of a breakpoint was not taken over");
    }
}

/// Returns how wide the control of `list` is.
pub(crate) fn list_width(list: BoxList, app: &App) -> Pixels {
    let metrics = &ActiveTheme::of(app).metrics;
    to_pixels(match list {
        BoxList::Kind(_) => metrics.breakpoint_box_kind_width,
        BoxList::Comparison(_) => metrics.breakpoint_box_comparison_width,
        BoxList::Awaited => metrics.breakpoint_box_awaited_width,
    })
}
