//! Integration tests for what follows from the choice between two versions of a file, in the documents and in the state of the saves that were cut off
//! (FILECMD-043, OUTSIDE-011 to OUTSIDE-026). The recycle bin of these tests is a folder of their own.

use std::{
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, SharedString, Task, VisualTestContext, Window,
    div,
};
use rustide_commands::CommandOutcome;
use rustide_editor::{EditorModel, EditorSettings, PreparedChange, TextToChange};
use rustide_platform::{
    PathDestination,
    fixtures::{SaveStep, recycle_bin_in, start_whole_file},
};
use rustide_text::{LineEnding, TextEncoding};
use rustide_user_interface::{
    DocumentEditorFactory, DocumentEntry, DocumentView, LanguageHost, RecycleBinInUse, StateRegistry, StatusMessage, SystemEncoding, TextFromDisk,
    UnfinishedSaves, fixtures::expect_other_threads, register_document_editor, register_unfinished_saves,
};
use rustide_workspace::{RecoveredSave, fixtures::FakeLanguageHost};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    asked_questions::{is_question_open, question_state},
    file_command_shell::FileCommandShell,
};

/// What the file held when it was saved.
const OLD: &str = "one\ntwo\n";

/// What something else has written into it since.
const THEIRS: &str = "one\nthree\n";

/// What the save would have written.
const SAVED: &str = "one\r\nfour\r\n";

/// The most seconds in which the user does nothing until a question comes.
const MOST_SECONDS: usize = 10;

/// A document with the text of its file.
struct NoteView {
    /// Its file.
    path: PathBuf,
    /// Where that leads.
    destination: PathDestination,
    /// Its text.
    model: EditorModel,
    /// Its encoding.
    encoding: TextEncoding,
    /// Whether it counts as being opened still.
    is_loading: bool,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for NoteView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for NoteView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().track_focus(&self.focus_handle)
    }
}

impl DocumentView for NoteView {
    fn title(&self) -> SharedString {
        "Note".into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        self.model.is_modified()
    }

    fn save(&mut self, _context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Err("These documents are not saved.".to_owned()))
    }

    fn state(&self, _app: &App) -> Value {
        Value::Null
    }

    fn is_loading(&self) -> bool {
        self.is_loading
    }

    fn destination(&self) -> Option<&PathDestination> {
        Some(&self.destination)
    }

    fn text_to_change(&self) -> Option<TextToChange> {
        (!self.is_loading).then(|| self.model.text_to_change())
    }

    fn takes_change(&self, change: &PreparedChange) -> bool {
        self.model.takes(change)
    }

    fn take_from_disk(&mut self, text: TextFromDisk, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.encoding = text.encoding;
        let line_ending = text.line_ending.unwrap_or(LineEnding::LineFeed);
        self.model.put_loaded_text(text.change, line_ending, "Load from Disk").map_err(|error| error.to_string())?;
        context.notify();
        Ok(())
    }
}

/// The main window, and a file whose save was cut off, with its document open.
struct NoteShell {
    /// The shell.
    shell: FileCommandShell,
    /// The main window, which is active.
    _window: VisualTestContext,
    /// The document.
    view: Entity<NoteView>,
    /// The file.
    path: PathBuf,
    /// The folder of the file and of the recycle bin.
    folder: TempDir,
}

impl NoteShell {
    /// Writes the file with the two versions [`THEIRS`] and `saved`, opens it, and reports the save.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible.
    fn new(saved: &[u8]) -> Result<Self, String> {
        let text_of = |error: io::Error| error.to_string();
        let mut shell = FileCommandShell::new()?;
        let folder = tempfile::tempdir().map_err(text_of)?;
        let path = folder.path().join("Shelf.note");
        fs::write(&path, OLD).map_err(text_of)?;
        drop(start_whole_file(&path, saved, SaveStep::MarkedComplete).map_err(text_of)?);
        fs::write(&path, THEIRS).map_err(text_of)?;
        let mut window = shell.open_window();
        window.update(|main, _| main.activate_window());
        let view = shell.context.update(|app| {
            RecycleBinInUse::set(app, recycle_bin_in(&folder.path().join("Trash"), None));
            register_unfinished_saves(app).map_err(|error| error.to_string())?;
            let (text, destination) = (EditorModel::new(THEIRS, LineEnding::LineFeed, EditorSettings::default()), PathDestination::of(&path));
            let view = app.new(|context| NoteView {
                path: path.clone(),
                destination,
                model: text,
                encoding: TextEncoding::Utf8,
                is_loading: false,
                focus_handle: context.focus_handle(),
            });
            let opened = view.clone();
            let open = Rc::new(move |_: PathBuf, open_app: &mut App| DocumentEntry::new(&opened, open_app));
            let can_open = |file: &Path| file.extension().is_some_and(|extension| extension == "note");
            register_document_editor(app, DocumentEditorFactory { id: "note", can_open, open });
            Ok::<_, String>(view)
        })?;
        let opened = shell.run("file.open-file", &[("path", &path.to_string_lossy())]);
        let this = Self { shell, _window: window, view, path, folder };
        if opened != CommandOutcome::Completed {
            return Err(format!("{opened:?}"));
        }
        this.report();
        Ok(this)
    }

    /// Reports every save of the file that was cut off, as opening it or its solution does.
    fn report(&self) {
        let saves = RecoveredSave::of_file(&self.path);
        self.shell.context.update(|app| saves.into_iter().for_each(|save| UnfinishedSaves::report(app, save)));
        self.shell.context.run_until_parked();
    }

    /// Returns whether a question is open after a while in which the user does nothing.
    fn is_asked(&self) -> bool {
        for _ in 0..MOST_SECONDS {
            if is_question_open(&self.shell.context) {
                return true;
            }
            self.shell.settle();
        }
        is_question_open(&self.shell.context)
    }

    /// Gives `answer` to the question once it is open, and returns whether it was taken.
    fn answer(&self, answer: &str) -> bool {
        let is_asked = self.is_asked();
        let question = question_state(&self.shell.context).get("id").map_or_default(Value::to_string);
        let outcome = self.shell.run("window.answer-question", &[("question", &question), ("answer", answer)]);
        self.shell.settle();
        is_asked && outcome == CommandOutcome::Completed
    }

    /// Returns the text of the document, whether it has unsaved edits, and the names of its steps.
    fn document(&self) -> (String, bool, Vec<&'static str>) {
        self.shell.context.read(|app| {
            let note = self.view.read(app);
            (note.model.snapshot().to_text(), note.model.is_modified(), note.model.undo_step_names(0..9))
        })
    }

    /// Returns what became of each save, as the state tells it.
    fn results(&self) -> Vec<Value> {
        let state = self.shell.context.update(|app| StateRegistry::read(app, "files.unfinished-saves")).unwrap_or_default();
        state.as_array().into_iter().flatten().map(|entry| entry.get("result").cloned().unwrap_or_default()).collect()
    }
}

/// Covers FILECMD-043, OUTSIDE-013, OUTSIDE-014 and OUTSIDE-016: the document takes the chosen text over as a step, with how the file is written, and keeping
/// the file adds none.
#[test]
fn answer_question_when_the_document_is_open_should_load_the_chosen_version() {
    for (answer, text, steps) in [("use-saved-text", SAVED, vec!["Load from Disk"]), ("keep-file", THEIRS, Vec::new())] {
        // Arrange
        let note = NoteShell::new(SAVED.as_bytes()).expect("the file opens");

        // Act
        let is_taken = note.answer(answer);

        // Assert
        assert!(is_taken, "{answer}");
        assert_eq!(note.document(), (text.to_owned(), false, steps), "{answer}");
        assert_eq!(fs::read_to_string(&note.path).ok().as_deref(), Some(text), "{answer}");
        assert!(note.results().is_empty(), "{answer}: {:?}", note.results());
        assert!(note.folder.path().join("Trash/files/Shelf (not chosen).note").exists(), "{answer}");
    }
}

/// Covers DIAG-016: when the chosen version is written over a file that is not open, the language host is told of the file, and keeping the file tells nothing.
#[test]
fn answer_question_when_the_file_is_closed_should_tell_the_language_host_of_it_if_it_was_written() {
    for (answer, text, is_told) in [("use-saved-text", SAVED, true), ("keep-file", THEIRS, false)] {
        // Arrange
        let note = NoteShell::new(SAVED.as_bytes()).expect("the file opens");
        let fake_host = FakeLanguageHost::default();
        let client = fake_host.client();
        expect_other_threads(&note.shell.context);
        let mut host = fake_host.start_with_workspace(&client).expect("the host starts");
        note.shell.context.update(|app| LanguageHost::set(app, client.clone()));
        let closed = note.shell.run("window.close-document", &[("path", &note.path.to_string_lossy())]);

        // Act
        let is_taken = note.answer(answer);

        // Assert
        assert!(is_taken && closed == CommandOutcome::Completed, "{answer}: {closed:?}");
        assert_eq!(fs::read_to_string(&note.path).ok().as_deref(), Some(text), "{answer}");
        let expected = if is_told { vec![vec![note.path.to_string_lossy().into_owned()]] } else { Vec::new() };
        assert_eq!(host.told_changes(&client), Some(expected), "{answer}");
    }
}

/// Covers FILECMD-043 and OUTSIDE-025: unsaved edits stay, unless they make the text that the file has now.
#[test]
fn answer_question_when_the_document_has_unsaved_edits_should_leave_them_unless_they_are_the_chosen_text() {
    // What is typed gets the line breaks of the document, so the chosen text has the same ones here.
    let saved = SAVED.replace('\r', "");
    for (edit, is_dirty) in [("my edit ", true), (saved.as_str(), false)] {
        // Arrange
        let note = NoteShell::new(saved.as_bytes()).expect("the file opens");
        let edited = note.shell.context.update(|app| {
            note.view.update(app, |view, _| {
                if !is_dirty {
                    view.model.select_all();
                }
                view.model.insert_text(edit)
            })
        });
        let before = note.document();

        // Act
        let is_taken = note.answer("use-saved-text");

        // Assert
        assert!(is_taken && edited.is_ok(), "{edit:?}");
        assert_eq!(note.document(), (before.0, is_dirty, before.2), "{edit:?}");
        assert_eq!(fs::read_to_string(&note.path).ok().as_deref(), Some(saved.as_str()), "{edit:?}");
    }
}

/// Covers FILECMD-043: a document that is still being opened gets the chosen text once it is open.
#[test]
fn answer_question_when_the_document_is_still_loading_should_wait_for_it() {
    // Arrange
    let note = NoteShell::new(SAVED.as_bytes()).expect("the file opens");
    let set_loading = |is_loading: bool| {
        note.shell.context.update(|app| {
            note.view.update(app, |view, context| {
                view.is_loading = is_loading;
                context.notify();
            });
        });
        note.shell.settle();
    };
    set_loading(true);

    // Act
    let is_taken = note.answer("use-saved-text");
    let while_loading = note.document().0;
    set_loading(false);

    // Assert
    assert!(is_taken);
    assert_eq!((while_loading.as_str(), note.document().0.as_str()), (THEIRS, SAVED));
}

/// Covers OUTSIDE-017: a chosen version that is no text leaves the document as it was, and the status bar says why.
#[test]
fn answer_question_when_the_chosen_version_is_no_text_should_leave_the_document_and_say_why() {
    // Arrange
    let note = NoteShell::new(&[0xFF, 0x00, 0xFF]).expect("the file opens");

    // Act
    let is_taken = note.answer("use-saved-text");

    // Assert
    assert!(is_taken);
    assert_eq!(note.document(), (THEIRS.to_owned(), false, Vec::new()));
    let status = note.shell.context.read(StatusMessage::text);
    assert!(status.contains("Shelf.note could not be loaded again"), "{status}");
}

/// Covers ENCODING-020: both versions are compared and loaded as the document reads its file.
#[test]
fn answer_question_when_the_chosen_version_is_in_the_code_page_should_show_and_load_its_text() {
    // Arrange
    let note = NoteShell::new(b"caf\xE9\n").expect("the file opens");
    note.shell.context.update(|app| SystemEncoding::set(app, TextEncoding::of_code_page(1252)));

    // Act
    let is_asked = note.is_asked();
    let question = question_state(&note.shell.context).to_string();
    let is_taken = note.answer("use-saved-text");

    // Assert
    assert!(is_asked && is_taken);
    assert!(question.contains("caf\u{e9}"), "{question}");
    assert_eq!(note.document(), ("caf\u{e9}\n".to_owned(), false, vec!["Load from Disk"]));
}

/// Covers FILECMD-043: what the user decides later is not asked again when the same save is found again, and stays in the state.
#[test]
fn report_when_the_user_decides_later_should_not_ask_about_the_same_save_again() {
    // Arrange
    let note = NoteShell::new(SAVED.as_bytes()).expect("the file opens");
    let is_taken = note.answer("decide-later");

    // Act
    note.report();

    // Assert
    assert!(is_taken && !note.is_asked());
    assert_eq!((note.results(), note.document().0.as_str()), (vec![json!("changed")], THEIRS));
}

/// Covers FILECMD-042 and FILECMD-043: when the file is as it was before the save by the time the question would come, the save is finished without it, and the
/// document shows that.
#[test]
fn report_when_the_file_is_as_before_the_save_by_then_should_finish_it_without_a_question() {
    // Arrange
    let note = NoteShell::new(SAVED.as_bytes()).expect("the file opens");

    // Act
    fs::write(&note.path, OLD).expect("the file can be written");

    // Assert
    assert!(!note.is_asked());
    assert_eq!((note.results(), note.document().0.as_str()), (vec![json!("finished")], SAVED));
    assert_eq!(fs::read_to_string(&note.path).ok().as_deref(), Some(SAVED));
}

/// Covers ENCODING-020 and ENCODING-021: a version whose XML declaration names an encoding is compared in that, as the document reads its file.
#[test]
fn answer_question_when_the_chosen_version_declares_its_encoding_should_show_its_text() {
    // Arrange
    let note = NoteShell::new(b"<?xml version='1.0' encoding='windows-1251'?>\xE9\n").expect("the file opens");
    note.shell.context.update(|app| SystemEncoding::set(app, TextEncoding::of_code_page(1252)));

    // Act
    let is_asked = note.is_asked();
    let question = question_state(&note.shell.context).to_string();

    // Assert
    assert!(is_asked && question.contains("?>\u{439}"), "{question}");
}
