//! The [`hook_environment`] function.

use std::{collections::BTreeMap, path::Path};

use crate::ConsoleSecret;

/// The variable in which the .NET runtime looks for startup hooks.
pub const STARTUP_HOOKS_VARIABLE: &str = "DOTNET_STARTUP_HOOKS";

/// The variable that tells the startup hook, and the console host, where Rustide listens.
pub const CONSOLE_PIPE_VARIABLE: &str = "RUSTIDE_CONSOLE_PIPE";

/// The variable that tells the startup hook the number of the host's process.
pub const CONSOLE_PROCESS_VARIABLE: &str = "RUSTIDE_CONSOLE_PROCESS";

/// The variable that tells the startup hook, and the console host, its secret.
pub const CONSOLE_SECRET_VARIABLE: &str = "RUSTIDE_CONSOLE_SECRET";

/// What the .NET runtime takes as the end of a startup hook when there are several.
pub const HOOK_SEPARATOR: char = if cfg!(windows) { ';' } else { ':' };

/// Returns the variables that a debugged program gets so that the startup hook at `hook` moves it into the window of the host `host_process_id`
/// (DEBUGRUN-144): it reaches Rustide at `pipe` and shows `secret`. `user_hooks` is what the user has in `DOTNET_STARTUP_HOOKS`, which stays.
pub fn hook_environment(hook: &Path, user_hooks: Option<&str>, pipe: &Path, secret: &ConsoleSecret, host_process_id: u32) -> BTreeMap<String, String> {
    let mut hooks = hook.to_string_lossy().into_owned();
    if let Some(user_hooks) = user_hooks.filter(|named| !named.is_empty()) {
        hooks.push(HOOK_SEPARATOR);
        hooks.push_str(user_hooks);
    }
    let variables = [
        (STARTUP_HOOKS_VARIABLE, hooks),
        (CONSOLE_PIPE_VARIABLE, pipe.to_string_lossy().into_owned()),
        (CONSOLE_PROCESS_VARIABLE, host_process_id.to_string()),
        (CONSOLE_SECRET_VARIABLE, secret.expose().to_owned()),
    ];
    variables.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()
}

#[cfg(test)]
#[path = "../tests/unit/hook_environment.rs"]
mod tests;
