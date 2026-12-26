//! What the tests of the console window of a debugged program share: the real console host in a console without a window, and a real .NET program that the
//! real startup hook moves into it. No window opens.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustide_debug_console::{
    CONSOLE_COMMAND, CONSOLE_PIPE_VARIABLE, CONSOLE_SECRET_VARIABLE, ConsoleEvent, ConsoleServer, ConsoleWindow, DEBUGGED_FLAG, hook_environment,
};
use rustide_platform::{fixtures::HiddenConsole, hide_console_window};
use tempfile::TempDir;

use crate::rustide_cli_program::rustide_cli;

/// How long a test waits for what other programs do. It only guards against a test hanging.
pub(crate) const PATIENCE: Duration = Duration::from_secs(60);

/// The program that the tests run. Its first argument says what it does.
const PROGRAM: &str = r#"using System;
using System.Collections;
using System.Threading;

internal static class Program
{
    private static int Main(string[] arguments)
    {
        if (arguments[0] == "ask")
        {
            int left = 0;
            foreach (DictionaryEntry variable in Environment.GetEnvironmentVariables())
            {
                left += variable.Key.ToString().StartsWith("RUSTIDE_CONSOLE") ? 1 : 0;
            }
            Console.Error.WriteLine("left " + left + ", hooks " + (Environment.GetEnvironmentVariable("DOTNET_STARTUP_HOOKS") is null ? "none" : "kept"));
            Console.Write("Name? ");
            Console.WriteLine("Hello " + (Console.ReadLine() ?? "nobody"));
            return 3;
        }
        if (arguments[0] == "leave")
        {
            System.Diagnostics.Debug.WriteLine("for the debugger");
            Console.WriteLine("for the window");
            return 7;
        }
        using ManualResetEventSlim pressed = new();
        Console.CancelKeyPress += (_, press) => { press.Cancel = true; Console.WriteLine("Ctrl+C came"); pressed.Set(); };
        Console.WriteLine("ready");
        pressed.Wait();
        return 5;
    }
}
"#;

/// The project of [`PROGRAM`].
const PROJECT: &str =
    "<Project Sdk=\"Microsoft.NET.Sdk\"><PropertyGroup><OutputType>Exe</OutputType><TargetFramework>net11.0</TargetFramework></PropertyGroup></Project>";

/// Returns the startup hook that `dotnet build host` makes, or the one beside the host that `RUSTIDE_HOST_PATH` names.
///
/// # Errors
///
/// Returns what to do when there is none.
pub(crate) fn built_hook() -> Result<PathBuf, String> {
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../host/Rustide.Host/bin/Debug/net11.0/Rustide.Host.dll");
    let hook = env::var_os("RUSTIDE_HOST_PATH").map_or(built, PathBuf::from).with_file_name("Rustide.ConsoleHook.dll");
    if hook.is_file() { Ok(hook) } else { Err(format!("{} does not exist; run `dotnet build host` first", hook.display())) }
}

/// [`PROGRAM`], built.
pub(crate) struct BuiltProgram {
    /// The folder of the project, which lives as long as this value.
    folder: TempDir,
}

impl BuiltProgram {
    /// Builds the program with the .NET SDK, without the network.
    ///
    /// # Errors
    ///
    /// Returns what went wrong, with what the build wrote.
    pub(crate) fn new() -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let written = fs::write(folder.path().join("Program.cs"), PROGRAM)
            .and_then(|()| fs::write(folder.path().join("Asking.csproj"), PROJECT))
            .and_then(|()| fs::write(folder.path().join("nuget.config"), "<configuration><packageSources><clear /></packageSources></configuration>"));
        written.map_err(|error| error.to_string())?;
        let mut build = Command::new(dotnet());
        build.args(["build", "--nologo", "--disable-build-servers", "-nodeReuse:false"]).current_dir(folder.path());
        hide_console_window(&mut build);
        let output = build.output().map_err(|error| format!("the .NET SDK could not be started: {error}"))?;
        if output.status.success() { Ok(Self { folder }) } else { Err(String::from_utf8_lossy(&output.stdout).into_owned()) }
    }

    /// Returns the assembly of the program.
    pub(crate) fn assembly(&self) -> PathBuf {
        self.folder.path().join("bin/Debug/net11.0/Asking.dll")
    }

    /// Starts the program so that it does what `argument` says, as the debugger does: with pipes as its streams, a console of its own that nobody sees, and
    /// the variables of `window`.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it cannot be started.
    pub(crate) fn start(&self, argument: &str, window: &ConsoleWindow) -> io::Result<RunningProgram> {
        let mut command = Command::new(dotnet());
        command.arg(self.assembly()).arg(argument).envs(&window.environment);
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        hide_console_window(&mut command);
        command.spawn().map(|process| RunningProgram { process })
    }
}

/// Returns the .NET SDK's program: the one `RUSTIDE_DOTNET` names, or else `dotnet` on the search path.
pub(crate) fn dotnet() -> PathBuf {
    env::var_os("RUSTIDE_DOTNET").map_or_else(|| PathBuf::from("dotnet"), PathBuf::from)
}

/// A program that is ended when its test is over.
pub(crate) struct RunningProgram {
    /// The process of the program.
    pub(crate) process: Child,
}

impl RunningProgram {
    /// Waits until the program has ended by itself, and returns how; `None` when it does not end.
    pub(crate) fn wait(&mut self) -> Option<ExitStatus> {
        let deadline = Instant::now() + PATIENCE;
        while Instant::now() < deadline {
            if let Ok(Some(status)) = self.process.try_wait() {
                return Some(status);
            }
            thread::park_timeout(Duration::from_millis(5));
        }
        None
    }
}

impl Drop for RunningProgram {
    fn drop(&mut self) {
        // One that has ended already cannot be stopped, which is fine here.
        let _stopped = self.process.kill();
        let _status = self.process.wait();
    }
}

/// The real console host in a console without a window, and Rustide's end of its connection.
pub(crate) struct HostedConsole {
    /// The console, in which the host is the first program.
    pub(crate) console: HiddenConsole,
    /// Rustide's end, with the variables for a program.
    pub(crate) window: ConsoleWindow,
    /// What the host and the hook have told so far.
    pub(crate) told: Vec<ConsoleEvent>,
}

impl HostedConsole {
    /// Starts the host with the title `title`, and waits until it has greeted. The variables of the window name `hook`, and the hook `user_hooks` of the user.
    ///
    /// # Errors
    ///
    /// Returns what went wrong.
    pub(crate) fn open(title: &str, hook: &Path, user_hooks: Option<&str>) -> Result<Self, String> {
        let server = ConsoleServer::start().map_err(|error| error.to_string())?;
        let pipe = server.path().to_path_buf();
        let hook_secret = server.hook_secret().clone();
        let variables = [(CONSOLE_PIPE_VARIABLE, pipe.to_string_lossy().into_owned()), (CONSOLE_SECRET_VARIABLE, server.host_secret().expose().to_owned())];
        let variables = variables.into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
        let host = PathBuf::from(rustide_cli().get_program());
        let console = HiddenConsole::start(&host, &[CONSOLE_COMMAND, DEBUGGED_FLAG], &variables).map_err(|error| error.to_string())?;
        let mut window = server.serve(console.process_id(), title, PATIENCE).map_err(|error| error.to_string())?;
        window.environment = hook_environment(hook, user_hooks, &pipe, &hook_secret, console.process_id());
        Ok(Self { console, window, told: Vec::new() })
    }

    /// Waits until the host or the hook has told something that `is_wanted` holds for, also earlier, and returns whether it has.
    pub(crate) fn wait_for(&mut self, is_wanted: impl Fn(&ConsoleEvent) -> bool) -> bool {
        let deadline = Instant::now() + PATIENCE;
        while !self.told.iter().any(&is_wanted) && Instant::now() < deadline {
            match self.window.events.try_recv() {
                Ok(event) => self.told.push(event),
                Err(_) if self.window.events.is_closed() => return false,
                Err(_) => thread::park_timeout(Duration::from_millis(5)),
            }
        }
        self.told.iter().any(is_wanted)
    }

    /// Waits until the window has shown `text` in one of its lines, and returns whether it has.
    pub(crate) fn wait_for_text(&mut self, text: &str) -> bool {
        self.wait_for(|event| matches!(event, ConsoleEvent::ScreenChanged(screen) if screen.lines().iter().any(|line| line.contains(text))))
    }

    /// Returns whether the window shows `text` now, as far as was told.
    pub(crate) fn shows(&self, text: &str) -> bool {
        let screens = self.told.iter().rev().filter_map(|event| if let ConsoleEvent::ScreenChanged(screen) = event { Some(screen) } else { None });
        screens.take(1).any(|screen| screen.lines().iter().any(|line| line.contains(text)))
    }

    /// Waits until the console has drawn `text`, its title included, and returns whether it has.
    pub(crate) fn wait_for_drawn(&self, text: &str) -> bool {
        let deadline = Instant::now() + PATIENCE;
        while !self.console.drawn().contains(text) && Instant::now() < deadline {
            thread::park_timeout(Duration::from_millis(5));
        }
        self.console.drawn().contains(text)
    }

    /// Waits until the host has ended, so that its window is closed, and returns its exit code; `None` when it stays.
    pub(crate) fn wait_for_close(&self) -> Option<u32> {
        self.console.wait(PATIENCE).ok().flatten()
    }
}
