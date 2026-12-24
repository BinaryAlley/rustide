//! Integration tests for the commands of the Task List when an agent runs them: they are harmless, and they act on the tasks that automation gives, while a
//! person's commands act on every task (TASKLIST-063, TASKLIST-065, with TASKLIST-061 and TASKLIST-064).

use std::{fs, path::PathBuf};

use gpui::ClipboardItem;
use rustide_commands::{AgentAccess, AgentConnectionId, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    harbor::{
        CLOSED_FILES, COPY, EVERY_TASK, GIVEN_TASKS, NEXT, NO_TASK_SHOWN, OPEN_FILES, PREVIOUS, copied, copied_descriptions, drawn_rows, harbor, is_open_to,
        refusal, remove_link, run_as, run_as_agent, states_with_the_mark, without_name,
    },
    task_list_shell::{OPEN, SELECT, SHOW, TaskListShell, click, row_selector, text_in},
};

/// Switches the groups by the column of the argument `column` on or off (TASKLIST-038).
const GROUP_BY: &str = "task-list.group-by";

/// Collapses or expands the group of the argument `group` (TASKLIST-038).
const TOGGLE_GROUP: &str = "task-list.toggle-group";

/// The command that is not implemented yet (TASKLIST-003).
const SHOW_PROJECT_RANK: &str = "task-list.show-project-rank";

/// What the test puts on the clipboard before an agent copies.
const COPIED_BEFORE: &str = "what the user copied before";

/// Runs `command` as an agent, and returns its outcome, the tasks that the states show as selected afterwards, and the file of the active document.
fn step(shell: &TaskListShell, command: &'static str) -> (CommandOutcome, Vec<String>, Option<PathBuf>) {
    (run_as_agent(shell, command, &[]), shell.selected(), shell.caret().map(|(path, _)| path))
}

/// Groups the tasks by `column` alone, whichever one column they are grouped by.
fn group_only_by(shell: &TaskListShell, column: &str) {
    let grouping = shell.window_state("grouping");
    if grouping != json!(column) {
        if let Some(earlier) = grouping.as_str() {
            shell.run(GROUP_BY, &[("column", earlier)]);
        }
        shell.run(GROUP_BY, &[("column", column)]);
    }
}

/// Returns the texts `texts` as owned ones.
fn owned(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|text| (*text).to_owned()).collect()
}

/// Covers TASKLIST-063: every command of the Task List is harmless for agents. Each is registered so and runs for an agent without any permission, and
/// none of them asks a question or changes a file.
#[test]
fn run_when_an_agent_runs_every_command_of_the_list_should_let_it_through_and_ask_nothing_and_change_no_file() {
    // Arrange
    let files = harbor();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let ferry = shell.id_of("TODO: paint the ferry");
    let steps: [(&'static str, Vec<(&str, &str)>); 15] = [
        (SHOW, vec![]),
        (SELECT, vec![("entry", &ferry)]),
        (COPY, vec![]),
        (OPEN, vec![("entry", &ferry)]),
        (NEXT, vec![]),
        (PREVIOUS, vec![]),
        ("task-list.sort", vec![("column", "description"), ("direction", "down")]),
        ("task-list.toggle-column", vec![("column", "path")]),
        ("task-list.lock-column-widths", vec![]),
        (GROUP_BY, vec![("column", "project")]),
        (TOGGLE_GROUP, vec![("group", "Harbor.Boats")]),
        ("task-list.search", vec![("text", "ferry")]),
        ("task-list.set-scope", vec![("scope", "open-documents")]),
        ("task-list.clear-all-filters", vec![]),
        (SHOW_PROJECT_RANK, vec![]),
    ];
    let contents = || [OPEN_FILES.as_slice(), CLOSED_FILES.as_slice()].concat().into_iter().map(|name| fs::read(files.path(name)).ok()).collect::<Vec<_>>();
    let before = contents();

    for (id, pairs) in steps {
        // Act
        let access = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)).map(|command| command.agent_access));
        let outcome = run_as_agent(&shell, id, &pairs);

        // Assert
        assert_eq!(access, Some(AgentAccess::Harmless), "{id}");
        let is_as_expected =
            if id == SHOW_PROJECT_RANK { matches!(outcome, CommandOutcome::NotImplemented { .. }) } else { outcome == CommandOutcome::Completed };
        assert!(is_as_expected, "{id} {pairs:?}: {outcome:?}");
        assert_eq!(shell.state("shell.question").get("id").cloned().unwrap_or_default(), Value::Null, "{id} asks nothing");
    }
    assert_eq!(contents(), before, "no command of the list changes or deletes a file");
}

/// Covers TASKLIST-065: Next Task and Previous Task of an agent go through the tasks that are given, begin again at the other end, and open no file that
/// is not open to agents, while a person's Next Task goes to the task that the agent passed.
#[test]
fn next_task_when_an_agent_runs_it_should_go_through_the_tasks_that_are_given_and_open_no_other_file() {
    // Arrange
    let files = harbor();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let [ferry, tug, crane, tide] = OPEN_FILES.map(|name| Some(files.path(name)));

    // Act
    let forward: Vec<_> = (0..6).map(|_| step(&shell, NEXT)).collect();
    let backward: Vec<_> = (0..3).map(|_| step(&shell, PREVIOUS)).collect();
    let of_a_person = (shell.run(NEXT, &[]), shell.selected(), shell.caret().map(|(path, _)| path));

    // Assert
    let [first, second, third, fourth, fifth] = GIVEN_TASKS.map(|task| vec![task.to_owned()]);
    let expected_forward = [
        (first.clone(), ferry.clone()),
        (second, ferry),
        (third.clone(), tug.clone()),
        (fourth.clone(), crane.clone()),
        (fifth.clone(), tide.clone()),
        (first, Some(files.path("Shop/Harbor.Boats/Ferry.cs"))),
    ];
    assert!(forward.iter().chain(&backward).all(|(outcome, ..)| *outcome == CommandOutcome::Completed), "{forward:?} {backward:?}");
    assert_eq!(forward.into_iter().map(|(_, selected, active)| (selected, active)).collect::<Vec<_>>(), expected_forward);
    assert_eq!(backward.into_iter().map(|(_, selected, active)| (selected, active)).collect::<Vec<_>>(), [(fifth, tide), (fourth, crane), (third, tug)]);
    assert_eq!(
        of_a_person,
        (CommandOutcome::Completed, Vec::new(), Some(files.path("Outside/Winch.cs"))),
        "a person's command goes to the next task of all, which no state shows as selected"
    );
}

/// Covers TASKLIST-065: when the only tasks shown are not given, Next Task and Previous Task of an agent say that no task is shown, select nothing and
/// open nothing, while a person's Next Task goes to the task.
#[test]
fn next_task_when_the_only_tasks_shown_are_not_given_should_say_that_no_task_is_shown_and_go_nowhere() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run("task-list.search", &[("text", "winch")]);

    for command in [NEXT, PREVIOUS] {
        // Act
        let (outcome, selected, active) = step(&shell, command);

        // Assert
        assert_eq!((outcome, shell.status()), (CommandOutcome::Completed, NO_TASK_SHOWN.to_owned()), "{command}");
        assert_eq!((selected, active), (Vec::new(), None), "{command}");
        assert_eq!(states_with_the_mark(&shell), Vec::<&str>::new(), "{command}");
    }
    assert_eq!(drawn_rows(&mut window), 1, "a person sees the task that the search found");
    let of_a_person = (shell.run(NEXT, &[]), shell.caret().map(|(path, _)| path));
    assert_eq!(of_a_person, (CommandOutcome::Completed, Some(files.path("Outside/Winch.cs"))), "and a person's command goes to it");
}

/// Covers TASKLIST-065 and the edge case of a person who has selected a task that automation does not give: Next Task of an agent goes to a task that is
/// given, and the other one is unselected like any other.
#[test]
fn next_task_when_a_person_has_selected_a_task_that_is_not_given_should_go_to_one_that_is_given() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    click(&mut window, row_selector(6));
    shell.run(COPY, &[]);
    let of_the_person = (copied_descriptions(&shell), shell.selected());

    // Act
    let (outcome, selected, active) = step(&shell, NEXT);
    shell.run(COPY, &[]);

    // Assert
    assert_eq!(of_the_person, (owned(&["HACK: the zebra safe is open"]), Vec::new()), "the person's task is selected, and the states do not show it");
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(selected.len() == 1 && GIVEN_TASKS.iter().any(|task| selected.contains(&(*task).to_owned())), "one task that is given: {selected:?}");
    assert!(OPEN_FILES.iter().any(|name| active == Some(files.path(name))), "its file is open to agents: {active:?}");
    assert_eq!(copied_descriptions(&shell), selected, "the task that the person had selected is selected no more");
    assert_eq!(states_with_the_mark(&shell), Vec::<&str>::new());
}

/// Covers TASKLIST-065: a range that an agent selects holds only tasks that are given, though a task that is not given lies between its ends, while a
/// person's range holds that one too.
#[test]
fn select_entry_when_an_agent_selects_a_range_should_hold_only_tasks_that_are_given() {
    // Arrange
    let files = harbor();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let (tug, crane, tide) = (shell.id_of("UNDONE: fuel the tug"), shell.id_of("TODO: test the crane"), shell.id_of("TODO: read the tide table"));

    // Act
    let of_the_agent = [run_as_agent(&shell, SELECT, &[("entry", &tug)]), run_as_agent(&shell, SELECT, &[("entry", &crane), ("selection", "range")])];
    shell.run(COPY, &[]);
    let after_the_agent = (shell.selected(), copied_descriptions(&shell));
    let to_the_end = [run_as_agent(&shell, SELECT, &[("entry", &tug)]), run_as_agent(&shell, SELECT, &[("entry", &tide), ("selection", "range")])];
    shell.run(COPY, &[]);
    let after_the_longer_range = copied_descriptions(&shell);
    let of_a_person = [shell.run(SELECT, &[("entry", &tug)]), shell.run(SELECT, &[("entry", &crane), ("selection", "range")])];
    shell.run(COPY, &[]);

    // Assert
    let given = owned(&["UNDONE: fuel the tug", "TODO: test the crane"]);
    assert_eq!(of_the_agent, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(after_the_agent, (given.clone(), given), "what the states show, and what a person's Copy finds selected");
    assert_eq!(to_the_end, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(
        after_the_longer_range,
        ["UNDONE: fuel the tug", "TODO: test the crane", "TODO: read the tide table"],
        "three tasks that are not given lie between the ends"
    );
    assert_eq!(of_a_person, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(
        copied_descriptions(&shell),
        ["UNDONE: fuel the tug", "TODO: grease the zebra winch", "TODO: test the crane"],
        "a person's range holds every task between its ends"
    );
}

/// Covers TASKLIST-065 and the edge case of a person who has selected a task that automation does not give: the states do not show it, an agent's
/// selecting does not need it to be given, and a command of an agent that selects another task alone unselects it like any other.
#[test]
fn select_entry_when_a_person_has_selected_a_task_that_is_not_given_should_add_to_it_or_unselect_it_like_any_other() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    let (tug, crane) = (shell.id_of("UNDONE: fuel the tug"), shell.id_of("TODO: test the crane"));
    click(&mut window, row_selector(4));
    let shown_at_first = shell.selected();

    // Act
    let added = run_as_agent(&shell, SELECT, &[("entry", &crane), ("selection", "toggle")]);
    shell.run(COPY, &[]);
    let after_adding = (shell.selected(), copied_descriptions(&shell));
    let alone = run_as_agent(&shell, SELECT, &[("entry", &tug)]);
    shell.run(COPY, &[]);

    // Assert
    assert_eq!(shown_at_first, Vec::<String>::new(), "the states do not show the task that the person selected");
    assert_eq!(added, CommandOutcome::Completed, "selecting does not need the other selected tasks to be given");
    assert_eq!(after_adding, (owned(&["TODO: test the crane"]), owned(&["TODO: grease the zebra winch", "TODO: test the crane"])));
    assert_eq!(alone, CommandOutcome::Completed);
    assert_eq!((shell.selected(), copied_descriptions(&shell)), (owned(&["UNDONE: fuel the tug"]), owned(&["UNDONE: fuel the tug"])));
}

/// Covers TASKLIST-064 and TASKLIST-065: Copy of an agent writes the selected tasks that are given and no other, while a person's Copy writes every
/// selected task.
#[test]
fn copy_when_an_agent_copies_should_write_the_selected_tasks_that_are_given_and_no_other() {
    // Arrange
    let files = harbor();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let (tug, crane) = (shell.id_of("UNDONE: fuel the tug"), shell.id_of("TODO: test the crane"));
    shell.run(SELECT, &[("entry", &tug)]);
    shell.run(SELECT, &[("entry", &crane), ("selection", "range")]);
    shell.context.write_to_clipboard(ClipboardItem::new_string(COPIED_BEFORE.to_owned()));

    // Act
    let of_the_agent = (run_as_agent(&shell, COPY, &[]), copied(&shell));
    let of_a_person = (shell.run(COPY, &[]), copied_descriptions(&shell));

    // Assert
    let lines: Vec<&str> = of_the_agent.1.lines().collect();
    assert_eq!(of_the_agent.0, CommandOutcome::Completed);
    assert_eq!(lines, ["Normal\tUNDONE: fuel the tug\tHarbor.Boats\tTug.cs\t2", "Normal\tTODO: test the crane\tHarbor.Cranes\tCrane.cs\t1"]);
    assert_eq!(
        of_a_person,
        (CommandOutcome::Completed, owned(&["UNDONE: fuel the tug", "TODO: grease the zebra winch", "TODO: test the crane"])),
        "the person had selected the task between the two as well"
    );
}

/// Covers TASKLIST-065: when none of the selected tasks is given, Copy tells an agent what it tells it when no task is selected, and writes nothing, while
/// a person's Copy writes the tasks.
#[test]
fn copy_when_only_tasks_that_are_not_given_are_selected_should_tell_an_agent_that_no_task_is_selected() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.context.write_to_clipboard(ClipboardItem::new_string(COPIED_BEFORE.to_owned()));
    let with_no_task_selected = run_as_agent(&shell, COPY, &[]);
    click(&mut window, row_selector(4));

    // Act
    let outcome = run_as_agent(&shell, COPY, &[]);
    let after_the_agent = copied(&shell);
    let of_a_person = (shell.run(COPY, &[]), copied_descriptions(&shell));

    // Assert
    assert_ne!(refusal(&with_no_task_selected), "", "Copy says that no task is selected: {with_no_task_selected:?}");
    assert_eq!(outcome, with_no_task_selected, "what the agent is told when no task is selected at all");
    assert_eq!(after_the_agent, COPIED_BEFORE, "nothing is written");
    assert_eq!(of_a_person, (CommandOutcome::Completed, owned(&["TODO: grease the zebra winch"])));
}

/// Covers TASKLIST-065: for an agent a group without a task that is given is not there. Collapsing or selecting it is refused in the words for a name
/// that is not known, and changes nothing; a group with a task that is given can be collapsed, and a person can collapse the other one too.
#[test]
fn toggle_group_when_an_agent_names_a_group_without_a_task_that_is_given_should_refuse_it_as_a_name_that_is_not_known() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    let full = |name: &str| files.path(name).display().to_string();
    let cases = [
        ("project", "Harbor.Locks".to_owned(), "Harbor.Nowhere".to_owned()),
        ("priority", "High".to_owned(), "Highest".to_owned()),
        ("path", full("Outside"), full("Nowhere")),
        ("path", full("Outside/Vault"), full("Outside/Nowhere")),
        ("path", full("Shop/Harbor.Locks/.git"), full("Shop/Harbor.Locks/.nowhere")),
        ("file", full("Outside/Winch.cs"), full("Outside/Nothing.cs")),
        ("file", full("Shop/Harbor.Locks/.git/Hook.cs"), full("Shop/Harbor.Locks/.git/Nothing.cs")),
        ("file", "Winch.cs".to_owned(), "Nothing.cs".to_owned()),
    ];

    for (column, group, unknown) in cases {
        // Act
        group_only_by(&shell, column);
        let before = (shell.rows(), drawn_rows(&mut window));
        let said = [(TOGGLE_GROUP, group.as_str()), (TOGGLE_GROUP, unknown.as_str()), (SELECT, group.as_str()), (SELECT, unknown.as_str())]
            .map(|(command, name)| without_name(&refusal(&run_as_agent(&shell, command, &[("group", name)])), name));

        // Assert
        let [of_the_group, of_no_group, of_selecting_the_group, of_selecting_no_group] = said;
        assert!(!of_no_group.is_empty() && !of_selecting_no_group.is_empty(), "{column}: a name that is not known is refused with a message");
        assert_eq!((of_the_group, of_selecting_the_group), (of_no_group, of_selecting_no_group), "{column}, {group}");
        assert_eq!((shell.rows(), drawn_rows(&mut window)), before, "{column}, {group}: nothing is collapsed or selected");
    }
    group_only_by(&shell, "project");
    let drawn = drawn_rows(&mut window);
    let of_the_agent = run_as_agent(&shell, TOGGLE_GROUP, &[("group", "Harbor.Cranes")]);
    let of_the_cranes: Vec<Value> = shell.rows().into_iter().filter(|row| text_in(row, "group") == "Harbor.Cranes").collect();
    let is_expanded: Vec<Option<&Value>> = of_the_cranes.iter().map(|row| row.get("isExpanded")).collect();
    let after_the_agent = drawn_rows(&mut window);
    let of_a_person = shell.run(TOGGLE_GROUP, &[("group", "Harbor.Locks")]);
    assert_eq!((of_the_agent, is_expanded, after_the_agent), (CommandOutcome::Completed, vec![Some(&json!(false))], drawn - 2), "a group with a task given");
    assert_eq!((of_a_person, drawn_rows(&mut window)), (CommandOutcome::Completed, drawn - 5), "a person's command acts on every group");
    assert_eq!(EVERY_TASK.len() + 4, drawn, "four groups with every task were drawn at first");
}

/// Covers TASKLIST-065 with TASKLIST-067: the file of a task that is given can lead somewhere else by the time an agent goes to it, because a link was
/// changed. Opening it is refused then, so going to the task selects nothing, Next Task passes over it, and no state shows what is behind the link.
#[test]
fn open_entry_when_the_link_of_a_given_task_leads_outside_by_now_should_select_nothing_and_show_nothing_of_what_is_there() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Harbor.Boats/Ferry.cs", "// TODO: paint the ferry\n");
    files.write("Shop/Harbor.Boats/Tug.cs", "// UNDONE: fuel the tug\n");
    files.write("Shop/Real/Linked.cs", "// TODO: stay on the pier\n");
    files.write("Outside/Elsewhere/Linked.cs", "// TODO: zebra behind the link, in a longer file\n");
    files.link_folder("Shop/Harbor.Boats/Link", "Shop/Real");
    files.add_project("Harbor.Boats", &["Shop/Harbor.Boats/Ferry.cs", "Shop/Harbor.Boats/Link/Linked.cs", "Shop/Harbor.Boats/Tug.cs"]);
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let linked = shell.id_of("TODO: stay on the pier");
    remove_link(&files.path("Shop/Harbor.Boats/Link"));
    files.link_folder("Shop/Harbor.Boats/Link", "Outside/Elsewhere");

    // Act
    run_as_agent(&shell, OPEN, &[("entry", &linked)]);
    let after_going = (shell.selected(), states_with_the_mark(&shell));
    let visited: Vec<Vec<String>> = (0..3).map(|_| step(&shell, NEXT).1).collect();

    // Assert
    assert_ne!(linked, "", "a task behind a link that stays in the solution's folder is given");
    assert_eq!(after_going, (Vec::new(), Vec::new()), "going to the task selects nothing and shows nothing of the file outside");
    assert_eq!(visited, [["TODO: paint the ferry"], ["UNDONE: fuel the tug"], ["TODO: paint the ferry"]], "Next Task passes over the task");
    assert_eq!(states_with_the_mark(&shell), Vec::<&str>::new());
}

/// Covers TASKLIST-064 and TASKLIST-065: an agent that was given folders of its own does not get the tasks of the files in those unless they lie in the
/// solution's folder. Its commands act on the tasks that automation gives, as those of any agent do, though it may open the file itself.
#[test]
fn next_task_when_the_agent_was_given_the_folder_of_a_task_that_is_not_given_should_pass_that_task_all_the_same() {
    // Arrange
    let files = harbor();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let agent = CommandOrigin::Agent(Some(AgentConnectionId::new(7)));
    shell.context.update(|app| AgentFolders::give(app, AgentConnectionId::new(7), vec![FolderPlace::new(files.path("Outside"))]));
    let winch = files.path("Outside/Winch.cs");

    // Act
    let visited: Vec<(CommandOutcome, Vec<String>, Option<PathBuf>)> =
        (0..6).map(|_| (run_as(&shell, agent, NEXT, &[]), shell.selected(), shell.caret().map(|(path, _)| path))).collect();

    // Assert
    assert!(is_open_to(&shell, agent, &winch), "the agent itself may use the file");
    assert_eq!(shell.descriptions(), GIVEN_TASKS, "the states give the same to everybody");
    let selected: Vec<String> = visited.iter().flat_map(|(_, selected, _)| selected.clone()).collect();
    let expected: Vec<&str> = GIVEN_TASKS.into_iter().chain(GIVEN_TASKS.into_iter().take(1)).collect();
    assert_eq!(selected, expected);
    assert!(visited.iter().all(|(outcome, _, active)| *outcome == CommandOutcome::Completed && *active != Some(winch.clone())), "{visited:?}");
    assert_eq!(states_with_the_mark(&shell), Vec::<&str>::new());
}
