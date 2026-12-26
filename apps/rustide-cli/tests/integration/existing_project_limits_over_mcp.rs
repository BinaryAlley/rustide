//! The behavior tests of what follows, through MCP, when an agent adds an existing project, and of what it reads when a person does
//! (specs/shell/new-project.md, NEWPROJ-069, NEWPROJ-073 and NEWPROJ-074; specs/options/mcp-page.md, MCPOPTIONS-061 and MCPOPTIONS-065).

use std::{fs, io};

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, OPEN_SOLUTIONS, StatusMessage,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on},
};
use rustide_workspace::fixtures::{FakeLanguageHost, SampleSolutionFolder};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    new_files_over_mcp::{FilesSession, node},
    project_reference_limits_over_mcp::{STANDARD, WAITING, is_refused_to_add, read_until},
};

/// The tool that adds a project.
const ADD_PROJECT: &str = "command_file_add-existing-project";

/// The command behind it.
const ADD_EXISTING_PROJECT: &str = "file.add-existing-project";

/// The tool that reads the last additions.
const ADDITIONS: &str = "state_new-project_additions";

/// The tool that reads the status bar.
const STATUS_BAR: &str = "state_shell_status-bar";

/// The tool that reads the Solution Explorer.
const TREE: &str = "state_solution-explorer_tree";

/// The project that is added, which is in the solution's folder.
const ADDED: &str = "Sample.Added";

/// The path of its file from there.
const ADDED_FILE: &str = "Sample.Added/Sample.Added.csproj";

/// The name of a project outside of the agent's folders. No sentence of Rustide has this word in it.
const SECRET: &str = "Zanzibar";

/// Returns the files of the sample solution, with the project [`ADDED`] beside its projects.
///
/// # Errors
///
/// Returns why the files could not be written.
fn files_with_a_project_beside() -> io::Result<SampleSolutionFolder> {
    let files = SampleSolutionFolder::new(0)?;
    fs::create_dir_all(files.path(ADDED))?;
    fs::write(files.path(ADDED_FILE), "<Project Sdk=\"Microsoft.NET.Sdk\" />\n")?;
    Ok(files)
}

/// Returns whether the solution file of `files` names [`ADDED`].
fn is_added(files: &SampleSolutionFolder) -> bool {
    fs::read_to_string(files.path("SampleSolution.slnx")).unwrap_or_default().contains(ADDED_FILE)
}

/// Switches Open Solutions on or off in `session`, as the user does.
fn allow_opening_solutions(session: &FilesSession, is_on: bool) {
    let names = [OPEN_SOLUTIONS.name];
    session.context.update(|app| if is_on { switch_agent_permissions_on(app, &names) } else { switch_agent_permissions_off(app, &names) });
}

/// Has an agent add [`ADDED`] in `session`, and switches Open Solutions off as soon as the solution file of `files` names it. Returns whether that came.
fn add_and_lose_the_permission(session: &FilesSession, files: &SampleSolutionFolder) -> bool {
    allow_opening_solutions(session, true);
    let arguments = CommandArguments::default().with("path", ADDED_FILE);
    let run = |app: &mut App| CommandDispatcher::run(CommandId::new(ADD_EXISTING_PROJECT), &arguments, app);
    session.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), run));
    while !is_added(files) && session.context.executor().tick() {}
    allow_opening_solutions(session, false);
    session.context.run_until_parked();
    is_added(files)
}

/// Covers NEWPROJ-074: with Open Solutions the added project and the solution are read at once. The agent has not decided for the user, so once the permission
/// is off, what evaluates is refused.
#[test]
fn serve_mcp_when_an_agent_with_open_solutions_adds_a_project_should_read_it_at_once() {
    // Arrange
    let files = files_with_a_project_beside().expect("the files can be written");
    let host = FakeLanguageHost::default();
    let session = FilesSession::with_host(&files, &host).expect("the session can be set up");
    allow_opening_solutions(&session, true);

    // Act
    let added = session.call(ADD_PROJECT, &json!({ "path": ADDED_FILE }));

    // Assert
    let status = session.context.read(StatusMessage::text).to_string();
    allow_opening_solutions(&session, false);
    assert!(!added.1 && is_added(&files), "{added:?}");
    assert_ne!(status, WAITING);
    assert_eq!(read_until(&host, &[ADDED, "solution"]).map(|read| read.len()), Some(2), "both, and nothing else");
    assert!(is_refused_to_add(&session, &files, "Order.cs"), "the agent has written the solution file");
}

/// Covers NEWPROJ-069, NEWPROJ-074 and MCPOPTIONS-065: the permission goes right after the solution file was written. The project is in the solution, and what
/// is in its file runs only once a person goes on: here by adding an item to another project, or by building.
#[test]
fn serve_mcp_when_the_permission_goes_after_the_writing_should_read_nothing_until_a_person_goes_on() {
    let mut problems = Vec::new();
    for is_build in [false, true] {
        // Arrange
        let files = files_with_a_project_beside().expect("the files can be written");
        let host = FakeLanguageHost::default();
        let session = FilesSession::with_host(&files, &host).expect("the session can be set up");

        // Act
        let is_written = add_and_lose_the_permission(&session, &files);

        // Assert
        let status = session.context.read(StatusMessage::text).to_string();
        let is_refused_before = is_refused_to_add(&session, &files, "First.cs");
        if is_build {
            session.run_as_a_person("build.build-solution", &[]);
        } else {
            session.run_as_a_person("solution-explorer.add-new-item", &[("node", &node(&files, STANDARD, "")), ("name", "Order.cs")]);
        }
        assert!(is_written, "a build: {is_build}");
        if status != WAITING {
            problems.push(format!("a build: {is_build}: the status bar says {status:?}"));
        }
        assert!(is_refused_before, "a build: {is_build}");
        let read = read_until(&host, &[ADDED]).unwrap_or_default();
        // The item is read for first, so nothing was read before the person came. A build reads everything, in an order of its own.
        let is_in_order = is_build || read.first().is_some_and(|first| first == STANDARD);
        assert!(is_in_order && read.iter().any(|name| name == ADDED), "a build: {is_build}: {read:?}");
        // Only what evaluates the whole solution ends it (MCPOPTIONS-061).
        assert_eq!(is_refused_to_add(&session, &files, "Second.cs"), !is_build, "a build: {is_build}");
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers MCPOPTIONS-061 and NEWPROJ-074: an agent has written the project file, whose evaluation can run what it says, or the solution file. Without Open
/// Solutions the agent cannot have the project added. A person can, and is not affected: it is read at once, and nothing waits any more.
#[test]
fn serve_mcp_when_an_agent_has_written_what_is_read_should_read_the_project_only_for_a_person() {
    for written in [ADDED_FILE, "SampleSolution.slnx"] {
        // Arrange
        let files = files_with_a_project_beside().expect("the files can be written");
        let host = FakeLanguageHost::default();
        let session = FilesSession::with_host(&files, &host).expect("the session can be set up");
        session.call("command_file_open-file", &json!({ "path": files.path(written).to_string_lossy() }));
        session.call("command_editor_insert-text", &json!({ "text": "<!-- the agent's -->" }));
        session.call("command_file_save", &json!({}));

        // Act
        let by_the_agent = session.call(ADD_PROJECT, &json!({ "path": ADDED_FILE }));
        let is_added_by_the_agent = is_added(&files);
        let by_a_person = session.run_as_a_person(ADD_EXISTING_PROJECT, &[("path", ADDED_FILE)]);

        // Assert
        assert!(fs::read_to_string(files.path(written)).unwrap_or_default().contains("the agent's"), "case: {written}: the agent has written it");
        assert!(by_the_agent.1 && by_the_agent.0.contains(OPEN_SOLUTIONS.name) && !is_added_by_the_agent, "case: {written}: {by_the_agent:?}");
        assert!(matches!(by_a_person, CommandOutcome::Started { .. }) && is_added(&files), "case: {written}: {by_a_person:?}");
        assert!(read_until(&host, &[ADDED]).is_some(), "case: {written}: the project is read");
        assert!(!is_refused_to_add(&session, &files, "Order.cs"), "case: {written}: a person has had the solution loaded");
    }
}

/// Covers NEWPROJ-073 through MCP: a person adds a project outside, or tries to. The additions and the status bar do not name it to the agent. The tree has
/// what the solution file says, which the agent may read, and nothing of a project that was refused.
#[test]
fn serve_mcp_when_a_person_adds_a_project_outside_should_name_it_in_the_tree_alone() {
    let mut problems = Vec::new();
    for is_there in [true, false] {
        // Arrange
        let files = files_with_a_project_beside().expect("the files can be written");
        let host = FakeLanguageHost::default();
        let session = FilesSession::with_host(&files, &host).expect("the session can be set up");
        let elsewhere = TempDir::new().expect("a temporary folder can be created");
        let secret = elsewhere.path().join(format!("{SECRET}.csproj"));
        if is_there {
            fs::write(&secret, "<Project />").expect("the file can be written");
        }

        // Act
        session.run_as_a_person(ADD_EXISTING_PROJECT, &[("path", &secret.to_string_lossy())]);

        // Assert
        let status = session.context.read(StatusMessage::text);
        assert!(status.contains(SECRET), "the file is there: {is_there}: a person reads the name: {status}");
        let (additions, is_error) = session.call(ADDITIONS, &json!({}));
        let result = serde_json::from_str::<Value>(&additions).ok().and_then(|state| state.pointer("/additions/0/result").cloned());
        assert_eq!((result, is_error), (Some(json!(if is_there { "succeeded" } else { "failed" })), false), "{additions}");
        assert_eq!(session.call(TREE, &json!({})).0.contains(SECRET), is_there, "the tree has what the solution file has");
        for state in [ADDITIONS, STATUS_BAR] {
            let told = session.call(state, &json!({})).0;
            if told.contains(SECRET) {
                problems.push(format!("the file is there: {is_there}: {state}: {told}"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers NEWPROJ-050, NEWPROJ-068 and MCPOPTIONS-055: the row in the menu of the solution leads to the same command, so it needs the same permission, and
/// without a path it opens nothing for an agent.
#[test]
fn serve_mcp_when_an_agent_uses_the_menu_of_the_solution_should_get_the_limits_of_the_command() {
    // Arrange
    let files = files_with_a_project_beside().expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");
    let tree: Value = serde_json::from_str(&session.call(TREE, &json!({})).0).unwrap_or_default();
    let arguments = json!({ "node": tree.pointer("/rows/0/key").cloned().unwrap_or_default() });

    // Act
    let not_allowed = session.call("command_solution-explorer_add-existing-project", &arguments);
    allow_opening_solutions(&session, true);
    let without_path = session.call("command_solution-explorer_add-existing-project", &arguments);

    // Assert
    assert!(not_allowed.1 && not_allowed.0.contains(OPEN_SOLUTIONS.name), "{not_allowed:?}");
    assert!(without_path.1 && without_path.0.contains("path"), "{without_path:?}");
    let additions: Value = serde_json::from_str(&session.call(ADDITIONS, &json!({})).0).unwrap_or_default();
    assert_eq!(additions.get("additions"), Some(&json!([])), "{additions}");
}
