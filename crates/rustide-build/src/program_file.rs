//! Looks whether the program that a debugger is to start is there (DEBUGRUN-150).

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
    if let Some(path) = program_file(launch)
        && matches!(path.try_exists(), Ok(false))
    {
        return Err(DebugAdapterError::ProgramMissing { path: path.display().to_string() });
    }
    Ok(())
}

/// Returns the file that `launch` starts: the library file that the .NET host is to run, or else the program itself. `None` when the system looks for it: it
/// is no whole path, or on Windows has no extension, for which the system tries one.
fn program_file(launch: &LaunchRequest) -> Option<&Path> {
    let program = Path::new(&launch.program);
    let is_host = program.file_stem().is_some_and(|name| name.eq_ignore_ascii_case(DOTNET_HOST));
    let first_argument = launch.arguments.iter().find(|argument| *argument != HOST_COMMAND).map(Path::new);
    let library = first_argument.filter(|path| is_host && path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("dll")));
    Some(library.unwrap_or(program)).filter(|path| path.is_absolute() && (path.extension().is_some() || !cfg!(windows)))
}

#[cfg(test)]
#[path = "../tests/unit/program_file.rs"]
mod tests;
