//! An end-to-end test with the real host for packages and the .NET SDK. Its only source is a folder, so it needs no network. Run `dotnet build host` first.

use std::{
    env,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use rustide_commands::{CommandArguments, CommandId};
use rustide_packages_window::PackagesOptions;
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};
use serde_json::json;

use crate::packages_shell::plain_shell;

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

/// Covers NUGET-045, NUGET-046, NUGET-047 and NUGET-063: the real host starts for the window, lists the source of the solution and searches the folder.
#[test]
fn browse_when_the_real_host_runs_should_ask_the_folder() {
    // Arrange
    let options = PackagesOptions::new(real_host().expect("the host was built"));
    let (context, solution, _documents) = plain_shell(&options).expect("the shell starts");
    let mut files = SolutionOnDisk::new();
    files.add_project("App", &["Program.cs"]);
    let folder = files.solution_path().parent().map(Path::to_path_buf).expect("the solution is in a folder");
    let configuration = "<configuration><packageSources><clear /><add key=\"Shelf\" value=\"Shelf\" /></packageSources></configuration>";
    std::fs::write(folder.join("nuget.config"), configuration).expect("the folder is writable");
    std::fs::create_dir(folder.join("Shelf")).expect("the folder is writable");
    let load = files.load();
    context.update(|app| solution.update(app, |service, service_context| service.open_load(load, service_context)));
    let run = |id, name: Option<&str>, value| {
        let arguments = name.map_or_else(CommandArguments::default, |name| CommandArguments::default().with(name, value));
        context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        context.run_until_parked();
    };
    let state = || context.read(|app| StateRegistry::read(app, "packages.window")).unwrap_or_default();
    let deadline = Instant::now() + WAIT_LIMIT;
    let wait_until = |is_met: &dyn Fn() -> bool| {
        while !is_met() && Instant::now() < deadline {
            thread::park_timeout(Duration::from_millis(10));
            context.executor().advance_clock(Duration::from_millis(2));
            context.run_until_parked();
        }
    };
    wait_until(&|| context.read(|app| solution.read(app).session().is_some()));

    // Act
    run("packages.manage", None, "");
    run("packages.show-page", Some("page"), "browse");
    wait_until(&|| state()["isLoading"] == false);

    // Assert
    let state = state();
    assert_eq!((&state["sources"][0]["name"], &state["isLoading"]), (&json!("Shelf"), &json!(false)), "{state}");
    assert_eq!((&state["sourceTroubles"], &state["message"]), (&json!([]), &json!(null)), "{state}");
}
