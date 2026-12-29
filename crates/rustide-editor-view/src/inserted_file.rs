//! Insert File As Text (MENUBAR-065 to MENUBAR-069): the command, reading the file in the background, and putting its text in.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, AsyncApp, Context, Global, WeakEntity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, ParameterKind};
use rustide_editor::{Selection, Selections};
use rustide_platform::can_be_local_file;
use rustide_text::{Bias, ByteOffset, EncodingDetection, TextEdit, TextVersion};
use rustide_user_interface::{CommandDispatcher, FileAccess, StatusMessage, SystemEncoding, TextByReader, agent_refusal};
use rustide_workspace::TextFile;

use crate::{
    AGENT_OPERATION_NOTE, AgentOperations, EditorView, completion_commands::PATH_PARAMETER, editor_commands::target_editor,
    focused_commands::is_document_in_use,
};

/// Edit > Insert File As Text...
const INSERT_FILE_AS_TEXT: CommandId = CommandId::new("edit.insert-file-as-text");

/// What the step is called that Undo takes back (MENUBAR-066).
const STEP: &str = "Insert File As Text";

/// The argument with the file.
const FILE: &str = "file";

/// The most bytes that a file can have to be inserted (MENUBAR-068).
const MOST_BYTES: u64 = 10 * 1024 * 1024;

/// Why nothing is inserted when the document has gone.
const CLOSED: &str = "the document was closed";

/// The inputs of the command.
const PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: FILE,
        description: "The absolute path of the file whose text is inserted. Without it a dialog asks the user; an AI agent has to give it.",
        kind: ParameterKind::Path,
        is_required: false,
    },
];

/// Takes the file that was chosen in a picker, or returns why it cannot be taken now, which the picker shows in the status bar.
pub type InsertedFileTaker = Box<dyn FnOnce(PathBuf, &mut App) -> Result<(), String>>;

/// Lets a person choose the file to insert and gives it to the taker; nothing happens when none is chosen. The application hands in the dialog of the
/// operating system with [`use_inserted_file_picker`].
pub type InsertedFilePicker = Rc<dyn Fn(&mut App, InsertedFileTaker)>;

/// The picker of the application.
struct PickerInUse(InsertedFilePicker);

impl Global for PickerInUse {}

/// Lets the command Insert File As Text of `app` ask for the file with `picker`. Without one, the command needs the file as an argument, so that no test opens
/// a dialog.
pub fn use_inserted_file_picker(app: &mut App, picker: InsertedFilePicker) {
    app.set_global(PickerInUse(picker));
}

/// Where the text of a file goes, in the text as it was when reading began.
#[derive(Debug, Clone)]
struct InsertionPlace {
    /// What it takes the place of; empty for a caret.
    range: Range<ByteOffset>,
    /// The version of that text.
    version: TextVersion,
}

impl EditorView {
    /// Reads `file` in the background and puts its text in the place of the primary selection. Returns the number of the operation when an agent asks for it.
    ///
    /// # Errors
    ///
    /// Returns that the document is not open yet.
    fn insert_file(&self, file: PathBuf, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let model = self.model().ok_or_else(|| format!("{} is not open yet.", self.file_path().display()))?;
        let place = InsertionPlace { range: model.selection().range(), version: model.version() };
        let (access, detection, origin) = (FileAccess::now(context), SystemEncoding::detection(context), CommandDispatcher::origin(context));
        let operation = matches!(origin, CommandOrigin::Agent(_)).then(|| AgentOperations::start(context));
        let read_path = file.clone();
        let reading = context.background_spawn(async move { read_text(&read_path, &access, detection) });
        let inserting = context.spawn(async move |view: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let read = reading.await;
            task_context.update(|app| {
                CommandDispatcher::run_for(app, origin, |origin_app| {
                    let inserted = read.and_then(|text| {
                        let done = view.update(origin_app, |this, view_context| this.insert_text_of_file(&text, &place, view_context));
                        done.unwrap_or_else(|_| Err(CLOSED.to_owned()))
                    });
                    tell_end(file, operation, inserted, origin_app);
                });
            });
        });
        inserting.detach();
        Ok(operation)
    }

    /// Puts `text`, that of a file, in at `place`, which is moved along with what was edited since (MENUBAR-066, MENUBAR-067).
    ///
    /// # Errors
    ///
    /// Returns why nothing was inserted, as the end of a sentence.
    fn insert_text_of_file(&mut self, text: &str, place: &InsertionPlace, context: &mut Context<'_, Self>) -> Result<(), String> {
        let model = self.model().ok_or_else(|| CLOSED.to_owned())?;
        let place_now = |offset: ByteOffset, bias: Bias| model.map_offset(offset, place.version, bias).map_err(|error| error.to_string());
        let range = if place.range.is_empty() {
            let caret = place_now(place.range.start, Bias::Left)?;
            caret..caret
        } else {
            // What was typed right beside the selection is no part of it.
            let start = place_now(place.range.start, Bias::Right)?;
            start..place_now(place.range.end, Bias::Left)?.max(start)
        };
        let inserted = model.line_ending().apply_to(text);
        if inserted.is_empty() && range.is_empty() {
            return Err("it is empty".to_owned());
        }
        let end = ByteOffset::new(range.start.get().saturating_add(inserted.len()));
        self.change_and_follow(context, |changed| {
            let is_caret_there = changed.selection().range() == range;
            changed.change_text(vec![TextEdit { range, text: inserted }], STEP)?;
            if is_caret_there {
                changed.set_selections(&Selections::new(Selection::caret(end)));
            }
            Ok(())
        })
    }
}

/// Returns the text of the file at `path`, for the one with `access`. This reads the disk.
///
/// # Errors
///
/// Returns why there is none: whoever wants it may not use the file, or it is not a text that can be inserted (MENUBAR-068).
fn read_text(path: &Path, access: &FileAccess, detection: EncodingDetection) -> Result<String, String> {
    access.check_on_disk(path)?;
    TextFile::read_limited(path, detection, MOST_BYTES).map(|file| file.text).map_err(|error| error.reason())
}

/// Says how inserting `file` ended: in the status bar when nothing was inserted, and under the number `operation` when an agent asked for it. An agent that may
/// not use the file learns nothing of it.
fn tell_end(file: PathBuf, operation: Option<u64>, inserted: Result<(), String>, app: &mut App) {
    let outcome = inserted.map_err(|reason| {
        let message = format!("{} was not inserted: {}.", file.display(), reason.trim_end_matches('.'));
        TextByReader::new(message).or_without(vec![file], "A file was not inserted.")
    });
    if let Err(problem) = &outcome {
        StatusMessage::set_by_reader(app, problem.clone());
    }
    if let Some(number) = operation {
        AgentOperations::end_by_reader(app, number, outcome);
    }
}

/// Returns the file that `arguments` name, or `None` when a person has to be asked for it.
///
/// # Errors
///
/// Returns why the file cannot be used, or that an agent names none (MENUBAR-069).
fn file_in(arguments: &CommandArguments, app: &App) -> Result<Option<PathBuf>, String> {
    let is_for_agent = matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_));
    let Some(file) = arguments.get(FILE).map(PathBuf::from) else {
        return if is_for_agent { Err(agent_refusal("An AI agent has to give the path of the file.")) } else { Ok(None) };
    };
    FileAccess::now(app).check(&file, None)?;
    if !file.is_absolute() {
        return Err("The file has to be given with its absolute path.".to_owned());
    }
    if is_for_agent && !can_be_local_file(&file) {
        return Err(agent_refusal("The path is not that of an ordinary file on this computer."));
    }
    Ok(Some(file))
}

/// Inserts the file that `arguments` name into the document, or asks the user for it. Returns the number of the operation when an agent asks for it.
///
/// # Errors
///
/// Returns why nothing has begun: there is no such document, its text cannot be changed, or the file cannot be used or asked for.
fn run_insert_file(arguments: &CommandArguments, app: &mut App) -> Result<Option<u64>, String> {
    let file = file_in(arguments, app)?;
    let editor = target_editor(arguments.get("path"), app)?;
    editor.read(app).check_access(app)?;
    if let Some(file) = file {
        return editor.update(app, |view, context| view.insert_file(file, context));
    }
    let picker = app.try_global::<PickerInUse>().map(|picker| Rc::clone(&picker.0));
    let picker = picker.ok_or_else(|| "There is no dialog to choose a file here. Give the file as the argument file.".to_owned())?;
    let view = editor.downgrade();
    picker(
        app,
        Box::new(move |chosen, chosen_app| {
            let begun = view.update(chosen_app, |this, context| this.insert_file(chosen, context).map(drop));
            begun.unwrap_or_else(|_| Err("Nothing was inserted, because the document was closed.".to_owned()))
        }),
    );
    Ok(None)
}

/// Registers the command.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_inserted_file(app: &mut App) -> Result<(), CommandError> {
    let command = Command::new(INSERT_FILE_AS_TEXT, "Insert File As Text...").with_parameters(PARAMETERS).with_result_note(AGENT_OPERATION_NOTE);
    CommandDispatcher::set_enablement(app, INSERT_FILE_AS_TEXT, Rc::new(is_document_in_use));
    CommandDispatcher::register_maybe_starting(app, command, Rc::new(run_insert_file))
}
