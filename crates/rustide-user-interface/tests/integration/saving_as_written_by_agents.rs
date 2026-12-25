//! Integration tests for what an agent has written when a document is saved under another name (specs/options/mcp-page.md, MCPOPTIONS-061 and MCPOPTIONS-065;
//! specs/shell/file-commands.md, FILECMD-052): a file that the build reads waits for a person, and the text of an agent moves with the document.

use std::path::PathBuf;

use futures_channel::oneshot;
use gpui::{App, AppContext as _, Entity};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_text::{ByteOffset, LineIndex, TextPosition, TextSnapshot, TextVersion};
use rustide_user_interface::{CommandDispatcher, DocumentEntry, Evaluations, fixtures::switch_mcp};
use rustide_workspace::EvaluationWork;
use tempfile::TempDir;

use crate::{
    fake_document_view::{FakeDocumentView, report_insertion},
    file_command_shell::FileCommandShell,
};

/// An agent without folders of its own, which may use the folder of the solution.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// A person.
const PERSON: CommandOrigin = CommandOrigin::User;

/// A shell with an open solution that a person has let be evaluated, and MCP on.
struct SavedTexts {
    /// The shell.
    shell: FileCommandShell,
    /// The folder of the solution.
    folder: TempDir,
}

impl SavedTexts {
    /// Opens the solution.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up or the solution could not be written.
    fn new() -> Result<Self, String> {
        let shell = FileCommandShell::new()?;
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        shell.open_solution_in(folder.path())?;
        shell.context.update(|app| switch_mcp(app, true));
        let saved = Self { shell, folder };
        saved.accept();
        Ok(saved)
    }

    /// Returns the path of the file `name` in the folder of the solution.
    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Opens a document with a text for the file `name`, which need not be there.
    fn open(&self, name: &str) -> Entity<FakeDocumentView> {
        let path = self.path(name);
        let view = self.shell.context.update(|app| {
            let view = app.new(|context| FakeDocumentView {
                text: Some(TextSnapshot::new("<Project />", TextVersion::default())),
                ..FakeDocumentView::new(&path, context)
            });
            let entry = DocumentEntry::new(&view, app);
            self.shell.documents.update(app, |well, context| well.open(entry, context));
            view
        });
        self.shell.context.run_until_parked();
        view
    }

    /// Does `work` on behalf of `origin`, and lets what it started settle.
    fn run_for<T>(&self, origin: CommandOrigin, work: impl FnOnce(&mut App) -> T) -> T {
        let result = self.shell.context.update(|app| CommandDispatcher::run_for(app, origin, work));
        self.shell.context.run_until_parked();
        result
    }

    /// Puts a text into the document `view` on behalf of `origin`.
    fn edit(&self, origin: CommandOrigin, view: &Entity<FakeDocumentView>) {
        self.run_for(origin, |app| {
            let path = view.read(app).path.clone();
            report_insertion(app, &path, TextPosition::new(LineIndex::new(0), ByteOffset::new(0)), "text");
            view.update(app, |document, context| {
                document.is_dirty = true;
                context.notify();
            });
        });
    }

    /// Runs the command `id`, with the path of the file `name` when one is given, on behalf of `origin`.
    fn save(&self, origin: CommandOrigin, id: &'static str, name: Option<&str>) -> CommandOutcome {
        let arguments =
            name.map_or_else(CommandArguments::default, |given| CommandArguments::default().with("path", self.path(given).to_string_lossy().into_owned()));
        self.run_for(origin, |app| CommandDispatcher::run(CommandId::new(id), &arguments, app))
    }

    /// Lets the next save of `view` last until the returned sender is used or dropped.
    fn hold(&self, view: &Entity<FakeDocumentView>) -> oneshot::Sender<()> {
        let (opener, gate) = oneshot::channel();
        self.shell.context.update(|app| view.update(app, |document, _| document.save_gate = Some(gate)));
        opener
    }

    /// Lets the solution be evaluated as a whole for a person, which accepts everything that agents have written until now.
    fn accept(&self) {
        drop(self.run_for(PERSON, |app| Evaluations::clear(app, EvaluationWork::Build).map(drop)));
    }

    /// Returns whether Rustide waits for a person before it evaluates anything by itself.
    fn is_waiting(&self) -> bool {
        self.shell.context.update(|app| Evaluations::clear_for_rustide(app, EvaluationWork::Load).is_err())
    }

    /// Returns the path of `view`'s file.
    fn path_of(&self, view: &Entity<FakeDocumentView>) -> PathBuf {
        self.shell.context.read(|app| view.read(app).path.clone())
    }
}

/// Covers MCPOPTIONS-061 and MCPOPTIONS-065: a document that becomes a file that the build reads counts as written by an agent when an agent saves it, and when
/// a person saves a text that an agent has put into it. What only people have done does not count, and neither does a file that no build reads.
#[test]
fn save_as_when_an_agent_saves_or_has_edited_should_count_as_written_by_it() {
    let mut wrong = Vec::new();
    for (editor, saver, name, is_noted) in [
        (PERSON, AGENT, "Directory.Build.props", true),
        (AGENT, PERSON, "Directory.Build.props", true),
        (AGENT, AGENT, "Directory.Build.props", true),
        (PERSON, AGENT, "SHOP.CSPROJ", true),
        (AGENT, PERSON, "Shared.Targets", true),
        (PERSON, PERSON, "Directory.Build.props", false),
        (AGENT, AGENT, "copy.txt", false),
    ] {
        // Arrange
        let saved = SavedTexts::new().expect("the solution opens");
        let view = saved.open("a.txt");
        saved.edit(editor, &view);
        let was_waiting = saved.is_waiting();

        // Act
        let outcome = saved.save(saver, "file.save-as", Some(name));

        // Assert
        let case = format!("edited by {editor:?}, saved by {saver:?} as {name}: {outcome:?}");
        assert_eq!(saved.path_of(&view), saved.path(name), "{case}");
        assert!(!was_waiting, "{case}");
        if saved.is_waiting() != is_noted {
            wrong.push(case);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Covers MCPOPTIONS-061: a text that an agent put into the document and that was saved under the old name before is written to the new file as well, so it
/// counts when a person makes a file of it that the build reads.
#[test]
fn save_as_when_the_text_of_an_agent_was_saved_before_should_still_count() {
    // Arrange
    let saved = SavedTexts::new().expect("the solution opens");
    let view = saved.open("a.txt");
    saved.edit(AGENT, &view);
    saved.save(PERSON, "file.save", None);
    let was_waiting = saved.is_waiting();

    // Act
    let outcome = saved.save(PERSON, "file.save-as", Some("Directory.Build.props"));

    // Assert
    assert_eq!(saved.path_of(&view), saved.path("Directory.Build.props"), "{outcome:?}");
    assert_eq!((was_waiting, saved.is_waiting()), (false, true), "{outcome:?}");
}

/// Covers MCPOPTIONS-061, "from the moment the writing begins": Rustide waits while the new file is still being written.
#[test]
fn save_as_when_the_file_is_still_being_written_should_count_already() {
    for (editor, saver) in [(PERSON, AGENT), (AGENT, PERSON)] {
        // Arrange
        let saved = SavedTexts::new().expect("the solution opens");
        let view = saved.open("a.txt");
        saved.edit(editor, &view);
        let held = saved.hold(&view);

        // Act
        let outcome = saved.save(saver, "file.save-as", Some("Directory.Build.props"));

        // Assert
        let case = format!("edited by {editor:?}, saved by {saver:?}: {outcome:?}");
        assert_eq!(saved.path_of(&view), saved.path("a.txt"), "{case}: the file is still being written");
        assert!(saved.is_waiting(), "{case}");
        drop(held);
        saved.shell.context.run_until_parked();
        assert_eq!(saved.path_of(&view), saved.path("Directory.Build.props"), "{case}");
        assert!(saved.is_waiting(), "{case}: afterwards");
    }
}

/// Covers MCPOPTIONS-061 for later saves: what an agent puts into the document while the new file is being written, and afterwards, counts when a person saves
/// the document again. What a person puts into it does not.
#[test]
fn save_when_the_document_was_saved_as_another_file_should_go_on_counting_the_text_of_agents() {
    let mut wrong = Vec::new();
    for (editor, is_edited_meanwhile, is_noted) in [(AGENT, true, true), (AGENT, false, true), (PERSON, true, false), (PERSON, false, false)] {
        // Arrange
        let saved = SavedTexts::new().expect("the solution opens");
        let view = saved.open("a.txt");
        let held = saved.hold(&view);
        saved.save(PERSON, "file.save-as", Some("Directory.Build.props"));
        if is_edited_meanwhile {
            saved.edit(editor, &view);
        }
        drop(held);
        saved.shell.context.run_until_parked();
        if !is_edited_meanwhile {
            saved.edit(editor, &view);
        }
        saved.shell.context.update(|app| view.update(app, |document, _| document.is_dirty = true));
        saved.accept();
        let was_waiting = saved.is_waiting();

        // Act
        let outcome = saved.save(PERSON, "file.save", None);

        // Assert
        let case = format!("edited by {editor:?}, while it was written: {is_edited_meanwhile}, saved: {outcome:?}");
        assert_eq!(saved.path_of(&view), saved.path("Directory.Build.props"), "{case}");
        assert!(!was_waiting, "{case}");
        if saved.is_waiting() != is_noted {
            wrong.push(case);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Covers MCPOPTIONS-061 for the old file, which is as it was (FILECMD-048): the text of the agent has moved away with the document, so a person who opens the
/// old file again and saves it saves nothing of an agent.
#[test]
fn save_when_the_old_file_is_opened_again_should_not_count_the_text_that_moved_away() {
    // Arrange
    let saved = SavedTexts::new().expect("the solution opens");
    let moved = saved.open("Old.props");
    saved.edit(AGENT, &moved);
    saved.save(PERSON, "file.save-as", Some("New.props"));
    saved.accept();
    let old = saved.open("Old.props");
    saved.edit(PERSON, &old);

    // Act
    let outcome = saved.save(PERSON, "file.save", None);
    let is_waiting = saved.is_waiting();
    saved.edit(AGENT, &old);
    saved.save(PERSON, "file.save", None);

    // Assert
    assert_eq!((saved.path_of(&moved), saved.path_of(&old)), (saved.path("New.props"), saved.path("Old.props")));
    assert!(!is_waiting, "{outcome:?}");
    assert!(saved.is_waiting(), "a new text of an agent in the old file counts");
}
