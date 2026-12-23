//! [`FeatureDialogs`]: dialogs of a feature that is not a question, built only from what the contract of [`ModalDialog`] names.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{
    AnyWindowHandle, App, Context, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render, Size, Styled as _,
    TestAppContext, VisualTestContext, Window, div, px, size,
};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, DialogButton, DialogButtonRole, DialogGiveUp, DialogKey, ModalDialog, dialog_frame, move_focus};

/// The command of the dialogs' buttons, which records who pressed it.
const PRESS: CommandId = CommandId::new("test.press");

/// What the command needs to know.
const DIALOG: &[CommandParameter] =
    &[CommandParameter { name: "button", description: "The dialog and its button.", kind: ParameterKind::Text, is_required: true }];

/// The labels of the two buttons that every dialog has.
pub(crate) const BUTTONS: [&str; 2] = ["Accept", "Give Up Everything"];

/// Returns the size that the dialogs have unless a test gives another one.
pub(crate) const fn usual_size() -> Size<Pixels> {
    size(px(400.0), px(200.0))
}

/// What happened to the dialogs of a feature.
#[derive(Clone, Default)]
pub(crate) struct FeatureDialogs {
    /// The dialogs that the user gave up, by title.
    given_up: Rc<RefCell<Vec<&'static str>>>,
    /// The buttons that were pressed, each after the title of its dialog.
    pressed: Rc<RefCell<Vec<String>>>,
    /// The windows that dialogs were measured in.
    measured_in: Rc<RefCell<Vec<AnyWindowHandle>>>,
    /// How many views were created.
    built_count: Rc<Cell<usize>>,
}

impl FeatureDialogs {
    /// Registers the command of the buttons in `app`.
    ///
    /// # Errors
    ///
    /// Returns why it could not be registered.
    pub(crate) fn register(app: &mut App) -> Result<Self, CommandError> {
        let dialogs = Self::default();
        let pressed = Rc::clone(&dialogs.pressed);
        let press = Rc::new(move |arguments: &CommandArguments, _: &mut App| {
            pressed.borrow_mut().push(arguments.get("button").unwrap_or_default().to_owned());
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(PRESS, "Press").with_parameters(DIALOG), Some(press)).map(|()| dialogs)
    }

    /// Opens a dialog titled `title`, with the focus on its first button. Giving up is recorded and closes nothing.
    pub(crate) fn open(&self, title: &'static str, app: &mut App) -> Option<ModalDialog> {
        self.open_with(title, usual_size(), Rc::new(|_: &mut App| {}), app)
    }

    /// Opens a dialog as [`FeatureDialogs::open`] does, as large as `dialog_size`. Giving up is recorded and then does `and_then`. A dialog that may not
    /// open is none, like one without a main window.
    pub(crate) fn open_with(&self, title: &'static str, dialog_size: Size<Pixels>, and_then: DialogGiveUp, app: &mut App) -> Option<ModalDialog> {
        let titles = Rc::clone(&self.given_up);
        let give_up: DialogGiveUp = Rc::new(move |give_up_app: &mut App| {
            titles.borrow_mut().push(title);
            and_then(give_up_app);
        });
        let (shown_give_up, measured_in, built_count) = (Rc::clone(&give_up), Rc::clone(&self.measured_in), Rc::clone(&self.built_count));
        ModalDialog::open(
            app,
            title.into(),
            give_up,
            move |window, _| {
                measured_in.borrow_mut().push(window.window_handle());
                dialog_size
            },
            move |window, context| {
                built_count.set(built_count.get() + 1);
                let buttons = BUTTONS.map(|_| context.focus_handle());
                let [first, _] = &buttons;
                window.focus(first, context);
                FeatureDialog { title, give_up: shown_give_up, buttons }
            },
        )
        .ok()
        .flatten()
    }

    /// Returns the titles of the dialogs that the user gave up, in order.
    pub(crate) fn given_up(&self) -> Vec<&'static str> {
        self.given_up.borrow().clone()
    }

    /// Returns the buttons that were pressed since the last call, each after the title of its dialog.
    pub(crate) fn take_pressed(&self) -> Vec<String> {
        self.pressed.take()
    }

    /// Returns the windows that dialogs were measured in, in order.
    pub(crate) fn measured_in(&self) -> Vec<AnyWindowHandle> {
        self.measured_in.borrow().clone()
    }

    /// Returns how many views were created.
    pub(crate) fn built_count(&self) -> usize {
        self.built_count.get()
    }
}

/// The view of a dialog with two buttons.
struct FeatureDialog {
    /// The title.
    title: &'static str,
    /// What happens when the user gives up.
    give_up: DialogGiveUp,
    /// The focus of each button.
    buttons: [FocusHandle; 2],
}

impl FeatureDialog {
    /// Returns what the button `index` runs the command with.
    fn arguments(&self, index: usize) -> CommandArguments {
        CommandArguments::default().with("button", format!("{}: {}", self.title, BUTTONS.get(index).copied().unwrap_or_default()))
    }

    /// Does what `event` means in every dialog.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        match DialogKey::of(event) {
            Some(DialogKey::Confirm | DialogKey::Press) => {
                let focused = self.buttons.iter().position(|button| button.is_focused(window)).unwrap_or_default();
                CommandDispatcher::run(PRESS, &self.arguments(focused), context);
            }
            Some(DialogKey::GiveUp) => (self.give_up)(context),
            Some(key @ (DialogKey::NextControl | DialogKey::PreviousControl)) => move_focus(&self.buttons, key == DialogKey::NextControl, window, context),
            None => {}
        }
    }
}

impl Render for FeatureDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let roles = [DialogButtonRole::Default, DialogButtonRole::Plain];
        let buttons = self.buttons.iter().zip(roles).enumerate().map(|(index, (focus, role))| {
            let label = BUTTONS.get(index).copied().unwrap_or_default();
            DialogButton::new(label.into(), PRESS, self.arguments(index), role, focus.clone())
        });
        dialog_frame(self.title.into(), &self.give_up, div().flex().children(buttons), window, context).on_key_down(context.listener(Self::key_down))
    }
}

/// Returns the windows that are open besides `known`, in the order in which they opened.
pub(crate) fn windows_besides(known: &[AnyWindowHandle], context: &TestAppContext) -> Vec<VisualTestContext> {
    let mut opened: Vec<AnyWindowHandle> = context.windows().into_iter().filter(|window| !known.contains(window)).collect();
    opened.sort_by_key(|window| window.window_id().as_u64());
    opened.into_iter().map(|window| VisualTestContext::from_window(window, context)).collect()
}
