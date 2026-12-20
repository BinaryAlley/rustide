//! Integration tests for a question about two versions of one file: the [`VersionComparison`] in the dialog, its size, its keys and what agents read of it
//! (FILECMD-043, QUESTION-010, SOLSTATE-006).

use std::{
    path::PathBuf,
    time::{Duration, SystemTime},
};

use gpui::{App, Bounds, Modifiers, MouseButton, Pixels, ScrollDelta, ScrollEvent, VisualTestContext, point, px, size};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_text::{TextEncoding, TextSnapshot, TextVersion};
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, ComparedContent, ComparedVersion, FolderPlace, PreparedQuestion, Question, QuestionAnswer, QuestionKind, QuestionService,
    StatePart, StateRegistry, VersionComparison,
};
use serde_json::{Value, json};

use crate::{
    asked_questions::{CANCEL, PLAIN, QUESTION_STATE, is_question_open, question_of, question_part, question_state},
    file_command_shell::FileCommandShell,
};

/// Goes to the next difference, as F8 does.
const NEXT: &str = "window.next-difference";

/// Goes to the previous difference, as Shift+F8 does.
const PREVIOUS: &str = "window.previous-difference";

/// An agent.
const AGENT: AgentConnectionId = AgentConnectionId::new(1);

/// Long enough for a question to come by itself (QUESTION-040).
const QUIET: Duration = Duration::from_secs(60);

/// How far measured places may be off.
const TOLERANCE: f32 = 1.5;

/// A kind for two versions, which only the user answers.
const CHOOSE: QuestionKind = QuestionKind {
    id: "test.choose-version",
    description: "Which of two versions of a file is kept.",
    answers: &[QuestionAnswer { id: "left", ..PLAIN }, QuestionAnswer { id: "right", ..PLAIN }, CANCEL],
    user_only: Some("Only the user can decide which version is kept."),
};

/// The main window with a question about two versions.
struct ComparisonShell {
    /// The shell.
    shell: FileCommandShell,
    /// The main window.
    main: VisualTestContext,
    /// The dialog.
    dialog: VisualTestContext,
}

impl ComparisonShell {
    /// Opens the dialog with `comparison`.
    ///
    /// # Errors
    ///
    /// Returns why it did not open.
    fn new(comparison: VersionComparison) -> Result<Self, String> {
        let mut shell = FileCommandShell::new()?;
        let main = shell.open_window();
        shell.context.update(|app| QuestionService::register(app, CHOOSE)).map_err(|error| error.to_string())?;
        let before = shell.context.windows();
        let mut waiting = Some(comparison);
        let prepare = move |_: &mut App| {
            let question = Question { origin: CommandOrigin::Rustide, note: Some("The other one goes away.".into()), ..question_of(&CHOOSE) };
            waiting.take().map(|found| PreparedQuestion::new(question, |_, _| {}).with_comparison(found))
        };
        shell.context.update(|app| QuestionService::ask_when_quiet(app, CHOOSE.id, prepare)).map_err(|error| error.to_string())?;
        let mut this = Self { dialog: main.clone(), shell, main };
        this.main.update(|window, _| window.activate_window());
        this.shell.context.executor().advance_clock(QUIET);
        this.shell.context.run_until_parked();
        let opened: Vec<_> = this.shell.context.windows().into_iter().filter(|handle| !before.contains(handle)).collect();
        let [handle] = opened.as_slice() else { return Err(format!("{} windows opened", opened.len())) };
        this.dialog = VisualTestContext::from_window(*handle, &this.shell.context);
        this.dialog.run_until_parked();
        Ok(this)
    }

    /// Returns where the element with the debug selector `selector` is drawn, if it is.
    fn place(&mut self, selector: &str) -> Option<Bounds<Pixels>> {
        self.dialog.debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
    }

    /// Returns where the row numbered `row` is drawn on `side`, if it is.
    fn row(&mut self, side: &str, row: usize) -> Option<Bounds<Pixels>> {
        self.place(&format!("comparison-{side}-row-{row}"))
    }

    /// Presses `keys` in the dialog.
    fn press(&mut self, keys: &str) {
        self.dialog.simulate_keystrokes(keys);
        self.dialog.run_until_parked();
    }

    /// Returns the part `name` of the comparison in the state of the question.
    fn state(&self, name: &str) -> Value {
        question_state(&self.shell.context).pointer(&format!("/comparison/{name}")).cloned().unwrap_or_default()
    }

    /// Returns the number of the difference that is shown, counted from 1.
    fn current(&self) -> Value {
        self.state("currentDifference")
    }

    /// Runs the command `id` for `origin`.
    fn run(&self, origin: CommandOrigin, id: &'static str) -> CommandOutcome {
        let arguments = CommandArguments::default();
        let run = |app: &mut App| CommandDispatcher::run_for(app, origin, |for_app| CommandDispatcher::run(CommandId::new(id), &arguments, for_app));
        let outcome = self.shell.context.update(run);
        self.shell.context.run_until_parked();
        outcome
    }
}

/// Returns a version with the text `text`.
fn version(heading: &'static str, text: &str, encoding: TextEncoding) -> ComparedVersion {
    let size = text.len().try_into().unwrap_or(u64::MAX);
    let content = ComparedContent::Text { text: TextSnapshot::new(text, TextVersion::default()), encoding };
    ComparedVersion { heading: heading.into(), modified: SystemTime::UNIX_EPOCH, size, content }
}

/// Returns the second of three files, with the texts of its two versions.
fn comparison_of(left: &str, right: &str) -> VersionComparison {
    VersionComparison {
        path: PathBuf::from("Shelf.cs"),
        number: 2,
        count: 3,
        left: version("The file as it is now", left, TextEncoding::Utf8),
        right: version("The text that was being saved", right, TextEncoding::Utf8),
    }
}

/// Returns `count` lines, where the ones in `changed` end with `mark`.
fn lines(count: usize, changed: &[usize], mark: &str) -> String {
    let numbered: Vec<String> = (0..count).map(|line| format!("line {line}{}", if changed.contains(&line) { mark } else { "" })).collect();
    numbered.join("\n")
}

/// Covers QUESTION-010: the dialog takes 80 % of the main window in both directions.
#[test]
fn ask_when_quiet_when_there_is_a_comparison_should_take_most_of_the_main_window() {
    // Act
    let mut shell = ComparisonShell::new(comparison_of("a", "b")).expect("the dialog opens");

    // Assert
    let main = shell.main.update(|window, _| window.viewport_size());
    let dialog = shell.dialog.update(|window, _| window.viewport_size());
    for (actual, whole) in [(dialog.width, main.width), (dialog.height, main.height)] {
        assert!((f32::from(actual) - 0.8 * f32::from(whole)).abs() <= TOLERANCE, "{dialog:?} in {main:?}");
    }
}

/// Covers QUESTION-010 and FILECMD-043: which of several files it is stands above the question, and the versions are beside each other under their headings,
/// where else the list is.
#[test]
fn ask_when_quiet_when_there_is_a_comparison_should_draw_the_parts_from_top_to_bottom() {
    // Act
    let mut shell = ComparisonShell::new(comparison_of("a\nb", "a\nc")).expect("the dialog opens");

    // Assert
    let selectors = ["comparison-position", "question-text", "comparison-left-heading", "comparison-left", "question-note", "dialog-button-LEFT"];
    let places = selectors.map(|selector| shell.place(selector).unwrap_or_else(|| panic!("{selector} is not drawn")));
    for (pair, names) in places.windows(2).zip(selectors.windows(2)) {
        let [above, below] = pair else { continue };
        assert!(above.bottom() <= below.top() + px(TOLERANCE), "{names:?}: {above:?}, {below:?}");
    }
    let [left, right] = ["comparison-left", "comparison-right"].map(|side| shell.place(side).expect("both sides are drawn"));
    assert!(left.right() <= right.left() && left.top() == right.top() && left.size == right.size, "{left:?}, {right:?}");
}

/// Covers FILECMD-043: one file alone needs no number.
#[test]
fn ask_when_quiet_when_there_is_one_file_should_not_number_it() {
    // Act
    let mut shell = ComparisonShell::new(VersionComparison { number: 1, count: 1, ..comparison_of("a", "b") }).expect("the dialog opens");

    // Assert
    assert!(shell.place("comparison-position").is_none());
    assert!(shell.place("comparison-left").is_some());
}

/// Covers QUESTION-010: with the dialog both sides grow and shrink, and the buttons stay.
#[test]
fn simulate_resize_when_there_is_a_comparison_should_give_both_sides_the_room() {
    // Arrange
    let mut shell = ComparisonShell::new(comparison_of("a", "b")).expect("the dialog opens");
    let mut sizes = Vec::new();

    for (width, height) in [(1_000.0, 700.0), (700.0, 500.0)] {
        // Act
        shell.dialog.simulate_resize(size(px(width), px(height)));
        shell.dialog.run_until_parked();

        // Assert
        let [left, right, button] =
            ["comparison-left", "comparison-right", "dialog-button-LEFT"].map(|selector| shell.place(selector).expect("everything is drawn"));
        assert_eq!(left.size, right.size);
        assert!(button.bottom() <= px(height) && right.right() <= px(width), "{button:?}, {right:?}");
        sizes.push(left.size);
    }
    assert!(matches!(sizes.as_slice(), [large, small] if large.width > small.width && large.height > small.height), "{sizes:?}");
}

/// Covers FILECMD-043: equal lines are beside each other, with a gap where the other side has none, and lines that differ have a sign at the edge.
#[test]
fn ask_when_quiet_when_lines_differ_should_draw_them_beside_each_other_with_signs() {
    // Act
    let mut shell = ComparisonShell::new(comparison_of("a\nb\nc", "a\nx\ny\nc")).expect("the dialog opens");

    // Assert
    for row in 0..4 {
        let [left, right] = ["left", "right"].map(|side| shell.row(side, row).unwrap_or_else(|| panic!("row {row} is not drawn")));
        assert_eq!((left.top(), left.size.height), (right.top(), right.size.height), "row {row}");
    }
    let signs = |drawn: &mut ComparisonShell, side: &str| (0..4).map(|row| drawn.place(&format!("comparison-{side}-sign-{row}")).is_some()).collect::<Vec<_>>();
    assert_eq!(signs(&mut shell, "left"), [false, true, false, false]);
    assert_eq!(signs(&mut shell, "right"), [false, true, true, false]);
    let rows = [
        json!({ "left": "a", "right": "a", "isEqual": true }),
        json!({ "left": "b", "right": "x", "isEqual": false }),
        json!({ "left": null, "right": "y", "isEqual": false }),
        json!({ "left": "c", "right": "c", "isEqual": true }),
    ];
    assert_eq!(shell.state("rows"), Value::from(rows.to_vec()));
    assert_eq!((shell.state("rowCount"), shell.state("differenceCount")), (json!(4), json!(1)));
}

/// Covers FILECMD-043: both sides scroll together.
#[test]
fn simulate_event_when_one_side_is_scrolled_should_scroll_the_other_one_too() {
    for side in ["left", "right"] {
        // Arrange
        let mut shell = ComparisonShell::new(comparison_of(&lines(500, &[0], " old"), &lines(500, &[0], " new"))).expect("the dialog opens");
        let before = shell.row("left", 5).expect("the row is drawn").top();
        let position = shell.place(&format!("comparison-{side}")).expect("the side is drawn").center();

        // Act
        let wheel = ScrollEvent { position, delta: ScrollDelta::Lines(point(0.0, -1.0)), ..ScrollEvent::default() };
        shell.dialog.simulate_event(wheel);
        shell.dialog.run_until_parked();

        // Assert
        let [left, right] = ["left", "right"].map(|drawn| shell.row(drawn, 5).map(|place| place.top()));
        assert!(left.is_some_and(|top| top < before), "{side}: {left:?}, before {before:?}");
        assert_eq!(left, right, "{side}");
    }
}

/// Covers FILECMD-043: the dialog opens at the first difference, F8 and Shift+F8 go to the others, and each is in sight then.
#[test]
fn simulate_keystrokes_when_there_are_several_differences_should_go_from_one_to_the_next() {
    // Arrange
    let changed = [300, 600, 900];
    let mut shell = ComparisonShell::new(comparison_of(&lines(1_000, &changed, " old"), &lines(1_000, &changed, " new"))).expect("the dialog opens");
    let steps = [("", 1), ("f8", 2), ("f8", 3), ("shift-f8", 2), ("shift-f8", 1)];

    for (index, (key, expected)) in steps.into_iter().enumerate() {
        // Act
        if !key.is_empty() {
            shell.press(key);
        }

        // Assert
        assert_eq!(shell.current(), json!(expected), "step {index}");
        let row = changed.get(expected - 1).copied().unwrap_or_default();
        let side = shell.place("comparison-right").expect("the side is drawn");
        let place = shell.row("right", row).unwrap_or_else(|| panic!("step {index}: the difference is not drawn"));
        assert!(place.top() >= side.top() && place.bottom() <= side.bottom(), "step {index}: {place:?} in {side:?}");
    }
}

/// Covers FILECMD-043: the buttons for the next and the previous difference do what the keys do.
#[test]
fn simulate_click_when_a_button_for_differences_is_clicked_should_go_there() {
    // Arrange
    let mut shell = ComparisonShell::new(comparison_of(&lines(100, &[10, 90], " old"), &lines(100, &[10, 90], " new"))).expect("the dialog opens");

    for (selector, expected) in [("comparison-next", 2), ("comparison-previous", 1)] {
        // Act
        let button = shell.place(selector).unwrap_or_else(|| panic!("{selector} is not drawn"));
        shell.dialog.simulate_click(button.center(), Modifiers::none());
        shell.dialog.run_until_parked();

        // Assert
        assert_eq!(shell.current(), json!(expected), "{selector}");
        assert!(is_question_open(&shell.shell.context), "{selector}");
    }
}

/// Covers AGENTS.md rule 22 and FILECMD-043: the commands do the same for agents, and say that they did not run when there is nothing to go to.
#[test]
fn run_when_an_agent_goes_through_the_differences_should_work_only_while_they_are_shown() {
    // Arrange
    let mut shell = ComparisonShell::new(comparison_of(&lines(100, &[10, 90], " old"), &lines(100, &[10, 90], " new"))).expect("the dialog opens");

    // Act
    let outcomes = [NEXT, PREVIOUS].map(|id| (shell.run(CommandOrigin::Agent(Some(AGENT)), id), shell.current()));

    // Assert
    assert_eq!(outcomes, [(CommandOutcome::Completed, json!(2)), (CommandOutcome::Completed, json!(1))]);
    shell.press("escape");
    assert!(!is_question_open(&shell.shell.context));
    for id in [NEXT, PREVIOUS] {
        assert_ne!(shell.run(CommandOrigin::User, id), CommandOutcome::Completed, "{id}");
    }
}

/// Covers FILECMD-043 and QUESTION-020: the default is the way out, so Enter and Esc decide nothing.
#[test]
fn simulate_keystrokes_when_enter_or_escape_is_pressed_should_give_the_way_out() {
    for key in ["enter", "escape"] {
        // Arrange
        let mut shell = ComparisonShell::new(comparison_of("a", "b")).expect("the dialog opens");
        let state = question_state(&shell.shell.context);

        // Act
        shell.press(key);

        // Assert
        let answers = state.get("answers").and_then(Value::as_array).cloned().unwrap_or_default();
        let default: Vec<_> = answers.iter().filter(|answer| answer["isDefault"] == true).map(|answer| answer["id"].clone()).collect();
        assert_eq!(default, ["cancel"], "{key}");
        assert!(!is_question_open(&shell.shell.context), "{key}");
    }
}

/// Covers FILECMD-043: text of one side can be marked with the mouse and copied, without the lines of the other side and without its gaps.
#[test]
fn simulate_keystrokes_when_lines_are_marked_should_copy_those_of_their_side() {
    for (side, expected) in [("left", "first\nsecond\nlast"), ("right", "first\nchanged\nadded\nlast")] {
        // Arrange
        let mut shell = ComparisonShell::new(comparison_of("first\nsecond\nlast", "first\nchanged\nadded\nlast")).expect("the dialog opens");
        let [start, end] = [0, 3].map(|row| shell.place(&format!("comparison-{side}-text-{row}")).expect("the text is drawn"));
        let start = point(start.left(), start.center().y);
        let end = point(end.right() + px(2.0), end.center().y);

        // Act
        shell.dialog.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        shell.dialog.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::none());
        shell.dialog.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
        shell.press("ctrl-c");

        // Assert
        let copied = shell.shell.context.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.map(|text| text.replace("\r\n", "\n")).as_deref(), Some(expected), "{side}");
    }
}

/// Covers FILECMD-043: nothing that is typed changes a version.
#[test]
fn simulate_keystrokes_when_something_is_typed_should_change_neither_version() {
    // Arrange
    let mut shell = ComparisonShell::new(comparison_of("a\nb", "a\nc")).expect("the dialog opens");
    let before = question_state(&shell.shell.context);
    let place = shell.place("comparison-right-text-1").expect("the text is drawn").center();
    shell.dialog.simulate_click(place, Modifiers::none());

    // Act
    shell.press("x backspace delete ctrl-v ctrl-x");

    // Assert
    assert_eq!(question_state(&shell.shell.context), before);
}

/// Covers FILECMD-043: when only what is written around the text differs, each heading says what its version has.
#[test]
fn ask_when_quiet_when_only_the_kind_of_text_differs_should_say_so_in_the_headings() {
    let text = |line_break: &str| format!("a{line_break}b{line_break}");
    let with = |left: &str, left_encoding, right: &str, right_encoding| VersionComparison {
        left: version("now", left, left_encoding),
        right: version("saved", right, right_encoding),
        ..comparison_of("", "")
    };
    let cases = [
        ("line breaks", with(&text("\n"), TextEncoding::Utf8, &text("\r\n"), TextEncoding::Utf8), ["LF", "CRLF"]),
        (
            "byte order mark",
            with(&text("\n"), TextEncoding::Utf8, &text("\n"), TextEncoding::Utf8WithByteOrderMark),
            [TextEncoding::Utf8.name(), TextEncoding::Utf8WithByteOrderMark.name()],
        ),
        (
            "encoding",
            with(&text("\n"), TextEncoding::Utf16LittleEndian, &text("\n"), TextEncoding::Utf8),
            [TextEncoding::Utf16LittleEndian.name(), TextEncoding::Utf8.name()],
        ),
    ];
    for (case, comparison, expected) in cases {
        // Act
        let shell = ComparisonShell::new(comparison).expect("the dialog opens");

        // Assert
        assert_eq!((shell.state("differenceCount"), shell.current()), (json!(0), Value::Null), "{case}");
        for (side, kind) in ["left", "right"].iter().zip(expected) {
            let heading = shell.state(&format!("{side}/heading"));
            assert!(heading.as_str().is_some_and(|shown| shown.contains(kind)), "{case}: {heading} without {kind}");
        }
    }
}

/// Covers FILECMD-043: what is no text, or too large, is told by its size and the reason, and the user can decide all the same.
#[test]
fn ask_when_quiet_when_a_version_cannot_be_shown_should_say_why() {
    for is_left in [true, false] {
        // Arrange
        let hidden = |heading: &'static str| ComparedVersion {
            heading: heading.into(),
            modified: SystemTime::UNIX_EPOCH,
            size: 123_456_789,
            content: ComparedContent::NotShown { reason: "This is no text.".into() },
        };
        let whole = comparison_of("a", "b");
        let comparison = if is_left { VersionComparison { left: hidden("now"), ..whole } } else { VersionComparison { right: hidden("saved"), ..whole } };

        // Act
        let mut shell = ComparisonShell::new(comparison).expect("the dialog opens");

        // Assert
        let (hidden_side, other) = if is_left { ("left", "right") } else { ("right", "left") };
        assert_eq!(shell.state(&format!("{hidden_side}/reason")), "This is no text.", "{hidden_side}");
        assert_eq!(shell.state(&format!("{hidden_side}/size")), 123_456_789, "{hidden_side}");
        assert_eq!(shell.state(&format!("{other}/reason")), Value::Null, "{hidden_side}");
        assert_eq!((shell.state("differenceCount"), shell.state("rowCount")), (json!(0), json!(0)), "{hidden_side}");
        assert!(shell.place(&format!("comparison-{hidden_side}-reason")).is_some(), "{hidden_side}");
        let button = shell.place("dialog-button-LEFT").expect("the button is drawn");
        shell.dialog.simulate_click(button.center(), Modifiers::none());
        shell.dialog.run_until_parked();
        assert!(!is_question_open(&shell.shell.context), "{hidden_side}");
    }
}

/// Covers FILECMD-043 and SOLSTATE-006: an agent reads which file it is, how many there are and both texts in parts, but the texts only when it may read the
/// file. The user's view is the same either way.
#[test]
fn read_part_when_an_agent_reads_the_question_should_hold_the_texts_only_of_files_it_may_read() {
    let folder = tempfile::tempdir().expect("a folder can be made");
    for may_read in [false, true] {
        // Arrange
        let comparison = VersionComparison { path: folder.path().join("Shelf.cs"), ..comparison_of(&lines(50, &[40], " old"), &lines(50, &[40], " new")) };
        let shell = ComparisonShell::new(comparison).expect("the dialog opens");
        if may_read {
            let place = FolderPlace::new(folder.path().to_path_buf()).follow();
            shell.shell.context.update(|app| AgentFolders::give(app, AGENT, vec![place]));
        }

        // Act
        let part = shell.shell.context.update(|app| {
            let read = |for_app: &mut App| StateRegistry::read_part(for_app, QUESTION_STATE, StatePart::new(Some(39), Some(2)));
            CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AGENT)), read)
        });

        // Assert
        let for_the_agent = part.unwrap_or_default().get("comparison").cloned().unwrap_or_default();
        assert_eq!((&for_the_agent["number"], &for_the_agent["count"]), (&json!(2), &json!(3)), "{may_read}: {for_the_agent}");
        let expected = if may_read {
            vec![json!({ "left": "line 39", "right": "line 39", "isEqual": true }), json!({ "left": "line 40 old", "right": "line 40 new", "isEqual": false })]
        } else {
            Vec::new()
        };
        assert_eq!(for_the_agent["rows"], Value::from(expected), "{may_read}");
        assert_eq!(for_the_agent["refusal"].is_string(), !may_read, "{may_read}: {for_the_agent}");
        let for_the_user = question_part(&shell.shell.context, 40, 1);
        assert_eq!(for_the_user.pointer("/comparison/rows/0/left"), Some(&json!("line 40 old")), "{may_read}");
    }
}

/// Covers FILECMD-043: a question without two versions has no comparison, in its dialog or in its state.
#[test]
fn ask_when_there_is_no_comparison_should_have_none_in_the_state() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let _window = shell.open_window();
    shell.context.update(|app| QuestionService::register(app, CHOOSE)).expect("the kind is new");

    // Act
    shell.context.update(|app| QuestionService::ask(app, question_of(&CHOOSE), |_, _| {})).expect("the question is asked");
    shell.context.run_until_parked();

    // Assert
    assert_eq!(question_state(&shell.context).get("comparison"), Some(&Value::Null));
}
