//! Integration tests for Quick Watch without a window: its commands and its state (VARIABLES-040, VARIABLES-123, VARIABLES-124, VARIABLES-136).

use rustide_commands::CommandOutcome;
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_host_protocol::ExpressionSymbol;
use rustide_user_interface::{READ_PROGRAM_OUTPUT, RUN_PROGRAMS, SolutionState};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    value_shell::{CART, ValueShell},
    variables_shell::{LOCALS, VariablesShell, plain, text_in},
    watch_shell::{QUICK_WATCH, WATCH, WatchShell, count_of, evaluated, run_as_agent},
};

/// Opens the dialog.
pub(crate) const OPEN: &str = "debug.quick-watch";

/// Puts a text into its box.
pub(crate) const SET: &str = "quick-watch.set-expression";

/// Evaluates what is in the box.
pub(crate) const EVALUATE: &str = "quick-watch.evaluate";

/// Adds it to Watch 1.
pub(crate) const ADD: &str = "quick-watch.add-watch";

/// Closes the dialog.
pub(crate) const CLOSE: &str = "quick-watch.close";

/// Returns whether the dialog of `shell` is open.
pub(crate) fn is_open(shell: &VariablesShell) -> bool {
    shell.state(QUICK_WATCH).get("isOpen") == Some(&json!(true))
}

/// Returns what is in its box.
pub(crate) fn expression(shell: &VariablesShell) -> String {
    text_in(&shell.state(QUICK_WATCH), "expression")
}

/// Returns the expressions that were evaluated before, as the dialog lists them.
pub(crate) fn earlier(shell: &VariablesShell) -> Vec<String> {
    let listed = shell.state(QUICK_WATCH).get("earlierExpressions").and_then(Value::as_array).cloned().unwrap_or_default();
    listed.iter().filter_map(Value::as_str).map(str::to_owned).collect()
}

/// Returns the names and the values in the rows of its list.
pub(crate) fn quick_rows(shell: &VariablesShell) -> Vec<(String, String)> {
    shell.rows(QUICK_WATCH).iter().map(|row| (text_in(row, "name"), text_in(row, "value"))).collect()
}

/// Returns the row of its list at `index`, or null.
fn quick_row(shell: &VariablesShell, index: usize) -> Value {
    shell.rows(QUICK_WATCH).get(index).cloned().unwrap_or_default()
}

/// Runs `command` with `pairs` and waits until everything that it starts is evaluated.
pub(crate) fn run(watched: &WatchShell, command: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let outcome = watched.shell.run(command, pairs);
    watched.settle();
    outcome
}

/// Returns the row `(name, value)` with texts of its own.
pub(crate) fn row(name: &str, value: &str) -> (String, String) {
    (name.to_owned(), value.to_owned())
}

/// Lets `program` end its session and waits until that is known.
fn end(shell: &VariablesShell, program: &FakeDebuggedProgram) {
    program.report("terminated", json!({}));
    assert!(shell.wait_until(|waiting| waiting.state("debug.session") == Value::Null || waiting.rows(LOCALS).is_empty()));
}

/// Covers VARIABLES-040 and VARIABLES-123: the dialog starts with what is selected, or else with the expression that ends with the word at the caret, and with
/// nothing where there is none.
#[test]
fn quick_watch_when_it_opens_should_start_with_the_text_at_hand() {
    let place_of = |text: &str| CART.find(text).unwrap_or(CART.len());
    let (label, part, brace) = (place_of("Label"), place_of("sket.Label"), place_of("{\n    void"));
    for (case, anchor, head, expected) in [
        ("on a member", label + 2, label + 2, "basket.Label"),
        ("on the last member", place_of("Length"), place_of("Length"), "basket.Label.Length"),
        ("with a selection", part, part + "sket.La".len(), "sket.La"),
        ("where nothing is", brace, brace, ""),
    ] {
        // Arrange
        let paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
        paused.shell.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);

        // Act
        let outcome = paused.shell.run(OPEN, &[]);
        let has_opened = paused.shell.wait_until(is_open);

        // Assert
        assert_eq!((outcome, has_opened), (CommandOutcome::Completed, true), "{case}");
        assert_eq!(expression(&paused.shell), expected, "{case}");
        assert_eq!(paused.shell.rows(QUICK_WATCH).len(), usize::from(!expected.is_empty()), "{case}");
    }
}

/// Covers VARIABLES-123 and VARIABLES-136: what the dialog starts with is evaluated at once unless that can change the program. Then only a request runs it,
/// once for each.
#[test]
fn quick_watch_when_the_expression_has_effects_should_run_it_only_on_request() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    watched.knows_variable("total", &["4"]);
    watched.knows_call("Count()", &["1", "2"]);

    // Act
    run(&watched, OPEN, &[("expression", "total")]);
    let of_variable = quick_rows(&watched.shell);
    run(&watched, CLOSE, &[]);
    run(&watched, OPEN, &[("expression", "Count()")]);
    let (at_first, first_row) = (count_of(&program, "Count()"), quick_row(&watched.shell, 0));
    run(&watched, EVALUATE, &[]);
    let (once, first) = (count_of(&program, "Count()"), quick_rows(&watched.shell));
    run(&watched, EVALUATE, &[]);
    let (twice, second) = (count_of(&program, "Count()"), quick_rows(&watched.shell));

    // Assert
    assert_eq!(of_variable, [row("total", "4")]);
    assert_eq!((at_first, first_row.get("hasEffects")), (0, Some(&json!(true))));
    assert_ne!(text_in(&first_row, "value"), "", "the row says why there is no value");
    assert_eq!((once, first), (1, vec![row("Count()", "1")]));
    assert_eq!((twice, second), (2, vec![row("Count()", "2")]));
    assert!(is_open(&watched.shell));
}

/// Covers VARIABLES-136: a second request while the first one is evaluated is refused, and the button in the row is such a request too.
#[test]
fn evaluate_when_it_is_asked_for_twice_should_run_once() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    watched.knows_call("Count()", &["1", "2"]);
    run(&watched, OPEN, &[("expression", "Count()")]);

    // Act
    let outcomes = watched.shell.run_together(EVALUATE, &[], 2);
    watched.settle();
    let after_two = count_of(&program, "Count()");
    let id = text_in(&quick_row(&watched.shell, 0), "id");
    let by_button = run(&watched, "watch.evaluate", &[("row", &id), ("window", "quick-watch")]);

    // Assert
    assert!(matches!(outcomes.as_slice(), [CommandOutcome::Completed, CommandOutcome::Failed { message }] if message.contains("already")), "{outcomes:?}");
    assert_eq!(after_two, 1);
    assert_eq!((by_button, count_of(&program, "Count()")), (CommandOutcome::Completed, 2));
}

/// Covers VARIABLES-123 and VARIABLES-136: Add Watch adds what is in the box to Watch 1 and shows that. What has effects does not run for it, and the dialog
/// stays as it is.
#[test]
fn add_watch_when_the_expression_has_effects_should_not_run_it_again() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    watched.knows_variable("total", &["4"]);
    watched.knows_call("Count()", &["1", "2"]);
    watched.shell.run("watch.add", &[("expression", "total"), ("window", "watch-2")]);
    run(&watched, OPEN, &[("expression", "Count()")]);
    run(&watched, EVALUATE, &[]);

    // Act
    let outcome = run(&watched, ADD, &[]);
    let (ran, added) = (count_of(&program, "Count()"), watched.row("Count()"));
    let in_dialog = quick_row(&watched.shell, 0);
    let id = text_in(&in_dialog, "id");
    run(&watched, "variables.add-watch", &[("row", &id), ("window", "quick-watch")]);
    let ran_for_row = count_of(&program, "Count()");
    run(&watched, SET, &[("expression", "total")]);
    run(&watched, ADD, &[]);

    // Assert
    assert_eq!((outcome, ran, ran_for_row), (CommandOutcome::Completed, 1, 1));
    assert_eq!((added.get("hasEffects"), added.get("isError")), (Some(&json!(true)), Some(&json!(false))));
    assert_eq!((text_in(&in_dialog, "value").as_str(), in_dialog.get("isDimmed")), ("1", Some(&json!(false))));
    assert_eq!(watched.names(), ["Count()", "Count()", "total"]);
    assert_eq!(watched.value_of("total"), ("4".to_owned(), false));
    assert!(is_open(&watched.shell));
    assert_eq!(watched.shell.state(WATCH).get("isShown"), Some(&json!(true)));
}

/// Covers VARIABLES-123 and VARIABLES-136: the expressions evaluated before are listed the newest first, each once and at most 20, also after the dialog was
/// closed. Putting one into the box evaluates nothing. They go with the session.
#[test]
fn earlier_expressions_when_more_are_evaluated_should_be_the_newest_of_the_session() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    let names: Vec<String> = (0..22).map(|number| format!("value{number}")).collect();
    for name in &names {
        watched.knows_variable(name, &["1"]);
    }
    run(&watched, OPEN, &[("expression", "value0")]);

    // Act
    for name in &names {
        run(&watched, SET, &[("expression", name)]);
        run(&watched, EVALUATE, &[]);
    }
    run(&watched, SET, &[("expression", "value10")]);
    run(&watched, EVALUATE, &[]);
    let listed = earlier(&watched.shell);
    let asked = evaluated(&program).len();
    run(&watched, SET, &[("expression", "value5")]);
    let (asked_for_text, shown) = (evaluated(&program).len(), quick_rows(&watched.shell));
    run(&watched, CLOSE, &[]);
    run(&watched, OPEN, &[("expression", "value3")]);
    let after_opening = earlier(&watched.shell);
    end(&watched.shell, &program);

    // Assert
    assert_eq!(listed.len(), 20);
    assert_eq!(listed.iter().take(3).map(String::as_str).collect::<Vec<_>>(), ["value10", "value21", "value20"]);
    assert_eq!(listed.iter().filter(|name| *name == "value10").count(), 1);
    assert_eq!((asked_for_text, shown), (asked, vec![row("value10", "1")]));
    assert_eq!(after_opening.first().map(String::as_str), Some("value3"));
    assert_eq!((is_open(&watched.shell), earlier(&watched.shell)), (false, Vec::new()));
}

/// Covers VARIABLES-123 and VARIABLES-136: the dialog goes when the program runs on, also while something is evaluated or a value is typed, and cannot be
/// opened until the next pause.
#[test]
fn quick_watch_when_the_program_goes_on_should_close() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    watched.knows_settable("total", "int", &["4"]);
    watched.knows_call("Count()", &["1"]);
    run(&watched, OPEN, &[("expression", "total")]);
    let id = text_in(&quick_row(&watched.shell, 0), "id");
    run(&watched, "variables.edit-value", &[("row", &id), ("window", "quick-watch")]);
    let had_box = watched.shell.wait_until(|waiting| waiting.state(QUICK_WATCH).get("textBox").is_some_and(|open| !open.is_null()));

    // Act
    let ran_on = watched.run_on(&program);
    let while_running = (is_open(&watched.shell), watched.shell.run(OPEN, &[("expression", "total")]));
    watched.pause(&program).expect("the program pauses again");
    let after_pause = is_open(&watched.shell);
    run(&watched, OPEN, &[("expression", "Count()")]);
    watched.shell.run_together(EVALUATE, &[], 1);
    let ran_on_again = watched.run_on(&program);
    let closed_again = !is_open(&watched.shell);
    watched.pause(&program).expect("the program pauses once more");
    let reopened = run(&watched, OPEN, &[("expression", "total")]);

    // Assert
    assert!(had_box && ran_on && ran_on_again);
    assert!(!while_running.0 && while_running.1 != CommandOutcome::Completed, "{while_running:?}");
    assert!(!after_pause && closed_again);
    assert_eq!((reopened, quick_rows(&watched.shell)), (CommandOutcome::Completed, vec![row("total", "4")]));
}

/// Covers VARIABLES-123 and VARIABLES-136: the row of a value with members is opened and closed as in Watch, and another expression starts closed.
#[test]
fn toggle_row_when_the_value_has_members_should_open_them_in_the_dialog() {
    // Arrange
    let (watched, _program) = WatchShell::paused().expect("the program is paused");
    watched.knows("basket", (ExpressionSymbol::Variable, "Basket", false), &["{Basket}"]);
    watched.shell.fake_adapter.set_value_members("basket", 7);
    watched.shell.fake_adapter.set_variables(7, vec![plain("Count", "2", "int")]);
    watched.knows_variable("total", &["4"]);
    run(&watched, OPEN, &[("expression", "basket")]);
    let id = text_in(&quick_row(&watched.shell, 0), "id");
    let toggle = || run(&watched, "variables.toggle-row", &[("row", &id), ("window", "quick-watch")]);

    // Act
    let opened = (toggle(), quick_rows(&watched.shell));
    let closed = (toggle(), quick_rows(&watched.shell));
    toggle();
    run(&watched, SET, &[("expression", "total")]);
    run(&watched, EVALUATE, &[]);

    // Assert
    assert_eq!(opened, (CommandOutcome::Completed, vec![row("basket", "{Basket}"), row("Count", "2")]));
    assert_eq!(closed, (CommandOutcome::Completed, vec![row("basket", "{Basket}")]));
    assert_eq!(quick_rows(&watched.shell), [row("total", "4")]);
}

/// Covers VARIABLES-123, VARIABLES-133 and VARIABLES-136: a value is changed as in Watch.
#[test]
fn edit_value_when_the_dialog_is_open_should_set_the_value_as_in_watch() {
    // Arrange
    let (watched, _program) = WatchShell::paused().expect("the program is paused");
    watched.knows_settable("total", "int", &["4", "9"]);
    watched.takes("total", "9");
    run(&watched, OPEN, &[("expression", "total")]);
    let id = text_in(&quick_row(&watched.shell, 0), "id");

    // Act
    run(&watched, "variables.edit-value", &[("row", &id), ("text", "9"), ("window", "quick-watch")]);
    let text_box = watched.shell.state(QUICK_WATCH).get("textBox").cloned().unwrap_or_default();
    let applied = run(&watched, "watch.apply-edit", &[("window", "quick-watch")]);
    let changed = watched.shell.wait_until(|waiting| quick_rows(waiting) == [row("total", "9")]);
    let copied = run(&watched, "variables.copy-value", &[("window", "quick-watch")]);

    // Assert
    assert_eq!((text_in(&text_box, "text"), text_in(&text_box, "column")), ("9".to_owned(), "value".to_owned()));
    assert_eq!((applied, changed), (CommandOutcome::Completed, true), "{}", watched.shell.state(QUICK_WATCH));
    assert_eq!(quick_row(&watched.shell, 0).get("isChanged"), Some(&json!(true)));
    assert_eq!((copied, watched.shell.clipboard().as_str()), (CommandOutcome::Completed, "9"));
    assert_eq!(watched.shell.state(QUICK_WATCH).get("emptyRow"), None);
}

/// Covers VARIABLES-124 and VARIABLES-136: without the dialog its commands refuse, and so do those of the windows for its list. Once it has closed, the window
/// used before is the one used last again.
#[test]
fn commands_when_the_dialog_is_not_open_should_refuse() {
    // Arrange
    let (watched, _program) = WatchShell::paused().expect("the program is paused");
    watched.knows_variable("total", &["4"]);
    let refused = |command: &'static str, pairs: &[(&str, &str)]| watched.shell.refusal(command, pairs).contains("not open");

    // Act
    let own = [refused(SET, &[("expression", "total")]), refused(EVALUATE, &[]), refused(ADD, &[]), refused(CLOSE, &[])];
    let of_windows = ["variables.select-all", "variables.copy", "variables.collapse-parent"].map(|command| refused(command, &[("window", "quick-watch")]));
    let of_rows =
        ["variables.toggle-row", "variables.select-row", "watch.evaluate"].map(|command| refused(command, &[("row", "1"), ("window", "quick-watch")]));
    run(&watched, OPEN, &[("expression", "total")]);
    let again = watched.shell.refusal(OPEN, &[("expression", "other")]);
    run(&watched, "variables.select-all", &[("window", "quick-watch")]);
    let selected = quick_row(&watched.shell, 0).get("isSelected").cloned();
    run(&watched, CLOSE, &[]);
    run(&watched, "variables.select-all", &[]);
    let unknown = watched.shell.refusal(SET, &[]);

    // Assert
    assert_eq!((own, of_windows, of_rows), ([true; 4], [true; 3], [true; 3]));
    assert!(again.contains("open already"), "{again}");
    assert_eq!(selected, Some(json!(true)));
    assert_eq!(watched.shell.names_with("isSelected"), ["total"], "Locals was used last before the dialog");
    assert_ne!(unknown, "");
}

/// Covers VARIABLES-119 and VARIABLES-136: a text that cannot be an expression starts nothing, and the box keeps what is refused. A very long value is there as
/// a whole.
#[test]
fn expression_when_it_is_too_long_or_empty_should_be_refused() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    let (long, value) = ("x".repeat(4_097), "y".repeat(1_000_000));
    watched.knows_variable("total", &[&value]);

    // Act
    run(&watched, OPEN, &[("expression", &long)]);
    let (at_first, rows) = (expression(&watched.shell), watched.shell.rows(QUICK_WATCH).len());
    let of_empty = watched.shell.refusal(EVALUATE, &[]);
    let too_long = watched.shell.refusal(SET, &[("expression", &long)]);
    run(&watched, SET, &[("expression", " total ")]);
    run(&watched, EVALUATE, &[]);

    // Assert
    assert_eq!((at_first.as_str(), rows), ("", 0));
    assert!(of_empty.contains("empty") && too_long.contains("4,096"), "{of_empty} {too_long}");
    assert_eq!(evaluated(&program), ["total"]);
    assert_eq!(quick_rows(&watched.shell).first().map(|(_, shown)| shown.len()), Some(value.len()));
}

/// Covers VARIABLES-121 and VARIABLES-124: an agent needs the permissions of the table, and reads nothing at all of the dialog without the one for what the
/// program holds.
#[test]
fn commands_when_an_agent_lacks_a_permission_should_be_refused() {
    // Arrange
    let (watched, _program) = WatchShell::paused().expect("the program is paused");
    watched.knows_variable("total", &["4"]);
    let (reading, running) = (READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name);
    let is_refused_for = |outcome: &CommandOutcome, name: &str| matches!(outcome, CommandOutcome::Failed { message } if message.contains(name));

    // Act
    let to_run = [OPEN, SET, EVALUATE, ADD].map(|command| run_as_agent(&watched, &[reading], command, &[("expression", "total")]));
    let opened = run_as_agent(&watched, &[running], OPEN, &[("expression", "total")]);
    watched.settle();
    let to_close = run_as_agent(&watched, &[running], CLOSE, &[]);
    let done = [
        run_as_agent(&watched, &[running], SET, &[("expression", "total")]),
        run_as_agent(&watched, &[running], EVALUATE, &[]),
        run_as_agent(&watched, &[running], ADD, &[]),
        run_as_agent(&watched, &[reading], CLOSE, &[]),
    ];

    // Assert
    assert!(to_run.iter().all(|outcome| is_refused_for(outcome, running)), "{to_run:?}");
    assert!(is_refused_for(&to_close, reading), "{to_close:?}");
    assert_eq!(opened, CommandOutcome::Completed);
    assert!(done.iter().all(|outcome| *outcome == CommandOutcome::Completed), "{done:?}");
    assert!(!is_open(&watched.shell));
}

/// Covers VARIABLES-136: an agent leaves the dialog of a person as it is, and a person takes over the one of an agent by using it.
#[test]
fn commands_when_a_person_has_the_dialog_should_be_refused_to_an_agent() {
    // Arrange
    let (watched, program) = WatchShell::paused().expect("the program is paused");
    watched.knows_settable("total", "int", &["4"]);
    let both = [READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name];
    let all_refused = || {
        let id = text_in(&quick_row(&watched.shell, 0), "id");
        let of_row = [("row", id.as_str()), ("window", "quick-watch")];
        let outcomes = [
            run_as_agent(&watched, &both, OPEN, &[("expression", "other")]),
            run_as_agent(&watched, &both, SET, &[("expression", "other")]),
            run_as_agent(&watched, &both, EVALUATE, &[]),
            run_as_agent(&watched, &both, ADD, &[]),
            run_as_agent(&watched, &both, CLOSE, &[]),
            run_as_agent(&watched, &both, "watch.evaluate", &of_row),
            run_as_agent(&watched, &both, "variables.edit-value", &of_row),
        ];
        outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. }))
    };

    // Act
    run(&watched, OPEN, &[("expression", "total")]);
    let of_person = all_refused();
    let asked = count_of(&program, "total");
    run(&watched, CLOSE, &[]);
    run_as_agent(&watched, &both, OPEN, &[("expression", "total")]);
    watched.settle();
    let of_agent = run_as_agent(&watched, &both, SET, &[("expression", "total")]);
    run(&watched, EVALUATE, &[]);
    let taken_over = all_refused();

    // Assert
    assert!(of_person && taken_over);
    assert_eq!((asked, of_agent), (1, CommandOutcome::Completed));
    assert_eq!((is_open(&watched.shell), expression(&watched.shell).as_str(), watched.names().len()), (true, "total", 0));
}

/// Covers VARIABLES-136: the dialog closes when a solution is opened, whose watches never have its expression.
#[test]
fn quick_watch_when_a_solution_opens_should_close() {
    // Arrange
    let (watched, _program) = WatchShell::paused().expect("the program is paused");
    let files = SolutionOnDisk::new();
    watched.shell.context.update(|app| SolutionState::start(app, Some(files.key_folder())));
    watched.knows_variable("total", &["4"]);
    run(&watched, OPEN, &[("expression", "total")]);
    let was_open = is_open(&watched.shell);

    // Act
    watched.shell.open_solution(&files);

    // Assert
    assert!(was_open && !is_open(&watched.shell));
    assert_eq!((watched.names(), watched.shell.rows(QUICK_WATCH)), (Vec::new(), Vec::new()));
}
