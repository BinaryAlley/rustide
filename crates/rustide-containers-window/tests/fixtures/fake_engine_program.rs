//! The [`FakeEngineProgram`] and [`FakeEngineAnswer`] types.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use tempfile::TempDir;

use crate::ContainerEngineClient;

/// The file that the program writes each of its runs to, one line for each.
const CALLS_FILE: &str = "calls.log";

/// The program on Windows: a batch file. It notes its arguments, then prints what the files beside it hold for the first two of them, and ends with the code
/// that stands in a file, or never when a file says so.
const BATCH_PROGRAM: &str = concat!(
    "@echo off\r\n",
    "setlocal\r\n",
    ">>\"%~dp0calls.log\" echo %*\r\n",
    "set \"answer=%~dp0%~1-%~2\"\r\n",
    "if exist \"%answer%.hang\" goto hang\r\n",
    "if exist \"%answer%.err\" type \"%answer%.err\" 1>&2\r\n",
    "if exist \"%answer%.out\" type \"%answer%.out\"\r\n",
    "set code=0\r\n",
    "if exist \"%answer%.code\" set /p code=<\"%answer%.code\"\r\n",
    "exit /b %code%\r\n",
    ":hang\r\n",
    "ping -n 3600 127.0.0.1 >nul\r\n",
);

/// The same program for the shell of the other platforms.
const SHELL_PROGRAM: &str = concat!(
    "#!/bin/sh\n",
    "folder=$(dirname \"$0\")\n",
    "echo \"$*\" >> \"$folder/calls.log\"\n",
    "answer=\"$folder/$1-$2\"\n",
    "if [ -e \"$answer.hang\" ]; then sleep 3600; fi\n",
    "if [ -e \"$answer.err\" ]; then cat \"$answer.err\" 1>&2; fi\n",
    "if [ -e \"$answer.out\" ]; then cat \"$answer.out\"; fi\n",
    "if [ -e \"$answer.code\" ]; then exit \"$(cat \"$answer.code\")\"; fi\n",
    "exit 0\n",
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
}

impl FakeEngineAnswer {
    /// Creates the answer of a client that prints `output` and ends with the code 0.
    pub fn printing(output: impl Into<Vec<u8>>) -> Self {
        Self { output: output.into(), error_output: Vec::new(), exit_code: 0, hangs: false }
    }

    /// Creates the answer of a client that prints nothing and never ends.
    pub const fn hanging() -> Self {
        Self { output: Vec::new(), error_output: Vec::new(), exit_code: 0, hangs: true }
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
}

/// A program that stands in for the client of a container engine: a script in a folder of its own, which prints what the test chose for each command and
/// notes how it was run. It talks to no engine and changes nothing outside its folder. The program lives as long as this value.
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
            fs::write(program.path(), BATCH_PROGRAM)?;
        } else {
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
    /// `container ls`. An earlier answer for the same command is replaced.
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
        for extension in ["out", "err", "code", "hang"] {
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
        Ok(())
    }

    /// Returns every run of the program so far, each as its arguments with single spaces between them, in the order in which the runs began.
    ///
    /// # Errors
    ///
    /// Returns the error of the read when what the program noted cannot be read.
    pub fn calls(&self) -> io::Result<Vec<String>> {
        match fs::read_to_string(self.folder.path().join(CALLS_FILE)) {
            Ok(noted) => Ok(noted.lines().map(|line| line.trim().to_owned()).filter(|line| !line.is_empty()).collect()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error),
        }
    }

    /// Returns where the program is.
    pub fn path(&self) -> PathBuf {
        self.folder.path().join(if cfg!(windows) { "engine.cmd" } else { "engine.sh" })
    }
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
