//! Integration tests for listing the kinds of projects without the dialog (specs/shell/new-project.md, NEWPROJ-091, NEWPROJ-092, NEWPROJ-097 and NEWPROJ-100).

use rustide_host_protocol::{ListProjectKindsOutcome, ListProjectKindsRequest, ListProjectKindsResponse, MessageFromHost, MessageToHost};
use rustide_user_interface::{SolutionService, StatePart, StateRegistry};
use rustide_workspace::fixtures::FakeHostProcess;
use serde_json::{Value, json};

use crate::{
    creation_shell::{CreationShell, KINDS, LIST_KINDS, kinds, listed},
    new_project_shell::{OUTSIDE, failure, succeeded},
};

/// What an agent reads in the place of a folder that it may not use.
const SOMEWHERE: &str = "a folder outside the folders AI agents may use";

/// Lets the listing in `creation` end with `outcome`, and waits until it has.
///
/// # Errors
///
/// Returns why no host was asked.
fn end_with(creation: &CreationShell, outcome: ListProjectKindsOutcome) -> Result<(), String> {
    let (mut host, request) = creation.listing_host()?;
    let response = ListProjectKindsResponse { request_id: request.request_id, outcome };
    drop(host.send(&MessageFromHost::ListProjectKindsResponse(response)));
    creation.settle();
    Ok(())
}

/// Covers NEWPROJ-057, NEWPROJ-081 and NEWPROJ-091: the folder that chooses the SDK is the one that was named, or that of the open solution.
#[test]
fn list_kinds_when_started_should_ask_a_host_for_the_folder() {
    for (named, expected) in [(None, "Shop"), (Some("New"), "Shop/New"), (Some("App/../New/."), "Shop/New")] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");
        let pairs: Vec<(&str, &str)> = named.map(|folder| ("folder", folder)).into_iter().collect();

        // Act
        creation.begin(false, LIST_KINDS, &pairs).expect("the listing starts");
        let (_host, request) = creation.listing_host().expect("the kinds are asked for");

        // Assert
        let ListProjectKindsRequest { folder, cache_folder, user_settings_folder, .. } = request;
        assert_eq!(folder, creation.path(expected), "case: {named:?}");
        assert_eq!((cache_folder, user_settings_folder), (creation.path("Cache"), Some(creation.path("Settings"))), "case: {named:?}");
        assert_eq!(creation.shell.state(KINDS)["result"], json!("running"), "case: {named:?}");
    }
}

/// Covers NEWPROJ-092 and LONGSTATE-010: before a listing the state says that there is none; after it the state has the kinds, in parts, without what is the
/// host's alone, and says that the options are there only for a kind that is asked for by name.
#[test]
fn kinds_when_a_listing_has_ended_should_tell_them_in_parts() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    let before = creation.shell.state(KINDS);
    creation.begin(false, LIST_KINDS, &[]).expect("the listing starts");

    // Act
    creation.tell_kinds().expect("the kinds are asked for");
    creation.settle();
    let state = creation.shell.state(KINDS);
    let part = StatePart::new(Some(1), Some(1));
    let second = creation.shell.context.read(|app| StateRegistry::read_part(app, KINDS, part)).unwrap_or_default();

    // Assert
    assert_eq!((&before["result"], &before["kindCount"], &before["sdkVersion"]), (&json!("none"), &json!(0), &Value::Null), "{before}");
    assert_eq!((&state["result"], &state["sdkVersion"], &state["leftOutKindCount"]), (&succeeded(), &json!("11.0.101"), &json!(2)), "{state}");
    assert_eq!((&state["folder"], &state["kindCount"], &state["firstKind"]), (&json!(creation.path("Shop")), &json!(3), &json!(0)));
    let frameworks = json!([{ "value": "net10.0", "name": ".NET 10.0" }, { "value": "net11.0", "name": ".NET 11.0" }]);
    let expected = json!({
        "kind": "console", "shortNames": ["console", "console-app"], "language": "C#", "name": "The kind console", "description": "What its author says.",
        "labels": ["Common"], "suggestedName": "ConsoleApp1", "frameworks": frameworks,
    });
    assert_eq!((&second["kinds"], &second["firstKind"], &second["kindCount"]), (&json!([expected]), &json!(1), &json!(3)));
}

/// Covers NEWPROJ-091 and NEWPROJ-092: a kind that is asked for by name comes with the options of its editions, in one language or in each.
#[test]
fn kinds_when_one_was_asked_for_should_tell_its_options() {
    for (language, count) in [("C#", 1), ("", 2), ("VB", 0)] {
        // Arrange
        let creation = CreationShell::new().expect("the shell can be set up");

        // Act
        creation.begin(false, LIST_KINDS, &[("kind", "Console"), ("language", language)]).expect("the listing starts");
        creation.tell_kinds().expect("the kinds are asked for");
        creation.settle();
        let state = creation.shell.state(KINDS);

        // Assert
        assert_eq!((&state["result"], &state["kindCount"]), (&succeeded(), &json!(count)), "case: {language:?}: {state}");
        if count > 0 {
            let option = &state["kinds"][0]["editions"][0]["options"][0];
            assert_eq!(
                (&option["name"], &option["displayName"], &option["type"]),
                (&json!("Warm"), &json!("Warm water"), &json!({ "kind": "yesNo" })),
                "{state}"
            );
        }
    }
}

/// Covers NEWPROJ-091: a second listing takes the place of the first, whose host is told to stop and whose late answer changes nothing.
#[test]
fn list_kinds_when_another_listing_goes_on_should_cancel_that_one() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.begin(false, LIST_KINDS, &[]).expect("the listing starts");
    let (mut first, request) = creation.listing_host().expect("the kinds are asked for");

    // Act
    creation.begin(false, LIST_KINDS, &[("folder", "New")]).expect("the second listing starts");
    let (mut second, second_request) = creation.listing_host().expect("the kinds are asked for");
    let is_stopped = creation.wait_until(|| is_given_up(&mut first));
    drop(first.send(&listed(request.request_id, Vec::new())));
    drop(second.send(&listed(second_request.request_id, kinds())));
    creation.settle();
    let state = creation.shell.state(KINDS);

    // Assert
    assert!(is_stopped, "the first host was told");
    assert_eq!((&state["number"], &state["folder"], &state["kindCount"]), (&json!(2), &json!(creation.path("Shop/New")), &json!(3)), "{state}");
}

/// Returns whether the application has cancelled the request of `host` or closed its input.
fn is_given_up(host: &mut FakeHostProcess) -> bool {
    host.is_closed() || host.received().iter().any(|message| matches!(message, MessageToHost::CancelRequestNotification(_)))
}

/// Covers NEWPROJ-046, NEWPROJ-092 and NEWPROJ-100: without an SDK, and when the SDK fails, a person reads everything. An agent reads which version is missing,
/// but neither a place outside of its folders nor the words of the SDK.
#[test]
fn kinds_when_the_listing_fails_should_tell_an_agent_no_place_outside() {
    // Arrange
    let secret = "C:/Users/Zanzibar/global.json";
    let no_sdk = ListProjectKindsOutcome::NoSdk { requested_version: Some("99.0.100".to_owned()), global_json_path: Some(secret.to_owned()) };
    let failed = ListProjectKindsOutcome::Failed { message: format!("{secret} cannot be read") };
    let mut problems = Vec::new();
    let brought_along = ListProjectKindsOutcome::SdkBroughtAlong { global_json_path: secret.to_owned() };
    for (outcome, told_to_all) in [(no_sdk, "99.0.100"), (brought_along, "only with an installed SDK"), (failed, "")] {
        for is_an_agents in [false, true] {
            let creation = CreationShell::new().expect("the shell can be set up");

            // Act
            creation.begin(is_an_agents, LIST_KINDS, &[]).expect("the listing starts");
            end_with(&creation, outcome.clone()).expect("the kinds are asked for");

            // Assert
            let state = if is_an_agents { creation.shell.state_for_an_agent(KINDS) } else { creation.shell.state(KINDS) };
            let text = format!("{state} {}", if is_an_agents { creation.shell.state_for_an_agent("shell.status-bar") } else { Value::Null });
            if state["result"] != json!("failed") || text.contains("Zanzibar") == is_an_agents || !text.contains(told_to_all) {
                problems.push(format!("an agent's: {is_an_agents}, {outcome:?}: {text}"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-097: an agent needs no permission to list, gets nothing of the user's own kinds, and neither reads the listing of a person nor changes it.
#[test]
fn list_kinds_when_an_agent_lists_should_leave_the_kinds_of_the_user_out() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.shell.switch_off(false);
    creation.begin(false, LIST_KINDS, &[]).expect("the listing starts");
    creation.tell_kinds().expect("the kinds are asked for");
    creation.settle();
    let of_the_person = creation.shell.state(KINDS);

    // Act
    let before = creation.shell.state_for_an_agent(KINDS);
    creation.begin(true, LIST_KINDS, &[]).expect("the listing starts without a permission");
    let (mut host, request) = creation.listing_host().expect("the kinds are asked for");
    let two = kinds().into_iter().skip(1).collect();
    drop(host.send(&listed(request.request_id, two)));
    creation.settle();

    // Assert
    assert_eq!((&before["result"], &before["kindCount"], &before["kinds"]), (&json!("none"), &json!(0), &json!([])), "{before}");
    assert_eq!(request.user_settings_folder, None, "the kinds that the user has installed are not the agent's");
    let of_the_agent = creation.shell.state_for_an_agent(KINDS);
    assert_eq!((&of_the_agent["result"], &of_the_agent["kindCount"]), (&succeeded(), &json!(2)), "{of_the_agent}");
    assert_eq!(creation.shell.state(KINDS), of_the_person);
}

/// Covers NEWPROJ-071 and NEWPROJ-097: an agent lists for a folder outside, by its name or behind a link. No host is started for it, and the sentence is the
/// same whether the folder is there.
#[test]
fn list_kinds_when_an_agent_names_a_folder_outside_should_ask_no_host() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.shell.files.link_folder("Shop/Linked", "Outside");
    let names = [creation.path("Outside/Shared"), creation.path("Outside/Gone"), "../Outside".to_owned(), "Linked".to_owned(), "Linked/Gone".to_owned()];
    let mut problems = Vec::new();

    for name in names {
        // Act
        let outcome = creation.run(true, LIST_KINDS, &[("folder", &name)]);
        let has_no_host = creation.starts_no_host();

        // Assert
        let state = creation.shell.state_for_an_agent(KINDS);
        let is_refused = failure(&outcome) == OUTSIDE || (state["result"] == json!("failed") && state["message"] == json!(OUTSIDE));
        if !is_refused || !has_no_host {
            problems.push(format!("case: {name}: {outcome:?}: {state}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-097: the folder of an agent's listing lies in the solution that was open then. Once another one is open, no agent reads its name.
#[test]
fn kinds_when_the_folder_is_no_longer_the_agents_should_not_name_it() {
    // Arrange
    let creation = CreationShell::new().expect("the shell can be set up");
    creation.begin(true, LIST_KINDS, &[]).expect("the listing starts");
    creation.tell_kinds().expect("the kinds are asked for");
    creation.settle();
    let before = creation.shell.state_for_an_agent(KINDS);

    // Act
    creation.shell.context.update(|app| creation.shell.solution.update(app, SolutionService::close));
    creation.settle();
    let after = creation.shell.state_for_an_agent(KINDS);

    // Assert
    assert_eq!((&before["folder"], &after["folder"]), (&json!(creation.path("Shop")), &json!(SOMEWHERE)));
    assert_eq!(after["kindCount"], json!(3), "the kinds are those of the SDK");
}

/// Covers NEWPROJ-091: without a solution a folder has to be named.
#[test]
fn list_kinds_when_no_solution_is_open_should_need_a_folder() {
    // Arrange
    let creation = CreationShell::with_nothing_open().expect("the shell can be set up");

    // Act
    let without_folder = creation.run(false, LIST_KINDS, &[]);
    let with_folder = creation.begin(false, LIST_KINDS, &[("folder", &creation.path("Shop"))]);

    // Assert
    assert!(failure(&without_folder).contains("folder"), "{without_folder:?}");
    assert_eq!(with_folder, Ok(()));
}
