//! Hostile-input tests for groups of documents (specs/shell/document-well.md, DOCWELL-077 to DOCWELL-085; specs/shell/solution-folder-state.md, SOLSTATE-037):
//! files that somebody has filled with nonsense, and agents that name groups and places that are not there.

use std::path::{Path, PathBuf};

use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, StateRegistry};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::reopening_shell::ReopeningShell;

/// The documents of the solution, in tab order.
const NAMES: [&str; 4] = ["a.txt", "b.txt", "c.txt", "d.txt"];

/// The state with the documents and their groups.
const DOCUMENTS: &str = "shell.documents";

/// The command that docks a floating document.
const DOCK: &str = "window.dock-document";

/// The agent.
const AGENT: AgentConnectionId = AgentConnectionId::new(7);

/// Writes a solution with the documents [`NAMES`] and a file outside of it, and returns it with the paths of the documents.
fn solution() -> (SolutionOnDisk, Vec<PathBuf>) {
    let files = SolutionOnDisk::new();
    files.write("Elsewhere/secret.txt", "secret\n");
    let paths = NAMES.iter().map(|name| files.write(&format!("Shop/{name}"), "text\n")).collect();
    (files, paths)
}

/// Opens the solution `files` with the documents `paths`, closes it, and leaves `content` as the file with the groups.
fn close_with_groups(files: &SolutionOnDisk, paths: &[PathBuf], content: &[u8]) {
    let shell = ReopeningShell::new(files);
    shell.open_solution(files);
    shell.open(&paths.iter().rev().map(PathBuf::as_path).collect::<Vec<_>>());
    shell.close_solution();
    files.remember("document-groups.json", content);
}

/// Returns the content of a file with `groups`.
fn content(groups: &Value) -> Vec<u8> {
    json!({ "kind": "document-groups", "format": 1, "groups": groups }).to_string().into_bytes()
}

/// Returns the texts in the list `field` of `value`.
fn texts(value: &Value, field: &str) -> Vec<String> {
    value.get(field).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

/// Asserts that the groups in `state`, the state of the documents, make sense and hold each of the documents `expected` once and nothing else.
fn assert_sound(state: &Value, expected: &[PathBuf], case: &str) {
    let groups = state.get("groups").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut held: Vec<String> = groups.iter().flat_map(|group| texts(group, "documents")).collect();
    held.sort();
    let mut paths: Vec<String> = expected.iter().map(|path| path.to_string_lossy().into_owned()).collect();
    paths.sort();
    assert_eq!(held, paths, "case: {case}");
    for group in &groups {
        let shown = group.get("shown").and_then(Value::as_str).unwrap_or_default();
        assert!(texts(group, "documents").iter().any(|path| path == shown), "case: {case}: no document of the group is in front: {group}");
        assert!(group.get("share").and_then(Value::as_f64).is_some_and(|share| share > 0.0 && share <= 1.0), "case: {case}: {group}");
    }
    let sum: f64 = groups.iter().filter_map(|group| group.get("share").and_then(Value::as_f64)).sum();
    assert!((sum - 1.0).abs() < 0.001, "case: {case}: the groups have {sum} of the room");
    assert_eq!(groups.iter().filter(|group| group.get("hasFocus") == Some(&json!(true))).count(), 1, "case: {case}");
    assert_eq!(state.get("groupDirection").is_some_and(Value::is_string), groups.len() > 1, "case: {case}: {state}");
}

/// Returns a shell with two groups, `a` and `b c`, and the floating document `d`, whose files an agent may use, with these files.
fn shell_with_two_groups() -> (ReopeningShell, SolutionOnDisk, Vec<PathBuf>) {
    let (files, paths) = solution();
    let shell = ReopeningShell::new(&files);
    shell.open_solution(&files);
    shell.open(&paths.iter().rev().map(PathBuf::as_path).collect::<Vec<_>>());
    assert_eq!(paths.len(), NAMES.len(), "every document has its file");
    for (command, index) in [("window.new-vertical-document-group", 0), ("window.move-to-next-document-group", 2), ("window.float-document", 3)] {
        let path = paths.get(index).map_or_default(|path| path.to_string_lossy());
        assert_eq!(shell.run(command, &[("path", &path)]), CommandOutcome::Completed, "{command}");
    }
    shell.context.update(|app| AgentFolders::give(app, AGENT, vec![FolderPlace::new(files.solution_folder()).follow()]));
    (shell, files, paths)
}

/// Runs the command `id` with the arguments `pairs` for `origin`.
fn run_for(shell: &ReopeningShell, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
    let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
    let outcome = shell.context.update(|app| CommandDispatcher::run_for(app, origin, |by| CommandDispatcher::run(CommandId::new(id), &arguments, by)));
    shell.settle();
    outcome
}

/// Covers SOLSTATE-037: whatever the file says, each document comes back once, no other one is opened, and groups, shares, focus and direction make sense.
#[test]
fn open_solution_when_the_file_with_the_groups_is_hostile_should_bring_each_document_back_once() {
    let group = |share: Value, documents: &[&str]| json!({ "share": share, "documents": documents, "tabs": [] });
    let twice = json!([group(json!(0.5), &["a.txt", "b.txt", "a.txt"]), group(json!(0.5), &["a.txt", "c.txt"]), group(json!(0.5), &["a.txt"])]);
    let elsewhere = json!([group(json!(0.5), &["a.txt", "Elsewhere/secret.txt"]), group(json!(0.5), &["/Elsewhere/secret.txt", "b.txt", "missing.txt"])]);
    let many: Value = (0..5_000).map(|number| group(json!(1), &[NAMES[number % NAMES.len()]])).collect();
    let shares = |first: Value, second: Value| content(&json!([group(first, &["a.txt", "b.txt"]), group(second, &["c.txt", "d.txt"])]));
    let deep = format!(r#"{{"kind":"document-groups","format":1,"groups":{}{}}}"#, "[".repeat(100_000), "]".repeat(100_000));
    let cases = [
        ("no list", content(&json!("groups"))),
        ("wrong types", content(&json!([null, 7, "a.txt", [], { "share": [], "documents": 5, "tabs": "x", "isBelow": {} }]))),
        ("groups without documents", content(&json!([{}, {}, {}]))),
        ("a document in several groups", content(&twice)),
        ("a tab in several groups", content(&json!([{ "tabs": [0, 1, 0] }, { "tabs": [1, 2, 99_999] }]))),
        ("documents that were not open", content(&elsewhere)),
        ("very many groups", content(&many)),
        ("no room", shares(json!(0), json!(0))),
        ("less than no room", shares(json!(-5), json!(-1e300))),
        ("huge rooms", shares(json!(1e308), json!(1e308))),
        ("a huge room beside a tiny one", shares(json!(1e308), json!(1e-308))),
        ("rooms that are no numbers", shares(json!("0.5"), Value::Null)),
        ("deep nesting", deep.into_bytes()),
        ("no text", vec![0xFF; 64]),
        ("nothing", Vec::new()),
    ];

    for (case, bytes) in cases {
        // Arrange
        let (files, paths) = solution();
        close_with_groups(&files, &paths, &bytes);
        let shell = ReopeningShell::new(&files);

        // Act
        shell.open_solution(&files);

        // Assert
        assert_sound(&shell.state(DOCUMENTS), &paths, case);
        assert!(!shell.state(DOCUMENTS).to_string().contains("secret"), "case: {case}");
    }
}

/// Covers DOCWELL-085: a group or a place that is none is refused, for a person and for an agent, and the document goes on floating where it was.
#[test]
fn dock_document_when_the_group_or_the_place_is_none_should_fail_and_change_nothing() {
    // Arrange
    let (shell, _files, paths) = shell_with_two_groups();
    let path = paths[3].to_string_lossy().into_owned();
    let before = shell.state(DOCUMENTS);
    let numbers = ["-1", "1.5", "one", "NaN", "0x1", "18446744073709551616"];
    let groups = numbers.iter().chain(&["2", "18446744073709551615"]).map(|group| vec![("path", path.as_str()), ("group", *group)]);
    let places = numbers.iter().map(|place| vec![("path", path.as_str()), ("group", "1"), ("index", *place)]);

    for arguments in groups.chain(places) {
        for origin in [CommandOrigin::User, CommandOrigin::Agent(Some(AGENT))] {
            // Act
            let outcome = run_for(&shell, origin, DOCK, &arguments);

            // Assert
            assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{origin:?}, {arguments:?}: {outcome:?}");
            assert_eq!(shell.state(DOCUMENTS), before, "{origin:?}, {arguments:?}");
        }
    }
}

/// Covers DOCWELL-084 and DOCWELL-085: a place behind all tabs of the group, however far, leaves groups that make sense, with the document at most once.
#[test]
fn dock_document_when_the_place_is_far_behind_the_tabs_should_keep_the_groups_sound() {
    for place in ["3", "1000000", "18446744073709551615"] {
        // Arrange
        let (shell, _files, paths) = shell_with_two_groups();
        let path = paths[3].to_string_lossy().into_owned();

        // Act
        let outcome = run_for(&shell, CommandOrigin::Agent(Some(AGENT)), DOCK, &[("path", &path), ("group", "1"), ("index", place)]);

        // Assert
        let docked = if outcome == CommandOutcome::Completed { paths.as_slice() } else { &paths[..3] };
        assert_sound(&shell.state(DOCUMENTS), docked, place);
    }
}

/// Covers DOCWELL-085: no command about groups acts on a document that is not open, or opens it, for an agent.
#[test]
fn group_commands_when_an_agent_names_a_document_that_is_not_open_should_fail_and_open_nothing() {
    // Arrange
    let (shell, files, _paths) = shell_with_two_groups();
    let before = shell.state(DOCUMENTS);
    let named = [files.path("Elsewhere/secret.txt"), files.path("Shop/missing.txt"), Path::new("b.txt").to_path_buf()];
    let commands = [
        "window.new-vertical-document-group",
        "window.new-horizontal-document-group",
        "window.move-to-next-document-group",
        "window.move-to-previous-document-group",
        "window.move-all-to-next-document-group",
        "window.move-all-to-previous-document-group",
        DOCK,
    ];

    for command in commands {
        for path in &named {
            // Act
            let outcome = run_for(&shell, CommandOrigin::Agent(Some(AGENT)), command, &[("path", &path.to_string_lossy())]);

            // Assert
            assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command} for {}: {outcome:?}", path.display());
            assert_eq!(shell.state(DOCUMENTS), before, "{command} for {}", path.display());
        }
    }
}

/// Covers DOCWELL-085 with MCPOPTIONS-059: the groups tell an agent of no document that the list of documents does not tell it of.
#[test]
fn state_when_an_agent_reads_the_groups_should_name_only_documents_that_it_is_told_of() {
    // Arrange
    let (shell, files, _paths) = shell_with_two_groups();
    shell.open(&[&files.path("Elsewhere/secret.txt")]);

    // Act
    let read = |app: &mut gpui::App| StateRegistry::read(app, DOCUMENTS);
    let told = shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AGENT)), read)).unwrap_or_default();

    // Assert
    let documents: Vec<Value> = told.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let known: Vec<&str> = documents.iter().filter_map(|document| document.get("path").and_then(Value::as_str)).collect();
    let groups = told.get("groups").and_then(Value::as_array).cloned().unwrap_or_default();
    let in_groups = groups.iter().flat_map(|group| {
        let shown = group.get("shown").and_then(Value::as_str).map(str::to_owned);
        texts(group, "documents").into_iter().chain(shown)
    });
    assert!(!known.is_empty() && !groups.is_empty(), "{told}");
    for path in in_groups {
        assert!(known.contains(&path.as_str()), "the groups name {path}, the documents {known:?}");
    }
}
