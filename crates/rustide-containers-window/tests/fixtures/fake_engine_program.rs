//! The [`FakeEngineProgram`] and [`FakeEngineAnswer`] types.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use tempfile::TempDir;

use crate::ContainerEngineClient;

/// The file that the program writes each of its runs to, one line for each.
const CALLS_FILE: &str = "calls.log";

/// What the program writes behind each argument of a run.
const ARGUMENT_END: char = '\t';

/// How the name of the folder begins that each run of the program makes for itself, and removes when it ends by itself.
const RUN_PREFIX: &str = "run-";

/// The file in a run's folder that the run on Windows keeps open for as long as it, or anything that it started, runs.
const ALIVE_FILE: &str = "alive";

/// The file in a run's folder that says that the run has started its second program, which never ends. On the platforms other than Windows it holds the
/// number of that program's process.
const STARTED_FILE: &str = "started";

/// The file in a run's folder that says that the run has printed everything and waits to be let go.
const HELD_FILE: &str = "held";

/// The file in a run's folder that lets a run end that waits.
const RELEASED_FILE: &str = "released";

/// The error of Windows for a file that another program keeps open for itself.
const SHARING_VIOLATION: i32 = 32;

/// The variable that tells the script which ends the runs on Windows where the program is.
const FOLDER_VARIABLE: &str = "RUSTIDE_TEST_FOLDER";

/// How long the program's end waits at most for what still runs to notice that the program is gone, so that its folder can be removed. The wait is over as
/// soon as nothing runs, so it lasts this long only when a run does not end, and it is long so that a machine that is busy does not leave a folder behind.
const LEFTOVER_WAIT: Duration = Duration::from_secs(30);

/// The program on Windows: a batch file. It notes its arguments in one line, each as the command interpreter gave it to the program and with a tab behind it,
/// and tries again for as long as another run writes to the same file. Then it prints what the files beside it hold for the first two arguments, and ends
/// with the code that stands in a file. When a file says so it never ends, or ends only when it is let. For as long as it runs it keeps a file of its own
/// open, which everything that it starts keeps open as well.
const BATCH_PROGRAM: &str = concat!(
    "@echo off\r\n",
    "setlocal\r\n",
    "set \"program=%~f0\"\r\n",
    "set \"folder=%~dp0\"\r\n",
    "set \"answer=%folder%%~1-%~2\"\r\n",
    "set \"line=\"\r\n",
    ":note\r\n",
    "if \"%~1\"==\"\" goto noted\r\n",
    "set \"line=%line%%1\t\"\r\n",
    "shift\r\n",
    "goto note\r\n",
    ":noted\r\n",
    "call :write 2>nul\r\n",
    "if not defined written goto noted\r\n",
    ":claim\r\n",
    "if not exist \"%program%\" exit /b 1\r\n",
    "set \"run=%folder%run-%RANDOM%-%RANDOM%\"\r\n",
    "mkdir \"%run%\" 2>nul || goto claim\r\n",
    "call :run 9>\"%run%\\alive\"\r\n",
    "set code=%errorlevel%\r\n",
    "rmdir /s /q \"%run%\" 2>nul\r\n",
    "exit /b %code%\r\n",
    ":run\r\n",
    "if exist \"%answer%.hang\" goto hang\r\n",
    "if exist \"%answer%.err\" type \"%answer%.err\" 1>&2\r\n",
    "if exist \"%answer%.out\" type \"%answer%.out\"\r\n",
    "set code=0\r\n",
    "if exist \"%answer%.code\" set /p code=<\"%answer%.code\"\r\n",
    "if not exist \"%answer%.held\" exit /b %code%\r\n",
    "echo held>\"%run%\\held\"\r\n",
    ":wait\r\n",
    "if exist \"%run%\\released\" exit /b %code%\r\n",
    "if not exist \"%program%\" exit /b 1\r\n",
    "ping -n 2 127.0.0.1 >nul\r\n",
    "goto wait\r\n",
    ":hang\r\n",
    "cmd /d /c \"\"%folder%wait.cmd\" \"%run%\"\"\r\n",
    "exit /b 1\r\n",
    ":write\r\n",
    "set \"written=\"\r\n",
    ">>\"%folder%calls.log\" echo(%line%|| exit /b 1\r\n",
    "set \"written=1\"\r\n",
    "exit /b 0\r\n",
);

/// What a run of the program on Windows starts when it never ends: a second batch file, which says in the folder of the run that it was started and then
/// goes on for as long as it is there.
const BATCH_WAIT_PROGRAM: &str = concat!(
    "@echo off\r\n",
    "if not \"%~1\"==\"\" echo started>\"%~1\\started\"\r\n",
    ":wait\r\n",
    "if not exist \"%~f0\" exit /b 1\r\n",
    "ping -n 2 127.0.0.1 >nul\r\n",
    "goto wait\r\n",
);

/// The same program for the shell of the other platforms. There a run's folder is named after the number of its process. It looks for the tools that it
/// needs also in the two folders that hold them on most systems, so that it works under a program that was started without a path of its own.
const SHELL_PROGRAM: &str = concat!(
    "#!/bin/sh\n",
    "PATH=\"$PATH:/usr/bin:/bin\"\n",
    "folder=$(dirname \"$0\")\n",
    "line=$(printf '%s\\t' \"$@\")\n",
    "printf '%s\\n' \"$line\" >> \"$folder/calls.log\"\n",
    "answer=\"$folder/$1-$2\"\n",
    "run=\"$folder/run-$$\"\n",
    "mkdir \"$run\" || exit 1\n",
    "if [ -e \"$answer.hang\" ]; then\n",
    "    sh \"$folder/wait.sh\" &\n",
    "    echo \"$!\" > \"$run/started\"\n",
    "    wait\n",
    "    exit 1\n",
    "fi\n",
    "if [ -e \"$answer.err\" ]; then cat \"$answer.err\" 1>&2; fi\n",
    "if [ -e \"$answer.out\" ]; then cat \"$answer.out\"; fi\n",
    "code=0\n",
    "if [ -e \"$answer.code\" ]; then code=$(cat \"$answer.code\"); fi\n",
    "if [ -e \"$answer.held\" ]; then\n",
    "    : > \"$run/held\"\n",
    "    while [ ! -e \"$run/released\" ] && [ -e \"$0\" ]; do sleep 1; done\n",
    "fi\n",
    "rm -rf \"$run\"\n",
    "exit \"$code\"\n",
);

/// What a run of the program on the other platforms starts when it never ends: a second script, which goes on for as long as it is there.
const SHELL_WAIT_PROGRAM: &str = "while [ -e \"$0\" ]; do sleep 1; done\n";

/// The script for PowerShell that ends, by force, every program whose command line names the folder of the program.
const END_SCRIPT: &str = concat!(
    "Get-CimInstance Win32_Process | ",
    "Where-Object { $_.CommandLine -and $_.CommandLine.Contains($env:RUSTIDE_TEST_FOLDER) } | ",
    "ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }",
);

/// What a [`FakeEngineProgram`] does when it is run with a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeEngineAnswer {
    /// What it prints.
    output: Vec<u8>,
    /// What it prints as its error output, before the output.
    error_output: Vec<u8>,
    /// The code it ends with.
    exit_code: i32,
    /// Whether it prints nothing and never ends.
    hangs: bool,
    /// Whether it ends only when it is let, after it has printed everything.
    is_held: bool,
}

impl FakeEngineAnswer {
    /// Creates the answer of a client that prints `output` and ends with the code 0.
    pub fn printing(output: impl Into<Vec<u8>>) -> Self {
        Self { output: output.into(), error_output: Vec::new(), exit_code: 0, hangs: false, is_held: false }
    }

    /// Creates the answer of a client that prints nothing and never ends. It starts a second program that never ends either, so that a test sees whether
    /// both were ended.
    pub const fn hanging() -> Self {
        Self { output: Vec::new(), error_output: Vec::new(), exit_code: 0, hangs: true, is_held: false }
    }

    /// Returns the answer with `error_output` printed as the client's error output.
    #[must_use]
    pub fn with_error_output(mut self, error_output: impl Into<Vec<u8>>) -> Self {
        self.error_output = error_output.into();
        self
    }

    /// Returns the answer of a client that ends with `exit_code`.
    #[must_use]
    pub const fn with_exit_code(mut self, exit_code: i32) -> Self {
        self.exit_code = exit_code;
        self
    }

    /// Returns the answer of a client that prints everything and then ends only when [`FakeEngineProgram::release`] lets it.
    #[must_use]
    pub const fn held(mut self) -> Self {
        self.is_held = true;
        self
    }
}

/// A program that stands in for the client of a container engine: a script in a folder of its own, which prints what the test chose for each command and
/// notes how it was run. It talks to no engine and changes nothing outside its folder. The program lives as long as this value: when the value goes, what
/// still runs of the program ends by itself.
#[derive(Debug)]
pub struct FakeEngineProgram {
    /// The folder that holds the program, what it prints and what it noted.
    folder: TempDir,
}

impl FakeEngineProgram {
    /// Writes the program. Until it is given answers it prints nothing for any command and ends with the code 0.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when the program cannot be written.
    pub fn new() -> io::Result<Self> {
        let folder = tempfile::tempdir()?;
        let program = Self { folder };
        if cfg!(windows) {
            fs::write(program.wait_path(), BATCH_WAIT_PROGRAM)?;
            fs::write(program.path(), BATCH_PROGRAM)?;
        } else {
            fs::write(program.wait_path(), SHELL_WAIT_PROGRAM)?;
            fs::write(program.path(), SHELL_PROGRAM)?;
            make_runnable(&program.path())?;
        }
        Ok(program)
    }

    /// Returns the client that runs the program.
    pub fn client(&self) -> ContainerEngineClient {
        ContainerEngineClient::new(self.path())
    }

    /// Makes the program give `answer` whenever it is run with `command`: the first two arguments of the client, with a space between them, such as
    /// `container ls`. An earlier answer for the same command is replaced. A run that has begun to give the earlier answer may give a mix of both, so a test
    /// that replaces the answer of a run which is held waits for [`Self::held_runs`] first.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`io::ErrorKind::InvalidInput`] when `command` is not two words of small letters, and the error of the write when the
    /// answer cannot be written.
    #[expect(clippy::needless_pass_by_value, reason = "a test makes an answer for this call and has no other use for it")]
    pub fn answer(&self, command: &str, answer: FakeEngineAnswer) -> io::Result<()> {
        let is_word = |word: &str| !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_lowercase());
        let name = match command.split_once(' ') {
            Some((first, second)) if is_word(first) && is_word(second) => format!("{first}-{second}"),
            Some(_) | None => return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("{command:?} is not two words of small letters"))),
        };
        let file = |extension: &str| self.folder.path().join(format!("{name}.{extension}"));
        for extension in ["out", "err", "code", "hang", "held"] {
            match fs::remove_file(file(extension)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                Ok(()) | Err(_) => {}
            }
        }
        if answer.hangs {
            return fs::write(file("hang"), "");
        }
        if !answer.output.is_empty() {
            fs::write(file("out"), &answer.output)?;
        }
        if !answer.error_output.is_empty() {
            fs::write(file("err"), &answer.error_output)?;
        }
        if answer.exit_code != 0 {
            fs::write(file("code"), format!("{}\n", answer.exit_code))?;
        }
        if answer.is_held {
            fs::write(file("held"), "")?;
        }
        Ok(())
    }

    /// Returns every run of the program so far, each as its arguments with single spaces between them, in the order in which the runs began. An argument
    /// that holds a space cannot be told from two arguments here; [`Self::argument_lists`] keeps them apart.
    ///
    /// # Errors
    ///
    /// Returns the error of the read when what the program noted cannot be read.
    pub fn calls(&self) -> io::Result<Vec<String>> {
        Ok(self.argument_lists()?.iter().map(|arguments| arguments.join(" ")).collect())
    }

    /// Returns every run of the program so far, each as the arguments that the program got, one entry for each argument, in the order in which the runs
    /// began. This shows whether a text with spaces reached the program as one argument. An empty argument is not noted, and on Windows nothing behind it
    /// either; the tests give the program none.
    ///
    /// # Errors
    ///
    /// Returns the error of the read when what the program noted cannot be read.
    pub fn argument_lists(&self) -> io::Result<Vec<Vec<String>>> {
        let noted = match fs::read_to_string(self.folder.path().join(CALLS_FILE)) {
            Ok(noted) => noted,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let arguments_of = |line: &str| line.split(ARGUMENT_END).filter(|argument| !argument.is_empty()).map(noted_argument).collect::<Vec<String>>();
        Ok(noted.lines().map(arguments_of).filter(|arguments| !arguments.is_empty()).collect())
    }

    /// Returns how many runs of the program have not ended. A run counts for as long as the program, or anything that it started, still runs: the second
    /// program of an answer that never ends as well as the first.
    ///
    /// # Errors
    ///
    /// Returns the error of the read when the runs cannot be looked at.
    pub fn running(&self) -> io::Result<usize> {
        let mut count = 0;
        for run in self.runs()? {
            if is_running(&run)? {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Returns how many runs of the program have printed everything, wait to be let go by [`Self::release`] and still run.
    ///
    /// # Errors
    ///
    /// Returns the error of the read when the runs cannot be looked at.
    pub fn held_runs(&self) -> io::Result<usize> {
        self.running_with(HELD_FILE)
    }

    /// Returns how many runs of the program with an answer that never ends have started their second program, and still count as running. A test that
    /// wants to see both programs ended waits for this first: before it, only the first one is there.
    ///
    /// # Errors
    ///
    /// Returns the error of the read when the runs cannot be looked at.
    pub fn hanging_runs(&self) -> io::Result<usize> {
        self.running_with(STARTED_FILE)
    }

    /// Lets every run of the program end that waits now. Each ends with the code of its answer, within a second or two.
    ///
    /// # Errors
    ///
    /// Returns the error of the write when a run cannot be told.
    pub fn release(&self) -> io::Result<()> {
        for run in self.runs()? {
            if run.join(HELD_FILE).is_file() {
                match fs::write(run.join(RELEASED_FILE), "") {
                    // A run that ended in between has taken its folder with it.
                    Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                    Ok(()) | Err(_) => {}
                }
            }
        }
        Ok(())
    }

    /// Ends every run of the program that has not ended, by force and from outside, as the user does with the task manager. What a run started may take a
    /// second or two more to be gone; [`Self::running`] says when it is.
    ///
    /// # Errors
    ///
    /// Returns the error of the read when the runs cannot be looked at, and the error of the start when the program that ends them cannot be started.
    pub fn end_running(&self) -> io::Result<()> {
        if self.running()? == 0 {
            return Ok(());
        }
        let mut command = if cfg!(windows) {
            let mut shell = Command::new("powershell");
            shell.args(["-NoProfile", "-NonInteractive", "-Command", END_SCRIPT]).env(FOLDER_VARIABLE, self.folder.path());
            shell
        } else {
            let mut kill = Command::new("kill");
            kill.arg("-9");
            for run in self.runs()? {
                kill.args(process_numbers(&run));
            }
            kill
        };
        // The program that ends the runs fails for each run that has ended in between, so how it ended says nothing.
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|_| ())
    }

    /// Returns where the program is.
    pub fn path(&self) -> PathBuf {
        self.folder.path().join(if cfg!(windows) { "engine.cmd" } else { "engine.sh" })
    }

    /// Returns where the second program is, which a run starts that never ends.
    fn wait_path(&self) -> PathBuf {
        self.folder.path().join(if cfg!(windows) { "wait.cmd" } else { "wait.sh" })
    }

    /// Returns how many runs still run whose folder holds the file `file`.
    fn running_with(&self, file: &str) -> io::Result<usize> {
        let mut count = 0;
        for run in self.runs()? {
            if run.join(file).is_file() && is_running(&run)? {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Returns the folders of the runs that have not ended by themselves.
    fn runs(&self) -> io::Result<Vec<PathBuf>> {
        let mut runs = Vec::new();
        for entry in fs::read_dir(self.folder.path())? {
            let path = entry?.path();
            if path.file_name().and_then(OsStr::to_str).is_some_and(|name| name.starts_with(RUN_PREFIX)) {
                runs.push(path);
            }
        }
        Ok(runs)
    }
}

impl Drop for FakeEngineProgram {
    fn drop(&mut self) {
        // A run that waits goes on only for as long as the programs are there. Without them it ends by itself, and only then can the folder be removed.
        // A program that is read at that moment may not let itself be removed, so the removal is tried again for as long as a run goes on.
        let deadline = Instant::now() + LEFTOVER_WAIT;
        loop {
            let _program_removed = fs::remove_file(self.path());
            let _wait_program_removed = fs::remove_file(self.wait_path());
            if Instant::now() >= deadline || !self.running().is_ok_and(|count| count > 0) {
                break;
            }
            thread::park_timeout(Duration::from_millis(50));
        }
    }
}

/// Returns the argument that the program noted as `noted`. The command interpreter of Windows gives a batch file an argument with spaces or signs in the
/// quotes that it was written in, with each quote inside it doubled, so there the quotes around it go and a doubled one becomes one.
fn noted_argument(noted: &str) -> String {
    let inside = noted.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).filter(|_| cfg!(windows));
    inside.map_or_else(|| noted.to_owned(), |text| text.replace("\"\"", "\""))
}

/// Returns whether the run with the folder `run`, or anything that it started, still runs.
fn is_running(run: &Path) -> io::Result<bool> {
    if cfg!(windows) {
        return match fs::OpenOptions::new().append(true).open(run.join(ALIVE_FILE)) {
            Err(error) if error.raw_os_error() == Some(SHARING_VIOLATION) => Ok(true),
            // A run that has not opened its file yet, or that ends just now and takes its folder with it, has nothing open.
            Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied) => Ok(false),
            Err(error) => Err(error),
            Ok(_) => Ok(false),
        };
    }
    for number in process_numbers(run) {
        let listed = Command::new("ps").args(["-o", "stat=", "-p", &number]).stdin(Stdio::null()).stderr(Stdio::null()).output()?;
        let state = String::from_utf8_lossy(&listed.stdout);
        // A process that was ended and that nobody has asked about yet is still listed, with a state that begins with Z.
        if listed.status.success() && !state.trim().is_empty() && !state.trim().starts_with('Z') {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Returns the numbers of the processes of the run with the folder `run` on the platforms other than Windows: the one that its folder is named after, and
/// the one that it noted as started.
fn process_numbers(run: &Path) -> Vec<String> {
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let own = run.file_name().and_then(OsStr::to_str).and_then(|name| name.strip_prefix(RUN_PREFIX)).map(str::to_owned);
    let started = fs::read_to_string(run.join(STARTED_FILE)).ok().map(|text| text.trim().to_owned());
    own.into_iter().chain(started).filter(|number| is_number(number)).collect()
}

/// Lets the operating system run the script at `path`.
#[cfg(unix)]
fn make_runnable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

/// Lets the operating system run the script at `path`, which Windows does by the script's name.
#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "the function of the other platforms can fail")]
fn make_runnable(_path: &Path) -> io::Result<()> {
    Ok(())
}
