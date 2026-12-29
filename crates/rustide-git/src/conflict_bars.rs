//! The [`ConflictBars`] type: the bar above a file with conflicts in the text editor, which leads to the merge editor (MERGEEDITOR-005).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{App, AppContext as _, Context, Entity, Subscription};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_editor_view::{TextBar, register_text_bar};
use rustide_platform::is_same_path;
use rustide_user_interface::{CommandDispatcher, FileAccess};

use crate::{
    ChangeKind, ChangeSection, ConflictKind, GitService, RepositorySnapshot, changes_rows::absolute_os_path, merge_commands::MERGE_FILE,
    repository_state::RepositoryState,
};

/// Closes the bar above a file.
const CLOSE_CONFLICT_BAR: CommandId = CommandId::new("git.close-conflict-bar");

/// The input of [`CLOSE_CONFLICT_BAR`].
const PATH: &[CommandParameter] =
    &[CommandParameter { name: "path", description: "The absolute path of the file in conflict.", kind: ParameterKind::Path, is_required: true }];

/// Which files have the bar. The editors ask in each frame, so the paths are worked out only when the repository was read.
struct ConflictBars {
    /// What was known of the repository then.
    known_state: Option<Arc<RepositoryState>>,
    /// The files in conflict that both sides changed or added.
    files: Vec<PathBuf>,
    /// Those whose bar was closed.
    closed: Vec<PathBuf>,
    /// Tells when more is known of the repository.
    _repository: Subscription,
}

impl ConflictBars {
    /// Creates the bars for the repository of `service`.
    fn new(service: &Entity<GitService>, context: &mut Context<'_, Self>) -> Self {
        let following = context.observe(service, |bars, git, observing| {
            let state = Arc::clone(&git.read(observing).state);
            bars.follow(state, observing);
        });
        let mut bars = Self { known_state: None, files: Vec::new(), closed: Vec::new(), _repository: following };
        bars.follow(Arc::clone(&service.read(context).state), context);
        bars
    }

    /// Takes over which files are in conflict in `state`. A bar that was closed comes back only with another conflict of the file.
    fn follow(&mut self, state: Arc<RepositoryState>, context: &mut Context<'_, Self>) {
        if self.known_state.as_ref().is_some_and(|known| Arc::ptr_eq(known, &state)) {
            return;
        }
        let files = state.snapshot().map(files_to_merge).unwrap_or_default();
        self.known_state = Some(state);
        if self.files != files {
            self.closed.retain(|closed| files.contains(closed));
            self.files = files;
            context.notify();
        }
    }

    /// Returns the file at `path` when it has the bar.
    fn file(&self, path: &Path) -> Option<&PathBuf> {
        self.files.iter().find(|file| is_same_path(file, path)).filter(|file| !self.closed.contains(file))
    }

    /// Closes the bar above the file at `path`.
    ///
    /// # Errors
    ///
    /// Returns that the file has none.
    fn close(&mut self, path: &Path, context: &mut Context<'_, Self>) -> Result<(), String> {
        let file = self.file(path).cloned().ok_or_else(|| "There is no bar about conflicts above this file.".to_owned())?;
        self.closed.push(file);
        context.notify();
        Ok(())
    }
}

/// Returns the files of `snapshot` that the merge editor opens (MERGEEDITOR-004).
fn files_to_merge(snapshot: &RepositorySnapshot) -> Vec<PathBuf> {
    let can_be_merged = |kind: &ChangeKind| matches!(kind, ChangeKind::InConflict(ConflictKind::BothModified | ConflictKind::BothAdded));
    let in_conflict = snapshot.files.iter().filter(|file| file.section == ChangeSection::Unmerged && can_be_merged(&file.kind));
    in_conflict.filter_map(|file| absolute_os_path(&snapshot.top_folder, &file.path)).collect()
}

/// Shows the bar above the files in conflict of the repository of `service`, with the command that closes it.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the command is already registered.
pub(crate) fn register_conflict_bars(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    let bars = app.new(|context| ConflictBars::new(service, context));
    let closed = bars.clone();
    let close = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let path = PathBuf::from(arguments.get("path").ok_or_else(|| "The path is missing.".to_owned())?);
        FileAccess::now(run_app).check(&path, None)?;
        closed.update(run_app, |known, context| known.close(&path, context))?;
        run_app.refresh_windows();
        Ok(())
    });
    let command = Command::new(CLOSE_CONFLICT_BAR, "Close Conflict Bar").with_parameters(PATH).with_agent_access(AgentAccess::Harmless);
    CommandDispatcher::register(app, command, Some(close))?;
    let source = move |path: &Path, asking: &App| {
        let file = bars.read(asking).file(path)?;
        let arguments = CommandArguments::default().with("path", file.to_string_lossy());
        Some(TextBar {
            name: "conflicts",
            sentence: "This file has conflicts between the current and the incoming version.".into(),
            link: "Open Merge Editor".into(),
            link_command: (MERGE_FILE, arguments.clone()),
            close_command: (CLOSE_CONFLICT_BAR, arguments),
        })
    };
    register_text_bar(app, Rc::new(source));
    Ok(())
}
