//! Tests for what an agent has of the completion list that a person opens in the Immediate window (specs/debugger/immediate.md, IMMEDIATE-027, IMMEDIATE-030
//! and IMMEDIATE-036), written from the specification by a session that knows no implementation.

use rustide_commands::AgentAccess;
use rustide_host_protocol::{
    CompletionEntry, CompletionEntryKind, CompletionOutcome, CompletionRequest, CompletionResponse, EntryAccessibility, MessageFromHost, MessageToHost,
    Utf16Offset,
};
use rustide_user_interface::LanguageHost;
use rustide_workspace::fixtures::FakeHostProcess;

use crate::{
    debug_limits_shell::{INSIDE_TEXT, failure},
    immediate_limits_shell::{SHEET, run_as_a_person, sheet_shell, type_as_a_person},
    variables_limits_shell::VariablesLimitsShell,
};

/// The commands that ask for a list in the last line.
const COMMANDS: [&str; 2] = ["immediate.complete-word", "immediate.list-members"];

/// The one name in the list. Nothing else in the test has it.
const OFFERED: &str = "quokkaPond";

/// Returns the requests of the Immediate window for a list that `host` has got, once everything has arrived that was sent before.
///
/// # Errors
///
/// Returns that what was sent does not arrive.
fn requests_of_the_sheet(paused: &VariablesLimitsShell, host: &mut FakeHostProcess) -> Result<Vec<CompletionRequest>, String> {
    let client = paused.shell.context.read(|app| app.global::<LanguageHost>().0.clone());
    host.told_changes(&client).ok_or("what was sent to the language host does not arrive")?;
    let of_sheet = |message: &MessageToHost| if let MessageToHost::CompletionRequest(request) = message { Some(request.clone()) } else { None };
    Ok(host.received().iter().filter_map(of_sheet).filter(|request| request.input.is_some()).collect())
}

/// Returns the list with [`OFFERED`] for the last character of the input `1 + q` as the answer to `request`.
fn list_for(request: &CompletionRequest) -> MessageFromHost {
    let entry = CompletionEntry {
        id: 7,
        display_text: OFFERED.to_owned(),
        display_suffix: String::new(),
        secondary_text: String::new(),
        filter_text: OFFERED.to_owned(),
        sort_text: OFFERED.to_owned(),
        kind: CompletionEntryKind::LocalOrParameter,
        accessibility: EntryAccessibility::Public,
        is_from_unimported_namespace: false,
        is_preselected: false,
        insertion_text: Some(OFFERED.to_owned()),
    };
    let outcome =
        CompletionOutcome::Completed { start: Utf16Offset::new(4), end: Utf16Offset::new(5), entries: vec![entry], is_suggestion_mode_required: false };
    MessageFromHost::CompletionResponse(CompletionResponse { request_id: request.request_id, outcome })
}

/// Covers IMMEDIATE-036: both commands are for the user only. With every permission an agent is refused, in the same words whatever the line holds, and nothing
/// changes.
#[test]
fn complete_word_and_list_members_when_an_agent_runs_them_should_be_refused() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    let every_permission = paused.shell.every_permission();

    for id in COMMANDS {
        // Act
        let registered = paused.shell.registration(id);
        let refusals = ["", "quokka"].map(|text| {
            type_as_a_person(&paused.shell, text).expect("the person types");
            let before = paused.shell.state(SHEET);
            let outcome = paused.shell.run_as_an_agent(&every_permission, id, &[]);
            assert_eq!(paused.shell.state(SHEET), before, "{id} on {text:?}");
            failure(&outcome).to_owned()
        });

        // Assert
        assert!(matches!(&registered, Some((AgentAccess::UserOnly { .. }, names)) if names.is_empty()), "{id}: {registered:?}");
        assert!(!refusals[0].is_empty() && refusals[0] == refusals[1], "{id}: {refusals:?}");
    }
}

/// Covers IMMEDIATE-027, IMMEDIATE-030 and IMMEDIATE-036: what a person types is completed by the language host at the place of the pause. No state tells an
/// agent of the list, whatever its permissions are, and no command of the list lets it work there.
#[test]
fn list_when_a_person_has_it_open_should_be_out_of_reach_for_an_agent() {
    // Arrange
    let paused = sheet_shell().expect("the program pauses");
    let every_permission = paused.shell.every_permission();
    let mut window = paused.shell.open_window().expect("the main window opens");
    run_as_a_person(&paused.shell, "view.immediate", &[]).expect("the window opens");
    let mut host = paused.shell.language_host.next_start().expect("the document that the program is paused in starts the language host");
    host.send_ready().expect("the client reads the host's messages");
    paused.shell.settle();
    window.simulate_input("1 + ");
    paused.shell.settle();
    let before_typing = requests_of_the_sheet(&paused, &mut host).expect("the messages arrive").len();
    window.simulate_input("q");
    paused.shell.settle();
    let requests = requests_of_the_sheet(&paused, &mut host).expect("the messages arrive");
    let Some(request) = requests.get(before_typing) else { panic!("the window asks the language host for no list: {requests:?}") };
    host.send(&list_for(request)).expect("the client reads the host's messages");
    let is_open = paused.wait_until(|waiting| waiting.shell.state(SHEET).pointer("/completionList/items/0/text").is_some());
    let before = paused.shell.state(SHEET);

    // Act
    let mut told = Vec::new();
    let mut changed = Vec::new();
    for permissions in [&[][..], &every_permission] {
        let states = paused.states_for_an_agent(permissions);
        told.extend(states.into_iter().filter(|(id, state)| state.to_string().contains(OFFERED) || (*id == SHEET && state.get("completionList").is_some())));
        for id in ["completion.select-next", "completion.filter-methods", "completion.commit", "completion.commit-or-new-line", "completion.close"] {
            let outcome = paused.shell.run_as_an_agent(permissions, id, &[]);
            if failure(&outcome).contains(OFFERED) || paused.shell.state(SHEET) != before {
                changed.push(format!("{id}: {outcome:?}"));
            }
        }
    }

    // Assert
    let units_before = INSIDE_TEXT.split_once("Nail();").map_or(0, |(before_place, _)| before_place.encode_utf16().count());
    assert_eq!(usize::try_from(request.position.get()), Ok(units_before), "the place of the pause");
    assert_eq!(request.input.as_ref().map(|input| input.text.as_str()), Some("1 + q"));
    assert!(is_open, "the person has no list: {before}");
    assert_eq!((told, changed), (Vec::new(), Vec::new()));
}
