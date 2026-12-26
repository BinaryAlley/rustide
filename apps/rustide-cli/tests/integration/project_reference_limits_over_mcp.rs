//! The behavior tests of what follows, through MCP, when an agent changes the references between projects (specs/solution-explorer/references.md, REFS-053 and
//! REFS-055; specs/options/mcp-page.md, MCPOPTIONS-061, MCPOPTIONS-065 and MCPOPTIONS-066): the project file is a file that the build reads, so nothing
//! is evaluated for the agent without Open Solutions, and taking a reference away needs Delete Files.

use std::{collections::BTreeSet, fs, io};

use gpui::VisualTestContext;
use rustide::{main_window_bounds, open_main_window};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::MessageToHost;
use rustide_user_interface::{
    CommandDispatcher, DELETE_FILES, OPEN_SOLUTIONS, RUN_PROGRAMS, StatusMessage,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on},
};
use rustide_workspace::fixtures::{FakeLanguageHost, SampleSolutionFolder};
use serde_json::json;

use crate::new_files_over_mcp::{ADD_NEW_ITEM, FilesSession, node};

/// The tool that adds references or opens the dialog for them.
const ADD_PROJECT_REFERENCE: &str = "command_solution-explorer_add-project-reference";

/// The tool that turns a check of the dialog over.
const TOGGLE_REFERENCE: &str = "command_solution-explorer_toggle-reference";

/// The tool of the dialog's OK.
const CONFIRM_REFERENCES: &str = "command_solution-explorer_confirm-references";

/// The tool that removes a reference.
const REMOVE: &str = "command_solution-explorer_remove";

/// What an agent without Open Solutions is told (MCPOPTIONS-043).
const REFUSAL: &str = "This did not run. It needs the permission Open Solutions, which is off for AI agents. Only the user can turn it on, in Tools > Options > MCP > Dangerous Actions.";

/// What the status bar says while Rustide waits for a person (MCPOPTIONS-065).
pub(crate) const WAITING: &str =
    "Rustide has not read the projects again, because an AI agent changed files that they are built from. Build the solution or open it again to go on.";

/// The project whose references change.
const LIBRARY: &str = "Sample.Library";

/// The project that it references, which a person adds to, whose evaluation shows that none was asked for before.
pub(crate) const STANDARD: &str = "Sample.Standard";

/// The key of the reference below the project.
const REFERENCE: &str = "/|dependencies/Projects/Sample.Standard";

/// How an agent changes the references of [`LIBRARY`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// By the command, with the project to add.
    Command,
    /// With OK in a dialog that it has opened.
    ItsOwnDialog,
    /// With OK in a dialog that a person has opened and in which a person has checked the project.
    DialogOfAPerson,
    /// With Remove on the reference in the tree. Delete Files is on.
    Remove,
}

impl Way {
    /// Every way.
    const ALL: [Self; 4] = [Self::Command, Self::ItsOwnDialog, Self::DialogOfAPerson, Self::Remove];

    /// Has the agent of `session` change the references in `files` this way, and returns the text of the last result and whether it is an error.
    fn change(self, session: &FilesSession, files: &SampleSolutionFolder) -> (String, bool) {
        let library = node(files, LIBRARY, "");
        let standard = files.project_path(STANDARD).to_string_lossy().into_owned();
        match self {
            Self::Command => session.call(ADD_PROJECT_REFERENCE, &json!({ "node": library, "projects": STANDARD })),
            Self::ItsOwnDialog => {
                session.call(ADD_PROJECT_REFERENCE, &json!({ "node": library }));
                session.call(TOGGLE_REFERENCE, &json!({ "project": standard }));
                session.call(CONFIRM_REFERENCES, &json!({}))
            }
            Self::DialogOfAPerson => {
                session.run_as_a_person("solution-explorer.add-project-reference", &[("node", &library)]);
                session.run_as_a_person("solution-explorer.toggle-reference", &[("project", &standard)]);
                session.call(CONFIRM_REFERENCES, &json!({}))
            }
            Self::Remove => {
                session.context.update(|app| switch_agent_permissions_on(app, &[DELETE_FILES.name]));
                session.call(REMOVE, &json!({ "node": node(files, LIBRARY, REFERENCE) }))
            }
        }
    }

    /// Returns the files of a solution in which [`LIBRARY`] references [`STANDARD`] already if this way takes the reference away.
    ///
    /// # Errors
    ///
    /// Returns why the files could not be written.
    fn files(self) -> io::Result<SampleSolutionFolder> {
        let files = SampleSolutionFolder::new(0)?;
        if self == Self::Remove {
            fs::write(files.project_path(LIBRARY), REFERENCING)?;
        }
        Ok(files)
    }

    /// Returns whether the project file in `files` has the reference that this way leaves in it, or lacks the one that it takes away.
    fn is_done(self, files: &SampleSolutionFolder) -> bool {
        let text = fs::read_to_string(files.project_path(LIBRARY)).unwrap_or_default();
        text.contains("Sample.Standard.csproj") != (self == Self::Remove)
    }
}

/// The text of the file of [`LIBRARY`] while it references [`STANDARD`].
const REFERENCING: &str = "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <ProjectReference Include=\"..\\Sample.Standard\\Sample.Standard.csproj\" />\n  </ItemGroup>\n</Project>\n";

/// Returns what `host` was asked to read, in this order, until it was asked for all of `wanted`: the names of the projects of an evaluation, or `solution` for
/// a load. `None` when that does not come.
pub(crate) fn read_until(host: &FakeLanguageHost, wanted: &[&str]) -> Option<Vec<String>> {
    let mut process = host.next_start()?;
    process.send_ready().ok()?;
    let mut read = Vec::new();
    while !wanted.iter().all(|name| read.iter().any(|found| found == name)) {
        let message = process.receive()?;
        if let MessageToHost::EvaluateProjectsRequest(request) = &message {
            let names = request.project_paths.iter().filter_map(|path| path.rsplit(['/', '\\']).next()?.strip_suffix(".csproj").map(str::to_owned));
            read.extend(names);
        } else if matches!(message, MessageToHost::OpenWorkspaceRequest(_)) {
            read.push("solution".to_owned());
        }
    }
    Some(read)
}

/// Runs the command `id` with `arguments` for an agent for whom exactly the permissions called `names_on` are on.
fn run_as_an_agent(session: &FilesSession, names_on: &[&'static str], id: &'static str, arguments: &CommandArguments) -> CommandOutcome {
    let names_on: BTreeSet<&'static str> = names_on.iter().copied().collect();
    session.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| {
            CommandDispatcher::run(CommandId::new(id), arguments, agent_app)
        })
    })
}

/// Has the agent of `session` add the file `name` to [`LIBRARY`], and returns whether it was refused because it lacks Open Solutions.
pub(crate) fn is_refused_to_add(session: &FilesSession, files: &SampleSolutionFolder, name: &str) -> bool {
    let (text, is_error) = session.call(ADD_NEW_ITEM, &json!({ "node": node(files, LIBRARY, ""), "name": name }));
    is_error && text.contains(REFUSAL)
}

/// Covers REFS-053 with MCPOPTIONS-061 and MCPOPTIONS-065: whichever way an agent changes the references, the change is made and shown, and nothing is read for
/// it. The status bar says so. What a person starts comes first, and then everything that has waited.
#[test]
fn serve_mcp_when_an_agent_changes_references_should_read_nothing_until_a_person_goes_on() {
    let mut problems = Vec::new();
    for way in Way::ALL {
        // Arrange
        let files = way.files().expect("the files can be written");
        let host = FakeLanguageHost::default();
        let session = FilesSession::with_host(&files, &host).expect("the session can be set up");

        // Act
        let changed = way.change(&session, &files);

        // Assert
        let status = session.context.read(StatusMessage::text).to_string();
        let tree = session.call("command_solution-explorer_select-node", &json!({ "node": node(&files, LIBRARY, REFERENCE) }));
        session.run_as_a_person("solution-explorer.add-new-item", &[("node", &node(&files, STANDARD, "")), ("name", "Order.cs")]);
        assert!(!changed.1 && way.is_done(&files), "case: {way:?}: {changed:?}");
        assert_eq!(tree.1, way == Way::Remove, "case: {way:?}: the tree follows at once: {tree:?}");
        // What the person did is read first, then the solution as a whole.
        let read = read_until(&host, &["solution"]).unwrap_or_default();
        if status != WAITING || read != [STANDARD, "solution"] {
            problems.push(format!("case: {way:?}: the status bar says {status:?}, and this was read: {read:?}"));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Covers REFS-053 with MCPOPTIONS-061: a project file whose references an agent has changed is one that an agent has written. Adding an item and building need
/// Open Solutions from then on, also after a person has added an item, and no more once a person has opened the solution again.
#[test]
fn serve_mcp_when_an_agent_has_changed_references_should_need_open_solutions_for_what_evaluates() {
    for way in Way::ALL {
        // Arrange
        let files = way.files().expect("the files can be written");
        let session = FilesSession::with_files(&files).expect("the session can be set up");
        way.change(&session, &files);

        // Act
        let after_the_change = is_refused_to_add(&session, &files, "First.cs");
        let build = run_as_an_agent(&session, &[RUN_PROGRAMS.name], "build.build-solution", &CommandArguments::default());
        session.run_as_a_person("solution-explorer.add-new-item", &[("node", &node(&files, STANDARD, "")), ("name", "Order.cs")]);
        let after_an_item = is_refused_to_add(&session, &files, "Second.cs");
        let (load, solution) = (files.load(), session.workbench.solution.clone());
        session.context.update(|app| {
            CommandDispatcher::run_for(app, CommandOrigin::User, |person_app| {
                solution.update(person_app, |service, service_context| service.open_load(load, service_context));
            });
        });
        files.finish_everything();
        session.context.run_until_parked();
        let after_opening = is_refused_to_add(&session, &files, "Third.cs");

        // Assert
        assert!(way.is_done(&files), "case: {way:?}");
        assert_eq!(build, CommandOutcome::Failed { message: REFUSAL.to_owned() }, "case: {way:?}");
        assert_eq!((after_the_change, after_an_item, after_opening), (true, true, false), "case: {way:?}");
        assert!(files.path("Sample.Library/Third.cs").is_file(), "case: {way:?}");
    }
}

/// Covers REFS-053: with Open Solutions the project and the solution are read at once. The agent has not decided for the user, so once the permission is off,
/// what evaluates is refused again.
#[test]
fn serve_mcp_when_an_agent_with_open_solutions_changes_references_should_read_them_at_once() {
    for way in Way::ALL {
        // Arrange
        let files = way.files().expect("the files can be written");
        let host = FakeLanguageHost::default();
        let session = FilesSession::with_host(&files, &host).expect("the session can be set up");
        session.context.update(|app| switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]));

        // Act
        way.change(&session, &files);

        // Assert
        let status = session.context.read(StatusMessage::text).to_string();
        session.context.update(|app| switch_agent_permissions_off(app, &[OPEN_SOLUTIONS.name]));
        assert!(way.is_done(&files), "case: {way:?}");
        assert_ne!(status, WAITING, "case: {way:?}");
        assert_eq!(read_until(&host, &[LIBRARY, "solution"]).map(|read| read.len()), Some(2), "case: {way:?}: both, and nothing else");
        assert!(is_refused_to_add(&session, &files, "Order.cs"), "case: {way:?}");
    }
}

/// Covers REFS-053, "also holds when an agent has written something else before": a change of references is not refused then as adding an item is, and nothing
/// is read for it. A person's change of references loads the solution, so the agent may add items afterwards.
#[test]
fn serve_mcp_when_an_agent_has_written_a_build_file_should_still_change_references_until_a_person_does() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    fs::write(files.path("Directory.Build.props"), "<Project />\n").expect("the file can be written");
    let host = FakeLanguageHost::default();
    let session = FilesSession::with_host(&files, &host).expect("the session can be set up");
    session.call("command_file_open-file", &json!({ "path": files.path("Directory.Build.props").to_string_lossy() }));
    session.call("command_editor_insert-text", &json!({ "text": " " }));
    session.call("command_file_save", &json!({}));

    // Act
    let is_refused_before = is_refused_to_add(&session, &files, "First.cs");
    let changed = Way::Command.change(&session, &files);
    session.run_as_a_person("solution-explorer.add-project-reference", &[("node", &node(&files, STANDARD, "")), ("projects", "Sample.Listing")]);
    let is_refused_afterwards = is_refused_to_add(&session, &files, "Second.cs");

    // Assert
    assert!(is_refused_before, "the agent has written what the build reads");
    assert!(!changed.1 && Way::Command.is_done(&files), "{changed:?}");
    assert_eq!(read_until(&host, &[STANDARD]).unwrap_or_default(), [STANDARD], "nothing was read before the person's change");
    assert!(!is_refused_afterwards, "a person has had the solution loaded");
}

/// Covers REFS-055 for Edit > Delete, which removes the selected reference while the tree is in use: an agent needs Delete Files for it.
#[test]
fn serve_mcp_when_an_agent_deletes_the_selected_reference_should_need_delete_files() {
    // Arrange
    let files = Way::Remove.files().expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");
    session.context.update(|app| {
        let bounds = main_window_bounds(app, false);
        open_main_window(app, &session.workbench, bounds);
    });
    session.context.run_until_parked();
    let main = session.context.windows().into_iter().next().expect("the main window is open");
    let mut window = VisualTestContext::from_window(main, &session.context);
    window.update(|opened, _| opened.activate_window());
    session.run_as_a_person("view.solution-explorer", &[]);
    session.run_as_a_person("solution-explorer.select-node", &[("node", &node(&files, LIBRARY, REFERENCE))]);
    window.run_until_parked();

    // Act
    let refused = session.call("command_edit_delete", &json!({}));
    let is_there_after_the_refusal = !Way::Remove.is_done(&files);
    session.context.update(|app| switch_agent_permissions_on(app, &[DELETE_FILES.name]));
    let removed = session.call("command_edit_delete", &json!({}));

    // Assert
    assert!(refused.1 && refused.0.contains(DELETE_FILES.name), "{refused:?}");
    assert!(is_there_after_the_refusal, "nothing is written after a refusal");
    assert!(!removed.1 && Way::Remove.is_done(&files), "with the permission it goes: {removed:?}");
}

/// Covers RESTORE-051 and RESTORE-048: a reference that an agent adds is a project file that an agent has written. Nothing is restored after it, and with Run
/// Programs alone the agent cannot have it restored either.
#[test]
fn serve_mcp_when_an_agent_added_a_reference_should_need_open_solutions_to_restore() {
    // Arrange
    let files = Way::Command.files().expect("the files can be written");
    let host = FakeLanguageHost::default();
    let session = FilesSession::with_host(&files, &host).expect("the session can be set up");
    session.context.update(|app| switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]));

    // Act
    let added = Way::Command.change(&session, &files);
    let (refusal, is_refused) = session.call("command_packages_restore", &json!({}));

    // Assert
    assert!(!added.1 && Way::Command.is_done(&files), "{added:?}");
    assert!(is_refused && refusal.contains(REFUSAL), "{refusal}");
    let (state, _) = session.call("state_packages_restore", &json!({}));
    assert!(state.contains("\"isRunning\":false") && state.contains("\"startedBy\":null"), "something was restored: {state}");
}
