//! End-to-end tests with the real host and the .NET SDK. They need no network. Run `dotnet build host` first.

use std::{
    env, fs, io, iter,
    path::{Path, PathBuf},
};

use rustide_build::BuildOptions;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::MessageFromHost;
use rustide_user_interface::{CommandDispatcher, LanguageHost, StatusMessage};
use rustide_workspace::{
    HostLaunchOptions, LanguageHostClient, LanguageHostEvent, ProjectState,
    fixtures::{FakeLanguageHost, persons_clearance},
};
use serde_json::json;

use crate::build_shell::{BUILD_SOLUTION, BuildShell, CANCEL};

/// The source file of a project that builds a program.
const PROGRAM: &str = "internal static class Program { private static void Main() { } }";

/// What the file of a project says that builds a program.
const PROGRAM_TYPE: &str = "<PropertyGroup><OutputType>Exe</OutputType></PropertyGroup>";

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

/// Writes the library `name` with the source file `Code.cs` into `shell`'s solution folder; `more` is added to its project file.
fn write_library(shell: &BuildShell, name: &str, code: &str, more: &str) -> io::Result<()> {
    fs::create_dir_all(shell.path_of(name))?;
    fs::write(shell.path_of(name).join("Code.cs"), code)?;
    let project = format!(r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup>{more}</Project>"#);
    fs::write(shell.path_of(name).join(format!("{name}.csproj")), project)?;
    fs::write(shell.path_of("nuget.config"), "<configuration><packageSources><clear /></packageSources></configuration>")
}

/// Covers items 1 to 6, 10 and 12 of "What the host has to deliver" as a user sees them, and BUILDBASE-026: the output files can be deleted afterwards.
#[test]
fn build_solution_when_one_project_does_not_compile_should_show_its_error_and_build_the_other() {
    // Arrange
    let host = real_host().expect("the host was built");
    let solution = r#"<Solution><Project Path="Good/Good.csproj" /><Project Path="Bad/Bad.csproj" /></Solution>"#;
    let shell = BuildShell::with_options(FakeLanguageHost::default(), BuildOptions::new(host), solution).expect("the shell can be set up");
    write_library(&shell, "Good", "public class Good;", "").expect("the project can be written");
    write_library(&shell, "Bad", "public class Bad\n{\n    int x = missing;\n}\n", "").expect("the project can be written");
    shell.open_solution().expect("the solution can be opened");

    // Act
    shell.run(BUILD_SOLUTION);
    let ended_as = shell.wait_for_end();

    // Assert
    assert_eq!(ended_as, "failed", "output: {:#?}", shell.lines());
    let current = shell.current();
    assert_eq!((&current["succeededCount"], &current["failedCount"], &current["errorCount"]), (&json!(1), &json!(1), &json!(1)));
    let entries = shell.state("error-list.entries")["entries"].clone();
    let error = entries.as_array().and_then(|all| all.iter().find(|entry| entry["severity"] == json!("error"))).cloned().unwrap_or_default();
    assert_eq!((&error["code"], &error["project"], &error["line"], &error["column"]), (&json!("CS0103"), &json!("Bad"), &json!(3), &json!(13)));
    assert!(error["file"].as_str().is_some_and(|file| Path::new(file).ends_with("Bad/Code.cs")), "unexpected entry: {error}");
    let output = shell.path_of("Good/bin/Debug/net11.0/Good.dll");
    assert!(output.exists(), "the good project was not built");
    assert!(fs::remove_file(&output).is_ok(), "a process keeps the output file open");
}

/// Returns the program that a start of the project at `project` starts, as the language host has reported it, or `None` while the project is not read.
fn program_of(shell: &BuildShell, project: &Path) -> Option<PathBuf> {
    shell.context.read(|app| match shell.solution.read(app).session()?.project_state(project)? {
        ProjectState::Loaded(loaded) => loaded.start_target.as_ref().map(|target| PathBuf::from(&target.command)),
        ProjectState::Loading | ProjectState::Failed { .. } | ProjectState::Outdated { .. } | ProjectState::Unloaded => None,
    })
}

/// Covers BUILDCONFIG-021 and STARTBAR-015 as a user meets them: after a reference was added, the language host reads the project again in the active pair of
/// the solution, Debug and Any CPU, and what is then to be started is the program that the build of that pair has made.
///
/// What is wrong without it: the project was read for a platform called "Any CPU", which no project knows, so the start target was in a folder of that name.
#[test]
fn start_target_when_a_reference_was_added_should_be_the_program_that_the_build_makes() {
    // Arrange
    let host = real_host().expect("the host was built");
    let client = LanguageHostClient::start(host.clone());
    let solution = r#"<Solution><Project Path="App/App.csproj" /><Project Path="Library/Library.csproj" /></Solution>"#;
    let shell = BuildShell::with_options(FakeLanguageHost::default(), BuildOptions::new(host), solution).expect("the shell can be set up");
    let (code, output_type) =
        ("internal static class Program { private static void Main() { } }", "<PropertyGroup><OutputType>Exe</OutputType></PropertyGroup>");
    write_library(&shell, "App", code, output_type).expect("the project can be written");
    write_library(&shell, "Library", "public class Library;", "").expect("the project can be written");
    shell.context.update(|app| LanguageHost::set(app, client));
    shell.open_solution().expect("the solution can be opened");
    let (project, library) = (shell.path_of("App").join("App.csproj"), shell.path_of("Library").join("Library.csproj"));
    let reference = format!(r#"{output_type}<ItemGroup><ProjectReference Include="../Library/Library.csproj" /></ItemGroup>"#);
    write_library(&shell, "App", code, &reference).expect("the project can be written");

    // Act
    let is_taken = shell.context.update(|app| shell.solution.update(app, |service, context| service.change_references(&project, &[library], &[], context)));
    let is_read = shell.wait_until(|waiting| program_of(waiting, &project).is_some());
    shell.run(BUILD_SOLUTION);
    let ended_as = shell.wait_for_end();

    // Assert
    assert!(is_taken && is_read, "the project was not read again");
    assert_eq!(ended_as, "succeeded", "output: {:#?}", shell.lines());
    let program = program_of(&shell, &project).expect("the project builds a program");
    assert!(program.is_absolute() && program.exists(), "the build did not make {}", program.display());
}

/// Covers BUILDCONFIG-024, BUILDCONFIG-025 and STARTBAR-015 as a user meets them right after a solution was opened: the program to be started is the one that a
/// build of the active pair makes, where the solution file gives the project another platform, and where it gives it another configuration too.
#[test]
fn start_target_when_a_solution_was_opened_should_be_the_program_that_the_build_makes() {
    for own_pair in [r#"<Platform Project="AnyCPU" />"#, r#"<BuildType Project="Release" /><Platform Project="AnyCPU" />"#] {
        // Arrange
        let host = real_host().expect("the host was built");
        let names = r#"<Configurations><BuildType Name="Debug" /><Platform Name="x64" /></Configurations>"#;
        let solution = format!(r#"<Solution>{names}<Project Path="App/App.csproj">{own_pair}</Project></Solution>"#);
        let shell = BuildShell::with_host(host, &solution).expect("the shell can be set up");
        write_library(&shell, "App", PROGRAM, PROGRAM_TYPE).expect("the project can be written");

        // Act
        shell.open_solution().expect("the solution can be opened");

        // Assert
        let program = program_of(&shell, &shell.path_of("App").join("App.csproj")).expect("the project builds a program");
        shell.run(BUILD_SOLUTION);
        assert_eq!(shell.wait_for_end(), "succeeded", "output: {:#?}", shell.lines());
        assert!(program.is_absolute() && program.exists(), "{own_pair}: the build did not make {}", program.display());
    }
}

/// Covers BUILDCONFIG-021 and BUILDCONFIG-024 as a user meets them after choosing the platform x64, which the solution file maps to `AnyCPU` and Release of the
/// project: the project is read again, and the program to be started is the one that a build of the new pair makes.
#[test]
fn start_target_when_another_platform_is_chosen_should_be_the_program_that_the_build_makes() {
    // Arrange
    let host = real_host().expect("the host was built");
    let names = r#"<Configurations><BuildType Name="Debug" /><Platform Name="Any CPU" /><Platform Name="x64" /></Configurations>"#;
    let own_pair = r#"<BuildType Solution="Debug|x64" Project="Release" /><Platform Solution="Debug|x64" Project="AnyCPU" />"#;
    let solution = format!(r#"<Solution>{names}<Project Path="App/App.csproj">{own_pair}</Project></Solution>"#);
    let shell = BuildShell::with_host(host.clone(), &solution).expect("the shell can be set up");
    write_library(&shell, "App", PROGRAM, PROGRAM_TYPE).expect("the project can be written");
    shell.context.update(|app| LanguageHost::set(app, LanguageHostClient::start(host)));
    shell.open_solution().expect("the solution can be opened");
    let project = shell.path_of("App").join("App.csproj");
    let before = program_of(&shell, &project).expect("the project builds a program");

    // Act
    let outcome = shell.run_with("build.set-platform", &CommandArguments::default().with("name", "x64"));
    let is_read = shell.wait_until(|waiting| !waiting.context.read(|app| waiting.solution.read(app).is_reading_projects()));
    shell.run(BUILD_SOLUTION);
    let ended_as = shell.wait_for_end();

    // Assert
    assert_eq!((outcome, is_read, ended_as.as_str()), (CommandOutcome::Completed, true, "succeeded"), "output: {:#?}", shell.lines());
    let program = program_of(&shell, &project).expect("the project builds a program");
    assert_ne!(program, before);
    assert!(program.is_absolute() && program.exists(), "the build did not make {}", program.display());
}

/// Covers BUILDBASE-021: the language services answer while a build hangs, and after it was stopped by force.
#[test]
fn language_services_when_a_build_hangs_and_is_stopped_should_go_on_answering() {
    // Arrange
    let host = real_host().expect("the host was built");
    let client = LanguageHostClient::start(host.clone());
    let solution = r#"<Solution><Project Path="Endless/Endless.csproj" /></Solution>"#;
    let shell = BuildShell::with_options(FakeLanguageHost::default(), BuildOptions::new(host), solution).expect("the shell can be set up");
    let marker = shell.path_of("started");
    // The language host evaluates the project with a design-time build, which must not hang.
    let wait = if cfg!(windows) { "ping -n 600 127.0.0.1" } else { "sleep 600" };
    let target = r#"<Target Name="Hang" BeforeTargets="CoreCompile" Condition="'$(DesignTimeBuild)' != 'true'">"#;
    let endless = format!(r#"{target}<WriteLinesToFile File="{}" Lines="started" /><Exec Command="{wait}" /></Target>"#, marker.display());
    write_library(&shell, "Endless", "public class Endless;", &endless).expect("the project can be written");
    shell.open_solution().expect("the solution can be opened");
    let ask = || {
        let pending = client.open_workspace(&shell.path_of("Shop.slnx"), persons_clearance());
        shell.wait_for(pending)
    };
    let before = ask();

    // Act
    shell.run(BUILD_SOLUTION);
    let hangs = shell.wait_until(|_| marker.exists());
    let during = ask();
    shell.run(CANCEL);
    let ended_as = shell.wait_for_end();
    let after = ask();

    // Assert
    assert!(hangs, "the build did not get that far: {:#?}", shell.lines());
    assert_eq!(ended_as, "cancelled");
    for (moment, answer) in [("before", before), ("during", during), ("after", after)] {
        assert!(matches!(answer, Some(Ok(MessageFromHost::OpenWorkspaceResponse(_)))), "{moment} the build: {answer:?}");
    }
    let events: Vec<_> = iter::from_fn(|| client.events().try_recv().ok()).collect();
    assert!(events.contains(&LanguageHostEvent::Started), "the language host did not start: {events:?}");
    assert!(!events.iter().any(|event| matches!(event, LanguageHostEvent::Stopped { .. })), "the language host stopped: {events:?}");
    assert!(fs::remove_dir_all(shell.path_of("Endless")).is_ok(), "a process of the build still uses the project's folder");
}

/// Sets up a shell with the open solution `Shop` and the real language host for its language services, whose project then gets a target that writes the file
/// `started` into the solution's folder and does nothing else, as an agent can write it with an editor. Returns the shell and the path of that file.
///
/// # Errors
///
/// Returns why something could not be set up.
fn shell_with_a_project_that_writes_a_file() -> Result<(BuildShell, PathBuf), String> {
    let host = real_host()?;
    let client = LanguageHostClient::start(host.clone());
    let names = r#"<Configurations><BuildType Name="Debug" /><BuildType Name="Release" /></Configurations>"#;
    let solution = format!(r#"<Solution>{names}<Project Path="App/App.csproj" /></Solution>"#);
    let shell = BuildShell::with_options(FakeLanguageHost::default(), BuildOptions::new(host), &solution)?;
    write_library(&shell, "App", "public class App;", "").map_err(|error| error.to_string())?;
    shell.open_solution()?;
    shell.context.update(|app| LanguageHost::set(app, client));
    let marker = shell.path_of("started");
    let target = format!(r#"<Target Name="Mark"><WriteLinesToFile File="{}" Lines="started" /></Target>"#, marker.display());
    let properties = "<PropertyGroup><TargetFramework>net11.0</TargetFramework></PropertyGroup>";
    let project = format!(r#"<Project Sdk="Microsoft.NET.Sdk" InitialTargets="Mark">{properties}{target}</Project>"#);
    fs::write(shell.path_of("App").join("App.csproj"), project).map_err(|error| error.to_string())?;
    Ok((shell, marker))
}

/// Covers BUILDCONFIG-062 and ADR 0006, Open Solutions, with the real language host: an agent without the permission that chooses another configuration does
/// not get a target of the project file run.
///
/// The hole when this was written: the command was harmless, the language host loaded the solution again, and the target ran.
#[test]
fn set_configuration_when_an_agent_lacks_open_solutions_should_run_no_target_of_a_project_file() {
    // Arrange
    let (shell, marker) = shell_with_a_project_that_writes_a_file().expect("the shell can be set up");
    let arguments = CommandArguments::default().with("name", "Release");

    // Act
    let outcome = shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| {
            CommandDispatcher::run(CommandId::new("build.set-configuration"), &arguments, agent_app)
        })
    });

    // Assert
    let is_refused = matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Open Solutions"));
    let has_run = !is_refused && shell.wait_until(|_| marker.exists());
    assert!(!has_run && !marker.exists(), "a target of the project file ran for an agent without a permission: {outcome:?}");
    assert!(is_refused, "{outcome:?}");
}

/// Covers BUILDCONFIG-021 and ADR 0006, "People are never asked for one", with the real language host: a person who chooses another configuration has the
/// solution loaded again, which runs what its project files say. This is why agents need the permission.
#[test]
fn set_configuration_when_a_person_chooses_should_load_the_solution_with_the_targets_of_its_project_files() {
    // Arrange
    let (shell, marker) = shell_with_a_project_that_writes_a_file().expect("the shell can be set up");

    // Act
    let outcome = shell.run_with("build.set-configuration", &CommandArguments::default().with("name", "Release"));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(shell.wait_until(|_| marker.exists()), "the language host did not run the target of the project file");
}

/// Covers OUTSIDE-070, OUTSIDE-072 and OUTSIDE-074 as a user meets them: a `Directory.Build.props` that a checkout brings, changes or takes away counts for the
/// project that takes it. While the project file is broken or gone the project keeps its contents, and the status bar says why.
#[test]
fn follow_files_when_shared_and_project_files_change_should_read_the_project_with_them() {
    // Arrange
    let host = real_host().expect("the host was built");
    let client = LanguageHostClient::start(host.clone());
    let solution = r#"<Solution><Project Path="Library/Library.csproj" /></Solution>"#;
    let shell = BuildShell::with_options(FakeLanguageHost::default(), BuildOptions::new(host), solution).expect("the shell can be set up");
    write_library(&shell, "Library", "public class Library;", "").expect("the project can be written");
    shell.context.update(|app| LanguageHost::set(app, client));
    shell.open_solution().expect("the solution can be opened");
    let (project, shared) = (shell.path_of("Library").join("Library.csproj"), shell.path_of("Directory.Build.props"));
    let with_namespace = |name: &str| format!("<Project><PropertyGroup><RootNamespace>{name}</RootNamespace></PropertyGroup></Project>");
    let seen = |asked: &BuildShell| {
        asked.context.read(|app| {
            let state = asked.solution.read(app).session()?.project_state(&project)?;
            Some((state.has_failed(), state.last_evaluated()?.root_namespace.clone()?))
        })
    };
    let follow = |path: &Path| {
        let paths = vec![path.to_path_buf()];
        shell.context.update(|app| shell.solution.update(app, |service, context| service.follow_files(paths.into(), context)));
    };
    follow(&project);
    assert!(shell.wait_until(|waiting| seen(waiting) == Some((false, "Library".to_owned()))), "the project was not read");
    let project_text = fs::read_to_string(&project).expect("the project file can be read");
    for (case, path, text, is_broken, namespace) in [
        ("the shared file comes", &shared, Some(with_namespace("First")), false, "First"),
        ("the shared file changes", &shared, Some(with_namespace("Second")), false, "Second"),
        ("the project file breaks", &project, Some("<<<<<<< HEAD\n<Project>".to_owned()), true, "Second"),
        ("the project file is gone", &project, None, true, "Second"),
        ("the project file is back", &project, Some(project_text), false, "Second"),
        ("the shared file is gone", &shared, None, false, "Library"),
    ] {
        // The language host may still be reading the file for its language services.
        let is_changed = shell.wait_until(|_| text.as_ref().map_or_else(|| fs::remove_file(path), |written| fs::write(path, written)).is_ok());
        assert!(is_changed, "case: {case}");

        // Act
        follow(path);
        let is_followed = shell.wait_until(|waiting| seen(waiting) == Some((is_broken, namespace.to_owned())));

        // Assert
        shell.settle();
        let status = shell.context.read(StatusMessage::text);
        assert!(is_followed, "case: {case}: {:?}: {status}", seen(&shell));
        assert_eq!(status.contains("Library.csproj could not be read again"), is_broken, "case: {case}: {status}");
    }
}
