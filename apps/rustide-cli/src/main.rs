//! The `rustide-cli` executable. `rustide-cli mcp` serves Rustide to an AI agent over the Model Context Protocol, on
//! standard input and output: a headless Rustide in this process, or with `--attach` the desktop Rustide already
//! running for this user. While the user has MCP switched off, it ends at once. `rustide-cli console` runs a console program that Rustide starts, and keeps
//! its window open when it has ended. Run it with no arguments for the usage.

use std::{
    env,
    io::{self, BufReader, Write as _},
    process::{self, ExitCode},
};

use gpui::App;
use rustide::use_real_console_windows;
use rustide_automation::AutomationEndpoint;
use rustide_cli::{CliArguments, USAGE, run_console_host, serve_attached_mcp, start_headless_mcp};
use rustide_containers_window::{ContainerEngineClient, EngineLimits, use_container_engine_clients};
use rustide_debug_console::CONSOLE_COMMAND;
use rustide_git::GitServiceOptions;
use rustide_platform::{RecycleBin, configuration_folder, local_state_folder};
use rustide_user_interface::{AgentPermissions, RecycleBinInUse, SettingsRegistry, SolutionState};

/// What is said while MCP is off (MCPOPTIONS-011).
const SWITCHED_OFF: &str = "MCP is switched off. Only the user can switch it on, in Tools > Options > MCP.";

fn main() -> ExitCode {
    let mut arguments = env::args_os().skip(1).peekable();
    if arguments.peek().is_some_and(|first| first == CONSOLE_COMMAND) {
        return ExitCode::from(run_console_host(arguments.skip(1)));
    }
    let arguments = match CliArguments::parse(arguments) {
        Ok(arguments) => arguments,
        Err(message) => return ExitCode::from(fail(&format!("{message}\n\n{USAGE}"))),
    };
    if !configuration_folder().is_some_and(|folder| AgentPermissions::is_mcp_on_in_folder(&folder)) {
        return ExitCode::from(fail(SWITCHED_OFF));
    }
    if arguments.is_attaching {
        return match serve_attached_mcp(&arguments, &AutomationEndpoint::default_file(), io::stdin().lock(), io::stdout().lock()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => ExitCode::from(fail(&message)),
        };
    }
    gpui_platform::headless().run(move |app: &mut App| {
        SettingsRegistry::start(app, configuration_folder());
        SolutionState::start(app, local_state_folder());
        let git_options = GitServiceOptions::for_installed_git(configuration_folder());
        use_container_engine_clients(app, ContainerEngineClient::from_environment(), EngineLimits::default());
        use_real_console_windows(app);
        RecycleBinInUse::set(app, RecycleBin::of_the_system());
        if let Err(message) = start_headless_mcp(app, arguments, git_options, BufReader::new(io::stdin()), io::stdout()) {
            // Quitting instead would end the process with success on macOS. Nothing has started yet that must be finished.
            process::exit(i32::from(fail(&message)));
        }
    });
    ExitCode::SUCCESS
}

/// Writes `message` to standard error and returns the failure exit code. Standard output belongs to the protocol.
fn fail(message: &str) -> u8 {
    match writeln!(io::stderr(), "rustide-cli: {message}") {
        Ok(()) => 2,
        Err(_) => 3,
    }
}
