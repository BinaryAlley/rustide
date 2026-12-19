//! Starting an MCP session: against a headless Rustide in this process, or attached to the running desktop one.

use std::{
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    rc::Rc,
    thread,
    time::Duration,
};

use gpui::{App, AppContext as _, FutureExt as _};
use rustide::Workbench;
use rustide_automation::{AutomationEndpoint, TcpAutomationClient, start_automation};
use rustide_git::GitServiceOptions;
use rustide_user_interface::{DocumentEntry, ExitWork, exit_rustide, register_exit_work};
use rustide_workspace::HostLaunchOptions;

use crate::{CliArguments, serve_mcp};

/// How long the session waits for files that are being saved before it says what is unsaved.
const SAVING_PATIENCE: Duration = Duration::from_secs(9);

/// The longest time that a session needs to say what is unsaved.
const SESSION_PATIENCE: Duration = Duration::from_secs(10);

/// Starts a headless Rustide in `app` and serves it over MCP on its own thread, reading `input` and writing `output`.
/// Opens the solution `arguments` name first, whose Git repository is read as `git_options` say. When `input` ends and every request in it is answered, Rustide
/// exits (EXITING-021). Unsaved changes are not written then; the standard error output names the documents that had some.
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
        // Until here this task keeps the services, such as the one for Git, and from then on what the session finishes does.
        answering.await;
        task_app.update(|exit_app| {
            if let Err(error) = register_exit_work(exit_app, session_end(workbench)) {
                tracing::warn!(%error, "a session ends without saying what is unsaved");
            }
            exit_rustide(exit_app);
        });
    })
    .detach();
    Ok(())
}

/// Returns what the session of `workbench` does when its agent is gone: it names the documents with unsaved changes, since nobody is left to ask about them.
fn session_end(workbench: Workbench) -> ExitWork {
    let finish = Rc::new(move |app: &mut App| {
        let saved = DocumentEntry::saves(app).finished().with_timeout(SAVING_PATIENCE, app.background_executor());
        // All of the workbench is used here, so that all its services stay until every feature has finished.
        let Workbench { documents, .. } = workbench.clone();
        app.spawn(async move |task_app| {
            if saved.await.is_err() {
                tracing::warn!("a document is still being saved, so it counts as unsaved");
            }
            let unsaved: Vec<PathBuf> = task_app.read_entity(&documents, |well, read_app| {
                well.documents().into_iter().filter(|entry| entry.is_dirty(read_app)).map(|entry| entry.path().to_path_buf()).collect()
            });
            report_unsaved(&unsaved, &mut io::stderr()).map_err(|error| error.to_string())
        })
    });
    ExitWork { name: "Session", limit: SESSION_PATIENCE, finish }
}

/// Writes to `output` that the changes in the documents at `paths` are lost, unless there are none.
///
/// # Errors
///
/// Returns the error of `output`.
fn report_unsaved(paths: &[PathBuf], output: &mut impl Write) -> io::Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    writeln!(output, "rustide-cli: the session ended with unsaved changes, which were not written, in:")?;
    paths.iter().try_for_each(|path| writeln!(output, "  {}", path.display()))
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

#[cfg(test)]
#[path = "../tests/unit/mcp_session.rs"]
mod tests;
