//! The [`QuickWatchDialog`] type: the window of the dialog Quick Watch (VARIABLES-123, THEMEDARK-703).

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, AppContext as _, Bounds, Context, Div, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    ParentElement as _, Pixels, Render, Styled as _, Subscription, Window, canvas, div, point, prelude::FluentBuilder as _, px, size,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_editor_view::is_command_of_list;
use rustide_theme::{Theme, ThemeMetrics};
use rustide_user_interface::{
    ActiveTheme, DialogButton, DialogButtonRole, DialogError, DialogGiveUp, DialogKey, MenuChoice, MenuPopup, MenuPopupEvent, ModalDialog, RunCommandAction,
    TextField, corner_grip, dialog_frame, dialog_text_box, icon, move_focus, shorten_in_middle, text_width, to_color, to_pixels,
};

use crate::{
    expression_box::{ExpressionBox, give_up_awaited_list},
    quick_watch_commands::{ADD_WATCH, CLOSE, EVALUATE, SET_EXPRESSION, run},
    variables_service::VariablesService,
    variables_window::VariablesWindow,
    variables_window_kind::VariablesWindowKind,
    watch_commands::{COMPLETE_WORD, LIST_MEMBERS},
    window_commands::{COPY, EDIT_VALUE, SELECT_ALL},
};

/// The title.
const TITLE: &str = "Quick Watch";

/// The commands whose keys work in the list. All others belong to the main window, which waits.
const COMMANDS_OF_LIST: [CommandId; 3] = [COPY, SELECT_ALL, EDIT_VALUE];

/// The commands whose keys work in the box, beside those of its completion list.
const COMMANDS_OF_BOX: [CommandId; 2] = [COMPLETE_WORD, LIST_MEMBERS];

/// The most characters of an earlier expression that are measured: more than the list has room for.
const MOST_MEASURED: usize = 400;

/// The content of the dialog's window. It draws what the [`VariablesService`] has of the dialog and changes it only with the commands that agents use too.
#[derive(Debug)]
pub(crate) struct QuickWatchDialog {
    /// What it shows.
    service: Entity<VariablesService>,
    /// The box with the expression.
    field: Entity<TextField>,
    /// The same box with its completion list.
    expression: Entity<ExpressionBox>,
    /// The list with the value.
    list: Entity<VariablesWindow>,
    /// The focus of Reevaluate.
    evaluate_focus: FocusHandle,
    /// The focus of Add Watch.
    add_focus: FocusHandle,
    /// The focus of Close.
    close_focus: FocusHandle,
    /// Where the box was drawn last, for the list of earlier expressions to open below it.
    box_place: Rc<Cell<Bounds<Pixels>>>,
    /// The open list of earlier expressions, with the subscription to its events.
    earlier: Option<(Entity<MenuPopup>, Subscription)>,
    /// The subscriptions to the service and the theme.
    _subscriptions: [Subscription; 2],
}

impl QuickWatchDialog {
    /// Opens the window for what `service` has of the dialog, with the box `expression` and the rows of `list`. Without a main window there is none, and the
    /// state is the whole dialog.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005).
    pub(crate) fn open(
        service: &Entity<VariablesService>,
        expression: &Entity<ExpressionBox>,
        list: &Entity<VariablesWindow>,
        app: &mut App,
    ) -> Result<Option<ModalDialog>, DialogError> {
        let (service, expression, list) = (service.clone(), expression.clone(), list.clone());
        let metrics = &ActiveTheme::of(app).metrics;
        let smallest = size(to_pixels(metrics.quick_watch_minimum_width), to_pixels(metrics.quick_watch_minimum_height));
        ModalDialog::open_resizable(
            app,
            TITLE.into(),
            give_up(),
            smallest,
            |_, measuring_app| {
                let measured = &ActiveTheme::of(measuring_app).metrics;
                size(to_pixels(measured.quick_watch_width), to_pixels(measured.quick_watch_height))
            },
            move |window, context| Self::new(service, expression, list, window, context),
        )
    }

    /// Creates the content, with the focus in the box.
    fn new(
        service: Entity<VariablesService>,
        expression: Entity<ExpressionBox>,
        list: Entity<VariablesWindow>,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let field = expression.read(context).field().clone();
        window.focus(&field.focus_handle(context), context);
        let [evaluate_focus, add_focus, close_focus] = [(); 3].map(|()| context.focus_handle());
        let subscriptions = [
            context.observe(&service, |_, _, observer_context| observer_context.notify()),
            context.observe_global::<ActiveTheme>(|_, theme_context| theme_context.notify()),
        ];
        Self {
            service,
            field,
            expression,
            list,
            evaluate_focus,
            add_focus,
            close_focus,
            box_place: Rc::default(),
            earlier: None,
            _subscriptions: subscriptions,
        }
    }

    /// Does what the key of `event` says to the dialog. It sees the keys before the box and the list do, which keep all the others. While the earlier
    /// expressions are open or a value is typed in the list, the keys are for that.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        self.service.update(context, |service, _| service.give_quick_watch_to_person());
        let value_box = self.service.read(context).text_box(VariablesWindowKind::QuickWatch).map(|open| open.field.focus_handle(context));
        if self.earlier.is_some() || value_box.is_some_and(|focus| focus.is_focused(window)) {
            return;
        }
        let buttons = [(&self.evaluate_focus, EVALUATE), (&self.add_focus, ADD_WATCH), (&self.close_focus, CLOSE)];
        let pressed = buttons.iter().find(|(focus, _)| focus.is_focused(window)).map(|(_, command)| *command);
        let is_in_box = self.field.focus_handle(context).is_focused(window);
        match (DialogKey::of(event), access_command(event)) {
            (Some(DialogKey::GiveUp), _) if is_in_box && give_up_awaited_list(&self.expression, context) => {}
            (Some(DialogKey::GiveUp), _) => run_later(CLOSE, context),
            (Some(DialogKey::Confirm), _) if is_in_box => run_later(EVALUATE, context),
            (Some(DialogKey::Confirm | DialogKey::Press), _) => match pressed {
                Some(command) => run_later(command, context),
                None => return,
            },
            (Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)), _) => {
                let [evaluate, add, close] = [&self.evaluate_focus, &self.add_focus, &self.close_focus].map(FocusHandle::clone);
                let controls = [self.field.focus_handle(context), evaluate, add, self.list.focus_handle(context), close];
                move_focus(&controls, direction == DialogKey::NextControl, window, context);
            }
            // A key that is held down evaluates only once, and one held since before the dialog opened is none of its keys.
            (None, Some(command)) if !event.is_held => run_later(command, context),
            (None, Some(_)) => {}
            (None, None) if ["enter", "escape"].contains(&event.keystroke.key.as_str()) => {}
            (None, None) if is_in_box && event.keystroke.key == "down" && !event.keystroke.modifiers.modified() => self.open_earlier(window, context),
            (None, None) => return,
        }
        context.stop_propagation();
        context.notify();
    }

    /// Runs the command of `action`, whose keys were pressed, when it is one for the part that has the focus: the list of the values, or the box with its
    /// completion list. Every other key goes on to [`Self::press_key`].
    fn run_shortcut(&self, action: &RunCommandAction, window: &Window, context: &mut Context<'_, Self>) {
        let command = action.command;
        let is_in_box = self.field.focus_handle(context).is_focused(window);
        if is_in_box && (is_command_of_list(command) || COMMANDS_OF_BOX.contains(&command)) {
            self.service.update(context, |service, _| service.give_quick_watch_to_person());
            let of_box = CommandArguments::default().with("window", VariablesWindowKind::QuickWatch.name());
            let arguments = if COMMANDS_OF_BOX.contains(&command) { of_box } else { CommandArguments::default() };
            context.defer(move |app| run(command, &arguments, app));
        } else if COMMANDS_OF_LIST.contains(&command) && self.list.focus_handle(context).is_focused(window) {
            context.defer(move |app| run(command, &CommandArguments::default().with("window", VariablesWindowKind::QuickWatch.name()), app));
        } else {
            context.propagate();
        }
    }

    /// Opens the list of the expressions evaluated before below the box, if there are any, with the newest one marked.
    fn open_earlier(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let place = self.box_place.get();
        let choices = self.earlier_choices(place.size.width, window, context);
        if choices.is_empty() {
            return;
        }
        let origin = point(place.left(), place.bottom() - px(1.0));
        let popup = context.new(|popup_context| {
            let mut shown = MenuPopup::with_choices(choices, origin, window, popup_context).of_box(place.size.width, "quick-watch-earlier");
            shown.mark_row(Some(0), popup_context);
            shown
        });
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.earlier = None;
                popup_context.notify();
            }
        });
        self.earlier = Some((popup, subscription));
        context.notify();
    }

    /// Returns the rows of that list, shortened so that it is as wide as the box, which is `width` wide.
    fn earlier_choices(&self, width: Pixels, window: &Window, app: &App) -> Vec<MenuChoice> {
        let theme = ActiveTheme::of(app);
        let room = MenuPopup::label_room(width, app);
        let row = |expression: &String| {
            let measured: String = expression.chars().take(MOST_MEASURED).collect();
            MenuChoice {
                label: shorten_in_middle(&measured, room, |text| text_width(window, &theme, text).into()).into(),
                is_checked: false,
                command: SET_EXPRESSION,
                arguments: CommandArguments::default().with("expression", expression.as_str()),
            }
        };
        self.service.read(app).earlier_expressions.texts().iter().map(row).collect()
    }

    /// Returns the box with the expression and the arrow at its right end.
    fn render_box(&self, window: &Window, context: &Context<'_, Self>) -> Div {
        let noted = Rc::clone(&self.box_place);
        let arrow = div()
            .debug_selector(|| "quick-watch-arrow".to_owned())
            .flex_none()
            .cursor_default()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                context.listener(|this, _, press_window, press_context| {
                    press_context.stop_propagation();
                    this.open_earlier(press_window, press_context);
                }),
            )
            .child(icon("dropdown-arrow", window));
        let place = canvas(move |bounds, _, _| noted.set(bounds), |_, (), _, _| {}).absolute().inset_0().size_full();
        div().relative().flex_none().w_full().child(dialog_text_box(&self.field, "".into(), window, context).child(arrow)).child(place)
    }

    /// Returns the button called `label` that runs `command`, which tests find as `selector`.
    fn render_button((label, selector): (&'static str, &'static str), command: CommandId, focus: &FocusHandle, metrics: &ThemeMetrics) -> DialogButton {
        DialogButton::new(label.into(), command, CommandArguments::default(), DialogButtonRole::Plain, focus.clone())
            .with_size(metrics.quick_watch_button_width, metrics.quick_watch_button_height)
            .with_selector(selector)
            .pressed_by(move |_, app| run(command, &CommandArguments::default(), app))
    }

    /// Returns what is above the list: the box between its label and that of the list, and the two buttons beside it.
    fn render_top(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let label = |text: &'static str| div().flex_none().h(to_pixels(metrics.quick_watch_button_height)).flex().items_center().child(text);
        let left = div().flex_1().min_w_0().flex().flex_col().child(label("Expression:")).child(self.render_box(window, context)).child(label("Value:"));
        let right = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(to_pixels(metrics.quick_watch_button_gap))
            .child(Self::render_button(("Reevaluate", "quick-watch-reevaluate"), EVALUATE, &self.evaluate_focus, metrics))
            .child(Self::render_button(("Add Watch", "quick-watch-add-watch"), ADD_WATCH, &self.add_focus, metrics));
        div().flex_none().flex().gap(to_pixels(metrics.quick_watch_box_gap)).child(left).child(right)
    }
}

impl Render for QuickWatchDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let (inset, gap) = (to_pixels(metrics.quick_watch_inset), to_pixels(metrics.quick_watch_button_gap));
        let list = div()
            .debug_selector(|| "quick-watch-list".to_owned())
            .flex_1()
            .min_h_0()
            .w_full()
            .border_1()
            .border_color(to_color(theme.colors.dialog_list_border))
            .child(self.list.clone());
        let close = Self::render_button(("Close", "quick-watch-close"), CLOSE, &self.close_focus, metrics);
        let last_row = div().flex_none().flex().justify_end().pt(gap).child(close);
        let body = div().flex().flex_col().px(inset).pt(gap).pb(inset).child(self.render_top(&theme, window, context)).child(list).child(last_row);
        let grip = corner_grip(false, to_color(theme.colors.grip_dots));
        dialog_frame(TITLE.into(), &give_up(), body, window, context)
            .child(div().absolute().right_0().bottom_0().size(to_pixels(metrics.options_grip_size)).child(grip))
            .child(self.expression.clone())
            .children(self.earlier.as_ref().map(|(popup, _)| popup.clone()))
            .when(self.field.focus_handle(context).is_focused(window), |dialog| dialog.key_context(self.expression.read(context).key_contexts()))
            .on_action(context.listener(|this, action: &RunCommandAction, action_window, action_context| {
                this.run_shortcut(action, action_window, action_context);
            }))
            .capture_key_down(context.listener(Self::press_key))
    }
}

/// Returns the command whose button has the letter that `event` presses together with Alt alone.
fn access_command(event: &KeyDownEvent) -> Option<CommandId> {
    let modifiers = event.keystroke.modifiers;
    match event.keystroke.key.as_str() {
        "r" if modifiers.alt && modifiers.number_of_modifiers() == 1 => Some(EVALUATE),
        "w" if modifiers.alt && modifiers.number_of_modifiers() == 1 => Some(ADD_WATCH),
        _ => None,
    }
}

/// Returns what closing the window does.
fn give_up() -> DialogGiveUp {
    Rc::new(|app| run(CLOSE, &CommandArguments::default(), app))
}

/// Runs `command` after the current update.
fn run_later(command: CommandId, context: &mut Context<'_, QuickWatchDialog>) {
    context.defer(move |app| run(command, &CommandArguments::default(), app));
}
