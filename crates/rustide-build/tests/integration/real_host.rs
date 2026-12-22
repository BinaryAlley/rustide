//! End-to-end tests with the real host and the .NET SDK. They need no network. Run `dotnet build host` first.

use std::{
    env, fs, io, iter,
    path::{Path, PathBuf},
};

use rustide_build::BuildOptions;
use rustide_host_protocol::{MessageFromHost, MessageToHost, OpenWorkspaceRequest};
use rustide_workspace::{HostLaunchOptions, LanguageHostClient, LanguageHostEvent, fixtures::FakeLanguageHost};
use serde_json::json;

use crate::build_shell::{BUILD_SOLUTION, BuildShell, CANCEL};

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
        let solution_path = shell.path_of("Shop.slnx").to_string_lossy().into_owned();
        let pending = client
            .request(|request_id| MessageToHost::OpenWorkspaceRequest(OpenWorkspaceRequest { request_id, solution_path, configuration: None, platform: None }));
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
