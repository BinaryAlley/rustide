//! The console host: `rustide-cli console`, under which Rustide runs a console program that it starts, so that the program's console window stays open
//! when the program has ended (STARTBAR-023).

use std::{
    ffi::OsString,
    fs::File,
    io::{self, BufRead, BufReader, Write},
    process::{Command, Stdio},
};

use rustide_debug_console::DEBUGGED_FLAG;
use rustide_platform::open_console;

use crate::debugged_console_host::run_debugged_console_host;

/// What separates the console host's own arguments from the program and its arguments.
const SEPARATOR: &str = "--";

/// The argument that makes the console host read and write the console of its window instead of its standard streams, and give that console to the
/// program. Rustide starts it so, because its own standard streams may be those of an agent.
const WINDOW_FLAG: &str = "--window";

/// The exit code of a console host that could not run its program.
const NOT_RUN: u8 = 2;

/// The exit code that stands for every exit code of the program that is not between 0 and 254.
const OTHER_EXIT_CODE: u8 = u8::MAX;

/// Runs the console host with `arguments`, those after `console`: `[--window] -- <program> [<argument>]...`. With `--window` it works in the console of
/// its window, and otherwise, or when that console cannot be opened, with its standard streams. Returns the exit code of [`host_console_program`].
///
/// With `--debugged` alone it starts no program, but keeps its window for one that the debugger starts (DEBUGRUN-140). Then the exit code is 0, or 2 when that
/// was not possible.
pub fn run_console_host(arguments: impl IntoIterator<Item = OsString>) -> u8 {
    let mut arguments = arguments.into_iter().peekable();
    if arguments.next_if(|argument| argument == DEBUGGED_FLAG).is_some() {
        return run_debugged_console_host().map_or_else(
            |error| {
                tracing::warn!(%error, "the console window of a debugged program is given up");
                NOT_RUN
            },
            |()| 0,
        );
    }
    if arguments.next_if(|argument| argument == WINDOW_FLAG).is_some() {
        match open_console_streams() {
            Ok((input, output, program_streams)) => return host_console_program(arguments, BufReader::new(input), output, Some(program_streams)),
            Err(error) => tracing::warn!(%error, "the console of the window could not be opened, so the standard streams are used"),
        }
    }
    host_console_program(arguments, io::stdin().lock(), io::stdout().lock(), None)
}

/// Opens the console of this process, and returns its input, its output and the three standard streams that a program gets to work in it.
fn open_console_streams() -> io::Result<(File, File, [Stdio; 3])> {
    let (input, output) = open_console()?;
    let program_streams = [Stdio::from(input.try_clone()?), Stdio::from(output.try_clone()?), Stdio::from(output.try_clone()?)];
    Ok((input, output, program_streams))
}

/// Runs the program that `arguments` name after `--`, with the arguments that follow it. Its standard input, output and error are `program_streams`, or
/// those of this process when there are none. When the program has ended, writes to `output` with which exit code, and waits for a line of `input`, so
/// that the window stays open until the user has read what the program wrote.
///
/// Returns the exit code for this process: the program's own where that is between 0 and 254, 255 for every other one and for a program that a signal
/// ended, and 2 when the program could not be run, which `output` says as well.
pub fn host_console_program(
    arguments: impl IntoIterator<Item = OsString>,
    mut input: impl BufRead,
    mut output: impl Write,
    program_streams: Option<[Stdio; 3]>,
) -> u8 {
    let mut arguments = arguments.into_iter();
    let program = if arguments.next().as_deref() == Some(SEPARATOR.as_ref()) { arguments.next() } else { None };
    let (ending, exit_code) = match program {
        None => ("rustide-cli console needs -- and the program to run after it.".to_owned(), NOT_RUN),
        Some(program) => {
            let mut command = Command::new(&program);
            command.args(arguments);
            if let Some([standard_input, standard_output, standard_error]) = program_streams {
                command.stdin(standard_input).stdout(standard_output).stderr(standard_error);
            }
            match command.status() {
                Ok(status) => match status.code() {
                    Some(code) => (format!("The program ended with exit code {code}."), u8::try_from(code).unwrap_or(OTHER_EXIT_CODE)),
                    None => ("The program was ended from outside.".to_owned(), OTHER_EXIT_CODE),
                },
                Err(error) => (format!("{} could not be started: {error}", program.to_string_lossy()), NOT_RUN),
            }
        }
    };
    let mut answer = String::new();
    // A console that is gone already has nobody left to tell or to wait for.
    if output.write_all(last_words(&ending).as_bytes()).and_then(|()| output.flush()).is_ok()
        && let Err(error) = input.read_line(&mut answer)
    {
        tracing::debug!(%error, "the console host could not wait for Enter");
    }
    exit_code
}

/// Returns what the window says below what the program wrote, once the program has ended as `ending` says (STARTBAR-023, DEBUGRUN-142).
pub(crate) fn last_words(ending: &str) -> String {
    format!("\n{ending}\nPress Enter to close this window.\n")
}

#[cfg(test)]
#[path = "../tests/unit/console_host.rs"]
mod tests;
