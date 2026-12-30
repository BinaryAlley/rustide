//! Unit tests for [`HeldRepeat`].

use std::time::Duration;

use gpui::{AppContext as _, Context, TestAppContext};

use super::HeldRepeat;

/// A view that counts the repetitions of a press.
#[derive(Default)]
struct Counting {
    /// The repetitions under way.
    repeat: HeldRepeat,
    /// How often something was repeated.
    count: usize,
    /// How often it may be repeated before the button counts as released.
    limit: usize,
}

impl Counting {
    /// Counts a repetition and returns whether there may be another one.
    fn step(&mut self, _: &mut Context<'_, Self>) -> bool {
        self.count += 1;
        self.count < self.limit
    }
}

/// Lets `milliseconds` pass, in steps short enough that every repetition comes in turn.
fn wait(app: &TestAppContext, milliseconds: u64) {
    for _ in 0..milliseconds / 10 {
        app.executor().advance_clock(Duration::from_millis(10));
        app.run_until_parked();
    }
}

/// Covers EDITOR-138: nothing is repeated during the pause, then it goes on until the view says that it is over.
#[test]
fn start_when_called_should_repeat_after_a_pause_until_it_is_over() {
    // Arrange
    let mut app = TestAppContext::single();
    let view = app.new(|_| Counting { limit: 5, ..Counting::default() });
    let count = |context: &TestAppContext| view.read_with(context, |counting, _| counting.count);

    // Act
    view.update(&mut app, |counting, context| counting.repeat.start(Counting::step, context));
    wait(&app, 200);
    let in_the_pause = count(&app);
    wait(&app, 150);
    let after_the_pause = count(&app);
    wait(&app, 2_000);

    // Assert
    assert_eq!(in_the_pause, 0);
    assert!(after_the_pause > 0 && after_the_pause < 5, "{after_the_pause}");
    assert_eq!(count(&app), 5, "it ends when the view says so");
}

/// Covers EDITOR-138: a second press begins anew, and what the first one repeated ends.
#[test]
fn start_when_called_again_should_begin_with_the_pause_again() {
    // Arrange
    let mut app = TestAppContext::single();
    let view = app.new(|_| Counting { limit: usize::MAX, ..Counting::default() });
    let start = |context: &mut TestAppContext| {
        view.update(context, |counting, view_context| counting.repeat.start(Counting::step, view_context));
    };

    // Act
    start(&mut app);
    wait(&app, 200);
    start(&mut app);
    wait(&app, 200);

    // Assert
    assert_eq!(view.read_with(&app, |counting, _| counting.count), 0);
}
