//! Integration tests for the tests above methods and the box of them (TESTEXP-080 to TESTEXP-084). The document of the shell plays the editor with the hints.

use std::{collections::BTreeSet, path::PathBuf, rc::Rc, sync::Arc};

use gpui::{App, Context, IntoElement, ParentElement as _, Render, Styled as _, VisualTestContext, Window, div, px, size};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::TestOutcome;
use rustide_language::CallingMethod;
use rustide_test_explorer::TestState;
use rustide_text::LineIndex;
use rustide_user_interface::{
    CLOSE_HINT_BOX, CommandDispatcher, CommandHandler, HintBox, HintPart, HintPartPlace, HintParts, HintedDeclaration, StateRegistry,
};
use serde_json::{Value, json};

use crate::{
    running_tests::{has_ended, identifiers_of, play_run, shell_with_found_tests},
    test_explorer_shell::{PROJECT, SCORE_TESTS, TestExplorerShell, bounds_of, click, double_click, report_of, sample_tests, text_in},
    test_host::{asked_identifiers, run_request},
};

/// The state of the box.
const BOX: &str = "test-box";

/// The command of the part before the references.
const SHOW_TEST: &str = "test.show-test-at-hint";

/// The command of the part after them.
const SHOW_TESTS: &str = "test.show-tests-of-member";

/// Shows a box as the editor does, without its border.
struct BoxWindow(HintBox);

impl Render for BoxWindow {
    fn render(&mut self, _: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        div().w(px(700.0)).h((self.0.height)(context)).child(self.0.view.clone())
    }
}

/// Returns the method `method` of `ScoreTests`, at whose hint nothing is known to use it.
fn test_method(method: &str) -> HintedDeclaration {
    HintedDeclaration {
        path: Arc::from(PathBuf::from(SCORE_TESTS)),
        line: LineIndex::new(20),
        type_name: "Shop.Tests.Orders.ScoreTests".to_owned(),
        member_name: method.to_owned(),
        callers: Arc::default(),
    }
}

/// The file with the member.
const SCORE_FILE: &str = if cfg!(windows) { "C:/shop/Shop/Score.cs" } else { "/shop/Shop/Score.cs" };

/// Returns a member that the methods `callers`, each a class and a method, use themselves.
fn member_used_by(callers: &[(&str, &str)]) -> HintedDeclaration {
    let caller = |(class, method): &(&str, &str)| CallingMethod {
        project_path: PathBuf::from(PROJECT),
        type_name: format!("Shop.Tests.Orders.{class}"),
        method_name: (*method).to_owned(),
    };
    HintedDeclaration {
        path: Arc::from(PathBuf::from(SCORE_FILE)),
        line: LineIndex::new(4),
        type_name: "Shop.Score".to_owned(),
        member_name: "Add".to_owned(),
        callers: callers.iter().map(caller).collect(),
    }
}

/// Returns a member that every sample test uses.
fn member_of_all() -> HintedDeclaration {
    member_used_by(&[("ScoreTests", "Counts"), ("ScoreTests", "Starts_at_zero"), ("CartTests", "Removes_an_item"), ("CartTests", "Adds_the_price")])
}

/// Returns the parts above `declaration`.
fn parts(shell: &TestExplorerShell, declaration: &HintedDeclaration) -> Vec<HintPart> {
    shell.context.read(|app| HintParts::of(app).map(|registered| (registered.parts_of)(declaration, app))).unwrap_or_default()
}

/// Opens a document whose caret is in `declaration`, and adds the command with which an editor closes the box.
///
/// # Panics
///
/// Panics when the command is registered already, which makes the test fail.
#[expect(clippy::expect_used, reason = "an editor that cannot be played must fail the test that needs it")]
fn play_editor(shell: &mut TestExplorerShell, declaration: HintedDeclaration) {
    let document = shell.open_document(SCORE_FILE);
    document.update(&mut shell.context, |shown, _| shown.hinted = Some(declaration));
    let close: CommandHandler = Rc::new(|_, app: &mut App| {
        let registered = HintParts::of(app).ok_or_else(|| "no parts".to_owned())?;
        (registered.box_closed)(app);
        Ok(())
    });
    shell.context.update(|app| CommandDispatcher::register(app, Command::new(CLOSE_HINT_BOX, "Close"), Some(close))).expect("the command is registered once");
}

/// Returns the field `field` of every row of the box, top to bottom.
fn rows(shell: &TestExplorerShell, field: &str) -> Vec<String> {
    shell.state(BOX).get("rows").and_then(Value::as_array).into_iter().flatten().map(|row| text_in(row, field)).collect()
}

/// Returns the names of the selected rows of the box.
fn selected(shell: &TestExplorerShell) -> Vec<String> {
    let state = shell.state(BOX);
    let all = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    all.iter().filter(|row| row.get("isSelected") == Some(&json!(true))).map(|row| text_in(row, "name")).collect()
}

/// Selects the row of the box named `name`.
fn select(shell: &TestExplorerShell, name: &str) -> CommandOutcome {
    let state = shell.state(BOX);
    let row = state.get("rows").and_then(Value::as_array).and_then(|all| all.iter().find(|row| text_in(row, "name") == name)).cloned().unwrap_or_default();
    shell.run("test-box.select", &[("row", &text_in(&row, "key"))])
}

/// Draws the open box in a window of its own.
///
/// # Panics
///
/// Panics when no box is open, which makes the test fail.
#[expect(clippy::expect_used, reason = "a box that is not there must fail the test that draws it")]
fn draw(shell: &mut TestExplorerShell) -> VisualTestContext {
    let (_, window) = shell.context.add_window_view(|opened, context| {
        let focus = context.focus_handle();
        let registered = HintParts::of(context).expect("the tests have parts");
        BoxWindow((registered.box_view)(&focus, opened, context).expect("a box is open"))
    });
    window.simulate_resize(size(px(900.0), px(600.0)));
    window.run_until_parked();
    window.clone()
}

/// Covers TESTEXP-080: nothing stands above a method before the tests are found; then the glyph of its test, or of the worst of its cases.
#[test]
fn parts_when_a_method_is_a_test_should_have_the_glyph_of_the_worst_case() {
    // Arrange
    let shell = TestExplorerShell::new().expect("the shell can be set up");
    let tests = sample_tests();
    let before = parts(&shell, &test_method("Counts"));
    shell.find(tests.clone());

    // Act
    let not_run = parts(&shell, &test_method("Counts"));
    shell.report(vec![report_of(&tests, "Counts(points: 1)", TestState::Passed, 10, None)]);
    let passed = parts(&shell, &test_method("Counts"));
    shell.report(vec![report_of(&tests, "Counts(points: 2)", TestState::Failed, 10, None)]);
    let failed = parts(&shell, &test_method("Counts"));
    let no_test = parts(&shell, &test_method("Helper"));

    // Assert
    assert_eq!((before.len(), no_test.len()), (0, 0));
    for (shown, (icon, label)) in [(&not_run, ("test-not-run", "Not Run")), (&passed, ("test-passed", "Passed")), (&failed, ("test-failed", "Failed"))] {
        let part = shown.first().expect("the method has a part");
        assert_eq!((shown.len(), part.place, part.icon, &part.text), (1, HintPartPlace::Before, icon, &None));
        assert!(part.tooltip.contains(label) && part.tooltip.contains("Alt+1"), "{}", part.tooltip);
    }
}

/// Covers TESTEXP-081: above a member stands how many of the tests that use it pass, each case counted, with the glyph of the worst; without such tests
/// nothing does.
#[test]
fn parts_when_tests_use_a_member_should_count_those_that_pass() {
    // Arrange
    let tests = sample_tests();
    let shell = TestExplorerShell::with_tests(tests.clone()).expect("the shell can be set up");
    shell.report(vec![
        report_of(&tests, "Counts(points: 1)", TestState::Passed, 10, None),
        report_of(&tests, "Counts(points: 2)", TestState::Skipped, 10, None),
        report_of(&tests, "Starts_at_zero", TestState::Failed, 10, None),
    ]);

    // Act
    let of_two = parts(&shell, &member_used_by(&[("ScoreTests", "Counts")]));
    let of_all = parts(&shell, &member_of_all());
    let of_none = parts(&shell, &member_used_by(&[("ScoreTests", "Helper")]));

    // Assert
    let seen = |shown: &[HintPart]| shown.iter().map(|part| (part.place, part.icon, part.text.clone().unwrap_or_default())).collect::<Vec<_>>();
    assert_eq!(seen(&of_two), [(HintPartPlace::After, "test-skipped", "1/2 passing".to_owned())]);
    assert_eq!(seen(&of_all), [(HintPartPlace::After, "test-failed", "1/5 passing".to_owned())]);
    assert!(of_two.iter().all(|part| part.tooltip.contains("Alt+5")) && of_none.is_empty(), "{of_two:?}, {of_none:?}");
}

/// Covers TESTEXP-082 and TESTEXP-084: the box lists the tests failed first, with what each says, and its first row is selected; a selection by command
/// moves, and what is no row is refused.
#[test]
fn show_tests_of_member_when_tests_use_it_should_open_a_sorted_box() {
    // Arrange
    let tests = sample_tests();
    let mut shell = TestExplorerShell::with_tests(tests.clone()).expect("the shell can be set up");
    shell.report(vec![
        report_of(&tests, "Counts(points: 1)", TestState::Passed, 10, None),
        report_of(&tests, "Counts(points: 2)", TestState::Skipped, 10, Some("later")),
        report_of(&tests, "Starts_at_zero", TestState::Failed, 2_000, Some("was 1")),
    ]);
    play_editor(&mut shell, member_of_all());

    // Act
    let before = shell.state(BOX);
    let outcome = shell.run(SHOW_TESTS, &[]);
    let (names, states, messages, first) = (rows(&shell, "name"), rows(&shell, "state"), rows(&shell, "message"), selected(&shell));
    let moved = (select(&shell, "Adds_the_price"), selected(&shell));
    let refused = shell.run("test-box.select", &[("row", "no key")]);

    // Assert
    assert_eq!((before, outcome), (Value::Null, CommandOutcome::Completed));
    assert_eq!(names, ["Starts_at_zero", "Counts(points: 2)", "Counts(points: 1)", "Adds_the_price", "Removes_an_item"]);
    assert_eq!(states, ["failed", "skipped", "passed", "notRun", "notRun"]);
    assert_eq!(messages, ["was 1", "later", "", "", ""]);
    assert_eq!(first, ["Starts_at_zero"]);
    assert_eq!(moved, (CommandOutcome::Completed, vec!["Adds_the_price".to_owned()]));
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
    let state = shell.state(BOX);
    assert_eq!((state.get("line"), state.get("isTest"), state.get("isRunning")), (Some(&json!(5)), Some(&json!(false)), Some(&json!(false))));
}

/// Covers TESTEXP-083: a command says why there is nothing to show, and nothing opens.
#[test]
fn show_commands_when_there_is_no_test_should_say_so() {
    for (command, declaration) in [(SHOW_TEST, test_method("Helper")), (SHOW_TESTS, member_used_by(&[]))] {
        // Arrange
        let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
        play_editor(&mut shell, declaration);

        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message, .. } if !message.is_empty()), "{command}: {outcome:?}");
        assert_eq!(shell.state(BOX), Value::Null, "{command}");
    }
}

/// Covers TESTEXP-082 and TESTEXP-083: the selected test is gone to, which closes the box.
#[test]
fn go_to_test_when_a_row_is_selected_should_open_its_source_and_close_the_box() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    play_editor(&mut shell, member_of_all());
    shell.run(SHOW_TESTS, &[]);
    select(&shell, "Starts_at_zero");

    // Act
    let outcome = shell.run("test-box.go-to-test", &[]);

    // Assert
    assert_eq!((outcome, shell.state(BOX)), (CommandOutcome::Completed, Value::Null));
    assert_eq!(shell.active_document(), Some((PathBuf::from(SCORE_TESTS), 39)));
}

/// Covers TESTEXP-083: the Test Explorer unfolds the groups around the test and selects it.
#[test]
fn show_in_test_explorer_when_the_groups_are_folded_should_unfold_and_select() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    shell.run("test.collapse-all", &[]);
    let hidden = shell.row("Starts_at_zero");
    play_editor(&mut shell, test_method("Starts_at_zero"));
    shell.run(SHOW_TEST, &[]);

    // Act
    let outcome = shell.run("test-box.show-in-test-explorer", &[]);

    // Assert
    assert_eq!((hidden, outcome, shell.state(BOX)), (Value::Null, CommandOutcome::Completed, Value::Null));
    assert_eq!(shell.selected(), ["Starts_at_zero"]);
}

/// Covers TESTEXP-082: Run starts the selected test and Run All every one; meanwhile the box stays as it was and starts nothing, and then shows the results.
#[test]
fn run_commands_of_the_box_when_they_run_should_keep_the_box_until_the_end() {
    for (command, chosen, last) in
        [("test-box.run", &["Counts(points: 1)"][..], "Counts(points: 2)"), ("test-box.run-all", &["Counts(points: 1)", "Counts(points: 2)"], "")]
    {
        // Arrange
        let (mut shell, tests) = shell_with_found_tests();
        play_editor(&mut shell, test_method("Counts"));
        let before = shell.is_enabled(command);
        shell.run(SHOW_TEST, &[]);
        let is_enabled = shell.is_enabled(command);

        // Act
        let outcome = shell.run(command, &[]);
        let meanwhile = (shell.is_enabled(command), shell.state(BOX).get("isRunning").cloned(), rows(&shell, "state"));
        let request = play_run(&shell, &tests, chosen, TestOutcome::Failed);
        let mut asked = run_request(&request).and_then(asked_identifiers);
        if let Some(identifiers) = &mut asked {
            identifiers.sort();
        }
        let is_shown =
            has_ended(&shell) && shell.wait_until(|waiting| rows(waiting, "state").iter().filter(|state| *state == "failed").count() == chosen.len());

        // Assert
        assert!(!before && is_enabled && matches!(outcome, CommandOutcome::Started { .. }), "{command}: {before}, {is_enabled}, {outcome:?}");
        assert_eq!(meanwhile, (false, Some(json!(true)), vec!["notRun".to_owned(); 2]), "{command}");
        assert_eq!(asked, Some(identifiers_of(&tests, chosen)), "{command}");
        assert!(is_shown, "{command}: {}", shell.state(BOX));
        assert!(last.is_empty() || rows(&shell, "name").last().is_some_and(|name| name == last), "{command}: {}", shell.state(BOX));
    }
}

/// Covers TESTEXP-082: a box whose tests are all gone closes.
#[test]
fn box_when_its_tests_are_gone_should_close() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    play_editor(&mut shell, test_method("Counts"));
    shell.run(SHOW_TEST, &[]);
    let is_open = shell.state(BOX) != Value::Null;

    // Act
    shell.find(sample_tests().into_iter().filter(|test| test.name == "Adds_the_price").collect());

    // Assert
    assert_eq!((is_open, shell.state(BOX)), (true, Value::Null));
}

/// Covers TESTEXP-084 and TESTEXP-111: an agent is told of no test outside its folders, not even by a number, and runs none without the permission.
#[test]
fn box_when_an_agent_asks_should_leave_out_what_it_may_not_read() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    play_editor(&mut shell, member_of_all());
    shell.run(SHOW_TESTS, &[]);

    // Act
    let (told, shown, run) = shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), BTreeSet::new(), |agent_app| {
            let parts = HintParts::of(agent_app).map_or_default(|registered| (registered.parts_of)(&member_of_all(), agent_app));
            let run = CommandDispatcher::run(CommandId::new("test-box.run-all"), &CommandArguments::default(), agent_app);
            (parts, StateRegistry::read(agent_app, BOX).unwrap_or_default(), run)
        })
    });

    // Assert
    assert_eq!(rows(&shell, "name").len(), 5, "a person sees them all");
    assert!(told.is_empty(), "{told:?}");
    assert!(!shown.to_string().contains("Starts_at_zero"), "{shown}");
    assert!(!matches!(run, CommandOutcome::Started { .. } | CommandOutcome::Completed), "{run:?}");
}

/// Covers TESTEXP-082: the box of one test shows its message and the links of one test, and grows with the message; that of several shows a table, whose
/// keys and clicks move the selection, and a double click goes to the test.
#[test]
fn box_view_when_drawn_should_show_one_test_or_a_table() {
    // Arrange
    let tests = sample_tests();
    let mut shell = TestExplorerShell::with_tests(tests.clone()).expect("the shell can be set up");
    shell.report(vec![report_of(&tests, "Starts_at_zero", TestState::Failed, 2_000, Some("was 1\nnot 0"))]);
    play_editor(&mut shell, test_method("Starts_at_zero"));
    shell.run(SHOW_TEST, &[]);

    // Act
    let mut one = draw(&mut shell);
    let of_one = ["test-box-message", "test-box-show", "test-box-run-all"].map(|part| one.debug_bounds(part).is_some());
    shell.run(CLOSE_HINT_BOX.as_str(), &[]);
    let document = shell.open_document(SCORE_FILE);
    document.update(&mut shell.context, |shown, _| shown.hinted = Some(member_of_all()));
    shell.run(SHOW_TESTS, &[]);
    let mut several = draw(&mut shell);
    let of_several = ["test-box-message", "test-box-show", "test-box-run-all"].map(|part| several.debug_bounds(part).is_some());
    let (first, second) = (bounds_of(&mut several, "test-box-row-0"), bounds_of(&mut several, "test-box-row-1"));
    click(&mut several, "test-box-row-1");
    let clicked = selected(&shell);
    let second_name = rows(&shell, "name").get(1).cloned();
    double_click(&mut several, "test-box-row-0");

    // Assert
    assert_eq!((of_one, of_several), ([true, true, false], [false, false, true]));
    assert!(first.bottom() <= second.top(), "{first:?}, {second:?}");
    assert_eq!(clicked.first(), second_name.as_ref());
    assert_eq!((shell.state(BOX), shell.active_document()), (Value::Null, Some((PathBuf::from(SCORE_TESTS), 39))));
}

/// Covers TESTEXP-082 and AGENTS.md rule 30: debugging tests is not built yet and says so.
#[test]
fn debug_commands_of_the_box_when_run_should_say_that_they_are_not_built() {
    for command in ["test-box.debug", "test-box.debug-all"] {
        // Arrange
        let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
        play_editor(&mut shell, test_method("Counts"));
        shell.run(SHOW_TEST, &[]);

        // Act
        let is_implemented = shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(command)));
        let outcome = shell.run(command, &[]);

        // Assert
        assert!(!is_implemented, "{command}");
        assert!(!matches!(outcome, CommandOutcome::Started { .. } | CommandOutcome::Completed), "{command}: {outcome:?}");
    }
}
