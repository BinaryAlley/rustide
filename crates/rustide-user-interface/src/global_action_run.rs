//! Taking global actions back and making them again: the question when files were edited since, and the change of every file or of none (UNDOREDO-048 to
//! UNDOREDO-053, UNDOREDO-057).

use std::{collections::HashMap, sync::Arc};

use gpui::{App, AppContext as _, AsyncApp};
use rustide_commands::{CommandError, CommandId, CommandOrigin};
use rustide_editor::StepId;
use rustide_text::TextSnapshot;
use rustide_workspace::{FileChange, LanguageHostClient, SolutionSaves, TextFileError};

use crate::{
    CHANGE_CLOSED_FILES, CommandDispatcher, DocumentEdits, DocumentEntry, FileAccess, FileHold, FilesInChange, GlobalActions, LanguageHost, OpenFiles,
    OpenSolutionSaves, PreparedQuestion, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService, Setting, SettingsRegistry, StatusMessage,
    TextStep, UndoDirection, WorkGuard,
    files_in_change::FileKey,
    global_action::{ChangePlace, ChangedDocument},
    global_action_plan::{FileOnDisk, GlobalActionPlan, OpenedDocument, PlannedChange, Steps, name_of},
};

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
    [IN_OPEN_FILES, IN_CLOSED_FILES]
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
    if is_asking { ask(plan, steps, app).map(|()| None) } else { carry_out(plan, app) }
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
        kind: if plan.writes_files() { IN_CLOSED_FILES.id } else { IN_OPEN_FILES.id },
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
            StatusMessage::set_guarded(answer_app, plan.guarded(message));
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

/// Carries out `plan`: at once when all its files are open with their steps, and otherwise after its files on disk have been written in the background. Returns
/// the number of that operation.
///
/// # Errors
///
/// Returns why nothing was changed.
fn carry_out(plan: GlobalActionPlan, app: &mut App) -> Result<Option<u64>, String> {
    if plan.files.is_empty() && plan.opened.is_empty() {
        return change_documents(&plan, app).map(|()| None);
    }
    let keys = plan.files.iter().map(|file| FileKey::clone(file.file.key())).collect();
    let hold =
        FilesInChange::of(app).try_hold_keys(keys).map_err(|_| "Rustide is changing one of the files right now. Try again when that is done.".to_owned())?;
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
    let (direction, files) = (plan.direction, Arc::clone(&plan.files));
    let opened: Vec<OpenedText> = plan.opened.iter().filter_map(OpenedText::of).collect();
    let own_saves = saves.clone();
    let host = task_app.update(|app| LanguageHost::client(app));
    let own_host = host.clone();
    task_app
        .background_spawn(async move {
            opened.iter().try_for_each(|text| text.check(direction))?;
            write_files(&files, direction, &access, (&own_saves, own_host.as_ref()))
        })
        .await?;
    let changed = task_app.update(|app| {
        CommandDispatcher::run_for(app, origin, |origin_app| {
            plan.check_unchanged(origin_app)?;
            change_documents(plan, origin_app)
        })
    });
    let Err(message) = changed else { return Ok(()) };
    let written = Arc::clone(&plan.files);
    let left = task_app.background_spawn(async move { put_back(&written, direction, (&saves, host.as_ref())) }).await;
    Err(format!("{message}{left}"))
}

/// Says in the status bar and in the state how `plan` ended, and lets others have its files.
fn finish(plan: &GlobalActionPlan, outcome: Result<(), String>, (hold, under_way): (FileHold, WorkGuard), app: &mut App) {
    drop(hold);
    drop(under_way);
    let done = match plan.direction {
        UndoDirection::Undo => "undone",
        UndoDirection::Redo => "redone",
    };
    let message = match &outcome {
        Ok(()) => format!("{}: {done} in every file", plan.description),
        Err(reason) => format!("{} was not {done}. {reason}", plan.description),
    };
    StatusMessage::set_guarded(app, plan.guarded(message));
    GlobalActions::end(app, outcome);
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

/// Checks that each of `files` holds what is to be changed in `direction`, and then writes them and tells `host` of them. When one cannot be written, those
/// before it are put back.
///
/// # Errors
///
/// Returns which file prevents it, and why.
fn write_files(
    files: &[FileOnDisk],
    direction: UndoDirection,
    access: &FileAccess,
    (saves, host): (&SolutionSaves, Option<&LanguageHostClient>),
) -> Result<(), String> {
    for file in files {
        let Some(first) = file.changes.first() else { continue };
        access.check_on_disk(file.file.path())?;
        saves.check(file.file.real_path(), first.file.on_disk_change(direction).expected).map_err(|error| refusal(file, &error))?;
    }
    for (place, file) in files.iter().enumerate() {
        if let Err(message) = change_file(file, direction, direction, saves) {
            return Err(format!("{message}{}", put_back(files.get(..place).unwrap_or_default(), direction, (saves, host))));
        }
    }
    tell_of(files, host);
    Ok(())
}

/// Tells `host` that `files` were written (DIAG-016).
fn tell_of(files: &[FileOnDisk], host: Option<&LanguageHostClient>) {
    if let Some(client) = host {
        client.tell_of_changed_files(&files.iter().map(|file| file.file.path().to_path_buf()).collect::<Vec<_>>());
    }
}

/// Puts `files` back, which were written for going in `direction`, and tells `host` of them, whatever they hold then. Returns what there is to add to the
/// message when one cannot be put back, such as because another program has written it since, which is never lost.
fn put_back(files: &[FileOnDisk], direction: UndoDirection, (saves, host): (&SolutionSaves, Option<&LanguageHostClient>)) -> String {
    let left: Vec<String> = files.iter().filter_map(|file| change_file(file, direction, opposite(direction), saves).err()).collect();
    tell_of(files, host);
    if left.is_empty() { String::new() } else { format!(" These files could not be put back: {}", left.join(" ")) }
}

/// Goes through the changes of `file`, which are in the order of `direction`, as `now` says: in that order, or the other way round to put it back.
///
/// # Errors
///
/// Returns why the file could not be written. Then it is as it was.
fn change_file(file: &FileOnDisk, direction: UndoDirection, now: UndoDirection, saves: &SolutionSaves) -> Result<(), String> {
    let mut changes: Vec<FileChange<'_>> = file.changes.iter().map(|change| change.file.on_disk_change(now)).collect();
    if now != direction {
        changes.reverse();
    }
    saves.change(file.file.real_path(), &changes).map_err(|error| refusal(file, &error))
}

/// Returns the sentence that names `file` and says why it is in the way.
fn refusal(file: &FileOnDisk, error: &TextFileError) -> String {
    format!("{}: {}.", name_of(file.file.path()), error.reason())
}

/// Returns the other way to go.
const fn opposite(direction: UndoDirection) -> UndoDirection {
    match direction {
        UndoDirection::Undo => UndoDirection::Redo,
        UndoDirection::Redo => UndoDirection::Undo,
    }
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
        take_back(changed.entries, opposite(direction), app);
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
