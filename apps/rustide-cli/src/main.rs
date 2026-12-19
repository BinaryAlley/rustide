//! The `rustide-cli` executable. `rustide-cli mcp` serves Rustide to an AI agent over the Model Context Protocol, on
//! standard input and output: a headless Rustide in this process, or with `--attach` the desktop Rustide already
//! running for this user. Run it with no arguments for the usage.

use std::{
    env,
    io::{self, BufReader, Write as _},
    process::ExitCode,
    sync::Arc,
};

use gpui::App;
use rustide_automation::AutomationEndpoint;
use rustide_cli::{CliArguments, USAGE, serve_attached_mcp, start_headless_mcp};
use rustide_git::{GitProgram, GitServiceOptions};
use rustide_platform::configuration_folder;
use rustide_user_interface::SettingsRegistry;

fn main() -> ExitCode {
    let arguments = match CliArguments::parse(env::args_os().skip(1)) {
        Ok(arguments) => arguments,
        Err(message) => return fail(&format!("{message}\n\n{USAGE}")),
    };
    if arguments.is_attaching {
        return match serve_attached_mcp(&arguments, &AutomationEndpoint::default_file(), io::stdin().lock(), io::stdout().lock()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => fail(&message),
        };
    }
    gpui_platform::headless().run(move |app: &mut App| {
        SettingsRegistry::start(app, configuration_folder());
        let git_options = GitServiceOptions::new(Arc::new(GitProgram::from_environment()));
        if let Err(message) = start_headless_mcp(app, arguments, git_options, BufReader::new(io::stdin()), io::stdout()) {
            let _code = fail(&message);
            app.quit();
        }
    });
    ExitCode::SUCCESS
}

/// Writes `message` to standard error and returns the failure exit code. Standard output belongs to the protocol.
fn fail(message: &str) -> ExitCode {
    match writeln!(io::stderr(), "rustide-cli: {message}") {
        Ok(()) => ExitCode::from(2),
        Err(_) => ExitCode::from(3),
    }
}
