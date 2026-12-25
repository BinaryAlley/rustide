//! Exporting and importing breakpoints (BREAKPOINT-071 to BREAKPOINT-073, BREAKPOINT-078).

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandParameter, ParameterKind};
use rustide_user_interface::{BreakpointId, CommandDispatcher, CommandHandler, DocumentWell, PathDialog, SolutionService, StatusMessage};
use rustide_workspace::{KeptBreakpoints, SharedBreakpoints, SharedBreakpointsFile, shared_breakpoints_file_name};

use crate::{
    breakpoint_commands::EXPORT,
    breakpoint_target::{BreakpointTarget, FILE_PARAMETER, LINE_PARAMETER},
    breakpoints_view::BreakpointsView,
    window_commands::{EXPORT_SELECTED, EXPORT_SHOWN, IMPORT, NOTHING_SELECTED, enable_when},
};

/// The name of the argument with the exported file.
const PATH: &str = "path";

/// The commands are for the user until the tests of their limits for agents exist (BREAKPOINT-078).
const USER_ONLY: AgentAccess = AgentAccess::UserOnly { reason: "Only the user can export and import breakpoints." };

/// What each of the commands says without a solution, whose folder the paths in the file start from.
const NO_SOLUTION: &str = "Open a solution first: the paths of the breakpoints start in its folder.";

/// The input of the commands of the window.
const PATH_PARAMETERS: &[CommandParameter] = &[PATH_PARAMETER];

/// See [`PATH_PARAMETERS`].
const PATH_PARAMETER: CommandParameter = CommandParameter {
    name: PATH,
    description: "The absolute path of the file with the exported breakpoints. Without it the dialog of the operating system asks for one. A file that exists is not replaced by an export.",
    kind: ParameterKind::Path,
    is_required: false,
};

/// The inputs of [`EXPORT`].
const LINE_PARAMETERS: &[CommandParameter] = &[FILE_PARAMETER, LINE_PARAMETER, PATH_PARAMETER];

/// What exports and imports.
#[derive(Debug, Clone)]
struct BreakpointExchange {
    /// The breakpoints with what is shown and selected of them.
    view: Entity<BreakpointsView>,
    /// The solution that they belong to.
    solution: Entity<SolutionService>,
}

impl BreakpointExchange {
    /// Returns the path of the open solution.
    fn solution_path(&self, app: &App) -> Option<PathBuf> {
        self.solution.read(app).session().map(|session| session.solution().path().to_path_buf())
    }

    /// Returns the path of the open solution, and its folder.
    ///
    /// # Errors
    ///
    /// Returns that none is open.
    fn solution_and_folder(&self, app: &App) -> Result<(PathBuf, PathBuf), String> {
        let solution = self.solution_path(app).ok_or(NO_SOLUTION)?;
        let folder = solution.parent().map(Path::to_path_buf).ok_or(NO_SOLUTION)?;
        Ok((solution, folder))
    }

    /// Writes the breakpoints `ids` into the file that `arguments` name, or into the one that the user chooses.
    ///
    /// # Errors
    ///
    /// Returns that no solution is open, that there is nothing to write, or that the path is not absolute.
    fn export(&self, ids: &[BreakpointId], arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let (solution, folder) = self.solution_and_folder(app)?;
        let kept = kept_of(&self.view, ids, app);
        if kept.breakpoints.is_empty() {
            return Err("There are no breakpoints to export.".to_owned());
        }
        if let Some(path) = path_in(arguments)? {
            write_in_background(SharedBreakpointsFile::new(path, folder), kept, false, app);
            return Ok(());
        }
        let started_in = folder.clone();
        PathDialog::ask_for_new_file(app, &started_in, &shared_breakpoints_file_name(&solution), move |path, chosen_app| {
            // The dialog has asked whether a file that exists is replaced.
            write_in_background(SharedBreakpointsFile::new(path, folder), kept, true, chosen_app);
            Ok(())
        });
        Ok(())
    }

    /// Adds the breakpoints in the file that `arguments` name, or in the one that the user chooses.
    ///
    /// # Errors
    ///
    /// Returns that no solution is open or that the path is not absolute.
    fn import(&self, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        self.solution_and_folder(app)?;
        if let Some(path) = path_in(arguments)? {
            return self.read_in_background(path, app);
        }
        let importing = self.clone();
        PathDialog::File("Import").ask(app, move |path, chosen_app| importing.read_in_background(path, chosen_app));
        Ok(())
    }

    /// Reads the file at `path` on a background thread and adds what it holds, unless another solution is open by then. The status bar says what came of it.
    ///
    /// # Errors
    ///
    /// Returns that no solution is open.
    fn read_in_background(&self, path: PathBuf, app: &mut App) -> Result<(), String> {
        let (solution, folder) = self.solution_and_folder(app)?;
        let file = SharedBreakpointsFile::new(path, folder);
        let reading = app.background_executor().spawn(async move { file.read() });
        let (origin, importing) = (CommandDispatcher::origin(app), self.clone());
        app.spawn(async move |task_app| {
            let outcome = reading.await;
            task_app.update(|read_app| {
                CommandDispatcher::run_for(read_app, origin, |origin_app| {
                    let message = match outcome {
                        Ok(_) if importing.solution_path(origin_app).as_ref() != Some(&solution) => {
                            "The breakpoints were not imported, because their solution was closed.".to_owned()
                        }
                        Ok(shared) => importing.add(shared, origin_app),
                        Err(error) => format!("The breakpoints were not imported: {error}."),
                    };
                    StatusMessage::set(origin_app, message);
                });
            });
        })
        .detach();
        Ok(())
    }

    /// Adds `shared` to the breakpoints and opens the groups that they are in, so that they can be seen. Returns what the status bar says of it.
    fn add(&self, shared: SharedBreakpoints, app: &mut App) -> String {
        let (found, left_out) = (shared.kept.breakpoints.len(), shared.left_out);
        let service = self.view.read(app).service().clone();
        let groups: BTreeSet<String> = shared.kept.breakpoints.iter().filter_map(|breakpoint| breakpoint.group.clone()).collect();
        let added = service.update(app, |this, context| this.import(shared.kept, context));
        self.view.update(app, |view, context| {
            let known = view.service().read(context).groups();
            let written: Vec<String> = groups.iter().filter_map(|name| known.find(name)).map(str::to_owned).collect();
            for name in written {
                view.open_group(&name, context);
            }
        });
        let there = found.saturating_sub(added);
        let mut parts = vec![format!("Breakpoints imported: {added}.")];
        parts.extend((there > 0).then(|| format!("Already there: {there}.")));
        parts.extend((left_out > 0).then(|| format!("Left out, because they make no sense here or are too many: {left_out}.")));
        parts.join(" ")
    }
}

/// Returns the breakpoints `ids` of `view` with the groups that they are in.
fn kept_of(view: &Entity<BreakpointsView>, ids: &[BreakpointId], app: &App) -> KeptBreakpoints {
    let this = view.read(app);
    this.service().read(app).kept(&this.usable_of(ids, app))
}

/// Returns the path that `arguments` give, if they give one.
///
/// # Errors
///
/// Returns that it is not absolute.
fn path_in(arguments: &CommandArguments) -> Result<Option<PathBuf>, String> {
    let Some(path) = arguments.get(PATH).map(PathBuf::from) else { return Ok(None) };
    if path.is_absolute() { Ok(Some(path)) } else { Err("The file has to be given with its absolute path.".to_owned()) }
}

/// Writes `kept` into `file` on a background thread. The status bar says what came of it.
fn write_in_background(file: SharedBreakpointsFile, kept: KeptBreakpoints, can_replace: bool, app: &mut App) {
    let count = kept.breakpoints.len();
    let writing = app.background_executor().spawn(async move { file.write(&kept, can_replace) });
    app.spawn(async move |task_app| {
        let message = match writing.await {
            Ok(0) => format!("Breakpoints exported: {count}."),
            Ok(left_out) => {
                let written = count.saturating_sub(left_out);
                format!("Breakpoints exported: {written}. Left out, because their files are outside the folder of the solution: {left_out}.")
            }
            Err(error) => format!("The breakpoints were not exported: {error}."),
        };
        task_app.update(|written_app| StatusMessage::set(written_app, message));
    })
    .detach();
}

/// Registers the commands that export and import the breakpoints of `view`, which belong to `solution`. The one for a line acts at the caret of `documents`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_breakpoint_exchange(
    app: &mut App,
    view: &Entity<BreakpointsView>,
    solution: &Entity<SolutionService>,
    documents: &Entity<DocumentWell>,
) -> Result<(), CommandError> {
    let exchange = BreakpointExchange { view: view.clone(), solution: solution.clone() };
    let shown = exchange.clone();
    let export_shown: CommandHandler = Rc::new(move |arguments, run_app| {
        let ids: Vec<BreakpointId> = shown.view.read(run_app).rows(run_app).found().iter().map(|(id, _)| *id).collect();
        shown.export(&ids, arguments, run_app)
    });
    let command = |id, label| Command::new(id, label).with_agent_access(USER_ONLY).with_parameters(PATH_PARAMETERS);
    CommandDispatcher::register(app, command(EXPORT_SHOWN, "Export Breakpoints").with_icon("export-breakpoint"), Some(export_shown))?;
    let selected = exchange.clone();
    let export_selected: CommandHandler = Rc::new(move |arguments, run_app| {
        let ids = selected.view.read(run_app).selected_with_members(run_app);
        if ids.is_empty() { Err(NOTHING_SELECTED.to_owned()) } else { selected.export(&ids, arguments, run_app) }
    });
    CommandDispatcher::register(app, command(EXPORT_SELECTED, "Export selected...").with_icon("export-breakpoint"), Some(export_selected))?;
    let (on_line, well) = (exchange.clone(), documents.clone());
    let export_line: CommandHandler = Rc::new(move |arguments, run_app| {
        let target = BreakpointTarget::of(arguments, &well, run_app)?;
        let ids = target.required_breakpoints(on_line.view.read(run_app).service().read(run_app))?;
        on_line.export(&ids, arguments, run_app)
    });
    let line_command = Command::new(EXPORT, "Export...").with_icon("export-breakpoint").with_agent_access(USER_ONLY).with_parameters(LINE_PARAMETERS);
    CommandDispatcher::register(app, line_command, Some(export_line))?;
    let importing = exchange.clone();
    let import: CommandHandler = Rc::new(move |arguments, run_app| importing.import(arguments, run_app));
    CommandDispatcher::register(app, command(IMPORT, "Import Breakpoints").with_icon("import-breakpoints"), Some(import))?;
    enable_when(app, view, &[EXPORT_SHOWN], BreakpointsView::has_found);
    enable_when(app, view, &[EXPORT_SELECTED], |this, asked_app| !this.selected_with_members(asked_app).is_empty());
    CommandDispatcher::set_enablement(app, IMPORT, Rc::new(move |asked_app| exchange.solution_path(asked_app).is_some()));
    Ok(())
}
