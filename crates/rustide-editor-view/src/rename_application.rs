//! Making a rename once the new name is known (specs/editor/rename.md): asking for the name and the changes, looking at the limits of agents and at conflicts,
//! and changing the files.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui::{App, AppContext as _, AsyncApp, Context, WeakEntity};
use rustide_commands::CommandOrigin;
use rustide_editor::{EditorModel, Selection};
use rustide_language::{
    ChangedFile, ChangedPlace, ChangedText, LanguageServiceError, RenameChanges, RenameConflict, RenameObstacle, RenamePlaces, RenameTarget, RenamedSymbol,
};
use rustide_platform::PathDestination;
use rustide_text::{TextSnapshot, TextVersion};
use rustide_user_interface::{
    AgentConnections, AgentPermissions, CHANGE_CLOSED_FILES, CommandDispatcher, FileAccess, FileChangesError, FileRename, GlobalActions, RENAME_AND_MOVE_FILES,
    TextByReader,
};
use rustide_workspace::TextFile;

use crate::{
    EditorView,
    editor_commands::document_editor,
    quick_action_application::file_edits,
    quick_action_failures::{change_failure, service_failure},
    rename::{NOT_A_VALID_NAME, check_solution},
    rename_type_file::{TypeFileCheck, TypeFileWish, question_for},
};

/// The beginning of what is said about a rename that failed, before the reason.
pub(crate) const NOTHING_RENAMED: &str = "Nothing was renamed";

/// What is said when an answer cannot be used, or the language service could give none (RENAME-033). The log has the reason.
const NOT_WORKED_OUT: &str = "The rename could not be worked out.";

/// What is said when there are too many places (RENAME-027).
const TOO_MANY: &str = "Too many places to rename at once.";

/// What an agent is told besides the permission that it needs for the file of a type (RENAME-037).
const FILE_CAN_STAY: &str = "With renameFile false the file keeps its name.";

/// The most places of conflicts that are named (RENAME-034).
const MAXIMUM_NAMED_COUNT: usize = 10;

/// What a rename does when the new name is taken (RENAME-016, RENAME-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AtConflicts {
    /// It changes nothing and says where.
    Stop,
    /// It renames all the same, for a person who was told in the box.
    GoOn,
}

/// A rename that somebody wants.
#[derive(Debug, Clone)]
pub(crate) struct WantedRename {
    /// The text that it is for.
    pub(crate) snapshot: TextSnapshot,
    /// What is renamed.
    pub(crate) target: RenameTarget,
    /// The new name, without white space around it and without the sign before a keyword.
    pub(crate) new_name: String,
    /// Whether the file of a type gets the new name too.
    pub(crate) type_file: TypeFileWish,
    /// Who wants it, on whose behalf the files are changed whenever the changes are known (RENAME-034).
    pub(crate) origin: CommandOrigin,
    /// What happens when the new name is taken.
    pub(crate) at_conflicts: AtConflicts,
}

/// Renames what `wanted` says in the editor `view`: in every file of the solution, as one step (RENAME-019, RENAME-022). The old name changes nothing.
///
/// # Errors
///
/// Returns why nothing was renamed.
pub(crate) async fn rename_symbol(view: &WeakEntity<EditorView>, wanted: WantedRename, context: &mut AsyncApp) -> Result<(), TextByReader> {
    let symbol = ask_for_symbol(view, &wanted, context).await?;
    if symbol.name.trim_start_matches('@') == wanted.new_name {
        return Ok(());
    }
    let answer = request_changes(view, &wanted, context).await.and_then(usable_changes)?;
    apply_changes(view, &wanted, &symbol, answer, context).await
}

/// Makes the changes of `answer`, which rename `symbol` as `wanted` says.
///
/// The limits of an agent are looked at before the conflicts, so that a conflict tells it nothing about files that it may not use (RENAME-034), and its folders
/// before the disk is asked about the new name of the file (RENAME-037). No file is changed before everything has passed.
///
/// # Errors
///
/// Returns why nothing was renamed.
pub(crate) async fn apply_changes(
    view: &WeakEntity<EditorView>,
    wanted: &WantedRename,
    symbol: &RenamedSymbol,
    answer: AnsweredChanges,
    context: &mut AsyncApp,
) -> Result<(), TextByReader> {
    let question = question_for(view, symbol, (&wanted.new_name, wanted.type_file), context).await?;
    let access = check_folders(&answer.files, question.as_ref().map(TypeFileCheck::new_path), wanted.origin, context).await?;
    let file_rename = match question {
        Some(check) => check.settle(wanted.type_file, context).await?,
        None => None,
    };
    check_permissions(&answer.files, file_rename.is_some(), wanted.origin, context)?;
    if wanted.at_conflicts == AtConflicts::Stop && !answer.conflicts.is_empty() {
        return Err(conflict_failure(&wanted.new_name, answer, access, context).await);
    }
    if answer.files.is_empty() {
        return Err(not_worked_out());
    }
    change_files(view, wanted, symbol, (answer.files, file_rename), context).await
}

/// The changes of a rename, and what is in its way.
#[derive(Debug, Clone)]
pub(crate) struct AnsweredChanges {
    /// The changes by file.
    pub(crate) files: Vec<ChangedFile>,
    /// The places where the new name collides with another symbol.
    pub(crate) conflicts: Vec<RenameConflict>,
    /// Whether there are more of these.
    pub(crate) has_more_conflicts: bool,
}

/// Returns the symbol that `wanted` is about.
///
/// # Errors
///
/// Returns why there is none.
pub(crate) async fn ask_for_symbol(view: &WeakEntity<EditorView>, wanted: &WantedRename, context: &mut AsyncApp) -> Result<RenamedSymbol, TextByReader> {
    let request = view.update(context, |this, _| Some(this.language_document()?.find_rename_places(&wanted.snapshot, wanted.target)));
    let request = request.ok().flatten().ok_or_else(not_worked_out)?;
    let answer = request.await;
    check_text(view, wanted, context).await?;
    match answer.map_err(|error| request_failure(&error))? {
        RenamePlaces::Found(symbol) => Ok(symbol),
        RenamePlaces::NotRenamable(obstacle) => Err(TextByReader::new(obstacle_message(&obstacle))),
        RenamePlaces::TooMany => Err(TextByReader::new(TOO_MANY)),
    }
}

/// Returns what the language service answers about the changes that make `wanted`.
///
/// # Errors
///
/// Returns why there is no answer.
pub(crate) async fn request_changes(view: &WeakEntity<EditorView>, wanted: &WantedRename, context: &mut AsyncApp) -> Result<RenameChanges, TextByReader> {
    let request = view.update(context, |this, _| Some(this.language_document()?.rename(&wanted.snapshot, wanted.target, &wanted.new_name)));
    let request = request.ok().flatten().ok_or_else(not_worked_out)?;
    let answer = request.await;
    check_text(view, wanted, context).await?;
    answer.map_err(|error| request_failure(&error))
}

/// Returns the changes that `answer` has, at least one, or a conflict.
///
/// # Errors
///
/// Returns why there are none.
pub(crate) fn usable_changes(answer: RenameChanges) -> Result<AnsweredChanges, TextByReader> {
    match answer {
        RenameChanges::Renamed { files, conflicts, has_more_conflicts } if !files.is_empty() || !conflicts.is_empty() => {
            Ok(AnsweredChanges { files, conflicts, has_more_conflicts })
        }
        RenameChanges::Renamed { .. } => {
            tracing::warn!("the language service renames a symbol without a change");
            Err(not_worked_out())
        }
        RenameChanges::InvalidName => Err(TextByReader::new(NOT_A_VALID_NAME)),
        RenameChanges::NotRenamable(obstacle) => Err(TextByReader::new(obstacle_message(&obstacle))),
        RenameChanges::TooMany => Err(TextByReader::new(TOO_MANY)),
    }
}

/// Checks that the editor `view` still has the text that `wanted` is for, and the language services the whole solution.
///
/// # Errors
///
/// Returns that the file has changed (RENAME-032), or that the solution is being loaded (RENAME-004).
async fn check_text(view: &WeakEntity<EditorView>, wanted: &WantedRename, context: &mut AsyncApp) -> Result<(), TextByReader> {
    context.update(|app| check_solution(app)).map_err(TextByReader::new)?;
    let changed = view.update(context, |this, _| {
        let version = this.model().map(|model| model.snapshot().version());
        (version != Some(wanted.snapshot.version())).then(|| this.file_path().to_path_buf())
    });
    match changed.map_err(|_| not_worked_out())? {
        None => Ok(()),
        Some(path) => {
            let error = FileChangesError::File { path, reason: "has changed since it was searched".to_owned() };
            Err(change_failure(NOTHING_RENAMED, error, context).await)
        }
    }
}

/// Checks that `origin` may use all of `files` and `new_path`, which one of them gets, and returns what it may use, with where its folders lead now. A person
/// may use everything.
///
/// # Errors
///
/// Returns how many files an agent may not use, without a name (RENAME-034).
pub(crate) async fn check_folders(
    files: &[ChangedFile],
    new_path: Option<&Path>,
    origin: CommandOrigin,
    context: &mut AsyncApp,
) -> Result<FileAccess, TextByReader> {
    let access = context.update(|app| FileAccess::of(app, origin));
    if access.is_unrestricted() {
        return Ok(access);
    }
    let paths: Vec<PathBuf> = files.iter().map(|file| file.path.clone()).collect();
    let new_path = new_path.map(Path::to_path_buf);
    let (access, refused_count) = context
        .background_spawn(async move {
            let followed = access.with_followed_folders();
            let refused_count = paths.iter().filter(|path| followed.follow_in_folders(path).is_err()).count();
            // The file with the new path is one of the others, so it counts only when all of these may be used.
            let is_new_refused = new_path.is_some_and(|path| followed.follow_in_folders(&path).is_err());
            (followed, refused_count.max(usize::from(is_new_refused)))
        })
        .await;
    match refused_count {
        0 => Ok(access),
        1 => Err(TextByReader::new("Nothing was renamed: 1 file that would change is outside the folders AI agents may use, or closed to them.")),
        count => {
            let message = format!("Nothing was renamed: {count} files that would change are outside the folders AI agents may use, or closed to them.");
            Err(TextByReader::new(message))
        }
    }
}

/// Checks that `origin` has the permissions to change `files`, and to rename one of them if `is_file_renamed`. A person needs none.
///
/// # Errors
///
/// Returns which permissions an agent does not have, all of them at once (RENAME-034, MCPOPTIONS-043).
fn check_permissions(files: &[ChangedFile], is_file_renamed: bool, origin: CommandOrigin, context: &mut AsyncApp) -> Result<(), TextByReader> {
    context.update(|app| {
        CommandDispatcher::run_for(app, origin, |asked: &mut App| {
            let is_closed_changed = files.iter().any(|file| matches!(file.text, ChangedText::Closed(_)));
            let needs = [(is_closed_changed, &CHANGE_CLOSED_FILES), (is_file_renamed, &RENAME_AND_MOVE_FILES)];
            let needs: Vec<_> = needs.into_iter().filter(|(is_needed, _)| *is_needed).map(|(_, permission)| permission).collect();
            AgentPermissions::check_going_on(asked, &needs).map_err(|refusal| {
                let can_stay = is_file_renamed && AgentPermissions::check_going_on(asked, &[&RENAME_AND_MOVE_FILES]).is_err();
                TextByReader::new(if can_stay { format!("{refusal} {FILE_CAN_STAY}") } else { refusal })
            })
        })
    })
}

/// Changes `files`, which rename `symbol` as `wanted` says, and renames a file as `file_rename` says, as one step, and puts the caret behind the new name.
///
/// # Errors
///
/// Returns why nothing was changed.
async fn change_files(
    view: &WeakEntity<EditorView>,
    wanted: &WantedRename,
    symbol: &RenamedSymbol,
    (files, file_rename): (Vec<ChangedFile>, Option<FileRename>),
    context: &mut AsyncApp,
) -> Result<(), TextByReader> {
    let title = format!("Rename '{}' to '{}'", symbol.name.trim_start_matches('@'), wanted.new_name);
    let changing = view.update(context, |this, app| {
        if AgentConnections::has_ended(app, wanted.origin) {
            return Err(TextByReader::new("The rename was given up."));
        }
        if let Some(file) = files.iter().find(|file| is_never_sent(file, this, app)) {
            tracing::warn!(path = %file.path.display(), "the language service renames in a version of a text that it was not given");
            return Err(not_worked_out());
        }
        this.mark_rename_changing();
        let own_edits = files.iter().find(|file| file.path == this.file_path()).map_or_default(|file| file.edits.clone());
        let edits = files.into_iter().map(file_edits).collect();
        let change = |origin_app: &mut App| match file_rename {
            Some(rename) => GlobalActions::change_files_and_rename(origin_app, title.into(), edits, rename),
            None => GlobalActions::change_and_write_files(origin_app, title.into(), edits),
        };
        Ok((own_edits, CommandDispatcher::run_for(app, wanted.origin, change)))
    });
    let (own_edits, change) = changing.map_err(|_| not_worked_out())??;
    match change.await {
        Ok(()) => {
            let end = place_after(&own_edits, wanted.snapshot.utf16_of(symbol.range.end));
            if let Err(error) = view.update(context, |this, update_context| this.put_caret_behind_name(end, &wanted.new_name, update_context)) {
                tracing::debug!(%error, "an editor closed right after its rename");
            }
            Ok(())
        }
        // The log has the reason.
        Err(FileChangesError::Unusable(_)) => Err(not_worked_out()),
        Err(error) => Err(change_failure(NOTHING_RENAMED, error, context).await),
    }
}

/// Returns whether `file` is for a version of an open document that is newer than the document is, so that nobody can have sent it (RENAME-033). `view` is the
/// editor that is in use now.
fn is_never_sent(file: &ChangedFile, view: &EditorView, app: &App) -> bool {
    let ChangedText::Open(version) = file.text else { return false };
    let version_of = |editor: &EditorView| editor.model().map(|model| model.snapshot().version());
    let current: Option<TextVersion> = if file.path == view.file_path() {
        version_of(view)
    } else {
        document_editor(Some(&file.path.to_string_lossy()), app).ok().and_then(|editor| version_of(editor.read(app)))
    };
    current.is_some_and(|known| version > known)
}

/// Returns where the place `units` UTF-16 code units from the start of a text is after `edits`, which are in order. What an edit writes in place of the text
/// before it, or around it, is before it afterwards.
fn place_after(edits: &[ChangedPlace], units: usize) -> usize {
    let units_of = |place: rustide_language::Utf16Place| usize::try_from(place.get()).unwrap_or(usize::MAX);
    let mut moved = units;
    for edit in edits.iter().take_while(|edit| units_of(edit.range.start) <= units) {
        // Of a replaced text that goes on behind the place, only the part before the place was in front of it.
        let replaced = units_of(edit.range.end).min(units).saturating_sub(units_of(edit.range.start));
        moved = moved.saturating_sub(replaced).saturating_add(edit.text.encode_utf16().count());
    }
    moved
}

/// Returns what is said when an answer cannot be used.
pub(crate) fn not_worked_out() -> TextByReader {
    TextByReader::new(NOT_WORKED_OUT)
}

/// Returns what is said about a request that failed with `error` (RENAME-033).
fn request_failure(error: &LanguageServiceError) -> TextByReader {
    match error {
        LanguageServiceError::Failed { message } => {
            tracing::warn!(%message, "the language service could not work out a rename");
            not_worked_out()
        }
        LanguageServiceError::Outdated | LanguageServiceError::Unavailable { .. } => service_failure(NOTHING_RENAMED, error),
    }
}

/// Returns what is said when `obstacle` keeps the place from being renamed (RENAME-003).
fn obstacle_message(obstacle: &RenameObstacle) -> String {
    match obstacle {
        RenameObstacle::NoName => "There is no name to rename here.".to_owned(),
        RenameObstacle::Library(name) => format!("'{name}' comes from a library and cannot be renamed."),
    }
}

/// A place where the new name collides with another symbol, as it is told.
struct NamedConflict {
    /// The file.
    path: PathBuf,
    /// Where the path leads, for an agent that reads this.
    destination: PathDestination,
    /// The words for the place.
    words: String,
}

/// Returns that `new_name` collides at the places of `answer`, the first of which are named. For an agent these are only places in files that `access` lets it
/// use, and it is not told of others (RENAME-034).
async fn conflict_failure(new_name: &str, answer: AnsweredChanges, access: FileAccess, context: &mut AsyncApp) -> TextByReader {
    let AnsweredChanges { conflicts, has_more_conflicts, .. } = answer;
    // What is open is told by the text on the screen, which can be another one than that on disk.
    let open: HashMap<PathBuf, TextSnapshot> = context.update(|app| {
        let mut open = HashMap::new();
        for conflict in &conflicts {
            let editor = (!open.contains_key(&conflict.path)).then(|| document_editor(Some(&conflict.path.to_string_lossy()), app).ok()).flatten();
            if let Some(snapshot) = editor.and_then(|editor| editor.read(app).model().map(EditorModel::snapshot)) {
                open.insert(conflict.path.clone(), snapshot);
            }
        }
        open
    });
    let (named, has_others) = context.background_spawn(async move { name_conflicts(conflicts, &access, open) }).await;
    let unnamed = format!("{NOTHING_RENAMED}: '{new_name}' is already used.");
    if named.is_empty() {
        return TextByReader::new(unnamed);
    }
    let words: Vec<&str> = named.iter().map(|conflict| conflict.words.as_str()).collect();
    let others = if has_others || has_more_conflicts { " and at other places" } else { "" };
    let message = TextByReader::new(format!("{NOTHING_RENAMED}: '{new_name}' is already used in {}{others}.", words.join(", ")));
    // The folders of an agent can be others when it reads this.
    let paths = named.iter().map(|conflict| conflict.path.clone()).collect();
    let guarded = message.or_without(paths, unnamed.clone());
    named.into_iter().fold(guarded, |text, conflict| text.or_without_place(conflict.destination, unnamed.clone()))
}

/// Returns the words for the first of `conflicts` in files that `access` lets somebody use, and whether there are more of these. The texts of open files are in
/// `texts`, and others are read, so this belongs on a background thread.
fn name_conflicts(conflicts: Vec<RenameConflict>, access: &FileAccess, mut texts: HashMap<PathBuf, TextSnapshot>) -> (Vec<NamedConflict>, bool) {
    let mut destinations: HashMap<PathBuf, Option<PathDestination>> = HashMap::new();
    let mut named = Vec::new();
    for RenameConflict { path, range } in conflicts {
        let destination = destinations.entry(path.clone()).or_insert_with(|| access.follow_in_folders(&path).ok());
        let Some(destination) = destination.clone() else { continue };
        if named.len() == MAXIMUM_NAMED_COUNT {
            return (named, true);
        }
        if !texts.contains_key(&path) {
            match TextFile::read(&path) {
                Ok(file) => {
                    texts.insert(path.clone(), TextSnapshot::new(&file.text, TextVersion::new(0)));
                }
                Err(error) => tracing::debug!(%error, "a file with a conflict of a rename cannot be read"),
            }
        }
        let line = texts.get(&path).map(|text| {
            let offset = text.offset_of_utf16(usize::try_from(range.start.get()).unwrap_or(usize::MAX));
            format!(" (line {})", text.line_of(offset).get().saturating_add(1))
        });
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        let words = format!("'{name}'{}", line.unwrap_or_default());
        named.push(NamedConflict { path, destination, words });
    }
    (named, false)
}

impl EditorView {
    /// Puts the caret `end` UTF-16 code units from the start of the text, where `new_name` ends that a rename has just written (RENAME-019). The view does not
    /// scroll. Where the user has gone away from the name meanwhile, the caret stays.
    fn put_caret_behind_name(&mut self, end: usize, new_name: &str, context: &mut Context<'_, Self>) {
        let Ok(model) = self.model_mut() else { return };
        let snapshot = model.snapshot();
        // The sign of a keyword can be before the name.
        let start = end.saturating_sub(new_name.encode_utf16().count().saturating_add(1));
        let (start, end) = (snapshot.offset_of_utf16(start), snapshot.offset_of_utf16(end));
        let head = model.selection().head;
        if head < start || head > end {
            return;
        }
        model.set_selection(Selection::caret(end));
        self.refresh_semantics(context);
        context.notify();
    }
}

#[cfg(test)]
#[path = "../tests/unit/rename_application.rs"]
mod tests;
