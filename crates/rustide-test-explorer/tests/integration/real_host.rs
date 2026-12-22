//! End-to-end tests with the real host, the .NET SDK and its test platform: the language host loads the solution, and hosts of their own find and run its
//! tests. They need no network: the sample test project uses the packages that `dotnet build host` has restored for the host's own tests. Run
//! `dotnet build host` first.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use rustide_commands::CommandOutcome;
use rustide_test_explorer::TestExplorerOptions;
use rustide_workspace::{HostLaunchOptions, fixtures::FakeLanguageHost};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::test_explorer_shell::TestExplorerShell;

/// How long the real host may take to find or to run the tests of the sample project before a test gives up: the .NET SDK and the test platform start slowly on
/// a machine that is busy.
const REAL_HOST_LIMIT: Duration = Duration::from_secs(240);

/// The tests of the sample project: one passes, one fails with a message, one is left out.
const SCORE_TESTS: &str = r#"using Xunit;

namespace Shop.Tests;

public class ScoreTests
{
    [Fact]
    public void Adds_the_points() => Assert.Equal(4, 2 + 2);

    [Fact]
    public void Fails() => Assert.Fail("as it should");

    [Fact(Skip = "not today")]
    public void Is_left_out() { }
}
"#;

/// Returns the program that runs .NET: the one `RUSTIDE_DOTNET` names, or else `dotnet`.
fn dotnet() -> PathBuf {
    env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from)
}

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
    Ok(HostLaunchOptions::new(dotnet(), assembly))
}

/// Returns the package references of the host's own tests that a test project needs, so that the sample project asks for versions that are on this machine.
///
/// # Errors
///
/// Returns why the project file of the host's tests could not be read.
fn test_packages() -> Result<String, String> {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../host/Rustide.Host.Tests/Rustide.Host.Tests.csproj");
    let text = fs::read_to_string(&project).map_err(|error| format!("{}: {error}", project.display()))?;
    let needed = ["\"Microsoft.NET.Test.Sdk\"", "\"xunit.v3\"", "\"xunit.runner.visualstudio\""];
    let references: Vec<&str> = text.lines().map(str::trim).filter(|line| needed.iter().any(|name| line.contains(name))).collect();
    if references.len() == needed.len() { Ok(references.concat()) } else { Err(format!("{} names {references:?}", project.display())) }
}

/// Writes a solution with one test project into a new folder and builds it, as the user has done before tests can be found.
///
/// # Errors
///
/// Returns what could not be written, or what the build said when it failed.
fn built_solution() -> Result<TempDir, String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let write = |relative: &str, text: &str| {
        let path = folder.path().join(relative);
        path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&path, text)).map_err(|error| format!("{}: {error}", path.display()))
    };
    let project = format!(
        r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net11.0</TargetFramework><OutputType>Exe</OutputType></PropertyGroup><ItemGroup>{}</ItemGroup></Project>"#,
        test_packages()?
    );
    write("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>")?;
    write("Shop.slnx", r#"<Solution><Project Path="Shop.Tests/Shop.Tests.csproj" /></Solution>"#)?;
    write("Shop.Tests/Shop.Tests.csproj", &project)?;
    write("Shop.Tests/ScoreTests.cs", SCORE_TESTS)?;
    let build = Command::new(dotnet())
        .args(["build", "Shop.slnx", "-nologo", "-maxcpucount:2"])
        .current_dir(folder.path())
        .output()
        .map_err(|error| format!("dotnet could not be started: {error}"))?;
    if build.status.success() { Ok(folder) } else { Err(String::from_utf8_lossy(&build.stdout).into_owned()) }
}

/// Covers TESTEXP-010, TESTEXP-032, TESTEXP-033, TESTEXP-038 and TESTEXP-120 to TESTEXP-128 as a user sees them, and items 1 to 3 and 7 of "What the host has
/// to deliver": the tests of a built project are found after the solution is opened, a run gives each its result, and the built file can be deleted afterwards.
#[test]
fn run_all_when_the_real_host_finds_and_runs_the_tests_should_show_each_result() {
    // Arrange
    let host = real_host().expect("the host was built");
    let folder = built_solution().expect("the sample solution can be built");
    let shell = TestExplorerShell::with_options(FakeLanguageHost::default(), TestExplorerOptions::new(host.clone()), host).expect("the shell can be set up");
    let states = |found: &TestExplorerShell| {
        let tests = found.fields("state").into_iter().filter(|(name, _)| ["Adds_the_points", "Fails", "Is_left_out"].contains(&name.as_str()));
        tests.collect::<Vec<(String, Value)>>()
    };

    // Act
    shell.open_solution_at(folder.path().join("Shop.slnx"), REAL_HOST_LIMIT).expect("the solution can be opened");
    let is_found = shell.wait_within(REAL_HOST_LIMIT, |found| states(found).len() == 3 && found.run_state("isFinding") == json!(false));
    let found = states(&shell);
    let started = shell.run("test.run-all", &[]);
    let has_ended = shell.wait_within(REAL_HOST_LIMIT, |ended| ended.last_run("number") == json!(1));

    // Assert
    assert!(is_found, "the tests were not found: {:?}, {}, output: {:#?}", shell.names(), shell.state("test-explorer.run"), shell.output_lines());
    let not_run = |name: &str| (name.to_owned(), json!("notRun"));
    assert_eq!(found, [not_run("Adds_the_points"), not_run("Fails"), not_run("Is_left_out")]);
    assert!(matches!(started, CommandOutcome::Started { operation: 1 }), "the run did not start: {started:?}");
    assert!(has_ended, "the run did not end: {}, output: {:#?}", shell.state("test-explorer.run"), shell.output_lines());
    let counts = ["ending", "testCount", "passedCount", "failedCount", "skippedCount"].map(|field| shell.last_run(field));
    assert_eq!(counts, [json!("finished"), json!(3), json!(1), json!(1), json!(1)], "output: {:#?}", shell.output_lines());
    let state = |name: &str, state: &str| (name.to_owned(), json!(state));
    assert_eq!(states(&shell), [state("Adds_the_points", "passed"), state("Fails", "failed"), state("Is_left_out", "skipped")]);
    let messages = shell.fields("message");
    let message_of = |name: &str| messages.iter().find(|(row, _)| row == name).and_then(|(_, message)| message.as_str()).unwrap_or_default().to_owned();
    assert!(message_of("Fails").contains("as it should"), "the message of the failed test: {messages:?}");
    assert!(message_of("Is_left_out").contains("not today"), "the reason of the skipped test: {messages:?}");
    let built = folder.path().join("Shop.Tests/bin/Debug/net11.0/Shop.Tests.dll");
    assert!(built.exists(), "the project was not built where the host looks");
    assert!(fs::remove_file(&built).is_ok(), "a process keeps the built file open");
}
