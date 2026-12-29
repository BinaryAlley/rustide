//! The preview of a rename (specs/editor/rename.md, RENAME-020 and RENAME-038): the dialog Preview Changes with a check box in every row, and the rename of
//! what is ticked in it.

use std::{
    iter,
    path::Path,
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
};

use gpui::{App, AppContext as _, AsyncApp, Context, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId};
use rustide_language::{ChangedFile, RenamedSymbol};
use rustide_platform::{PathDestination, is_same_path};
use rustide_user_interface::{AgentConnections, CommandDispatcher, SystemEncoding, TextByReader};

use crate::{
    AGENT_OPERATION_NOTE, EditorView,
    change_preview::{EditedFile, PreviewedFile},
    change_preview_rows::{ChangePreviewRows, TickedPlaces},
    previewed_changes::{PreviewedChanges, ShownChanges},
    quick_action_change_preview::{StopOnDrop, kept_from_agents},
    quick_actions::WaitingCommand,
    rename_application::{AnsweredChanges, WantedRename, apply_changes, check_folders, not_worked_out},
    rename_box::BEING_MADE,
    rename_box_commands::{OPEN_RENAME_KEY_CONTEXT, editor_with_box},
    rename_type_file::{TypeFileCheck, TypeFileWish, question_for},
};

/// Shift+Enter in the box of a rename.
pub(crate) const PREVIEW_RENAME: CommandId = CommandId::new("edit.preview-rename");

/// The title of the dialog.
const TITLE: &str = "Preview Changes - Rename";

/// What the dialog says about a name that is taken (RENAME-016).
const NAME_IS_TAKEN: &str = "The name is already used here. Apply renames anyway.";

/// What is said when the open rename is not the one any more that the dialog shows.
const ANOTHER_RENAME: &str = "Nothing was renamed: the preview was for a rename that is not open like this any more.";

/// What an agent reads in place of a reason that could tell it something of a file that it may not use.
const FILE_CLOSED_TO_YOU: &str = "The rename changes a file that you may not use.";

/// What a rename is worked out for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RenamePurpose {
    /// The files are changed.
    Apply,
    /// The dialog shows what would be changed.
    Preview,
}

/// A rename that the dialog shows.
#[derive(Debug)]
struct PreviewedRename {
    /// The rename.
    wanted: WantedRename,
    /// What is renamed.
    symbol: RenamedSymbol,
    /// All of its changes.
    answer: AnsweredChanges,
    /// For each file in the dialog, which of the changed files it is and how many of its edits belong to each of its places, in order.
    edit_counts: Vec<(usize, Vec<usize>)>,
}

impl PreviewedRename {
    /// Returns the rename of what `ticked` says, for the files and the places in the order of the dialog. The type's file, which is the one at `own_path`,
    /// keeps its name when nothing in it is ticked. This copies the changes, so it belongs on a background thread.
    fn into_ticked(self, ticked: &TickedPlaces, own_path: &Path) -> Self {
        let Self { mut wanted, symbol, answer, edit_counts } = self;
        let files: Vec<ChangedFile> = edit_counts
            .iter()
            .zip(ticked)
            .filter_map(|((index, counts), ticks)| {
                let file = answer.files.get(*index)?;
                let are_ticked = counts.iter().zip(ticks).flat_map(|(count, is_ticked)| iter::repeat_n(*is_ticked, *count));
                let edits: Vec<_> = file.edits.iter().zip(are_ticked).filter(|(_, is_ticked)| *is_ticked).map(|(edit, _)| edit.clone()).collect();
                (!edits.is_empty()).then(|| ChangedFile { path: file.path.clone(), text: file.text.clone(), edits })
            })
            .collect();
        if !files.iter().any(|file| is_same_path(&file.path, own_path)) {
            wanted.type_file = TypeFileWish::Leave;
        }
        Self { wanted, symbol, answer: AnsweredChanges { files, ..answer }, edit_counts }
    }
}

/// Registers [`PREVIEW_RENAME`]. It only shows something, and the dialog keeps its limits for whoever reads it, so agents need no permission.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_preview_rename(app: &mut App) -> Result<(), CommandError> {
    let preview = Command::new(PREVIEW_RENAME, "Preview Rename")
        .with_shortcut("Shift+Enter")
        .with_shortcut_context(OPEN_RENAME_KEY_CONTEXT)
        .with_result_note(AGENT_OPERATION_NOTE)
        .with_agent_access(AgentAccess::Harmless);
    let run = |_: &CommandArguments, run_app: &mut App| {
        let editor = editor_with_box(run_app)?;
        PreviewedChanges::check_can_open(run_app)?;
        editor.update(run_app, |view, context| view.confirm_open_rename(RenamePurpose::Preview, context))
    };
    CommandDispatcher::register_maybe_starting(app, preview, Rc::new(run))
}

impl EditorView {
    /// Makes the rename `previewed` as far as it is ticked, on behalf of whoever wants that now. Returns the number of the operation that an agent reads the
    /// end of, if any.
    ///
    /// # Errors
    ///
    /// Returns why nothing is renamed: the document is closed to the agent that wants it, or the open rename is another one or is being made.
    fn apply_previewed_rename(&mut self, previewed: PreviewedRename, ticked: TickedPlaces, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_access(context)?;
        self.check_previewed(&previewed.wanted)?;
        if self.is_rename_being_made() {
            return Err(BEING_MADE.to_owned());
        }
        self.give_up_rename_preview("The rename was confirmed.", context);
        let Some(open) = self.rename_box.as_ref() else { return Err(ANOTHER_RENAME.to_owned()) };
        let previewed = PreviewedRename { wanted: open.wanted(CommandDispatcher::origin(context)), ..previewed };
        // The dialog has closed, so the status bar says it when this fails, whoever wanted it.
        let mut command = WaitingCommand::start(context);
        command.mark_seen();
        let operation = command.operation();
        let own_path = self.file_path().to_path_buf();
        let work = async move |view: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let choosing = task_context.background_spawn(async move { previewed.into_ticked(&ticked, &own_path) });
            let PreviewedRename { wanted, symbol, answer, .. } = choosing.await;
            apply_changes(&view, &wanted, &symbol, answer, task_context).await
        };
        self.run_rename(command, RenamePurpose::Apply, work, context);
        context.notify();
        Ok(operation)
    }

    /// Checks that the open rename is still `wanted`, whoever that was for.
    ///
    /// # Errors
    ///
    /// Returns that it is not.
    fn check_previewed(&self, wanted: &WantedRename) -> Result<(), String> {
        let version = self.model().map(|model| model.snapshot().version());
        let is_same = self.rename_box.as_ref().is_some_and(|open| {
            let now = open.wanted(wanted.origin);
            (now.snapshot.version(), now.target, &now.new_name, now.type_file) == (wanted.snapshot.version(), wanted.target, &wanted.new_name, wanted.type_file)
                && version == Some(wanted.snapshot.version())
        });
        if is_same { Ok(()) } else { Err(ANOTHER_RENAME.to_owned()) }
    }
}

/// Opens the dialog with the changes of `answer`, which rename `symbol` as `wanted` says. An agent that may not use one of the files, or the path that one
/// gets, is refused before any of them is read (RENAME-034).
///
/// # Errors
///
/// Returns why no dialog opens.
pub(crate) async fn open_rename_preview(
    view: &WeakEntity<EditorView>,
    wanted: WantedRename,
    symbol: RenamedSymbol,
    answer: Arc<AnsweredChanges>,
    context: &mut AsyncApp,
) -> Result<(), TextByReader> {
    let question = question_for(view, &symbol, (&wanted.new_name, wanted.type_file), context).await?;
    check_folders(&answer.files, question.as_ref().map(TypeFileCheck::new_path), wanted.origin, context).await?;
    let new_path = match question {
        Some(check) => check.settle(wanted.type_file, context).await?.map(|rename| rename.new_path().to_path_buf()),
        None => None,
    };
    let own_path = view.read_with(context, |this, _| this.file_path().to_path_buf()).map_err(|_| not_worked_out())?;
    let own = own_path.clone();
    // The dialog has the file with the box first.
    let sorting = async move {
        let mut sorted = Arc::unwrap_or_clone(answer);
        sorted.files.sort_by_key(|file| !is_same_path(&file.path, &own));
        sorted
    };
    let sorted_answer = context.background_spawn(sorting).await;
    let edited = edited_files(view, &sorted_answer.files, context).await?;
    let mut edit_counts = Vec::with_capacity(edited.len());
    let mut files = Vec::with_capacity(edited.len());
    for EditedFile { index, previewed, edit_counts: counts } in edited {
        edit_counts.push((index, counts));
        files.push(previewed);
    }
    if let Some(path) = new_path
        && let Some(own_index) = files.iter().position(|file| is_same_path(file.path(), &own_path))
    {
        let followed = path.clone();
        let destination = context.background_spawn(async move { PathDestination::of(&followed) }).await;
        let own_file = files.remove(own_index);
        files.insert(own_index, own_file.renamed_to(path, destination));
    }
    show_previewed(view, PreviewedRename { wanted, symbol, answer: sorted_answer, edit_counts }, files, context)
}

/// Returns `files` after their changes, with the places of each.
///
/// # Errors
///
/// Returns why they cannot be shown.
async fn edited_files(view: &WeakEntity<EditorView>, files: &[ChangedFile], context: &mut AsyncApp) -> Result<Vec<EditedFile>, TextByReader> {
    let prepared = view.update(context, |this, app| (this.files_to_preview(files, app), SystemEncoding::detection(app)));
    let (to_preview, detection) = prepared.map_err(|_| not_worked_out())?;
    let is_stopped = Arc::new(AtomicBool::new(false));
    // The task that waits here is dropped when the user gives this up.
    let _stop = StopOnDrop(Arc::clone(&is_stopped));
    let working = context.background_spawn(async move { PreviewedFile::try_new_by_line(to_preview, detection, &is_stopped) });
    match working.await {
        Ok(Some(edited)) if !edited.is_empty() => Ok(edited),
        Ok(_) => Err(not_worked_out()),
        Err(reason) => {
            let paths = files.iter().map(|file| file.path.clone()).collect();
            Err(kept_from_agents(format!("The rename cannot be shown: {reason}."), paths, FILE_CLOSED_TO_YOU, context).await)
        }
    }
}

/// Opens the dialog with `files`, which `previewed` changes, if that is still the open rename.
///
/// # Errors
///
/// Returns why no dialog opens.
fn show_previewed(view: &WeakEntity<EditorView>, previewed: PreviewedRename, files: Vec<PreviewedFile>, context: &mut AsyncApp) -> Result<(), TextByReader> {
    view.read_with(context, |this, _| this.check_previewed(&previewed.wanted)).map_err(|_| not_worked_out())?.map_err(TextByReader::new)?;
    let origin = previewed.wanted.origin;
    let old_name = previewed.symbol.name.trim_start_matches('@').to_owned();
    let changes = ShownChanges {
        title: TITLE,
        heading: format!("Rename '{old_name}' to '{}':", previewed.wanted.new_name).into(),
        warning: (!previewed.answer.conflicts.is_empty()).then_some(NAME_IS_TAKEN),
        rows: ChangePreviewRows::with_check_boxes(files, old_name, "rename"),
    };
    let applying = view.clone();
    let make = Box::new(move |ticked: TickedPlaces, app: &mut App| {
        let applied = applying.update(app, |this, view_context| this.apply_previewed_rename(previewed, ticked, view_context));
        applied.map_err(|_| ANOTHER_RENAME.to_owned())?
    });
    context.update(|app| {
        // Also when MCP was switched off meanwhile, which ends every connection.
        if AgentConnections::has_ended(app, origin) {
            return Err(TextByReader::new("The preview was given up."));
        }
        let opened = CommandDispatcher::run_for(app, origin, |origin_app| PreviewedChanges::open(changes, make, origin_app));
        opened.map_err(TextByReader::new)
    })
}

#[cfg(test)]
#[path = "../tests/unit/rename_change_preview.rs"]
mod tests;
