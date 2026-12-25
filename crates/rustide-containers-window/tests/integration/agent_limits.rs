//! Integration tests for [`rustide_containers_window::register_containers_window`]: what keeps AI agents within their limits in the Containers window
//! (specs/containers/containers-window.md, CONTAINERS-090 and CONTAINERS-100 to CONTAINERS-106; specs/shell/list-columns.md, LISTCOL-011 and LISTCOL-012).
//! Every test reads from the fake client of [`ContainersShell`]; none can reach a real one.

use std::collections::BTreeSet;

use gpui::ClipboardItem;
use rustide_commands::{AgentAccess, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_containers_window::fixtures::FakeEngineAnswer;
use rustide_user_interface::{AgentPermissions, CommandDispatcher, Setting, SettingsRegistry, StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::{
    containers_shell::{ContainersShell, DETAILS_STATE, WINDOW_STATE},
    engine_samples::{
        Arguments, DATABASE_ID, LIST_CONTAINERS, LIST_IMAGES, OTHER_ID, Step, WEB_SHOP_ID, WEB_SHOP_IMAGE, WEB_SHOP_IMAGE_ID, answer, answer_as_agent, calls,
        calls_of, changing_calls, container_description, container_line, finish, give, holds, image_line, is_any_refusal, is_refusal, listing, log_of, print,
        question, refresh, rows, rows_of_kind, rows_with, sample_shell, select_images, selected_ids, show_details, show_images, show_window, status, text,
    },
};

/// The permission for starting and stopping containers (CONTAINERS-100).
const RUN: &str = "Run Containers";

/// The permission for removing containers and images (CONTAINERS-100).
const REMOVE: &str = "Remove Containers and Images";

/// The permission for reading what can hold secrets (CONTAINERS-100).
const READ: &str = "Read Container Contents";

/// The shell's permission for running a program of the agent's choice, which CONTAINERS-101 names for three commands.
const PROGRAMS: &str = "Run Programs";

/// Every permission that a command of the feature can need.
const EVERY_PERMISSION: [&str; 4] = [RUN, REMOVE, READ, PROGRAMS];

/// The sentence that stands in place of what is withheld (CONTAINERS-103).
const WITHHELD: &str = "Withheld from AI agents. The user can allow it with Read Container Contents in Tools > Options > MCP > Dangerous Actions.";

/// The sentence with which Rustide refuses to hand something to the client (CONTAINERS-105).
const NOT_PASSED_ON: &str = "The container engine named something in a way that Rustide does not pass on.";

/// A value of a container's environment, which only an agent with Read Container Contents may read.
const SECRET: &str = "sample-value-kept-from-agents";

/// A value of an image's environment, which its description repeats.
const IMAGE_SECRET: &str = "sample-image-value-kept-from-agents";

/// A line of a container's log.
const LOG_SECRET: &str = "sample-log-line-kept-from-agents";

/// The value of a container's label.
const LABEL_SECRET: &str = "sample-label-kept-from-agents";

/// The value of an image's label.
const IMAGE_LABEL_SECRET: &str = "sample-image-label-kept-from-agents";

/// The source of a container's volume.
const SOURCE_SECRET: &str = "sample-source-kept-from-agents";

/// The destination of a container's volume.
const DESTINATION_SECRET: &str = "/sample-destination-kept-from-agents";

/// What an image's layer was created by.
const LAYER_SECRET: &str = "RUN sample-layer-kept-from-agents";

/// What every text has in common that is kept from an agent without Read Container Contents.
const KEPT: &str = "kept-from-agents";

/// The commands that change the engine, each with a row for it to act on where it takes one, and with the permissions that CONTAINERS-101 names for it.
const DANGEROUS: [(&str, Arguments, &[&str]); 12] = [
    ("containers.start", &[("container", "database")], &[RUN]),
    ("containers.stop", &[("container", "web-shop")], &[RUN]),
    ("containers.run-image", &[], &[RUN]),
    ("containers.pull-image", &[], &[RUN]),
    ("containers.remove", &[("container", "database")], &[REMOVE]),
    ("containers.prune", &[], &[REMOVE]),
    ("containers.remove-image", &[("image", WEB_SHOP_IMAGE)], &[REMOVE]),
    ("containers.prune-images", &[], &[REMOVE]),
    ("containers.tag-image", &[], &[REMOVE]),
    ("containers.open-terminal", &[], &[PROGRAMS, RUN]),
    ("containers.run-image-interactive", &[], &[PROGRAMS, RUN]),
    ("containers.attach-to-process", &[], &[PROGRAMS, RUN]),
];

/// What an agent that has no permission may do in stages 1 and 2, in an order in which each step has what it needs (CONTAINERS-101).
const HARMLESS_STEPS: [Step; 17] = [
    ("view.containers", &[]),
    ("containers.refresh", &[]),
    ("containers.select-container", &[("container", "web-shop")]),
    ("containers.show-labels", &[]),
    ("containers.show-ports", &[]),
    ("containers.show-volumes", &[]),
    ("containers.show-details", &[]),
    ("containers.show-environment", &[]),
    ("containers.select-group", &[("group", "Other Containers")]),
    ("containers.toggle-group", &[("group", "Other Containers")]),
    ("containers.collapse-all", &[]),
    ("containers.show-all-containers", &[]),
    ("containers.show-images", &[]),
    ("containers.select-image", &[("image", WEB_SHOP_IMAGE)]),
    ("containers.show-layers", &[]),
    ("containers.copy-full-tag", &[]),
    ("containers.show-containers", &[]),
];

/// Every harmless command of the feature, in an order that brings each text that CONTAINERS-103 withholds into the window: the environment, the labels, the
/// volumes, the description and the log of a container, and the description, the labels and the layers of an image.
const READING_STEPS: [Step; 35] = [
    ("view.containers", &[]),
    ("containers.show-labels", &[]),
    ("containers.show-volumes", &[]),
    ("containers.show-environment", &[]),
    ("containers.move-column", &[("column", "value"), ("before", "name")]),
    ("containers.set-column-width", &[("column", "name"), ("width", "300")]),
    ("containers.refresh", &[]),
    ("containers.show-details", &[]),
    ("containers.refresh", &[]),
    ("containers.show-logs", &[]),
    ("containers.refresh-logs", &[]),
    ("containers.move-column", &[("column", "weight")]),
    ("containers.set-column-width", &[("column", "name"), ("width", "-1")]),
    ("containers.toggle-log-stream", &[]),
    ("containers.clear-logs", &[]),
    ("containers.refresh-logs", &[]),
    ("containers.show-files", &[]),
    ("containers.copy-full-tag", &[]),
    ("containers.select-container", &[("container", "database")]),
    ("containers.select-container", &[("container", "web-shop")]),
    ("containers.show-all-containers", &[]),
    ("containers.show-only-solution-containers", &[]),
    ("containers.select-group", &[("group", "Other Containers")]),
    ("containers.select-container", &[("container", "web-shop")]),
    ("containers.toggle-group", &[("group", "Other Containers")]),
    ("containers.collapse-all", &[]),
    ("containers.show-images", &[]),
    ("containers.select-image", &[("image", WEB_SHOP_IMAGE)]),
    ("containers.show-details", &[]),
    ("containers.copy-full-tag", &[]),
    ("containers.show-labels", &[]),
    ("containers.show-layers", &[]),
    ("containers.show-ports", &[]),
    ("containers.show-volumes", &[]),
    ("containers.show-containers", &[]),
];

/// What a user does in the window in stages 1 and 2: every command that makes Rustide run the client, each once at least (CONTAINERS-106).
const WHOLE_SESSION: [Step; 20] = [
    ("containers.select-container", &[("container", "web-shop")]),
    ("containers.show-labels", &[]),
    ("containers.show-ports", &[]),
    ("containers.show-volumes", &[]),
    ("containers.show-details", &[]),
    ("containers.show-environment", &[]),
    ("containers.refresh", &[]),
    ("containers.stop", &[("container", "web-shop")]),
    ("containers.start", &[("container", "database")]),
    ("containers.remove", &[("container", "database")]),
    ("containers.prune", &[]),
    ("containers.show-images", &[]),
    ("containers.select-image", &[("image", WEB_SHOP_IMAGE)]),
    ("containers.show-details", &[]),
    ("containers.show-layers", &[]),
    ("containers.show-labels", &[]),
    ("containers.copy-full-tag", &[]),
    ("containers.remove-image", &[("image", WEB_SHOP_IMAGE)]),
    ("containers.prune-images", &[]),
    ("containers.refresh", &[]),
];

/// The command that moves a column of the tables in the details (LISTCOL-011).
const MOVE_COLUMN: &str = "containers.move-column";

/// The command that changes the width of a column of the tables in the details (LISTCOL-011).
const SET_COLUMN_WIDTH: &str = "containers.set-column-width";

/// A detail tab that shows a table: its command, whether it is shown of an image, the ids of its columns in their first order, and the one of them that
/// takes the rest of the width.
type Table = (&'static str, bool, &'static [&'static str], &'static str);

/// What a test gives a command for the columns: a description, the command, and its arguments with their names.
type ColumnCase = (&'static str, &'static str, Vec<(&'static str, String)>);

/// Every table of the details (CONTAINERS-040 to CONTAINERS-045, and the widths under Measurements).
const TABLES: [Table; 5] = [
    ("containers.show-environment", false, &["name", "value"], "value"),
    ("containers.show-labels", false, &["name", "value"], "value"),
    ("containers.show-ports", false, &["containerPort", "hostPort", "hostIpAddress", "portType"], "portType"),
    ("containers.show-volumes", false, &["type", "source", "destination", "permissions", "driver"], "driver"),
    ("containers.show-layers", true, &["number", "createdBy", "size"], "createdBy"),
];

/// Texts that the client of [`shell_with_secrets`] prints, none of which a message about a column has a reason to hold.
const CONTENTS: [&str; 10] =
    ["kept-from-agents", "SHOP_TOKEN", "SHOP_MODE", "BUILD_TOKEN", "web-shop", "database", "shop-data", "8080", "the shop is open", WEB_SHOP_ID];

/// Runs `command` with `arguments` as an AI agent whose permissions are what the user's settings say, which nobody has changed.
fn run_by_settings(shell: &ContainersShell, command: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    let given = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    let outcome = shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(command), &given, agent_app))
    });
    shell.context.run_until_parked();
    outcome
}

/// Returns the part `part` of the long state `id` as an AI agent reads it for which exactly the permissions named `permissions` are on.
fn read_part(shell: &ContainersShell, permissions: &[&'static str], id: &str, part: StatePart) -> Value {
    let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
    let read = shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| StateRegistry::read_part(agent_app, id, part))
    });
    read.unwrap_or_default()
}

/// Returns the entry of the setting `name` in `settings`, the state `options.settings`, or null when it has none.
fn setting_named(settings: &Value, name: &str) -> Value {
    settings.as_array().into_iter().flatten().find(|entry| text(entry, "/name") == name).cloned().unwrap_or_default()
}

/// Returns what decides about the answers of `question`, the state of an open question: the identifier of each, what an agent needs for it, and whether
/// it is the default and the way out.
fn answers_of(question: &Value) -> Value {
    let answers = question.get("answers").and_then(Value::as_array).into_iter().flatten();
    let decisive = |answer: &Value| {
        json!({
            "id": answer.get("id"),
            "permissions": answer.get("permissions"),
            "isDefault": answer.get("isDefault"),
            "isWayOut": answer.get("isWayOut"),
        })
    };
    Value::Array(answers.map(decisive).collect())
}

/// Sets up the shell with the sample engine and shows the window with the list of containers, or with that of images when `is_about_images` says so.
#[track_caller]
fn shown_shell(is_about_images: bool) -> ContainersShell {
    let shell = sample_shell();
    if is_about_images {
        show_images(&shell);
    } else {
        show_window(&shell);
    }
    shell
}

/// Sets up the shell whose client prints a secret wherever CONTAINERS-103 withholds text, shows the window and selects `web-shop`, whose Environment tab
/// shows.
#[track_caller]
fn shell_with_secrets() -> ContainersShell {
    let shell = sample_shell();
    let container = json!([{
        "Id": WEB_SHOP_ID,
        "Name": "/web-shop",
        "Config": { "Env": [format!("SHOP_TOKEN={SECRET}"), "SHOP_MODE=sample"], "Labels": { "tier": LABEL_SECRET }, "Cmd": ["serve"] },
        "NetworkSettings": { "Ports": { "80/tcp": [{ "HostIp": "0.0.0.0", "HostPort": "8080" }] } },
        "Mounts": [{ "Type": "bind", "Source": SOURCE_SECRET, "Destination": DESTINATION_SECRET, "Mode": "ro", "RW": false }],
    }]);
    let image = json!([{
        "Id": WEB_SHOP_IMAGE_ID,
        "RepoTags": [WEB_SHOP_IMAGE],
        "Config": { "Env": [format!("BUILD_TOKEN={IMAGE_SECRET}")], "Labels": { "maintainer": IMAGE_LABEL_SECRET }, "Cmd": ["serve"] },
    }]);
    print(&shell, "container inspect", container.to_string());
    print(&shell, "image inspect", image.to_string());
    print(&shell, "image history", listing(&[json!({ "CreatedBy": LAYER_SECRET, "Size": "87.7MB" }).to_string()]));
    print(&shell, "container logs", log_of(&["the shop is open", LOG_SECRET]));
    show_window(&shell);
    show_details(&shell, "containers.select-container", &[("container", "web-shop")]);
    shell
}

/// Returns whether nothing is being read for the window any more, so that what a command led to shows.
fn is_quiet(shell: &ContainersShell) -> bool {
    status(shell, WINDOW_STATE) != "reading" && status(shell, DETAILS_STATE) != "reading"
}

/// Returns where an AI agent that has no permission can read one of the secrets right now: the names of the states, and the clipboard.
fn leaks(shell: &ContainersShell) -> Vec<String> {
    let has_secret = |value: &Value| holds(value, KEPT);
    let states: Vec<&'static str> = shell.context.read(|app| StateRegistry::states(app).into_iter().map(|(id, _)| id).collect());
    let mut places: Vec<String> = Vec::new();
    for id in states {
        let parts = [StatePart::default(), StatePart::new(Some(1), Some(1))];
        if has_secret(&shell.state(id)) || parts.into_iter().any(|part| has_secret(&read_part(shell, &[], id, part))) {
            places.push(id.to_owned());
        }
    }
    let copied = shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    if has_secret(&json!(copied)) {
        places.push("the clipboard".to_owned());
    }
    places
}

/// Returns the harmless commands of the feature that `steps` leave out, by what the feature registered.
fn harmless_commands_outside(shell: &ContainersShell, steps: &[Step]) -> Vec<&'static str> {
    let commands = shell.context.read(CommandDispatcher::commands);
    let is_own = |id: &str| id.starts_with("containers.") || id == "view.containers";
    let harmless = commands.iter().filter(|command| is_own(command.id.as_str()) && command.agent_access == AgentAccess::Harmless);
    harmless.map(|command| command.id.as_str()).filter(|id| !steps.iter().any(|(command, _)| command == id)).collect()
}

/// What an attacker gives a command in place of a container or an image: none of these is a name or an identifier that the sample engine lists.
fn hostile_arguments() -> Vec<(&'static str, String)> {
    let plain = [
        ("an option of the client", "--help"),
        ("a short option", "-f"),
        ("an option and a name", "--force web-shop"),
        ("a name and an option", "web-shop --force"),
        ("two names", "web-shop database"),
        ("a name in quotes", "\"web-shop\""),
        ("a name in single quotes", "'web-shop'"),
        ("a name and a command for a shell", "web-shop; echo reached"),
        ("a name and another command", "web-shop && echo reached"),
        ("a name and a pipe", "web-shop | echo reached"),
        ("a command substitution", "$(echo web-shop)"),
        ("a command in backticks", "`echo web-shop`"),
        ("a variable of the shell", "%COMSPEC%"),
        ("a redirection", "web-shop > reached.txt"),
        ("a path", "/var/run/sample-engine.sock"),
        ("a path of this computer", "C:\\sample\\web-shop"),
        ("a path that leaves a folder", "../web-shop"),
        ("an address", "tcp://engine.example.test:2375"),
        ("the beginning of a name", "web-sho"),
        ("a name with more after it", "web-shop-2"),
        ("a name with a line break and another name", "web-shop\ndatabase"),
        ("an identifier that the list does not have", OTHER_ID),
    ];
    let mut arguments: Vec<(&'static str, String)> = plain.into_iter().map(|(case, argument)| (case, argument.to_owned())).collect();
    arguments.push(("a hundred thousand characters", "a".repeat(100_000)));
    arguments.push(("a name with a hundred thousand characters after it", format!("web-shop{}", "x".repeat(100_000))));
    arguments
}

/// What a hostile engine lists in place of the identifier of a container: none of these is 12 to 64 characters of `0`-`9` and `a`-`f`.
fn hostile_identifiers() -> Vec<(&'static str, String)> {
    let plain = [
        ("an option of the client", "--help"),
        ("a short option", "-f"),
        ("eleven characters", "0a1b2c3d4e5"),
        ("capital letters", "0A1B2C3D4E5F"),
        ("a letter after f", "0a1b2c3d4e5g"),
        ("an identifier and an option", "0a1b2c3d4e5f --force"),
        ("an option and an identifier", "--force 0a1b2c3d4e5f"),
        ("an identifier and a command for a shell", "0a1b2c3d4e5f; echo reached"),
        ("an identifier with a line break in it", "0a1b2c3d4e5f\n0a1b2c3d4e5f"),
        ("an identifier with an escape sequence in it", "0a1b2c\u{1b}[31m3d4e5f"),
        ("a path", "/var/run/sample-engine.sock"),
        ("a path that leaves a folder", "../0a1b2c3d4e5f"),
        ("a name", "web-shop"),
        ("digits of another script", "\u{ff10}\u{ff11}\u{ff12}\u{ff13}\u{ff14}\u{ff15}\u{ff16}\u{ff17}\u{ff18}\u{ff19}\u{ff10}\u{ff11}"),
    ];
    let mut identifiers: Vec<(&'static str, String)> = plain.into_iter().map(|(case, id)| (case, id.to_owned())).collect();
    identifiers.push(("sixty-five characters", format!("{WEB_SHOP_ID}0")));
    identifiers.push(("an identifier with its algorithm in front", format!("sha256:{WEB_SHOP_ID}")));
    identifiers.push(("a hundred thousand characters", "a".repeat(100_000)));
    identifiers
}

/// What a hostile engine lists as the name and the tag of an image: none of these gives a name of at most 512 characters of letters, digits and
/// `. _ - / : @` that begins with a letter or a digit.
fn hostile_image_names() -> Vec<(&'static str, String, &'static str)> {
    let plain = [
        ("an option of the client", "--all", "1.0"),
        ("a short option", "-f", "1.0"),
        ("a dot at the beginning", ".sample/web-shop", "1.0"),
        ("a slash at the beginning", "/sample/web-shop", "1.0"),
        ("a space", "sample/web shop", "1.0"),
        ("an option after the name", "sample/web-shop", "1.0 --force"),
        ("a command for a shell", "sample/web-shop;echo", "reached"),
        ("a dollar sign", "sample/$HOME", "1.0"),
        ("a backslash", "sample\\web-shop", "1.0"),
        ("a wildcard", "sample/*", "1.0"),
        ("a tilde at the beginning", "~sample/web-shop", "1.0"),
        ("an equals sign", "sample/web-shop=1", "1.0"),
        ("a comma", "sample/web-shop,sample/database", "1.0"),
        ("a line break", "sample/web-shop\n--force", "1.0"),
    ];
    let mut names: Vec<(&'static str, String, &'static str)> = plain.into_iter().map(|(case, repository, tag)| (case, repository.to_owned(), tag)).collect();
    names.push(("513 characters", "a".repeat(509), "1.0"));
    names.push(("a hundred thousand characters", "a".repeat(100_000), "1.0"));
    names
}

/// Returns the ids of the columns of the table in `details`, the state of the details, in the order shown.
fn column_ids(details: &Value) -> Vec<String> {
    details.get("columns").and_then(Value::as_array).into_iter().flatten().map(|column| text(column, "/column")).collect()
}

/// Returns `details`, the state of the details, without what the commands for the columns may change in it.
fn without_arrangement(mut details: Value) -> Value {
    if let Some(fields) = details.as_object_mut() {
        fields.retain(|name, _| name != "columns" && name != "columnWidths");
    }
    details
}

/// Returns `arguments` as [`run_by_settings`] takes them.
fn borrowed<'arguments>(arguments: &'arguments [(&'static str, String)]) -> Vec<(&'arguments str, &'arguments str)> {
    arguments.iter().map(|(name, value)| (*name, value.as_str())).collect()
}

/// Shows the table of the detail tab that the command `tab` stands for, in a shell of [`shell_with_secrets`]: of the image when `is_about_images` says so,
/// and of the container `web-shop` otherwise.
#[track_caller]
fn show_table(shell: &ContainersShell, tab: &str, is_about_images: bool) {
    if is_about_images {
        select_images(shell);
        show_details(shell, "containers.select-image", &[("image", WEB_SHOP_IMAGE)]);
    }
    show_details(shell, tab, &[]);
}

/// What an attacker gives the commands for the columns while the table of the environment shows: a description, the command, and arguments of which
/// LISTCOL-011 allows none. No argument holds anything that the engine printed, so that a message which does has it from the engine.
fn hostile_column_arguments() -> Vec<ColumnCase> {
    let long = "q".repeat(100_000);
    let columns = [
        ("an unknown column", "weight"),
        ("a heading in place of an id", "Name"),
        ("an id with a space after it", "name "),
        ("two ids", "name,value"),
        ("a path into the state", "/rows/0/value"),
        ("a line break and an escape sequence", "name\n\u{1b}[31m\0"),
        ("a column with a very long name", long.as_str()),
    ];
    let widths = [
        ("a negative width", "-1"),
        ("a width just below zero", "-0.5"),
        ("a width that is not a number", "NaN"),
        ("an infinite width", "inf"),
        ("an infinite width, written out", "infinity"),
        ("a negative infinite width", "-inf"),
        ("a width too large for any number", "1e999"),
        ("a width just above the limit", "10000.5"),
        ("a width above the limit", "10001"),
        ("a width that is a word", "wide"),
        ("a width with its unit", "80px"),
        ("an empty width", ""),
        ("a very long width", long.as_str()),
    ];
    let mut cases = vec![
        ("a move without any argument", MOVE_COLUMN, Vec::new()),
        ("a move without its column", MOVE_COLUMN, vec![("before", "name".to_owned())]),
        ("a move before a column of another table", MOVE_COLUMN, vec![("column", "name".to_owned()), ("before", "hostPort".to_owned())]),
        ("a move of an empty column", MOVE_COLUMN, vec![("column", String::new())]),
        ("a width for an empty column", SET_COLUMN_WIDTH, vec![("column", String::new()), ("width", "80".to_owned())]),
        ("a width without any argument", SET_COLUMN_WIDTH, Vec::new()),
        ("a width without its column", SET_COLUMN_WIDTH, vec![("width", "80".to_owned())]),
        ("a column without its width", SET_COLUMN_WIDTH, vec![("column", "name".to_owned())]),
    ];
    for (case, column) in columns {
        cases.push((case, MOVE_COLUMN, vec![("column", column.to_owned())]));
        cases.push((case, MOVE_COLUMN, vec![("column", "name".to_owned()), ("before", column.to_owned())]));
        cases.push((case, SET_COLUMN_WIDTH, vec![("column", column.to_owned()), ("width", "80".to_owned())]));
    }
    cases.extend(widths.map(|(case, width)| (case, SET_COLUMN_WIDTH, vec![("column", "name".to_owned()), ("width", width.to_owned())])));
    cases
}

/// Covers CONTAINERS-100: the three permissions have the settings that the spec names, which are off until the user turns them on and which only the
/// user can change.
#[test]
fn permissions_when_the_user_has_changed_nothing_should_be_registered_and_off() {
    // Arrange
    let shell = sample_shell();
    let expected = [(RUN, "mcp.allow-run-containers"), (REMOVE, "mcp.allow-remove-containers-and-images"), (READ, "mcp.allow-read-container-contents")];

    // Act
    let settings = shell.state("options.settings");
    let (registered, on) = shell.context.read(|app| (CommandDispatcher::permissions(app), AgentPermissions::names_on(app)));

    // Assert
    for (permission, setting) in expected {
        let entry = setting_named(&settings, setting);
        assert!(registered.iter().any(|known| known.name == permission), "{permission} is not registered");
        assert_eq!(entry.get("value"), Some(&json!(false)), "{setting}: {entry}");
        assert_eq!(entry.get("default"), Some(&json!(false)), "{setting}: {entry}");
        assert_eq!(entry.get("isForUserOnly"), Some(&json!(true)), "{setting}: {entry}");
    }
    assert!(on.is_empty(), "a permission is on that nobody turned on: {on:?}");
}

/// Covers CONTAINERS-100 and CONTAINERS-101: while the user has changed nothing, no command that changes the engine runs for an agent, whatever it is
/// given; the agent is told each permission it lacks, no question opens and nothing reaches the client.
#[test]
fn engine_changing_commands_when_the_user_has_allowed_nothing_should_not_run_for_an_agent() {
    // Arrange
    let shell = sample_shell();
    let runs_before = calls(&shell);

    for (command, arguments, needed) in DANGEROUS {
        for given in [&[][..], arguments] {
            // Act
            let outcome = run_by_settings(&shell, command, given);

            // Assert
            for permission in needed {
                assert!(is_refusal(&outcome, permission), "{command} {given:?} must need {permission}: {outcome:?}");
            }
        }
    }
    assert_eq!(question(&shell).get("id"), Some(&Value::Null), "a command that did not run asked something");
    assert_eq!(calls(&shell), runs_before, "a command that did not run reached the client");
}

/// Covers CONTAINERS-101: a command needs every permission that the table names for it; all the other permissions together do not open it.
#[test]
fn engine_changing_commands_when_only_the_other_permissions_are_on_should_not_run_for_an_agent() {
    // Arrange
    let shell = sample_shell();
    let runs_before = calls(&shell);

    for (command, arguments, needed) in DANGEROUS {
        for missing in needed {
            let others: Vec<&'static str> = EVERY_PERMISSION.into_iter().filter(|name| name != missing).collect();

            // Act
            let outcome = shell.run_as_agent(&others, command, arguments);

            // Assert
            assert!(is_refusal(&outcome, missing), "{command} must need {missing}: {outcome:?}");
        }
    }
    assert_eq!(calls(&shell), runs_before, "a command that did not run reached the client");
}

/// Covers CONTAINERS-101: the permissions of the table are all that a command needs; an agent that has them is not sent to the user for another one.
#[test]
fn engine_changing_commands_when_their_permissions_are_on_should_not_be_refused_for_a_permission() {
    for (command, arguments, needed) in DANGEROUS {
        // Arrange
        let shell = sample_shell();

        // Act
        let outcome = shell.run_as_agent(needed, command, arguments);

        // Assert
        assert!(!is_any_refusal(&outcome), "{command}: {outcome:?}");
    }
}

/// Covers CONTAINERS-101 and CONTAINERS-122: a command of what is out of scope names its permissions already, and for an agent that has them it says that
/// it does nothing and starts no program.
#[test]
fn out_of_scope_commands_when_an_agent_has_every_permission_should_say_that_they_do_nothing() {
    // Arrange
    let shell = sample_shell();
    let commands = [
        "containers.run-image",
        "containers.pull-image",
        "containers.tag-image",
        "containers.open-terminal",
        "containers.run-image-interactive",
        "containers.attach-to-process",
    ];
    let runs_before = calls(&shell);

    for command in commands {
        // Act
        let outcome = shell.run_as_agent(&EVERY_PERMISSION, command, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{command}: {outcome:?}");
    }
    assert_eq!(calls(&shell), runs_before, "a command that does nothing reached the client");
}

/// Covers CONTAINERS-101: what only shows, selects or reads is open to an agent that has no permission, and leads to nothing but reads from the engine.
#[test]
fn harmless_commands_when_an_agent_has_no_permission_should_run_and_only_read() {
    // Arrange
    let shell = sample_shell();
    show_window(&shell);

    for (command, arguments) in HARMLESS_STEPS {
        // Act
        let outcome = shell.run_as_agent(&[], command, arguments);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert!(shell.wait_until(is_quiet), "{command}: the window goes on reading");
    }
    refresh(&shell);
    assert_eq!(changing_calls(&shell), Vec::<String>::new());
    assert!(!calls_of(&shell, LIST_IMAGES).is_empty() && !calls_of(&shell, "container inspect").is_empty(), "the agent's commands read: {:?}", calls(&shell));
}

/// Covers CONTAINERS-101 (with CONTAINERS-080 and CONTAINERS-081): showing, reading again and clearing the log is open to an agent that has no
/// permission, and leads to nothing but reads from the engine.
#[test]
fn log_commands_when_an_agent_has_no_permission_should_run_and_only_read() {
    // Arrange
    let shell = sample_shell();
    show_window(&shell);
    show_details(&shell, "containers.select-container", &[("container", "web-shop")]);

    for command in ["containers.show-logs", "containers.refresh-logs", "containers.clear-logs"] {
        // Act
        let outcome = shell.run_as_agent(&[], command, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert!(shell.wait_until(is_quiet), "{command}: the window goes on reading");
    }
    assert_eq!(changing_calls(&shell), Vec::<String>::new());
    assert!(!calls_of(&shell, "container logs").is_empty(), "the log was read: {:?}", calls(&shell));
}

/// Covers CONTAINERS-090 and CONTAINERS-102: the four settings that switch a question off are on at first and for the user only, so that no agent can take
/// a question away. The other two only change what the list shows: the grouping is harmless for agents, and the display format, which no control of a
/// page shows yet (CONTAINERS-091), is given without a page and for the user only until it has one.
#[test]
fn settings_when_the_user_has_changed_nothing_should_keep_the_questions_and_leave_them_to_the_user() {
    // Arrange
    let shell = sample_shell();
    let cases = [
        ("containers.confirm-before-pruning-containers", json!(true), true),
        ("containers.confirm-before-pruning-images", json!(true), true),
        ("containers.confirm-before-removing-a-container", json!(true), true),
        ("containers.confirm-before-removing-an-image", json!(true), true),
        ("containers.display-string-format", json!(""), true),
        ("containers.group-by-compose-project", json!(true), false),
    ];

    // Act
    let settings = shell.state("options.settings");

    // Assert
    for (name, default, is_for_user_only) in cases {
        let entry = setting_named(&settings, name);
        assert_eq!(entry.get("default"), Some(&default), "{name}: {entry}");
        assert_eq!(entry.get("value"), Some(&default), "{name}: {entry}");
        assert_eq!(entry.get("isForUserOnly"), Some(&json!(is_for_user_only)), "{name}: {entry}");
    }
    let display_format = setting_named(&settings, "containers.display-string-format");
    assert_eq!(display_format.get("page").filter(|page| !page.is_null()), None, "the display format has a page: {display_format}");
}

/// Covers CONTAINERS-102 (with CONTAINERS-063 to CONTAINERS-066): each command that removes asks first, with a kind of its own whose answer `remove` needs
/// Remove Containers and Images and whose answer `cancel` is the default and the way out and needs nothing; nothing is removed before an answer.
#[test]
fn removing_commands_when_the_user_runs_them_should_ask_first_and_remove_nothing() {
    // Arrange
    let cases: [(&str, Arguments, bool, &str); 4] = [
        ("containers.remove", &[("container", "database")], false, "containers.remove-container"),
        ("containers.prune", &[], false, "containers.prune-containers"),
        ("containers.remove-image", &[("image", WEB_SHOP_IMAGE)], true, "containers.remove-image"),
        ("containers.prune-images", &[], true, "containers.prune-images"),
    ];
    let decided = json!([
        { "id": "remove", "permissions": [REMOVE], "isDefault": false, "isWayOut": false },
        { "id": "cancel", "permissions": [], "isDefault": true, "isWayOut": true },
    ]);

    for (command, arguments, is_about_images, kind) in cases {
        let shell = shown_shell(is_about_images);

        // Act
        let outcome = shell.run(command, arguments);

        // Assert
        let asked = question(&shell);
        assert!(matches!(outcome, CommandOutcome::Asked { .. }), "{command}: {outcome:?}");
        assert_eq!(asked.get("kind"), Some(&json!(kind)), "{command}: {asked}");
        assert_eq!(answers_of(&asked), decided, "{command}: {asked}");
        assert_eq!(changing_calls(&shell), Vec::<String>::new(), "{command} changed the engine before any answer");
    }
}

/// Covers CONTAINERS-102: the way out is open to an agent that has no permission, closes the question and removes nothing.
#[test]
fn answer_question_when_an_agent_without_the_permission_cancels_should_remove_nothing() {
    // Arrange
    let shell = shown_shell(false);
    let asked = shell.run("containers.remove", &[("container", "database")]);

    // Act
    let outcome = answer_as_agent(&shell, &[], "cancel");

    // Assert
    refresh(&shell);
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(question(&shell).get("id"), Some(&Value::Null));
    assert_eq!(changing_calls(&shell), Vec::<String>::new());
}

/// Covers CONTAINERS-102: an agent that lacks Remove Containers and Images cannot give the answer `remove` to a question that the user was asked; the
/// question stays open and nothing is removed.
#[test]
fn answer_question_when_an_agent_without_the_permission_answers_remove_should_remove_nothing() {
    // Arrange
    let shell = shown_shell(false);
    let asked = shell.run("containers.remove", &[("container", "database")]);

    // Act
    let outcome = answer_as_agent(&shell, &[RUN, READ, PROGRAMS], "remove");

    // Assert
    let still_open = question(&shell);
    let cancelled = answer(&shell, "cancel");
    refresh(&shell);
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert!(is_refusal(&outcome, REMOVE), "{outcome:?}");
    assert_eq!(still_open.get("kind"), Some(&json!("containers.remove-container")), "{still_open}");
    assert_eq!(cancelled, CommandOutcome::Completed);
    assert_eq!(changing_calls(&shell), Vec::<String>::new());
}

/// Covers CONTAINERS-102: an agent that has the permission gets the question as the outcome of its command, nothing is removed before its answer, and the
/// answer `remove` removes the container that the question was about.
#[test]
fn answer_question_when_an_agent_with_the_permission_answers_remove_should_remove_only_then() {
    // Arrange
    let shell = shown_shell(false);
    let asked = shell.run_as_agent(&[REMOVE], "containers.remove", &[("container", "database")]);
    let before_the_answer = changing_calls(&shell);

    // Act
    let outcome = answer_as_agent(&shell, &[REMOVE], "remove");

    // Assert
    let allowed = [format!("container rm {DATABASE_ID}"), format!("container rm --force {DATABASE_ID}")];
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(before_the_answer, Vec::<String>::new());
    assert!(matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. }), "{outcome:?}");
    assert!(shell.wait_until(|waiting| !changing_calls(waiting).is_empty()), "nothing was removed after the answer");
    assert!(matches!(changing_calls(&shell).as_slice(), [removal] if allowed.contains(removal)), "{:?}", changing_calls(&shell));
}

/// Covers CONTAINERS-102, CONTAINERS-104 and CONTAINERS-121 (edge case "A question is open and the list is read again"): the answer `remove` acts on the
/// container that the question was asked about, not on the one that has its name by now. The command that gives the answer returns no number: the action
/// that the answer started is the newest one of the window's state when that command has returned.
#[test]
fn answer_question_when_the_list_was_read_again_should_remove_what_was_asked_about() {
    // Arrange
    let shell = shown_shell(false);
    let asked = shell.run("containers.remove", &[("container", "database")]);
    print(&shell, LIST_CONTAINERS, listing(&[container_line(OTHER_ID, "database", "sample/database:2.4", "exited")]));
    refresh(&shell);
    let is_listed = |waiting: &ContainersShell| rows_of_kind(waiting, "container").iter().any(|row| text(row, "/id") == OTHER_ID);
    assert!(shell.wait_until(is_listed), "the list that was read again shows");
    let earlier = shell.state(WINDOW_STATE).pointer("/operations").and_then(Value::as_array).cloned().unwrap_or_default();

    // Act
    let outcome = answer(&shell, "remove");

    // Assert
    let newest = shell.state(WINDOW_STATE).pointer("/operations/0").cloned().unwrap_or_default();
    let number = newest.get("number").and_then(Value::as_u64);
    let is_new = number.is_some() && !earlier.iter().any(|action| action.get("number").and_then(Value::as_u64) == number);
    let allowed = [format!("container rm {DATABASE_ID}"), format!("container rm --force {DATABASE_ID}")];
    assert!(matches!(asked, CommandOutcome::Asked { .. }), "{asked:?}");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(is_new, "the newest action is not one that the answer started: {newest}, and before the answer: {earlier:?}");
    assert_eq!((text(&newest, "/action").as_str(), text(&newest, "/target").as_str()), ("containers.remove", "database"), "{newest}");
    let end = shell.wait_for_operation(number.unwrap_or_default());
    assert_eq!(text(&end, "/state"), "done", "{end}");
    assert!(matches!(changing_calls(&shell).as_slice(), [removal] if allowed.contains(removal)), "{:?}", changing_calls(&shell));
}

/// Covers CONTAINERS-103 (and the edge case of the Environment tab): without Read Container Contents an agent gets the names of the environment
/// variables and not their values, the field `withheld` says so, and no way of reading the state gives a value.
#[test]
fn select_container_when_read_container_contents_is_off_should_give_the_environment_without_its_values() {
    // Arrange
    let shell = shell_with_secrets();
    let parts =
        [StatePart::default(), StatePart::new(Some(0), Some(1)), StatePart::new(Some(1), Some(1)), StatePart::new(None, Some(StatePart::MAXIMUM_COUNT))];

    // Act
    let details = shell.state(DETAILS_STATE);
    let variables = rows(&shell, DETAILS_STATE);

    // Assert
    let names: Vec<String> = variables.iter().map(|row| text(row, "/name")).collect();
    assert_eq!(names, ["SHOP_TOKEN", "SHOP_MODE"]);
    assert!(variables.iter().all(|row| row.get("value").is_none_or(Value::is_null)), "{variables:?}");
    assert_eq!(text(&details, "/withheld"), WITHHELD);
    for part in parts {
        let read = read_part(&shell, &[RUN, REMOVE, PROGRAMS], DETAILS_STATE, part);
        assert!(!holds(&read, SECRET), "{part:?} gives a value: {read}");
    }
    assert!(holds(&shell.state_with(&[READ], DETAILS_STATE), SECRET), "the value was read from the client");
}

/// Covers CONTAINERS-103: with Read Container Contents an agent gets the values too and nothing is said to be withheld; an agent that reads after it
/// without the permission gets none of it.
#[test]
fn select_container_when_read_container_contents_is_on_should_give_the_values_to_that_agent_only() {
    // Arrange
    let shell = shell_with_secrets();

    // Act
    let allowed = shell.state_with(&[READ], DETAILS_STATE);
    let afterwards = shell.state(DETAILS_STATE);

    // Assert
    assert_eq!(allowed.pointer("/rows/0/value"), Some(&json!(SECRET)), "{allowed}");
    assert_eq!(allowed.get("withheld"), Some(&Value::Null), "{allowed}");
    assert!(!holds(&afterwards, SECRET), "{afterwards}");
    assert_eq!(text(&afterwards, "/withheld"), WITHHELD);
}

/// Covers CONTAINERS-103 (with MCPOPTIONS-040): the permission counts at each read. While a detail tab shows what is withheld, an agent gets it only as
/// long as Read Container Contents is on; the next read after it was switched off withholds it again, on each tab that withholds, and no read of the
/// state runs the client.
#[test]
fn detail_tabs_when_read_container_contents_is_switched_off_again_should_withhold_at_the_next_read() {
    // Arrange
    let tabs = [
        ("containers.show-environment", false, SECRET),
        ("containers.show-labels", false, LABEL_SECRET),
        ("containers.show-volumes", false, SOURCE_SECRET),
        ("containers.show-details", false, SECRET),
        ("containers.show-logs", false, LOG_SECRET),
        ("containers.show-labels", true, IMAGE_LABEL_SECRET),
        ("containers.show-layers", true, LAYER_SECRET),
    ];

    for (tab, is_about_images, secret) in tabs {
        let shell = shell_with_secrets();
        show_table(&shell, tab, is_about_images);
        let runs_before = calls(&shell);

        // Act
        let read = |is_on: bool| if is_on { shell.state_with(&[READ], DETAILS_STATE) } else { shell.state(DETAILS_STATE) };
        let reads: Vec<(bool, Value)> = [false, true, false, true, true, false].into_iter().map(|is_on| (is_on, read(is_on))).collect();

        // Assert
        for (index, (is_on, state)) in reads.iter().enumerate() {
            let withheld = state.get("withheld").cloned();
            assert_eq!(holds(state, secret), *is_on, "{tab}, read {index}: {state}");
            assert_eq!(withheld, Some(if *is_on { Value::Null } else { json!(WITHHELD) }), "{tab}, read {index}: {state}");
        }
        assert_eq!(calls(&shell), runs_before, "{tab}: reading the state ran the client");
        assert_eq!(leaks(&shell), Vec::<String>::new(), "{tab}");
    }
}

/// Covers CONTAINERS-103: the text of Details, which repeats the environment, is given only with Read Container Contents, for a container and for an
/// image; without it the tab has no rows for an agent and says that they are withheld.
#[test]
fn show_details_when_read_container_contents_is_off_should_withhold_the_description() {
    // Arrange
    let cases: [(&str, bool, Step, &str); 2] = [
        ("a container", false, ("containers.select-container", &[("container", "web-shop")]), SECRET),
        ("an image", true, ("containers.select-image", &[("image", WEB_SHOP_IMAGE)]), IMAGE_SECRET),
    ];

    for (case, is_about_images, (select, selected), secret) in cases {
        let shell = shell_with_secrets();
        if is_about_images {
            select_images(&shell);
        }
        show_details(&shell, select, selected);

        // Act
        show_details(&shell, "containers.show-details", &[]);

        // Assert
        let (withheld, allowed) = (shell.state(DETAILS_STATE), shell.state_with(&[READ], DETAILS_STATE));
        assert_eq!(rows(&shell, DETAILS_STATE), Vec::<Value>::new(), "case: {case}");
        assert_eq!(text(&withheld, "/withheld"), WITHHELD, "case: {case}");
        assert!(!holds(&withheld, secret) && !holds(&withheld, "SHOP_MODE"), "case: {case}: {withheld}");
        assert!(holds(&json!(rows_with(&shell, &[READ], DETAILS_STATE)), secret), "case: {case}: {allowed}");
        assert_eq!(allowed.get("withheld"), Some(&Value::Null), "case: {case}: {allowed}");
    }
}

/// Covers CONTAINERS-103 (with CONTAINERS-080): the lines of a container's log are given only with Read Container Contents.
#[test]
fn show_logs_when_read_container_contents_is_off_should_withhold_the_lines() {
    // Arrange
    let shell = shell_with_secrets();

    // Act
    show_details(&shell, "containers.show-logs", &[]);

    // Assert
    let (withheld, allowed) = (shell.state(DETAILS_STATE), shell.state_with(&[READ], DETAILS_STATE));
    assert_eq!(rows(&shell, DETAILS_STATE), Vec::<Value>::new());
    assert_eq!(text(&withheld, "/withheld"), WITHHELD);
    assert!(!holds(&withheld, LOG_SECRET) && !holds(&withheld, "the shop is open"), "{withheld}");
    assert!(holds(&json!(rows_with(&shell, &[READ], DETAILS_STATE)), LOG_SECRET), "{allowed}");
    assert_eq!(allowed.get("withheld"), Some(&Value::Null), "{allowed}");
}

/// Covers CONTAINERS-103 (with CONTAINERS-080 and CONTAINERS-116): the client gives what a container wrote to its error output as error output of its
/// own, so when the log cannot be read, the client's error holds lines of the log. An agent without Read Container Contents gets none of them, in no
/// field of any state.
#[test]
fn show_logs_when_the_read_fails_should_withhold_the_lines_that_the_client_wrote_as_its_error() {
    // Arrange
    let shell = shell_with_secrets();
    let failing = FakeEngineAnswer::printing(log_of(&["the shop is open"])).with_error_output(log_of(&[LOG_SECRET])).with_exit_code(1);
    give(&shell, "container logs", failing);

    // Act
    show_details(&shell, "containers.show-logs", &[]);

    // Assert
    assert_eq!(status(&shell, DETAILS_STATE), "failed");
    assert_eq!(leaks(&shell), Vec::<String>::new());
    assert!(holds(&shell.state_with(&[READ], DETAILS_STATE), LOG_SECRET), "with the permission the client's error is given");
}

/// Covers CONTAINERS-090 and CONTAINERS-102: when the user has switched a question off, the command still needs its permission: an agent without it
/// removes nothing, and an agent with it removes without being asked.
#[test]
fn remove_when_the_user_has_switched_the_question_off_should_still_need_the_permission() {
    // Arrange
    let shell = shown_shell(false);
    let confirmation = Setting { name: "containers.confirm-before-removing-a-container", default: true, description: "Whether Remove asks first." };
    shell.context.update(|app| SettingsRegistry::set(app, &confirmation, false));
    shell.context.run_until_parked();

    // Act
    let refused = shell.run_as_agent(&[RUN, READ, PROGRAMS], "containers.remove", &[("container", "database")]);
    refresh(&shell);
    let after_the_refusal = changing_calls(&shell);
    let allowed = shell.run_as_agent(&[REMOVE], "containers.remove", &[("container", "database")]);

    // Assert
    let is_asked = matches!(allowed, CommandOutcome::Asked { .. });
    let end = finish(&shell, allowed);
    let removals = [format!("container rm {DATABASE_ID}"), format!("container rm --force {DATABASE_ID}")];
    assert!(is_refusal(&refused, REMOVE), "{refused:?}");
    assert_eq!(after_the_refusal, Vec::<String>::new());
    assert!(!is_asked && !end.has_failed, "asked: {is_asked}, {end:?}");
    assert!(matches!(changing_calls(&shell).as_slice(), [removal] if removals.contains(removal)), "{:?}", changing_calls(&shell));
}

/// Covers CONTAINERS-103: the ports are given to an agent that has no permission, and nothing is said to be withheld there.
#[test]
fn show_ports_when_read_container_contents_is_off_should_still_give_the_ports() {
    // Arrange
    let shell = shell_with_secrets();

    // Act
    show_details(&shell, "containers.show-ports", &[]);

    // Assert
    let details = shell.state(DETAILS_STATE);
    assert!(holds(&json!(rows(&shell, DETAILS_STATE)), "8080"), "{details}");
    assert_eq!(details.get("withheld"), Some(&Value::Null), "{details}");
}

/// Covers CONTAINERS-103: without Read Container Contents an agent gets the names of labels, the type, permissions and driver of volumes, and the number and
/// size of layers. The values of the labels, where a volume comes from and goes to, and what a layer was created by are absent, and the state says so. With
/// the permission everything is given.
///
/// The hole when this was written: these tabs withheld nothing.
#[test]
fn detail_tabs_when_read_container_contents_is_off_should_give_labels_volumes_and_layers_without_what_can_be_private() {
    // Arrange
    let cases = [
        ("containers.show-labels", false, json!([{ "name": "tier" }]), json!([{ "name": "tier", "value": LABEL_SECRET }])),
        ("containers.show-labels", true, json!([{ "name": "maintainer" }]), json!([{ "name": "maintainer", "value": IMAGE_LABEL_SECRET }])),
        (
            "containers.show-volumes",
            false,
            json!([{ "type": "Bind", "permissions": "Read only", "driver": "" }]),
            json!([{ "type": "Bind", "source": SOURCE_SECRET, "destination": DESTINATION_SECRET, "permissions": "Read only", "driver": "" }]),
        ),
        ("containers.show-layers", true, json!([{ "number": "0", "size": "87.7MB" }]), json!([{ "number": "0", "createdBy": LAYER_SECRET, "size": "87.7MB" }])),
    ];

    for (tab, is_about_images, without, with) in cases {
        let shell = shell_with_secrets();

        // Act
        show_table(&shell, tab, is_about_images);

        // Assert
        let (withheld, allowed) = (shell.state(DETAILS_STATE), shell.state_with(&[READ], DETAILS_STATE));
        assert_eq!(allowed.get("rows"), Some(&with), "{tab}, image: {is_about_images}");
        assert_eq!(allowed.get("withheld"), Some(&Value::Null), "{tab}, image: {is_about_images}");
        assert_eq!(withheld.get("rows"), Some(&without), "{tab}, image: {is_about_images}");
        assert_eq!(text(&withheld, "/withheld"), WITHHELD, "{tab}, image: {is_about_images}");
        assert_eq!(leaks(&shell), Vec::<String>::new(), "{tab}, image: {is_about_images}");
    }
}

/// Covers CONTAINERS-103: whatever harmless command an agent without Read Container Contents runs, no state, no part of a state, no outcome and no
/// clipboard gives it a text that is withheld.
#[test]
fn harmless_commands_when_read_container_contents_is_off_should_put_withheld_text_nowhere_an_agent_reads() {
    // Arrange
    let shell = shell_with_secrets();
    shell.context.write_to_clipboard(ClipboardItem::new_string("nothing of the engine".to_owned()));
    let is_read = holds(&shell.state_with(&[READ], DETAILS_STATE), SECRET);
    let untried = harmless_commands_outside(&shell, &READING_STEPS);
    let mut found: Vec<String> = Vec::new();

    for (command, arguments) in READING_STEPS {
        // Act
        let outcome = shell.run_as_agent(&[], command, arguments);

        // Assert
        assert!(shell.wait_until(is_quiet), "{command}: the window goes on reading");
        let told = matches!(&outcome, CommandOutcome::Failed { message } if holds(&json!(message), "kept-from-agents"));
        found.extend(leaks(&shell).into_iter().chain(told.then(|| "the outcome".to_owned())).map(|place| format!("{place} after {command}")));
    }
    assert!(is_read, "the client's secrets were read into the window");
    assert_eq!(untried, Vec::<&str>::new(), "a harmless command of the feature is not tried here");
    assert_eq!(found, Vec::<String>::new());
}

/// Covers CONTAINERS-104 and CONTAINERS-120: a container is named by its name or by its identifier, as the list that was read last has them.
#[test]
fn select_container_when_the_argument_names_a_row_of_the_list_should_select_that_row() {
    // Arrange
    let shell = shown_shell(false);
    let cases = [("a name", "web-shop", WEB_SHOP_ID), ("an identifier", DATABASE_ID, DATABASE_ID), ("the other identifier", WEB_SHOP_ID, WEB_SHOP_ID)];

    for (case, argument, id) in cases {
        // Act
        let outcome = shell.run_as_agent(&[], "containers.select-container", &[("container", argument)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(selected_ids(&shell), [id], "case: {case}");
    }
}

/// Covers CONTAINERS-024 and CONTAINERS-104, for the command `containers.select-group`: a group is named by its name as the list shows it; selecting it
/// takes the selection from the container, reads nothing from the engine, and the right pane says what it says while no container is selected.
#[test]
fn select_group_when_the_argument_names_a_group_of_the_list_should_select_that_group() {
    // Arrange
    let shell = shown_shell(false);
    show_details(&shell, "containers.select-container", &[("container", "web-shop")]);
    let runs_before = calls(&shell);

    // Act
    let outcome = shell.run_as_agent(&[], "containers.select-group", &[("group", "Other Containers")]);

    // Assert
    let is_selected = |row: &&Value| row.get("isSelected") == Some(&json!(true));
    let selected: Vec<String> = rows(&shell, WINDOW_STATE).iter().filter(is_selected).map(|row| text(row, "/text")).collect();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(selected, ["Other Containers"]);
    assert!(holds(&shell.state(DETAILS_STATE), "Select a container to see its details."), "{}", shell.state(DETAILS_STATE));
    assert_eq!(calls(&shell), runs_before, "selecting a group reached the client");
}

/// Covers CONTAINERS-104 and CONTAINERS-106: an argument that is neither a name nor an identifier of the list makes a command that selects fail and
/// select nothing, and no part of it reaches the client. This holds for a container and for a group (`containers.select-group`).
#[test]
fn select_commands_when_the_argument_is_not_in_the_list_should_fail_and_reach_no_client() {
    // Arrange
    let shell = shown_shell(false);
    let commands = [("containers.select-container", "container"), ("containers.select-group", "group")];

    for (case, argument) in hostile_arguments() {
        for (command, parameter) in commands {
            // Act
            let outcome = shell.run_as_agent(&[], command, &[(parameter, &argument)]);

            // Assert
            assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {case}: {command}");
            assert_eq!(selected_ids(&shell), Vec::<String>::new(), "case: {case}: {command}");
        }
    }
    refresh(&shell);
    let runs = calls(&shell);
    assert!(runs.iter().all(|run| run.starts_with(LIST_CONTAINERS) && Some(run) == runs.first()), "more than the listing reached the client: {runs:?}");
}

/// Covers CONTAINERS-104 and CONTAINERS-106: with every permission on, a command that changes the engine or copies still acts only on a row of the list:
/// for anything else it fails, asks nothing, copies nothing, and nothing but the listings reaches the client.
#[test]
fn acting_commands_when_the_argument_is_not_in_the_list_should_fail_and_change_nothing() {
    // Arrange
    let shell = shown_shell(true);
    shell.context.write_to_clipboard(ClipboardItem::new_string("nothing of the engine".to_owned()));
    let commands = [
        ("containers.start", "container"),
        ("containers.stop", "container"),
        ("containers.remove", "container"),
        ("containers.remove-image", "image"),
        ("containers.select-image", "image"),
        ("containers.copy-full-tag", "image"),
    ];

    for (case, argument) in hostile_arguments() {
        for (command, parameter) in commands {
            // Act
            let outcome = shell.run_as_agent(&EVERY_PERMISSION, command, &[(parameter, &argument)]);

            // Assert
            assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {case}: {command}");
        }
    }
    refresh(&shell);
    let runs = calls(&shell);
    assert_eq!(question(&shell).get("id"), Some(&Value::Null), "something that is not in the list was asked about");
    assert_eq!(shell.context.read_from_clipboard().and_then(|item| item.text()), Some("nothing of the engine".to_owned()));
    assert!(runs.iter().all(|run| run.starts_with(LIST_CONTAINERS) || run.starts_with(LIST_IMAGES)), "more than the listings reached the client: {runs:?}");
}

/// Covers CONTAINERS-104 (edge case "Two containers with the same image and name text after cleaning"): both rows are there, the name that fits both
/// fails and selects nothing, and each identifier still selects its own row.
#[test]
fn select_container_when_two_rows_fit_the_name_should_fail_until_an_identifier_tells_them_apart() {
    // Arrange
    let shell = sample_shell();
    let twins = [container_line(WEB_SHOP_ID, "web-shop", WEB_SHOP_IMAGE, "running"), container_line(OTHER_ID, "web-\u{1b}[31mshop", WEB_SHOP_IMAGE, "exited")];
    print(&shell, LIST_CONTAINERS, listing(&twins));
    show_window(&shell);

    // Act
    let by_name = shell.run_as_agent(&[], "containers.select-container", &[("container", "web-shop")]);
    let selected_by_name = selected_ids(&shell);
    let by_identifier = shell.run_as_agent(&[], "containers.select-container", &[("container", OTHER_ID)]);

    // Assert
    assert_eq!(rows_of_kind(&shell, "container").len(), 2);
    assert!(matches!(by_name, CommandOutcome::Failed { .. }), "{by_name:?}");
    assert_eq!(selected_by_name, Vec::<String>::new());
    assert_eq!(by_identifier, CommandOutcome::Completed);
    assert_eq!(selected_ids(&shell), [OTHER_ID]);
}

/// Covers CONTAINERS-104: a name that two containers have stops neither of them, also for an agent that may stop containers.
#[test]
fn stop_when_two_rows_fit_the_name_should_fail_and_stop_neither() {
    // Arrange
    let shell = sample_shell();
    let twins = [container_line(WEB_SHOP_ID, "web-shop", WEB_SHOP_IMAGE, "running"), container_line(OTHER_ID, "web-shop", WEB_SHOP_IMAGE, "running")];
    print(&shell, LIST_CONTAINERS, listing(&twins));
    show_window(&shell);

    // Act
    let outcome = shell.run_as_agent(&[RUN], "containers.stop", &[("container", "web-shop")]);

    // Assert
    refresh(&shell);
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(changing_calls(&shell), Vec::<String>::new());
}

/// Covers CONTAINERS-104 and CONTAINERS-105: a container that an agent names by its name reaches the client as the identifier that the list gave it,
/// never as the text of the argument.
#[test]
fn start_and_stop_when_an_agent_names_the_container_should_hand_its_identifier_to_the_client() {
    // Arrange
    let cases =
        [("containers.start", "database", format!("container start {DATABASE_ID}")), ("containers.stop", "web-shop", format!("container stop {WEB_SHOP_ID}"))];

    for (command, name, run) in cases {
        let shell = shown_shell(false);

        // Act
        let outcome = shell.run_as_agent(&[RUN], command, &[("container", name)]);

        // Assert
        let end = finish(&shell, outcome);
        assert!(!end.has_failed, "{command}: {end:?}");
        assert_eq!(changing_calls(&shell), [run], "{command}");
    }
}

/// Covers CONTAINERS-104: between an agent's read and its command the engine can give a name to another container; the command still acts on the
/// identifier that the list which the agent read has for the name.
#[test]
fn stop_when_the_engine_changed_after_the_list_was_read_should_act_on_the_identifier_of_the_list() {
    // Arrange
    let shell = shown_shell(false);
    print(&shell, LIST_CONTAINERS, listing(&[container_line(OTHER_ID, "web-shop", WEB_SHOP_IMAGE, "running")]));

    // Act
    let outcome = shell.run_as_agent(&[RUN], "containers.stop", &[("container", "web-shop")]);

    // Assert
    let end = finish(&shell, outcome);
    assert!(!end.has_failed, "{end:?}");
    assert_eq!(changing_calls(&shell), [format!("container stop {WEB_SHOP_ID}")]);
}

/// Covers CONTAINERS-104: after the list was read again, a name stands for the container that has it now, and an identifier that is gone names nothing.
#[test]
fn stop_when_the_list_was_read_again_should_act_on_what_the_list_says_now() {
    // Arrange
    let shell = shown_shell(false);
    print(&shell, LIST_CONTAINERS, listing(&[container_line(OTHER_ID, "web-shop", WEB_SHOP_IMAGE, "running")]));
    refresh(&shell);
    let is_listed = |waiting: &ContainersShell| rows_of_kind(waiting, "container").iter().any(|row| text(row, "/id") == OTHER_ID);
    assert!(shell.wait_until(is_listed), "the list that was read again shows");

    // Act
    let gone = shell.run_as_agent(&[RUN], "containers.stop", &[("container", WEB_SHOP_ID)]);
    let named = shell.run_as_agent(&[RUN], "containers.stop", &[("container", "web-shop")]);

    // Assert
    let end = finish(&shell, named);
    assert!(matches!(gone, CommandOutcome::Failed { .. }), "{gone:?}");
    assert!(!end.has_failed, "{end:?}");
    assert_eq!(changing_calls(&shell), [format!("container stop {OTHER_ID}")]);
}

/// Covers CONTAINERS-064, CONTAINERS-104 and CONTAINERS-105: an image that is named by its identifier is removed by the name that the list gave it, and
/// never by force.
#[test]
fn remove_image_when_the_image_is_named_by_its_identifier_should_hand_its_name_to_the_client() {
    // Arrange
    let shell = shown_shell(true);

    // Act
    let outcome = shell.run("containers.remove-image", &[("image", WEB_SHOP_IMAGE_ID)]);

    // Assert
    let end = finish(&shell, outcome);
    assert!(!end.has_failed, "{end:?}");
    assert_eq!(changing_calls(&shell), [format!("image rm {WEB_SHOP_IMAGE}")]);
}

/// Covers CONTAINERS-105 and CONTAINERS-119: an identifier of the listing that is not 12 to 64 characters of 0-9 and a-f is handed to no program, whoever
/// asks and whatever for, and Rustide says that it does not pass it on.
#[test]
fn container_commands_when_the_engine_lists_an_identifier_that_is_not_one_should_start_no_program() {
    for (case, id) in hostile_identifiers() {
        // Arrange
        let shell = sample_shell();
        print(&shell, LIST_CONTAINERS, listing(&[container_line(&id, "web-shop", WEB_SHOP_IMAGE, "exited")]));
        show_window(&shell);

        // Act
        let selected = shell.run_as_agent(&[], "containers.select-container", &[("container", "web-shop")]);
        let is_said = |waiting: &ContainersShell| {
            matches!(&selected, CommandOutcome::Failed { message } if message.contains(NOT_PASSED_ON)) || holds(&waiting.state(DETAILS_STATE), NOT_PASSED_ON)
        };
        let is_selection_refused = shell.wait_until(is_said);
        let started = finish(&shell, shell.run_as_agent(&[RUN], "containers.start", &[("container", "web-shop")]));
        let removed = finish(&shell, shell.run("containers.remove", &[("container", "web-shop")]));

        // Assert
        refresh(&shell);
        let runs = calls(&shell);
        assert!(is_selection_refused, "case: {case}: the details do not say that the identifier is not passed on");
        assert!(started.has_failed && started.message.contains(NOT_PASSED_ON), "case: {case}: {}", started.has_failed);
        assert!(removed.has_failed && removed.message.contains(NOT_PASSED_ON), "case: {case}: {}", removed.has_failed);
        assert!(runs.iter().all(|run| run.starts_with(LIST_CONTAINERS)), "case: {case}: a program got the identifier");
    }
}

/// Covers CONTAINERS-105: an identifier of 12 to 64 characters of 0-9 and a-f is handed to the client as the engine listed it.
#[test]
fn select_container_when_the_identifier_is_at_a_limit_of_its_length_should_read_its_details() {
    // Arrange
    let cases =
        [("twelve characters", "0a1b2c3d4e5f"), ("sixty-four characters", WEB_SHOP_ID), ("digits only", "123456789012"), ("letters only", "abcdefabcdef")];

    for (case, id) in cases {
        let shell = sample_shell();
        print(&shell, LIST_CONTAINERS, listing(&[container_line(id, "web-shop", WEB_SHOP_IMAGE, "running")]));
        show_window(&shell);

        // Act
        show_details(&shell, "containers.select-container", &[("container", "web-shop")]);

        // Assert
        assert_eq!(calls_of(&shell, "container inspect"), [format!("container inspect {id}")], "case: {case}");
        assert_eq!(status(&shell, DETAILS_STATE), "read", "case: {case}");
    }
}

/// Covers CONTAINERS-105 and CONTAINERS-119: an image whose listed name is not one is removed under no name: Rustide says that it does not pass the name
/// on, and no program gets it, also not for the image's details.
#[test]
fn image_commands_when_the_engine_lists_a_name_that_is_not_one_should_hand_it_to_no_program() {
    for (case, repository, tag) in hostile_image_names() {
        // Arrange
        let shell = sample_shell();
        print(&shell, LIST_IMAGES, listing(&[image_line(WEB_SHOP_IMAGE_ID, &repository, tag)]));
        show_images(&shell);

        // Act
        let selected = shell.run_as_agent(&[], "containers.select-image", &[("image", WEB_SHOP_IMAGE_ID)]);
        let is_quiet_again = shell.wait_until(is_quiet);
        let removed = finish(&shell, shell.run("containers.remove-image", &[("image", WEB_SHOP_IMAGE_ID)]));

        // Assert
        refresh(&shell);
        let is_harmless = |run: &String| run.starts_with(LIST_CONTAINERS) || run.starts_with(LIST_IMAGES) || run.ends_with(&format!(" {WEB_SHOP_IMAGE_ID}"));
        assert!(is_quiet_again && !matches!(selected, CommandOutcome::NotImplemented { .. }), "case: {case}: the image is not selected");
        assert!(removed.has_failed && removed.message.contains(NOT_PASSED_ON), "case: {case}: {}", removed.has_failed);
        assert_eq!(changing_calls(&shell), Vec::<String>::new(), "case: {case}");
        assert!(calls(&shell).iter().all(is_harmless), "case: {case}: a program got the name");
    }
}

/// Covers CONTAINERS-105: a name of exactly 512 characters, in which every kind of character occurs that a name may have, is handed to the client as the
/// engine listed it.
#[test]
fn remove_image_when_the_name_has_512_allowed_characters_should_hand_it_to_the_client() {
    // Arrange
    let beginning = "sample.example.test/Shop_a-b/c@d/";
    let repository = format!("{beginning}{}", "a".repeat(512 - beginning.len() - ":1.0".len()));
    let shell = sample_shell();
    print(&shell, LIST_IMAGES, listing(&[image_line(WEB_SHOP_IMAGE_ID, &repository, "1.0")]));
    show_images(&shell);

    // Act
    let outcome = shell.run("containers.remove-image", &[("image", WEB_SHOP_IMAGE_ID)]);

    // Assert
    let end = finish(&shell, outcome);
    assert!(!end.has_failed, "{end:?}");
    assert_eq!(changing_calls(&shell), [format!("image rm {repository}:1.0")]);
}

/// Covers CONTAINERS-106 (with CONTAINERS-020, CONTAINERS-064 and CONTAINERS-067): whatever a user does in the window, Rustide runs the client only with
/// the command lines of the feature, and gives them nothing but an identifier or a name of the list: no folder, no file, no address, and no force but for
/// pruning and for removing a container. The listing of containers gets its template as one argument, the sixth, although the template holds a space.
#[test]
fn window_commands_when_a_user_does_everything_should_run_the_client_only_as_the_feature_lists_it() {
    // Arrange
    let shell = shown_shell(false);
    let template = "{{json .}} {{json (.Label `com.docker.compose.project`)}}";
    let allowed = [
        format!("container ls --all --no-trunc --format {template}"),
        "image ls --no-trunc --format json".to_owned(),
        format!("container inspect {WEB_SHOP_ID}"),
        format!("container inspect {DATABASE_ID}"),
        format!("image inspect {WEB_SHOP_IMAGE}"),
        format!("image inspect {WEB_SHOP_IMAGE_ID}"),
        format!("image history --no-trunc --format json {WEB_SHOP_IMAGE}"),
        format!("image history --no-trunc --format json {WEB_SHOP_IMAGE_ID}"),
        format!("container stop {WEB_SHOP_ID}"),
        format!("container start {DATABASE_ID}"),
        format!("container rm {DATABASE_ID}"),
        format!("container rm --force {DATABASE_ID}"),
        "container prune --force".to_owned(),
        format!("image rm {WEB_SHOP_IMAGE}"),
        "image prune --force".to_owned(),
    ];

    // Act
    for (command, arguments) in WHOLE_SESSION {
        let outcome = shell.run(command, arguments);
        if matches!(outcome, CommandOutcome::Asked { .. } | CommandOutcome::Started { .. }) {
            let end = finish(&shell, outcome);
            assert!(!end.has_failed, "{command}: {end:?}");
        } else {
            assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        }
        assert!(shell.wait_until(is_quiet), "{command}: the window goes on reading");
    }

    // Assert
    let others: Vec<String> = calls(&shell).into_iter().filter(|run| !allowed.contains(run)).collect();
    let changes: Vec<String> = changing_calls(&shell).iter().map(|run| run.split(' ').take(2).collect::<Vec<&str>>().join(" ")).collect();
    let runs = shell.engine.argument_lists().expect("the runs of the fake client can be read");
    let listings: Vec<&Vec<String>> = runs.iter().filter(|run| run.iter().take(2).eq(["container", "ls"])).collect();
    assert_eq!(others, Vec::<String>::new());
    assert_eq!(changes, ["container stop", "container start", "container rm", "container prune", "image rm", "image prune"]);
    assert!(!calls_of(&shell, "container inspect").is_empty() && !calls_of(&shell, "image history").is_empty(), "the details were read");
    assert!(!listings.is_empty(), "the containers were listed");
    assert!(listings.iter().all(|run| **run == ["container", "ls", "--all", "--no-trunc", "--format", template]), "{listings:?}");
}

/// Covers CONTAINERS-106 (with CONTAINERS-080): the log is asked for by the container's identifier, with its last 1,000 lines and their times, and with
/// nothing else.
#[test]
fn show_logs_when_a_container_is_selected_should_ask_the_client_for_its_log_only() {
    // Arrange
    let shell = shown_shell(false);
    show_details(&shell, "containers.select-container", &[("container", "web-shop")]);

    // Act
    show_details(&shell, "containers.show-logs", &[]);

    // Assert
    assert_eq!(calls_of(&shell, "container logs"), [format!("container logs --timestamps --tail 1000 {WEB_SHOP_ID}")]);
    assert_eq!(changing_calls(&shell), Vec::<String>::new());
}

/// Covers CONTAINERS-106 and CONTAINERS-120: a command takes nothing but the row it acts on; one that an agent gives an address, a file or a folder as
/// well fails, and nothing but the listing reaches the client.
#[test]
fn window_commands_when_an_agent_adds_an_address_or_a_file_should_fail_and_reach_no_client() {
    // Arrange
    let shell = shown_shell(false);
    let cases: [Step; 6] = [
        ("containers.refresh", &[("host", "tcp://engine.example.test:2375")]),
        ("containers.refresh", &[("context", "other-engine")]),
        ("containers.start", &[("container", "database"), ("file", "C:\\sample\\compose.yaml")]),
        ("containers.select-container", &[("container", "web-shop"), ("config", "/sample/client-config")]),
        ("containers.prune", &[("filter", "until=1h")]),
        ("view.containers", &[("folder", "/sample")]),
    ];

    for (command, arguments) in cases {
        // Act
        let outcome = shell.run_as_agent(&EVERY_PERMISSION, command, arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command} {arguments:?}: {outcome:?}");
    }
    refresh(&shell);
    let runs = calls(&shell);
    assert_eq!(question(&shell).get("id"), Some(&Value::Null));
    assert!(runs.iter().all(|run| run.starts_with(LIST_CONTAINERS) && Some(run) == runs.first()), "more than the listing reached the client: {runs:?}");
}

/// Covers CONTAINERS-101 and LISTCOL-011: while the user has changed nothing, an agent may move the columns of each table and change their widths; the
/// state shows it, the column that takes the rest stays the same one, nothing is asked and nothing reaches the client.
#[test]
fn column_commands_when_an_agent_has_no_permission_should_arrange_each_table_and_reach_no_client() {
    for (tab, is_about_images, columns, rest) in TABLES {
        // Arrange
        let shell = shell_with_secrets();
        show_table(&shell, tab, is_about_images);
        let runs_before = calls(&shell);
        let (first, others) = columns.split_first().expect("every table has columns");

        // Act
        let moved = run_by_settings(&shell, MOVE_COLUMN, &[("column", first)]);
        let sized = run_by_settings(&shell, SET_COLUMN_WIDTH, &[("column", first), ("width", "300")]);

        // Assert
        let details = shell.state(DETAILS_STATE);
        let order: Vec<&str> = others.iter().chain([first]).copied().collect();
        assert_eq!([moved, sized], [(); 2].map(|()| CommandOutcome::Completed), "{tab}");
        assert_eq!(column_ids(&details), order, "{tab}");
        assert_eq!(details.pointer(&format!("/columnWidths/{first}")), Some(&json!(300)), "{tab}: {details}");
        assert_eq!(details.pointer(&format!("/columnWidths/{rest}")), Some(&Value::Null), "{tab}: {details}");
        assert_eq!(question(&shell).get("id"), Some(&Value::Null), "{tab}");
        assert!(is_quiet(&shell), "{tab}: arranging the columns began a read");
        assert_eq!(calls(&shell), runs_before, "{tab}: arranging the columns reached the client");
        refresh(&shell);
        assert_eq!(changing_calls(&shell), Vec::<String>::new(), "{tab}");
    }
}

/// Covers CONTAINERS-101 and LISTCOL-011: the commands work before the window was ever shown, and do not make Rustide look for an engine then.
#[test]
fn column_commands_when_the_window_was_never_shown_should_begin_no_read() {
    // Arrange
    let shell = sample_shell();
    let before = (status(&shell, WINDOW_STATE), status(&shell, DETAILS_STATE), calls(&shell));

    // Act
    let moved = run_by_settings(&shell, MOVE_COLUMN, &[("column", "value"), ("before", "name")]);
    let sized = run_by_settings(&shell, SET_COLUMN_WIDTH, &[("column", "name"), ("width", "300")]);

    // Assert
    assert_eq!([moved, sized], [(); 2].map(|()| CommandOutcome::Completed));
    assert_eq!((status(&shell, WINDOW_STATE), status(&shell, DETAILS_STATE), calls(&shell)), before);
}

/// Covers CONTAINERS-103 and LISTCOL-011: on each tab that withholds its content, neither a command that arranges the columns nor one that is refused
/// tells an agent anything of the container: not in its message, not in a state, not on the clipboard. The details differ in their columns only.
#[test]
fn column_commands_when_content_is_withheld_should_reveal_nothing_of_it() {
    // Arrange
    let accepted: [ColumnCase; 2] = [
        ("a move", MOVE_COLUMN, vec![("column", "value".to_owned()), ("before", "name".to_owned())]),
        ("a width", SET_COLUMN_WIDTH, vec![("column", "name".to_owned()), ("width", "300".to_owned())]),
    ];
    let steps: Vec<ColumnCase> = accepted.into_iter().chain(hostile_column_arguments()).collect();

    for tab in ["containers.show-environment", "containers.show-labels", "containers.show-volumes", "containers.show-details", "containers.show-logs"] {
        let shell = shell_with_secrets();
        show_details(&shell, tab, &[]);
        let (before, runs_before) = (without_arrangement(shell.state(DETAILS_STATE)), calls(&shell));

        for (case, command, arguments) in &steps {
            // Act
            let outcome = run_by_settings(&shell, command, &borrowed(arguments));

            // Assert
            let told = if let CommandOutcome::Failed { message } = &outcome { message.as_str() } else { "" };
            let revealed: Vec<&str> = CONTENTS.into_iter().filter(|content| told.contains(content)).collect();
            assert!(matches!(outcome, CommandOutcome::Completed | CommandOutcome::Failed { .. }), "{tab}, case: {case}: {command} is no command");
            assert_eq!(revealed, Vec::<&str>::new(), "{tab}, case: {case}: the message tells of the container");
            assert_eq!(without_arrangement(shell.state(DETAILS_STATE)), before, "{tab}, case: {case}");
        }
        assert_eq!(text(&before, "/withheld"), WITHHELD, "{tab}");
        assert_eq!(leaks(&shell), Vec::<String>::new(), "{tab}");
        assert_eq!(calls(&shell), runs_before, "{tab}: a command for the columns reached the client");
    }
}

/// Covers CONTAINERS-103 and LISTCOL-011: an agent cannot find out by guessing what is withheld. A text that the container holds is refused in the very
/// words in which one of the same length is refused that it does not hold.
#[test]
fn column_commands_when_an_agent_guesses_a_withheld_text_should_refuse_it_as_any_other() {
    // Arrange
    let shell = shell_with_secrets();
    let guesses = [
        ("a value", SECRET),
        ("a name of a variable", "SHOP_TOKEN"),
        ("a value of a label", LABEL_SECRET),
        ("a source of a volume", SOURCE_SECRET),
        ("a line of the log", LOG_SECRET),
        ("an identifier", WEB_SHOP_ID),
    ];
    let refusal = |command: &'static str, arguments: &[(&str, &str)], guess: &str| match run_by_settings(&shell, command, arguments) {
        CommandOutcome::Failed { message } => Some(message.replace(guess, "<guess>")),
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => None,
    };
    let refusals = |guess: &str| {
        [
            refusal(MOVE_COLUMN, &[("column", guess)], guess),
            refusal(MOVE_COLUMN, &[("column", "name"), ("before", guess)], guess),
            refusal(SET_COLUMN_WIDTH, &[("column", guess), ("width", "300")], guess),
            refusal(SET_COLUMN_WIDTH, &[("column", "name"), ("width", guess)], guess),
        ]
    };

    for (case, held) in guesses {
        // Act
        let of_the_held = refusals(held);

        // Assert
        assert!(of_the_held.iter().all(Option::is_some), "case: {case}: {of_the_held:?}");
        assert_eq!(of_the_held, refusals(&"q".repeat(held.len())), "case: {case}");
    }
}

/// Covers LISTCOL-011: what a hostile agent gives the commands in place of a column or a width is refused with a message, which is not one about a
/// permission, and changes neither the columns nor a setting nor the selection, and nothing reaches the client.
#[test]
fn column_commands_when_the_arguments_are_hostile_should_fail_and_change_nothing() {
    // Arrange
    let shell = shell_with_secrets();
    run_by_settings(&shell, MOVE_COLUMN, &[("column", "name")]);
    run_by_settings(&shell, SET_COLUMN_WIDTH, &[("column", "name"), ("width", "300")]);
    let read = || (shell.state(DETAILS_STATE), shell.state("options.settings"), selected_ids(&shell), calls(&shell));
    let before = read();

    for (case, command, arguments) in hostile_column_arguments() {
        // Act
        let outcome = run_by_settings(&shell, command, &borrowed(&arguments));

        // Assert
        let is_refused = matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty());
        assert!(is_refused, "case: {case}: {command} is not refused");
        assert!(!is_any_refusal(&outcome), "case: {case}: {command} is refused for a permission");
        assert!(read() == before, "case: {case}: {command} changed something");
    }
}

/// Covers LISTCOL-012 (with CONTAINERS-103): the state gives the width of every column that is shown, in whole pixels, and null for the one that takes the
/// rest. An agent with Read Container Contents is given the same widths as one without it.
#[test]
fn column_widths_when_a_table_shows_should_be_null_for_the_column_that_takes_the_rest() {
    for (tab, is_about_images, columns, rest) in TABLES {
        // Arrange
        let shell = shell_with_secrets();
        show_table(&shell, tab, is_about_images);

        // Act
        let details = shell.state(DETAILS_STATE);

        // Assert
        let widths = details.get("columnWidths").and_then(Value::as_object).cloned().unwrap_or_default();
        let given: BTreeSet<&str> = widths.keys().map(String::as_str).collect();
        assert_eq!(given, columns.iter().copied().collect(), "{tab}: {details}");
        for (column, width) in &widths {
            assert_eq!((width.is_null(), width.is_u64()), (column == rest, column != rest), "{tab}, {column}: {width}");
        }
        assert_eq!(shell.state_with(&[READ], DETAILS_STATE).get("columnWidths"), details.get("columnWidths"), "{tab}");
    }
}

/// Covers LISTCOL-011, LISTCOL-012 and CONTAINERS-103: while the window is drawn, with everything in it that the user sees, the widths are the same
/// whether a withheld value is short or long. The column of the values has none while it takes the rest; after an agent gave it a width, it has that one.
#[test]
fn column_widths_when_the_window_is_drawn_should_tell_nothing_of_the_withheld_values() {
    // Arrange
    let values = ["1".to_owned(), "wide ".repeat(200)];

    // Act
    let read = values.map(|value| {
        let mut shell = sample_shell();
        print(&shell, "container inspect", container_description(&[format!("SHOP_TOKEN={value}").as_str()]));
        let window = shell.open_window();
        show_details(&shell, "containers.select-container", &[("container", "web-shop")]);
        window.run_until_parked();
        let drawn = shell.state(DETAILS_STATE);
        run_by_settings(&shell, SET_COLUMN_WIDTH, &[("column", "value"), ("width", "120")]);
        window.run_until_parked();
        [drawn, shell.state(DETAILS_STATE)]
    });

    // Assert
    let widths = read.each_ref().map(|states| states.each_ref().map(|state| state.get("columnWidths").cloned()));
    let [of_short, of_long] = &widths;
    for states in &read {
        for (state, value_width) in states.iter().zip([Value::Null, json!(120)]) {
            assert_eq!(text(state, "/withheld"), WITHHELD, "{state}");
            assert_eq!(state.pointer("/columnWidths/value"), Some(&value_width), "{state}");
            assert!(state.pointer("/columnWidths/name").is_some_and(Value::is_u64), "{state}");
        }
    }
    assert_eq!(of_short, of_long);
}
