//! An end-to-end test of Diagnostic Tools with the debugger that Rustide ships and the .NET SDK: a small program of our own is built, debugged and measured. It
//! needs no network. Run `build/install-tools.ps1` first, which installs both, and dot-source `build/environment.ps1`.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use rustide_debug_adapter::DebugAdapterLaunchOptions;
use rustide_user_interface::DebugService;
use serde_json::Value;

use crate::diagnostic_shell::{DiagnosticShell, launch_of};

/// The program. It works, collects its garbage, throws and catches an exception and writes a line, over and over, until the file that its argument names
/// exists.
const PROGRAM: &str = r#"
while (!System.IO.File.Exists(args[0]))
{
    System.GC.Collect(1);
    try { throw new System.FormatException("no number"); } catch (System.FormatException) { }
    System.Console.WriteLine("round");
    var watch = System.Diagnostics.Stopwatch.StartNew();
    while (watch.ElapsedMilliseconds < 100) { }
}
"#;

/// Returns the .NET SDK's program: the one `RUSTIDE_DOTNET` names, or else `dotnet` on the search path.
fn dotnet() -> PathBuf {
    env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from)
}

/// Builds [`PROGRAM`] in `folder` and returns the assembly.
///
/// # Errors
///
/// Returns what went wrong, with what the build wrote.
fn build_program(folder: &Path) -> Result<PathBuf, String> {
    let project =
        "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net11.0</TargetFramework></PropertyGroup></Project>";
    fs::write(folder.join("Program.cs"), PROGRAM)
        .and_then(|()| fs::write(folder.join("Shop.App.csproj"), project))
        .and_then(|()| fs::write(folder.join("nuget.config"), "<configuration><packageSources><clear /></packageSources></configuration>"))
        .map_err(|error| format!("the project could not be written: {error}"))?;
    let build = Command::new(dotnet())
        .args(["build", "--nologo", "--disable-build-servers", "-nodeReuse:false", "-c", "Debug"])
        .current_dir(folder)
        .output()
        .map_err(|error| format!("the .NET SDK could not be started: {error}"))?;
    let assembly = folder.join("bin/Debug/net11.0/Shop.App.dll");
    if build.status.success() && assembly.exists() {
        Ok(assembly)
    } else {
        Err(format!("the program was not built: {}{}", String::from_utf8_lossy(&build.stdout), String::from_utf8_lossy(&build.stderr)))
    }
}

/// Returns the number at `pointer` in what was collected, or 0.
fn number(shell: &DiagnosticShell, pointer: &str) -> f64 {
    shell.collected(pointer).as_f64().unwrap_or(0.0)
}

/// Covers DIAGTOOLS-041, DIAGTOOLS-043, DIAGTOOLS-045, DIAGTOOLS-100, DIAGTOOLS-140 and DIAGTOOLS-143 to DIAGTOOLS-145 with a real program under the real
/// debugger: its memory, its work, its collections, its exceptions and its output arrive; a pause lets the time stand still; at the end the time and the values
/// stand still, and once the runtime had its moment to tell the last collections, nothing comes any more.
#[test]
fn session_when_a_real_program_is_debugged_should_show_what_it_does_until_it_ends() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder for the program can be made");
    let assembly = build_program(folder.path()).expect("the program is built");
    let end_file = folder.path().join("end");
    let arguments = [&assembly, &end_file].map(|path| path.to_string_lossy().into_owned()).to_vec();
    let shell = DiagnosticShell::new().expect("the shell opens");
    let debugger = DebugAdapterLaunchOptions::from_environment();
    let has_event = |waiting: &DiagnosticShell, wanted: &str| waiting.events().iter().any(|event| event == wanted);
    let count = |waiting: &DiagnosticShell| waiting.collected("/memory/valueCount").as_u64().unwrap_or(0);

    // Act
    shell.begin_debugging(launch_of(&dotnet().to_string_lossy(), arguments), Box::new(move || debugger.spawn())).expect("the session begins");
    let is_measured = shell.wait_until(|waiting| {
        count(waiting) > 3
            && number(waiting, "/memory/newestMegabytes") > 0.0
            && number(waiting, "/processor/newestPercent") > 0.0
            && number(waiting, "/collectionCount") > 0.0
            && has_event(waiting, "Exception: System.FormatException: no number")
            && has_event(waiting, "Output: round")
    });

    // Assert
    assert!(is_measured, "{} {:?}", shell.collected(""), shell.events());
    assert_eq!((shell.collected("/runtimeProblem"), shell.collected("/memory/problem")), (Value::Null, Value::Null));

    // Act
    shell.debug(DebugService::pause).expect("the program can be paused");
    let is_paused = shell.wait_until(|waiting| waiting.collected("/collection") == "paused");
    let at_the_pause = shell.collected("/sessionMilliseconds");
    shell.work_for_a_while();
    let later = shell.collected("/sessionMilliseconds");
    let count_in_the_pause = count(&shell);
    shell.debug(DebugService::resume).expect("the program can go on");
    let goes_on = shell.wait_until(|waiting| count(waiting) > count_in_the_pause + 2);

    // Assert
    assert!(is_paused && goes_on, "{}", shell.collected(""));
    assert_eq!(later, at_the_pause);
    assert!(number(&shell, "/sessionMilliseconds") > at_the_pause.as_f64().unwrap_or(f64::MAX));

    // Act
    fs::write(&end_file, "").expect("the program can be told to end");
    let has_ended = shell.wait_until(|waiting| waiting.collected("/collection") == "ended");
    let session = || ["/collection", "/sessionMilliseconds", "/view", "/memory", "/processor", "/runtimeProblem"].map(|part| shell.collected(part));
    let at_the_end = session();
    shell.work_for_a_while();
    let after_the_last_news = shell.collected("");
    shell.work_for_a_while();

    // Assert
    assert!(has_ended, "{}", shell.collected(""));
    assert_eq!(session(), at_the_end);
    assert_eq!(shell.collected(""), after_the_last_news);
    assert_eq!(shell.state("debug.session", "/state"), "stopped");
}
