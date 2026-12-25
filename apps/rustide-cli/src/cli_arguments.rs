//! The [`CliArguments`] type: what `rustide-cli` was asked to do.

use std::{ffi::OsString, path::PathBuf};

/// The usage text shown when the arguments cannot be understood.
pub const USAGE: &str = "usage: rustide-cli mcp [--solution <file>] [--allow <folder>]... [--keep-unsaved-work] [--attach]
       rustide-cli console [--window] -- <program> [<argument>]...
       rustide-cli console --debugged

  mcp                Serves Rustide to an AI agent over the Model Context Protocol, on standard input and output.
  --solution <file>  Opens this .sln or .slnx file first. Not with --attach.
  --allow <folder>   Lets the agent name paths inside this folder too, besides the open solution's folder.
  --keep-unsaved-work
                     Keeps copies of unsaved changes, which the next Rustide with a window offers if this one crashes. Not with --attach.
  --attach           Works in the desktop Rustide already running for this user instead of a headless one.
  console            Runs the program in this console, then says how it ended and waits for Enter. Rustide starts console programs this way.
  --window           Uses the console of the window that this was started in, whatever its standard input and output are.
  --debugged         Keeps this console for a program that Rustide debugs. Only Rustide can start it so.";

/// What `rustide-cli mcp` was asked to do.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CliArguments {
    /// The solution to open first, if any.
    pub solution: Option<PathBuf>,
    /// The folders, besides the open solution's, inside which the agent may name paths.
    pub allowed_folders: Vec<PathBuf>,
    /// Whether to attach to the running desktop Rustide instead of starting a headless one.
    pub is_attaching: bool,
    /// Whether a headless Rustide keeps copies of unsaved changes for the case that it crashes (RECOVER-007).
    pub is_keeping_unsaved_work: bool,
}

impl CliArguments {
    /// Reads the arguments after the program name.
    ///
    /// # Errors
    ///
    /// Returns why the arguments cannot be understood, in a sentence, when they do not start with `mcp`, name an
    /// unknown option, leave out an option's value, or ask to open a solution or to keep unsaved work while attaching.
    pub fn parse(arguments: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut arguments = arguments.into_iter();
        if arguments.next().as_deref() != Some("mcp".as_ref()) {
            return Err("the first argument must be the command mcp".to_owned());
        }
        let mut parsed = Self::default();
        while let Some(argument) = arguments.next() {
            match argument.to_str() {
                Some("--solution") => parsed.solution = Some(arguments.next().map(PathBuf::from).ok_or("--solution needs a file")?),
                Some("--allow") => parsed.allowed_folders.push(arguments.next().map(PathBuf::from).ok_or("--allow needs a folder")?),
                Some("--attach") => parsed.is_attaching = true,
                Some("--keep-unsaved-work") => parsed.is_keeping_unsaved_work = true,
                Some(_) | None => return Err(format!("unknown argument {}", argument.to_string_lossy())),
            }
        }
        if parsed.is_attaching && parsed.solution.is_some() {
            return Err("--solution cannot be used with --attach; open the solution in the desktop Rustide".to_owned());
        }
        if parsed.is_attaching && parsed.is_keeping_unsaved_work {
            return Err("--keep-unsaved-work cannot be used with --attach; the desktop Rustide follows its settings".to_owned());
        }
        Ok(parsed)
    }
}

#[cfg(test)]
#[path = "../tests/unit/cli_arguments.rs"]
mod tests;
