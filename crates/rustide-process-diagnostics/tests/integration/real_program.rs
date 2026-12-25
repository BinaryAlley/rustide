//! An end-to-end test with the .NET SDK: a small program of our own is built and measured while it runs. It needs no network. Run `build/install-tools.ps1`
//! first, which installs the SDK, and dot-source `build/environment.ps1`.

use std::{
    env, fs,
    io::{BufRead as _, BufReader, Write as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use rustide_process_diagnostics::{CollectedGeneration, ProcessDiagnostics, ProcessDiagnosticsEvent, SessionClock, UsageMeasurement, fixtures::DrivenEvents};

/// How many bytes the program takes when it is told to.
const TAKEN_BYTES: u64 = 128 * 1024 * 1024;

/// The program. It does what each line of its input says, answers with a line, and ends with its input.
const PROGRAM: &str = r#"
byte[]? taken = null;
while (System.Console.ReadLine() is { } line)
{
    if (line == "collect") System.GC.Collect(1);
    if (line == "take") { taken = new byte[128 * 1024 * 1024]; System.Array.Fill(taken, (byte)1); }
    if (line == "work") { var watch = System.Diagnostics.Stopwatch.StartNew(); while (watch.ElapsedMilliseconds < 1000) { } }
    System.Console.WriteLine("done");
}
System.GC.KeepAlive(taken);
"#;

/// Returns the .NET SDK's program: the one `RUSTIDE_DOTNET` names, or else `dotnet` on the search path.
fn dotnet() -> PathBuf {
    env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from)
}

/// Writes [`PROGRAM`] as a console project into `folder`, builds it, and returns the built assembly.
///
/// # Errors
///
/// Returns what went wrong, with what the build wrote.
fn build_program(folder: &Path) -> Result<PathBuf, String> {
    let project = "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net11.0</TargetFramework>\
                   <Nullable>enable</Nullable></PropertyGroup></Project>";
    fs::write(folder.join("Program.cs"), PROGRAM)
        .and_then(|()| fs::write(folder.join("Measured.csproj"), project))
        .and_then(|()| fs::write(folder.join("nuget.config"), "<configuration><packageSources><clear /></packageSources></configuration>"))
        .map_err(|error| format!("the project could not be written: {error}"))?;
    let build = Command::new(dotnet())
        .args(["build", "--nologo", "--disable-build-servers", "-nodeReuse:false", "-c", "Debug"])
        .current_dir(folder)
        .output()
        .map_err(|error| format!("the .NET SDK could not be started: {error}"))?;
    let assembly = folder.join("bin/Debug/net11.0/Measured.dll");
    if build.status.success() && assembly.exists() {
        Ok(assembly)
    } else {
        Err(format!("the program was not built: {}{}", String::from_utf8_lossy(&build.stdout), String::from_utf8_lossy(&build.stderr)))
    }
}

/// Returns the value of memory and processor that `event` is, if it is one.
const fn usage(event: &ProcessDiagnosticsEvent) -> Option<UsageMeasurement> {
    if let ProcessDiagnosticsEvent::UsageMeasured(usage) = event { Some(*usage) } else { None }
}

/// Covers DIAGTOOLS-041, DIAGTOOLS-043, DIAGTOOLS-045 and DIAGTOOLS-113 with a real runtime: a collection that the program is told to make is reported with its
/// generation and at its time, memory that it takes and work that it does show in the values, and its end ends the events without a failure.
#[test]
fn start_when_a_real_program_runs_should_report_its_collections_memory_and_work() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder for the program can be made");
    let assembly = build_program(folder.path()).expect("the program is built");
    let mut program = Command::new(dotnet()).arg(&assembly).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("the program starts");
    let mut input = program.stdin.take().expect("the input is piped");
    let mut output = BufReader::new(program.stdout.take().expect("the output is piped"));
    let mut tell = |line: &str| {
        writeln!(input, "{line}").expect("the program reads its input");
        let mut answer = String::new();
        output.read_line(&mut answer).expect("the program answers");
        assert_eq!(answer.trim(), "done");
    };
    let clock = SessionClock::start();

    // Act
    let (_collection, events) = ProcessDiagnostics::start(program.id(), &clock);
    let mut driven = DrivenEvents::new(events);
    let mut read = Vec::new();
    let mut told_at = clock.session_time();
    // Collections before the runtime was asked are not known, so the program makes one after each value until one is reported.
    while !read.iter().any(|event| matches!(event, ProcessDiagnosticsEvent::GarbageCollected(_))) {
        told_at = if read.is_empty() { clock.session_time() } else { told_at };
        tell("collect");
        read.extend(driven.next_batch().expect("the program runs"));
    }
    let before = read.iter().filter_map(usage).map(|value| value.private_bytes).min().unwrap_or(0);
    tell("take");
    read.extend(driven.until(|event| usage(event).is_some_and(|value| value.private_bytes > before + TAKEN_BYTES / 2)));
    tell("work");
    read.extend(driven.until(|event| usage(event).is_some_and(|value| value.processor_share.percent() > 0.5)));
    // The program ends with its input.
    drop(tell);
    drop(input);
    let rest = driven.read_rest();
    let status = program.wait().expect("the program ends");

    // Assert
    let now = clock.session_time();
    assert!(status.success());
    let first = read.iter().find_map(|event| if let ProcessDiagnosticsEvent::GarbageCollected(collection) = event { Some(*collection) } else { None });
    assert!(
        first.is_some_and(|collection| collection.generation == CollectedGeneration::One && collection.time >= told_at && collection.time <= now),
        "{first:?} was told at {told_at:?}"
    );
    assert!(read.iter().filter_map(usage).any(|value| value.private_bytes > before + TAKEN_BYTES / 2), "from {before}");
    assert!(read.iter().filter_map(usage).any(|value| value.processor_share.percent() > 0.5));
    let is_failure = |event: &&ProcessDiagnosticsEvent| matches!(event, ProcessDiagnosticsEvent::SourceFailed { .. });
    assert_eq!(read.iter().chain(&rest).find(is_failure), None);
}
