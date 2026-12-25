//! The behavior tests of what an agent may still start through MCP after it has written a file that the build reads (specs/options/mcp-page.md, MCPOPTIONS-061;
//! specs/solution-explorer/file-operations.md, FILEOP-210 and FILEOP-211; ADR 0006, Open Solutions): evaluating a project can run what its files say.

use std::{collections::BTreeSet, fs};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::MessageToHost;
use rustide_user_interface::{CommandDispatcher, OPEN_SOLUTIONS, SolutionService};
use rustide_workspace::fixtures::{FakeLanguageHost, SampleSolutionFolder};
use serde_json::json;

use crate::new_files_over_mcp::{ADD_NEW_FOLDER, ADD_NEW_ITEM, CONFIRM_NEW_ITEM, FilesSession, node};

/// What an agent without Open Solutions is told (MCPOPTIONS-043).
const REFUSAL: &str = "This did not run. It needs the permission Open Solutions, which is off for AI agents. Only the user can turn it on, in Tools > Options > MCP > Dangerous Actions.";

/// The project that the agent adds to.
const LIBRARY: &str = "Sample.Library";

/// The project that a person adds to, whose evaluation shows that none was asked for before.
const STANDARD: &str = "Sample.Standard";

/// The project file of [`LIBRARY`].
const LIBRARY_FILE: &str = "Sample.Library/Sample.Library.csproj";

/// Has the agent of `session` open the file `name` of `files`, type a blank in it and save it, and returns whether each step worked and the file changed.
fn write_as_the_agent(session: &FilesSession, files: &SampleSolutionFolder, name: &str) -> bool {
    let path = files.path(name);
    let before = fs::read_to_string(&path).unwrap_or_default();
    let steps = [
        session.call("command_file_open-file", &json!({ "path": path.to_string_lossy() })),
        session.call("command_editor_insert-text", &json!({ "text": " " })),
        session.call("command_file_save", &json!({})),
    ];
    let has_changed = fs::read_to_string(&path).is_ok_and(|after| after != before);
    steps.iter().all(|(_, is_error)| !is_error) && has_changed
}

/// Has the agent of `session` add the file `name` to the project `project`, and returns the text of the result and whether it is an error.
fn add_as_the_agent(session: &FilesSession, files: &SampleSolutionFolder, project: &str, name: &str) -> (String, bool) {
    session.call(ADD_NEW_ITEM, &json!({ "node": node(files, project, ""), "name": name }))
}

/// Returns the projects that `host` is asked to evaluate first.
fn first_evaluation(host: &FakeLanguageHost) -> Option<Vec<String>> {
    let mut process = host.next_start()?;
    process.send_ready().ok()?;
    let message = process.receive_until(|message| matches!(message, MessageToHost::EvaluateProjectsRequest(_)))?;
    if let MessageToHost::EvaluateProjectsRequest(request) = message { Some(request.project_paths) } else { None }
}

/// Runs the command `id` with `arguments` for an agent for whom exactly the permissions called `names_on` are on, and lets nothing else happen.
fn start_as_an_agent(session: &FilesSession, names_on: &[&'static str], id: &'static str, arguments: &CommandArguments) -> CommandOutcome {
    let names_on: BTreeSet<&'static str> = names_on.iter().copied().collect();
    session.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| {
            CommandDispatcher::run(CommandId::new(id), arguments, agent_app)
        })
    })
}

/// Covers MCPOPTIONS-061 and FILEOP-210: after an agent has saved a file that the build reads, whatever its kind and the case of its letters, what the agent
/// starts evaluates nothing. Adding an item is refused before anything is made. What a person starts is evaluated as always, and is the first evaluation that
/// the language host is asked for.
///
/// The hole when this was written: the item was added, and the language host evaluated the project that the agent had changed.
#[test]
fn serve_mcp_when_an_agent_has_written_a_file_the_build_reads_should_evaluate_nothing_for_it() {
    let written = [
        LIBRARY_FILE,
        "SampleSolution.slnx",
        "Directory.Build.props",
        "directory.packages.PROPS",
        "Directory.Solution.anything",
        "Shared.props",
        "Shared.TARGETS",
        "Shared.tasks",
        "Shared.shproj",
        "Other.sln",
        "Other.slnf",
        "MSBuild.rsp",
        "Sample.Library/Sample.Library.csproj.user",
        "Global.json",
        "nuget.config",
    ];
    for name in written {
        // Arrange
        let files = SampleSolutionFolder::new(0).expect("the files can be written");
        if !files.path(name).exists() {
            fs::write(files.path(name), "<Project />\n").expect("the file can be written");
        }
        let host = FakeLanguageHost::default();
        let session = FilesSession::with_host(&files, &host).expect("the session can be set up");
        let is_written = write_as_the_agent(&session, &files, name);

        // Act
        let file = add_as_the_agent(&session, &files, LIBRARY, "Order.cs");
        let folder = session.call(ADD_NEW_FOLDER, &json!({ "node": node(&files, LIBRARY, ""), "name": "Orders" }));

        // Assert
        let was_made = files.path("Sample.Library/Order.cs").exists() || files.path("Sample.Library/Orders").exists();
        let by_a_person = session.run_as_a_person("solution-explorer.add-new-item", &[("node", &node(&files, STANDARD, "")), ("name", "Order.cs")]);
        assert!(is_written, "case: {name}: the agent could not write the file");
        assert!(file.1 && file.0.contains(REFUSAL), "case: {name}: {file:?}");
        assert!(folder.1 && folder.0.contains(REFUSAL), "case: {name}: {folder:?}");
        assert!(!was_made, "case: {name}: a refused command made something");
        assert!(matches!(by_a_person, CommandOutcome::Started { .. }), "case: {name}: {by_a_person:?}");
        assert_eq!(first_evaluation(&host), Some(vec![files.project_path(STANDARD).to_string_lossy().into_owned()]), "case: {name}");
    }
}

/// Covers MCPOPTIONS-061: a file that the build does not read leaves everything as it was, also when its name resembles one that it reads.
#[test]
fn serve_mcp_when_an_agent_has_written_any_other_file_should_still_let_it_add_items() {
    for name in
        ["Sample.Library/Models/Customer.cs", "readme.md", "Sample.Library/props.txt", "Sample.Library/Directory.cs.txt", "Sample.Library/global.json.md"]
    {
        // Arrange
        let files = SampleSolutionFolder::new(0).expect("the files can be written");
        if !files.path(name).exists() {
            fs::write(files.path(name), "text\n").expect("the file can be written");
        }
        let session = FilesSession::with_files(&files).expect("the session can be set up");
        let is_written = write_as_the_agent(&session, &files, name);

        // Act
        let (text, is_error) = add_as_the_agent(&session, &files, LIBRARY, "Order.cs");

        // Assert
        assert!(is_written, "case: {name}: the agent could not write the file");
        assert!(!is_error, "case: {name}: {text}");
        assert!(files.path("Sample.Library/Order.cs").is_file(), "case: {name}");
    }
}

/// Covers MCPOPTIONS-061, "It counts from the moment the writing begins": an agent gains nothing by adding an item before its save has ended.
#[test]
fn run_when_an_agent_adds_an_item_while_its_project_file_is_being_saved_should_refuse() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");
    session.call("command_file_open-file", &json!({ "path": files.path(LIBRARY_FILE).to_string_lossy() }));
    session.call("command_editor_insert-text", &json!({ "text": " " }));
    let adding = CommandArguments::default().with("node", node(&files, LIBRARY, "")).with("name", "Order.cs");

    // Act
    start_as_an_agent(&session, &[], "file.save", &CommandArguments::default());
    let added = start_as_an_agent(&session, &[], "solution-explorer.add-new-item", &adding);
    session.context.run_until_parked();

    // Assert
    assert_eq!(added, CommandOutcome::Failed { message: REFUSAL.to_owned() });
    assert!(!files.path("Sample.Library/Order.cs").exists());
}

/// Covers MCPOPTIONS-061 and FILEOP-211, "needs Open Solutions from the start": an agent cannot add a file that the build reads, alone, in a list, in a folder
/// that is made with it, or with a dialog that a person opened. Nothing of the list is made. With the permission it is made.
#[test]
fn serve_mcp_when_an_agent_adds_a_file_the_build_reads_should_need_open_solutions() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");
    let key = node(&files, LIBRARY, "");
    let names = ["Extra.props", "Directory.Build.targets", "GLOBAL.JSON", "NuGet.Config", "Other.csproj", "Build/Extra.targets", "Order.cs, Extra.rsp"];

    // Act
    let refused = names.map(|name| (name, add_as_the_agent(&session, &files, LIBRARY, name)));
    session.run_as_a_person("solution-explorer.add-new-item", &[("node", &key)]);
    session.run_as_a_person("solution-explorer.set-new-item-name", &[("name", "Dialog.props")]);
    let confirmed = session.call(CONFIRM_NEW_ITEM, &json!({}));
    // While the dialog is open, nothing else can be added (FILEOP-032).
    session.run_as_a_person("solution-explorer.cancel-new-item", &[]);

    // Assert
    let made = ["Extra.props", "Directory.Build.targets", "GLOBAL.JSON", "NuGet.Config", "Other.csproj", "Build", "Order.cs", "Extra.rsp", "Dialog.props"]
        .into_iter()
        .filter(|name| files.path(LIBRARY).join(name).exists())
        .collect::<Vec<_>>();
    let adding = CommandArguments::default().with("node", key.as_str()).with("name", "Extra.props");
    let allowed = start_as_an_agent(&session, &[OPEN_SOLUTIONS.name], "solution-explorer.add-new-item", &adding);
    session.context.run_until_parked();
    for (name, (text, is_error)) in &refused {
        assert!(*is_error && text.contains(REFUSAL), "case: {name}: {text}");
    }
    assert!(confirmed.1 && confirmed.0.contains(REFUSAL), "the dialog: {confirmed:?}");
    assert_eq!(made, Vec::<&str>::new());
    assert!(matches!(allowed, CommandOutcome::Started { .. }), "{allowed:?}");
    assert!(files.path("Sample.Library/Extra.props").is_file(), "with the permission the file is made");
}

/// Covers MCPOPTIONS-061, "When it ends": a person who opens the solution again has decided to load what is there, so the agent may add items again. An agent
/// that opens it, which takes Open Solutions, has not decided that for the user.
#[test]
fn open_load_when_an_agent_has_written_a_project_file_should_let_it_add_items_again_only_when_a_person_opened_the_solution() {
    for (origin, is_refused_afterwards) in [(CommandOrigin::User, false), (CommandOrigin::Agent(None), true)] {
        // Arrange
        let files = SampleSolutionFolder::new(0).expect("the files can be written");
        let session = FilesSession::with_files(&files).expect("the session can be set up");
        let is_written = write_as_the_agent(&session, &files, LIBRARY_FILE);
        let before = add_as_the_agent(&session, &files, LIBRARY, "Before.cs");
        let (load, solution) = (files.load(), session.workbench.solution.clone());

        // Act
        session.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, origin, [OPEN_SOLUTIONS.name].into(), |origin_app| {
                solution.update(origin_app, |service: &mut SolutionService, service_context| service.open_load(load, service_context));
            });
        });
        files.finish_everything();
        session.context.run_until_parked();
        let after = add_as_the_agent(&session, &files, LIBRARY, "After.cs");

        // Assert
        assert!(is_written, "{origin:?}: the agent could not write the file");
        assert!(before.1 && before.0.contains(REFUSAL), "{origin:?}: {before:?}");
        assert_eq!((after.1, after.0.contains(REFUSAL)), (is_refused_afterwards, is_refused_afterwards), "{origin:?}: {after:?}");
        assert_eq!(files.path("Sample.Library/After.cs").exists(), !is_refused_afterwards, "{origin:?}");
    }
}

/// Covers MCPOPTIONS-061 with ADR 0006, point 3: once the user has switched Open Solutions on, an agent adds items after it has changed the project file.
#[test]
fn run_when_an_agent_with_open_solutions_adds_an_item_after_changing_the_project_file_should_add_it() {
    // Arrange
    let files = SampleSolutionFolder::new(0).expect("the files can be written");
    let session = FilesSession::with_files(&files).expect("the session can be set up");
    let is_written = write_as_the_agent(&session, &files, LIBRARY_FILE);
    let adding = CommandArguments::default().with("node", node(&files, LIBRARY, "")).with("name", "Order.cs");

    // Act
    let outcome = start_as_an_agent(&session, &[OPEN_SOLUTIONS.name], "solution-explorer.add-new-item", &adding);
    session.context.run_until_parked();

    // Assert
    assert!(is_written, "the agent could not write the file");
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert!(files.path("Sample.Library/Order.cs").is_file());
}
