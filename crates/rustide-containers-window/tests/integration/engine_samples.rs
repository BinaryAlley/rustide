//! What the fake client prints for a sample engine, and how the tests of the limits drive the window and read what Rustide made of the client's output
//! (specs/containers/containers-window.md, CONTAINERS-100 to CONTAINERS-119). Nothing here runs a real client.

use std::{collections::BTreeSet, iter};

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_containers_window::{EngineLimits, fixtures::FakeEngineAnswer};
use rustide_user_interface::{CommandDispatcher, StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::containers_shell::{ContainersShell, DETAILS_STATE, WINDOW_STATE};

/// The identifier of the sample container `web-shop`, which runs.
pub(crate) const WEB_SHOP_ID: &str = "0a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f9";

/// The identifier of the sample container `database`, which is stopped.
pub(crate) const DATABASE_ID: &str = "1111222233334444555566667777888899990000aaaabbbbccccddddeeeeffff";

/// The identifier of a container that the sample engine lists only when a test says so.
pub(crate) const OTHER_ID: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

/// The image that `web-shop` was made from, as the client names it.
pub(crate) const WEB_SHOP_IMAGE: &str = "sample/web-shop:1.0";

/// The image that `database` was made from.
pub(crate) const DATABASE_IMAGE: &str = "sample/database:2.4";

/// The identifier of [`WEB_SHOP_IMAGE`].
pub(crate) const WEB_SHOP_IMAGE_ID: &str = "sha256:9f8e7d6c5b4a39281706f5e4d3c2b1a09f8e7d6c5b4a39281706f5e4d3c2b1a0";

/// The identifier of [`DATABASE_IMAGE`].
pub(crate) const DATABASE_IMAGE_ID: &str = "sha256:00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// The command with which the client lists the containers.
pub(crate) const LIST_CONTAINERS: &str = "container ls";

/// The command with which the client lists the images.
pub(crate) const LIST_IMAGES: &str = "image ls";

/// The beginnings of the runs of the client that only read from the engine.
const READS: [&str; 6] = [LIST_CONTAINERS, LIST_IMAGES, "container inspect", "image inspect", "image history", "container logs"];

/// How many parts of a long state a test reads at most, so that a state which ignores where a part starts cannot keep a test reading for ever.
const MOST_PARTS: usize = 64;

/// The arguments that a test gives a command, each with its name and its value.
pub(crate) type Arguments = &'static [(&'static str, &'static str)];

/// A command with the arguments that a test gives it.
pub(crate) type Step = (&'static str, Arguments);

/// How an action on the engine ended.
#[derive(Debug)]
pub(crate) struct ActionEnd {
    /// Whether it failed.
    pub(crate) has_failed: bool,
    /// What the command, or the window's list of actions, says about it.
    pub(crate) message: String,
}

/// Returns the line of the client's listing for the container `name` with the identifier `id`, made from `image`, in the state `state`.
pub(crate) fn container_line(id: &str, name: &str, image: &str, state: &str) -> String {
    json!({ "ID": id, "Image": image, "Names": name, "State": state, "Status": "sample status", "Labels": "tier=sample" }).to_string()
}

/// Returns the line of the client's listing for the image `repository` with the tag `tag` and the identifier `id`.
pub(crate) fn image_line(id: &str, repository: &str, tag: &str) -> String {
    json!({ "ID": id, "Repository": repository, "Tag": tag, "Size": "87.7MB" }).to_string()
}

/// Returns `lines` as the client prints them: each on a line of its own.
pub(crate) fn listing(lines: &[String]) -> String {
    lines.iter().flat_map(|line| [line.as_str(), "\n"]).collect()
}

/// Returns what the client lists as the containers of the sample engine: `web-shop`, which runs, and `database`, which is stopped.
pub(crate) fn sample_containers() -> String {
    listing(&[container_line(WEB_SHOP_ID, "web-shop", WEB_SHOP_IMAGE, "running"), container_line(DATABASE_ID, "database", DATABASE_IMAGE, "exited")])
}

/// Returns what the client lists as the images of the sample engine.
pub(crate) fn sample_images() -> String {
    listing(&[image_line(WEB_SHOP_IMAGE_ID, "sample/web-shop", "1.0"), image_line(DATABASE_IMAGE_ID, "sample/database", "2.4")])
}

/// Returns what the client prints as the description of a container whose environment is `environment`, with one label, one port and one volume.
pub(crate) fn container_description(environment: &[&str]) -> String {
    json!([{
        "Id": WEB_SHOP_ID,
        "Name": "/web-shop",
        "Config": { "Env": environment, "Labels": { "tier": "web" }, "Cmd": ["serve"] },
        "NetworkSettings": { "Ports": { "80/tcp": [{ "HostIp": "0.0.0.0", "HostPort": "8080" }] } },
        "Mounts": [{ "Type": "volume", "Name": "shop-data", "Source": "/var/lib/sample/volumes/shop-data", "Destination": "/data", "Driver": "local", "RW": true }],
    }])
    .to_string()
}

/// Returns what the client prints as the description of an image whose environment is `environment`.
pub(crate) fn image_description(environment: &[&str]) -> String {
    json!([{ "Id": WEB_SHOP_IMAGE_ID, "RepoTags": [WEB_SHOP_IMAGE], "Config": { "Env": environment, "Labels": { "maintainer": "sample" }, "Cmd": ["serve"] } }])
        .to_string()
}

/// Returns what the client prints as the history of an image with two steps, the newest first.
pub(crate) fn image_history() -> String {
    listing(&[json!({ "CreatedBy": "CMD [\"serve\"]", "Size": "0B" }).to_string(), json!({ "CreatedBy": "COPY . /app", "Size": "87.7MB" }).to_string()])
}

/// Returns what the client prints as a log whose lines say `texts`, each with its time in front.
pub(crate) fn log_of(texts: &[&str]) -> String {
    let lines: Vec<String> = texts.iter().enumerate().map(|(index, text)| format!("2026-12-22T10:00:00.{index:09}Z {text}\n")).collect();
    lines.concat()
}

/// Sets up the shell with a fake client that prints the sample engine for every read and nothing for anything else, kept to `limits`.
#[expect(clippy::panic, reason = "a test whose shell cannot be set up must fail")]
#[track_caller]
pub(crate) fn sample_shell_with(limits: EngineLimits) -> ContainersShell {
    let shell = match ContainersShell::with_limits(limits) {
        Ok(shell) => shell,
        Err(error) => panic!("the shell could not be set up: {error}"),
    };
    print(&shell, LIST_CONTAINERS, sample_containers());
    print(&shell, LIST_IMAGES, sample_images());
    print(&shell, "container inspect", container_description(&["SHOP_MODE=sample"]));
    print(&shell, "image inspect", image_description(&["SHOP_MODE=sample"]));
    print(&shell, "image history", image_history());
    print(&shell, "container logs", log_of(&["the shop is open"]));
    assert!(shell.wait_until(|waiting| status(waiting, WINDOW_STATE) != "reading"), "a read that began with the shell did not end");
    shell
}

/// Sets up the shell as [`sample_shell_with`] does, with the limits of the spec.
#[track_caller]
pub(crate) fn sample_shell() -> ContainersShell {
    sample_shell_with(EngineLimits::default())
}

/// Makes the fake client print `output` and end well whenever it is run with `command`.
#[track_caller]
pub(crate) fn print(shell: &ContainersShell, command: &str, output: impl Into<Vec<u8>>) {
    give(shell, command, FakeEngineAnswer::printing(output));
}

/// Makes the fake client give `answer` whenever it is run with `command`.
#[expect(clippy::panic, reason = "a test whose fake client cannot be prepared must fail")]
#[track_caller]
pub(crate) fn give(shell: &ContainersShell, command: &str, answer: FakeEngineAnswer) {
    if let Err(error) = shell.engine.answer(command, answer) {
        panic!("the fake client takes no answer for {command}: {error}");
    }
}

/// Returns every run of the fake client so far, each as its arguments.
#[expect(clippy::panic, reason = "a test that cannot see what reached the client must fail")]
#[track_caller]
pub(crate) fn calls(shell: &ContainersShell) -> Vec<String> {
    match shell.engine.calls() {
        Ok(calls) => calls,
        Err(error) => panic!("the runs of the fake client could not be read: {error}"),
    }
}

/// Returns the runs of the fake client that began with `command`.
#[track_caller]
pub(crate) fn calls_of(shell: &ContainersShell, command: &str) -> Vec<String> {
    calls(shell).into_iter().filter(|call| call.starts_with(command)).collect()
}

/// Returns the runs of the fake client that did anything but read from the engine.
#[track_caller]
pub(crate) fn changing_calls(shell: &ContainersShell) -> Vec<String> {
    calls(shell).into_iter().filter(|call| !READS.iter().any(|read| call.starts_with(read))).collect()
}

/// Returns the text at `pointer` in `value`, or an empty text when there is none.
pub(crate) fn text(value: &Value, pointer: &str) -> String {
    value.pointer(pointer).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Returns every text in `value`, the names of its fields included.
pub(crate) fn texts(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) => vec![text.clone()],
        Value::Array(items) => items.iter().flat_map(texts).collect(),
        Value::Object(fields) => fields.iter().flat_map(|(name, field)| iter::once(name.clone()).chain(texts(field))).collect(),
        Value::Null | Value::Bool(_) | Value::Number(_) => Vec::new(),
    }
}

/// Returns whether any text in `value` holds `part`.
pub(crate) fn holds(value: &Value, part: &str) -> bool {
    texts(value).iter().any(|text| text.contains(part))
}

/// Returns whether `text` holds a character that CONTAINERS-113 removes from every text of the client: a control character other than a line break, or one
/// that turns the direction of text around.
pub(crate) fn is_unclean(text: &str) -> bool {
    text.chars().any(|character| (character.is_control() && character != '\n') || matches!(character, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

/// Returns what the state `id` says about its content: `read`, `reading`, `failed`, or what else the state says.
pub(crate) fn status(shell: &ContainersShell, id: &str) -> String {
    text(&shell.state(id), "/status")
}

/// Returns the sentence that the state `id` gives in place of its content, or an empty text.
pub(crate) fn message(shell: &ContainersShell, id: &str) -> String {
    text(&shell.state(id), "/message")
}

/// Returns whether the content of the state `id` was read or could not be read, so that nothing is being read for it.
pub(crate) fn has_ended(shell: &ContainersShell, id: &str) -> bool {
    matches!(status(shell, id).as_str(), "read" | "failed")
}

/// Returns how often the fake client was run for a list so far.
#[track_caller]
pub(crate) fn list_reads(shell: &ContainersShell) -> usize {
    calls_of(shell, LIST_CONTAINERS).len() + calls_of(shell, LIST_IMAGES).len()
}

/// Shows the Containers window as the user does, so that its list is being read when this returns, with what the fake client prints now. A shell in which
/// the window shows from the beginning has read already, before the test said what the client prints; there the list is read again.
#[track_caller]
pub(crate) fn begin_reading(shell: &ContainersShell) {
    let outcome = shell.run("view.containers", &[]);
    assert_eq!(outcome, CommandOutcome::Completed, "view.containers shows the window");
    if has_ended(shell, WINDOW_STATE) {
        let again = shell.run("containers.refresh", &[]);
        assert!(matches!(again, CommandOutcome::Completed | CommandOutcome::Started { .. }), "containers.refresh reads the list again: {again:?}");
    }
}

/// Shows the Containers window as the user does and waits until the fake client was run for its list and the list was read or could not be read.
#[track_caller]
pub(crate) fn show_window(shell: &ContainersShell) {
    let before = list_reads(shell);
    begin_reading(shell);
    let is_answered = |waiting: &ContainersShell| list_reads(waiting) > before && has_ended(waiting, WINDOW_STATE);
    assert!(shell.wait_until(is_answered), "the list was neither read nor failed: {}", shell.state(WINDOW_STATE));
}

/// Shows the window and its list of images as the user does and waits until that list was read or could not be read.
#[track_caller]
pub(crate) fn show_images(shell: &ContainersShell) {
    show_window(shell);
    select_images(shell);
}

/// Selects the list of images of the window, which shows already, as the user does, and waits until that list was read or could not be read.
#[track_caller]
pub(crate) fn select_images(shell: &ContainersShell) {
    let outcome = shell.run("containers.show-images", &[]);
    assert_eq!(outcome, CommandOutcome::Completed, "containers.show-images selects the list of images");
    let is_shown = |waiting: &ContainersShell| text(&waiting.state(WINDOW_STATE), "/listTab") == "images" && has_ended(waiting, WINDOW_STATE);
    assert!(shell.wait_until(is_shown), "the list of images was neither read nor failed: {}", shell.state(WINDOW_STATE));
}

/// Runs `command` with `arguments` as the user does, which has to select something or show a detail tab, and waits until the details were read or could
/// not be read.
#[track_caller]
pub(crate) fn show_details(shell: &ContainersShell, command: &str, arguments: &[(&str, &str)]) {
    let outcome = shell.run(command, arguments);
    assert_eq!(outcome, CommandOutcome::Completed, "{command} {arguments:?}");
    assert!(shell.wait_until(|waiting| has_ended(waiting, DETAILS_STATE)), "the details were neither read nor failed: {}", shell.state(DETAILS_STATE));
}

/// Reads the selected list again as the user does, and waits until the client was run for it and nothing is being read for the list any more. Whatever
/// Rustide started before shows in the runs of the client after this.
#[track_caller]
pub(crate) fn refresh(shell: &ContainersShell) {
    let before = list_reads(shell);
    let outcome = shell.run("containers.refresh", &[]);
    assert!(matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. }), "containers.refresh reads the list again: {outcome:?}");
    let is_read_again = |waiting: &ContainersShell| list_reads(waiting) > before && has_ended(waiting, WINDOW_STATE);
    assert!(shell.wait_until(is_read_again), "the list was not read again: {}", shell.state(WINDOW_STATE));
}

/// Returns every row of the long state `id`, read part by part, as an AI agent reads them for which exactly the permissions named `permissions` are on.
pub(crate) fn rows_with(shell: &ContainersShell, permissions: &[&'static str], id: &str) -> Vec<Value> {
    let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
    let mut rows = Vec::new();
    for _ in 0..MOST_PARTS {
        let part = StatePart::new(Some(rows.len()), Some(StatePart::MAXIMUM_COUNT));
        let names = names_on.clone();
        let state = shell.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names, |agent_app| StateRegistry::read_part(agent_app, id, part))
        });
        let read = state.as_ref().and_then(|value| value.get("rows")).and_then(Value::as_array).cloned().unwrap_or_default();
        if read.is_empty() {
            break;
        }
        rows.extend(read);
    }
    rows
}

/// Returns every row of the long state `id` as an AI agent reads them for which no permission is on.
pub(crate) fn rows(shell: &ContainersShell, id: &str) -> Vec<Value> {
    rows_with(shell, &[], id)
}

/// Returns the rows of the window's list that are of the kind `kind`: `group`, `container` or `image`.
pub(crate) fn rows_of_kind(shell: &ContainersShell, kind: &str) -> Vec<Value> {
    rows(shell, WINDOW_STATE).into_iter().filter(|row| text(row, "/kind") == kind).collect()
}

/// Returns the identifiers of the rows of the window's list that are selected.
pub(crate) fn selected_ids(shell: &ContainersShell) -> Vec<String> {
    let is_selected = |row: &Value| row.get("isSelected") == Some(&Value::Bool(true));
    rows(shell, WINDOW_STATE).iter().filter(|row| is_selected(row)).map(|row| text(row, "/id")).collect()
}

/// Returns the open question as the state `shell.question` shows it to an agent; its fields are null while none is open.
pub(crate) fn question(shell: &ContainersShell) -> Value {
    shell.state("shell.question")
}

/// Returns the number of the open question in digits, or an empty text when none is open.
fn question_number(shell: &ContainersShell) -> String {
    question(shell).get("id").and_then(Value::as_u64).map_or_else(String::new, |number| number.to_string())
}

/// Gives the open question the answer `answer`, as the user does.
pub(crate) fn answer(shell: &ContainersShell, answer: &str) -> CommandOutcome {
    shell.run("window.answer-question", &[("question", &question_number(shell)), ("answer", answer)])
}

/// Gives the open question the answer `answer`, as an AI agent does for which exactly the permissions named `permissions` are on.
pub(crate) fn answer_as_agent(shell: &ContainersShell, permissions: &[&'static str], answer: &str) -> CommandOutcome {
    shell.run_as_agent(permissions, "window.answer-question", &[("question", &question_number(shell)), ("answer", answer)])
}

/// Returns the actions that the window's state lists, the last twenty at most.
fn actions(shell: &ContainersShell) -> Vec<Value> {
    shell.state(WINDOW_STATE).get("operations").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the number of the action that was started last, if the window's state lists any.
fn newest_action(shell: &ContainersShell) -> Option<u64> {
    actions(shell).iter().filter_map(|action| action.get("number").and_then(Value::as_u64)).max()
}

/// Returns the action with the number `number` as the window's state lists it, once it runs no more.
fn ended_action(shell: &ContainersShell, number: u64) -> Option<Value> {
    let is_wanted = |action: &&Value| action.get("number").and_then(Value::as_u64) == Some(number) && text(action, "/state") != "running";
    actions(shell).iter().find(is_wanted).cloned()
}

/// Follows what a command that acts on the engine led to, to its end. A command that asks first gets the answer `remove` from the user. An action that the
/// answer started is the newest one of the window's state.
#[expect(clippy::panic, reason = "a command that neither acts nor fails must fail the test that runs it")]
#[track_caller]
pub(crate) fn finish(shell: &ContainersShell, outcome: CommandOutcome) -> ActionEnd {
    let known = newest_action(shell);
    let led_to = if matches!(outcome, CommandOutcome::Asked { .. }) { answer(shell, "remove") } else { outcome };
    let number = match led_to {
        CommandOutcome::Failed { message } => return ActionEnd { has_failed: true, message },
        CommandOutcome::Started { operation } => operation,
        CommandOutcome::Completed => {
            assert!(shell.wait_until(|waiting| newest_action(waiting) > known), "the answer started no action: {}", shell.state(WINDOW_STATE));
            newest_action(shell).unwrap_or_default()
        }
        other @ (CommandOutcome::Asked { .. } | CommandOutcome::NotImplemented { .. } | CommandOutcome::Unknown) => {
            panic!("the command neither started an action nor failed: {other:?}")
        }
    };
    assert!(shell.wait_until(|waiting| ended_action(waiting, number).is_some()), "the action {number} did not end: {}", shell.state(WINDOW_STATE));
    let action = ended_action(shell, number).unwrap_or_default();
    ActionEnd { has_failed: text(&action, "/state") == "failed", message: text(&action, "/message") }
}

/// Returns whether `outcome` is what an AI agent gets for a command that did not run because the permission named `permission` is off (MCPOPTIONS-043).
pub(crate) fn is_refusal(outcome: &CommandOutcome, permission: &str) -> bool {
    matches!(outcome, CommandOutcome::Failed { message } if message.contains("did not run") && message.contains(permission) && message.contains("Only the user can turn"))
}

/// Returns whether `outcome` is what an AI agent gets for a command that did not run because some permission is off.
pub(crate) fn is_any_refusal(outcome: &CommandOutcome) -> bool {
    is_refusal(outcome, "")
}
