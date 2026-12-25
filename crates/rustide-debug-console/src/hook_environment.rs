//! The [`hook_environment`] function.

use std::{collections::BTreeMap, path::Path};

use crate::ConsoleSecret;

/// Returns the variables that a debugged program gets so that the startup hook at `hook` moves it into the window of the host `host_process_id`
/// (DEBUGRUN-144): it reaches Rustide at `pipe` and shows `secret`. `user_hooks` is what the user has in `DOTNET_STARTUP_HOOKS`, which stays.
pub const fn hook_environment(hook: &Path, user_hooks: Option<&str>, pipe: &Path, secret: &ConsoleSecret, host_process_id: u32) -> BTreeMap<String, String> {
    let _: (&Path, Option<&str>, &Path, &ConsoleSecret, u32) = (hook, user_hooks, pipe, secret, host_process_id);
    BTreeMap::new()
}

#[cfg(test)]
#[path = "../tests/unit/hook_environment.rs"]
mod tests;
