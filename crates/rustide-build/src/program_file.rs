//! Looks whether the program of a start is there, before the debugger or a console window is started for it (DEBUGRUN-150).

use std::path::Path;

use rustide_debug_adapter::{DebugAdapterError, LaunchRequest};

/// The name of the .NET host, which runs the library file that it is given.
const DOTNET_HOST: &str = "dotnet";

/// The word that may stand between the .NET host and the library file.
const HOST_COMMAND: &str = "exec";

/// Checks that the file which `launch` starts is there. A program that only the system can find, and one of which the system cannot say whether it is there,
/// passes. This asks the disk, so it is not called on the user interface thread.
///
/// # Errors
///
/// Returns [`DebugAdapterError::ProgramMissing`] when the file does not exist.
pub(crate) fn check_program_exists(launch: &LaunchRequest) -> Result<(), DebugAdapterError> {
    check_command_exists(&launch.program, &launch.arguments)
}

/// Checks the program `command`, which is started with `arguments`, as [`check_program_exists`] does, whether a debugger starts it or not.
///
/// # Errors
///
/// Returns [`DebugAdapterError::ProgramMissing`], whose words name the file and no debugger, when the file does not exist.
pub(crate) fn check_command_exists(command: &str, arguments: &[String]) -> Result<(), DebugAdapterError> {
    if let Some(path) = program_file(command, arguments)
        && matches!(path.try_exists(), Ok(false))
    {
        return Err(DebugAdapterError::ProgramMissing { path: path.display().to_string() });
    }
    Ok(())
}

/// Returns the file that `command` starts with `arguments`: the library file that the .NET host is to run, or else the program itself. `None` when the system
/// looks for it: it is no whole path, or on Windows has no extension, for which the system tries one.
fn program_file<'text>(command: &'text str, arguments: &'text [String]) -> Option<&'text Path> {
    let program = Path::new(command);
    let is_host = program.file_stem().is_some_and(|name| name.eq_ignore_ascii_case(DOTNET_HOST));
    let first_argument = arguments.iter().find(|argument| *argument != HOST_COMMAND).map(Path::new);
    let library = first_argument.filter(|path| is_host && path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("dll")));
    Some(library.unwrap_or(program)).filter(|path| path.is_absolute() && (path.extension().is_some() || !cfg!(windows)))
}

#[cfg(test)]
#[path = "../tests/unit/program_file.rs"]
mod tests;
