//! Starting an MCP session: against a headless Rustide in this process, or attached to the running desktop one.

use std::{
    io::{self, BufRead, Write},
    path::{self, Path, PathBuf},
    rc::Rc,
    thread,
    time::Duration,
};

use async_channel::Sender;
use gpui::{App, AppContext as _, FutureExt as _};
use rustide::Workbench;
use rustide_automation::{AutomationClient as _, AutomationEndpoint, TcpAutomationClient, start_automation};
use rustide_git::GitServiceOptions;
use rustide_user_interface::{
    AgentConnections, AgentPermissions, DocumentEntry, ExitWork, UnsavedWork, changed_files, exit_rustide_unasked, register_exit_work,
};
use rustide_workspace::HostLaunchOptions;

use crate::{CliArguments, serve_mcp};

/// How long the session waits for files that are being saved before it says what is unsaved.
const SAVING_PATIENCE: Duration = Duration::from_secs(9);

/// The longest time that a session needs to say what is unsaved.
const SESSION_PATIENCE: Duration = Duration::from_secs(10);

/// Starts a headless Rustide in `app` and serves it over MCP on its own thread, reading `input` and writing `output`.
/// Opens the solution `arguments` name first, whose Git repository is read as `git_options` say. When `input` ends and every request in it is answered, Rustide
/// exits (EXITING-021). It also exits as soon as the settings have been read and MCP is off in them, or is switched off later, whoever does that
/// (MCPOPTIONS-011, MCPOPTIONS-012). Unsaved changes are not written then; the standard error output names the files that had some.
///
/// When `arguments` say so, copies of unsaved changes are kept while it runs, and stay when it ends with some, because nobody was asked. Those that others have
/// left behind are for a Rustide with a window, because nobody could answer here (RECOVER-007).
///
/// # Errors
///
/// Returns why the session cannot start: a folder that `arguments` give the agent cannot be found, the workbench cannot be created or the thread cannot be
/// started.
pub fn start_headless_mcp(
    app: &mut App,
    arguments: CliArguments,
    git_options: GitServiceOptions,
    input: impl BufRead + Send + 'static,
    output: impl Write + Send + 'static,
) -> Result<(), String> {
    let allowed_folders = full_paths(&arguments.allowed_folders)?;
    let (client, answering) = start_automation(app);
    // This looks at the disk, before there is anything that could wait for it.
    client.announce_folders(&allowed_folders).map_err(|error| error.to_string())?;
    let workbench = Workbench::create_with_git(app, HostLaunchOptions::from_environment(), git_options).map_err(|error| error.to_string())?;
    workbench.memory_profiler.update(app, |profiler, context| profiler.start(context));
    if arguments.is_keeping_unsaved_work {
        UnsavedWork::start(app, &workbench.solution, &workbench.documents);
    }
    if let Some(path) = arguments.solution {
        workbench.solution.update(app, |service, context| service.open_for_session(path, context));
    }
    client.begin_session();
    thread::Builder::new()
        .name("mcp".to_owned())
        .spawn(move || {
            if let Err(error) = serve_mcp(input, output, &client, &allowed_folders) {
                tracing::error!(%error, "the MCP session ended with an error");
            }
        })
        .map_err(|error| error.to_string())?;
    let (ending, has_ended) = async_channel::unbounded();
    let switched_off = ending.clone();
    app.spawn(async move |_| {
        answering.await;
        end_session(&ending);
    })
    .detach();
    end_when_switched_off(app, switched_off);
    app.spawn(async move |task_app| {
        // Until here this task keeps the services, such as the one for Git, and from then on what the session finishes does.
        if has_ended.recv().await.is_err() {
            tracing::debug!("nothing can end the session any more, so it ends");
        }
        task_app.update(|exit_app| {
            if let Err(error) = register_exit_work(exit_app, session_end(workbench)) {
                tracing::warn!(%error, "a session ends without saying what is unsaved");
            }
            exit_rustide_unasked(exit_app);
        });
    })
    .detach();
    Ok(())
}

/// Ends the session through `ending` once the settings have been read and MCP is off, now or later.
fn end_when_switched_off(app: &mut App, ending: Sender<()>) {
    let changes = AgentPermissions::changes(app);
    let loaded = AgentPermissions::follow_settings_file(app);
    app.spawn(async move |task_app| {
        loaded.await;
        while task_app.update(|update_app| AgentPermissions::is_mcp_on(update_app)) {
            if changes.recv().await.is_err() {
                return;
            }
        }
        // From here on the agent gets no answers any more.
        task_app.update(AgentConnections::end_all);
        end_session(&ending);
    })
    .detach();
}

/// Says through `ending` that the session is over.
fn end_session(ending: &Sender<()>) {
    if ending.try_send(()).is_err() {
        tracing::debug!("the session has ended already");
    }
}

/// Returns what the session of `workbench` does when its agent is gone: it names the documents, and the solution and project files, with unsaved changes, since
/// nobody is left to ask about them.
fn session_end(workbench: Workbench) -> ExitWork {
    let finish = Rc::new(move |app: &mut App| {
        let saved = DocumentEntry::saves(app).finished().with_timeout(SAVING_PATIENCE, app.background_executor());
        // All of the workbench is used here, so that all its services stay until every feature has finished.
        let Workbench { documents, .. } = workbench.clone();
        app.spawn(async move |task_app| {
            if saved.await.is_err() {
                tracing::warn!("a file is still being saved, so it counts as unsaved");
            }
            let unsaved: Vec<PathBuf> = task_app.read_entity(&documents, |well, read_app| {
                let changed = well.documents().into_iter().filter(|entry| entry.is_dirty(read_app)).map(|entry| entry.path().to_path_buf());
                changed.chain(changed_files(read_app)).collect()
            });
            report_unsaved(&unsaved, &mut io::stderr()).map_err(|error| error.to_string())
        })
    });
    ExitWork { name: "Session", limit: SESSION_PATIENCE, finish }
}

/// Writes to `output` that the changes in the files at `paths` are lost, unless there are none.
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
/// Returns why, in a sentence, when no Rustide can be reached, it cannot find a folder that `arguments` give the agent, or the input or output fails.
pub fn serve_attached_mcp(arguments: &CliArguments, endpoint_file: &Path, input: impl BufRead, output: impl Write) -> Result<(), String> {
    let client = AutomationEndpoint::read(endpoint_file).and_then(|endpoint| TcpAutomationClient::connect(&endpoint)).map_err(|error| error.to_string())?;
    serve_mcp(input, output, &client, &full_paths(&arguments.allowed_folders)?).map_err(|error| error.to_string())
}

/// Returns the full paths of `folders`, which can be written from the folder this program runs in. The desktop Rustide runs in another one.
///
/// # Errors
///
/// Returns which one has no full path, and why.
fn full_paths(folders: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    folders.iter().map(|folder| path::absolute(folder).map_err(|error| format!("the folder {} cannot be used: {error}", folder.display()))).collect()
}

#[cfg(test)]
#[path = "../tests/unit/mcp_session.rs"]
mod tests;
