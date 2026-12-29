//! Behavior tests of AGENTS.md rules 61 to 63 for creating projects: an agent lists the kinds and creates a project through MCP alone, with the real language
//! host and the .NET SDK (NEWPROJ-055, NEWPROJ-089, NEWPROJ-091, NEWPROJ-097 and NEWPROJ-098). They need no network. Run `dotnet build host` first.

use std::{
    env, fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use rustide_commands::CommandOutcome;
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

use crate::{existing_projects_over_mcp::allow_opening_solutions, find_in_files_over_mcp::SharedWorkbench};

/// The tool that creates a project in the open solution.
const ADD_NEW: &str = "command_file_add-new-project";

/// The tool that creates a project with a new solution.
const NEW: &str = "command_file_new-project";

/// The tool that lists the kinds.
const LIST_KINDS: &str = "command_new-project_list-kinds";

/// The tool that reads the kinds.
const KINDS: &str = "state_new-project_kinds";

/// The tool that reads the creations.
const CREATIONS: &str = "state_new-project_creations";

/// The tool that reads the last restore.
const RESTORE: &str = "state_packages_restore";

/// How long the host may take. It is started for the test, on a computer that may be busy.
const WAIT_LIMIT: Duration = Duration::from_secs(150);

/// Returns how to start the real host: the one `RUSTIDE_HOST_PATH` names, or else the one `dotnet build host` makes.
///
/// # Errors
///
/// Returns what to do when there is none.
pub(crate) fn real_host() -> Result<HostLaunchOptions, String> {
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../host/Rustide.Host/bin/Debug/net11.0/Rustide.Host.dll");
    let assembly = env::var_os("RUSTIDE_HOST_PATH").map_or(built, PathBuf::from);
    if !assembly.exists() {
        return Err(format!("{} does not exist; run `dotnet build host` first", assembly.display()));
    }
    let dotnet = env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    Ok(HostLaunchOptions::new(dotnet, assembly))
}

/// Reads the state of the tool `tool` until `is_met` holds for it, and returns the last one that was read.
fn read_until(shared: &SharedWorkbench, tool: &str, is_met: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + WAIT_LIMIT;
    loop {
        let (state, has_failed) = shared.agent_call(tool, json!({}));
        if has_failed || is_met(&state) || Instant::now() > deadline {
            return state;
        }
        thread::park_timeout(Duration::from_millis(50));
    }
}

/// Covers NEWPROJ-055, NEWPROJ-089, NEWPROJ-091, NEWPROJ-092 and NEWPROJ-093: an agent finds the kind for a console program, creates one in the open solution
/// once the user allows it, and reads how that went. The files are those of the SDK.
#[test]
fn serve_mcp_when_an_agent_creates_a_project_with_the_real_host_should_add_it_to_the_solution() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.add_project("App", &[]);
    files.write("Shop/App/App.csproj", "<Project Sdk=\"Microsoft.NET.Sdk\" />");
    let shared = SharedWorkbench::with_host(&files, Vec::new(), real_host().expect("the host was built")).expect("the workbench can be created");
    let creation = json!({ "kind": "console", "name": "Gate", "options": "UseProgramMain=true" });

    // Act
    let listing = shared.agent_call(LIST_KINDS, json!({ "kind": "console", "language": "C#" }));
    let kinds = read_until(&shared, KINDS, |state| state["result"] != json!("running"));
    let not_allowed = shared.agent_call(ADD_NEW, creation.clone());
    let is_allowed = allow_opening_solutions(&shared);
    let started = shared.agent_call(ADD_NEW, creation);
    let creations = read_until(&shared, CREATIONS, |state| state["creations"][0]["result"] != json!("running"));

    // Assert
    assert!(!listing.1, "listing needs no permission: {listing:?}");
    assert_eq!((&kinds["kindCount"], &kinds["kinds"][0]["kind"]), (&json!(1), &json!("console")), "{kinds}");
    assert!(kinds["kinds"][0]["editions"].to_string().contains("UseProgramMain"), "{kinds}");
    assert!(not_allowed.1, "creating needs a permission: {not_allowed:?}");
    assert!(is_allowed && !started.1, "{started:?}");
    assert_eq!(creations["creations"][0]["result"], json!("succeeded"), "{creations}");
    let program = fs::read_to_string(files.path("Shop/Gate/Program.cs")).unwrap_or_default();
    assert!(program.contains("static void Main") && program.contains("namespace Gate"), "{program}");
    let solution = fs::read_to_string(files.solution_path()).unwrap_or_default();
    assert!(solution.contains("Gate/Gate.csproj"), "{solution}");
}

/// Covers NEWPROJ-056, NEWPROJ-097 and NEWPROJ-098: through MCP nothing is listed for or created in a folder outside, and a new solution inside replaces the
/// open one.
#[test]
fn serve_mcp_when_an_agent_creates_a_solution_with_the_real_host_should_stay_in_its_folders() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.add_project("App", &[]);
    fs::create_dir_all(files.path("Outside")).expect("the folder can be made");
    let shared = SharedWorkbench::with_host(&files, Vec::new(), real_host().expect("the host was built")).expect("the workbench can be created");
    let is_allowed = allow_opening_solutions(&shared);
    let new = |location: &str| json!({ "kind": "classlib", "name": "Core", "solutionName": "River", "location": files.path(location) });

    // Act
    let refused = [shared.agent_call(LIST_KINDS, json!({ "folder": files.path("Outside") })), shared.agent_call(NEW, new("Outside"))];
    let started = shared.agent_call(NEW, new("Shop/New"));
    let creations = read_until(&shared, CREATIONS, |state| state["creations"][0]["result"] != json!("running"));
    let (solution, _) = shared.agent_call("state_workspace_solution", json!({}));

    // Assert
    assert!(is_allowed, "the user can switch the permission on");
    assert!(refused.iter().all(|(_, has_failed)| *has_failed), "{refused:?}");
    assert_eq!(creations["creationCount"], json!(1), "what was refused is not remembered: {creations}");
    assert!(!started.1, "{started:?}");
    assert_eq!(creations["creations"][0]["result"], json!("succeeded"), "{creations}");
    assert!(files.everything_below("Outside").is_empty());
    assert_eq!(solution["name"], json!("River"), "{solution}");
    assert!(files.path("Shop/New/River/Core/Class1.cs").exists());
}

/// Returns the row of the project `name` that `tree`, a state of the Solution Explorer, has, or null.
fn project_row(tree: &Value, name: &str) -> Value {
    let rows = tree.get("rows").and_then(Value::as_array);
    let is_wanted = |row: &&Value| row.get("text").and_then(Value::as_str).is_some_and(|text| text == name);
    rows.and_then(|all| all.iter().find(is_wanted).cloned()).unwrap_or_default()
}

/// Covers NEWPROJ-043: the first project of a new solution is its startup project, selected and expanded in the tree with its code file open. Another project
/// that is created then is selected in its place, and the startup project stays.
#[test]
fn serve_mcp_when_two_projects_are_created_with_the_real_host_should_start_the_first() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.add_project("App", &[]);
    let shared = SharedWorkbench::with_host(&files, Vec::new(), real_host().expect("the host was built")).expect("the workbench can be created");
    let is_allowed = allow_opening_solutions(&shared);
    let wanted = |name: &str, others: Value| {
        let mut all = json!({ "kind": "console", "name": name });
        if let (Some(fields), Value::Object(more)) = (all.as_object_mut(), others) {
            fields.extend(more);
        }
        all
    };
    // The projects are read once they can be started.
    let read = |count: usize, selected: &str| {
        let startup = read_until(&shared, "state_debug_startup-items", |state| state["itemCount"] == json!(count));
        let tree = read_until(&shared, "state_solution-explorer_tree", |state| project_row(state, selected)["isSelected"] == json!(true));
        (startup, project_row(&tree, selected))
    };

    // Act
    let first = shared.agent_call(NEW, wanted("Walnut", json!({ "solutionName": "River", "location": files.path("Shop/New") })));
    let after_the_first = read_until(&shared, CREATIONS, |state| state["creations"][0]["result"] != json!("running"));
    let (startup, first_row) = read(1, "Walnut");
    let second = shared.agent_call(ADD_NEW, wanted("Acorn", json!({})));
    let after_the_second = read_until(&shared, CREATIONS, |state| state["creations"][1]["result"] == json!("succeeded"));
    let (startup_then, second_row) = read(2, "Acorn");
    let (documents, _) = shared.agent_call("state_shell_documents", json!({}));

    // Assert
    assert!(is_allowed && !first.1 && !second.1, "{first:?} {after_the_first} {second:?} {after_the_second}");
    let is_walnut = |state: &Value| state["startupProject"].as_str().is_some_and(|path| path.ends_with("Walnut.csproj"));
    assert!(is_walnut(&startup) && is_walnut(&startup_then), "{startup} {startup_then}");
    for row in [&first_row, &second_row] {
        assert_eq!((&row["isSelected"], &row["expansion"]), (&json!(true), &json!("expanded")), "{first_row} {second_row}");
    }
    let open = documents["documents"].as_array().map_or(0, Vec::len);
    assert_eq!(open, 2, "both code files are open: {documents}");
}

/// Covers NEWPROJ-062 and RESTORE-001: a person's new solution is restored exactly once, by what restores after every opening. A second call of the creation
/// would be the last restore that the state tells, and one of the command.
#[test]
fn new_project_when_a_person_creates_a_solution_with_the_real_host_should_restore_it_once() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.add_project("App", &[]);
    let shared = SharedWorkbench::with_host(&files, Vec::new(), real_host().expect("the host was built")).expect("the workbench can be created");
    let location = files.path("Shop/New").to_string_lossy().into_owned();

    // Act
    let started = shared.person_runs("file.new-project", &[("kind", "classlib"), ("name", "Core"), ("solutionName", "River"), ("location", &location)]);
    let creations = read_until(&shared, CREATIONS, |state| state["creations"][0]["result"] != json!("running"));
    let restore = read_until(&shared, RESTORE, |state| !state["startedBy"].is_null() && state["isRunning"] == json!(false));

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
    let creation = &creations["creations"][0];
    assert_eq!((&creation["result"], creation.get("restoreRefusal")), (&json!("succeeded"), None), "{creations}");
    assert_eq!(restore["startedBy"], json!("opening"), "{restore}");
    assert!(files.path("Shop/New/River/Core/obj/project.assets.json").exists(), "{restore}");
}
