//! Integration tests for Locals and Autos in the whole workbench: with the text of an open document, as an agent runs and reads them, and with their rows in
//! the Debug menu (specs/debugger/variables.md; AGENTS.md rules 61 to 63).

use std::fs;

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome};
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_user_interface::{READ_PROGRAM_OUTPUT, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::{
    debug_limits_shell::{AGENT, DebugLimitsShell, failure},
    mcp_shell::{McpShell, settings_with},
};

/// The state of the window Locals.
const LOCALS: &str = "debug.locals";

/// The state of the window Autos.
const AUTOS: &str = "debug.autos";

/// The state of the box with the value at the pointer.
const VALUE: &str = "debug.value-at-pointer";

/// Returns the variable `name` whose members are the set with the number `set`, as the protocol writes it. Its value holds a word that no other text has.
fn variable(name: &str, set: u32) -> Value {
    json!({"name": name, "value": "{Walrus}", "type": "Walrus", "evaluateName": name, "variablesReference": set})
}

/// Returns the names in the rows of `state`.
fn names(state: &Value) -> Vec<String> {
    let rows = state.get("rows").and_then(Value::as_array).into_iter().flatten();
    rows.filter_map(|row| row.get("name").and_then(Value::as_str)).map(str::to_owned).collect()
}

/// Opens the workbench with a program that is paused at the statement `Nail();` with variables that are called like the methods around it.
///
/// # Errors
///
/// Returns what could not be set up or did not happen.
fn paused_shell() -> Result<(DebugLimitsShell, FakeDebuggedProgram), String> {
    let (shell, program) = DebugLimitsShell::paused_at("work/Pier.cs", 5, "breakpoint")?;
    shell.fake_adapter.set_variables(1, vec![variable("$exception", 0), variable("Paint", 0), variable("Nail", 2), variable("Lift", 0)]);
    shell.fake_adapter.set_variables(2, vec![variable("Inside", 0)]);
    shell.lead_to("work/Pier.cs", 6);
    program.pause("breakpoint");
    let has_come = |waiting: &DebugLimitsShell| names(&waiting.state(LOCALS)).len() == 4 && names(&waiting.state(AUTOS)).len() == 3;
    if shell.wait_until(has_come) { Ok((shell, program)) } else { Err(format!("{} {}", shell.state(LOCALS), shell.state(AUTOS))) }
}

/// Covers VARIABLES-010, VARIABLES-011 and VARIABLES-064: Locals has all variables, and Autos the exception and those of the statement and of the one before
/// it.
#[test]
fn autos_when_the_file_of_the_statement_is_open_should_have_the_variables_of_two_statements() {
    // Arrange
    let (shell, program) = paused_shell().expect("the program pauses");

    // Act
    let (locals, autos) = (names(&shell.state(LOCALS)), names(&shell.state(AUTOS)));
    shell.lead_to("work/Pier.cs", 7);
    program.pause("step");
    let at_the_next = shell.wait_until(|waiting| names(&waiting.state(AUTOS)) == ["$exception", "Paint", "Nail"]);

    // Assert
    assert_eq!(locals, ["$exception", "Paint", "Nail", "Lift"]);
    assert_eq!(autos, ["$exception", "Nail", "Lift"]);
    assert!(at_the_next, "{}", shell.state(AUTOS));
}

/// Covers VARIABLES-069 and VARIABLES-070 with DEBUGRUN-082: without the permission to read, no state tells an agent anything of what the program holds, and no
/// command opens a row or copies; opening one needs the permission to run programs too.
#[test]
fn variables_when_an_agent_lacks_a_permission_should_be_withheld() {
    // Arrange
    let (shell, _program) = paused_shell().expect("the program pauses");
    let row = shell.state(LOCALS).pointer("/rows/2/id").and_then(Value::as_str).unwrap_or_default().to_owned();
    let arguments = [("row", row.as_str()), ("window", "locals")];
    let before = shell.state(LOCALS);

    // Act
    let telling = shell.states_telling_an_agent("walrus");
    let withheld = [LOCALS, AUTOS].map(|state| shell.state_for(AGENT, state));
    let refused = [
        shell.run_as_an_agent(&[], "variables.select-row", &arguments),
        shell.run_as_an_agent(&[], "variables.copy", &[]),
        shell.run_as_an_agent(&[READ_PROGRAM_OUTPUT.name], "variables.toggle-row", &arguments),
        shell.run_as_an_agent(&[RUN_PROGRAMS.name], "variables.toggle-row", &arguments),
    ];
    let after = shell.state(LOCALS);
    let allowed = shell.run_as_an_agent(&[READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name], "variables.toggle-row", &arguments);
    let is_open = shell.wait_until(|waiting| names(&waiting.state(LOCALS)).contains(&"Inside".to_owned()));

    // Assert
    assert_eq!(telling, Vec::<&str>::new());
    for state in withheld {
        assert!(state.get("withheld").is_some_and(Value::is_string), "{state}");
        assert_eq!((state.get("rows"), state.get("rowCount"), state.get("message"), state.get("contextMenu")), (None, None, None, None));
        assert!(state.get("columns").is_some_and(Value::is_array), "{state}");
    }
    for outcome in &refused {
        assert!(!failure(outcome).is_empty(), "{outcome:?}");
    }
    assert_eq!(after, before);
    assert_eq!((allowed, is_open), (CommandOutcome::Completed, true));
}

/// Covers VARIABLES-041, VARIABLES-101, VARIABLES-106 and VARIABLES-107 with AGENTS.md rule 62: an agent with both permissions has the value of a member at the
/// caret of real C# shown, and reads it; with one of them it is refused, and without the permission to read it learns nothing.
#[test]
fn show_value_when_an_agent_runs_it_should_show_the_value_at_the_caret() {
    // Arrange
    let (shell, program) = paused_shell().expect("the program pauses");
    let text = "class Crate\n{\n    int _total;\n    void Fill(int count)\n    {\n        count = count + _total;\n    }\n}\n";
    let path = shell.argument("work/Crate.cs");
    fs::write(&path, text).expect("the file can be written");
    shell.fake_adapter.set_variables(1, vec![variable("this", 2), variable("count", 0)]);
    shell.fake_adapter.set_variables(2, vec![variable("_total", 0)]);
    shell.lead_to("work/Crate.cs", 6);
    program.pause("step");
    assert!(shell.wait_until(|waiting| names(&waiting.state(LOCALS)) == ["this", "count"]), "{}", shell.state(LOCALS));
    shell.run_as_a_person("file.open-file", &[("path", &path)]);
    let caret = text.rfind("_total").unwrap_or_default().to_string();
    shell.run_as_a_person("editor.set-selection", &[("path", &path), ("anchor", &caret), ("head", &caret)]);
    let arguments = [("path", path.as_str())];

    // Act
    let refused = [&[][..], &[READ_PROGRAM_OUTPUT.name], &[RUN_PROGRAMS.name]].map(|on| shell.run_as_an_agent(on, "debug.show-value", &arguments));
    let before = shell.state(VALUE);
    let allowed = shell.run_as_an_agent(&[READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name], "debug.show-value", &arguments);
    let is_shown = shell.wait_until(|waiting| names(&waiting.state(VALUE)) == ["_total"]);

    // Assert
    for outcome in &refused {
        assert!(!failure(outcome).is_empty(), "{outcome:?}");
    }
    assert_eq!(before.get("isShown"), Some(&json!(false)));
    assert_eq!((allowed, is_shown), (CommandOutcome::Completed, true), "{}", shell.state(VALUE));
    let of_agent = shell.state_for(AGENT, VALUE);
    assert_eq!(of_agent.as_object().map(|fields| fields.keys().cloned().collect()), Some(vec!["withheld".to_owned()]), "{of_agent}");
    assert_eq!(shell.states_telling_an_agent("walrus"), Vec::<&str>::new());
}

/// Covers VARIABLES-069 and VARIABLES-070 with AGENTS.md rules 61 and 62: an attached agent shows the windows and reads their states over MCP.
#[test]
fn run_command_when_an_agent_uses_the_windows_should_do_what_a_person_can() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[READ_PROGRAM_OUTPUT.name])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");

    // Act
    let shown = shell.run_as(&agent, "view.locals", &[]);
    let switched = shell.run_as(&agent, "variables.toggle-hexadecimal", &[]);
    shell.settle();
    let read = shell.ask(&agent, AutomationRequest::ReadState { state: LOCALS.to_owned(), start: Some(0), count: Some(10) });

    // Assert
    let is_completed = |outcome: &Option<RunOutcome>| matches!(outcome, Some(RunOutcome::Completed { .. }));
    assert!(is_completed(&shown) && is_completed(&switched), "{shown:?} {switched:?}");
    let Ok(AutomationResponse::State { value, .. }) = read else { panic!("the state is not read") };
    let fields = ["isShown", "isHexadecimal", "rowCount"].map(|field| value.get(field).cloned());
    assert_eq!(fields, [Some(json!(true)), Some(json!(true)), Some(json!(0))], "{value}");
}

/// Covers DEBUGRUN-003 and DEBUGRUN-014: a debugging session has both windows open, and their rows in the Debug menu work.
#[test]
fn windows_when_a_session_begins_should_be_open_and_have_rows_that_work() {
    // Arrange
    let is_open = |shell: &DebugLimitsShell| {
        let windows = shell.state("shell.docking").get("toolWindows").and_then(Value::as_array).cloned().unwrap_or_default();
        ["locals", "autos"].map(|id| windows.iter().any(|window| window.get("id") == Some(&json!(id)) && window.get("isOpen") == Some(&json!(true))))
    };
    let without_a_session = DebugLimitsShell::new().expect("the workbench opens");

    // Act
    let (in_a_session, _program) = paused_shell().expect("the program pauses");

    // Assert
    assert_eq!((is_open(&without_a_session), is_open(&in_a_session)), ([false, false], [true, true]));
    for command in ["view.locals", "view.autos"] {
        assert!(!matches!(in_a_session.run_as_a_person(command, &[]), CommandOutcome::NotImplemented { .. }), "{command}");
    }
}
