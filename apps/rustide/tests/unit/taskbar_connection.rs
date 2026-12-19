//! Unit tests for the way to the taskbar (MAINWIN-049), with a taskbar that the test plays.

use std::{cell::RefCell, io, iter, rc::Rc};

use async_channel::Receiver;
use gpui::TestAppContext;
use rustide_user_interface::{TaskbarButton, TaskbarProgress};

use crate::taskbar_connection::{connect, show_again_after, show_in_background};

/// What the system calls when it has made the button, once it is listening.
type CreatedCallback = Rc<RefCell<Option<Box<dyn Fn()>>>>;

/// A share of `completed` of three.
const fn share(completed: usize) -> TaskbarProgress {
    TaskbarProgress::Share { completed, total: 3, has_failed: false }
}

/// Lets a taskbar that refuses when it `is_refusing` show what the button in `context` shows, and returns what that is asked for.
fn play_taskbar(context: &TestAppContext, is_refusing: bool) -> Receiver<Option<TaskbarProgress>> {
    let (asked, received) = async_channel::unbounded();
    context.update(|app| {
        show_in_background(app, move |progress| {
            asked.try_send(progress).map_err(io::Error::other)?;
            if is_refusing { Err(io::ErrorKind::Unsupported.into()) } else { Ok(()) }
        });
    });
    received
}

/// Returns everything that came through `asked` so far.
fn take(asked: &Receiver<Option<TaskbarProgress>>) -> Vec<Option<TaskbarProgress>> {
    iter::from_fn(|| asked.try_recv().ok()).collect()
}

#[test]
fn show_in_background_when_features_ask_faster_than_the_taskbar_shows_should_show_only_the_last() {
    for is_refusing in [false, true] {
        // Arrange
        let context = TestAppContext::single();
        let asked = play_taskbar(&context, is_refusing);

        // Act
        context.update(|app| {
            for completed in 0..=3 {
                TaskbarButton::show(app, "test.work", Some(share(completed)));
            }
        });
        let while_waiting = take(&asked);
        context.run_until_parked();
        let at_first = take(&asked);
        context.update(|app| TaskbarButton::show(app, "test.work", None));
        context.run_until_parked();

        // Assert
        assert_eq!(while_waiting, [], "refusing: {is_refusing}: whoever asks does not wait for the taskbar");
        assert_eq!((at_first, take(&asked)), (vec![Some(share(3))], vec![None]), "refusing: {is_refusing}");
    }
}

/// The application drops what it works with in an order that only gpui knows. Once this waited for itself for ever.
#[test]
fn show_in_background_when_the_application_ends_should_end_too() {
    // Arrange
    let context = TestAppContext::single();
    let asked = play_taskbar(&context, false);
    context.update(|app| TaskbarButton::show(app, "test.work", Some(share(1))));
    context.run_until_parked();
    let before = (take(&asked), asked.is_closed());

    // Act
    drop(context);

    // Assert
    assert_eq!(before, (vec![Some(share(1))], false));
    assert!(asked.is_closed(), "nothing is left that could ask the taskbar");
}

#[test]
fn show_again_after_when_the_button_is_new_should_ask_again_and_keep_the_watch_until_there_are_no_more_signals() {
    // Arrange
    let context = TestAppContext::single();
    let asked = play_taskbar(&context, false);
    let (created, signals) = async_channel::bounded(1);
    let watch = Rc::new(());
    context.update(|app| {
        show_again_after(app, signals, Rc::clone(&watch));
        TaskbarButton::show(app, "test.work", Some(share(1)));
    });
    context.run_until_parked();
    let before = take(&asked);

    // Act
    created.try_send(()).expect("somebody listens");
    context.run_until_parked();
    let after = take(&asked);
    let kept_count = Rc::strong_count(&watch);
    drop(created);
    context.run_until_parked();

    // Assert
    assert_eq!((before, after), (vec![Some(share(1))], vec![Some(share(1))]));
    assert_eq!((kept_count, Rc::strong_count(&watch)), (2, 1));
}

#[test]
fn connect_when_the_system_makes_the_button_anew_should_ask_once_more_unless_it_cannot_be_listened_to() {
    for (can_listen, expected) in [(true, vec![Some(share(1))]), (false, vec![])] {
        // Arrange
        let context = TestAppContext::single();
        let (asked, received) = async_channel::unbounded();
        let callback = CreatedCallback::default();
        let kept = Rc::clone(&callback);
        context.update(|app| {
            let show = move |progress| asked.try_send(progress).map_err(io::Error::other);
            connect(app, show, move |created| {
                *kept.borrow_mut() = Some(created);
                if can_listen { Ok(()) } else { Err(io::ErrorKind::Unsupported.into()) }
            });
            TaskbarButton::show(app, "test.work", Some(share(1)));
        });
        context.run_until_parked();
        let at_first = take(&received);

        // Act
        if let Some(created) = callback.borrow().as_ref() {
            created();
            created();
        }
        context.run_until_parked();

        // Assert
        assert_eq!((at_first, take(&received)), (vec![Some(share(1))], expected), "can be listened to: {can_listen}");
    }
}
