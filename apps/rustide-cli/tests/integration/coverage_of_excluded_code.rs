//! An end-to-end test of code coverage with the real host, the test platform of the .NET SDK and the collector that comes with Rustide: what has the attribute
//! `ExcludeFromCodeCoverage` counts nowhere (COVERAGE-060). It needs no network: the sample's tests use the packages that `dotnet build host` has restored for
//! the host's own tests. Run `dotnet build host` first, in a shell in which `build/environment.ps1` says where the collector is.

use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::real_host_shell::RealHostShell;

/// The state of the results.
const RESULTS: &str = "state_code-coverage_results";

/// What ends each line of [`LIBRARY`] that must count.
const COUNTS: &str = "// counts";

/// The source of the library. Each member stands on a line of its own, so that the lines that count say which members do.
const LIBRARY: &str = r#"using System.Diagnostics.CodeAnalysis;
namespace Shop.Core;
public class Cart
{
    public int Count() { return 1; } // counts
    [ExcludeFromCodeCoverage] public int Ordinary() { return 1; }
    [ExcludeFromCodeCoverage(Justification = "a reason")] public async Task<int> Asynchronous() { await Task.Yield(); return 1; }
    [ExcludeFromCodeCoverage] public IEnumerable<int> Iterator() { yield return 1; }
    [ExcludeFromCodeCoverage] public int WithLambda() { Func<int> one = () => { return 1; }; return one(); }
    [ExcludeFromCodeCoverage] public int WithLocalFunction() { int One() { return 1; } return One(); }
    [ExcludeFromCodeCoverage] public int Property { get { return 1; } }
    public int OneAccessor { [ExcludeFromCodeCoverage] get { return 1; } }
    [ExcludeFromCodeCoverage] public Cart() { Console.Write(""); }
}
[ExcludeFromCodeCoverage]
public class Excluded
{
    public int Ordinary() { return 1; }
    public async Task<int> Asynchronous() { await Task.Yield(); return 1; }
    public class Nested { public int Ordinary() { return 1; } }
}
[ExcludeFromCodeCoverage]
public class Base { public virtual int Inherited() { return 1; } }
public class Derived : Base
{
    public int Own() { return 1; } // counts
}
[ExcludeFromCodeCoverage]
public partial class Parts { public int First() { return 1; } }
public partial class Parts { public int Second() { return 1; } }
[ExcludeFromCodeCoverage]
public record struct Price(int Amount) { public int Double() { return Amount * 2; } }
"#;

/// The source of a library that is left out as a whole.
const EXCLUDED_LIBRARY: &str = "[assembly: System.Diagnostics.CodeAnalysis.ExcludeFromCodeCoverage]\nnamespace Shop.Rules;\npublic static class Rule\n{\n    public static int Limit() { return 1; }\n}\n";

/// The test, which reaches both libraries.
const TESTS: &str = "using Shop.Core;\nusing Shop.Rules;\nusing Xunit;\nnamespace Shop.Tests;\npublic class CartTests\n{\n    [Fact]\n    public void Counts() { Assert.Equal(3, new Cart().Count() + new Derived().Own() + Rule.Limit()); }\n}\n";

/// Returns the package references of the host's own tests that a test project needs, so that the sample asks for versions that are on this machine.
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

/// Writes the solution into a new folder and builds it.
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
    let project = |properties: &str, items: &str| {
        format!(
            r#"<Project Sdk="Microsoft.NET.Sdk"><PropertyGroup><TargetFramework>net11.0</TargetFramework><ImplicitUsings>enable</ImplicitUsings>{properties}</PropertyGroup><ItemGroup>{items}</ItemGroup></Project>"#
        )
    };
    let libraries = r#"<ProjectReference Include="../Shop.Core/Shop.Core.csproj" /><ProjectReference Include="../Shop.Rules/Shop.Rules.csproj" />"#;
    write("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>")?;
    write(
        "Shop.slnx",
        r#"<Solution><Project Path="Shop.Core/Shop.Core.csproj" /><Project Path="Shop.Rules/Shop.Rules.csproj" /><Project Path="Shop.Tests/Shop.Tests.csproj" /></Solution>"#,
    )?;
    write("Shop.Core/Shop.Core.csproj", &project("", ""))?;
    write("Shop.Core/Cart.cs", LIBRARY)?;
    write("Shop.Rules/Shop.Rules.csproj", &project("", ""))?;
    write("Shop.Rules/Rule.cs", EXCLUDED_LIBRARY)?;
    write("Shop.Tests/Shop.Tests.csproj", &project("<OutputType>Exe</OutputType>", &format!("{}{libraries}", test_packages()?)))?;
    write("Shop.Tests/CartTests.cs", TESTS)?;
    let dotnet = env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from);
    let build = Command::new(dotnet)
        .args(["build", "Shop.slnx", "-nologo", "-maxcpucount:2"])
        .current_dir(folder.path())
        .output()
        .map_err(|error| format!("dotnet could not be started: {error}"))?;
    if build.status.success() { Ok(folder) } else { Err(String::from_utf8_lossy(&build.stdout).into_owned()) }
}

/// Returns the state that the tool `tool` reads.
fn state(shell: &RealHostShell, tool: &str) -> Value {
    shell.agent_call(tool, &json!({})).0
}

/// Returns the texts at `pointer` of each entry of the list `list` of `state`.
fn texts(state: &Value, list: &str, pointer: &str) -> BTreeSet<String> {
    let entries = state.get(list).and_then(Value::as_array).into_iter().flatten();
    entries.filter_map(|entry| entry.pointer(pointer)?.as_str()).map(str::to_owned).collect()
}

/// Covers COVERAGE-060: what the attribute stands on, and all that is written inside of it, has no line and no class in the results. What derives from an
/// excluded class counts, and an assembly that is left out as a whole is not there.
#[test]
fn run_tests_when_code_is_excluded_by_the_attribute_should_leave_it_out_everywhere() {
    // Arrange
    let folder = built_solution().expect("the sample solution can be built");
    let library = folder.path().join("Shop.Core").join("Cart.cs");
    let shell = RealHostShell::with_solution_in(folder).expect("the solution opens");
    shell.wait_until("the test is found", || state(&shell, "state_test-explorer_tests").get("testCount") == Some(&json!(1)));
    shell.wait_until("the search for tests is over", || state(&shell, "state_test-explorer_run").get("isFinding") == Some(&json!(false)));

    // Act
    let started = shell.person_runs("test.run-all", &[]);
    shell.wait_until("the run has ended", || {
        let results = state(&shell, RESULTS);
        results.get("isRunning") == Some(&json!(false)) && results.get("endedAt").is_some_and(|ended| !ended.is_null())
    });
    let results = state(&shell, RESULTS);
    let chosen = shell.person_runs("code-coverage.choose-file", &[("path", &library.to_string_lossy())]);
    let lines = state(&shell, "state_code-coverage_file");

    // Assert
    assert!(!matches!(started, CommandOutcome::Failed { .. }), "the run did not start: {started:?}");
    assert_eq!(chosen, CommandOutcome::Completed);
    let names = ["Shop.Core.Cart", "Shop.Core.Derived", "Shop.Tests.CartTests"].map(str::to_owned);
    assert_eq!(texts(&results, "classes", "/name"), BTreeSet::from(names), "{results}");
    assert_eq!(texts(&results, "classes", "/assembly"), BTreeSet::from(["Shop.Core", "Shop.Tests"].map(str::to_owned)));
    let expected: Vec<usize> = (1..).zip(LIBRARY.lines()).filter(|(_, line)| line.ends_with(COUNTS)).map(|(number, _)| number).collect();
    let counted = lines.get("lines").and_then(Value::as_array).into_iter().flatten();
    let counted: Vec<usize> = counted.filter_map(|line| usize::try_from(line.get("line")?.as_u64()?).ok()).collect();
    assert_eq!(counted, expected, "{lines}");
}
