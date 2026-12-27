//! Peek Difference: Git reads a file's version in the last commit, and the editor shows the comparison with it below a changed line (GITLINK-033, COMPARE-087).

use std::{path::Path, rc::Rc};

use gpui::{App, AsyncApp, Context, Entity, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError};
use rustide_editor_view::{AGENT_OPERATION_NOTE, AgentOperations, DifferencePlace, PEEK_DIFFERENCE, PEEK_DIFFERENCE_ARGUMENTS};
use rustide_user_interface::{CommandDispatcher, FileAccess, StatusMessage};

use crate::{
    GitService,
    agent_paths::follow_then,
    compare_commands::{LAST_COMMIT, remember_as},
};

/// Where the key of the command is bound: in the texts of the editor.
const KEY_CONTEXT: &str = "Editor";

/// Why a file that is new has no such view (COMPARE-087).
const NOT_COMMITTED: &str = "The last commit does not have this file, so there is nothing to compare it with.";

/// Registers Peek Difference, which acts with `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_peek_difference(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    let peeked = service.downgrade();
    let command = Command::new(PEEK_DIFFERENCE, "Peek Difference")
        .with_shortcut("Alt+F8")
        .with_shortcut_context(KEY_CONTEXT)
        .with_parameters(PEEK_DIFFERENCE_ARGUMENTS)
        .with_agent_access(AgentAccess::Harmless)
        .with_result_note(AGENT_OPERATION_NOTE);
    let run = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let known = peeked.upgrade().ok_or_else(|| "The Git feature has ended.".to_owned())?;
        known.update(run_app, |git, context| git.peek_difference(arguments.get("path"), arguments.get("line"), context))
    });
    CommandDispatcher::register_maybe_starting(app, command, run)
}

impl GitService {
    /// Shows the comparison with the last commit below `line` of the open document at `path`, or below the caret of the active one, once the version is read.
    /// What goes wrong then is said in the status bar. For an agent it is a comparison as every other (COMPARE-105): the names of the file and of its path in
    /// the commit decide here, and where they lead is looked up before Git reads anything, and before the agent is told anything else about the file.
    ///
    /// # Errors
    ///
    /// Returns why nothing is shown: an agent may not use the file, there is no such document or line, its marks are not those of the last commit, or there is
    /// nothing to compare. An agent gets the number of an operation, under which it reads what does not follow from the name ([`AgentOperations`]).
    fn peek_difference(&self, path: Option<&str>, line: Option<&str>, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let access = FileAccess::now(context);
        let named = path.map(Path::new).filter(|named| named.is_absolute());
        if let Some(file) = named {
            // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
            access.check(file, None)?;
        }
        let found = DifferencePlace::find(path, line, context);
        let file = found.as_ref().ok().map(DifferencePlace::file).or(named).map(Path::to_path_buf);
        if let Some(meant) = &file {
            access.check(meant, None)?;
        }
        match (found.and_then(|place| self.start_peek(place, context)), file) {
            // The reason can tell whether a file is there or the commit has it, which is no matter of an agent when a link leads the path outside.
            (Err(reason), Some(meant)) if !access.is_unrestricted() => {
                let operation = AgentOperations::start(context);
                let telling = follow_then(vec![meant], access, context, move |_, checked, update_context| {
                    // Why the path may not be used is told already.
                    let problem = checked.err().unwrap_or_else(|| {
                        StatusMessage::set(update_context, reason.clone());
                        reason
                    });
                    AgentOperations::end(update_context, operation, Err(problem));
                });
                telling.detach();
                Ok(Some(operation))
            }
            (started, _) => started,
        }
    }

    /// Reads the version of the last commit for `place` and shows the comparison there. Returns the number of the operation when an agent wants it.
    ///
    /// # Errors
    ///
    /// Returns why nothing is read: an agent may not use one of the files by its name, the marks of the document are not those of the last commit, or there is
    /// nothing to compare.
    fn start_peek(&self, place: DifferencePlace, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let (origin, access) = (CommandDispatcher::origin(context), FileAccess::now(context));
        place.check_marks(context)?;
        let (_, wanted) = self.wanted_comparison(place.file().to_str(), context)?;
        for used in wanted.paths() {
            access.check(used, None)?;
        }
        if !wanted.has_both_versions() {
            return Err(NOT_COMMITTED.to_owned());
        }
        let operation = (!access.is_unrestricted()).then(|| AgentOperations::start(context));
        let reading = self.read_committed(wanted, access, context);
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let (compared, text) = reading.await;
                task_context.update(|app| {
                    let shown = text.and_then(|earlier_text| {
                        let committed = compared.clone();
                        let show = |origin_app: &mut App| place.show(committed.into_comparison(earlier_text), LAST_COMMIT, origin_app);
                        CommandDispatcher::run_for(app, origin, show)
                    });
                    if let Some(number) = operation {
                        AgentOperations::end(app, number, shown.as_ref().map(drop).map_err(Clone::clone));
                    }
                    match shown {
                        Ok(view) => {
                            // Promoted to a tab it is the same comparison, which then comes back as any other does.
                            remember_as(&view, compared.words(), app);
                            let followed = service.update(app, |git, update_context| git.follow_comparison(compared.opened_in(view), update_context));
                            if let Err(error) = followed {
                                tracing::debug!(%error, "Git ended before a comparison opened");
                            }
                        }
                        Err(message) => StatusMessage::set(app, message),
                    }
                });
            })
            .detach();
        Ok(operation)
    }
}
