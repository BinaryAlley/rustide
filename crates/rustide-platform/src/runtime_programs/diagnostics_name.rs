//! The names under which .NET runtimes listen for diagnostics, as the documentation of their diagnostics protocol gives them.

use std::str::FromStr;

/// What every such name begins with.
const BEGINNING: &str = "dotnet-diagnostic-";

/// Returns the number of the process whose runtime listens at the named pipe called `name`, or `None` when that is no such name.
#[cfg(any(windows, test))]
pub(crate) fn process_of_pipe(name: &str) -> Option<u32> {
    number(name.strip_prefix(BEGINNING)?)
}

/// Returns the number of the process whose runtime listens at the socket called `name`, and the number that tells it from others that had the same: when it
/// started, in ticks since the start of the system on Linux and in seconds since 1970 on macOS. Returns `None` when that is no such name.
#[cfg(any(unix, test))]
pub(crate) fn process_of_socket(name: &str) -> Option<(u32, u64)> {
    let (process_id, start) = name.strip_prefix(BEGINNING)?.strip_suffix("-socket")?.split_once('-')?;
    Some((number(process_id)?, number(start)?))
}

/// Returns the number that `text` is, written as a runtime writes it: without a sign and without zeros before it. No process has the number 0.
fn number<T: FromStr + ToString + Default + PartialEq>(text: &str) -> Option<T> {
    text.parse::<T>().ok().filter(|number| *number != T::default() && number.to_string() == text)
}

#[cfg(test)]
#[path = "../../tests/unit/runtime_programs/diagnostics_name.rs"]
mod tests;
