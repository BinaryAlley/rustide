//! Integration tests for [`QuestionService::ask_when_quiet`]: the questions that Rustide asks by itself, when they come and how they gather (QUESTION-040 to
//! QUESTION-043).

use std::{cell::RefCell, mem, rc::Rc, time::Duration};

use gpui::{App, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{ANSWER_QUESTION, CommandDispatcher, ModalDialog, PreparedQuestion, Question, QuestionError, QuestionItem, QuestionService};
use serde_json::{Value, json};

use crate::{
    asked_questions::{AskedQuestions, DELETE, SAVE, answer_arguments, is_question_open, question_of, question_state},
    feature_dialogs::FeatureDialogs,
    file_command_shell::FileCommandShell,
};

/// How long the user must have pressed nothing (QUESTION-040).
const QUIET: Duration = Duration::from_secs(1);

/// A part of [`QUIET`] that is nearly all of it.
const NEARLY_QUIET: Duration = Duration::from_millis(900);

/// What is missing from [`NEARLY_QUIET`] to [`QUIET`].
const REST: Duration = Duration::from_millis(100);

/// Much longer than [`QUIET`].
const LONG: Duration = Duration::from_secs(60);

/// A command of the tests that asks a question.
const ASKING: CommandId = CommandId::new("test.ask");

/// Exits Rustide.
const EXIT: CommandId = CommandId::new("file.exit");

/// The first row of the open menu.
const FIRST_MENU_ROW: &str = "menu-0-row-0";

/// What waits for a decision of the user, as a feature keeps it, such as the files that another program changed.
#[derive(Debug, Clone, Default)]
struct Undecided {
    /// The names that nobody has been asked about yet.
    names: Rc<RefCell<Vec<&'static str>>>,
    /// How often the feature was asked for its question.
    prepared: Rc<RefCell<usize>>,
    /// The answers.
    answers: Rc<RefCell<Vec<&'static str>>>,
}

impl Undecided {
    /// Adds `name` and wants a question of the kind [`DELETE`] about all that is undecided then.
    fn add(&self, name: &'static str, app: &mut App) -> Result<(), QuestionError> {
        self.names.borrow_mut().push(name);
        self.request(app)
    }

    /// Wants a question of the kind [`DELETE`] about all that is undecided when it is asked.
    fn request(&self, app: &mut App) -> Result<(), QuestionError> {
        let this = self.clone();
        QuestionService::ask_when_quiet(app, DELETE.id, move |_| this.prepare())
    }

    /// Returns the question about all that is undecided, or `None` when nothing is.
    fn prepare(&self) -> Option<PreparedQuestion> {
        *self.prepared.borrow_mut() += 1;
        let names = mem::take(&mut *self.names.borrow_mut());
        if names.is_empty() {
            return None;
        }
        let question = Question { origin: CommandOrigin::Rustide, items: names.into_iter().map(QuestionItem::new).collect(), ..question_of(&DELETE) };
        let answers = Rc::clone(&self.answers);
        Some(PreparedQuestion::new(question, move |answer, _| answers.borrow_mut().push(answer)))
    }
}

/// The shell with its main window, which is active, and a feature with something undecided.
struct WaitingShell {
    /// The shell.
    shell: FileCommandShell,
    /// The main window.
    window: VisualTestContext,
    /// The kinds of the tests, and what was asked by a command.
    asked: AskedQuestions,
    /// What the feature wants to ask.
    undecided: Undecided,
}

impl WaitingShell {
    /// Sets up the shell and opens its main window. Then nobody presses anything for a long time.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    fn new() -> Result<Self, String> {
        let mut shell = FileCommandShell::new()?;
        let window = shell.open_window();
        let asked = AskedQuestions::with_kinds(&shell.context).map_err(|error| error.to_string())?;
        let mut this = Self { shell, window, asked, undecided: Undecided::default() };
        this.activate();
        this.pass(LONG);
        Ok(this)
    }

    /// Returns the app.
    const fn context(&self) -> &TestAppContext {
        &self.shell.context
    }

    /// Makes the main window the active one, as the operating system does when a dialog over it closes.
    fn activate(&mut self) {
        self.window.update(|window, _| window.activate_window());
        self.window.run_until_parked();
    }

    /// Lets `time` pass.
    fn pass(&self, time: Duration) {
        self.context().executor().advance_clock(time);
        self.context().run_until_parked();
    }

    /// Wants a question about `name`.
    fn add(&self, name: &'static str) -> Result<(), QuestionError> {
        let added = self.context().update(|app| self.undecided.add(name, app));
        self.context().run_until_parked();
        added
    }

    /// Returns the kind and the items of the open question, or `None` while none is open.
    fn open_question(&self) -> Option<(String, Vec<String>)> {
        let state = question_state(self.context());
        let kind = state.get("kind")?.as_str()?.to_owned();
        let items = state.get("items").and_then(Value::as_array).into_iter().flatten();
        Some((kind, items.filter_map(|item| item.get("text")?.as_str().map(str::to_owned)).collect()))
    }

    /// Returns whether a window shows the open question.
    fn is_shown(&self) -> bool {
        let is_question = |handle| VisualTestContext::from_window(handle, self.context()).debug_bounds("question-text").is_some();
        self.context().windows().into_iter().any(is_question)
    }

    /// Gives `answer` to the open question. Its dialog closes, and the main window is active again.
    fn answer(&mut self, answer: &str) -> Option<CommandOutcome> {
        let number = question_state(self.context()).get("id")?.to_string();
        let outcome = self.context().update(|app| CommandDispatcher::run(ANSWER_QUESTION, &answer_arguments(&number, answer), app));
        self.activate();
        Some(outcome)
    }
}

/// Returns what [`WaitingShell::open_question`] does for a question about `names`.
fn about(names: &[&str]) -> (String, Vec<String>) {
    (DELETE.id.to_owned(), names.iter().map(|name| (*name).to_owned()).collect())
}

/// Covers QUESTION-040: with nothing in the way the question comes by itself, from Rustide, and not while the feature still changes something.
#[test]
fn ask_when_quiet_when_nothing_is_in_the_way_should_ask_after_it_has_returned() {
    // Arrange
    let mut shell = WaitingShell::new().expect("the shell can be set up");

    // Act
    let (requested, is_open_at_once) = shell.context().update(|app| {
        let added = shell.undecided.add("a.txt", app);
        (added, QuestionService::check_none_open(app).is_err())
    });
    shell.pass(QUIET);

    // Assert
    assert_eq!((requested, is_open_at_once), (Ok(()), false));
    assert_eq!(shell.open_question(), Some(about(&["a.txt"])));
    assert_eq!(question_state(shell.context()).get("causedBy"), Some(&json!("rustide")));
    assert!(shell.answer("cancel").is_some_and(|outcome| outcome == CommandOutcome::Completed));
    assert_eq!(*shell.undecided.answers.borrow(), ["cancel"]);
    shell.pass(LONG);
    assert_eq!(shell.open_question(), None, "it was asked already");
}

#[test]
fn ask_when_quiet_when_the_kind_is_unknown_should_refuse() {
    // Arrange
    let shell = WaitingShell::new().expect("the shell can be set up");

    // Act
    let requested = shell.context().update(|app| QuestionService::ask_when_quiet(app, "test.unknown", |_| None));

    // Assert
    assert_eq!(requested, Err(QuestionError::UnknownKind { kind: "test.unknown" }));
}

/// Something that the user does in the main window.
type Use = fn(&mut VisualTestContext);

/// Returns a place in the main window where a press does nothing: the lowest line of the status bar.
fn quiet_place(window: &mut VisualTestContext) -> gpui::Point<gpui::Pixels> {
    let viewport = window.update(|drawn, _| drawn.viewport_size());
    point(viewport.width / 2.0, viewport.height - px(2.0))
}

/// Covers QUESTION-040: each key and each mouse button starts the second anew, so nobody answers by accident.
#[test]
fn ask_when_quiet_when_the_user_presses_something_should_wait_for_a_second_without_that() {
    let uses: [(&str, Use); 4] = [
        ("a letter", |window| window.simulate_keystrokes("x")),
        ("a shortcut that does nothing here", |window| window.simulate_keystrokes("ctrl-alt-f12")),
        ("the left button", |window| {
            let place = quiet_place(window);
            window.simulate_click(place, Modifiers::none());
        }),
        ("the middle button", |window| {
            let place = quiet_place(window);
            window.simulate_mouse_down(place, MouseButton::Middle, Modifiers::none());
            window.simulate_mouse_up(place, MouseButton::Middle, Modifiers::none());
        }),
    ];
    for (case, press) in uses {
        // Arrange
        let mut shell = WaitingShell::new().expect("the shell can be set up");
        press(&mut shell.window);
        shell.add("a.txt").expect("the kind is registered");

        // Act
        let mut seen = vec![shell.open_question()];
        for _ in 0..5 {
            shell.pass(NEARLY_QUIET);
            seen.push(shell.open_question());
            press(&mut shell.window);
        }
        shell.pass(NEARLY_QUIET);
        seen.push(shell.open_question());
        shell.pass(REST);

        // Assert
        assert!(seen.iter().all(Option::is_none), "{case}: {seen:?}");
        assert_eq!(shell.open_question(), Some(about(&["a.txt"])), "{case}");
    }
}

/// Covers QUESTION-040: only presses count. Somebody who moves the mouse to read something is asked.
#[test]
fn ask_when_quiet_when_only_the_mouse_moves_should_not_wait_longer() {
    // Arrange
    let mut shell = WaitingShell::new().expect("the shell can be set up");
    shell.window.simulate_keystrokes("x");
    shell.add("a.txt").expect("the kind is registered");
    let place = quiet_place(&mut shell.window);

    // Act
    for step in 0..5_u8 {
        shell.pass(QUIET / 5);
        shell.window.simulate_mouse_move(place - point(px(f32::from(step)), px(0.0)), None, Modifiers::none());
    }
    shell.context().run_until_parked();

    // Assert
    assert_eq!(shell.open_question(), Some(about(&["a.txt"])));
}

/// Something that keeps a question away, and what ends it.
struct Obstacle {
    /// What it is.
    case: &'static str,
    /// Puts it in the way.
    begin: fn(&mut WaitingShell, &FeatureDialogs) -> Option<ModalDialog>,
    /// Takes it away.
    end: fn(&mut WaitingShell, Option<ModalDialog>),
}

/// Opens the menu File with the mouse.
fn open_file_menu(window: &mut VisualTestContext) {
    let metrics = Theme::dark().metrics;
    window
        .simulate_click(point(px(metrics.frame_margin.get() + metrics.menu_item_padding.get()), px(metrics.menu_strip_height.get() / 2.0)), Modifiers::none());
}

/// Opens the list of the toolbar button New Project with the mouse.
fn open_toolbar_list(window: &mut VisualTestContext) {
    if let Some(drop_down) = window.debug_bounds("file.new-project-list-drop-down") {
        window.simulate_click(drop_down.center(), Modifiers::none());
    }
}

/// Begins to drag a tool window by its title bar.
fn begin_drag(window: &mut VisualTestContext) {
    if let Some(title) = window.debug_bounds("tool-window-title-text").map(|bounds| bounds.center()) {
        window.simulate_mouse_down(title, MouseButton::Left, Modifiers::none());
        for _ in 0..2 {
            window.simulate_mouse_move(title - point(px(300.0), px(-100.0)), Some(MouseButton::Left), Modifiers::none());
            window.run_until_parked();
        }
    }
}

/// Everything that QUESTION-040 names.
const OBSTACLES: [Obstacle; 7] = [
    Obstacle {
        case: "another window is active",
        begin: |shell, _| {
            shell.window.deactivate_window();
            None
        },
        end: |shell, _| shell.activate(),
    },
    Obstacle {
        case: "another question is open",
        begin: |shell, _| {
            let asked = shell.context().update(|app| shell.asked.ask("save", question_of(&SAVE), app));
            assert!(asked.is_ok(), "{asked:?}");
            None
        },
        end: |shell, _| drop(shell.answer("cancel")),
    },
    Obstacle {
        case: "a dialog is open",
        begin: |shell, dialogs| shell.context().update(|app| dialogs.open("About", app)),
        end: |shell, dialog| {
            if let Some(opened) = dialog {
                shell.context().update(|app| opened.close(app));
            }
            shell.activate();
        },
    },
    Obstacle {
        case: "a menu is open",
        begin: |shell, _| {
            open_file_menu(&mut shell.window);
            None
        },
        end: |shell, _| shell.window.simulate_keystrokes("escape"),
    },
    Obstacle {
        case: "the list of a toolbar button is open",
        begin: |shell, _| {
            open_toolbar_list(&mut shell.window);
            None
        },
        end: |shell, _| shell.window.simulate_keystrokes("escape"),
    },
    Obstacle {
        case: "a tool window is dragged",
        begin: |shell, _| {
            begin_drag(&mut shell.window);
            None
        },
        end: |shell, _| {
            let place = quiet_place(&mut shell.window);
            shell.window.simulate_mouse_up(place, MouseButton::Left, Modifiers::none());
            // The tool window floats now, if it was not docked. That is no dialog, so it is not in the way once the main window is active.
            shell.activate();
        },
    },
    Obstacle {
        case: "a mouse button is held",
        begin: |shell, _| {
            let place = quiet_place(&mut shell.window);
            shell.window.simulate_mouse_down(place, MouseButton::Left, Modifiers::none());
            None
        },
        end: |shell, _| {
            let place = quiet_place(&mut shell.window);
            shell.window.simulate_mouse_up(place, MouseButton::Left, Modifiers::none());
        },
    },
];

/// Covers QUESTION-040: however long it takes, the question waits until the main window is active and nothing else is open or held. Then it comes.
#[test]
fn ask_when_quiet_when_something_is_in_the_way_should_wait_until_it_is_gone() {
    for Obstacle { case, begin, end } in OBSTACLES {
        for is_wanted_before in [false, true] {
            // Arrange
            let mut shell = WaitingShell::new().expect("the shell can be set up");
            let dialogs = shell.shell.context.update(FeatureDialogs::register).expect("the command is new");
            if is_wanted_before {
                // The user is busy at that time, so the question waits already when the obstacle comes.
                shell.window.simulate_keystrokes("x");
                shell.add("a.txt").expect("the kind is registered");
            }
            let dialog = begin(&mut shell, &dialogs);
            shell.context().run_until_parked();
            if !is_wanted_before {
                shell.add("a.txt").expect("the kind is registered");
            }

            // Act
            shell.pass(LONG);
            let while_it_lasts = shell.open_question();
            end(&mut shell, dialog);
            shell.pass(QUIET);

            // Assert
            assert_ne!(while_it_lasts, Some(about(&["a.txt"])), "{case}, wanted before: {is_wanted_before}");
            assert_eq!(shell.open_question(), Some(about(&["a.txt"])), "{case}, wanted before: {is_wanted_before}");
        }
    }
}

/// Covers QUESTION-040: closing a menu with a key is a press as well, so the question does not open under the next one.
#[test]
fn ask_when_quiet_when_a_menu_was_just_closed_should_wait_for_a_second() {
    // Arrange
    let mut shell = WaitingShell::new().expect("the shell can be set up");
    open_file_menu(&mut shell.window);
    shell.add("a.txt").expect("the kind is registered");
    shell.pass(LONG);

    // Act
    shell.window.simulate_keystrokes("escape");
    shell.pass(NEARLY_QUIET);
    let before = shell.open_question();
    shell.pass(REST);

    // Assert
    assert_eq!((before, shell.open_question()), (None, Some(about(&["a.txt"]))));
}

/// Covers QUESTION-040 and QUESTION-001: what waits does not keep a command from asking. That question comes first.
#[test]
fn ask_when_a_question_waits_should_ask_at_once() {
    // Arrange
    let mut shell = WaitingShell::new().expect("the shell can be set up");
    shell.window.simulate_keystrokes("x");
    shell.add("a.txt").expect("the kind is registered");

    // Act
    let asked = shell.context().update(|app| shell.asked.ask("save", question_of(&SAVE), app));
    shell.pass(LONG);

    // Assert
    assert!(asked.is_ok(), "{asked:?}");
    assert_eq!(shell.open_question().map(|(kind, _)| kind).as_deref(), Some(SAVE.id));
    shell.answer("cancel");
    shell.pass(QUIET);
    assert_eq!(shell.open_question(), Some(about(&["a.txt"])));
}

/// Covers QUESTION-041: whatever comes together while it waits is one question with one list, and the feature is asked for it once, when it opens.
#[test]
fn ask_when_quiet_when_more_of_a_kind_waits_should_ask_once_about_everything() {
    // Arrange
    let mut shell = WaitingShell::new().expect("the shell can be set up");
    shell.window.simulate_keystrokes("x");

    // Act
    for name in ["a.txt", "b.txt", "c.txt"] {
        shell.add(name).expect("the kind is registered");
        shell.pass(QUIET / 5);
    }
    let prepared_while_waiting = *shell.undecided.prepared.borrow();
    shell.pass(QUIET);

    // Assert
    assert_eq!(shell.open_question(), Some(about(&["a.txt", "b.txt", "c.txt"])));
    assert_eq!((prepared_while_waiting, *shell.undecided.prepared.borrow()), (0, 1));
    shell.answer("cancel");
    shell.pass(LONG);
    assert_eq!(shell.open_question(), None);
    assert_eq!(*shell.undecided.answers.borrow(), ["cancel"]);
    assert_eq!(*shell.undecided.prepared.borrow(), 1, "each wish waited by itself");
}

/// Covers QUESTION-041: when there is nothing left to decide, such as after the file was changed back, nobody is asked. The next reason is asked about as
/// usual.
#[test]
fn ask_when_quiet_when_the_reason_goes_away_should_not_ask() {
    // Arrange
    let mut shell = WaitingShell::new().expect("the shell can be set up");
    shell.window.simulate_keystrokes("x");
    shell.add("a.txt").expect("the kind is registered");

    // Act
    shell.undecided.names.borrow_mut().clear();
    shell.pass(LONG);
    let after_it_went = shell.open_question();
    shell.add("b.txt").expect("the kind is registered");
    shell.pass(QUIET);

    // Assert
    assert_eq!(after_it_went, None);
    assert_eq!(shell.open_question(), Some(about(&["b.txt"])));
}

/// Covers QUESTION-042: the open question stays as the user has read it. What comes meanwhile is the next one, and that waits for a second again.
#[test]
fn ask_when_quiet_when_one_is_open_should_ask_the_next_one_a_second_after_the_answer() {
    // Arrange
    let mut shell = WaitingShell::new().expect("the shell can be set up");
    shell.add("a.txt").expect("the kind is registered");
    shell.pass(QUIET);
    let first = question_state(shell.context());

    // Act
    for name in ["b.txt", "c.txt"] {
        shell.add(name).expect("the kind is registered");
        shell.pass(LONG);
    }
    let unchanged = question_state(shell.context());
    shell.answer("cancel");
    let at_once = shell.open_question();
    shell.pass(NEARLY_QUIET);
    let nearly = shell.open_question();
    shell.pass(REST);

    // Assert
    assert_eq!(first.pointer("/items/0/text"), Some(&json!("a.txt")));
    assert_eq!(unchanged, first);
    assert_eq!((at_once, nearly), (None, None));
    assert_eq!(shell.open_question(), Some(about(&["b.txt", "c.txt"])));
}

/// Covers QUESTION-042: questions of different kinds that wait come one after the other too, the one first that was wanted first.
#[test]
fn ask_when_quiet_when_different_kinds_wait_should_ask_them_a_second_apart() {
    // Arrange
    let mut shell = WaitingShell::new().expect("the shell can be set up");
    shell.window.simulate_keystrokes("x");
    shell.add("a.txt").expect("the kind is registered");
    let prepare = |_: &mut App| Some(PreparedQuestion::new(question_of(&SAVE), |_, _| {}));
    shell.context().update(|app| QuestionService::ask_when_quiet(app, SAVE.id, prepare)).expect("the kind is registered");

    // Act
    shell.pass(LONG);
    let first = shell.open_question();
    shell.answer("cancel");
    shell.pass(NEARLY_QUIET);
    let between = shell.open_question();
    shell.pass(REST);

    // Assert
    assert_eq!((first, between), (Some(about(&["a.txt"])), None));
    assert_eq!(shell.open_question().map(|(kind, _)| kind).as_deref(), Some(SAVE.id));
}

/// Covers QUESTION-041 and FILECMD-043: a feature whose things each have a question of their own wants the next one when it gets the answer.
#[test]
fn ask_when_quiet_when_called_from_an_answer_should_ask_the_next_one_after_a_second() {
    // Arrange
    let mut shell = WaitingShell::new().expect("the shell can be set up");
    let left = Rc::new(RefCell::new(vec!["b.txt", "a.txt"]));
    shell.context().update(|app| ask_one_by_one(&left, app)).expect("the kind is registered");
    shell.pass(QUIET);
    let first = shell.open_question();

    // Act
    shell.answer("cancel");
    let at_once = is_question_open(shell.context());
    shell.pass(QUIET);

    // Assert
    assert_eq!((first, at_once), (Some(about(&["a.txt"])), false));
    assert_eq!(shell.open_question(), Some(about(&["b.txt"])));
    shell.answer("cancel");
    shell.pass(LONG);
    assert_eq!(shell.open_question(), None);
}

/// Wants a question about the last name of `left` alone, and about the next one after each answer.
///
/// # Errors
///
/// Returns why it is not asked.
fn ask_one_by_one(left: &Rc<RefCell<Vec<&'static str>>>, app: &mut App) -> Result<(), QuestionError> {
    let names = Rc::clone(left);
    QuestionService::ask_when_quiet(app, DELETE.id, move |_| {
        let name = names.borrow_mut().pop()?;
        let question = Question { origin: CommandOrigin::Rustide, items: vec![QuestionItem::new(name)], ..question_of(&DELETE) };
        let later = Rc::clone(&names);
        let answered = move |_: &'static str, answer_app: &mut App| drop(ask_one_by_one(&later, answer_app));
        Some(PreparedQuestion::new(question, answered))
    })
}

/// Covers QUESTION-043: without a window nothing is asked, however long it takes, and what is undecided stays so. It is asked when there is a window.
#[test]
fn ask_when_quiet_when_there_is_no_window_should_not_ask() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    AskedQuestions::with_kinds(&shell.context).expect("the kinds are new");
    let undecided = Undecided::default();

    // Act
    let requested = shell.context.update(|app| undecided.add("a.txt", app));
    shell.context.executor().advance_clock(LONG);
    shell.context.run_until_parked();

    // Assert
    assert_eq!(requested, Ok(()));
    assert!(!is_question_open(&shell.context));
    assert_eq!((*undecided.prepared.borrow(), undecided.names.borrow().as_slice()), (0, ["a.txt"].as_slice()));
    let mut window = shell.open_window();
    window.update(|opened, _| opened.activate_window());
    shell.context.executor().advance_clock(LONG);
    shell.context.run_until_parked();
    assert!(is_question_open(&shell.context), "there is a window now");
}

/// Returns a question of the kind [`DELETE`] about `a.txt` that an agent caused.
fn question_of_an_agent() -> Question {
    Question { origin: CommandOrigin::Agent(None), items: vec![QuestionItem::new("a.txt")], ..question_of(&DELETE) }
}

/// Covers QUESTION-069: an agent's question is there for the agent at once, but its window does not come while the user types, and the user's windows go on
/// working.
#[test]
fn ask_when_an_agent_caused_the_question_should_open_its_window_at_a_quiet_moment() {
    // Arrange
    let mut shell = WaitingShell::new().expect("the shell can be set up");
    shell.window.simulate_keystrokes("x");

    // Act
    let asked = shell.context().update(|app| shell.asked.ask("it", question_of_an_agent(), app));
    shell.context().run_until_parked();

    // Assert
    assert!(asked.is_ok(), "{asked:?}");
    assert_eq!(shell.open_question(), Some(about(&["a.txt"])));
    for step in 0..5 {
        shell.pass(NEARLY_QUIET);
        assert!(!shell.is_shown(), "step {step}");
        open_file_menu(&mut shell.window);
        assert!(shell.window.debug_bounds(FIRST_MENU_ROW).is_some(), "step {step}: the main window takes no clicks");
        shell.window.simulate_keystrokes("escape");
    }
    shell.pass(QUIET);
    assert!(shell.is_shown());
    assert_eq!(shell.open_question(), Some(about(&["a.txt"])));
}

/// Covers QUESTION-069: whatever keeps Rustide's own questions away keeps the window of an agent's question away.
#[test]
fn ask_when_an_agent_caused_the_question_and_something_is_in_the_way_should_wait_until_it_is_gone() {
    for Obstacle { case, begin, end } in OBSTACLES.into_iter().filter(|obstacle| obstacle.case != "another question is open") {
        // Arrange
        let mut shell = WaitingShell::new().expect("the shell can be set up");
        let dialogs = shell.shell.context.update(FeatureDialogs::register).expect("the command is new");
        let dialog = begin(&mut shell, &dialogs);
        shell.context().run_until_parked();
        let asked = shell.context().update(|app| shell.asked.ask("it", question_of_an_agent(), app));

        // Act
        shell.pass(LONG);
        let while_it_lasts = shell.is_shown();
        end(&mut shell, dialog);
        shell.pass(QUIET);

        // Assert
        assert!(asked.is_ok(), "{case}: {asked:?}");
        assert_eq!((while_it_lasts, shell.is_shown()), (false, true), "{case}");
    }
}

/// Covers QUESTION-069: an agent need not wait for the window to answer its question, and then no window comes.
#[test]
fn answer_question_when_the_window_still_waits_should_never_show_it() {
    // Arrange
    let mut shell = WaitingShell::new().expect("the shell can be set up");
    shell.window.simulate_keystrokes("x");
    shell.context().update(|app| shell.asked.ask("it", question_of_an_agent(), app)).expect("no question is open");
    shell.context().run_until_parked();
    let number = question_state(shell.context()).get("id").map_or_default(Value::to_string);

    // Act
    let outcome = shell.context().update(|app| {
        let answer = |for_app: &mut App| CommandDispatcher::run(ANSWER_QUESTION, &answer_arguments(&number, "cancel"), for_app);
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), answer)
    });

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let is_shown: Vec<bool> = (0..3)
        .map(|_| {
            shell.pass(QUIET);
            shell.is_shown()
        })
        .collect();
    assert_eq!((is_shown, shell.asked.answers()), (vec![false; 3], vec![("it", "cancel")]));
}

/// Covers QUESTION-069 and QUESTION-036: a command of the user is never refused because of a question that nobody can see, so that one is shown at once, also
/// when the command only looks whether it could ask.
#[test]
fn run_when_the_window_of_an_agents_question_still_waits_should_show_that_one() {
    for id in [ASKING, EXIT] {
        // Arrange
        let mut shell = WaitingShell::new().expect("the shell can be set up");
        let asked = shell.asked.clone();
        let handler = Rc::new(move |_: &_, app: &mut App| asked.ask("the user's", question_of(&SAVE), app).map(drop).map_err(|error| error.to_string()));
        shell.context().update(|app| CommandDispatcher::register(app, Command::new(ASKING, "Ask"), Some(handler))).expect("the command is new");
        shell.window.simulate_keystrokes("x");
        shell.context().update(|app| shell.asked.ask("the agent's", question_of_an_agent(), app)).expect("no question is open");
        shell.context().run_until_parked();
        let is_shown_before = shell.is_shown();

        // Act
        let run = |app: &mut App| CommandDispatcher::run(id, &CommandArguments::default(), app);
        let outcome = shell.context().update(|app| CommandDispatcher::run_for(app, CommandOrigin::User, run));
        shell.context().run_until_parked();

        // Assert
        assert_ne!(outcome, CommandOutcome::Completed, "{id}");
        assert_eq!((is_shown_before, shell.is_shown()), (false, true), "{id}");
        assert_eq!(shell.open_question(), Some(about(&["a.txt"])), "{id}");
    }
}

/// Covers QUESTION-069: a question that the user has caused is the answer to what the user just did, so it never waits.
#[test]
fn ask_when_the_user_caused_the_question_should_show_it_at_once() {
    // Arrange
    let mut shell = WaitingShell::new().expect("the shell can be set up");
    shell.window.simulate_keystrokes("x");

    // Act
    let asked = shell.context().update(|app| shell.asked.ask("it", question_of(&DELETE), app));
    shell.context().run_until_parked();

    // Assert
    assert!(asked.is_ok(), "{asked:?}");
    assert!(shell.is_shown());
}
