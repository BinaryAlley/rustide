//! Unit tests for [`AgentPermissions`]: what a feature can register, and what is needed and on.

use std::{collections::BTreeSet, env, fs, rc::Rc};

use gpui::TestAppContext;
use rustide_commands::{
    AgentAccess, AgentConnectionId, AgentPermission, Command, CommandError, CommandId, CommandOrigin, Guarded, PermissionNeed, ReadingNeeds,
};
use rustide_platform::fixtures::{SaveStep, start_whole_file};
use serde_json::Value;

use super::{AgentPermissions, DELETE_FILES, PUSH, READ_PROGRAM_OUTPUT, register_agent_permissions};
use crate::{
    AgentFolders, AgentPermissionEntry, CommandDispatcher, FolderPlace, GroupPlace,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};

/// A permission of a feature that Rustide does not know.
const SEND_MAIL: AgentPermission = AgentPermission { name: "Send Mail", description: "Agents may send mail in your name." };

/// Returns the entry of `permission` in the group `group`, whose setting is `setting`.
const fn entry_of(permission: AgentPermission, group: &'static str, setting: &'static str) -> AgentPermissionEntry {
    AgentPermissionEntry { permission, group, place: GroupPlace::new(100), setting, risk: "send mail in your name" }
}

/// Covers MCPOPTIONS-022 and the edge case of an extension's permission: its group stands below the others, unless it names an existing one.
#[test]
fn register_when_a_feature_adds_a_permission_should_put_it_into_its_group() {
    for (group, before) in [("Mail", Some("Read the Clipboard")), ("Git", None)] {
        // Arrange
        let context = TestAppContext::single();

        // Act
        let registered = context.update(|app| {
            register_agent_permissions(app)?;
            AgentPermissions::register(app, entry_of(SEND_MAIL, group, "mcp.allow-send-mail"))
        });

        // Assert
        assert_eq!(registered, Ok(()), "{group}");
        context.read(|app| {
            let names: Vec<&str> = AgentPermissions::entries(app).iter().map(|entry| entry.permission.name).collect();
            let place = names.iter().position(|name| *name == SEND_MAIL.name).expect("it is in the list");
            match before {
                Some(name) => assert_eq!((names.get(place - 1), names.len()), (Some(&name), place + 1), "{group}"),
                None => assert_eq!(names.get(place + 1), Some(&PUSH.name), "{group}"),
            }
            assert!(!AgentPermissions::is_on(app, &SEND_MAIL), "{group}");
        });
    }
}

/// Covers MCPOPTIONS-051: no permission gets a setting that agents could change, and none is registered twice.
#[test]
fn register_when_the_entry_is_not_allowed_should_refuse_it_and_keep_the_others() {
    let cases = [
        (entry_of(SEND_MAIL, "Mail", "mail.allow-send-mail"), CommandError::UnprotectedPermission { name: SEND_MAIL.name, setting: "mail.allow-send-mail" }),
        (entry_of(SEND_MAIL, "Mail", "mcp.allow-push"), CommandError::DuplicatePermission { name: SEND_MAIL.name }),
        (entry_of(PUSH, "Git", "mcp.allow-push-again"), CommandError::DuplicatePermission { name: PUSH.name }),
    ];
    for (entry, expected) in cases {
        // Arrange
        let context = TestAppContext::single();
        context.update(register_agent_permissions).expect("the names are new");
        let count = context.read(|app| AgentPermissions::entries(app).len());

        // Act
        let registered = context.update(|app| AgentPermissions::register(app, entry));

        // Assert
        assert_eq!(registered, Err(expected));
        assert_eq!(context.read(|app| AgentPermissions::entries(app).len()), count, "{entry:?}");
    }
}

/// Covers MCPOPTIONS-025: only a command that does something makes a permission needed.
#[test]
fn needed_names_when_a_command_is_not_implemented_should_leave_its_permission_out() {
    // Arrange
    let context = TestAppContext::single();
    let command = |id: &'static str, access| Command::new(CommandId::new(id), id).with_agent_access(access);

    // Act
    let needed = context.update(|app| {
        register_agent_permissions(app)?;
        let pushing = command("test.push", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&PUSH)]));
        CommandDispatcher::register_placeholder(app, pushing)?;
        let deleting = command("test.delete", AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DELETE_FILES)]));
        CommandDispatcher::register(app, deleting, Some(Rc::new(|_, _| Ok(()))))?;
        Ok::<_, CommandError>(AgentPermissions::needed_names(app))
    });

    // Assert
    assert_eq!(needed, Ok([DELETE_FILES.name].into()));
}

/// Covers MCPOPTIONS-011 and MCPOPTIONS-046 for a program that looks before it starts: only a file that says exactly true switches MCP on.
#[test]
fn is_mcp_on_in_folder_when_the_file_does_not_say_exactly_true_should_return_false() {
    let cases = [
        (Some("{\"mcp.enabled\": true}"), true),
        (Some("{\"mcp.enabled\": \"true\"}"), false),
        (Some("{\"mcp.enabled\": false}"), false),
        (Some("{\"mcp.enabled\": true"), false),
        (None, false),
    ];
    for (text, expected) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        if let Some(written) = text {
            fs::write(folder.path().join("settings.json"), written).expect("the file can be written");
        }

        // Act
        let is_on = AgentPermissions::is_mcp_on_in_folder(folder.path());

        // Assert
        assert_eq!(is_on, expected, "{text:?}");
    }
}

/// Covers FILECMD-042 and MCPOPTIONS-011: the last choice of the user counts, also when its save was cut off. So MCP that was switched off stays off.
#[test]
fn is_mcp_on_in_folder_when_the_save_of_the_settings_was_cut_off_should_go_by_the_new_ones() {
    for is_on_now in [true, false] {
        for step in [SaveStep::Written, SaveStep::MarkedComplete, SaveStep::NameMissing] {
            // Arrange
            let folder = tempfile::tempdir().expect("a temporary folder can be created");
            let path = folder.path().join("settings.json");
            fs::write(&path, format!("{{\"mcp.enabled\": {}}}", !is_on_now)).expect("the file can be written");
            drop(start_whole_file(&path, format!("{{\"mcp.enabled\": {is_on_now}}}").as_bytes(), step).expect("the save starts"));

            // Act
            let is_on = AgentPermissions::is_mcp_on_in_folder(folder.path());

            // Assert
            assert_eq!(is_on, is_on_now, "{step:?}");
        }
    }
}

/// Covers DEBUGRUN-082: what is kept from agents is withheld from an agent without the permission only, which is told the name of the permission.
#[test]
fn check_reading_when_an_agent_asks_without_the_permission_should_name_it() {
    let (agent, person) = (CommandOrigin::Agent(None), CommandOrigin::User);
    let cases = [(agent, false, false), (agent, true, true), (person, false, true), (CommandOrigin::Rustide, false, true)];
    for (origin, is_on, may_read) in cases {
        // Arrange
        let context = TestAppContext::single();
        context.update(register_agent_permissions).expect("the names are new");
        let names_on = if is_on { BTreeSet::from([READ_PROGRAM_OUTPUT.name]) } else { BTreeSet::new() };

        // Act
        let checked = context
            .update(|app| CommandDispatcher::run_with_permissions(app, origin, names_on, |asked| AgentPermissions::check_reading(asked, &READ_PROGRAM_OUTPUT)));

        // Assert
        assert_eq!(checked.is_ok(), may_read, "{origin:?}, {is_on}");
        assert!(checked.err().is_none_or(|told| told.contains(READ_PROGRAM_OUTPUT.name)), "{origin:?}, {is_on}");
    }
}

/// Covers MCPOPTIONS-025: a permission that keeps something from being read is needed once its feature says so, although no command names it.
#[test]
fn need_for_reading_when_no_command_names_the_permission_should_make_it_needed() {
    // Arrange
    let context = TestAppContext::single();
    let registered = context.update(|app| {
        register_agent_permissions(app)?;
        AgentPermissions::register(app, entry_of(SEND_MAIL, "Mail", "mcp.allow-send-mail"))
    });
    let before = context.read(AgentPermissions::needed_names);

    // Act
    context.update(|app| AgentPermissions::need_for_reading(app, &SEND_MAIL));

    // Assert
    assert_eq!(registered, Ok(()));
    assert_eq!(before, BTreeSet::new());
    assert_eq!(context.read(AgentPermissions::needed_names), [SEND_MAIL.name].into());
    let state = context.read(AgentPermissions::state);
    let shown = state.as_array().into_iter().flatten().find(|permission| permission["name"] == SEND_MAIL.name).cloned();
    assert_eq!(shown.map(|permission| permission["isImplemented"].clone()), Some(Value::Bool(true)));
}

/// Covers DEBUGRUN-082: a guarded value is there for a person, and for an agent only with the permission that it carries; without it the agent gets the words
/// that name the permission. One that needs nothing is there for everybody.
#[test]
fn read_when_a_value_is_guarded_should_give_it_only_to_those_who_may_read_it() {
    let secret = Guarded::new("token7413", Some(&READ_PROGRAM_OUTPUT));
    let open = Guarded::open("Cart");
    let agent = CommandOrigin::Agent(None);
    let cases = [(CommandOrigin::User, false, &secret, true), (agent, false, &secret, false), (agent, true, &secret, true), (agent, false, &open, true)];

    for (origin, is_on, value, expected) in cases {
        // Arrange
        let context = TestAppContext::single();
        let names_on = if is_on { BTreeSet::from([READ_PROGRAM_OUTPUT.name]) } else { BTreeSet::new() };

        // Act
        let (read, checked) = context.update(|app| {
            CommandDispatcher::run_with_permissions(app, origin, names_on, |asked| {
                (AgentPermissions::read(asked, value).copied(), AgentPermissions::check_needs(asked, value.needs()))
            })
        });

        // Assert
        assert_eq!((read.is_ok(), checked.is_ok()), (expected, expected), "{origin:?}, on: {is_on}");
        if let Err(words) = read {
            assert!(words.contains(READ_PROGRAM_OUTPUT.name) && !words.contains("token7413"), "{words}");
        }
    }
}

/// Covers MCPOPTIONS-054: no permission opens what was taken from a file in a closed folder. A person reads it.
#[test]
fn check_needs_when_something_is_from_a_closed_file_should_refuse_every_agent() {
    for (origin, expected) in [(CommandOrigin::User, true), (CommandOrigin::Rustide, true), (CommandOrigin::Agent(None), false)] {
        // Arrange
        let context = TestAppContext::single();
        let needs = ReadingNeeds::of_closed_file().and(Some(&READ_PROGRAM_OUTPUT));

        // Act
        let checked = context.update(|app| {
            let names_on = BTreeSet::from([READ_PROGRAM_OUTPUT.name]);
            CommandDispatcher::run_with_permissions(app, origin, names_on, |asked| AgentPermissions::check_needs(asked, &needs))
        });

        // Assert
        assert_eq!(checked.is_ok(), expected, "{origin:?}");
        assert!(checked.err().is_none_or(|words| words.contains("closed to AI agents")), "{origin:?}");
    }
}

/// Covers NUGET-100: what tells something of a file is read by a person and by the agent that was given its folder, and by no other agent whatever its
/// permissions are.
#[test]
fn check_needs_when_something_is_about_a_file_should_ask_whether_the_reader_may_use_it() {
    let [given, other] = [1, 2].map(AgentConnectionId::new);
    let cases = [(CommandOrigin::User, true), (CommandOrigin::Agent(Some(given)), true), (CommandOrigin::Agent(Some(other)), false)];
    for (origin, expected) in cases {
        // Arrange
        let context = TestAppContext::single();
        let folder = env::temp_dir().join("Elsewhere");
        let needs = ReadingNeeds::of_files([folder.join("Tools.csproj")]).and(Some(&READ_PROGRAM_OUTPUT));

        // Act
        let checked = context.update(|app| {
            AgentFolders::give(app, given, vec![FolderPlace::new(folder)]);
            let names_on = BTreeSet::from([READ_PROGRAM_OUTPUT.name]);
            CommandDispatcher::run_with_permissions(app, origin, names_on, |asked| AgentPermissions::check_needs(asked, &needs))
        });

        // Assert
        assert_eq!(checked.is_ok(), expected, "{origin:?}");
        assert!(checked.err().is_none_or(|words| !words.contains("Tools")), "{origin:?}");
    }
}

/// Covers MCPOPTIONS-043 with MCPOPTIONS-066: what goes on later is stopped for an agent only, and it is told whether a permission or MCP itself is off.
#[test]
fn check_going_on_when_something_is_off_should_stop_an_agent_only_and_say_what() {
    for (is_mcp_on, reason) in [(true, "It needs the permission Push, which is off for AI agents."), (false, "MCP was switched off meanwhile.")] {
        // Arrange
        let context = TestAppContext::single();
        context.update(register_agent_permissions).expect("the names are new");
        context.update(|app| switch_mcp(app, is_mcp_on));

        // Act
        let [agent, person, rustide] = [CommandOrigin::Agent(None), CommandOrigin::User, CommandOrigin::Rustide]
            .map(|origin| context.update(|app| CommandDispatcher::run_for(app, origin, |asked| AgentPermissions::check_going_on(asked, &[&PUSH]))));

        // Assert
        assert!(agent.as_ref().is_err_and(|told| told.starts_with("This did not run.") && told.contains(reason)), "MCP on: {is_mcp_on}: {agent:?}");
        assert_eq!((person, rustide), (Ok(()), Ok(())), "MCP on: {is_mcp_on}");
    }
}

/// Whether MCP is on, the names of the permissions that are on, those that are needed, and what an agent is told, if it is refused.
type WaitingCase = (bool, &'static [&'static str], &'static [&'static AgentPermission], Option<&'static str>);

/// Covers MCPOPTIONS-041 and MCPOPTIONS-043: what an agent asked for and what waited since begins only while MCP is on and the permissions are, and otherwise
/// the agent is told which of them is off.
#[test]
fn check_waiting_when_something_was_switched_off_should_say_what() {
    let cases: [WaitingCase; 5] = [
        (true, &[], &[], None),
        (true, &[PUSH.name], &[&PUSH], None),
        (true, &[PUSH.name], &[&PUSH, &DELETE_FILES], Some("It needs the permission Delete Files, which is off for AI agents.")),
        (false, &[], &[], Some("This did not run. MCP was switched off meanwhile.")),
        (false, &[PUSH.name], &[&PUSH], Some("This did not run. MCP was switched off meanwhile.")),
    ];
    for (is_mcp_on, names_on, needs, expected) in cases {
        // Arrange
        let context = TestAppContext::single();
        context.update(register_agent_permissions).expect("the names are new");
        context.update(|app| {
            switch_mcp(app, is_mcp_on);
            switch_agent_permissions_on(app, names_on);
        });

        // Act
        let checked = context.read(|app| AgentPermissions::check_waiting(app, needs));

        // Assert
        let told = checked.err();
        assert_eq!(told.is_some(), expected.is_some(), "MCP on: {is_mcp_on}, {names_on:?}: {told:?}");
        assert!(expected.is_none_or(|words| told.as_ref().is_some_and(|text| text.contains(words))), "MCP on: {is_mcp_on}, {names_on:?}: {told:?}");
    }
}
