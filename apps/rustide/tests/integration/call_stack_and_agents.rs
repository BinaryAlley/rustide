//! Integration tests for the Call Stack in the whole workbench: with the documents of its frames, as an agent runs and reads it, and with its row in the Debug
//! menu (specs/debugger/running-and-stepping.md, DEBUGRUN-050 to DEBUGRUN-056 and DEBUGRUN-110 to DEBUGRUN-118; AGENTS.md rules 61 to 63).

use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome};
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::fixtures::FakeDebuggedProgram;
use rustide_user_interface::{READ_PROGRAM_OUTPUT, ToolWindowId, ToolWindowInUse};
use serde_json::{Value, json};

use crate::{
    debug_limits_shell::{AGENT, DebugLimitsShell, failure},
    mcp_shell::{McpShell, settings_with},
};

/// The state with the frames.
const FRAMES: &str = "debug.call-stack";

/// The command that makes a frame the current one.
const SET_CURRENT: &str = "debug.set-current-frame";

/// Returns the numbers of the frames in `state`.
fn numbers(state: &Value) -> Vec<u64> {
    let frames = state.get("frames").and_then(Value::as_array).into_iter().flatten();
    frames.filter_map(|frame| frame.get("frame").and_then(Value::as_u64)).collect()
}

/// Opens the workbench with a program that is paused with four frames: 1 in the solution's folder, 2 outside of it, 3 outside through a link in the solution's
/// folder, and 4 in the solution's folder. The methods outside are called `Walrus`.
///
/// # Errors
///
/// Returns what could not be set up or did not happen.
fn paused_shell() -> Result<(DebugLimitsShell, FakeDebuggedProgram), String> {
    let (shell, program) = DebugLimitsShell::paused_at("work/Pier.cs", 5, "breakpoint")?;
    shell.link_outside()?;
    let places = [
        ("Harbor.Nail()", "work/Pier.cs", 6),
        ("Walrus.Dive()", "elsewhere/Zebra.cs", 1),
        ("Walrus.Swim()", "work/link/Zebra.cs", 1),
        ("Harbor.Main()", "work/Quay.cs", 1),
    ];
    let frames = places.map(|(name, place, line)| {
        let source = json!({"name": "a name of the debugger", "path": shell.argument(place)});
        json!({"id": 10, "name": name, "line": line, "column": 1, "endLine": line, "endColumn": 6, "moduleId": "m", "source": source})
    });
    shell.fake_adapter.set_frames(frames.to_vec());
    program.pause("breakpoint");
    // Where the paths lead is found out on another thread.
    let has_come = |waiting: &DebugLimitsShell| numbers(&waiting.state(FRAMES)).len() == 4 && numbers(&waiting.state_for(AGENT, FRAMES)).len() == 2;
    if shell.wait_until(has_come) { Ok((shell, program)) } else { Err(shell.state_for(AGENT, FRAMES).to_string()) }
}

/// Covers DEBUGRUN-117 with AGENTS.md rule 63: no state tells an agent of a frame outside the solution's folder, also when a link leads there, and choosing it
/// is refused as that of a frame that is not there. The frames inside are told and can be chosen without a permission, and their source is shown.
#[test]
fn call_stack_when_an_agent_uses_it_should_keep_the_frames_outside_from_it() {
    // Arrange
    let (shell, _program) = paused_shell().expect("the program pauses");
    let before = shell.left_alone();

    // Act
    let telling = shell.states_telling_an_agent("walrus");
    let told = numbers(&shell.state_for(AGENT, FRAMES));
    let refused = ["2", "3", "9"].map(|number| shell.run_as_an_agent(&[], SET_CURRENT, &[("frame", number)]));
    let after = shell.left_alone();
    let allowed = shell.run_as_an_agent(&[], SET_CURRENT, &[("frame", "4")]);
    let is_shown = shell.wait_until(|waiting| waiting.active_file() == "Quay.cs");

    // Assert
    assert_eq!((telling, told), (Vec::<&str>::new(), vec![1, 4]));
    let [outside, linked, absent] = refused.each_ref().map(|outcome| failure(outcome).replace(['2', '3', '9'], "N"));
    assert!(!absent.is_empty() && outside == absent && linked == absent, "{refused:?}");
    assert_eq!(after, before);
    assert_eq!((allowed, is_shown), (CommandOutcome::Completed, true));
}

/// Covers DEBUGRUN-041, DEBUGRUN-052 and DEBUGRUN-112: a person can choose every frame, whose source comes to the front and takes the keyboard focus from the
/// Call Stack; what an agent reads then does not tell that the current frame is one that is left out.
#[test]
fn set_current_frame_when_a_person_chooses_one_outside_should_show_its_source() {
    // Arrange
    let (shell, _program) = paused_shell().expect("the program pauses");
    let in_use = |of: &DebugLimitsShell| of.context.read(ToolWindowInUse::current);
    shell.run_as_a_person("view.call-stack", &[]);
    let used_before = in_use(&shell);

    // Act
    let chosen = shell.run_as_a_person(SET_CURRENT, &[("frame", "2")]);
    let is_shown = shell.wait_until(|waiting| waiting.active_file() == "Zebra.cs");
    shell.settle();
    let used_after = in_use(&shell);
    let for_an_agent = shell.state_for(AGENT, FRAMES);

    // Assert
    assert_eq!((chosen, is_shown), (CommandOutcome::Completed, true));
    assert_eq!((used_before, used_after), (Some(ToolWindowId::new("call-stack")), None));
    assert!(!for_an_agent.to_string().contains(r#""isCurrent":true"#), "{for_an_agent}");
}

/// Covers DEBUGRUN-118 with AGENTS.md rule 63: with every row selected, also those outside the solution's folder, an agent copies nothing, with the permission
/// to read as without it, and no state tells it more than before. It copies the rows that it is told of once only these are selected.
#[test]
fn copy_when_frames_outside_are_selected_should_be_refused_to_an_agent() {
    // Arrange
    let (shell, _program) = paused_shell().expect("the program pauses");
    let clipboard = || shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    let may_read = [READ_PROGRAM_OUTPUT.name];
    let nothing_selected = shell.run_as_an_agent(&may_read, "call-stack.copy", &[]);

    // Act
    let all = shell.run_as_an_agent(&[], "call-stack.select-all", &[]);
    let without_permission = shell.run_as_an_agent(&[], "call-stack.copy", &[]);
    let with_permission = shell.run_as_an_agent(&may_read, "call-stack.copy", &[]);
    let (telling, untouched) = (shell.states_telling_an_agent("walrus"), clipboard());
    shell.run_as_an_agent(&[], "call-stack.select-row", &[("frame", "4")]);
    shell.run_as_an_agent(&[], "call-stack.select-row", &[("frame", "1"), ("selection", "toggle")]);
    let inside = shell.run_as_an_agent(&may_read, "call-stack.copy", &[]);

    // Assert
    assert_eq!((all, inside), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(!failure(&without_permission).is_empty() && !failure(&with_permission).is_empty(), "{without_permission:?} {with_permission:?}");
    assert_eq!((with_permission, telling, untouched), (nothing_selected, Vec::<&str>::new(), String::new()));
    let copied = clipboard();
    assert!(copied.lines().count() == 2 && copied.contains("Harbor.Nail()") && copied.contains("Harbor.Main()"), "{copied}");
}

/// Covers DEBUGRUN-115 and DEBUGRUN-116 with AGENTS.md rules 61 and 62: an attached agent without a permission shows the window, lists external code and reads
/// the state over MCP, and is told what is not implemented.
#[test]
fn run_command_when_an_agent_uses_the_call_stack_should_do_what_a_person_can() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");

    // Act
    let shown = shell.run_as(&agent, "view.call-stack", &[]);
    let switched = shell.run_as(&agent, "call-stack.show-external-code", &[]);
    let searched = shell.run_as(&agent, "call-stack.search", &[]);
    shell.settle();
    let read = shell.ask(&agent, AutomationRequest::ReadState { state: "call-stack.window".to_owned(), start: None, count: None });

    // Assert
    let is_completed = |outcome: &Option<RunOutcome>| matches!(outcome, Some(RunOutcome::Completed { .. }));
    assert!(is_completed(&shown) && is_completed(&switched), "{shown:?} {switched:?}");
    assert!(matches!(searched, Some(RunOutcome::NotImplemented { .. })), "{searched:?}");
    let Ok(AutomationResponse::State { value, .. }) = read else { panic!("the state is not read") };
    let fields = ["isShown", "showsExternalCode", "rows"].map(|field| value.get(field).cloned());
    assert_eq!(fields, [Some(json!(true)), Some(json!(true)), Some(json!([]))], "{value}");
}

/// Covers DEBUGRUN-003 and DEBUGRUN-014: a debugging session has the window open, and its row in the Debug menu works.
#[test]
fn call_stack_when_a_session_begins_should_be_open_and_have_a_row_that_works() {
    // Arrange
    let is_open = |shell: &DebugLimitsShell| {
        let windows = shell.state("shell.docking").get("toolWindows").and_then(Value::as_array).cloned().unwrap_or_default();
        windows.iter().any(|window| window.get("id") == Some(&json!("call-stack")) && window.get("isOpen") == Some(&json!(true)))
    };
    let without_a_session = DebugLimitsShell::new().expect("the workbench opens");

    // Act
    let (in_a_session, _program) = paused_shell().expect("the program pauses");
    let shown = in_a_session.run_as_a_person("view.call-stack", &[]);

    // Assert
    assert_eq!((is_open(&without_a_session), is_open(&in_a_session)), (false, true));
    assert_eq!(shown, CommandOutcome::Completed);
}
