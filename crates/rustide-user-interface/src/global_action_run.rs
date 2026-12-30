//! Taking global actions back and making them again: the question when files were edited since, and the change of every file or of none (UNDOREDO-048 to
//! UNDOREDO-053, UNDOREDO-057).

use std::{collections::HashMap, path::Path, sync::Arc};

use gpui::{App, AppContext as _, AsyncApp};
use rustide_commands::{CommandError, CommandId, CommandOrigin};
use rustide_editor::StepId;
use rustide_text::TextSnapshot;
use rustide_workspace::SolutionSaves;

use crate::{
    CHANGE_CLOSED_FILES, CommandDispatcher, DocumentEdits, DocumentEntry, FileAccess, FileChangesError, FileHold, FilesInChange, GlobalActions, LanguageHost,
    LeftFile, OpenFiles, OpenSolutionSaves, PreparedQuestion, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService, RENAME_AND_MOVE_FILES,
    Setting, SettingsRegistry, StatusMessage, TextByReader, TextStep, UndoDirection, WorkGuard,
    file_rename::PlacedRename,
    files_in_change::FileKey,
    files_on_disk::{DiskProblem, FilesOnDisk, UnchangedFiles},
    global_action::{ChangePlace, ChangedDocument},
    global_action_plan::{GlobalActionPlan, OpenedDocument, PlannedChange, Steps, name_of},
    writing_start::{AGENT_IS_GONE, WritingStart},
};

/// What an agent reads in place of the reason why an action was not taken back or made again, which can name a file that it may not use.
const IN_THE_WAY: &str = "A file stands in the way.";

/// The answer that goes through the action in every file, and through the steps that are in the way.
const ALL_FILES: QuestionAnswer = QuestionAnswer { id: "all-files", permissions: &[], is_default: true, is_way_out: false };

/// The answer that goes through the steps of one document only.
const THIS_FILE: QuestionAnswer = QuestionAnswer { id: "this-file", permissions: &[], is_default: false, is_way_out: false };

/// The answer that leaves everything as it is.
const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: false, is_way_out: true };

/// Whether an action is taken back, or made again, in all its files, although some have other steps in the way. All of them are open.
const IN_OPEN_FILES: QuestionKind = QuestionKind {
    id: "edit.take-steps-in-open-files",
    description: "Whether an action that changed several files is undone or redone in all of them, with the steps that stand in the way in some.",
    answers: &[ALL_FILES, THIS_FILE, CANCEL],
    user_only: None,
};

/// The same where files that are not open are written, for which an agent needs a permission (FINDFILES-059).
const IN_CLOSED_FILES: QuestionKind = QuestionKind {
    id: "edit.take-steps-in-closed-files",
    description: "Whether an action that changed several files, also some that are not open, is undone or redone in all of them, with the steps that stand in the way in some.",
    answers: &[QuestionAnswer { permissions: &[&CHANGE_CLOSED_FILES], ..ALL_FILES }, THIS_FILE, CANCEL],
    user_only: None,
};

/// The same where a file gets another name, for which an agent needs a permission (RENAME-034), and no file that is not open is written.
const WITH_RENAME: QuestionKind = QuestionKind {
    id: "edit.take-steps-with-rename",
    description: "Whether an action that changed several files and renamed one is undone or redone in all of them, with the steps that stand in the way in some.",
    answers: &[QuestionAnswer { permissions: &[&RENAME_AND_MOVE_FILES], ..ALL_FILES }, THIS_FILE, CANCEL],
    user_only: None,
};

/// The same where files that are not open are written and a file gets another name.
const IN_CLOSED_FILES_WITH_RENAME: QuestionKind = QuestionKind {
    id: "edit.take-steps-in-closed-files-with-rename",
    description: "Whether an action that changed several files, also some that are not open, and renamed one is undone or redone in all of them, with the steps that stand in the way in some.",
    answers: &[QuestionAnswer { permissions: &[&CHANGE_CLOSED_FILES, &RENAME_AND_MOVE_FILES], ..ALL_FILES }, THIS_FILE, CANCEL],
    user_only: None,
};

/// Whether Rustide asks before an action is undone or redone in several files although some have other steps in the way (UNDOREDO-050, OPTENV-004). It is for
/// the user only, because it switches a question off (OPTIONS-081).
pub(crate) const ASKS_ABOUT_OTHER_STEPS: Setting<bool> = Setting {
    name: "edit.ask-before-global-undo-in-edited-files",
    default: true,
    description: "Whether Rustide asks before it undoes or redoes an action in several files when some of them were edited afterwards. Without asking it goes through the later changes in all of these files too.",
};

/// Registers the questions about global actions and the setting that switches them off.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_questions(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &ASKS_ABOUT_OTHER_STEPS).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
    [IN_OPEN_FILES, IN_CLOSED_FILES, WITH_RENAME, IN_CLOSED_FILES_WITH_RENAME]
        .into_iter()
        .try_for_each(|kind| QuestionService::register(app, kind).map_err(|_| CommandError::DuplicateId { id: CommandId::new(kind.id) }))
}

/// Goes through `steps` in `direction`, with all files of the global actions among them. When other steps are in the way in some file, it asks first, unless
/// the user has switched that off. Returns the number of the operation when files on disk are written, which goes on then.
///
/// # Errors
///
/// Returns why nothing was started.
pub(crate) fn take(direction: UndoDirection, steps: Steps, app: &mut App) -> Result<Option<u64>, String> {
    let plan = GlobalActionPlan::new(direction, &steps, app)?;
    plan.check_access(app)?;
    let is_asking = !plan.edited.is_empty() && SettingsRegistry::get(app, &ASKS_ABOUT_OTHER_STEPS);
    if is_asking {
        return ask(plan, steps, app).map(|()| None);
    }
    let files = plan.paths();
    carry_out(plan, app).map_err(|reason| CommandDispatcher::reason_naming_files(app, reason, files, IN_THE_WAY))
}

/// Asks whether `plan`, which was made for `steps`, is carried out although some documents have other steps in the way (UNDOREDO-050).
///
/// # Errors
///
/// Returns why the question cannot be asked.
fn ask(plan: GlobalActionPlan, steps: Steps, app: &mut App) -> Result<(), String> {
    let word = plan.direction.word();
    let mut labels = vec![(ALL_FILES.id, format!("{word} in All Files").into()), (CANCEL.id, "Cancel".into())];
    if matches!(steps, Steps::Of { .. }) {
        labels.push((THIS_FILE.id, format!("{word} in This File Only").into()));
    }
    let text = match plan.direction {
        UndoDirection::Undo => format!(
            "\"{}\" changed several files, and these were edited afterwards. To undo it in all files, the later changes in these are undone too. Redo can make them again.",
            plan.description
        ),
        UndoDirection::Redo => format!(
            "\"{}\" changed several files, and in these other changes have to be made again first. To redo it in all files, these changes are redone too. Undo can take them back.",
            plan.description
        ),
    };
    let question = Question {
        kind: match (plan.writes_files(), plan.renames.is_empty()) {
            (false, true) => IN_OPEN_FILES.id,
            (true, true) => IN_CLOSED_FILES.id,
            (false, false) => WITH_RENAME.id,
            (true, false) => IN_CLOSED_FILES_WITH_RENAME.id,
        },
        origin: CommandDispatcher::origin(app),
        title: format!("{word} in Several Files").into(),
        text: text.into(),
        items: QuestionItem::for_documents(&plan.edited, app),
        note: None,
        labels,
    };
    let needs = plan.needs.clone();
    let prepared = PreparedQuestion::new(question, move |answer, answer_app| {
        if answer != CANCEL.id
            && let Err(message) = answered(&plan, steps, answer == ALL_FILES.id, answer_app)
        {
            StatusMessage::set_guarded_by_reader(answer_app, plan.guarded(plan.naming_files(message, IN_THE_WAY.to_owned())));
        }
    });
    QuestionService::ask_prepared(app, prepared.with_text_needs(needs)).map(drop).map_err(|error| error.to_string())
}

/// Carries out the answer to the question about `asked`, which was made for `steps`: in all files, or in the one document. When something has changed since,
/// nothing happens but the question, which comes again with what is true now (QUESTION-022).
///
/// # Errors
///
/// Returns why nothing happened.
fn answered(asked: &GlobalActionPlan, steps: Steps, is_for_all_files: bool, app: &mut App) -> Result<(), String> {
    let plan = GlobalActionPlan::new(asked.direction, &steps, app)?;
    plan.check_access(app)?;
    if !plan.is_same(asked) {
        if plan.edited.is_empty() {
            return Err(format!("The files were changed while the question was open, so \"{}\" was left as it was.", asked.description));
        }
        return ask(plan, steps, app);
    }
    match steps {
        Steps::Of { entry, count } if !is_for_all_files => {
            entry.take_steps(plan.direction, count, app)?;
            GlobalActions::dissolve(app, &plan.wanted);
            Ok(())
        }
        Steps::Of { .. } | Steps::LastAction => carry_out(plan, app).map(drop),
    }
}

/// Carries out `plan`: at once when all its files are open with their steps and keep their names, and otherwise after the disk was changed in the background.
/// Returns the number of that operation.
///
/// # Errors
///
/// Returns why nothing was changed.
fn carry_out(plan: GlobalActionPlan, app: &mut App) -> Result<Option<u64>, String> {
    if plan.files.is_empty() && plan.opened.is_empty() && plan.renames.is_empty() {
        return change_documents(&plan, app).map(|()| None);
    }
    let keys = plan.files.iter().map(|file| FileKey::clone(file.file.key())).collect();
    let renamed = plan.renames.iter().flat_map(|rename| [rename.placed.old_key(), rename.placed.new_key()]).collect();
    let hold = FilesInChange::of(app)
        .try_hold_with_renames(keys, renamed)
        .map_err(|_| "Rustide is changing one of the files right now. Try again when that is done.".to_owned())?;
    let operation = GlobalActions::begin(app);
    let going = match plan.direction {
        UndoDirection::Undo => "Undoing",
        UndoDirection::Redo => "Redoing",
    };
    StatusMessage::set_guarded(app, plan.guarded(format!("{going} {}...", plan.description)));
    // Rustide does not end in the middle of it.
    let under_way = DocumentEntry::saves(app).begin();
    let origin = CommandDispatcher::origin(app);
    let ways = (FileAccess::now(app), OpenSolutionSaves::now(app));
    app.spawn(async move |task_app| {
        let outcome = write_and_change(&plan, ways, origin, task_app).await;
        task_app.update(|end_app| finish(&plan, outcome, (hold, under_way), end_app));
    })
    .detach();
    Ok(Some(operation))
}

/// Writes the files of `plan` on disk and then changes its documents. When one of these has been edited meanwhile, or something fails, the files are put back.
///
/// # Errors
///
/// Returns why nothing was changed.
async fn write_and_change(
    plan: &GlobalActionPlan,
    (access, saves): (FileAccess, SolutionSaves),
    origin: CommandOrigin,
    task_app: &mut AsyncApp,
) -> Result<(), String> {
    let direction = plan.direction;
    let renames = plan.renames.iter().map(|rename| rename.placed.clone()).collect();
    // From here to the first file or name, however long that takes, an agent has to be there and allowed to have it.
    let (start, _watching) = task_app.update(|app| WritingStart::with_needs(app, origin, plan.permissions())).map_err(|error| about_start(&error))?;
    let on_disk = FilesOnDisk {
        files: Arc::clone(&plan.files),
        direction,
        renames,
        saves,
        is_given_up: Arc::default(),
        start,
        is_patient: false,
        are_names_in_texts: false,
    };
    let opened: Vec<OpenedText> = plan.opened.iter().filter_map(OpenedText::of).collect();
    let checked = on_disk.clone();
    for rename in &plan.renames {
        rename.wait_for_save().await;
    }
    task_app
        .background_spawn(async move {
            opened.iter().try_for_each(|text| text.check(direction))?;
            check_files(&checked, &access)
        })
        .await?;
    // All of this took time, in which a document can have been closed or edited.
    let _writing = task_app.update(|app| {
        CommandDispatcher::run_for(app, origin, |origin_app| {
            plan.check_unchanged(origin_app)?;
            Ok::<_, String>(plan.renames.iter().flat_map(|rename| rename.note_writing(origin_app)).collect::<Vec<_>>())
        })
    })?;
    let executor = task_app.background_executor().clone();
    let written = on_disk.write(&executor).await;
    tell_of(&on_disk, task_app).await;
    written.map_err(|unchanged| about_unchanged(&unchanged))?;
    let changed = task_app.update(|app| {
        CommandDispatcher::run_for(app, origin, |origin_app| {
            plan.check_unchanged(origin_app)?;
            change_documents(plan, origin_app)?;
            plan.renames.iter().for_each(|rename| rename.follow(origin_app));
            Ok::<_, String>(())
        })
    });
    let Err(message) = changed else {
        if !plan.renames.is_empty() {
            // Before, a document could still have the name that is gone, and the host was not told of that name then.
            tell_of(&on_disk, task_app).await;
        }
        return Ok(());
    };
    let left = on_disk.put_back(&executor).await;
    tell_of(&on_disk, task_app).await;
    Err(format!("{message}{}", about_left(&left)))
}

/// Tells the language host that `on_disk` were written, whatever they hold now (DIAG-016).
pub(crate) async fn tell_of(on_disk: &FilesOnDisk, app: &mut AsyncApp) {
    let told = on_disk.clone();
    let paths = app.background_spawn(async move { told.paths() }).await;
    app.update(|tell_app| LanguageHost::tell_of_changed_files(tell_app, paths));
}

/// Says in the status bar and in the state how `plan` ended, and lets others have its files.
fn finish(plan: &GlobalActionPlan, outcome: Result<(), String>, (hold, under_way): (FileHold, WorkGuard), app: &mut App) {
    drop(hold);
    drop(under_way);
    let done = match plan.direction {
        UndoDirection::Undo => "undone",
        UndoDirection::Redo => "redone",
    };
    let not_done = |reason: &str| format!("{} was not {done}. {reason}", plan.description);
    let message = match &outcome {
        Ok(()) => TextByReader::new(format!("{}: {done} in every file", plan.description)),
        Err(reason) => plan.naming_files(not_done(reason), not_done(IN_THE_WAY)),
    };
    StatusMessage::set_guarded_by_reader(app, plan.guarded(message));
    GlobalActions::end(app, outcome.map_err(|reason| plan.naming_files(reason, IN_THE_WAY.to_owned())));
}

/// The text of a document whose file was changed before it was opened, for looking on another thread whether it is still that of the change.
struct OpenedText {
    /// The name of its file.
    name: String,
    /// The text.
    text: TextSnapshot,
    /// The change to go through first.
    change: PlannedChange,
}

impl OpenedText {
    /// Returns the text of `document`, if there is something to go through in it.
    fn of(document: &OpenedDocument) -> Option<Self> {
        Some(Self { name: name_of(document.entry.path()), text: document.text.clone(), change: document.changes.first()?.clone() })
    }

    /// Checks that the text is the one that going in `direction` expects.
    ///
    /// # Errors
    ///
    /// Returns that it is another one.
    fn check(&self, direction: UndoDirection) -> Result<(), String> {
        let is_expected = self.change.file.on_disk_change(direction).expected.is(&self.text.to_text());
        if is_expected { Ok(()) } else { Err(format!("{} was changed since.", self.name)) }
    }
}

/// Checks that `access` allows every one of `on_disk`, that each holds what is to be changed, and that those that get another name can have it.
///
/// # Errors
///
/// Returns which file prevents it, and why.
fn check_files(on_disk: &FilesOnDisk, access: &FileAccess) -> Result<(), String> {
    for file in on_disk.files.iter() {
        let Some(first) = file.changes.first() else { continue };
        access.check_on_disk(file.file.path())?;
        let expected = first.on_disk_change(on_disk.direction).expected;
        on_disk.saves.check(file.file.real_path(), expected).map_err(|error| sentence(file.file.path(), &error.reason()))?;
    }
    let mut renamed = on_disk.renames.iter().flat_map(|rename| [rename.names().old_path(), rename.names().new_path()]);
    renamed.try_for_each(|path| access.check_on_disk(path))?;
    PlacedRename::check_all(&on_disk.renames.iter().collect::<Vec<_>>()).map_err(|error| format!("{error}."))
}

/// Returns what is said when files were not changed because of `unchanged`.
fn about_unchanged(unchanged: &UnchangedFiles) -> String {
    let cause = unchanged.cause.as_ref().map_or_else(
        || AGENT_IS_GONE.to_owned(),
        |problem| match problem {
            DiskProblem::Text(path, error) => sentence(path, &error.reason()),
            DiskProblem::Rename(error) => format!("{error}."),
            DiskProblem::Refused(refusal) => refusal.clone(),
        },
    );
    format!("{cause}{}", about_left(&unchanged.left))
}

/// Returns the sentence for `error`, which says why an agent may not begin.
fn about_start(error: &FileChangesError) -> String {
    if *error == FileChangesError::GivenUp { AGENT_IS_GONE.to_owned() } else { error.to_string() }
}

/// Returns what there is to add to a message when the files `left` could not be put back, or nothing.
fn about_left(left: &[LeftFile]) -> String {
    let sentences: Vec<String> = left.iter().map(|file| sentence(&file.path, &file.reason)).collect();
    if left.is_empty() { String::new() } else { format!(" These files could not be put back: {}", sentences.join(" ")) }
}

/// Returns the sentence that names the file at `path` and says why it is in the way.
fn sentence(path: &Path, reason: &str) -> String {
    format!("{}: {reason}.", name_of(path))
}

/// The documents that were changed so far, each with the number of steps gone through in it, and the new steps in those opened since, by the numbers of the
/// actions and the keys of their files.
#[derive(Debug, Default)]
struct ChangedDocuments {
    /// The documents.
    entries: Vec<(DocumentEntry, usize)>,
    /// The new steps.
    new_steps: HashMap<(u64, FileKey), ChangedDocument>,
}

/// Goes through the steps of every open document of `plan` at once, and takes note where its files are now. When a document refuses, those before it are put
/// back.
///
/// # Errors
///
/// Returns which document refused, and why.
fn change_documents(plan: &GlobalActionPlan, app: &mut App) -> Result<(), String> {
    let direction = plan.direction;
    let mut changed = ChangedDocuments::default();
    if let Err(message) = go_through_documents(plan, &mut changed, app) {
        take_back(changed.entries, direction.opposite(), app);
        return Err(message);
    }
    let open_files = OpenFiles::now(app);
    GlobalActions::mark_taken(app, direction, &plan.actions, |action, file, marked_app| {
        if let Some(document) = changed.new_steps.get(&(action, FileKey::clone(file.key()))) {
            return ChangePlace::Document(document.clone());
        }
        match file.document().filter(|document| open_files.with_view(document.view).is_some()) {
            Some(document) => {
                let mut turned = document.clone();
                turned.turn(direction, DocumentEdits::edit_count(marked_app, file.path()));
                ChangePlace::Document(turned)
            }
            None => ChangePlace::Disk,
        }
    });
    Ok(())
}

/// Puts `entries` back, the last one first, after a document behind them has refused its part: goes through as many steps of each as stand with it in
/// `direction`, which is the other way than the one before.
pub(crate) fn take_back(entries: Vec<(DocumentEntry, usize)>, direction: UndoDirection, app: &mut App) {
    for (entry, count) in entries.into_iter().rev() {
        if let Err(error) = entry.take_steps(direction, count, app) {
            tracing::warn!(path = %entry.path().display(), error, "a document could not be put back");
        }
    }
}

/// Goes through the steps of the open documents of `plan`, and adds each to `changed` once it is done.
///
/// # Errors
///
/// Returns which document refused, and why. The ones before it are changed then.
fn go_through_documents(plan: &GlobalActionPlan, changed: &mut ChangedDocuments, app: &mut App) -> Result<(), String> {
    let direction = plan.direction;
    for document in &plan.documents {
        document.entry.take_steps(direction, document.count, app).map_err(|message| refusal_of(&document.entry, &message))?;
        changed.entries.push((document.entry.clone(), document.count));
    }
    for document in &plan.opened {
        for change in &document.changes {
            let step = change_opened(&document.entry, change, direction, app).map_err(|message| refusal_of(&document.entry, &message))?;
            changed.entries.push((document.entry.clone(), 1));
            changed.new_steps.insert((change.action, FileKey::clone(change.file.key())), ChangedDocument::new(&document.entry, step, direction, app));
        }
    }
    Ok(())
}

/// Goes through `change` in the document of `entry`, whose file was changed before it was opened. Returns the step that it is in the document now.
///
/// # Errors
///
/// Returns why the document refused.
fn change_opened(entry: &DocumentEntry, change: &PlannedChange, direction: UndoDirection, app: &mut App) -> Result<StepId, String> {
    let edits = change.file.change();
    match direction {
        UndoDirection::Undo => entry.take_back_change(edits, change.description.clone(), app),
        UndoDirection::Redo => {
            let version = entry.text_snapshot(app).map(|text| text.version()).ok_or("It has no text.")?;
            let step = TextStep { name: change.description.clone(), version, edits: edits.edits().to_vec() };
            entry.change_text(step, app)?.ok_or_else(|| "It has the change already.".to_owned())
        }
    }
}

/// Returns the sentence that names the document of `entry` and says why it is in the way.
fn refusal_of(entry: &DocumentEntry, message: &str) -> String {
    format!("{}: {message}", name_of(entry.path()))
}
