//! Hostile-input tests for what an agent may do with the settings of a breakpoint: its conditions, its message, whether it is switched off once hit, and the
//! breakpoint that it waits for (specs/debugger/breakpoints.md, BREAKPOINT-080, BREAKPOINT-086 to BREAKPOINT-089, with ADR 0006 and AGENTS.md rule 63). They
//! were written from the specification by a test author (AGENTS.md rule 48), while the four commands were for the user only: those that run one wait for the
//! commands to be opened to agents.

use std::fs;

use rustide_commands::{AgentAccess, AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_testkit::link_folder;
use rustide_user_interface::{AgentFolders, FolderPlace, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::{
    breakpoint_limits_shell::{
        ACTION, BreakpointLimitsShell, BreakpointSetting, CONDITIONS, DEPENDENCY, EXPRESSION, MESSAGE, OKAPI, ONCE_HIT, PIER, RUNS_CODE, RUNS_NOTHING, SECRET,
        WINDOW, ZEBRA, needs_run_programs,
    },
    breakpoints_and_agents::{NO_FILES_OF_THIS_COMPUTER, RELATIVE_WAYS_OUT},
    debug_limits_shell::{
        AGENT, BREAKPOINTS, INSIDE_TEXT, MISSING, OUTSIDE, OUTSIDE_LINE, OUTSIDE_REFUSAL, REFUSED, RUN_PROGRAMS_ALONE, failure, holds_number, is_done,
        whole_spellings,
    },
    edit_shell::told_by,
};

/// The four commands.
const ALL: [&str; 4] = [CONDITIONS, ACTION, ONCE_HIT, DEPENDENCY];

/// Run Programs alone.
const PERMITTED: &[&str] = &[RUN_PROGRAMS.name];

/// The greatest number of characters of an expression and of a message (BREAKPOINT-080).
const MOST_CHARACTERS: usize = 4_096;

/// What an agent is told when what a breakpoint waits for depends on a breakpoint that the agent may not use (BREAKPOINT-088).
const ONLY_THE_USER: &str = "Only the user can change what this breakpoint waits for.";

/// Texts that hold the secret word and a character that ends a line or controls something.
const CONTROLLING: [&str; 11] = [
    "walrus\nCount",
    "walrus\rCount",
    "walrus\r\nCount",
    "walrus\0Count",
    "walrus\tCount",
    "walrus\u{1b}[2JCount",
    "walrus\u{7f}Count",
    "walrus\u{85}Count",
    "walrus\u{2028}Count",
    "walrus\u{2029}Count",
    "walrusCount\n",
];

/// Arguments that make no sense, each with its command (BREAKPOINT-080, BREAKPOINT-084, BREAKPOINT-087). Where a part would make sense by itself, nothing of it
/// may be taken.
const NONSENSE: [BreakpointSetting; 16] = [
    (CONDITIONS, &[("expression", "")]),
    (CONDITIONS, &[("expression", "walrusCount"), ("when", "sometimes walrus")]),
    (CONDITIONS, &[("when", "hasChanged")]),
    (CONDITIONS, &[("hits", "equal")]),
    (CONDITIONS, &[("count", "3")]),
    (CONDITIONS, &[("expression", "walrusCount"), ("hits", "walrus"), ("count", "3")]),
    (CONDITIONS, &[("expression", "walrusCount"), ("hits", "equal"), ("count", "0")]),
    (CONDITIONS, &[("hits", "equal"), ("count", "-1")]),
    (CONDITIONS, &[("hits", "equal"), ("count", "99999999999999999999999999")]),
    (ACTION, &[("message", "{walrus")]),
    (ACTION, &[("message", "walrus}")]),
    (ACTION, &[("message", "walrus {}")]),
    (ACTION, &[("message", "walrus $ADDRESS")]),
    (ACTION, &[("message", "walrus"), ("continue", "walrus")]),
    (ACTION, &[("continue", "false")]),
    (ONCE_HIT, &[("on", "walrus")]),
];

/// Returns what the person's state has of the settings of the breakpoint at the line `line` of the file at `place`, without what every breakpoint has.
fn settings_of(shell: &BreakpointLimitsShell, place: &str, line: u64) -> Value {
    let mut entry = shell.entry(place, line);
    if let Some(fields) = entry.as_object_mut() {
        fields.retain(|name, _| ["expression", "when", "hitCondition", "message", "continue", "isDisabledOnceHit", "waitsFor"].contains(&name.as_str()));
    }
    entry
}

/// Returns the outcome of a command that names a file outside the folders of an agent, as it is told.
fn told_of_a_file_outside() -> String {
    told_by(&CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() })
}

/// Covers BREAKPOINT-087, BREAKPOINT-088 and ADR 0006, points 2 and 8: the commands for conditions and for the action always need Run Programs, and what the
/// other two need depends on the breakpoint. All take a file and a line and what they are about.
#[test]
fn create_when_called_should_register_the_commands_for_settings_with_what_an_agent_needs() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    let cases = [
        (CONDITIONS, true, &["expression", "when", "hits", "count"][..]),
        (ACTION, true, &["message", "continue"]),
        (ONCE_HIT, false, &["on"]),
        (DEPENDENCY, false, &["awaitedFile", "awaitedLine"]),
    ];

    for (id, always_needs_it, own_parameters) in cases {
        // Act
        let registration = shell.registration(id);

        // Assert
        let (access, parameters) = registration.unwrap_or_else(|| panic!("{id} is not registered"));
        let is_what_it_needs = if always_needs_it { access == RUN_PROGRAMS_ALONE } else { matches!(access, AgentAccess::DependsOnState { .. }) };
        assert!(is_what_it_needs, "{id} is registered as {access:?}");
        assert!(["file", "line"].iter().chain(own_parameters).all(|name| parameters.contains(name)), "{id} takes {parameters:?}");
    }
}

/// Covers BREAKPOINT-052, BREAKPOINT-088 and ADR 0006, points 2 and 3: with every permission but Run Programs, an agent neither sets nor clears conditions and
/// messages, whatever the breakpoint has and whether it is on, nor where there is none, nor with arguments that make no sense: the check of the permission
/// comes first. Nothing changes.
#[test]
fn run_when_an_agent_may_not_run_programs_should_refuse_conditions_and_messages() {
    for (settings, is_on) in [(&[][..], true), (&[EXPRESSION][..], true), (&[MESSAGE][..], false), (&RUNS_NOTHING[..], false)] {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        shell.put(PIER, 5, settings).expect("a person sets the breakpoint");
        if !is_on {
            shell.prepare_at("debug.disable-breakpoint", PIER, 5, &[]).expect("a person switches it off");
        }
        let others = shell.every_other_permission();
        let before = shell.kept();
        let clearing: [BreakpointSetting; 2] = [(CONDITIONS, &[]), (ACTION, &[])];
        let nonsense = NONSENSE.into_iter().filter(|(id, _)| *id != ONCE_HIT);

        for (id, pairs) in RUNS_CODE.into_iter().chain([RUNS_NOTHING[0]]).chain(clearing).chain(nonsense) {
            for line in [5, 6] {
                for permissions in [&[][..], &others] {
                    // Act
                    let outcome = shell.run_at_as_an_agent(permissions, id, (PIER, line), pairs);

                    // Assert
                    assert_eq!(told_by(&outcome), told_by(&needs_run_programs()), "{settings:?}, {id} {pairs:?} at {line} with {permissions:?}");
                    assert_eq!(shell.kept(), before, "{settings:?}, {id} {pairs:?} at {line} with {permissions:?}: something changed");
                }
            }
        }
    }
}

/// Covers BREAKPOINT-087, BREAKPOINT-088 and BREAKPOINT-089: with Run Programs alone an agent sets and clears conditions and messages, reads them in the state,
/// and no permission is on afterwards.
#[test]
fn run_when_an_agent_may_run_programs_should_set_and_clear_conditions_and_messages() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    shell.put(PIER, 5, &[]).expect("a person sets the breakpoint");
    let cases: [(BreakpointSetting, Value); 4] = [
        (EXPRESSION, json!({"expression": "walrusCount == 3", "when": "isTrue"})),
        (
            (CONDITIONS, &[("expression", "walrusCount"), ("when", "hasChanged"), ("hits", "atLeast"), ("count", "2")]),
            json!({"expression": "walrusCount", "when": "hasChanged", "hitCondition": {"hits": "atLeast", "count": 2}}),
        ),
        (MESSAGE, json!({"message": "a walrus {walrusCount}", "continue": true})),
        ((ACTION, &[("message", "a walrus"), ("continue", "false")]), json!({"message": "a walrus", "continue": false})),
    ];

    for ((id, pairs), expected) in cases {
        // Act
        let setting = shell.run_at_as_an_agent(PERMITTED, id, (PIER, 5), pairs);
        let (set, read) = (settings_of(&shell, PIER, 5), shell.entry_for(AGENT, PIER, 5));
        let entry = shell.entry(PIER, 5);
        let clearing = shell.run_at_as_an_agent(PERMITTED, id, (PIER, 5), &[]);

        // Assert
        assert!(is_done(&setting) && is_done(&clearing), "{id} {pairs:?}: {}, {}", told_by(&setting), told_by(&clearing));
        assert_eq!(set, expected, "{id} {pairs:?}");
        assert_eq!(read, entry, "{id} {pairs:?}: what the agent reads");
        assert_eq!(settings_of(&shell, PIER, 5), json!({}), "{id} {pairs:?}: cleared");
        assert_eq!(shell.permissions_on(), Vec::<&str>::new(), "{id} {pairs:?}");
    }
}

/// Covers BREAKPOINT-088: whether a breakpoint is switched off once hit and which one it waits for, an agent changes without a permission when the breakpoint
/// has neither an expression nor a message. That the awaited one has does not matter, because only the waiting one changes.
#[test]
fn run_when_a_breakpoint_runs_nothing_should_let_an_agent_change_the_other_settings_without_a_permission() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    shell.put(PIER, 5, &[RUNS_NOTHING[0]]).expect("a person sets the breakpoint");
    shell.put(PIER, 6, &[]).expect("a person sets the awaited breakpoint");
    let inside = shell.inside();
    let waiting = [("awaitedFile", inside.as_str()), ("awaitedLine", "6")];
    let steps = [
        (ONCE_HIT, &[("on", "true")][..], "isDisabledOnceHit", json!(true)),
        (ONCE_HIT, &[], "isDisabledOnceHit", Value::Null),
        (DEPENDENCY, &waiting, "waitsFor", json!({"file": inside, "line": 6})),
        (DEPENDENCY, &[], "waitsFor", Value::Null),
    ];

    for (id, pairs, field, expected) in steps {
        // Act
        let outcome = shell.run_at_as_an_agent(&[], id, (PIER, 5), pairs);

        // Assert
        assert!(is_done(&outcome), "{id} {pairs:?}: {}", told_by(&outcome));
        let entry = shell.entry(PIER, 5);
        assert_eq!(entry.get(field).cloned().unwrap_or_default(), expected, "{id} {pairs:?}: {entry}");
        assert_eq!(shell.entry_for(AGENT, PIER, 5), entry, "{id} {pairs:?}: what the agent reads");
    }
}

/// Covers BREAKPOINT-088: the same two settings need Run Programs when the breakpoint has an expression or a message, also when it is off, and also to clear
/// them. With the permission they change and the expression or message stays.
#[test]
fn run_when_a_breakpoint_runs_code_should_need_run_programs_for_the_other_settings() {
    for (setting, is_on) in [(EXPRESSION, true), (EXPRESSION, false), (MESSAGE, true), (MESSAGE, false)] {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        shell.put(PIER, 6, &[]).expect("a person sets the awaited breakpoint");
        shell.put(PIER, 7, &[]).expect("a person sets another breakpoint");
        shell.put(PIER, 5, &[setting, (ONCE_HIT, &[("on", "true")])]).expect("a person sets the breakpoint");
        shell.let_wait((PIER, 5), (PIER, 6)).expect("a person lets it wait");
        if !is_on {
            shell.prepare_at("debug.disable-breakpoint", PIER, 5, &[]).expect("a person switches it off");
        }
        let others = shell.every_other_permission();
        let inside = shell.inside();
        let waiting = [("awaitedFile", inside.as_str()), ("awaitedLine", "7")];
        let before = shell.kept();
        let changes = [(ONCE_HIT, &[("on", "false")][..], "isDisabledOnceHit"), (DEPENDENCY, &waiting, "waitsFor"), (DEPENDENCY, &[], "waitsFor")];

        for (id, pairs, field) in changes {
            for permissions in [&[][..], &others] {
                // Act
                let outcome = shell.run_at_as_an_agent(permissions, id, (PIER, 5), pairs);

                // Assert
                assert_eq!(told_by(&outcome), told_by(&needs_run_programs()), "{setting:?}, on: {is_on}, {id} {pairs:?} with {permissions:?}");
                assert_eq!(shell.kept(), before, "{setting:?}, on: {is_on}, {id} {pairs:?} with {permissions:?}: something changed");
            }
            let entry = shell.entry(PIER, 5);
            let permitted = shell.run_at_as_an_agent(PERMITTED, id, (PIER, 5), pairs);
            let afterwards = shell.entry(PIER, 5);
            assert!(is_done(&permitted), "{setting:?}, on: {is_on}, {id} {pairs:?}: {}", told_by(&permitted));
            assert_ne!(afterwards.get(field), entry.get(field), "{setting:?}, on: {is_on}, {id} {pairs:?}");
            assert!(afterwards.to_string().contains(SECRET), "{setting:?}, on: {is_on}, {id} {pairs:?}: {afterwards}");
            shell.prepare_at(ONCE_HIT, PIER, 5, &[("on", "true")]).expect("a person sets it again");
            shell.let_wait((PIER, 5), (PIER, 6)).expect("a person lets it wait again");
        }
    }
}

/// Covers BREAKPOINT-055, BREAKPOINT-088 and MCPOPTIONS-059 for the breakpoint that is changed: outside its folders an agent is refused in the same words by
/// each of the four commands, however it writes the path, whether there is a breakpoint, whatever that has, and whether there is even a file. Nothing changes.
#[test]
fn run_when_an_agent_changes_a_breakpoint_outside_its_folders_should_refuse_it_in_the_same_words() {
    for settings in [None, Some(&[][..]), Some(&[EXPRESSION, MESSAGE][..])] {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        let (every_permission, inside, line) = (shell.every_permission(), shell.inside(), OUTSIDE_LINE.to_string());
        shell.put(PIER, 5, &[]).expect("a person sets a breakpoint");
        if let Some(settings) = settings {
            shell.put(ZEBRA, OUTSIDE_LINE, settings).expect("a person sets the breakpoint outside");
        }
        let before = shell.kept();
        let waiting = [("awaitedFile", inside.as_str()), ("awaitedLine", "5")];
        let changes = [EXPRESSION, (CONDITIONS, &[]), MESSAGE, (ACTION, &[]), (ONCE_HIT, &[("on", "true")]), (ONCE_HIT, &[]), (DEPENDENCY, &[])];

        for name in [OUTSIDE, MISSING] {
            for path in whole_spellings(&shell.path(""), name) {
                for (id, more) in changes.iter().copied().chain([(DEPENDENCY, &waiting[..])]) {
                    let pairs: Vec<(&str, &str)> = [("file", path.as_str()), ("line", line.as_str())].into_iter().chain(more.iter().copied()).collect();

                    // Act
                    let outcome = shell.run_as_an_agent(&every_permission, id, &pairs);

                    // Assert
                    assert_eq!(told_by(&outcome), told_of_a_file_outside(), "{settings:?}, {id} {more:?} {path}");
                }
                assert_eq!(shell.kept(), before, "{settings:?}, {path}: something changed");
            }
        }
    }
}

/// Covers BREAKPOINT-055, BREAKPOINT-088 and MCPOPTIONS-059 for the breakpoint that is waited for: an awaited file outside its folders is refused to an agent
/// in the same words, however it writes the path, whether there is a breakpoint or even a file. Nothing changes.
#[test]
fn run_when_an_agent_awaits_a_breakpoint_outside_its_folders_should_refuse_it_in_the_same_words() {
    for is_there in [false, true] {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        let every_permission = shell.every_permission();
        shell.put(PIER, 5, &[]).expect("a person sets a breakpoint");
        if is_there {
            shell.put(ZEBRA, OUTSIDE_LINE, &[EXPRESSION]).expect("a person sets the breakpoint outside");
        }
        let before = shell.kept();

        for name in [OUTSIDE, MISSING] {
            for path in whole_spellings(&shell.path(""), name) {
                for permissions in [&[][..], &every_permission] {
                    // Act
                    let pairs = [("awaitedFile", path.as_str()), ("awaitedLine", "937")];
                    let outcome = shell.run_at_as_an_agent(permissions, DEPENDENCY, (PIER, 5), &pairs);

                    // Assert
                    assert_eq!(told_by(&outcome), told_of_a_file_outside(), "there: {is_there}, {path} with {permissions:?}");
                    assert_eq!(shell.kept(), before, "there: {is_there}, {path} with {permissions:?}: something changed");
                }
            }
        }
    }
}

/// Covers BREAKPOINT-055, BREAKPOINT-088 and MCPOPTIONS-059 for awaited files that only the disk or the system can tell to be outside: over a link, by a
/// relative way out, a device, a pipe and another computer. Each is refused, alike whether the file exists, and nothing changes.
#[test]
fn run_when_an_agent_awaits_a_breakpoint_by_a_hidden_way_out_should_refuse_it_alike() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    let every_permission = shell.every_permission();
    link_folder(&shell.path("elsewhere"), &shell.path("work/link")).expect("the folder can be linked");
    shell.put(PIER, 5, &[]).expect("a person sets a breakpoint");
    shell.put(ZEBRA, OUTSIDE_LINE, &[]).expect("a person sets the breakpoint outside");
    let before = shell.kept();
    let run = |path: &str| {
        let outcome = shell.run_at_as_an_agent(&every_permission, DEPENDENCY, (PIER, 5), &[("awaitedFile", path), ("awaitedLine", "937")]);
        assert_eq!(shell.kept(), before, "{path}: something changed");
        outcome
    };
    let link = shell.argument("work/link/");
    let mut ways: Vec<String> = RELATIVE_WAYS_OUT.into_iter().map(str::to_owned).chain([link]).collect();
    if cfg!(windows) {
        ways.extend(RELATIVE_WAYS_OUT.map(|way| way.replace('/', "\\")));
    }

    for way in ways {
        // Act
        let [existing, missing] = [OUTSIDE, MISSING].map(|name| run(&format!("{way}{name}")));

        // Assert
        let message = failure(&existing);
        assert!(!message.is_empty() && !message.contains("Only the user"), "{way}: {}", told_by(&existing));
        assert!(!message.contains(OUTSIDE) && !message.contains("elsewhere"), "{way}: {message}");
        assert_eq!(told_by(&missing), told_by(&existing), "{way}: the words tell whether the file exists");
    }
    for path in NO_FILES_OF_THIS_COMPUTER {
        let outcome = run(path);
        let message = failure(&outcome);
        assert!(message.starts_with(REFUSED) && !message.contains("Only the user"), "{path}: {}", told_by(&outcome));
    }
}

/// Covers BREAKPOINT-055 and BREAKPOINT-088 without a place: at the caret of a document from outside its folders, which a person has open, none of the four
/// commands runs for an agent. At the caret of a document inside they do.
#[test]
fn run_when_an_agent_names_no_place_should_change_only_a_breakpoint_that_it_may_use() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    shell.put(ZEBRA, OUTSIDE_LINE, &[]).expect("a person sets the breakpoint outside");
    shell.put(PIER, 5, &[]).expect("a person sets the breakpoint");
    let outside_text = fs::read_to_string(shell.path(ZEBRA)).expect("the file is there");
    let inside = shell.inside();
    let waiting = [("awaitedFile", inside.as_str()), ("awaitedLine", "5")];
    let once_hit = [("on", "true")];
    let carets = [(ZEBRA, outside_text.find("Vanish")), (PIER, INSIDE_TEXT.find("Lift"))];

    for (place, caret) in carets {
        let offset = caret.expect("the text has the statement").to_string();
        shell.prepare("file.open-file", &[("path", &shell.argument(place))]).expect("a person opens the file");
        shell.prepare("editor.set-selection", &[("anchor", &offset)]).expect("a person puts the caret there");
        let before = shell.kept();
        for (id, pairs) in [EXPRESSION, MESSAGE, (ONCE_HIT, &once_hit), (DEPENDENCY, &waiting)] {
            // Act
            let outcome = shell.run_as_an_agent(PERMITTED, id, pairs);

            // Assert
            if place == ZEBRA {
                assert_eq!(told_by(&outcome), told_of_a_file_outside(), "{id}");
                assert_eq!(shell.kept(), before, "{id}: something changed");
            } else if id != DEPENDENCY {
                assert!(is_done(&outcome), "{id}: {}", told_by(&outcome));
            }
        }
    }
    assert!(settings_of(&shell, PIER, 5).to_string().contains(SECRET), "{}", shell.entry(PIER, 5));
}

/// Covers MCPOPTIONS-059 and BREAKPOINT-088: the agent whose connection was given the folder lets a breakpoint wait for one there and reads that it does.
/// Another connection may neither do so nor learn of it.
#[test]
fn run_when_a_connection_was_given_the_folder_of_the_awaited_file_should_let_only_its_agent_use_it() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    shell.put(PIER, 5, &[]).expect("a person sets the breakpoint");
    shell.put(ZEBRA, OUTSIDE_LINE, &[]).expect("a person sets the awaited breakpoint");
    let [given, other] = [1, 2].map(|number| CommandOrigin::Agent(Some(AgentConnectionId::new(number))));
    let folder = FolderPlace::new(shell.path("elsewhere")).follow();
    shell.context.update(|app| AgentFolders::give(app, AgentConnectionId::new(1), vec![folder]));
    let (inside, outside) = (shell.inside(), shell.outside());
    let pairs = [("file", inside.as_str()), ("line", "5"), ("awaitedFile", outside.as_str()), ("awaitedLine", "937")];

    // Act
    let refused = shell.run_for(other, &[], DEPENDENCY, &pairs);
    let after_the_refusal = shell.entry(PIER, 5);
    let outcome = shell.run_for(given, &[], DEPENDENCY, &pairs);

    // Assert
    assert_eq!(told_by(&refused), told_of_a_file_outside());
    assert_eq!(after_the_refusal.get("waitsFor"), None);
    assert!(is_done(&outcome), "{}", told_by(&outcome));
    let awaited = json!({"file": outside, "line": OUTSIDE_LINE});
    assert_eq!(shell.entry_for(given, PIER, 5).get("waitsFor"), Some(&awaited));
    assert_eq!(shell.entry_for(other, PIER, 5).get("waitsFor"), None);
}

/// Covers BREAKPOINT-080 and BREAKPOINT-088: an expression and a message of the greatest length are taken from an agent as they are, whatever their characters,
/// and one character more is refused.
#[test]
fn run_when_a_text_of_an_agent_is_as_long_as_allowed_should_take_it_and_refuse_a_longer_one() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    shell.put(PIER, 5, &[]).expect("a person sets the breakpoint");

    for (id, name) in [(CONDITIONS, "expression"), (ACTION, "message")] {
        for character in ["w", "é", "\u{1D11E}"] {
            let longest = character.repeat(MOST_CHARACTERS);

            // Act
            let taking = shell.run_at_as_an_agent(PERMITTED, id, (PIER, 5), &[(name, &longest)]);
            let before = shell.kept();
            let refusals =
                [MOST_CHARACTERS + 1, 1_000_000].map(|count| shell.run_at_as_an_agent(PERMITTED, id, (PIER, 5), &[(name, &character.repeat(count))]));

            // Assert
            assert!(is_done(&taking), "{name} of {character:?}: {}", told_by(&taking));
            assert!(shell.entry(PIER, 5).get(name) == Some(&json!(longest)), "{name} of {character:?} is not as it was given");
            for refusal in refusals {
                let message = failure(&refusal);
                assert!(!message.is_empty() && !message.contains(&character.repeat(20)), "{name} of {character:?}: {}", told_by(&refusal));
            }
            assert!(shell.kept() == before, "{name} of {character:?}: something changed");
        }
    }
}

/// Covers BREAKPOINT-080, BREAKPOINT-084, BREAKPOINT-087 and BREAKPOINT-088: control characters, ends of lines and everything else that makes no sense is
/// refused to an agent too, with a reason that repeats neither a text nor the name of the file. Nothing changes, also when a part of the arguments makes sense.
#[test]
fn run_when_the_arguments_of_an_agent_make_no_sense_should_say_so_and_change_nothing() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    shell.put(PIER, 5, &[(CONDITIONS, &[("expression", "isFull")]), (ACTION, &[("message", "full")])]).expect("a person sets the breakpoint");
    let before = shell.kept();
    let controlling = CONTROLLING.into_iter().flat_map(|text| [(CONDITIONS, vec![("expression", text)]), (ACTION, vec![("message", text)])]);
    let cases = controlling.chain(NONSENSE.into_iter().map(|(id, pairs)| (id, pairs.to_vec())));

    for (id, pairs) in cases {
        // Act
        let outcome = shell.run_at_as_an_agent(PERMITTED, id, (PIER, 5), &pairs);

        // Assert
        let said = shell.said(&outcome);
        assert!(!failure(&outcome).is_empty() && !said.contains("Only the user"), "{id} {pairs:?}: {said}");
        assert!(!said.contains(SECRET) && !said.contains("Pier"), "{id} {pairs:?}: {said}");
        assert_eq!(shell.kept(), before, "{id} {pairs:?}: something changed");
    }
}

/// Covers BREAKPOINT-086 and BREAKPOINT-088: an agent cannot make a circle of breakpoints that wait for each other: neither of one, nor of two, nor of three.
/// What makes no circle works.
#[test]
fn run_when_an_agent_would_make_breakpoints_wait_in_a_circle_should_refuse_it() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    for line in [5, 6, 7] {
        shell.put(PIER, line, &[]).expect("a person sets the breakpoint");
    }
    let inside = shell.inside();
    let wait = |line: u64, awaited: &str| shell.run_at_as_an_agent(&[], DEPENDENCY, (PIER, line), &[("awaitedFile", &inside), ("awaitedLine", awaited)]);

    for (line, awaited, is_a_circle) in [(5, "5", true), (5, "6", false), (6, "5", true), (6, "7", false), (7, "5", true), (7, "6", true), (7, "7", true)] {
        let before = shell.kept();

        // Act
        let outcome = wait(line, awaited);

        // Assert
        let said = shell.said(&outcome);
        assert_eq!(is_done(&outcome), !is_a_circle, "{line} waits for {awaited}: {said}");
        if is_a_circle {
            assert!(!failure(&outcome).is_empty() && !said.contains("Only the user") && !said.contains("Pier"), "{line} waits for {awaited}: {said}");
            assert_eq!(shell.kept(), before, "{line} waits for {awaited}: something changed");
        }
    }
}

/// Covers BREAKPOINT-086, BREAKPOINT-087 and BREAKPOINT-088: a circle that goes through a breakpoint outside the folders of an agent is none that it can make
/// either. It is told so in the words of the specification, which name neither that breakpoint nor its file, and nothing changes.
#[test]
fn run_when_a_circle_would_go_through_a_breakpoint_outside_should_refuse_it_without_naming_that() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    for (place, line) in [(PIER, 5), (PIER, 6), (ZEBRA, OUTSIDE_LINE)] {
        shell.put(place, line, &[]).expect("a person sets the breakpoint");
    }
    shell.let_wait((PIER, 5), (ZEBRA, OUTSIDE_LINE)).expect("a person lets it wait");
    shell.let_wait((ZEBRA, OUTSIDE_LINE), (PIER, 6)).expect("a person lets it wait");
    let before = shell.kept();

    // Act
    let outcome = shell.run_at_as_an_agent(&[], DEPENDENCY, (PIER, 6), &[("awaitedFile", &shell.inside()), ("awaitedLine", "5")]);

    // Assert
    let said = shell.said(&outcome);
    assert_eq!(failure(&outcome), ONLY_THE_USER, "{said}");
    assert!(!said.contains(OUTSIDE) && !said.contains("937") && !said.contains("elsewhere"), "{said}");
    assert_eq!(shell.kept(), before, "something changed");
}

/// Covers BREAKPOINT-086, BREAKPOINT-087 and BREAKPOINT-088: when a breakpoint waits for one outside the folders of an agent, the agent neither clears that nor
/// lets it wait for another one, whatever it may do. It is told so in the same words as for a circle, which name nothing, and nothing changes. Once the user
/// has cleared it, the agent may let the breakpoint wait.
#[test]
fn run_when_a_breakpoint_waits_for_one_outside_should_refuse_an_agent_to_clear_or_change_that() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    for line in [5, 6] {
        shell.put(PIER, line, &[]).expect("a person sets the breakpoint");
    }
    shell.put(ZEBRA, OUTSIDE_LINE, &[EXPRESSION, MESSAGE]).expect("a person sets the breakpoint outside");
    shell.let_wait((PIER, 5), (ZEBRA, OUTSIDE_LINE)).expect("a person lets one wait for the other");
    let (inside, every_permission) = (shell.inside(), shell.every_permission());
    let waiting = [("awaitedFile", inside.as_str()), ("awaitedLine", "6")];
    let before = shell.kept();

    for pairs in [&[][..], &waiting] {
        for permissions in [&[][..], &every_permission] {
            // Act
            let outcome = shell.run_at_as_an_agent(permissions, DEPENDENCY, (PIER, 5), pairs);

            // Assert
            let said = shell.said(&outcome);
            assert_eq!(failure(&outcome), ONLY_THE_USER, "{pairs:?} with {permissions:?}: {said}");
            assert!(![OUTSIDE, "937", "elsewhere", SECRET].iter().any(|word| said.contains(word)), "{pairs:?} with {permissions:?}: {said}");
            assert_eq!(shell.kept(), before, "{pairs:?} with {permissions:?}: something changed");
        }
    }
    shell.prepare_at(DEPENDENCY, PIER, 5, &[]).expect("a person clears it");
    let afterwards = shell.run_at_as_an_agent(&[], DEPENDENCY, (PIER, 5), &waiting);
    assert!(is_done(&afterwards), "{}", told_by(&afterwards));
}

/// Covers BREAKPOINT-055 and BREAKPOINT-088, "The refusal about a file comes before the one about a permission": without Run Programs an agent is told of a
/// file outside its folders, and not that it needs the permission, by the two commands that need it only for some breakpoints, also for the breakpoint
/// that is waited for. Nothing changes.
#[test]
fn run_when_a_breakpoint_outside_would_need_run_programs_should_refuse_an_agent_for_the_file() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    shell.put(PIER, 5, &[EXPRESSION]).expect("a person sets the breakpoint");
    shell.put(ZEBRA, OUTSIDE_LINE, &[EXPRESSION, MESSAGE]).expect("a person sets the breakpoint outside");
    let (inside, others) = (shell.inside(), shell.every_other_permission());
    let waiting = [("awaitedFile", inside.as_str()), ("awaitedLine", "5")];
    let changes = [(ONCE_HIT, &[("on", "true")][..]), (ONCE_HIT, &[]), (DEPENDENCY, &[]), (DEPENDENCY, &waiting)];
    let before = shell.kept();

    for permissions in [&[][..], &others] {
        for place in [ZEBRA, OKAPI] {
            for (id, pairs) in changes {
                // Act
                let outcome = shell.run_at_as_an_agent(permissions, id, (place, OUTSIDE_LINE), pairs);

                // Assert
                assert_eq!(told_by(&outcome), told_of_a_file_outside(), "{id} {pairs:?} at {place} with {permissions:?}");
                assert_eq!(shell.kept(), before, "{id} {pairs:?} at {place} with {permissions:?}: something changed");
            }
            let awaited = shell.argument(place);
            let outcome = shell.run_at_as_an_agent(permissions, DEPENDENCY, (PIER, 5), &[("awaitedFile", &awaited), ("awaitedLine", "937")]);
            assert_eq!(told_by(&outcome), told_of_a_file_outside(), "awaiting {place} with {permissions:?}");
            assert_eq!(shell.kept(), before, "awaiting {place} with {permissions:?}: something changed");
        }
    }
}

/// Covers BREAKPOINT-053, BREAKPOINT-087 and BREAKPOINT-088: a line without a breakpoint is refused to an agent, as the one that is changed and as the one that
/// is waited for, also in a file of its folders that does not exist.
#[test]
fn run_when_there_is_no_breakpoint_should_refuse_an_agent_and_name_no_file() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    shell.put(PIER, 5, &[]).expect("a person sets the breakpoint");
    let (inside, missing) = (shell.inside(), shell.argument("work/Okapi.cs"));
    let before = shell.kept();
    let awaiting = [("awaitedFile", inside.as_str()), ("awaitedLine", "7")];
    let awaiting_missing = [("awaitedFile", missing.as_str()), ("awaitedLine", "5")];
    let only_a_file = [("awaitedFile", inside.as_str())];
    let cases = [
        (CONDITIONS, 6, EXPRESSION.1),
        (ACTION, 6, MESSAGE.1),
        (ONCE_HIT, 6, &[("on", "true")]),
        (DEPENDENCY, 6, &[]),
        (DEPENDENCY, 5, &awaiting),
        (DEPENDENCY, 5, &awaiting_missing),
        (DEPENDENCY, 5, &only_a_file),
        (DEPENDENCY, 5, &[("awaitedLine", "5")]),
        (DEPENDENCY, 5, &[("awaitedFile", ""), ("awaitedLine", "5")]),
    ];

    for (id, line, pairs) in cases {
        // Act
        let outcome = shell.run_at_as_an_agent(PERMITTED, id, (PIER, line), pairs);

        // Assert
        let said = shell.said(&outcome);
        assert!(!failure(&outcome).is_empty() && !said.contains("Only the user"), "{id} at {line} {pairs:?}: {said}");
        assert!(![SECRET, "Pier.cs", MISSING].iter().any(|word| said.contains(word)), "{id} at {line} {pairs:?}: {said}");
        assert_eq!(shell.kept(), before, "{id} at {line} {pairs:?}: something changed");
    }
}

/// Covers BREAKPOINT-055, BREAKPOINT-076, BREAKPOINT-087 and BREAKPOINT-089: of a breakpoint outside its folders with an expression and a message, and of one
/// inside that waits for it, no state tells an agent the expression, the message, the file or the line, whatever it tried before. The person sees them.
#[test]
fn state_when_a_breakpoint_outside_has_settings_should_tell_an_agent_nothing_of_them() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    shell.put(PIER, 5, &[]).expect("a person sets the breakpoint");
    shell.put(ZEBRA, OUTSIDE_LINE, &[EXPRESSION, MESSAGE]).expect("a person sets the breakpoint outside");
    shell.let_wait((PIER, 5), (ZEBRA, OUTSIDE_LINE)).expect("a person lets one wait for the other");
    let every_permission = shell.every_permission();

    // Act
    for id in ALL {
        for (place, line) in [(PIER, 6), (ZEBRA, OUTSIDE_LINE), (OKAPI, OUTSIDE_LINE)] {
            for permissions in [&[][..], &every_permission] {
                let outcome = shell.run_at_as_an_agent(permissions, id, (place, line), &[]);
                assert!(!shell.said(&outcome).contains(SECRET), "{id} {place}: {}", shell.said(&outcome));
            }
        }
    }

    // Assert
    for word in [SECRET, OUTSIDE, "elsewhere", "waitsFor"] {
        assert_eq!(shell.states_telling_an_agent(word), Vec::<&str>::new(), "the states with {word}");
    }
    for state in [BREAKPOINTS, WINDOW] {
        let read = shell.state_for(AGENT, state);
        assert!(!holds_number(&read, OUTSIDE_LINE), "{read}");
        assert!(shell.state(state).to_string().contains(SECRET), "the person sees it: {}", shell.state(state));
    }
    assert!(shell.entry(PIER, 5).get("waitsFor").is_some(), "the person sees what is waited for: {}", shell.entry(PIER, 5));
}

/// Covers BREAKPOINT-086 and BREAKPOINT-089 in a session: that a breakpoint waits is told to an agent without what it waits for, when that is outside its
/// folders, also in the reason of its binding.
#[test]
fn state_when_a_breakpoint_waits_in_a_session_for_one_outside_should_not_name_that_to_an_agent() {
    // Arrange
    let (shell, _program) = BreakpointLimitsShell::paused_at(PIER, 6, "step").expect("the program pauses");
    shell.put(PIER, 5, &[]).expect("a person sets the breakpoint");
    shell.put(ZEBRA, OUTSIDE_LINE, &[EXPRESSION]).expect("a person sets the breakpoint outside");
    shell.let_wait((PIER, 5), (ZEBRA, OUTSIDE_LINE)).expect("a person lets one wait for the other");
    let is_pending = shell.wait_until(|_| shell.entry(PIER, 5).get("binding") == Some(&json!("pending")));

    // Act
    let read = shell.entry_for(AGENT, PIER, 5);

    // Assert
    assert!(is_pending, "{}", shell.entry(PIER, 5));
    assert!(read.is_object() && read.get("waitsFor").is_none(), "{read}");
    for word in [OUTSIDE, "elsewhere", SECRET] {
        assert!(!read.to_string().contains(word), "{word}: {read}");
        assert_eq!(shell.states_telling_an_agent(word), Vec::<&str>::new(), "the states with {word}");
    }
    assert!(!holds_number(&read, OUTSIDE_LINE) && !read.to_string().contains("937"), "{read}");
}
