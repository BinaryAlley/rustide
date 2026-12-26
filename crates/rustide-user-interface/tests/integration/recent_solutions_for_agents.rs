//! Behavior tests for what an agent reads of the solutions that were open last (specs/shell/recent-solutions.md, RECENTSLN-013; specs/options/mcp-page.md,
//! MCPOPTIONS-059).

use std::{fs, thread, time::Duration};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_testkit::link_folder;
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, FolderPlace, OPEN_SOLUTIONS, StateRegistry,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use serde_json::{Value, json};

use crate::{
    file_command_shell::FileCommandShell,
    recent_solutions::{OPEN_RECENT, RecentShell},
};

/// The state with the list.
const RECENT: &str = "shell.recentSolutions";

/// What an agent reads in the menu in place of a solution outside its folders.
const OUTSIDE: &str = "A solution outside the folders AI agents may use";

/// A word in the name of every folder outside. No sentence of Rustide has it.
const SECRET: &str = "Zanzibar";

/// An agent that was given folders.
const AGENT: AgentConnectionId = AgentConnectionId::new(1);

/// An agent of another connection, which was given none.
const OTHER_AGENT: AgentConnectionId = AgentConnectionId::new(2);

/// Switches MCP on and gives the folder `name` to the agent of [`AGENT`].
fn give(recent: &RecentShell, name: &str) {
    let given = FolderPlace::new(recent.folder.path().join(name)).follow();
    recent.shell.context.update(|app| {
        switch_mcp(app, true);
        AgentFolders::give(app, AGENT, vec![given]);
    });
}

/// Returns the state `state` as the agent of `connection` reads it.
fn read_by(recent: &RecentShell, connection: Option<AgentConnectionId>, state: &str) -> Value {
    let read = |app: &mut App| StateRegistry::read(app, state).unwrap_or_default();
    recent.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(connection), read))
}

/// Returns the rows of the submenu as the agent of `connection` reads them.
fn rows_read_by(recent: &RecentShell, connection: Option<AgentConnectionId>) -> Vec<Value> {
    let menus = read_by(recent, connection, "shell.menus");
    let rows = menus.pointer("/0/rows").and_then(Value::as_array);
    let submenu = rows.into_iter().flatten().find(|row| row.get("label") == Some(&json!("Recent Projects and Solutions")));
    submenu.and_then(|row| row.get("rows")?.as_array().cloned()).unwrap_or_default()
}

/// Returns every state in which the agent of `connection` reads `text`, with what stands around it.
fn states_telling(recent: &RecentShell, connection: Option<AgentConnectionId>, text: &str) -> Vec<String> {
    let states = recent.shell.context.read(StateRegistry::states);
    let around = |id: &str| {
        let value = read_by(recent, connection, id).to_string();
        let (before, after) = value.split_once(text)?;
        let start: String = before.chars().rev().take(80).collect::<Vec<_>>().into_iter().rev().collect();
        Some(format!("{id}: ...{start}{text}{}...", after.chars().take(80).collect::<String>()))
    };
    states.into_iter().filter_map(|(id, _)| around(id)).collect()
}

/// Returns whether `row` of the list says only that there is a solution at `place`.
fn is_withheld(row: &Value, place: usize) -> bool {
    let is_told = |value: &Value| !matches!(value, Value::Null | Value::Bool(false));
    let has_only_both = row.as_object().is_some_and(|fields| fields.keys().all(|name| ["place", "withheld"].contains(&name.as_str())));
    has_only_both && row.get("place") == Some(&json!(place)) && row.get("withheld").is_some_and(is_told)
}

/// Lets the application and its threads work until `is_met` holds, for a minute at the most, and returns whether it did.
fn wait_until(recent: &RecentShell, is_met: impl Fn() -> bool) -> bool {
    recent.shell.context.executor().allow_parking();
    for _ in 0..12_000 {
        recent.shell.context.run_until_parked();
        if is_met() {
            return true;
        }
        thread::park_timeout(Duration::from_millis(5));
    }
    false
}

/// Covers RECENTSLN-013: of a solution outside its folders an agent reads only that there is one, at the same place as for a person, and one in its folders
/// as a person does. No state names the others, and the person goes on reading everything.
#[test]
fn read_when_solutions_are_outside_the_folders_of_an_agent_should_tell_it_only_their_places() {
    // Arrange
    let recent = RecentShell::new(&["ZanzibarOld", "Harbor", "ZanzibarNew"]).expect("the shell can be set up");
    let of_the_person = (recent.shell.state(RECENT), recent.rows());
    give(&recent, "Harbor");

    // Act
    let (list, rows) = (read_by(&recent, Some(AGENT), RECENT), rows_read_by(&recent, Some(AGENT)));

    // Assert
    assert_eq!(list.as_array().map(Vec::len), Some(3), "{list}");
    assert!(is_withheld(&list[0], 1) && is_withheld(&list[2], 3), "{list}");
    assert_eq!(list[1], of_the_person.0[1]);
    assert_eq!(rows.len(), 3, "{rows:?}");
    for index in [0, 2] {
        assert!(rows[index]["label"].as_str().is_some_and(|label| label.contains(OUTSIDE)), "row {index}: {}", rows[index]);
        assert_eq!(rows[index]["command"], of_the_person.1[index]["command"], "row {index}");
    }
    assert_eq!(rows[1], of_the_person.1[1]);
    assert_eq!(states_telling(&recent, Some(AGENT), SECRET), Vec::<String>::new());
    assert_eq!((recent.shell.state(RECENT), recent.rows()), of_the_person, "the person reads everything");
    assert_eq!(recent.listed(), ["ZanzibarNew", "Harbor", "ZanzibarOld"]);
}

/// Covers RECENTSLN-013 and MCPOPTIONS-059: the folders of each connection count when the state is read, whoever read it before.
#[test]
fn read_when_a_folder_is_given_to_one_connection_should_name_its_solution_to_that_one_only() {
    // Arrange
    let recent = RecentShell::new(&["Zanzibar"]).expect("the shell can be set up");
    let of_the_person = (recent.shell.state(RECENT), recent.rows());
    recent.shell.context.update(|app| switch_mcp(app, true));
    let others = [Some(OTHER_AGENT), None];
    let told_before = others.map(|other| states_telling(&recent, other, SECRET));

    // Act
    give(&recent, "Zanzibar");
    let of_the_agent = (read_by(&recent, Some(AGENT), RECENT), rows_read_by(&recent, Some(AGENT)));

    // Assert
    assert_eq!(of_the_agent, of_the_person, "the agent with the folder reads what the person reads");
    let told_after = others.map(|other| states_telling(&recent, other, SECRET));
    assert_eq!((told_before, told_after), ([vec![], vec![]], [vec![], vec![]]));
    for other in others {
        assert!(is_withheld(&read_by(&recent, other, RECENT)[0], 1), "{other:?}: {}", read_by(&recent, other, RECENT));
    }
    assert_eq!((recent.shell.state(RECENT), recent.rows()), of_the_person);
}

/// Covers RECENTSLN-013: where a path leads counts, not how it is written.
#[test]
fn read_when_a_path_leads_elsewhere_should_go_by_where_it_leads() {
    let cases = [
        ("a link in the folder that leads outside", "Harbor/Way", Some(("Harbor/Way", "Zanzibar")), false),
        ("a way up out of the folder", "Harbor/../Zanzibar", None, false),
        ("a link outside that leads into the folder", "Elsewhere", Some(("Elsewhere", "Harbor")), true),
    ];
    let mut problems = Vec::new();
    for (case, stored, link, is_readable) in cases {
        // Arrange
        let recent = RecentShell { shell: FileCommandShell::new().expect("the shell can be set up"), folder: tempfile::tempdir().expect("a folder") };
        for name in ["Harbor", "Zanzibar"] {
            fs::create_dir_all(recent.folder.path().join(name)).expect("the folder is writable");
        }
        if let Some((from, to)) = link {
            let link_path = from.split('/').fold(recent.folder.path().to_path_buf(), |path, name| path.join(name));
            link_folder(&recent.folder.path().join(to), &link_path).expect("the link can be made");
        }
        recent.add(stored).expect("the solution can be written");
        recent.start();
        let of_the_person = recent.shell.state(RECENT);
        give(&recent, "Harbor");

        // Act
        let (list, rows) = (read_by(&recent, Some(AGENT), RECENT), rows_read_by(&recent, Some(AGENT)));

        // Assert
        assert!(of_the_person[0]["path"].is_string(), "case: {case}: {of_the_person}");
        if (list == of_the_person, is_withheld(&list[0], 1)) != (is_readable, !is_readable) || (rows == recent.rows()) != is_readable {
            problems.push(format!("case: {case}: {list}, {rows:?}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers RECENTSLN-013 and MCPOPTIONS-059: an agent reads the name of a solution outside while it is open, since its folder is one of the agent's then, and no
/// longer once it is closed or another one has taken its place.
#[test]
fn read_when_a_solution_outside_is_opened_and_closed_again_should_name_it_only_while_it_is_open() {
    let mut problems = Vec::new();
    for is_replaced in [false, true] {
        // Arrange
        let recent = RecentShell::new(&["Zanzibar"]).expect("the shell can be set up");
        recent.shell.context.update(|app| switch_mcp(app, true));
        recent.open("Zanzibar").expect("the solution can be opened");
        let while_open = (read_by(&recent, None, RECENT), recent.shell.state(RECENT));

        // Act
        if is_replaced {
            recent.open("Harbor").expect("the solution can be opened");
        } else {
            recent.shell.close_solution();
        }

        // Assert
        assert_eq!(while_open.0, while_open.1, "replaced: {is_replaced}: an open solution is no secret");
        problems.extend(states_telling(&recent, None, SECRET).into_iter().map(|told| format!("replaced: {is_replaced}: {told}")));
        let place = if is_replaced { 2 } else { 1 };
        let list = read_by(&recent, None, RECENT);
        if !is_withheld(&list[place - 1], place) {
            problems.push(format!("replaced: {is_replaced}: {list}"));
        }
        assert!(recent.listed().contains(&SECRET.to_owned()), "replaced: {is_replaced}: the person reads it");
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers RECENTSLN-013 with RECENTSLN-004: that a solution is gone does not make its name readable, nor that of one in the agent's folders secret.
#[test]
fn read_when_solutions_were_deleted_should_withhold_the_same_ones() {
    for is_folder_gone in [false, true] {
        // Arrange
        let recent = RecentShell::new(&["Zanzibar/Inner", "Harbor/Inner"]).expect("the shell can be set up");
        give(&recent, "Harbor");
        for name in ["Zanzibar/Inner", "Harbor/Inner"] {
            fs::remove_file(recent.path(name)).expect("the file can be removed");
            if is_folder_gone {
                fs::remove_dir(recent.folder.path().join(name)).expect("the folder can be removed");
            }
        }

        // Act
        let list = read_by(&recent, Some(AGENT), RECENT);

        // Assert
        assert_eq!(list[0], recent.shell.state(RECENT)[0], "folder gone: {is_folder_gone}");
        assert!(is_withheld(&list[1], 2), "folder gone: {is_folder_gone}: {list}");
        assert_eq!(states_telling(&recent, Some(AGENT), SECRET), Vec::<String>::new(), "folder gone: {is_folder_gone}");
    }
}

/// Covers RECENTSLN-013 with RECENTSLN-004: a person chooses a solution that is gone. The question names it to the person, and to an agent only when it is in
/// the agent's folders; so does everything that is said after the answer.
#[test]
fn open_recent_solution_when_it_is_gone_should_name_it_in_the_question_only_to_an_agent_that_may_use_it() {
    let mut problems = Vec::new();
    for (given, answer) in [("Harbor", "keep"), ("Harbor", "remove"), ("Zanzibar", "keep")] {
        // Arrange
        let recent = RecentShell::new(&["Zanzibar"]).expect("the shell can be set up");
        fs::remove_file(recent.path("Zanzibar")).expect("the file can be removed");
        give(&recent, given);

        // Act
        recent.shell.run(OPEN_RECENT, &[("place", "1")]);

        // Assert
        let case = format!("given: {given}, answer: {answer}");
        let is_asked = wait_until(&recent, || recent.shell.state("shell.question").to_string().contains(SECRET));
        let of_the_person = recent.shell.state("shell.question");
        let of_the_agent = read_by(&recent, Some(AGENT), "shell.question");
        assert!(is_asked, "{case}: the person reads which one is gone: {of_the_person}");
        assert_eq!(of_the_agent["id"], of_the_person["id"], "{case}: the agent reads that something is asked: {of_the_agent}");
        let is_outside = given != "Zanzibar";
        let told = states_telling(&recent, Some(AGENT), SECRET);
        if told.is_empty() != is_outside {
            problems.push(format!("{case}: {told:#?}"));
        }
        recent.shell.run("window.answer-question", &[("question", &of_the_person["id"].to_string()), ("answer", answer)]);
        let told_afterwards = states_telling(&recent, Some(AGENT), SECRET);
        if told_afterwards.is_empty() != (is_outside || answer == "remove") {
            problems.push(format!("{case}: after the answer: {told_afterwards:#?}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers RECENTSLN-013: a person chooses a solution outside that cannot be read. What the status bar says names it to the person only.
#[test]
fn open_recent_solution_when_a_person_chooses_a_broken_one_should_not_name_it_to_an_agent() {
    // Arrange
    let recent = RecentShell::new(&["Harbor", "Zanzibar"]).expect("the shell can be set up");
    fs::write(recent.path("Zanzibar"), "<Solution").expect("the file can be written");
    give(&recent, "Harbor");
    recent.shell.set_status("nothing yet");

    // Act
    recent.shell.run(OPEN_RECENT, &[("place", "1")]);

    // Assert
    let has_ended = wait_until(&recent, || {
        let is_loading = recent.shell.context.read(|app| recent.shell.solution.read(app).is_loading());
        !is_loading && recent.shell.status() != "nothing yet"
    });
    assert!(has_ended, "nothing is said to the person: {}", recent.shell.status());
    assert_eq!(recent.open_solution(), None);
    assert_eq!(states_telling(&recent, Some(AGENT), SECRET), Vec::<String>::new(), "the person reads: {}", recent.shell.status());
}

/// Covers RECENTSLN-013: an agent with Open Solutions that names the place of a solution outside learns no name, neither from the result nor from a question or
/// the status bar, whether the solution is there, broken or gone.
#[test]
fn open_recent_solution_when_an_agent_names_the_place_of_one_outside_should_not_tell_its_name() {
    let mut problems = Vec::new();
    for case in ["there", "broken", "gone"] {
        // Arrange
        let recent = RecentShell::new(&["Harbor", "Zanzibar"]).expect("the shell can be set up");
        match case {
            "broken" => fs::write(recent.path("Zanzibar"), "<Solution").expect("the file can be written"),
            "gone" => fs::remove_file(recent.path("Zanzibar")).expect("the file can be removed"),
            _ => {}
        }
        give(&recent, "Harbor");
        recent.shell.context.update(|app| switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]));
        recent.shell.context.executor().allow_parking();
        let arguments = CommandArguments::default().with("place", "1");
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(OPEN_RECENT), &arguments, app);

        // Act
        let outcome = recent.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AGENT)), run));

        // Assert
        for _ in 0..8 {
            recent.shell.settle();
            thread::park_timeout(Duration::from_millis(25));
        }
        assert!(!matches!(outcome, CommandOutcome::Unknown), "case: {case}");
        let is_told = matches!(&outcome, CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } if message.contains(SECRET));
        assert!(!is_told, "case: {case}: the result names it");
        if recent.open_solution().is_none() {
            problems.extend(states_telling(&recent, Some(AGENT), SECRET).into_iter().map(|told| format!("case: {case}: {outcome:?}: {told}")));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
