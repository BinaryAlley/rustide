//! End-to-end tests of the options of the debugger with the debugger that Rustide ships and the .NET SDK (OPTDEBUG-021 to OPTDEBUG-025): a small program of
//! our own is built and debugged through the commands of the debugger. They need no network. Run `build/install-tools.ps1` first, which installs both, and
//! dot-source `build/environment.ps1`.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use rustide_debug_adapter::DebugAdapterLaunchOptions;
use rustide_editor_view::register_text_editor;
use rustide_host_protocol::{BuildOutcome, StartTarget};
use rustide_user_interface::{Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::build_shell::BuildShell;

/// The program that these tests debug. Its methods tell apart what the options change: a property, a method that is marked as not the user's own code, a method
/// that is part of its caller once the code is optimized, and how much code was compiled while it ran.
const PROGRAM: &str = "namespace Shop.App;

using System.Runtime.CompilerServices;

internal static class Program
{
    private static int _count = 2;

    private static int Count
    {
        get { return _count; }
    }

    [System.Diagnostics.DebuggerNonUserCode]
    private static int Twice(int price)
    {
        return price * 2;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static string Inner()
    {
        return new System.Diagnostics.StackFrame(0).GetMethod().Name;
    }

    [MethodImpl(MethodImplOptions.AggressiveOptimization)]
    private static string Outer()
    {
        return Inner();
    }

    private static int Main()
    {
        int count = Count;
        int total = Twice(count);
        System.Console.WriteLine(\"inner runs in \" + Outer());
        System.Console.WriteLine(\"compiled \" + (System.Runtime.JitInfo.GetCompiledMethodCount() > 1000 ? \"many\" : \"few\"));
        return total;
    }
}
";

/// The line of the getter of the property.
const GETTER_LINE: u64 = 11;

/// The line of the opening brace of the method that is not the user's own code.
const FOREIGN_LINE: u64 = 16;

/// The line that reads the property.
const PROPERTY_LINE: u64 = 34;

/// The line that calls the method that is not the user's own code.
const CALL_LINE: u64 = 35;

/// The line after that.
const NEXT_LINE: u64 = 36;

/// Returns the .NET SDK's program: the one `RUSTIDE_DOTNET` names, or else `dotnet` on the search path.
pub(crate) fn dotnet() -> PathBuf {
    env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from)
}

/// Builds `program` in `folder` as `configuration` and returns the assembly.
///
/// # Errors
///
/// Returns what went wrong, with what the build wrote.
pub(crate) fn build_program(program: &str, folder: &Path, configuration: &str) -> Result<PathBuf, String> {
    let project =
        "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net11.0</TargetFramework></PropertyGroup></Project>";
    let written = fs::create_dir_all(folder)
        .and_then(|()| fs::write(folder.join("Program.cs"), program))
        .and_then(|()| fs::write(folder.join("Shop.App.csproj"), project))
        .and_then(|()| fs::write(folder.join("nuget.config"), "<configuration><packageSources><clear /></packageSources></configuration>"));
    written.map_err(|error| format!("the project could not be written: {error}"))?;
    let build = Command::new(dotnet())
        .args(["build", "--nologo", "--disable-build-servers", "-nodeReuse:false", "-c", configuration])
        .current_dir(folder)
        .output()
        .map_err(|error| format!("the .NET SDK could not be started: {error}"))?;
    let assembly = folder.join(format!("bin/{configuration}/net11.0/Shop.App.dll"));
    if build.status.success() && assembly.exists() {
        Ok(assembly)
    } else {
        Err(format!("the program was not built: {}{}", String::from_utf8_lossy(&build.stdout), String::from_utf8_lossy(&build.stderr)))
    }
}

/// Returns how the last session of `shell` ended, as the state of the session tells it.
fn last_end_in(shell: &BuildShell) -> Value {
    shell.state("debug.session").get("lastEnd").cloned().unwrap_or_default()
}

/// Returns whether a session of `shell` has ended since the last one ended as `end_before` says. While there is a session the state tells no end.
fn has_ended_since(shell: &BuildShell, end_before: &Value) -> bool {
    let end = last_end_in(shell);
    end.is_object() && end != *end_before
}

/// The shell with a solution of the real program and the real debugger. Only the builds of the solution are played, because the program is built already.
struct RealShell {
    /// The shell.
    shell: BuildShell,
}

impl RealShell {
    /// Sets up the shell with the program built as `configuration`.
    ///
    /// # Errors
    ///
    /// Returns why the program could not be built or the shell not set up.
    fn new(configuration: &str) -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let project_folder = folder.path().join("App");
        let assembly = build_program(PROGRAM, &project_folder, configuration)?;
        let target = StartTarget {
            command: dotnet().to_string_lossy().into_owned(),
            arguments: vec![assembly.to_string_lossy().into_owned()],
            working_directory: project_folder.to_string_lossy().into_owned(),
            is_console_program: true,
        };
        let solution = "<Solution>\n  <Project Path=\"App/Shop.App.csproj\" />\n</Solution>\n";
        let shell = BuildShell::with_programs_in(folder, solution, &[("App/Shop.App.csproj", Some(target))], |options| {
            options.with_debugger(DebugAdapterLaunchOptions::from_environment())
        })?;
        shell.context.update(register_text_editor).map_err(|error| error.to_string())?;
        Ok(Self { shell })
    }

    /// Gives the setting `name` the value `is_on`.
    fn choose(&self, name: &'static str, is_on: bool) {
        let setting = Setting { name, default: !is_on, description: "The test's own view of it." };
        self.shell.context.update(|app| SettingsRegistry::set(app, &setting, is_on));
    }

    /// Runs `command`, which starts the program, and lets its build succeed. Returns how the session before ended, by which the end of the new one is known.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    fn start(&self, command: &'static str) -> Result<Value, String> {
        let end_before = last_end_in(&self.shell);
        let outcome = self.shell.run(command);
        let mut build = self.shell.take_started_build().map_err(|error| format!("{error}: {outcome:?}"))?;
        build.send_response(BuildOutcome::Succeeded, [1, 0, 0, 0]).map_err(|error| error.to_string())?;
        Ok(end_before)
    }

    /// Waits until the program stands still after its pause number `pause_count` and the debugger has told where, and returns the line. It is `None` when the
    /// session ends instead, so that it has another end than `end_before`.
    fn paused_line(&self, pause_count: u64, end_before: &Value) -> Option<u64> {
        let line = |shell: &BuildShell| {
            let is_paused = shell.state("debug.session").get("pauseCount") == Some(&json!(pause_count));
            is_paused.then(|| shell.state("debug.next-statement").get("line").and_then(Value::as_u64)).flatten()
        };
        self.shell.wait_until(|shell| line(shell).is_some() || has_ended_since(shell, end_before));
        line(&self.shell)
    }

    /// Starts the program at the beginning of `Main` and steps into what comes `step_count` times. Returns the lines in which the program stood after the
    /// steps.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    fn step_into(&self, step_count: u64) -> Result<Vec<Option<u64>>, String> {
        let end_before = self.start("debug.step-into")?;
        self.paused_line(1, &end_before).ok_or("the program does not pause at its beginning")?;
        let step = |step_number: u64| {
            self.shell.run("debug.step-into");
            self.paused_line(step_number + 1, &end_before)
        };
        Ok((1..=step_count).map(step).collect())
    }

    /// Starts the program, waits until it has ended, and returns the lines that this has added to the output "Debug".
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    fn run_to_the_end(&self) -> Result<Vec<String>, String> {
        let line_count = if last_end_in(&self.shell).is_object() { self.shell.lines().len() } else { 0 };
        let end_before = self.start("debug.start")?;
        let has_ended = self.shell.wait_until(|shell| has_ended_since(shell, &end_before));
        if has_ended { Ok(self.shell.lines().split_off(line_count)) } else { Err(format!("the program does not end: {}", self.shell.state("debug.session"))) }
    }
}

/// Covers OPTDEBUG-021 and OPTDEBUG-024 with the debugger that Rustide ships: what a step into a property and into a method that is not the user's own code
/// does, for each value of the two options.
#[test]
fn step_into_when_an_option_has_a_value_should_stop_where_the_real_debugger_says() {
    let cases: [(&str, bool, bool, &[u64]); 3] = [
        ("both on, as at first", true, true, &[PROPERTY_LINE, CALL_LINE, NEXT_LINE]),
        ("all code counts", false, true, &[PROPERTY_LINE, CALL_LINE, FOREIGN_LINE]),
        ("steps into properties", true, false, &[PROPERTY_LINE, GETTER_LINE]),
    ];
    let shell = RealShell::new("Debug").expect("the program is built and the shell is set up");
    for (case, is_my_code_only, steps_over, expected) in cases {
        // Arrange
        shell.choose("debug.my-code-only", is_my_code_only);
        shell.choose("debug.step-over-properties", steps_over);

        // Act
        let lines = shell.step_into(expected.len() as u64).expect("the program starts");
        shell.shell.run("debug.stop-debugging");
        let has_ended = shell.shell.wait_until(|waiting| waiting.state("debug.session")["state"] == "stopped");

        // Assert
        assert_eq!(lines, expected.iter().map(|line| Some(*line)).collect::<Vec<_>>(), "case: {case}");
        assert!(has_ended, "case: {case}");
    }
}

/// Covers DEBUGRUN-124 with the debugger that Rustide ships: Restart ends the paused program, and after the build the same one runs again to its end, without a
/// pause at its beginning.
#[test]
fn real_debugger_when_the_program_is_restarted_should_run_it_again_from_the_beginning() {
    // Arrange
    let shell = RealShell::new("Debug").expect("the program is built and the shell is set up");
    let end_before = shell.start("debug.step-into").expect("the program starts");
    let line = shell.paused_line(1, &end_before);
    let first_process = shell.shell.state("debug.session")["processId"].clone();

    // Act
    let end_before_restart = shell.start("debug.restart").expect("the program is started again");
    let has_ended = shell.shell.wait_until(|waiting| {
        let end = last_end_in(waiting);
        end != end_before_restart && end["startNumber"] == 2
    });

    // Assert
    let starts = shell.shell.state("debug.starts");
    assert!(line.is_some() && has_ended, "{}, {starts}", shell.shell.state("debug.session"));
    let [next, first] = [0, 1].map(|index| starts["starts"][index].clone());
    assert_eq!((&next["state"], &next["exitCode"]), (&json!("ended"), &json!(4)), "{starts}");
    assert_eq!((&first["state"], &first["processId"]), (&json!("ended"), &first_process), "{starts}");
    assert_ne!(next["processId"], first["processId"], "{starts}");
}

/// Covers OPTDEBUG-022 and OPTDEBUG-023 with the debugger that Rustide ships and a program without symbols: the program tells whether its code was optimized
/// and whether the framework was compiled while it ran, and Rustide warns of the missing symbols.
#[test]
fn start_when_an_option_about_compiling_has_a_value_should_change_how_the_code_runs() {
    let cases = [
        ("both off, as at first", false, false, ["inner runs in Outer", "compiled few"]),
        ("no optimization", true, false, ["inner runs in Inner", "compiled few"]),
        ("no precompiled code", false, true, ["inner runs in Outer", "compiled many"]),
    ];
    let shell = RealShell::new("Release").expect("the program is built and the shell is set up");
    fs::remove_file(shell.shell.path_of("App/bin/Release/net11.0/Shop.App.pdb")).expect("the symbols can be taken away");
    for (case, suppresses_optimization, prevents_precompiled_code, expected) in cases {
        // Arrange
        shell.choose("debug.suppress-optimization", suppresses_optimization);
        shell.choose("debug.prevent-precompiled-code", prevents_precompiled_code);

        // Act
        let lines = shell.run_to_the_end().expect("the program runs to its end");

        // Assert
        for line in expected {
            assert!(lines.iter().any(|written| written.contains(line)), "case: {case}: no {line:?} in {lines:#?}");
        }
        assert!(lines.iter().any(|written| written.contains("without symbols")), "case: {case}: no warning in {lines:#?}");
    }
}

/// Covers OPTDEBUG-025 with the compiler of the .NET SDK and the debugger that Rustide ships: the source file that was built is marked, and one that was
/// changed after the build is not, unless the option is off.
#[test]
fn pause_when_the_source_file_of_a_real_program_changes_should_do_what_the_option_says() {
    let cases = [("as it was built", false, true, true), ("changed", true, true, false), ("changed, with the option off", true, false, true)];
    let shell = RealShell::new("Debug").expect("the program is built and the shell is set up");
    let source = shell.shell.path_of("App/Program.cs");
    for (case, is_changed, is_required, is_marked) in cases {
        // Arrange
        let text = if is_changed { format!("{PROGRAM}\n// changed\n") } else { PROGRAM.to_owned() };
        fs::write(&source, text).expect("the source file can be written");
        shell.choose("debug.require-matching-source", is_required);

        // Act
        let end_before = shell.start("debug.step-into").expect("the program starts");
        let line = shell.paused_line(1, &end_before);
        let is_told = |state: &Value| state["isMarked"] == true || state["reason"].is_string();
        shell.shell.wait_until_shown(|waiting| is_told(&waiting.state("debug.next-statement")));
        let state = shell.shell.state("debug.next-statement");
        shell.shell.run("debug.stop-debugging");
        let has_ended = shell.shell.wait_until(|waiting| waiting.state("debug.session")["state"] == "stopped");

        // Assert
        assert!(line.is_some() && has_ended, "case: {case}: {state}");
        assert_eq!((&state["isMarked"], state["reason"].is_string()), (&json!(is_marked), !is_marked), "case: {case}: {state}");
    }
}
