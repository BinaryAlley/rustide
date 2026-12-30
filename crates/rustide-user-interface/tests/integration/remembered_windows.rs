//! Integration tests for `RememberedWindows`: what windows showed comes back with a solution (specs/shell/solution-folder-state.md).

use std::{cell::RefCell, path::Path, rc::Rc};

use gpui::{AppContext as _, Entity};
use rustide_user_interface::{
    RegistrationError, RememberedPlace, RememberedWindow, RememberedWindows, Setting, SettingsRegistry, exit_rustide, register_remembered_window,
};
use rustide_workspace::{RememberedWindowPlace, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

use crate::reopening_shell::ReopeningShell;

/// Whether the words of the window come back.
const RESTORE_WORDS: Setting<bool> = Setting { name: "words.restore", default: true, description: "Whether the words of the test's window come back." };

/// What the window of these tests shows: words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Words(Vec<String>);

impl RememberedPlace for Words {
    fn to_value(&self, solution_path: &Path) -> Option<Value> {
        assert!(solution_path.is_absolute(), "the solution is told");
        (!self.0.is_empty()).then(|| json!(self.0))
    }

    fn from_value(value: &Value, solution_path: &Path) -> Self {
        assert!(solution_path.is_absolute(), "the solution is told");
        Self(value.as_array().into_iter().flatten().filter_map(Value::as_str).map(ToOwned::to_owned).collect())
    }
}

/// A Rustide with a window that shows words.
struct WordsShell {
    /// The shell.
    shell: ReopeningShell,
    /// The window.
    words: Entity<Words>,
    /// Every place that was put back.
    put_back: Rc<RefCell<Vec<Words>>>,
}

impl WordsShell {
    /// Starts a Rustide that remembers things with the key of `files`, with nothing open.
    fn new(files: &SolutionOnDisk) -> Self {
        let shell = Self::without_a_window(files);
        shell.shell.context.update(RememberedWindows::start);
        shell
    }

    /// Starts a Rustide as [`Self::new`] does, but like one without a window: nobody asks it to remember.
    #[expect(clippy::expect_used, reason = "a window that cannot be registered must fail the test that needs it")]
    fn without_a_window(files: &SolutionOnDisk) -> Self {
        let shell = ReopeningShell::new(files);
        let put_back: Rc<RefCell<Vec<Words>>> = Rc::default();
        let words = shell.context.update(|app| {
            SettingsRegistry::register(app, &RESTORE_WORDS).expect("it is registered once");
            let words = app.new(|_| Words::default());
            register_remembered_window(app, &words, window(&words, &put_back)).expect("it is registered once");
            words
        });
        Self { shell, words, put_back }
    }

    /// Lets the window show `words`.
    fn show(&self, words: &[&str]) {
        self.shell.context.update(|app| {
            self.words.update(app, |shown, context| {
                *shown = as_words(words);
                context.notify();
            });
        });
        self.shell.settle();
    }

    /// Returns what the window shows.
    fn shown(&self) -> Words {
        self.shell.context.read(|app| self.words.read(app).clone())
    }
}

/// Returns `words` as the window shows them.
fn as_words(words: &[&str]) -> Words {
    Words(words.iter().map(|word| (*word).to_owned()).collect())
}

/// Returns the window `words`, which notes in `put_back` what it is given.
fn window(words: &Entity<Words>, put_back: &Rc<RefCell<Vec<Words>>>) -> RememberedWindow<Words> {
    let (shown, changed, noted) = (words.clone(), words.clone(), Rc::clone(put_back));
    RememberedWindow {
        name: "words",
        setting: Some(&RESTORE_WORDS),
        place: Rc::new(move |app| shown.read(app).clone()),
        put_back: Rc::new(move |place: Words, app| {
            noted.borrow_mut().push(place.clone());
            changed.update(app, |changed_words, context| {
                *changed_words = place;
                context.notify();
            });
        }),
    }
}

/// Returns what is remembered of the window for the solution `files`.
fn remembered(files: &SolutionOnDisk) -> Option<Value> {
    RememberedWindowPlace::read(&files.state_folder(), "words").value
}

/// Covers SOLSTATE-040 and SOLSTATE-045: what a window showed when the solution was closed is put back once, in the same Rustide and after a restart.
#[test]
fn open_when_the_solution_was_closed_should_put_back_what_the_window_showed() {
    // Arrange
    let files = SolutionOnDisk::new();
    let shell = WordsShell::new(&files);
    shell.shell.open_solution(&files);
    shell.show(&["one", "two"]);
    shell.shell.close_solution();
    shell.show(&["of no solution"]);

    // Act
    shell.shell.open_solution(&files);
    let restarted = WordsShell::new(&files);
    restarted.shell.open_solution(&files);

    // Assert
    assert_eq!(shell.shown(), as_words(&["one", "two"]));
    assert_eq!(*shell.put_back.borrow(), [Words::default(), as_words(&["one", "two"])]);
    assert_eq!(*restarted.put_back.borrow(), [as_words(&["one", "two"])]);
}

/// Covers SOLSTATE-045 and SOLSTATE-004: a change is written within ten seconds, and the file goes when the window shows what it shows at first.
#[test]
fn change_when_the_solution_is_open_should_be_written_within_ten_seconds() {
    // Arrange
    let files = SolutionOnDisk::new();
    let shell = WordsShell::new(&files);
    shell.shell.open_solution(&files);
    shell.shell.pass(10);
    let at_first = files.state_folder().path().join("windows").exists();

    // Act
    shell.show(&["one"]);
    shell.shell.pass(10);
    let changed = remembered(&files);
    shell.show(&[]);
    shell.shell.pass(10);

    // Assert
    assert!(!at_first, "nothing is created for a window that shows what it shows at first");
    assert_eq!(changed, Some(json!(["one"])));
    assert_eq!(remembered(&files), None);
}

/// Covers SOLSTATE-045: what the window shows when Rustide exits is remembered without waiting.
#[test]
fn exit_when_a_solution_is_open_should_remember_what_the_window_shows() {
    // Arrange
    let files = SolutionOnDisk::new();
    let shell = WordsShell::new(&files);
    shell.shell.open_solution(&files);
    shell.show(&["last"]);

    // Act
    shell.shell.context.update(exit_rustide);
    shell.shell.settle();

    // Assert
    assert_eq!(remembered(&files), Some(json!(["last"])));
}

/// Covers SOLSTATE-050: while the setting is off the window begins afresh, and what it shows is remembered for the time when it is on again.
#[test]
fn open_when_the_setting_is_off_should_begin_afresh_and_remember() {
    // Arrange
    let files = SolutionOnDisk::new();
    let shell = WordsShell::new(&files);
    shell.shell.open_solution(&files);
    shell.show(&["one"]);
    shell.shell.close_solution();
    shell.shell.set(&RESTORE_WORDS, false);

    // Act
    shell.shell.open_solution(&files);
    let while_off = shell.shown();
    shell.show(&["two"]);
    shell.shell.close_solution();
    shell.shell.set(&RESTORE_WORDS, true);
    shell.shell.open_solution(&files);

    // Assert
    assert_eq!(while_off, Words::default());
    assert_eq!(shell.shown(), as_words(&["two"]));
}

/// Covers SOLSTATE-045: for a solution that an agent opened nothing comes back, and what is remembered stays as it was.
#[test]
fn open_when_an_agent_opens_the_solution_should_begin_afresh_and_remember_nothing() {
    // Arrange
    let files = SolutionOnDisk::new();
    let shell = WordsShell::new(&files);
    shell.shell.open_solution(&files);
    shell.show(&["of the person"]);
    shell.shell.close_solution();

    // Act
    shell.shell.open_solution_as_agent(&files);
    let for_agent = shell.shown();
    shell.show(&["of the agent"]);
    shell.shell.pass(10);
    shell.shell.close_solution();

    // Assert
    assert_eq!(for_agent, Words::default());
    assert_eq!(remembered(&files), Some(json!(["of the person"])));
}

/// Covers SOLSTATE-045: a Rustide without a window puts nothing back and remembers nothing.
#[test]
fn open_when_rustide_has_no_window_should_do_nothing() {
    // Arrange
    let files = SolutionOnDisk::new();
    let shell = WordsShell::without_a_window(&files);

    // Act
    shell.shell.open_solution(&files);
    shell.show(&["one"]);
    shell.shell.pass(10);
    shell.shell.close_solution();

    // Assert
    assert_eq!(*shell.put_back.borrow(), []);
    assert_eq!(remembered(&files), None);
}

/// Covers SOLSTATE-045 for a solution that is closed before anything came back: what is remembered stays.
#[test]
fn close_when_nothing_came_back_yet_should_keep_what_is_remembered() {
    // Arrange
    let files = SolutionOnDisk::new();
    RememberedWindowPlace { value: Some(json!(["one"])) }.write(&files.state_folder(), "words").expect("the folder is writable");
    let shell = WordsShell::new(&files);
    shell.shell.begin_opening(&files);

    // Act
    shell.shell.close_solution();

    // Assert
    assert_eq!(remembered(&files), Some(json!(["one"])));
}

/// Covers the contract of [`register_remembered_window`]: each name stands for one window.
#[test]
fn register_when_the_name_is_taken_should_return_duplicate_error() {
    // Arrange
    let files = SolutionOnDisk::new();
    let shell = WordsShell::new(&files);

    // Act
    let registered = shell.shell.context.update(|app| register_remembered_window(app, &shell.words, window(&shell.words, &shell.put_back)));

    // Assert
    assert_eq!(registered, Err(RegistrationError::DuplicateRememberedWindow { name: "words" }));
}
