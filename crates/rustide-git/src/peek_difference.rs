//! Peek Difference: Git reads a file's version in the last commit, and the editor shows the comparison with it below a changed line (GITLINK-033, COMPARE-087).

use std::{path::Path, rc::Rc};

use gpui::{App, AsyncApp, Context, Entity, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError};
use rustide_editor_view::{DifferencePlace, PEEK_DIFFERENCE, PEEK_DIFFERENCE_ARGUMENTS};
use rustide_user_interface::{CommandDispatcher, FileAccess, StatusMessage};

use crate::{GitService, compare_commands::LAST_COMMIT};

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
        .with_agent_access(AgentAccess::Harmless);
    let run = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let known = peeked.upgrade().ok_or_else(|| "The Git feature has ended.".to_owned())?;
        known.update(run_app, |git, context| git.peek_difference(arguments.get("path"), arguments.get("line"), context))
    });
    CommandDispatcher::register(app, command, Some(run))
}

impl GitService {
    /// Shows the comparison with the last commit below `line` of the open document at `path`, or below the caret of the active one, once the version is read.
    /// What goes wrong then is said in the status bar. For an agent it is a comparison as every other (COMPARE-105): the names of the file and of its path in
    /// the commit decide here, and where they lead is looked up before Git reads anything.
    ///
    /// # Errors
    ///
    /// Returns why nothing is shown: an agent may not use the file, there is no such document or line, its marks are not those of the last commit, or there is
    /// nothing to compare.
    fn peek_difference(&self, path: Option<&str>, line: Option<&str>, context: &Context<'_, Self>) -> Result<(), String> {
        let (origin, access) = (CommandDispatcher::origin(context), FileAccess::now(context));
        if let Some(named) = path.map(Path::new).filter(|named| named.is_absolute()) {
            // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
            access.check(named, None)?;
        }
        let place = DifferencePlace::find(path, line, context)?;
        access.check(place.file(), None)?;
        place.check_marks(context)?;
        let (_, wanted) = self.wanted_comparison(place.file().to_str(), context)?;
        for used in wanted.paths() {
            access.check(used, None)?;
        }
        if !wanted.has_both_versions() {
            return Err(NOT_COMMITTED.to_owned());
        }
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
                    match shown {
                        Ok(view) => {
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
        Ok(())
    }
}
