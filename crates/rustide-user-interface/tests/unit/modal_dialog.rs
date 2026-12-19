//! Unit tests for [`ModalDialog`], with the views of a feature that is not a question.

use std::{cell::RefCell, rc::Rc};

use gpui::{AnyWindowHandle, App, Context, Empty, IntoElement, Render, SharedString, TestAppContext, VisualTestContext, Window, div, px, size};
use rustide_theme::Theme;

use crate::{ActiveTheme, DialogGiveUp, ModalDialog, dialog_frame};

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

/// Asks for a dialog titled `title`, whose giving up is recorded in `titles`.
fn open(title: &'static str, titles: &GivenUp, app: &mut App) -> Option<ModalDialog> {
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
