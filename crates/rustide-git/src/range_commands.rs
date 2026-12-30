//! Staging and reverting what has changed in the selected lines of the document (GITLINK-046). The lines are compared with the last commit in the background,
//! in the same way in an editor and in a comparison. Reverting asks as undoing a difference does.

use std::{ops::Range, rc::Rc, sync::atomic::AtomicBool};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, PermissionNeed};
use rustide_editor_view::{
    AGENT_OPERATION_NOTE, AgentOperations, ChosenDifference, EarlierText, ReadyText, TextInUse, WeakTextInUse, active_comparison, name_of_line_range,
};
use rustide_text::{ChosenLines, ComparedSide, LineIndex, TextComparison, TextDifference, TextSnapshot, WhiteSpaceAtEnds};
use rustide_user_interface::{AgentPermissions, CommandDispatcher, DISCARD_UNSAVED_WORK, FileAccess, StatusMessage};

use crate::{
    GitService, IndexPart, RepositoryPath, changes_questions::UndoneLines, compare_commands::WantedComparison, git_service::set_check,
    operation_command::OperationCommand, undoable_change::UndoableChange,
};

/// Stages what has changed in the selected lines.
pub(crate) const STAGE_SELECTED_RANGE: CommandId = CommandId::new("git.stage-selected-range");

/// Puts the lines of the last commit back in the place of the selected ones.
pub(crate) const REVERT_SELECTED_RANGE: CommandId = CommandId::new("git.revert-selected-range");

/// What reverting is called in the menu and in the history of the document.
const REVERT_NAME: &str = "Revert Selected Range";

/// Why there is nothing to do where no text of an open document has the keyboard.
pub(crate) const NO_DOCUMENT: &str = "No open document has the keyboard.";

/// Why a file that is new has no lines in the last commit.
pub(crate) const NOT_COMMITTED: &str = "The last commit does not have this file.";

/// Why there is nothing to stage or to revert.
const NOTHING_CHANGED: &str = "Nothing has changed in these lines since the last commit.";

/// What a message says was not done when lines are not reverted.
const REVERTED: &str = "reverted";

/// Lines of the document that has the keyboard, compared with the last commit. They do not keep the document open.
pub(crate) struct ComparedRange {
    /// The text of the document.
    pub(crate) text: WeakTextInUse,
    /// The lines of it.
    pub(crate) lines: Range<LineIndex>,
    /// The path of the file in the repository.
    path: RepositoryPath,
    /// The file and the commit.
    pub(crate) wanted: WantedComparison,
    /// The text of the last commit, with how it was written.
    committed: ReadyText,
    /// That text at the left and the document, as it was when the command ran, at the right.
    pub(crate) comparison: TextComparison,
}

impl ComparedRange {
    /// Returns the document when it is still open and has the text that was compared.
    ///
    /// # Errors
    ///
    /// Returns what of both is not so, and that nothing was `done`.
    fn check_unchanged(&self, done: &str, app: &App) -> Result<TextInUse, String> {
        let text = self.text.upgrade().ok_or_else(|| format!("The document was closed meanwhile. Nothing was {done}."))?;
        let compared = self.comparison.text(ComparedSide::Right).version();
        let is_unchanged = text.snapshot(app).is_some_and(|now| now.version() == compared);
        if is_unchanged { Ok(text) } else { Err(format!("The text has changed since then. Nothing was {done}.")) }
    }

    /// Returns what the question before reverting says of the lines: those of one difference as undoing it does, and otherwise the selected ones.
    pub(crate) fn undone_lines(&self) -> UndoneLines {
        match <[(usize, TextDifference); 1]>::try_from(self.parts()) {
            Ok([(index, part)]) => UndoneLines::of(&ChosenDifference { comparison: self.comparison.clone(), index, part }),
            Err(_) => UndoneLines::OfSeveral(name_of_line_range(&self.lines)),
        }
    }

    /// Returns the differences that have some of the lines, with their numbers, each cut down to these lines.
    fn parts(&self) -> Vec<(usize, TextDifference)> {
        parts_in(&self.comparison, &with_end_of_text(self.comparison.text(ComparedSide::Right), &self.lines))
    }
}

/// Returns `lines` of `text` with the empty line below them when that is the last one. Nobody can select it, and it is only there because the line above it has
/// a line end, which belongs to that line.
fn with_end_of_text(text: &TextSnapshot, lines: &Range<LineIndex>) -> Range<LineIndex> {
    let last = text.last_line();
    let is_right_above = lines.end == last && text.line_start(last) == Some(text.length());
    if is_right_above { lines.start..LineIndex::new(last.get().saturating_add(1)) } else { lines.clone() }
}

/// Returns the differences of `comparison` that have some of `lines` of the right text, with their numbers, each cut down to these lines. Lines that are only
/// at the left belong to the lines right above and below their place.
fn parts_in(comparison: &TextComparison, lines: &Range<LineIndex>) -> Vec<(usize, TextDifference)> {
    let part_of = |index: usize| {
        let right = comparison.difference(index)?.right_lines;
        let chosen = if right.is_empty() {
            (lines.start <= right.start && right.start <= lines.end).then_some(ChosenLines::All)?
        } else {
            let common = lines.start.max(right.start)..lines.end.min(right.end);
            if common.start >= common.end {
                return None;
            }
            if common == right { ChosenLines::All } else { ChosenLines::Added(common) }
        };
        Some((index, comparison.part_of_difference(index, &chosen)?))
    };
    (0..comparison.difference_count()).filter_map(part_of).collect()
}

/// Returns the text that was read from the last commit.
///
/// # Errors
///
/// Returns why there is none to compare lines with.
fn committed_text(earlier: EarlierText) -> Result<ReadyText, String> {
    match earlier {
        EarlierText::File(text) => Ok(text),
        EarlierText::Missing => Err(NOT_COMMITTED.to_owned()),
        EarlierText::NotShown(_) => Err("The version of the last commit is no text that can be compared.".to_owned()),
        EarlierText::Unreadable { reason, .. } => Err(reason.to_string()),
    }
}

/// Registers the two commands, which act with `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_range_commands(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    let stage = Command::new(STAGE_SELECTED_RANGE, "Stage Selected Range")
        .with_icon("stage")
        .with_agent_access(AgentAccess::Harmless)
        .with_result_note(AGENT_OPERATION_NOTE);
    let staging = service.downgrade();
    let run_stage = move |_: &CommandArguments, run_app: &mut App| {
        let running = staging.upgrade().ok_or("The Git service has ended.")?;
        running.update(run_app, |git, context| {
            let range = git.check_changed_range(context)?;
            git.compare_range(range, |staging_git, compared, act_context| staging_git.stage_range(&compared, act_context), context)
        })
    };
    CommandDispatcher::register_maybe_starting(app, stage, Rc::new(run_stage))?;
    set_check(app, STAGE_SELECTED_RANGE, service, |git, check_app| {
        git.check_changed_range(check_app)?;
        git.check_command(OperationCommand::StageDifference, check_app)
    });
    let revert = Command::new(REVERT_SELECTED_RANGE, REVERT_NAME)
        .with_icon("undo")
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]))
        .with_result_note(AGENT_OPERATION_NOTE);
    let reverting = service.downgrade();
    let run_revert = move |_: &CommandArguments, run_app: &mut App| {
        let running = reverting.upgrade().ok_or("The Git service has ended.")?;
        running.update(run_app, |git, context| {
            let range = git.check_changed_range(context)?;
            git.compare_range(range, GitService::ask_to_revert, context)
        })
    };
    CommandDispatcher::register_maybe_starting(app, revert, Rc::new(run_revert))?;
    set_check(app, REVERT_SELECTED_RANGE, service, |git, check_app| git.check_changed_range(check_app).map(drop));
    Ok(())
}

impl GitService {
    /// Returns the document that has the keyboard, with the path of its file.
    ///
    /// # Errors
    ///
    /// Returns why there is none that a command can act on: the file is closed to whoever asks, which is said before anything else (MCPOPTIONS-059), or the
    /// text is a version of a file.
    pub(crate) fn document_in_use(app: &App) -> Result<(TextInUse, String), String> {
        if let Ok(comparison) = active_comparison(app) {
            comparison.read(app).check_open_to_asker(app)?;
        }
        let text = TextInUse::find(app).ok_or_else(|| NO_DOCUMENT.to_owned())?;
        text.check_open_to_asker(app)?;
        if !text.is_document(app) {
            return Err(NO_DOCUMENT.to_owned());
        }
        let path = text.file(app).to_str().ok_or_else(|| "The name of the file is no text.".to_owned())?.to_owned();
        Ok((text, path))
    }

    /// Checks that the commit with which `range` was compared is still the last one.
    ///
    /// # Errors
    ///
    /// Returns that another one is checked out, or another repository shown, and that nothing was `done`.
    pub(crate) fn check_same_commit(&self, range: &ComparedRange, done: &str) -> Result<(), String> {
        let snapshot = self.state().usable_snapshot()?;
        if snapshot.top_folder != range.wanted.top_folder {
            return Err(format!("Another repository is shown since then. Nothing was {done}."));
        }
        if snapshot.commit.as_ref() == Some(&range.wanted.commit) {
            Ok(())
        } else {
            Err(format!("Another commit is checked out since then. Nothing was {done}."))
        }
    }

    /// Returns the document that has the keyboard and the selected lines of it, or that of the caret, when something has changed there since the last commit.
    ///
    /// # Errors
    ///
    /// Returns why nothing can be staged or reverted there.
    fn check_changed_range(&self, app: &App) -> Result<(TextInUse, Range<LineIndex>), String> {
        let (text, path) = Self::document_in_use(app)?;
        let lines = text.lines(app).ok_or_else(|| "There are several carets, so it is not known which lines are meant.".to_owned())?;
        // A comparison knows its differences also where the document has no marks.
        let is_compared = text.comparison().is_some_and(|view| self.compares_with_file(&view.downgrade()));
        let has_change = text.has_change_since_commit(&lines, app) || (is_compared && text.has_difference_in(&lines, app));
        if !has_change {
            return Err(NOTHING_CHANGED.to_owned());
        }
        let (_, wanted) = self.wanted_comparison(Some(&path), app)?;
        if wanted.has_both_versions() { Ok((text, lines)) } else { Err(NOT_COMMITTED.to_owned()) }
    }

    /// Compares the document `text` with the last commit in the background, and lets `act` go on with `lines` of it then, for whoever runs the command now.
    /// What goes wrong by then is said in the status bar. Returns the number of the operation when an agent wants it.
    ///
    /// # Errors
    ///
    /// Returns why nothing is read: an agent may not use one of the files by its name, or there is nothing to compare.
    pub(crate) fn compare_range(
        &self,
        (text, lines): (TextInUse, Range<LineIndex>),
        act: impl FnOnce(&mut Self, ComparedRange, &mut Context<'_, Self>) -> Result<(), String> + 'static,
        context: &mut Context<'_, Self>,
    ) -> Result<Option<u64>, String> {
        let (origin, access) = (CommandDispatcher::origin(context), FileAccess::now(context));
        let file = text.file(context);
        let (path, wanted) = self.wanted_comparison(Some(&file.to_string_lossy()), context)?;
        for used in wanted.paths() {
            access.check(used, None)?;
        }
        if !wanted.has_both_versions() {
            return Err(NOT_COMMITTED.to_owned());
        }
        let now = text.snapshot(context).ok_or_else(|| "The text is not loaded yet.".to_owned())?;
        // What waits here must not keep a document open that is closed meanwhile.
        let text = text.downgrade();
        let operation = (!access.is_unrestricted()).then(|| AgentOperations::start(context));
        let reading = self.read_committed(wanted, access, context);
        let comparing = context.background_spawn(async move {
            let (read, earlier) = reading.await;
            let compared = earlier.and_then(committed_text).and_then(|committed| {
                let found = TextComparison::try_new(committed.snapshot(), &now, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false));
                found.map(|comparison| (committed, comparison)).ok_or_else(|| "The versions could not be compared.".to_owned())
            });
            (read, compared)
        });
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let (read, compared) = comparing.await;
                task_context.update(|app| {
                    let done = compared.and_then(|(committed, comparison)| {
                        let range = ComparedRange { text, lines, path, wanted: read, committed, comparison };
                        let go_on = |origin_app: &mut App| service.update(origin_app, |git, update_context| act(git, range, update_context));
                        CommandDispatcher::run_for(app, origin, go_on).unwrap_or_else(|error| Err(error.to_string()))
                    });
                    if let Some(number) = operation {
                        AgentOperations::end(app, number, done.clone());
                    }
                    if let Err(message) = done {
                        StatusMessage::set(app, message);
                    }
                });
            })
            .detach();
        Ok(operation)
    }

    /// Stages what has changed in the lines of `range`, all of it or nothing (GITLINK-046).
    ///
    /// # Errors
    ///
    /// Returns why nothing is staged.
    fn stage_range(&mut self, range: &ComparedRange, context: &mut Context<'_, Self>) -> Result<(), String> {
        range.check_unchanged("staged", context)?;
        self.check_same_commit(range, "staged")?;
        let part_of = |(index, part): (usize, TextDifference)| {
            let paths = (range.path.clone(), range.wanted.committed_place.clone());
            IndexPart::new(paths, &range.comparison, (index, &part), ComparedSide::Left, range.wanted.detection)
        };
        let part = IndexPart::joined(range.parts().into_iter().filter_map(part_of)).ok_or_else(|| NOTHING_CHANGED.to_owned())?;
        self.stage_lines(part, context)
    }

    /// Asks whether the lines of the last commit come back in the place of those of `range`, with the question before undoing a difference (GITLINK-046,
    /// COMPARE-108).
    ///
    /// # Errors
    ///
    /// Returns why nobody was asked.
    fn ask_to_revert(&mut self, range: ComparedRange, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_still_revertible(&range, context)?;
        self.ask_to_undo(UndoableChange::SelectedLines(Rc::new(range)), context)
    }

    /// Puts the lines of the last commit back in the place of those of `range`, as one step of the document (GITLINK-046).
    ///
    /// # Errors
    ///
    /// Returns why nothing changed.
    pub(crate) fn revert_range(&self, range: &ComparedRange, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (text, parts) = self.check_still_revertible(range, context)?;
        text.take_left_lines(&range.comparison, &parts, &range.committed, REVERT_NAME, context)
    }

    /// Returns the document of `range` when nothing has changed since its lines were compared.
    ///
    /// # Errors
    ///
    /// Returns what has: the document was closed or edited, or another commit is checked out.
    pub(crate) fn check_unchanged_range(&self, range: &ComparedRange, app: &App) -> Result<TextInUse, String> {
        let text = range.check_unchanged(REVERTED, app)?;
        self.check_same_commit(range, REVERTED)?;
        Ok(text)
    }

    /// Returns the document of `range` and what is reverted in it. Everything may be different from when somebody ran the command, the permission of an agent
    /// too (MCPOPTIONS-041).
    fn check_still_revertible(&self, range: &ComparedRange, app: &App) -> Result<(TextInUse, Vec<TextDifference>), String> {
        AgentPermissions::check_going_on(app, &[&DISCARD_UNSAVED_WORK])?;
        if let Some(shown) = range.text.upgrade() {
            shown.check_open_to_asker(app)?;
        }
        let text = self.check_unchanged_range(range, app)?;
        let parts: Vec<_> = range.parts().into_iter().map(|(_, part)| part).collect();
        if parts.is_empty() { Err(NOTHING_CHANGED.to_owned()) } else { Ok((text, parts)) }
    }
}

#[cfg(test)]
#[path = "../tests/unit/range_commands.rs"]
mod tests;
