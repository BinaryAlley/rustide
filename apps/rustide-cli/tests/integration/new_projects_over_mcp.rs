//! Behavior tests of AGENTS.md rules 61 to 63 for creating projects: an agent lists the kinds and creates a project through MCP alone, with the real language
//! host and the .NET SDK (NEWPROJ-055, NEWPROJ-089, NEWPROJ-091, NEWPROJ-097 and NEWPROJ-098). They need no network. Run `dotnet build host` first.

use std::{
    env, fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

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

/// How long the host may take. It is started for the test, on a computer that may be busy.
const WAIT_LIMIT: Duration = Duration::from_secs(150);

/// Returns how to start the real host: the one `RUSTIDE_HOST_PATH` names, or else the one `dotnet build host` makes.
///
/// # Errors
///
/// Returns what to do when there is none.
fn real_host() -> Result<HostLaunchOptions, String> {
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
    assert!(not_allowed.1 && not_allowed.0.to_string().contains("Open Solutions"), "{not_allowed:?}");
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
    for (answer, has_failed) in &refused {
        assert!(*has_failed && answer.to_string().contains("outside the folders AI agents may use"), "{answer}");
    }
    assert!(!started.1, "{started:?}");
    assert_eq!(creations["creations"][0]["result"], json!("succeeded"), "{creations}");
    assert!(files.everything_below("Outside").is_empty());
    assert_eq!(solution["name"], json!("River"), "{solution}");
    assert!(files.path("Shop/New/River/Core/Class1.cs").exists());
}
