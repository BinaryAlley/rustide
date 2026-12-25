//! The [`ConsoleWindowOpener`] type.

use std::{
    env, io,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::Duration,
};

use crate::{CONSOLE_PIPE_VARIABLE, CONSOLE_SECRET_VARIABLE, ConsoleServer, ConsoleWindow, STARTUP_HOOKS_VARIABLE, hook_environment};

/// The first argument that makes `rustide-cli` a console host.
pub const CONSOLE_COMMAND: &str = "console";

/// The argument that makes the console host keep a window for a program that the debugger starts, instead of starting one itself.
pub const DEBUGGED_FLAG: &str = "--debugged";

/// How long the host may take to greet (DEBUGRUN-145).
const HOST_LIMIT: Duration = Duration::from_secs(10);

/// Opens the console windows of debugged programs with Rustide's console host.
#[derive(Debug, Clone)]
pub struct ConsoleWindowOpener {
    /// The program that is the host, `rustide-cli`.
    host: PathBuf,
    /// The startup hook, which moves the program into the window.
    hook: PathBuf,
    /// Says how the host is to be started: in a window of its own, or in tests without one.
    prepare: fn(&mut Command),
}

impl ConsoleWindowOpener {
    /// Creates what opens windows of the program `host` for programs that the library `hook` moves into them. `prepare` gives the host its console.
    pub const fn new(host: PathBuf, hook: PathBuf, prepare: fn(&mut Command)) -> Self {
        Self { host, hook, prepare }
    }

    /// Opens a window called `title`, and returns it when the host has greeted. This waits for that, so it is not called on the user interface thread.
    ///
    /// # Errors
    ///
    /// Returns why there is no window, as a part of a sentence in Rustide's own words and those of the operating system. Nothing of the host is left then.
    pub fn open(&self, title: &str) -> Result<ConsoleWindow, String> {
        // The hook would not be missed before the program runs without the window, and then nobody could say why.
        for (file, name) in [(&self.host, "console host"), (&self.hook, "startup hook")] {
            if !file.is_file() {
                tracing::warn!(path = %file.display(), "the {name} for a debugged program is missing");
                return Err(format!("the {name} is not where Rustide looks for it"));
            }
        }
        let server = ConsoleServer::start().map_err(|error| error.to_string())?;
        let (pipe, hook_secret) = (server.path().to_path_buf(), server.hook_secret().clone());
        let mut host = self.start_host(&server).map_err(|error| format!("the console host could not be started: {error}"))?;
        let host_process_id = host.id();
        let mut window = server.serve(host_process_id, title, HOST_LIMIT).map_err(|error| {
            end_by_force(&mut host);
            error.to_string()
        })?;
        let user_hooks = env::var(STARTUP_HOOKS_VARIABLE).ok();
        window.environment = hook_environment(&self.hook, user_hooks.as_deref(), &pipe, &hook_secret, host_process_id);
        Ok(window)
    }

    /// Starts the host of a window at which `server` listens. It gets none of the standard streams of this process, which may be those of an agent.
    fn start_host(&self, server: &ConsoleServer) -> io::Result<Child> {
        let mut command = Command::new(&self.host);
        command.args([CONSOLE_COMMAND, DEBUGGED_FLAG]);
        command.env(CONSOLE_PIPE_VARIABLE, server.path()).env(CONSOLE_SECRET_VARIABLE, server.host_secret().expose());
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        (self.prepare)(&mut command);
        command.spawn()
    }
}

/// Ends `host`, which has not greeted, and waits until it is gone.
fn end_by_force(host: &mut Child) {
    if let Err(error) = host.kill().and_then(|()| host.wait()) {
        tracing::debug!(%error, "a console host that was given up had ended already");
    }
}
