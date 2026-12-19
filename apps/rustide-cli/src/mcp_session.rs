//! Starting an MCP session: against a headless Rustide in this process, or attached to the running desktop one.

use std::{
    io::{BufRead, Write},
    path::Path,
    thread,
};

use gpui::App;
use rustide::Workbench;
use rustide_automation::{AutomationEndpoint, TcpAutomationClient, start_automation};
use rustide_git::{GitService, GitServiceOptions};
use rustide_workspace::HostLaunchOptions;

use crate::{CliArguments, serve_mcp};

/// Starts a headless Rustide in `app` and serves it over MCP on its own thread, reading `input` and writing `output`.
/// Opens the solution `arguments` name first, whose Git repository is read as `git_options` say. When `input` ends, the protocol thread
/// stops and `app` quits, after Git has done what it is doing in the repository (GITBASE-095).
///
/// # Errors
///
/// Returns why the session cannot start: the workbench cannot be created or the thread cannot be started.
pub fn start_headless_mcp(
    app: &mut App,
    arguments: CliArguments,
    git_options: GitServiceOptions,
    input: impl BufRead + Send + 'static,
    output: impl Write + Send + 'static,
) -> Result<(), String> {
    let workbench = Workbench::create_with_git(app, HostLaunchOptions::from_environment(), git_options).map_err(|error| error.to_string())?;
    if let Some(path) = arguments.solution {
        workbench.solution.update(app, |service, context| service.open(path, context));
    }
    let (client, answering) = start_automation(app);
    let allowed_folders = arguments.allowed_folders;
    thread::Builder::new()
        .name("mcp".to_owned())
        .spawn(move || {
            if let Err(error) = serve_mcp(input, output, &client, &allowed_folders) {
                tracing::error!(%error, "the MCP session ended with an error");
            }
        })
        .map_err(|error| error.to_string())?;
    app.spawn(async move |task_app| {
        answering.await;
        task_app.update(|quit_app| workbench.git.update(quit_app, GitService::finish_operations)).await;
        task_app.update(|quit_app| quit_app.quit());
        // Nothing else keeps the services, such as the one for Git, whose states the agent reads until the end.
        drop(workbench);
    })
    .detach();
    Ok(())
}

/// Serves the desktop Rustide that published its endpoint in `endpoint_file` over MCP, reading `input` and writing
/// `output` until `input` ends.
///
/// # Errors
///
/// Returns why, in a sentence, when no Rustide can be reached or the input or output fails.
pub fn serve_attached_mcp(arguments: &CliArguments, endpoint_file: &Path, input: impl BufRead, output: impl Write) -> Result<(), String> {
    let client = AutomationEndpoint::read(endpoint_file).and_then(|endpoint| TcpAutomationClient::connect(&endpoint)).map_err(|error| error.to_string())?;
    serve_mcp(input, output, &client, &arguments.allowed_folders).map_err(|error| error.to_string())
}
