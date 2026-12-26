//! Exporting and importing breakpoints (BREAKPOINT-071 to BREAKPOINT-073, BREAKPOINT-078).

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandParameter, ParameterKind};
use rustide_platform::can_be_local_file;
use rustide_user_interface::{
    AgentPermissions, BreakpointId, CommandDispatcher, CommandHandler, DocumentWell, Evaluations, FileAccess, PathDialog, RUN_PROGRAMS, SolutionService,
    StatusMessage, agent_refusal, permission_refusal,
};
use rustide_workspace::{
    AgentChange, AgentWriting, KeptBreakpoints, SharedBreakpoints, SharedBreakpointsFile, SharedBreakpointsFileError, shared_breakpoints_file_name,
};

use crate::{
    breakpoint_commands::EXPORT,
    breakpoint_target::{BreakpointTarget, FILE_PARAMETER, LINE_PARAMETER},
    breakpoints_view::BreakpointsView,
    window_commands::{EXPORT_SELECTED, EXPORT_SHOWN, IMPORT, NOTHING_SELECTED, enable_when},
};

/// The name of the argument with the exported file.
const PATH: &str = "path";

/// What an agent needs to import a file, which only the file tells. So the command does not ask for it at first, and refuses the file when it was read
/// (BREAKPOINT-078).
const CAN_RUN_CODE: AgentAccess =
    AgentAccess::DependsOnState { explanation: "It needs the permission Run Programs when a breakpoint of the file has an expression or a message." };

/// What each of the commands says without a solution, whose folder the paths in the file start from.
const NO_SOLUTION: &str = "Open a solution first: the paths of the breakpoints start in its folder.";

/// The input of the commands of the window.
const PATH_PARAMETERS: &[CommandParameter] = &[PATH_PARAMETER];

/// See [`PATH_PARAMETERS`].
const PATH_PARAMETER: CommandParameter = CommandParameter {
    name: PATH,
    description: "The absolute path of the file with the exported breakpoints. Without it the dialog of the operating system asks the user for one, so an AI agent has to give it. A file that exists is not replaced by an export.",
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

    /// Writes the breakpoints `ids` into the file at `given_path`, or into the one that the user chooses without it.
    ///
    /// # Errors
    ///
    /// Returns that no solution is open or that there is nothing to write.
    fn export(&self, ids: &[BreakpointId], given_path: Option<PathBuf>, app: &mut App) -> Result<(), String> {
        let (solution, folder) = self.solution_and_folder(app)?;
        let kept = kept_of(&self.view, ids, app);
        if kept.breakpoints.is_empty() {
            return Err("There are no breakpoints to export.".to_owned());
        }
        if let Some(path) = given_path {
            write_in_background(path, folder, kept, false, app);
            return Ok(());
        }
        let started_in = folder.clone();
        PathDialog::ask_for_new_file(app, &started_in, &shared_breakpoints_file_name(&solution), move |path, chosen_app| {
            // The dialog has asked whether a file that exists is replaced.
            write_in_background(path, folder, kept, true, chosen_app);
            Ok(())
        });
        Ok(())
    }

    /// Adds the breakpoints in the file that `arguments` name, or in the one that the user chooses.
    ///
    /// # Errors
    ///
    /// Returns what [`path_in`] does, or that no solution is open.
    fn import(&self, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let given_path = path_in(arguments, app)?;
        self.solution_and_folder(app)?;
        if let Some(path) = given_path {
            return self.read_in_background(path, app);
        }
        let importing = self.clone();
        PathDialog::File("Import").ask(app, move |path, chosen_app| importing.read_in_background(path, chosen_app));
        Ok(())
    }

    /// Reads the file at `path` on a background thread and adds what it holds, unless another solution is open by then. The status bar says what came of it.
    /// What whoever is behind it may do is what counts now, as for every command.
    ///
    /// # Errors
    ///
    /// Returns that no solution is open.
    fn read_in_background(&self, path: PathBuf, app: &mut App) -> Result<(), String> {
        let (solution, folder) = self.solution_and_folder(app)?;
        let access = FileAccess::now(app);
        let may_run_code = access.is_unrestricted() || AgentPermissions::is_on(app, &RUN_PROGRAMS);
        let reading = app.background_executor().spawn(async move { read_for(&access, may_run_code, path, folder) });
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
                        Err(message) => message,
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

/// Returns the path that `arguments` give, if they give one. An agent has to, since no dialog opens for one, and may use the file by its name. The commands ask
/// this before anything else, so that the refusal says nothing of the breakpoints (BREAKPOINT-078).
///
/// # Errors
///
/// Returns why the path cannot be used, or that an agent gives none.
fn path_in(arguments: &CommandArguments, app: &App) -> Result<Option<PathBuf>, String> {
    let access = FileAccess::now(app);
    let Some(path) = arguments.get(PATH).map(PathBuf::from) else {
        return if access.is_unrestricted() { Ok(None) } else { Err(agent_refusal("An AI agent has to give the path of the file.")) };
    };
    access.check(&path, None)?;
    if !path.is_absolute() {
        return Err("The file has to be given with its absolute path.".to_owned());
    }
    // Such as a stream of a file that is there, which would change that file.
    if !access.is_unrestricted() && !can_be_local_file(&path) {
        return Err(agent_refusal("The path is not that of an ordinary file on this computer."));
    }
    Ok(Some(path))
}

/// Reads the file at `path` for the one with `access`, who may have breakpoints run code of the program if `may_run_code`, in the solution in `folder`. This
/// reads the disk.
///
/// # Errors
///
/// Returns what the status bar says when nothing is taken.
fn read_for(access: &FileAccess, may_run_code: bool, path: PathBuf, folder: PathBuf) -> Result<SharedBreakpoints, String> {
    access.check_on_disk(&path)?;
    let followed = access.with_followed_folders();
    let read = SharedBreakpointsFile::new(path, folder).read_limited(may_run_code, |file, destination| followed.check(file, Some(destination)).is_ok());
    read.map_err(|error| {
        if error == SharedBreakpointsFileError::RunsCode {
            let message = permission_refusal(&RUN_PROGRAMS);
            tracing::warn!(id = %IMPORT, message, "a command was refused to an AI agent");
            return message;
        }
        format!("The breakpoints were not imported: {error}.")
    })
}

/// Writes `kept` into the file at `path` on a background thread, for the solution in `folder`, if whoever is behind it may use the place where the path leads.
/// The status bar says what came of it.
fn write_in_background(path: PathBuf, folder: PathBuf, kept: KeptBreakpoints, can_replace: bool, app: &mut App) {
    let (count, access) = (kept.breakpoints.len(), FileAccess::now(app));
    let noted = Evaluations::note_writing(app, AgentChange::of_files([path.clone()]));
    let writing = app.background_executor().spawn(async move {
        access.check_on_disk(&path)?;
        noted.as_ref().map_or(Ok(()), AgentWriting::note).map_err(|error| error.to_string())?;
        let written = SharedBreakpointsFile::new(path, folder).write(&kept, can_replace);
        if let Some(ended) = noted {
            ended.end();
        }
        written.map_err(|error| format!("The breakpoints were not exported: {error}."))
    });
    app.spawn(async move |task_app| {
        let message = match writing.await {
            Ok(0) => format!("Breakpoints exported: {count}."),
            Ok(left_out) => {
                let written = count.saturating_sub(left_out);
                format!("Breakpoints exported: {written}. Left out, because their files are outside the folder of the solution: {left_out}.")
            }
            Err(message) => message,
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
        let path = path_in(arguments, run_app)?;
        let ids: Vec<BreakpointId> = shown.view.read(run_app).rows(run_app).found().iter().map(|(id, _)| *id).collect();
        shown.export(&ids, path, run_app)
    });
    let command = |id, label| Command::new(id, label).with_parameters(PATH_PARAMETERS);
    CommandDispatcher::register(app, command(EXPORT_SHOWN, "Export Breakpoints").with_icon("export-breakpoint"), Some(export_shown))?;
    let selected = exchange.clone();
    let export_selected: CommandHandler = Rc::new(move |arguments, run_app| {
        let path = path_in(arguments, run_app)?;
        let ids = selected.view.read(run_app).selected_with_members(run_app);
        if ids.is_empty() { Err(NOTHING_SELECTED.to_owned()) } else { selected.export(&ids, path, run_app) }
    });
    CommandDispatcher::register(app, command(EXPORT_SELECTED, "Export selected...").with_icon("export-breakpoint"), Some(export_selected))?;
    let (on_line, well) = (exchange.clone(), documents.clone());
    let export_line: CommandHandler = Rc::new(move |arguments, run_app| {
        let path = path_in(arguments, run_app)?;
        let target = BreakpointTarget::of(arguments, &well, run_app)?;
        let ids = target.required_breakpoints(on_line.view.read(run_app).service().read(run_app))?;
        on_line.export(&ids, path, run_app)
    });
    let line_command = Command::new(EXPORT, "Export...").with_icon("export-breakpoint").with_parameters(LINE_PARAMETERS);
    CommandDispatcher::register(app, line_command, Some(export_line))?;
    let importing = exchange.clone();
    let import: CommandHandler = Rc::new(move |arguments, run_app| importing.import(arguments, run_app));
    let import_command = command(IMPORT, "Import Breakpoints").with_icon("import-breakpoints").with_agent_access(CAN_RUN_CODE);
    CommandDispatcher::register(app, import_command, Some(import))?;
    CommandDispatcher::set_agent_needs(app, IMPORT, Rc::new(|_, _| Ok(Vec::new())));
    enable_when(app, view, &[EXPORT_SHOWN], BreakpointsView::has_found);
    enable_when(app, view, &[EXPORT_SELECTED], |this, asked_app| !this.selected_with_members(asked_app).is_empty());
    CommandDispatcher::set_enablement(app, IMPORT, Rc::new(move |asked_app| exchange.solution_path(asked_app).is_some()));
    Ok(())
}
