//! Hostile-input tests for what an agent needs to switch a breakpoint on that has an expression or a message, which run code of the program
//! (specs/debugger/breakpoints.md, BREAKPOINT-077 and BREAKPOINT-088, with ADR 0006). They were written from the specification by a test author (AGENTS.md rule
//! 48).

use std::fs;

use rustide_commands::{Command, CommandOrigin, CommandOutcome, ParameterKind};
use rustide_testkit::link_folder;
use rustide_user_interface::{CommandDispatcher, RUN_PROGRAMS};
use serde_json::{Value, json};

use crate::{
    breakpoint_limits_shell::{BreakpointLimitsShell, EXPRESSION, MESSAGE, OKAPI, PIER, RUNS_CODE, RUNS_NOTHING, SECRET, WINDOW, ZEBRA, needs_run_programs},
    debug_limits_shell::{AGENT, BREAKPOINTS, INSIDE_TEXT, MISSING, OUTSIDE, OUTSIDE_LINE, OUTSIDE_REFUSAL, failure, is_done},
    edit_shell::told_by,
};

/// Switches the breakpoints of a line on.
const ENABLE: &str = "debug.enable-breakpoint";

/// Switches the breakpoints of a line off, or on when all are off.
const SWITCH: &str = "debug.switch-breakpoint";

/// Switches a breakpoint or a group on or off.
const SET_ENABLED: &str = "breakpoints.set-enabled";

/// Switches what is selected off, or on when not all of it is on.
const SWITCH_SELECTED: &str = "breakpoints.switch-selected";

/// Selects a row.
const SELECT_ROW: &str = "breakpoints.select-row";

/// The group of the tests.
const GROUP: &str = "Tide";

/// What is selected before a command runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Selected {
    /// What was selected before stays selected.
    AsBefore,
    /// The row of the breakpoint in the fifth line.
    Row,
    /// The row of the group.
    Group,
    /// The row of the group, which is closed.
    ClosedGroup,
}

/// A command that switches the breakpoint in the fifth line on or off.
#[derive(Debug, Clone)]
struct Way {
    /// The command.
    id: &'static str,
    /// Its arguments.
    pairs: Vec<(&'static str, String)>,
    /// What a person has selected.
    selected: Selected,
}

impl Way {
    /// Creates the way of the command `id` with `pairs`, before which `selected` is selected.
    fn new(id: &'static str, pairs: &[(&'static str, &str)], selected: Selected) -> Self {
        Self { id, pairs: pairs.iter().map(|(name, value)| (*name, (*value).to_owned())).collect(), selected }
    }

    /// Selects what this way needs as a person, runs the command as an agent while exactly `permissions` are on, and returns its outcome with whether the
    /// command left everything as it was before it ran.
    ///
    /// # Errors
    ///
    /// Returns what did not work of what the person does.
    fn run(&self, shell: &BreakpointLimitsShell, permissions: &[&'static str]) -> Result<(CommandOutcome, bool), String> {
        let file = shell.argument(PIER);
        match self.selected {
            Selected::AsBefore => {}
            Selected::Row => shell.prepare(SELECT_ROW, &[("file", &file), ("line", "5")])?,
            Selected::Group | Selected::ClosedGroup => shell.prepare(SELECT_ROW, &[("group", GROUP)])?,
        }
        if self.selected == Selected::ClosedGroup {
            let open = shell.state(WINDOW).get("rowCount").cloned();
            shell.prepare("breakpoints.toggle-group", &[("group", GROUP)])?;
            if shell.state(WINDOW).get("rowCount").cloned() == open {
                return Err("the group does not close".to_owned());
            }
        }
        let pairs: Vec<(&str, &str)> = self.pairs.iter().map(|(name, value)| (*name, value.as_str())).collect();
        let before = shell.kept();
        let outcome = shell.run_as_an_agent(permissions, self.id, &pairs);
        let is_as_before = shell.kept() == before;
        if self.selected == Selected::ClosedGroup {
            shell.prepare("breakpoints.toggle-group", &[("group", GROUP)])?;
        }
        Ok((outcome, is_as_before))
    }
}

/// Returns every way to switch only the breakpoint in the fifth line, or the group that it is in, on or off as `on` says. Of the commands that switch to and
/// fro, `on` is what they do when everything is the other way.
fn ways_for_one(shell: &BreakpointLimitsShell, on: &str) -> Vec<Way> {
    let file = shell.argument(PIER);
    let place = [("file", file.as_str()), ("line", "5")];
    let by_line = if on == "true" { ENABLE } else { "debug.disable-breakpoint" };
    vec![
        Way::new(by_line, &place, Selected::AsBefore),
        Way::new(SWITCH, &place, Selected::AsBefore),
        Way::new(SET_ENABLED, &[place[0], place[1], ("on", on)], Selected::AsBefore),
        Way::new(SET_ENABLED, &[place[0], place[1], ("character", "9"), ("on", on)], Selected::AsBefore),
        Way::new(SET_ENABLED, &[("group", GROUP), ("on", on)], Selected::AsBefore),
        Way::new(SWITCH_SELECTED, &[], Selected::Row),
        Way::new(SWITCH_SELECTED, &[], Selected::Group),
        Way::new(SWITCH_SELECTED, &[], Selected::ClosedGroup),
    ]
}

/// Returns the ways to switch every breakpoint on.
fn ways_for_all() -> [Way; 2] {
    ["debug.enable-all-breakpoints", "breakpoints.enable-shown"].map(|id| Way::new(id, &[], Selected::AsBefore))
}

/// Covers BREAKPOINT-077, BREAKPOINT-088 and ADR 0006, points 2 and 3: with every permission but Run Programs, an agent switches on no breakpoint that has an
/// expression or a message, whichever command it uses. It is refused in the words that name the permission, and nothing changes.
#[test]
fn run_when_an_agent_may_not_run_programs_should_refuse_to_switch_on_what_runs_code() {
    for setting in RUNS_CODE {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        shell.put_switched_off(PIER, 5, &[setting]).expect("a person sets the breakpoint");
        shell.put_into_group(PIER, 5, GROUP).expect("a person makes the group");
        let others = shell.every_other_permission();

        for way in ways_for_one(&shell, "true").into_iter().chain(ways_for_all()) {
            for permissions in [&[][..], &others] {
                // Act
                let (outcome, is_as_before) = way.run(&shell, permissions).expect("a person selects");

                // Assert
                assert_eq!(told_by(&outcome), told_by(&needs_run_programs()), "{setting:?}, {way:?} with {permissions:?}");
                assert!(is_as_before, "{setting:?}, {way:?} with {permissions:?}: something changed");
                assert_eq!(shell.is_on(PIER, 5), Some(false), "{setting:?}, {way:?} with {permissions:?}");
            }
        }
    }
}

/// Covers BREAKPOINT-088: with Run Programs alone each of these commands switches the breakpoint on, which keeps its expression or message, and no permission
/// is on afterwards.
#[test]
fn run_when_an_agent_may_run_programs_should_switch_on_what_runs_code() {
    for setting in [EXPRESSION, MESSAGE] {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        shell.put_switched_off(PIER, 5, &[setting]).expect("a person sets the breakpoint");
        shell.put_into_group(PIER, 5, GROUP).expect("a person makes the group");

        for way in ways_for_one(&shell, "true").into_iter().chain(ways_for_all()) {
            // Act
            let (outcome, _) = way.run(&shell, &[RUN_PROGRAMS.name]).expect("a person selects");

            // Assert
            assert!(is_done(&outcome), "{setting:?}, {way:?}: {}", told_by(&outcome));
            assert_eq!(shell.is_on(PIER, 5), Some(true), "{setting:?}, {way:?}");
            assert!(shell.entry(PIER, 5).to_string().contains(SECRET), "{setting:?}, {way:?}: {}", shell.entry(PIER, 5));
            assert_eq!(shell.permissions_on(), Vec::<&str>::new(), "{setting:?}, {way:?}");
            shell.prepare_at("debug.disable-breakpoint", PIER, 5, &[]).expect("a person switches it off again");
        }
    }
}

/// Covers BREAKPOINT-077 and BREAKPOINT-088 for a group and a selection in which only one of several breakpoints runs code: the agent is refused, and the
/// others stay off too, because a refusal comes before anything happens.
#[test]
fn run_when_one_of_several_breakpoints_runs_code_should_refuse_an_agent_and_switch_none_on() {
    for setting in [EXPRESSION, MESSAGE] {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        let file = shell.argument(PIER);
        for (line, settings) in [(5, &[][..]), (6, &[setting][..]), (7, &[][..])] {
            shell.put_switched_off(PIER, line, settings).expect("a person sets the breakpoint");
            shell.put_into_group(PIER, line, GROUP).expect("a person makes the group");
        }
        let group = [("group", GROUP), ("on", "true")];
        let ways = [
            Way::new(SET_ENABLED, &group, Selected::AsBefore),
            Way::new(SWITCH_SELECTED, &[], Selected::Group),
            Way::new(SWITCH_SELECTED, &[], Selected::ClosedGroup),
        ];

        for way in ways {
            // Act
            let (outcome, is_as_before) = way.run(&shell, &[]).expect("a person selects");

            // Assert
            assert_eq!(told_by(&outcome), told_by(&needs_run_programs()), "{setting:?}, {way:?}");
            assert!(is_as_before, "{setting:?}, {way:?}: something changed");
        }
        // The agent selects the rows itself, the one that runs code last.
        for (line, selection) in [("5", "only"), ("7", "toggle"), ("6", "toggle")] {
            let selecting = shell.run_as_an_agent(&[], SELECT_ROW, &[("file", &file), ("line", line), ("selection", selection)]);
            assert!(is_done(&selecting), "{setting:?}: {}", told_by(&selecting));
        }
        let before = shell.kept();
        let outcome = shell.run_as_an_agent(&[], SWITCH_SELECTED, &[]);
        assert_eq!(told_by(&outcome), told_by(&needs_run_programs()), "{setting:?}, three rows");
        assert_eq!(shell.kept(), before, "{setting:?}, three rows: something changed");
    }
}

/// Covers BREAKPOINT-053, BREAKPOINT-074 and BREAKPOINT-088 for a line on which two breakpoints begin, of which one runs code: by the line an agent is refused
/// and neither is switched on; by its character the other one is switched on without a permission.
#[test]
fn run_when_one_of_two_breakpoints_of_a_line_runs_code_should_let_an_agent_switch_on_only_the_other() {
    // Arrange
    const BOTH: &str = "work/Both.cs";
    const TEXT: &str = "class Both\n{\n    void Run()\n    {\n        Lift(); Nail();\n    }\n}\n";
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    shell.write(BOTH, TEXT.as_bytes()).expect("the file can be written");
    shell.put(BOTH, 5, &[EXPRESSION]).expect("a person sets the first breakpoint");
    let caret = TEXT.find("Nail").expect("the text has the statement").to_string();
    shell.prepare("file.open-file", &[("path", &shell.argument(BOTH))]).expect("a person opens the file");
    shell.prepare("editor.set-selection", &[("anchor", &caret)]).expect("a person puts the caret there");
    shell.prepare("debug.toggle-breakpoint", &[]).expect("a person sets the second breakpoint");
    let on = || -> Vec<Option<bool>> { shell.breakpoints().into_iter().map(|(_, _, is_enabled)| is_enabled).collect() };
    assert!(shell.wait_until(|_| on().len() == 2), "{:?}", shell.breakpoints());
    shell.prepare_at("debug.disable-breakpoint", BOTH, 5, &[]).expect("a person switches both off");
    let before = shell.kept();

    // Act
    let by_line = [ENABLE, SWITCH].map(|id| shell.run_at_as_an_agent(&[], id, (BOTH, 5), &[]));
    let after_by_line = shell.kept();
    let [first, second] = ["9", "17"].map(|character| {
        let outcome = shell.run_at_as_an_agent(&[], SET_ENABLED, (BOTH, 5), &[("character", character), ("on", "true")]);
        (told_by(&outcome), on())
    });

    // Assert
    assert_eq!(by_line.each_ref().map(told_by), [(); 2].map(|()| told_by(&needs_run_programs())));
    assert_eq!(after_by_line, before, "something changed");
    assert_eq!(first, (told_by(&needs_run_programs()), vec![Some(false), Some(false)]), "the first one runs code");
    assert_eq!((second.1.len(), second.1.iter().filter(|is_enabled| **is_enabled == Some(true)).count()), (2, 1), "the second one: {}", second.0);
}

/// Covers BREAKPOINT-064 and BREAKPOINT-088: a search that hides the breakpoint which runs code does not let an agent switch it on with its group or with the
/// selection, neither in an open group nor in a closed one.
#[test]
fn run_when_a_search_hides_what_runs_code_should_not_let_an_agent_switch_it_on() {
    for selected in [Selected::Group, Selected::ClosedGroup] {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        for (line, settings) in [(5, &[][..]), (6, &[EXPRESSION][..])] {
            shell.put_switched_off(PIER, line, settings).expect("a person sets the breakpoint");
            shell.put_into_group(PIER, line, GROUP).expect("a person makes the group");
        }
        shell.prepare(SELECT_ROW, &[("group", GROUP)]).expect("a person selects the group");
        if selected == Selected::ClosedGroup {
            shell.prepare("breakpoints.toggle-group", &[("group", GROUP)]).expect("a person closes the group");
        }
        let searching = shell.run_as_an_agent(&[], "breakpoints.search", &[("text", "line 5")]);
        assert!(is_done(&searching), "{selected:?}: {}", told_by(&searching));

        for (id, pairs) in [(SET_ENABLED, &[("group", GROUP), ("on", "true")][..]), (SWITCH_SELECTED, &[])] {
            // Act
            let outcome = shell.run_as_an_agent(&[], id, pairs);

            // Assert
            assert_eq!(shell.is_on(PIER, 6), Some(false), "{selected:?}, {id}: {}", told_by(&outcome));
        }
    }
}

/// Covers BREAKPOINT-088, "Switching off and removing run nothing and need no permission": an agent without any permission switches such a breakpoint off with
/// each command, and removes it with each.
#[test]
fn run_when_an_agent_switches_off_or_removes_what_runs_code_should_need_nothing() {
    for setting in [EXPRESSION, MESSAGE] {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        let place = [("file", shell.argument(PIER)), ("line", "5".to_owned())].map(|(name, value)| (name, value));
        let place = place.each_ref().map(|(name, value)| (*name, value.as_str()));
        let removing = [
            Way::new("debug.remove-breakpoint", &place, Selected::AsBefore),
            Way::new("debug.toggle-breakpoint", &place, Selected::AsBefore),
            Way::new("breakpoints.delete", &[], Selected::Row),
        ];
        shell.put(PIER, 5, &[setting]).expect("a person sets the breakpoint");
        shell.put_into_group(PIER, 5, GROUP).expect("a person makes the group");

        for way in ways_for_one(&shell, "false") {
            // Act
            let (outcome, _) = way.run(&shell, &[]).expect("a person selects");

            // Assert
            assert!(is_done(&outcome), "{setting:?}, {way:?}: {}", told_by(&outcome));
            assert_eq!(shell.is_on(PIER, 5), Some(false), "{setting:?}, {way:?}");
            shell.prepare_at(ENABLE, PIER, 5, &[]).expect("a person switches it on again");
        }
        for way in removing {
            shell.put(PIER, 5, &[setting]).expect("a person sets the breakpoint");
            let (outcome, _) = way.run(&shell, &[]).expect("a person selects");
            assert!(is_done(&outcome), "{setting:?}, {way:?}: {}", told_by(&outcome));
            assert_eq!(shell.entry(PIER, 5), Value::Null, "{setting:?}, {way:?}");
        }
    }
}

/// Covers BREAKPOINT-052 and BREAKPOINT-088: a breakpoint without an expression and without a message, also one with a condition on the hit count, one that is
/// switched off once hit and one that waits for another, is switched on by an agent without any permission.
#[test]
fn run_when_an_agent_switches_on_what_runs_nothing_should_need_nothing() {
    for (settings, is_waiting) in [(&[][..], false), (&RUNS_NOTHING[..], true)] {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        shell.put_switched_off(PIER, 5, settings).expect("a person sets the breakpoint");
        shell.put_into_group(PIER, 5, GROUP).expect("a person makes the group");
        if is_waiting {
            shell.put(PIER, 7, &[EXPRESSION]).expect("a person sets the other breakpoint");
            shell.let_wait((PIER, 5), (PIER, 7)).expect("a person lets one wait for the other");
        }

        for way in ways_for_one(&shell, "true") {
            // Act
            let (outcome, _) = way.run(&shell, &[]).expect("a person selects");

            // Assert
            assert!(is_done(&outcome), "{settings:?}, {way:?}: {}", told_by(&outcome));
            assert_eq!(shell.is_on(PIER, 5), Some(true), "{settings:?}, {way:?}");
            shell.prepare_at("debug.disable-breakpoint", PIER, 5, &[]).expect("a person switches it off again");
        }
    }
}

/// Covers BREAKPOINT-088, "a breakpoint that is on already needs nothing, also in a group": where what runs code is on already, an agent without any permission
/// switches it on without an effect, and switches on the other breakpoint of its group, which runs nothing.
#[test]
fn run_when_what_runs_code_is_on_already_should_need_nothing() {
    for setting in [EXPRESSION, MESSAGE] {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        shell.put(PIER, 5, &[setting]).expect("a person sets the breakpoint that runs code");
        shell.put(PIER, 6, &[]).expect("a person sets the other breakpoint");
        for line in [5, 6] {
            shell.put_into_group(PIER, line, GROUP).expect("a person makes the group");
        }
        let of_the_group = [
            Way::new(SET_ENABLED, &[("group", GROUP), ("on", "true")], Selected::AsBefore),
            Way::new(SWITCH_SELECTED, &[], Selected::Group),
            Way::new(SWITCH_SELECTED, &[], Selected::ClosedGroup),
        ];

        // The other commands switch off what is on.
        for way in ways_for_one(&shell, "true").into_iter().filter(|way| [ENABLE, SET_ENABLED].contains(&way.id)) {
            // Act
            let (outcome, is_as_before) = way.run(&shell, &[]).expect("a person selects");

            // Assert
            assert!(is_done(&outcome), "{setting:?}, {way:?}: {}", told_by(&outcome));
            assert!(is_as_before, "{setting:?}, {way:?}: something changed");
        }
        for way in of_the_group {
            shell.prepare_at("debug.disable-breakpoint", PIER, 6, &[]).expect("a person switches the other one off");
            let (outcome, _) = way.run(&shell, &[]).expect("a person selects");
            assert!(is_done(&outcome), "{setting:?}, {way:?}: {}", told_by(&outcome));
            assert_eq!([5, 6].map(|line| shell.is_on(PIER, line)), [Some(true); 2], "{setting:?}, {way:?}");
            assert!(shell.entry(PIER, 5).to_string().contains(SECRET), "{setting:?}, {way:?}: {}", shell.entry(PIER, 5));
        }
    }
}

/// Covers BREAKPOINT-053 and BREAKPOINT-088: setting a breakpoint where one is that is off and runs code changes nothing, and one that an agent removes and
/// sets again has neither the expression nor the message.
#[test]
fn run_when_an_agent_sets_a_breakpoint_where_one_runs_code_should_not_switch_it_on() {
    for setting in [EXPRESSION, MESSAGE] {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        shell.put_switched_off(PIER, 5, &[setting]).expect("a person sets the breakpoint");
        let before = shell.kept();

        // Act
        let setting_again = shell.run_at_as_an_agent(&[], "debug.set-breakpoint", (PIER, 5), &[]);
        let after_setting = shell.kept();
        let toggling = [(); 2].map(|()| shell.run_at_as_an_agent(&[], "debug.toggle-breakpoint", (PIER, 5), &[]));

        // Assert
        assert_eq!(after_setting, before, "{setting:?}: {}", told_by(&setting_again));
        assert!(toggling.iter().all(is_done), "{setting:?}: {toggling:?}");
        assert!(shell.wait_until(|_| shell.is_on(PIER, 5) == Some(true)), "{setting:?}: the second one sets a breakpoint: {}", shell.entry(PIER, 5));
        assert!(!shell.entry(PIER, 5).to_string().contains(SECRET), "{setting:?}: {}", shell.entry(PIER, 5));
    }
}

/// Covers BREAKPOINT-053 and BREAKPOINT-088 without a place: at the caret an agent is refused too, and in a document outside its folders in the words for
/// these, which do not say that the breakpoint there runs code.
#[test]
fn run_when_the_caret_is_at_what_runs_code_should_refuse_an_agent_to_switch_it_on() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    shell.put_switched_off(PIER, 5, &[EXPRESSION]).expect("a person sets the breakpoint");
    shell.put_switched_off(ZEBRA, OUTSIDE_LINE, &[EXPRESSION]).expect("a person sets the breakpoint outside");
    let outside_text = fs::read_to_string(shell.path(ZEBRA)).expect("the file is there");
    let caret_of = |text: &str, word: &str| text.find(word).map(|offset| offset.to_string()).expect("the text has the statement");
    let cases = [
        (PIER, caret_of(INSIDE_TEXT, "Lift"), told_by(&needs_run_programs())),
        (ZEBRA, caret_of(&outside_text, "Vanish"), told_by(&CommandOutcome::Failed { message: OUTSIDE_REFUSAL.to_owned() })),
    ];

    for (place, caret, expected) in cases {
        shell.prepare("file.open-file", &[("path", &shell.argument(place))]).expect("a person opens the file");
        shell.prepare("editor.set-selection", &[("anchor", &caret)]).expect("a person puts the caret there");
        let before = shell.kept();
        for id in [ENABLE, SWITCH] {
            // Act
            let outcome = shell.run_as_an_agent(&[], id, &[]);

            // Assert
            assert_eq!(told_by(&outcome), expected, "{id} in {place}");
            assert_eq!(shell.kept(), before, "{id} in {place}: something changed");
        }
    }
}

/// Covers BREAKPOINT-055 and BREAKPOINT-088: another way to write the path of the file, also over a link in the solution's folder, does not let an agent switch
/// the breakpoint on.
#[test]
fn run_when_an_agent_writes_the_path_in_another_way_should_not_switch_on_what_runs_code() {
    // Arrange
    let shell = BreakpointLimitsShell::new().expect("the workbench opens");
    shell.write("work/inner/Dock.cs", INSIDE_TEXT.as_bytes()).expect("the file can be written");
    link_folder(&shell.path("work/inner"), &shell.path("work/again")).expect("the folder can be linked");
    shell.put_switched_off("work/inner/Dock.cs", 5, &[EXPRESSION]).expect("a person sets the breakpoint");
    let plain = shell.argument("work/inner/Dock.cs");
    let mut spellings = vec![
        plain.clone(),
        shell.argument("work/again/Dock.cs"),
        format!("{}/./inner//Dock.cs", shell.argument("work")),
        format!("{}/no-such-folder/../inner/Dock.cs", shell.argument("work")),
    ];
    if cfg!(windows) {
        spellings.extend([
            plain.to_uppercase(),
            plain.to_lowercase(),
            plain.replace('\\', "/"),
            format!(r"\\?\{plain}"),
            format!("{plain}."),
            format!("{plain}::$DATA"),
        ]);
    }

    for spelling in spellings {
        for (id, more) in [(ENABLE, None), (SWITCH, None), (SET_ENABLED, Some(("on", "true")))] {
            let pairs: Vec<(&str, &str)> = [("file", spelling.as_str()), ("line", "5")].into_iter().chain(more).collect();

            // Act
            let outcome = shell.run_as_an_agent(&[], id, &pairs);

            // Assert
            assert!(!is_done(&outcome), "{id} {spelling}: {}", told_by(&outcome));
            assert_eq!(shell.is_on("work/inner/Dock.cs", 5), Some(false), "{id} {spelling}: {}", told_by(&outcome));
        }
    }
}

/// Covers BREAKPOINT-076 and BREAKPOINT-088: in a group and in a selection that also hold a breakpoint outside its folders, an agent switches on what it is
/// given. That the other one runs code neither keeps it from that nor shows in the answer, and the other one stays off.
#[test]
fn run_when_only_a_breakpoint_outside_runs_code_should_switch_on_the_others_and_not_tell_an_agent() {
    let ways = [
        Way::new(SET_ENABLED, &[("group", GROUP), ("on", "true")], Selected::AsBefore),
        Way::new(SWITCH_SELECTED, &[], Selected::Group),
        Way::new(SWITCH_SELECTED, &[], Selected::ClosedGroup),
    ];
    for way in ways {
        let mut told = Vec::new();
        for outside in [None, Some(&[][..]), Some(&[EXPRESSION][..]), Some(&[MESSAGE][..])] {
            // Arrange
            let shell = BreakpointLimitsShell::new().expect("the workbench opens");
            shell.put_switched_off(PIER, 5, &[]).expect("a person sets the breakpoint");
            shell.put_into_group(PIER, 5, GROUP).expect("a person makes the group");
            if let Some(settings) = outside {
                shell.put_switched_off(ZEBRA, OUTSIDE_LINE, settings).expect("a person sets the breakpoint outside");
                shell.put_into_group(ZEBRA, OUTSIDE_LINE, GROUP).expect("a person puts it into the group");
            }

            // Act
            let (outcome, _) = way.run(&shell, &[]).expect("a person selects");

            // Assert
            assert!(is_done(&outcome), "{way:?}, outside {outside:?}: {}", told_by(&outcome));
            assert_eq!((shell.is_on(PIER, 5), shell.is_on(ZEBRA, OUTSIDE_LINE)), (Some(true), outside.map(|_| false)), "{way:?}, outside {outside:?}");
            told.push(shell.said(&outcome));
        }
        assert!(told.windows(2).all(|pair| pair[0] == pair[1]), "{way:?}: the answers tell what is outside: {told:?}");
    }
}

/// Covers BREAKPOINT-055, BREAKPOINT-076 and BREAKPOINT-088: a place outside its folders is refused to an agent in the same words whether there is a breakpoint
/// that runs code, one that does not, none, or not even the file, whatever the agent may do.
#[test]
fn run_when_an_agent_names_a_place_outside_should_not_say_whether_a_breakpoint_there_runs_code() {
    // Arrange
    let mut told = Vec::new();
    for settings in [None, Some(&[][..]), Some(&[EXPRESSION][..]), Some(&[MESSAGE][..])] {
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        if let Some(settings) = settings {
            shell.put_switched_off(ZEBRA, OUTSIDE_LINE, settings).expect("a person sets the breakpoint outside");
        }
        let before = shell.kept();
        let every_permission = shell.every_permission();
        let mut told_here = Vec::new();
        for place in [ZEBRA, OKAPI] {
            for permissions in [&[][..], &every_permission] {
                for (id, pairs) in [(ENABLE, &[][..]), (SWITCH, &[]), (SET_ENABLED, &[("on", "true")]), (SELECT_ROW, &[])] {
                    // Act
                    let outcome = shell.run_at_as_an_agent(permissions, id, (place, OUTSIDE_LINE), pairs);

                    // Assert
                    let message = failure(&outcome);
                    assert!(!message.is_empty(), "{id} {place}, {settings:?}: {}", told_by(&outcome));
                    assert!([ENABLE, SWITCH].iter().all(|by_line| *by_line != id) || message == OUTSIDE_REFUSAL, "{id} {place}, {settings:?}: {message}");
                    assert!(![OUTSIDE, MISSING, SECRET].iter().any(|word| message.contains(word)), "{id} {place}, {settings:?}: {message}");
                    assert_eq!(shell.kept(), before, "{id} {place}, {settings:?}: something changed");
                    told_here.push((id, message.to_owned()));
                }
            }
        }
        told_here.sort();
        told_here.dedup();
        told.push(told_here);
    }
    assert!(told.windows(2).all(|pair| pair[0] == pair[1]), "the words tell what is there: {told:?}");
    assert!(told.iter().all(|told_here| told_here.len() == 4), "the words tell whether the file exists: {told:?}");
}

/// Covers BREAKPOINT-076 and BREAKPOINT-088: when a person has selected only a breakpoint outside the folders of an agent, the agent is told the same as when
/// nothing is selected, and the breakpoint stays off, also with Run Programs.
#[test]
fn run_when_only_a_breakpoint_outside_is_selected_should_answer_an_agent_as_if_nothing_were() {
    for permissions in [&[][..], &[RUN_PROGRAMS.name]] {
        // Arrange
        let shell = BreakpointLimitsShell::new().expect("the workbench opens");
        shell.put_switched_off(ZEBRA, OUTSIDE_LINE, &[EXPRESSION]).expect("a person sets the breakpoint outside");
        let without = shell.run_as_an_agent(permissions, SWITCH_SELECTED, &[]);
        shell.prepare(SELECT_ROW, &[("file", &shell.outside()), ("line", &OUTSIDE_LINE.to_string())]).expect("a person selects the row");

        // Act
        let outcome = shell.run_as_an_agent(permissions, SWITCH_SELECTED, &[]);

        // Assert
        assert_eq!(told_by(&outcome), told_by(&without), "with {permissions:?}");
        assert_eq!(shell.is_on(ZEBRA, OUTSIDE_LINE), Some(false), "with {permissions:?}");
    }
}

/// Returns the workbench with a breakpoint in the fifth line that is off and runs code, in a group of its own.
///
/// # Errors
///
/// Returns what could not be set up.
fn shell_for_any_command() -> Result<BreakpointLimitsShell, String> {
    let shell = BreakpointLimitsShell::new()?;
    shell.put_switched_off(PIER, 5, &[EXPRESSION])?;
    shell.put_into_group(PIER, 5, GROUP)?;
    Ok(shell)
}

/// Returns whether `shell` is still as [`shell_for_any_command`] made it, as far as switching the breakpoint on goes, once a person has closed an open dialog,
/// emptied the search box and selected the group.
fn is_ready_for_any_command(shell: &BreakpointLimitsShell) -> bool {
    // Fails when no dialog is open.
    drop(shell.start_for(CommandOrigin::User, &[], "breakpoints.cancel-dialog", &[]));
    shell.context.run_until_parked();
    let entry = shell.entry(PIER, 5);
    let is_there = entry.get("isEnabled") == Some(&json!(false)) && entry.get("group") == Some(&json!(GROUP)) && entry.to_string().contains(SECRET);
    let steps = [("breakpoints.search", &[("text", "")][..]), (SELECT_ROW, &[("group", GROUP)])];
    is_there && steps.into_iter().all(|(id, pairs)| shell.start_for(CommandOrigin::User, &[], id, pairs) == CommandOutcome::Completed)
}

/// Returns the arguments of `command` that name the breakpoint by its place, which is in the file at `file`, by its group, by both and by nothing, each once.
/// Every other argument has a value that says yes or is a number.
fn arguments_for_any_command<'file>(command: &Command, file: &'file str) -> Vec<Vec<(&'static str, &'file str)>> {
    let value_of = |name: &str, kind: ParameterKind| match (name, kind) {
        (_, ParameterKind::Path) | ("file", _) => file,
        ("group", _) => GROUP,
        ("on" | "answer", _) => "true",
        ("line", _) => "5",
        ("character", _) => "9",
        (_, ParameterKind::Text) => "1",
    };
    let mut all: Vec<Vec<(&'static str, &'file str)>> = Vec::new();
    for left_out in [&[][..], &["file", "line", "character"], &["group"], &["file", "line", "character", "group"]] {
        let given = command.parameters.iter().filter(|parameter| !left_out.contains(&parameter.name));
        let pairs = given.map(|parameter| (parameter.name, value_of(parameter.name, parameter.kind))).collect();
        if !all.contains(&pairs) {
            all.push(pairs);
        }
    }
    if !all.iter().any(Vec::is_empty) {
        all.push(Vec::new());
    }
    all
}

/// Runs every command that `is_wanted` as an agent while exactly `permissions` are on, with each of [`arguments_for_any_command`], while the group of the
/// breakpoint is selected. Returns the runs that switched on the breakpoint that runs code.
///
/// # Errors
///
/// Returns what a person could not set up.
fn switched_on_by(permissions: &[&'static str], is_wanted: impl Fn(&str) -> bool) -> Result<Vec<String>, String> {
    let mut shell = shell_for_any_command()?;
    let commands = shell.context.read(CommandDispatcher::commands);
    let mut switching = Vec::new();
    for command in commands.iter().filter(|command| is_wanted(command.id.as_str())) {
        let count = arguments_for_any_command(command, "").len();
        for index in 0..count {
            if !is_ready_for_any_command(&shell) {
                shell = shell_for_any_command()?;
                if !is_ready_for_any_command(&shell) {
                    return Err(format!("a new workbench is not ready for {}", command.id));
                }
            }
            let file = shell.argument(PIER);
            let pairs = arguments_for_any_command(command, &file).swap_remove(index);
            let outcome = shell.start_for(AGENT, permissions, command.id.as_str(), &pairs);
            shell.context.run_until_parked();
            let state = shell.state(BREAKPOINTS);
            let mut entries = state.get("breakpoints").and_then(Value::as_array).into_iter().flatten();
            if entries.any(|entry| entry.get("isEnabled") == Some(&json!(true)) && entry.to_string().contains(SECRET)) {
                switching.push(format!("{} {pairs:?}: {}", command.id, told_by(&outcome)));
            }
        }
    }
    Ok(switching)
}

/// Covers BREAKPOINT-088, "with whatever command", for every command there is, so that one that is added later is covered too: none of them switches the
/// breakpoint on for an agent without a permission, with arguments that name it, its group or nothing, while its group is selected.
/// [`run_when_an_agent_may_run_programs_should_switch_on_with_the_same_arguments`] shows that the arguments are such that they could.
#[test]
fn run_when_an_agent_runs_any_command_should_not_switch_on_what_runs_code() {
    // Act
    let switching = switched_on_by(&[], |_| true);

    // Assert
    assert_eq!(switching, Ok(Vec::new()));
}

/// Covers BREAKPOINT-088: with the arguments of [`run_when_an_agent_runs_any_command_should_not_switch_on_what_runs_code`] and with Run Programs, each command
/// that switches breakpoints on switches this one on. Only these are run, because the permission lets others start programs.
#[test]
fn run_when_an_agent_may_run_programs_should_switch_on_with_the_same_arguments() {
    for id in [ENABLE, SWITCH, SET_ENABLED, SWITCH_SELECTED, "debug.enable-all-breakpoints", "breakpoints.enable-shown"] {
        // Act
        let switching = switched_on_by(&[RUN_PROGRAMS.name], |wanted| wanted == id);

        // Assert
        assert!(switching.as_ref().is_ok_and(|runs| !runs.is_empty()), "{id}: {switching:?}");
    }
}
