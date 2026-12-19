//! Tests for when agents can reach the desktop app and when their dangerous commands run (specs/options/mcp-page.md): the port and what is published about it,
//! the agents that are connected, switching something on and off while they work, and several Rustides that share one settings file.

use std::{
    cell::Cell,
    fs,
    net::{Ipv4Addr, TcpStream},
    rc::Rc,
    thread,
    time::Duration,
};

use rustide_automation::{AgentAccessDescription, AutomationEndpoint, AutomationRequest, AutomationResponse, RunOutcome, TcpAutomationClient};
use rustide_commands::{Command, CommandId, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::mcp_shell::{Agent, DANGEROUS_ACTIONS, ENABLED, GENERAL, Hold, Home, McpShell, refused, refused_for, settings_with, text};

/// Returns whether `outcome` says that the command was done.
const fn is_completed(outcome: Option<&RunOutcome>) -> bool {
    matches!(outcome, Some(RunOutcome::Completed { .. }))
}

/// Starts two Rustides that share a settings file that holds `settings`, each with the test commands.
///
/// # Errors
///
/// Returns why one of them could not be started.
fn two_rustides(settings: &Value) -> Result<[McpShell; 2], String> {
    let home = Home::new(Some(settings.to_string().as_bytes()))?;
    let start = |name: &str| {
        let shell = McpShell::unread(home.clone(), name)?;
        shell.settle();
        shell.add_commands()?;
        Ok::<_, String>(shell)
    };
    Ok([start("first")?, start("second")?])
}

/// Opens a solution and a document beside it in `shell` as a person and changes the document, and lets `agent` close it, so that Rustide asks. Returns the
/// number of the question.
fn question_of_an_agent(shell: &McpShell, agent: &Agent) -> Option<String> {
    let path = shell.home.file("Notes.txt");
    fs::write(&path, "some text\n").ok()?;
    shell.open_solution().ok()?;
    let path = path.to_string_lossy().into_owned();
    shell.run("file.open-file", &[("path", &path)]);
    shell.settle();
    shell.run("editor.insert-text", &[("text", "changed ")]);
    match shell.run_as(agent, "window.close-document", &[("path", &path)]) {
        Some(RunOutcome::Asked { question, .. }) => Some(question.to_string()),
        _ => None,
    }
}

/// Covers MCPOPTIONS-011 and MCPOPTIONS-012: no port and nothing published until the user presses OK, then both without a restart, and nothing of it is left
/// when MCP is switched off again. Switched on a second time it works as before.
#[test]
fn start_desktop_when_mcp_is_switched_should_listen_only_while_it_is_on() {
    // Arrange
    let shell = McpShell::new(&Value::Null).expect("the app starts");
    let at_first = shell.endpoint_file.exists();
    shell.open_at(GENERAL);
    shell.choose(ENABLED, true);
    shell.settle();
    let ticked = shell.endpoint_file.exists();
    shell.run("options.accept", &[]);
    shell.settle();

    for round in 0..2 {
        // Act
        let endpoint = AutomationEndpoint::read(&shell.endpoint_file);
        let agent = shell.attach();
        shell.switch(ENABLED, false);
        let is_withdrawn = shell.wait_until(|waiting| !waiting.endpoint_file.exists());
        let answer = agent.as_ref().map(|connected| shell.ask(connected, AutomationRequest::ListStates));
        let published = endpoint.clone();
        let late_agent = shell.attach_to(move || published);
        let port = endpoint.as_ref().map_or(0, |known| known.port);
        let is_port_closed = shell.wait_until(|_| TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());

        // Assert
        assert_eq!((at_first, ticked), (false, false), "round {round}");
        assert!(endpoint.is_ok() && agent.is_ok(), "round {round}: an agent can attach while MCP is on");
        assert!(is_withdrawn, "round {round}: what was published stays");
        assert!(matches!(answer, Ok(Err(_))), "round {round}: the connection stays: {answer:?}");
        assert!(late_agent.is_err(), "round {round}: the port still answers who knows the token");
        assert!(is_port_closed, "round {round}: the port stays open");
        shell.switch(ENABLED, true);
        assert!(shell.wait_until(|waiting| waiting.endpoint_file.exists()), "round {round}: nothing is published again");
    }
    let attached = shell.attach();
    assert!(attached.is_ok(), "an agent can attach again");
}

/// Covers MCPOPTIONS-013, MCPOPTIONS-017 and MCPOPTIONS-056: the line on the page, the tooltip and the state follow the agents that are connected. Who does not
/// know the token is none.
#[test]
fn mcp_connections_when_agents_come_and_go_should_count_them_while_the_page_is_open() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    shell.open_at(GENERAL);
    let look = || {
        let line = shell.texts().into_iter().find(|line| line.ends_with("connected.")).unwrap_or_default();
        let tooltip = text(&shell.icon(), "tooltip").lines().nth(1).unwrap_or_default().to_owned();
        (shell.connection_count(), line, tooltip)
    };
    let mut seen = vec![look()];

    // Act
    let endpoint = AutomationEndpoint::read(&shell.endpoint_file).expect("an agent can attach");
    let stranger = shell.on_another_thread(move || TcpAutomationClient::connect(&AutomationEndpoint { token: "wrong".to_owned(), ..endpoint }));
    shell.settle();
    seen.push(look());
    let mut agents: Vec<Agent> = Vec::new();
    for _ in 0..3 {
        agents.push(shell.attach().expect("an agent can attach"));
        seen.push(look());
    }
    agents.truncate(1);
    let has_followed = shell.wait_until(|waiting| waiting.connection_count() == Some(1));
    seen.push(look());

    // Assert
    let lines = [
        (0, "No agent is connected."),
        (0, "No agent is connected."),
        (1, "1 agent is connected."),
        (2, "2 agents are connected."),
        (3, "3 agents are connected."),
        (1, "1 agent is connected."),
    ];
    assert_eq!(seen, lines.map(|(count, line)| (Some(count), line.to_owned(), line.to_owned())));
    assert!(has_followed && stranger.is_some());
}

/// Covers MCPOPTIONS-023, MCPOPTIONS-026, MCPOPTIONS-040, MCPOPTIONS-042 and MCPOPTIONS-043: the same agent is refused before OK and allowed after it, as often
/// as it wants and without a question, and what was refused does not run by itself.
#[test]
fn run_command_when_the_user_allows_it_should_run_for_agents_that_are_connected_already() {
    const TWO: &str = "This did not run. It needs the permissions Commit and Push, which are off for AI agents. Only the user can turn them on, in Tools > Options > MCP > Dangerous Actions.";
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    shell.add_commands().expect("the ids are new");
    let agent = shell.attach().expect("an agent can attach");
    let run = |id: &str| shell.run_as(&agent, id, &[]);

    // Act
    let before = [run("test.commit"), run("test.push"), run("test.commit-and-push")];
    let harmless = run("test.work");
    shell.switch("mcp.allow-commit", true);
    shell.settle();
    let by_itself = shell.ran.borrow().clone();
    let with_one = [run("test.push"), run("test.commit-and-push")];
    let allowed = [run("test.commit"), run("test.commit"), run("test.commit")];
    shell.switch("mcp.allow-push", true);
    let with_both = run("test.commit-and-push");
    shell.switch("mcp.allow-commit", false);
    let switched_off = [run("test.commit"), run("test.commit-and-push")];

    // Assert
    assert_eq!(before, [Some(refused_for("Commit")), Some(refused_for("Push")), Some(refused(TWO))]);
    assert!(is_completed(harmless.as_ref()), "{harmless:?}");
    assert_eq!(by_itself, ["test.work"], "nothing that was refused ran later");
    assert_eq!(with_one, [Some(refused_for("Push")), Some(refused_for("Push"))]);
    assert!(allowed.iter().all(|outcome| is_completed(outcome.as_ref())), "{allowed:?}");
    assert!(is_completed(with_both.as_ref()), "{with_both:?}");
    assert_eq!(switched_off, [Some(refused_for("Commit")), Some(refused_for("Commit"))]);
    assert_eq!(*shell.ran.borrow(), ["test.work", "test.commit", "test.commit", "test.commit", "test.commit-and-push"]);
    assert_eq!(shell.state("shell.question").get("id"), Some(&Value::Null), "nobody is asked");
}

/// Covers MCPOPTIONS-056 and ADR 0006, point 6: the list of commands and the states tell agents what is on now; what is only ticked is not on.
#[test]
fn list_commands_when_a_permission_is_on_should_say_so() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Push"])).expect("the app starts");
    shell.add_commands().expect("the ids are new");
    let agent = shell.attach().expect("an agent can attach");
    shell.open_at(DANGEROUS_ACTIONS);
    shell.choose("mcp.allow-commit", true);

    // Act
    let commands = shell.ask(&agent, AutomationRequest::ListCommands);
    let permissions = shell.ask(&agent, AutomationRequest::ReadState { state: "mcp.permissions".to_owned(), start: None, count: None });
    let connections = shell.ask(&agent, AutomationRequest::ReadState { state: "mcp.connections".to_owned(), start: None, count: None });

    // Assert
    let Ok(AutomationResponse::Commands { commands }) = commands else { panic!("unexpected response: {commands:?}") };
    let both = commands.into_iter().find(|command| command.id == "test.commit-and-push").map(|command| command.agent_access);
    let Some(AgentAccessDescription::NeedsPermissions { permissions: needs }) = both else { panic!("unexpected access: {both:?}") };
    assert_eq!(needs.iter().map(|need| (need.name.as_str(), need.is_on)).collect::<Vec<_>>(), [("Commit", false), ("Push", true)]);
    let Ok(AutomationResponse::State { value, .. }) = permissions else { panic!("unexpected response: {permissions:?}") };
    assert_eq!(value, shell.state("mcp.permissions"));
    assert_eq!(shell.permissions_on(), ["Push"]);
    assert!(matches!(&connections, Ok(AutomationResponse::State { value: connected, .. }) if connected.get("count") == Some(&json!(1))), "{connections:?}");
}

/// Covers MCPOPTIONS-044 and ADR 0004, point 7: what is switched off in one Rustide is refused in the others at the next command, and they show it soon after.
#[test]
fn run_command_when_another_rustide_switched_the_permission_off_should_refuse_it() {
    // Arrange
    let [first, second] = two_rustides(&settings_with(&["Commit", "Push"])).expect("both start");
    let agent = second.attach().expect("an agent can attach");
    let before = second.run_as(&agent, "test.push", &[]);

    // Act
    first.switch("mcp.allow-push", false);
    first.settle();
    let after = second.run_as(&agent, "test.push", &[]);
    let other = second.run_as(&agent, "test.commit", &[]);

    // Assert
    assert!(is_completed(before.as_ref()), "{before:?}");
    assert_eq!(after, Some(refused_for("Push")));
    assert!(is_completed(other.as_ref()), "what is still on goes on: {other:?}");
    assert_eq!(*second.ran.borrow(), ["test.push", "test.commit"]);
    assert!(second.wait_until(|waiting| waiting.permissions_on() == ["Commit"]), "{:?}", second.permissions_on());
}

/// Covers MCPOPTIONS-044 and the edge case of the file that is edited by hand: what is switched on elsewhere counts from the next start only.
#[test]
fn run_command_when_another_rustide_switched_the_permission_on_should_still_refuse_it() {
    // Arrange
    let [first, second] = two_rustides(&settings_with(&[])).expect("both start");
    let agent = second.attach().expect("an agent can attach");

    // Act
    first.switch("mcp.allow-push", true);
    first.settle();
    let after_the_other = second.run_as(&agent, "test.push", &[]);
    second.home.edit(&json!({ "mcp.allow-commit": true })).expect("the settings file can be written");
    second.settle();
    let after_the_edit = second.run_as(&agent, "test.commit", &[]);

    // Assert
    assert_eq!((after_the_other, after_the_edit), (Some(refused_for("Push")), Some(refused_for("Commit"))));
    assert_eq!((first.permissions_on(), second.permissions_on()), (vec!["Push".to_owned()], Vec::new()));
    let next_start = McpShell::unread(second.home, "third").expect("a third one starts");
    next_start.settle();
    assert_eq!(next_start.permissions_on(), ["Commit", "Push"]);
}

/// Covers MCPOPTIONS-044 and MCPOPTIONS-046 for the moment of a command: a file that does not say exactly that the permission is on, or that cannot be read,
/// allows nothing, whatever this Rustide remembers.
#[test]
fn run_command_when_the_file_does_not_allow_it_any_more_should_refuse_it() {
    let files: [(&str, Option<&[u8]>); 7] = [
        ("off", Some(b"{\"mcp.enabled\": true, \"mcp.allow-push\": false}")),
        ("a text", Some(b"{\"mcp.enabled\": true, \"mcp.allow-push\": \"true\"}")),
        ("not named", Some(b"{\"mcp.enabled\": true}")),
        ("not json", Some(b"{\"mcp.enabled\": true, \"mcp.allow-push\": tru")),
        ("empty", Some(b"")),
        ("gone", None),
        ("MCP is off", Some(b"{\"mcp.enabled\": false, \"mcp.allow-push\": true}")),
    ];
    for (case, file) in files {
        // Arrange
        let shell = McpShell::new(&settings_with(&["Push"])).expect("the app starts");
        shell.add_commands().expect("the ids are new");
        let agent = shell.attach().expect("an agent can attach");
        let before = shell.run_as(&agent, "test.push", &[]);

        // Act
        match file {
            Some(bytes) => fs::write(shell.home.settings_file(), bytes).expect("the file can be written"),
            None => fs::remove_file(shell.home.settings_file()).expect("the file can be removed"),
        }
        let after = shell.run_as(&agent, "test.push", &[]);

        // Assert
        assert!(is_completed(before.as_ref()), "{case}: {before:?}");
        assert_eq!(*shell.ran.borrow(), ["test.push"], "{case}: {after:?}");
        let is_disconnected = case != "off" && case != "a text" && case != "not named" && after.is_none();
        assert!(after == Some(refused_for("Push")) || is_disconnected, "{case}: {after:?}");
    }
}

/// Covers MCPOPTIONS-046: while the settings file cannot be read, an agent's command waits, and it runs when the file can be read again within a second.
#[test]
fn run_command_when_the_file_cannot_be_read_for_a_moment_should_wait_and_then_run() {
    for way in [Hold::Folder, Hold::HalfWritten] {
        // Arrange
        let shell = McpShell::new(&settings_with(&["Push"])).expect("the app starts");
        shell.add_commands().expect("the ids are new");
        let agent = shell.attach().expect("an agent can attach");
        let on_disk = shell.home.on_disk();
        shell.home.hold(way).expect("the file can be held");

        // Act
        let answer = shell.start_as(&agent, "test.push");
        shell.context.executor().advance_clock(Duration::from_millis(800));
        let while_held = (shell.ran.borrow().len(), answer.len(), shell.permissions_on(), shell.endpoint_file.exists());
        shell.home.release().expect("the file can be released");
        let outcome = shell.on_another_thread(move || answer.recv_blocking().ok().flatten()).flatten();

        // Assert
        assert_eq!(while_held, (0, 0, vec!["Push".to_owned()], true), "{way:?}: the command waits, and nothing is switched off yet");
        assert!(is_completed(outcome.as_ref()), "{way:?}: {outcome:?}");
        assert_eq!(*shell.ran.borrow(), ["test.push"], "{way:?}");
        shell.settle();
        assert_eq!((shell.permissions_on(), shell.icon().is_null()), (vec!["Push".to_owned()], false), "{way:?}: MCP stays on");
        assert_eq!(shell.home.on_disk(), on_disk, "{way:?}: the file is what it was");
    }
}

/// Covers MCPOPTIONS-046: when the settings file cannot be read for longer than a second, MCP goes off, nothing dangerous has started, and the user's file is
/// left alone. Being readable again switches nothing on.
#[test]
fn run_command_when_the_file_cannot_be_read_for_longer_should_switch_mcp_off_and_run_nothing() {
    for way in [Hold::Folder, Hold::HalfWritten] {
        // Arrange
        let shell = McpShell::new(&settings_with(&["Push"])).expect("the app starts");
        shell.add_commands().expect("the ids are new");
        let agent = shell.attach().expect("an agent can attach");
        let on_disk = shell.home.on_disk();
        shell.home.hold(way).expect("the file can be held");

        // Act
        let outcome = shell.run_as(&agent, "test.push", &[]);
        let has_ended = shell.wait_until(|waiting| !waiting.endpoint_file.exists() && waiting.icon().is_null());
        shell.home.release().expect("the file can be released");
        shell.settle();

        // Assert
        assert!(outcome.is_none() || outcome == Some(refused_for("Push")), "{way:?}: {outcome:?}");
        assert!(has_ended, "{way:?}: MCP is still on");
        assert_eq!(*shell.ran.borrow(), Vec::<&str>::new(), "{way:?}");
        assert_eq!((shell.permissions_on(), shell.icon(), shell.endpoint_file.exists()), (Vec::new(), Value::Null, false), "{way:?}: it stays off");
        assert_eq!(shell.home.on_disk(), on_disk, "{way:?}: the file is what it was");
    }
}

/// Covers MCPOPTIONS-044: what was switched off and on again in the file while Rustide runs stays off here, until Rustide is started again.
#[test]
fn run_command_when_a_permission_is_switched_off_and_on_in_the_file_should_still_refuse_it() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Commit", "Push"])).expect("the app starts");
    shell.add_commands().expect("the ids are new");
    let agent = shell.attach().expect("an agent can attach");

    // Act
    shell.home.edit(&json!({ "mcp.allow-push": false })).expect("the settings file can be written");
    let while_off = shell.run_as(&agent, "test.push", &[]);
    shell.home.edit(&json!({ "mcp.allow-push": true })).expect("the settings file can be written");
    let again = shell.run_as(&agent, "test.push", &[]);
    shell.settle();
    let other = shell.run_as(&agent, "test.commit", &[]);

    // Assert
    assert_eq!((while_off, again), (Some(refused_for("Push")), Some(refused_for("Push"))));
    assert!(is_completed(other.as_ref()), "{other:?}");
    assert_eq!(shell.permissions_on(), ["Commit"]);
    let next_start = McpShell::unread(shell.home, "next").expect("the next one starts");
    next_start.settle();
    assert_eq!(next_start.permissions_on(), ["Commit", "Push"]);
}

/// Covers MCPOPTIONS-044 for the main switch: the file cannot bring MCP back, but the user can, in this Rustide.
#[test]
fn start_desktop_when_mcp_is_switched_off_and_on_in_the_file_should_stay_off_until_the_user_switches_it_on() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Push"])).expect("the app starts");
    let is_off = |waiting: &McpShell| !waiting.endpoint_file.exists() && waiting.icon().is_null();

    // Act
    shell.home.edit(&json!({ ENABLED: false })).expect("the settings file can be written");
    let has_ended = shell.wait_until(is_off);
    shell.home.edit(&json!({ ENABLED: true })).expect("the settings file can be written");
    // There is nothing to wait for when nothing happens, so this gives what would happen some time.
    for _ in 0..20 {
        shell.settle();
        thread::park_timeout(Duration::from_millis(10));
    }
    let stays_off = is_off(&shell) && shell.permissions_on().is_empty();
    shell.switch(ENABLED, true);
    let is_back = shell.wait_until(|waiting| waiting.endpoint_file.exists());

    // Assert
    assert!(has_ended, "switching it off in the file counts here");
    assert!(stays_off, "published: {}, icon: {}, on: {:?}", shell.endpoint_file.exists(), shell.icon(), shell.permissions_on());
    assert!(is_back && shell.attach().is_ok(), "the user can switch it on here");
}

/// Covers MCPOPTIONS-046: a settings file that is deleted while Rustide runs has no value for anything, so MCP is off, also when no agent does anything.
#[test]
fn start_desktop_when_the_settings_file_is_deleted_should_switch_mcp_off() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Push"])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");
    let before = (shell.endpoint_file.exists(), shell.icon().is_null(), shell.permissions_on());

    // Act
    fs::remove_file(shell.home.settings_file()).expect("the file can be removed");
    let has_ended = shell.wait_until(|waiting| !waiting.endpoint_file.exists() && waiting.icon().is_null());
    let answer = shell.ask(&agent, AutomationRequest::ListStates);

    // Assert
    assert_eq!(before, (true, false, vec!["Push".to_owned()]));
    assert!(has_ended, "published: {}, icon: {}", shell.endpoint_file.exists(), shell.icon());
    assert!(answer.is_err() && shell.permissions_on().is_empty(), "{answer:?}, {:?}", shell.permissions_on());
    assert_eq!(shell.home.on_disk(), Value::Null, "nobody writes the old values back");
}

/// Covers MCPOPTIONS-012: every time MCP is switched on it has a new token, and with an old one nobody gets in, although the port is the right one.
#[test]
fn start_desktop_when_mcp_is_switched_on_again_should_refuse_the_old_token() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let first = AutomationEndpoint::read(&shell.endpoint_file).expect("the endpoint is published");
    shell.switch(ENABLED, false);
    let has_ended = shell.wait_until(|waiting| !waiting.endpoint_file.exists());

    // Act
    shell.switch(ENABLED, true);
    let is_back = shell.wait_until(|waiting| waiting.endpoint_file.exists());
    let second = AutomationEndpoint::read(&shell.endpoint_file).expect("the endpoint is published again");
    let with_the_old = AutomationEndpoint { port: second.port, token: first.token.clone() };
    let refused_agent = shell.attach_to(move || Ok(with_the_old));

    // Assert
    assert!(has_ended && is_back, "ended: {has_ended}, back: {is_back}");
    assert_ne!(first.token, second.token);
    assert!(refused_agent.is_err(), "the old token still lets agents in");
    assert!(shell.attach().is_ok(), "the new one does");
}

/// Covers MCPOPTIONS-012: two Rustides publish at the same place. The one that stops accepting agents takes back only what it has published itself.
#[test]
fn start_desktop_when_two_rustides_publish_should_take_back_only_its_own() {
    for does_the_first_stop in [true, false] {
        // Arrange
        let first = McpShell::new(&settings_with(&[])).expect("the first one starts");
        let of_the_first = AutomationEndpoint::read(&first.endpoint_file).expect("the first one publishes");
        let agent = first.attach().expect("an agent can attach");
        let home = Home::new(Some(settings_with(&[]).to_string().as_bytes())).expect("the folders can be created");
        let second = McpShell::unread(home, &first.endpoint_file.to_string_lossy()).expect("the second one starts");
        let is_replaced = second.wait_until(|waiting| AutomationEndpoint::read(&waiting.endpoint_file).is_ok_and(|published| published != of_the_first));
        let of_the_second = AutomationEndpoint::read(&second.endpoint_file);

        // Act
        let (stopping, port) = if does_the_first_stop { (&first, Ok(of_the_first.port)) } else { (&second, of_the_second.clone().map(|known| known.port)) };
        stopping.switch(ENABLED, false);
        let port = port.expect("both have published");
        let has_stopped = stopping.wait_until(|waiting| waiting.icon().is_null() && TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
        stopping.settle();

        // Assert
        let case = format!("the first one stops: {does_the_first_stop}");
        assert!(is_replaced && has_stopped, "{case}, replaced: {is_replaced}, stopped: {has_stopped}");
        if does_the_first_stop {
            assert_eq!(AutomationEndpoint::read(&second.endpoint_file), of_the_second, "{case}: the other's is untouched");
            assert!(second.attach().is_ok(), "{case}: agents still find the other one");
        } else {
            assert!(!second.endpoint_file.exists(), "{case}: its own is gone");
            assert!(first.ask(&agent, AutomationRequest::ListStates).is_ok(), "{case}: the other one goes on");
        }
    }
}

/// Covers MCPOPTIONS-044: a change made in this Rustide counts at once, also while the file still says something else.
#[test]
fn run_command_when_the_choice_is_not_written_yet_should_go_by_the_choice() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Commit"])).expect("the app starts");
    shell.add_commands().expect("the ids are new");
    let agent = shell.attach().expect("an agent can attach");

    // Act
    shell.switch("mcp.allow-push", true);
    shell.switch("mcp.allow-commit", false);
    let on_disk = shell.home.on_disk();
    let outcomes = ["test.push", "test.commit"].map(|id| shell.run_as(&agent, id, &[]));

    // Assert
    assert_eq!((on_disk.get("mcp.allow-push"), on_disk.get("mcp.allow-commit")), (Some(&json!(false)), Some(&json!(true))), "nothing is written yet");
    let [push, commit] = outcomes;
    assert!(is_completed(push.as_ref()), "{push:?}");
    assert_eq!(commit, Some(refused_for("Commit")));
    shell.settle();
    assert_eq!((shell.permissions_on(), shell.home.on_disk().get("mcp.allow-push")), (vec!["Push".to_owned()], Some(&json!(true))));
}

/// Covers MCPOPTIONS-012 and MCPOPTIONS-044: switching MCP off in one Rustide ends it in all of them, with their connections, ports, icons and permissions.
#[test]
fn start_desktop_when_another_rustide_switches_mcp_off_should_end_it_here_too() {
    // Arrange
    let [first, second] = two_rustides(&settings_with(&["Push"])).expect("both start");
    let agent = second.attach().expect("an agent can attach");
    let before = (second.endpoint_file.exists(), second.icon().is_null(), second.permissions_on());

    // Act
    first.switch(ENABLED, false);
    first.settle();
    let at_once = second.run_as(&agent, "test.push", &[]);
    let has_ended = second.wait_until(|waiting| !waiting.endpoint_file.exists() && waiting.icon().is_null());
    let harmless = second.run_as(&agent, "test.work", &[]);

    // Assert
    assert_eq!(before, (true, false, vec!["Push".to_owned()]));
    assert!(!is_completed(at_once.as_ref()), "{at_once:?}");
    assert!(has_ended, "published: {}, icon: {}", second.endpoint_file.exists(), second.icon());
    assert_eq!((harmless, second.ran.borrow().len()), (None, 0), "no agent is answered any more");
    assert_eq!((second.permissions_on(), second.connection_count()), (Vec::new(), Some(0)));
    let on_disk = second.home.on_disk();
    assert_eq!((on_disk.get(ENABLED), on_disk.get("mcp.allow-push")), (Some(&json!(false)), Some(&json!(false))), "this one does not write its own back");
}

/// Covers MCPOPTIONS-041: the agent's answer to a question that is still open is checked when it comes, not when the question was caused.
#[test]
fn answer_question_when_the_permission_was_switched_off_meanwhile_should_refuse_and_leave_it_open() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Discard Unsaved Work"])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");
    let question = question_of_an_agent(&shell, &agent).expect("closing a changed document asks");
    let before = shell.state("shell.question");

    // Act
    shell.home.edit(&json!({ "mcp.allow-discard-unsaved-work": false })).expect("the settings file can be written");
    let outcome = shell.run_as(&agent, "window.answer-question", &[("question", &question), ("answer", "dont-save")]);

    // Assert
    assert_eq!(outcome, Some(refused_for("Discard Unsaved Work")));
    let after = shell.state("shell.question");
    assert_eq!((before.get("id"), text(&after, "kind")), (after.get("id"), "documents.save-changes"), "the question is still open");
    assert_eq!(shell.state("shell.documents").pointer("/documents").and_then(Value::as_array).map(Vec::len), Some(1), "nothing was thrown away");
}

/// Covers MCPOPTIONS-026, MCPOPTIONS-040 and QUESTION-063: with the permission the agent answers the question itself.
#[test]
fn answer_question_when_the_permission_is_on_should_do_what_the_agent_answers() {
    // Arrange
    let shell = McpShell::new(&settings_with(&["Discard Unsaved Work"])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");
    let question = question_of_an_agent(&shell, &agent).expect("closing a changed document asks");

    // Act
    let outcome = shell.run_as(&agent, "window.answer-question", &[("question", &question), ("answer", "dont-save")]);

    // Assert
    assert!(is_completed(outcome.as_ref()), "{outcome:?}");
    assert_eq!(shell.state("shell.documents").pointer("/documents").and_then(Value::as_array).map(Vec::len), Some(0));
}

/// Covers the edge case of an agent that waits for an answer while MCP is switched off: its connection ends, so its question gets the way out (QUESTION-065).
#[test]
fn start_desktop_when_mcp_is_switched_off_while_an_agent_waits_should_take_its_question_back() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");
    let question = question_of_an_agent(&shell, &agent);

    // Act
    shell.home.edit(&json!({ ENABLED: false })).expect("the settings file can be written");
    let is_withdrawn = shell.wait_until(|waiting| waiting.state("shell.question").get("id") == Some(&Value::Null));

    // Assert
    assert!(question.is_some(), "closing a changed document asks");
    assert!(is_withdrawn, "{}", shell.state("shell.question"));
    assert_eq!(shell.state("shell.documents").pointer("/documents").and_then(Value::as_array).map(Vec::len), Some(1), "the document is still open");
}

/// Covers MCPOPTIONS-012 and MCPOPTIONS-041: what an agent has started goes on to its end after everything was switched off.
#[test]
fn start_desktop_when_mcp_is_switched_off_while_a_command_works_should_let_it_finish() {
    // Arrange
    let shell = McpShell::new(&settings_with(&[])).expect("the app starts");
    let agent = shell.attach().expect("an agent can attach");
    let (gate, opened) = async_channel::bounded::<()>(1);
    let has_finished = Rc::new(Cell::new(false));
    let finished = Rc::clone(&has_finished);
    let handler = Rc::new(move |_: &_, app: &mut gpui::App| {
        let (gate_opened, task_finished) = (opened.clone(), Rc::clone(&finished));
        app.spawn(async move |_| {
            let _opened = gate_opened.recv().await;
            task_finished.set(true);
        })
        .detach();
        Ok(())
    });
    let registered = shell.context.update(|app| CommandDispatcher::register(app, Command::new(CommandId::new("test.long"), "Long"), Some(handler)));

    // Act
    let started = shell.run_as(&agent, "test.long", &[]);
    shell.switch(ENABLED, false);
    let has_ended = shell.wait_until(|waiting| !waiting.endpoint_file.exists());
    let while_working = has_finished.get();
    drop(gate);
    shell.settle();

    // Assert
    assert_eq!(registered, Ok(()));
    assert!(is_completed(started.as_ref()) && has_ended, "{started:?}");
    assert_eq!((while_working, has_finished.get()), (false, true));
}

/// Covers MCPOPTIONS-020 and ADR 0006, point 2: what a person does is not affected by any of this.
#[test]
fn run_when_a_person_runs_a_dangerous_command_should_need_no_permission() {
    // Arrange
    let shell = McpShell::new(&Value::Null).expect("the app starts");
    shell.add_commands().expect("the ids are new");

    // Act
    let outcomes = ["test.commit", "test.push", "test.discard"].map(|id| shell.run(id, &[]));

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(*shell.ran.borrow(), ["test.commit", "test.push", "test.discard"]);
}
