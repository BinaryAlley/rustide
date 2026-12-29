//! Integration tests for Add Watch in the context menu of the editor (VARIABLES-081, VARIABLES-134).

use rustide_commands::{CommandId, CommandOutcome, MenuItem};
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_editor_view::EDITOR_WATCH_ROWS;
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, menu_group_rows};
use serde_json::{Value, json};

use crate::{
    value_shell::{CART, ValueShell},
    variables_shell::{VariablesShell, plain, text_in},
    watch_shell::{SECOND_WATCH, WATCH, run_shell_as_agent},
};

/// The command.
const ADD: &str = "editor.add-watch";

/// Selects what is between `anchor` and `head`, counted in bytes, in the active document of `shell`.
fn select(shell: &VariablesShell, anchor: usize, head: usize) {
    let outcome = shell.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
    assert_eq!(outcome, CommandOutcome::Completed);
}

/// Returns where `text` begins in [`CART`].
fn place_of(text: &str) -> usize {
    CART.find(text).unwrap_or(CART.len())
}

/// Returns the names in Watch 1 and which of them are selected.
fn watched(shell: &VariablesShell) -> (Vec<String>, Vec<String>) {
    let rows = shell.rows(WATCH);
    let selected = rows.iter().filter(|row| row.get("isSelected") == Some(&json!(true))).map(|row| text_in(row, "name")).collect();
    (shell.names(WATCH), selected)
}

/// Lets `program` run on and waits until the session knows it.
fn run_on(shell: &VariablesShell, program: &FakeDebuggedProgram) {
    program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
    assert!(shell.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("running"))));
}

/// Covers VARIABLES-081 and VARIABLES-134: without a selection the expression that ends with the word at the caret is added, wherever in the word that is.
#[test]
fn add_watch_when_nothing_is_selected_should_add_the_expression_that_ends_with_the_word() {
    let label = place_of("Label");
    for (case, caret, expected) in [
        ("before the word", label, "basket.Label"),
        ("in the word", label + 2, "basket.Label"),
        ("behind the word", place_of(".Length"), "basket.Label"),
        ("at the end of the statement", place_of("Length") + "Length".len(), "basket.Label.Length"),
        ("on the first name", place_of("basket"), "basket"),
    ] {
        // Arrange
        let paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
        select(&paused.shell, caret, caret);

        // Act
        let outcome = paused.shell.run(ADD, &[]);
        paused.shell.wait_until(|waiting| !waiting.names(WATCH).is_empty());

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{case}");
        assert_eq!(watched(&paused.shell), (vec![expected.to_owned()], vec![expected.to_owned()]), "{case}");
    }
}

/// Covers VARIABLES-081, VARIABLES-110 and VARIABLES-134: the selected text is added as it is, as one watch of Watch 1, which comes into view, whichever Watch
/// was used last.
#[test]
fn add_watch_when_text_is_selected_should_add_it_as_it_is_to_watch_1() {
    // Arrange
    let paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
    let shell = &paused.shell;
    shell.run("watch.add", &[("expression", "other"), ("window", "watch-2")]);
    let was_shown = shell.state(WATCH).get("isShown").cloned();
    let start = place_of("sket.Label");

    // Act
    select(shell, start + "sket.La".len(), start);
    let of_part = shell.run(ADD, &[]);
    select(shell, place_of("count;"), place_of("basket") + "basket".len());
    let of_lines = shell.run(ADD, &[]);

    // Assert
    assert_eq!((of_part, of_lines), (CommandOutcome::Completed, CommandOutcome::Completed));
    let (names, selected) = watched(shell);
    assert_eq!(names.first().map(String::as_str), Some("sket.La"));
    let second = names.get(1).cloned().unwrap_or_default();
    assert!(second.starts_with("count;") && second.ends_with("basket") && names.len() == 2, "{names:?}");
    assert_eq!(selected, [second]);
    assert_eq!(shell.names(SECOND_WATCH), ["other"]);
    assert_eq!((was_shown, shell.state(WATCH).get("isShown")), (Some(json!(false)), Some(&json!(true))));
}

/// Covers VARIABLES-134: where there is no word nothing is added, and the reason is told.
#[test]
fn add_watch_when_there_is_no_word_should_say_so() {
    // Arrange
    let paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
    let brace = place_of("{\n    void");
    select(&paused.shell, brace, brace);

    // Act
    let reason = paused.shell.refusal(ADD, &[]);

    // Assert
    assert!(reason.contains("no expression"), "{reason}");
    assert_eq!(watched(&paused.shell).0, Vec::<String>::new());
}

/// Covers VARIABLES-081 and VARIABLES-134: the rows are there during a session only, Add Watch directly above Quick Watch, and while the program runs nothing
/// can be added.
#[test]
fn add_watch_when_the_program_runs_or_there_is_no_session_should_not_be_offered() {
    // Arrange
    let paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
    let shell = &paused.shell;
    let caret = place_of("Label");
    select(shell, caret, caret);
    let offered = || {
        shell.context.read(|app| {
            let rows = menu_group_rows(EDITOR_WATCH_ROWS, app).unwrap_or_default();
            (MenuItem::command_ids(&rows), CommandDispatcher::is_enabled(app, CommandId::new(ADD)))
        })
    };

    // Act
    let while_paused = offered();
    run_on(shell, &paused.program);
    let while_running = offered();
    let outcome = shell.run(ADD, &[]);
    paused.program.report("terminated", json!({}));
    let has_ended = shell.wait_until(|waiting| offered().0.is_empty() || waiting.state("debug.session") == Value::Null);

    // Assert
    let ids = vec![CommandId::new(ADD), CommandId::new("debug.quick-watch")];
    assert_eq!((while_paused, while_running), ((ids.clone(), true), (ids, false)));
    assert_ne!(outcome, CommandOutcome::Completed);
    assert!(has_ended && offered().0.is_empty(), "the rows go with the session");
    assert_eq!(watched(shell).0, Vec::<String>::new());
}

/// Covers VARIABLES-121 and VARIABLES-134: an agent needs the permission to run programs, and takes nothing from a file that is closed to it.
#[test]
fn add_watch_when_an_agent_may_not_do_it_should_be_refused() {
    // Arrange
    let paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
    let start = place_of("count;");
    select(&paused.shell, start, start + "count".len());

    // Act
    let without = run_shell_as_agent(&paused.shell, &[READ_PROGRAM_OUTPUT.name], ADD, &[]);
    let of_closed_file = run_shell_as_agent(&paused.shell, &[RUN_PROGRAMS.name], ADD, &[]);

    // Assert
    assert!(matches!(&without, CommandOutcome::Failed { message } if message.contains(RUN_PROGRAMS.name)), "{without:?}");
    assert!(matches!(&of_closed_file, CommandOutcome::Failed { message } if message.contains("agent")), "{of_closed_file:?}");
    assert_eq!(watched(&paused.shell).0, Vec::<String>::new());
}
