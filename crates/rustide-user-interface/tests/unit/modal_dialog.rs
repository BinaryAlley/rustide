//! Unit tests for [`ModalDialog`], with the views of a feature that is not a question.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Empty, HeadlessAppContext, IntoElement, NoopTextSystem, Render, SharedString, TestAppContext,
    VisualTestContext, Window, div, px, size,
};
use rustide_commands::CommandOrigin;
use rustide_theme::Theme;

use crate::{ActiveTheme, CommandDispatcher, DialogError, DialogGiveUp, DialogPlace, ModalDialog, dialog_frame, options_window::OptionsWindow};

/// The titles of the dialogs that the user gave up, in order.
type GivenUp = Rc<RefCell<Vec<String>>>;

/// The view of a feature's dialog, with nothing but the frame.
struct FeatureDialog {
    /// The title.
    title: SharedString,
    /// What happens when the user gives up.
    give_up: DialogGiveUp,
}

impl Render for FeatureDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        dialog_frame(self.title.clone(), &self.give_up, div(), window, context)
    }
}

/// Opens a window and makes it the one that dialogs open over.
fn open_main_window(context: &mut TestAppContext) -> AnyWindowHandle {
    let main = context.open_window(size(px(800.0), px(600.0)), |_, _| Empty).into();
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        ModalDialog::set_main_window(app, main);
    });
    main
}

/// Who asks for a dialog, whether the options window is open then, and whether the dialog is refused (OPTIONS-005).
const ASKERS: [(CommandOrigin, bool, bool); 6] = [
    (CommandOrigin::User, false, false),
    (CommandOrigin::User, true, false),
    (CommandOrigin::Rustide, false, false),
    (CommandOrigin::Rustide, true, false),
    (CommandOrigin::Agent(None), false, false),
    (CommandOrigin::Agent(None), true, true),
];

/// Asks for a dialog titled `title`, whose giving up is recorded in `titles`. A dialog that may not open is none, like one without a main window.
fn open(title: &'static str, titles: &GivenUp, app: &mut App) -> Option<ModalDialog> {
    ask(title, titles, app).ok().flatten()
}

/// Asks for a dialog titled `title`, whose giving up is recorded in `titles`, and returns what whoever asks is told.
fn ask(title: &'static str, titles: &GivenUp, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
    let recorded = Rc::clone(titles);
    let give_up: DialogGiveUp = Rc::new(move |_| recorded.borrow_mut().push(title.to_owned()));
    let shown = Rc::clone(&give_up);
    ModalDialog::open(app, title.into(), give_up, |_, _| size(px(300.0), px(200.0)), move |_, _| FeatureDialog { title: title.into(), give_up: shown })
}

/// Returns whether `window` takes no clicks and keys, or `None` when it is closed.
fn is_blocked(window: AnyWindowHandle, context: &mut TestAppContext) -> Option<bool> {
    window.update(context, |_, window, app| ModalDialog::blocks(window, app)).ok()
}

/// Returns the windows that are open besides `known`.
fn windows_besides(known: &[AnyWindowHandle], context: &TestAppContext) -> Vec<AnyWindowHandle> {
    context.windows().into_iter().filter(|window| !known.contains(window)).collect()
}

/// Covers QUESTION-032 and QUESTION-035, also for a dialog that a click in the window below asks for.
#[test]
fn open_when_called_while_a_window_is_updated_should_block_that_window_until_the_dialog_closes() {
    // Arrange
    let mut context = TestAppContext::single();
    let main = open_main_window(&mut context);
    let titles = GivenUp::default();

    // Act
    let dialog = main.update(&mut context, |_, _, app| open("First", &titles, app)).ok().flatten().expect("there is a main window");
    let is_blocked_at_once = is_blocked(main, &mut context);
    context.run_until_parked();

    // Assert
    let opened = windows_besides(&[main], &context);
    let [window] = opened.as_slice() else { panic!("one dialog is open: {opened:?}") };
    assert_eq!((is_blocked_at_once, is_blocked(main, &mut context), is_blocked(*window, &mut context)), (Some(true), Some(true), Some(false)));
    context.update(|app| dialog.close(app));
    context.run_until_parked();
    assert_eq!((windows_besides(&[main], &context), is_blocked(main, &mut context)), (Vec::new(), Some(false)));
    assert!(titles.borrow().is_empty(), "closing is not giving up");
}

/// Covers QUESTION-032 and QUESTION-035: a dialog can open over a dialog, which waits for it like every other window.
#[test]
fn open_when_a_dialog_is_open_should_block_that_one_too() {
    // Arrange
    let mut context = TestAppContext::single();
    let main = open_main_window(&mut context);
    let titles = GivenUp::default();
    let dialogs = context.update(|app| [open("First", &titles, app), open("Second", &titles, app)]);
    let [Some(_), Some(second)] = dialogs else { panic!("there is a main window: {dialogs:?}") };
    context.run_until_parked();
    let opened = windows_besides(&[main], &context);
    assert_eq!(opened.len(), 2, "both are open");
    let blocked_before = opened.iter().filter(|window| is_blocked(**window, &mut context) == Some(true)).count();

    // Act
    context.update(|app| second.close(app));
    context.run_until_parked();

    // Assert
    assert_eq!(blocked_before, 1, "only the last dialog takes clicks");
    let left = windows_besides(&[main], &context);
    let [first_window] = left.as_slice() else { panic!("the first dialog is still open: {left:?}") };
    assert_eq!((is_blocked(*first_window, &mut context), is_blocked(main, &mut context)), (Some(false), Some(true)));
}

#[test]
fn close_when_the_window_is_still_being_opened_should_leave_no_window() {
    // Arrange
    let mut context = TestAppContext::single();
    let main = open_main_window(&mut context);
    let titles = GivenUp::default();

    // Act
    context.update(|app| open("First", &titles, app).expect("there is a main window").close(app));
    let dialog = context.update(|app| open("Second", &titles, app)).expect("there is a main window");
    context.update(|app| dialog.close(app));
    context.run_until_parked();

    // Assert
    assert_eq!((windows_besides(&[main], &context), is_blocked(main, &mut context)), (Vec::new(), Some(false)));
    assert!(titles.borrow().is_empty());
}

/// A button of the dialog closes it while the dialog's own window handles the click.
#[test]
fn close_when_the_dialog_is_being_updated_should_close_it_afterwards() {
    // Arrange
    let mut context = TestAppContext::single();
    let main = open_main_window(&mut context);
    let dialog = context.update(|app| open("First", &GivenUp::default(), app)).expect("there is a main window");
    context.run_until_parked();
    let opened = windows_besides(&[main], &context);

    // Act
    for window in &opened {
        window.update(&mut context, |_, _, app| dialog.close(app)).expect("the dialog is open");
    }
    context.run_until_parked();

    // Assert
    assert_eq!((opened.len(), windows_besides(&[main], &context).len()), (1, 0));
}

/// Covers QUESTION-010: the operating system closes the window only by way of giving up.
#[test]
fn open_when_the_system_closes_the_window_should_give_up_and_stay_open() {
    // Arrange
    let mut context = TestAppContext::single();
    let main = open_main_window(&mut context);
    let titles = GivenUp::default();
    context.update(|app| open("First", &titles, app)).expect("there is a main window");
    context.run_until_parked();
    let opened = windows_besides(&[main], &context);
    let [window] = opened.as_slice() else { panic!("one dialog is open: {opened:?}") };

    // Act
    let is_closing = VisualTestContext::from_window(*window, &context).simulate_close();
    context.run_until_parked();

    // Assert
    assert!(!is_closing, "the feature closes the dialog");
    assert_eq!(*titles.borrow(), ["First"]);
    assert_eq!(windows_besides(&[main], &context), opened);
}

#[test]
fn open_when_there_is_no_main_window_should_open_nothing() {
    // Arrange
    let context = TestAppContext::single();
    let titles = GivenUp::default();

    // Act
    let dialog = context.update(|app| open("First", &titles, app));
    context.run_until_parked();

    // Assert
    assert_eq!((dialog, context.windows().len(), titles.borrow().len()), (None, 0, 0));
}

/// Runs `update` as `window` would for a click. Unlike gpui's other contexts, the headless one starts what was deferred only after the update of a window.
fn update_in<R>(window: AnyWindowHandle, context: &mut HeadlessAppContext, update: impl FnOnce(&mut Window, &mut App) -> R) -> Option<R> {
    let returned = context.update_window(window, |_, updated, app| update(updated, app)).ok();
    context.run_until_parked();
    returned
}

/// The user cannot see a dialog that the system opens no window for, so the feature's function is called: once, and not before `open` has returned. The main
/// window works again once the feature has closed it, and other dialogs open as usual.
#[test]
fn open_when_the_system_opens_no_window_should_give_up_once_and_go_on_with_the_next() {
    for is_next_waiting in [false, true] {
        // Arrange
        let can_open = Rc::new(Cell::new(true));
        let allowed = Rc::clone(&can_open);
        let factory = move || if allowed.replace(true) { Ok(None) } else { Err(anyhow::anyhow!("the system opens no window")) };
        let mut context = HeadlessAppContext::with_platform(Arc::new(NoopTextSystem::new()), Arc::new(()), factory);
        let main: AnyWindowHandle = context.open_window(size(px(800.0), px(600.0)), |_, app| app.new(|_| Empty)).expect("the first window opens").into();
        update_in(main, &mut context, |_, app| {
            app.set_global(ActiveTheme(Theme::dark()));
            ModalDialog::set_main_window(app, main);
        });
        let titles = GivenUp::default();
        can_open.set(false);

        // Act
        let opened = update_in(main, &mut context, |_, app| {
            let unseen = open("Unseen", &titles, app);
            let waiting = is_next_waiting.then(|| open("Next", &titles, app)).flatten();
            (unseen, waiting, titles.borrow().len())
        });

        // Assert
        let (unseen, waiting, given_up_at_once) = opened.expect("the main window is open");
        assert!(unseen.is_some() && given_up_at_once == 0, "next one waiting: {is_next_waiting}");
        assert_eq!(*titles.borrow(), ["Unseen"], "next one waiting: {is_next_waiting}");
        assert_eq!(context.update(|app| app.windows().len()), if is_next_waiting { 2 } else { 1 });
        for closed in [waiting, unseen].into_iter().flatten() {
            update_in(main, &mut context, |_, app| closed.close(app));
        }
        assert_eq!(update_in(main, &mut context, |window, app| ModalDialog::blocks(window, app)), Some(false), "next one waiting: {is_next_waiting}");
        let later = update_in(main, &mut context, |_, app| open("Later", &titles, app)).flatten();
        assert!(later.is_some());
        assert_eq!((context.update(|app| app.windows().len()), titles.borrow().len()), (2, 1), "next one waiting: {is_next_waiting}");
    }
}

/// Covers OPTIONS-005: a command of an agent gets no dialog while the options window is open, whichever way it asks, and nothing of the dialog is left.
/// Everybody else gets theirs, so that what the user opens from the options window goes on working.
#[test]
fn open_when_the_options_window_is_open_should_refuse_an_agent_and_nobody_else() {
    for (origin, is_options_open, is_refused) in ASKERS {
        // Arrange
        let mut context = TestAppContext::single();
        let main: AnyWindowHandle = context.open_window(size(px(800.0), px(600.0)), |_, _| Empty).into();
        let options = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            // Without a main window the options window is open and has no window of its own.
            let opened = if is_options_open { OptionsWindow::open(app, None) } else { Ok(()) };
            ModalDialog::set_main_window(app, main);
            opened
        });
        let titles = GivenUp::default();

        // Act
        let (checked, plain, resizable) = context.update(|app| {
            CommandDispatcher::run_for(app, origin, |asking_app| {
                let checked = ModalDialog::check_can_open(asking_app);
                let plain = ask("Plain", &titles, asking_app);
                let (smallest, usual) = (size(px(200.0), px(100.0)), size(px(300.0), px(200.0)));
                let resizable =
                    ModalDialog::open_resizable(asking_app, "Resizable".into(), Rc::new(|_: &mut App| {}), smallest, move |_, _| usual, |_, _| Empty);
                (checked, plain, resizable)
            })
        });
        context.run_until_parked();

        // Assert
        let case = format!("{origin:?}, the options window is open: {is_options_open}");
        let told = if is_refused { Err(DialogError::OptionsWindowOpen) } else { Ok(true) };
        assert_eq!(options, Ok(()), "{case}");
        assert_eq!(checked, told.map(drop), "{case}");
        assert_eq!((plain.map(|dialog| dialog.is_some()), resizable.map(|dialog| dialog.is_some())), (told, told), "{case}");
        let opened_count = if is_refused { 0 } else { 2 };
        assert_eq!((windows_besides(&[main], &context).len(), is_blocked(main, &mut context)), (opened_count, Some(!is_refused)), "{case}");
        assert!(titles.borrow().is_empty(), "{case}: nobody gave up");
    }
}

/// Covers OPTIONS-005: the message says which window is open.
#[test]
fn to_string_when_the_options_window_keeps_a_dialog_from_opening_should_name_that_window() {
    // Arrange
    let error = DialogError::OptionsWindowOpen;

    // Act
    let message = error.to_string();

    // Assert
    assert!(message.contains("Options window"), "{message}");
}

/// Covers GOTOALL-002 and GOTOALL-017: a dialog beside the work has the size asked for, says where it is, and gives up at a press outside, which an ordinary
/// one does not.
#[test]
fn open_beside_work_when_another_window_is_pressed_should_give_up() {
    // Arrange
    let mut context = TestAppContext::single();
    let main = open_main_window(&mut context);
    let titles = GivenUp::default();
    let recorded = Rc::clone(&titles);
    let give_up: DialogGiveUp = Rc::new(move |_| recorded.borrow_mut().push("Beside".to_owned()));
    let place = DialogPlace::in_middle(size(px(300.0), px(200.0)));
    let shown = Rc::clone(&give_up);
    let build = move |_: &mut Window, _: &mut Context<'_, FeatureDialog>| FeatureDialog { title: "Beside".into(), give_up: shown };
    let opened = context.update(|app| ModalDialog::open_beside_work(app, "Beside".into(), give_up, size(px(100.0), px(100.0)), place, build));
    context.run_until_parked();
    let windows = windows_besides(&[main], &context);
    let [window] = windows.as_slice() else { panic!("one dialog is open: {windows:?}") };

    // Act
    let place_now = window.update(&mut context, |_, dialog, app| ModalDialog::place_of(dialog, app)).ok().flatten();
    let place_of_main = main.update(&mut context, |_, over, app| ModalDialog::place_of(over, app)).ok().flatten();
    context.update(ModalDialog::press_outside);

    // Assert
    assert!(matches!(opened, Ok(Some(_))), "{opened:?}");
    assert_eq!((place_now.map(|now| now.size), place_of_main), (Some(place.size), None));
    assert_eq!(*titles.borrow(), ["Beside"]);
}
