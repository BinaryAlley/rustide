//! Hostile-input tests for what agents have written before the session in which a solution is opened (specs/options/mcp-page.md, MCPOPTIONS-067): Rustide notes
//! it in its private folder, and what it would evaluate by itself waits for a person as within one session (MCPOPTIONS-065). Each [`Session`] is a Rustide of
//! its own, so dropping one and starting another is a restart. How the notes are written is not said here: a test only sees which files appear.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_host_protocol::MessageToHost;
use rustide_text::{ByteOffset, LineIndex, TextEncoding, TextPosition};
use rustide_user_interface::{
    AgentFolders, CommandDispatcher, Evaluations, FolderPlace, LanguageHost, OPEN_SOLUTIONS, OpenSolutionSaves, SolutionState, StatusMessage,
    fixtures::{expect_other_threads, switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::{
    EvaluationWork,
    fixtures::{FakeLanguageHost, SampleSolutionFolder, SolutionOnDisk},
};

use crate::{fake_document_view::report_insertion, file_command_shell::FileCommandShell};

/// An agent that was given no folder of its own.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// What the status bar says while Rustide waits for a person (MCPOPTIONS-065).
const WAITING: &str = "Rustide has not read the projects again, because an AI agent changed files that they are built from. Build the solution or open it \
                       again to go on.";

/// What an agent is told when its write cannot be noted.
const NOT_NOTED: &str = "Rustide could not note that an AI agent changes files that the projects are built from.";

/// The solution that is open while something is written.
const SHOP: &str = "Shop/Shop.slnx";

/// A solution with a project whose files nobody knows, because there is no language host that could read it.
const WITH_PROJECT: &str = "Shop/WithProject.slnx";

/// A file that the build reads because of its name.
const BUILD_FILE: &str = "Shop/Shared.props";

/// What the build file holds before anybody changes it.
const OLD_TEXT: &str = "<Project />\n";

/// The folder around the one of the notes, seen from the folder of all files.
const COMPUTER: &str = "Computer";

/// What became of opening a solution.
#[derive(Debug, PartialEq, Eq)]
enum Opening {
    /// It is open.
    Loaded,
    /// Nothing was opened, and the status bar has [`WAITING`].
    Waits,
}

/// A Rustide that a test starts and, by dropping it, ends.
struct Session {
    /// Its shell.
    shell: FileCommandShell,
}

impl Session {
    /// Starts a Rustide whose private folder is `private_folder`, or that knows of none.
    #[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that needs it")]
    fn start(private_folder: Option<PathBuf>) -> Self {
        let shell = FileCommandShell::new().expect("the shell can be set up");
        expect_other_threads(&shell.context);
        shell.context.update(|app| {
            SolutionState::start(app, private_folder);
            switch_mcp(app, true);
        });
        shell.context.run_until_parked();
        Self { shell }
    }

    /// Starts a Rustide with the private folder of `files` and has a person open the solution `name`.
    fn of_a_person(files: &SolutionOnDisk, name: &str) -> Self {
        let session = Self::start(Some(files.key_folder()));
        assert_eq!(session.open(CommandOrigin::User, &files.path(name)), Opening::Loaded, "a person can always open {name}");
        session
    }

    /// Does `work` on behalf of `origin`.
    fn run_for<T>(&self, origin: CommandOrigin, work: impl FnOnce(&mut App) -> T) -> T {
        self.shell.context.update(|app| CommandDispatcher::run_for(app, origin, work))
    }

    /// Has `origin` open the solution at `path`, and waits until it is open or Rustide says that it waits.
    fn open(&self, origin: CommandOrigin, path: &Path) -> Opening {
        let (solution, context) = (&self.shell.solution, &self.shell.context);
        let (signal, ended) = async_channel::bounded::<()>(1);
        let [by_solution, by_status] = [signal.clone(), signal];
        let _subscriptions = context.update(|app| {
            let loaded = app.observe(solution, move |service, observer_app| {
                let current = service.read(observer_app);
                if current.session().is_some() && !current.is_loading() {
                    by_solution.close();
                }
            });
            let refused = app.observe_global::<StatusMessage>(move |observer_app| {
                if StatusMessage::text(observer_app).as_ref() == WAITING {
                    by_status.close();
                }
            });
            StatusMessage::set(app, "");
            (loaded, refused)
        });
        self.run_for(origin, |app| solution.update(app, |service, service_context| service.open(path.to_path_buf(), service_context)));
        context.executor().allow_parking();
        let _closed = context.foreground_executor().block_test(ended.recv());
        context.run_until_parked();
        let opened = context.read(|app| solution.read(app).session().and_then(|session| fs::canonicalize(session.solution().path()).ok()));
        if opened.is_some() && opened == fs::canonicalize(path).ok() { Opening::Loaded } else { Opening::Waits }
    }

    /// Has `origin` write `text` into the file at `path`, as replacing in files does it.
    ///
    /// # Errors
    ///
    /// Returns what whoever wants it is told.
    fn write(&self, origin: CommandOrigin, path: &Path, text: &str) -> Result<(), String> {
        let saves = self.run_for(origin, OpenSolutionSaves::now);
        let written = saves.write(path, text, TextEncoding::Utf8).map_err(|error| error.to_string());
        self.shell.context.run_until_parked();
        written
    }

    /// Opens the document at `path`, has `editor` type into it and `saver` save it, and returns how often it was saved then.
    #[expect(clippy::expect_used, reason = "a document that cannot be opened must fail the test that needs it")]
    fn edit_and_save(&self, path: &Path, editor: CommandOrigin, saver: CommandOrigin) -> usize {
        self.shell.run("file.open-file", &[("path", &path.to_string_lossy())]);
        self.run_for(editor, |app| report_insertion(app, path, TextPosition::new(LineIndex::new(0), ByteOffset::new(0)), "\n"));
        self.shell.change(path);
        let entry = self.shell.context.read(|app| self.shell.documents.read(app).find(path).cloned()).expect("the document is open");
        let saving = self.run_for(saver, |app| entry.save(app));
        self.shell.context.executor().allow_parking();
        let _saved = self.shell.context.foreground_executor().block_test(saving);
        self.shell.context.run_until_parked();
        self.shell.changes_and_saves(path).map_or_default(|(_, saves)| saves)
    }
}

/// Returns the files of these tests: solutions in one folder, around it, below it and elsewhere, and [`BUILD_FILE`].
fn files_with_solutions() -> SolutionOnDisk {
    let files = SolutionOnDisk::new();
    for name in [SHOP, "Shop/Second.slnx", "Shop/Inner/Inner.slnx", "Outer.slnx", "Other/Other.slnx"] {
        files.write(name, "<Solution />");
    }
    files.write(WITH_PROJECT, "<Solution><Project Path=\"App/App.csproj\" /></Solution>");
    files.write("Shop/App/App.csproj", OLD_TEXT);
    files.write(BUILD_FILE, OLD_TEXT);
    files
}

/// Returns the files of [`files_with_solutions`] after a session in which a person had [`SHOP`] open and an agent wrote [`BUILD_FILE`].
#[expect(clippy::expect_used, reason = "an agent that cannot write must fail the test that needs what it wrote")]
fn files_after_an_agent() -> SolutionOnDisk {
    let files = files_with_solutions();
    Session::of_a_person(&files, SHOP).write(AGENT, &files.path(BUILD_FILE), "<Project></Project>\n").expect("the agent can write");
    files
}

/// Returns what becomes of opening the solution `name` of `files` when `origin` does it in a session of its own.
fn opened_later(files: &SolutionOnDisk, origin: CommandOrigin, name: &str) -> Opening {
    Session::start(Some(files.key_folder())).open(origin, &files.path(name))
}

/// Returns the names of the files with notes in the private folder of `files`, which are all that are there but the secret.
fn notes(files: &SolutionOnDisk) -> Vec<String> {
    let everything = files.everything_below(COMPUTER).into_iter();
    everything.filter(|(name, content)| content.is_some() && !name.ends_with("solution-folder.key")).map(|(name, _)| name).collect()
}

/// Covers MCPOPTIONS-067, "What it does" and "When it ends": what Rustide opens by itself waits in every later session, until a person opens the solution. That
/// an agent opens it with Open Solutions does not end it.
#[test]
fn open_when_an_agent_wrote_a_build_file_in_an_earlier_session_should_wait_until_a_person_opened_it() {
    // Arrange
    let files = files_after_an_agent();
    let connection = AgentConnectionId::new(1);

    // Act
    let at_first = [(); 2].map(|()| opened_later(&files, CommandOrigin::Rustide, SHOP));
    let trusted = Session::start(Some(files.key_folder()));
    trusted.shell.context.update(|app| {
        switch_agent_permissions_on(app, &[OPEN_SOLUTIONS.name]);
        AgentFolders::give(app, connection, vec![FolderPlace::new(files.solution_folder())]);
    });
    let by_an_agent = trusted.open(CommandOrigin::Agent(Some(connection)), &files.path(SHOP));
    drop(trusted);
    let after_the_agent = opened_later(&files, CommandOrigin::Rustide, SHOP);
    let by_a_person = opened_later(&files, CommandOrigin::User, SHOP);
    let after_the_person = opened_later(&files, CommandOrigin::Rustide, SHOP);

    // Assert
    assert_eq!(at_first, [Opening::Waits, Opening::Waits], "looking at the notes does not end them");
    assert_eq!((by_an_agent, after_the_agent), (Opening::Loaded, Opening::Waits), "with Open Solutions the agent goes on, and the notes stay");
    assert_eq!((by_a_person, after_the_person), (Opening::Loaded, Opening::Loaded), "a person has accepted what is there");
}

/// Covers MCPOPTIONS-067, "Which files": what a person or Rustide has written, and a file that no build reads, keep nothing from being opened.
#[test]
fn open_when_nothing_that_counts_was_written_by_an_agent_should_load() {
    for (writer, name) in [(CommandOrigin::User, BUILD_FILE), (CommandOrigin::Rustide, BUILD_FILE), (AGENT, "Shop/notes.md")] {
        // Arrange
        let files = files_with_solutions();
        let written = Session::of_a_person(&files, SHOP).write(writer, &files.path(name), "text\n");

        // Act
        let opening = opened_later(&files, CommandOrigin::Rustide, SHOP);

        // Assert
        assert_eq!((written, opening), (Ok(()), Opening::Loaded), "case: {name}, written by {writer:?}");
    }
}

/// Covers MCPOPTIONS-067, "For which solution": the note counts for the solution that was open and for those in, above and below the folder of the file, also
/// when none was open, and for no solution elsewhere. A person who goes on with one elsewhere ends nothing here.
#[test]
fn open_when_the_file_belongs_to_several_solutions_should_wait_for_each_of_them_and_for_no_other() {
    // Arrange
    let files = files_after_an_agent();
    let without_solution = files_with_solutions();
    let written = Session::start(Some(without_solution.key_folder())).write(AGENT, &without_solution.path(BUILD_FILE), "<Project></Project>\n");
    let elsewhere = files_with_solutions();
    let written_elsewhere = Session::of_a_person(&elsewhere, "Other/Other.slnx").write(AGENT, &elsewhere.path(BUILD_FILE), "<Project></Project>\n");
    let names = [SHOP, "Shop/Second.slnx", "Shop/Inner/Inner.slnx", "Outer.slnx"];

    // Act
    let waiting = names.map(|name| (name, opened_later(&files, CommandOrigin::Rustide, name)));
    let other = opened_later(&files, CommandOrigin::Rustide, "Other/Other.slnx");
    let other_by_a_person = opened_later(&files, CommandOrigin::User, "Other/Other.slnx");
    let after_the_other = opened_later(&files, CommandOrigin::Rustide, SHOP);
    let none_was_open = opened_later(&without_solution, CommandOrigin::Rustide, SHOP);
    let another_was_open = ["Other/Other.slnx", SHOP].map(|name| opened_later(&elsewhere, CommandOrigin::Rustide, name));

    // Assert
    assert_eq!((written, written_elsewhere), (Ok(()), Ok(())));
    assert_eq!(waiting, names.map(|name| (name, Opening::Waits)));
    assert_eq!((other, other_by_a_person), (Opening::Loaded, Opening::Loaded), "a solution elsewhere is not affected");
    assert_eq!(after_the_other, Opening::Waits, "a person has gone on with another solution only");
    assert_eq!(none_was_open, Opening::Waits, "no solution was open when the file was written");
    assert_eq!(another_was_open, [Opening::Waits, Opening::Waits], "the solution that was open, and the one that the file is beside");
}

/// Covers MCPOPTIONS-067, "It does not matter by which spelling or through which link the solution is opened", for the note, for finding it and for ending it.
#[test]
fn open_when_the_solution_is_reached_by_another_spelling_should_find_and_end_the_same_notes() {
    // Arrange
    let mut spellings = vec!["Way/Shop.slnx", "Shop/Inner/../Shop.slnx"];
    if cfg!(windows) {
        spellings.push("SHOP/shop.SLNX");
    }
    for spelling in spellings {
        let [files, reversed] = [(); 2].map(|()| files_with_solutions());
        for disk in [&files, &reversed] {
            disk.link_folder("Way", "Shop");
        }
        let written = Session::of_a_person(&files, SHOP).write(AGENT, &files.path(BUILD_FILE), "<Project></Project>\n");
        let folder = spelling.rsplit_once('/').map_or_default(|(folder, _)| folder);
        let other_name = reversed.path(&format!("{folder}/Shared.props"));
        let written_there = Session::of_a_person(&reversed, spelling).write(AGENT, &other_name, "<Project></Project>\n");

        // Act
        let found = opened_later(&files, CommandOrigin::Rustide, spelling);
        let found_by_the_first_name = opened_later(&reversed, CommandOrigin::Rustide, SHOP);
        let by_a_person = opened_later(&files, CommandOrigin::User, spelling);
        let after_the_person = opened_later(&files, CommandOrigin::Rustide, SHOP);

        // Assert
        assert_eq!((written, written_there), (Ok(()), Ok(())), "case: {spelling}");
        assert_eq!((found, found_by_the_first_name), (Opening::Waits, Opening::Waits), "case: {spelling}");
        assert_eq!((by_a_person, after_the_person), (Opening::Loaded, Opening::Loaded), "case: {spelling}");
    }
}

/// Covers MCPOPTIONS-067, "Notes that cannot be read": whatever has happened to them, they count as "something was written" until a person goes on, and later
/// notes work again. Without a file nothing was written.
#[test]
fn open_when_the_notes_are_damaged_should_wait_until_a_person_opened_the_solution() {
    /// Something that makes other notes of the file at a path.
    type Damage = fn(&Path) -> io::Result<()>;
    // Arrange
    let damages: [(&str, Damage); 4] = [
        ("no text", |path| fs::write(path, [0xFF, 0x00, 0xC3, 0x28])),
        ("empty", |path| fs::write(path, "")),
        ("cut off", |path| fs::read(path).and_then(|bytes| fs::write(path, bytes.get(..bytes.len() / 2).unwrap_or_default()))),
        ("larger than 16 MiB", |path| fs::OpenOptions::new().write(true).open(path)?.set_len(17 * 1024 * 1024)),
    ];
    for (case, damage) in damages {
        let files = files_after_an_agent();
        let names = notes(&files);
        for name in &names {
            damage(&files.path(name)).expect("the notes can be damaged");
        }

        // Act
        let at_first = opened_later(&files, CommandOrigin::Rustide, SHOP);
        let by_a_person = opened_later(&files, CommandOrigin::User, SHOP);
        let after_the_person = opened_later(&files, CommandOrigin::Rustide, SHOP);
        let written_again = Session::of_a_person(&files, SHOP).write(AGENT, &files.path(BUILD_FILE), "<Project>  </Project>\n");
        let noted_again = opened_later(&files, CommandOrigin::Rustide, SHOP);

        // Assert
        assert!(!names.is_empty(), "case: {case}: nothing was noted in the private folder");
        assert_eq!(at_first, Opening::Waits, "case: {case}");
        assert_eq!((by_a_person, after_the_person), (Opening::Loaded, Opening::Loaded), "case: {case}");
        assert_eq!((written_again, noted_again), (Ok(()), Opening::Waits), "case: {case}: notes work again");
    }
}

/// Covers MCPOPTIONS-067, "When there is no file, nothing was written", and its limit: whoever deletes the private folder has forgotten the notes.
#[test]
fn open_when_the_private_folder_was_deleted_should_load() {
    // Arrange
    let files = files_after_an_agent();
    let names = notes(&files);
    if files.path(COMPUTER).exists() {
        fs::remove_dir_all(files.path(COMPUTER)).expect("the folder can be deleted");
    }

    // Act
    let opening = opened_later(&files, CommandOrigin::Rustide, SHOP);

    // Assert
    assert!(!names.is_empty(), "nothing was noted in the private folder");
    assert_eq!(opening, Opening::Loaded);
}

/// Covers MCPOPTIONS-067, "Nothing else ends it": the file was deleted since, or somebody has put its old text back.
#[test]
fn open_when_the_file_is_gone_or_as_it_was_should_still_wait() {
    for is_deleted in [true, false] {
        // Arrange
        let files = files_after_an_agent();
        let path = files.path(BUILD_FILE);
        if is_deleted { fs::remove_file(&path) } else { fs::write(&path, OLD_TEXT) }.expect("the file can be changed");

        // Act
        let opening = opened_later(&files, CommandOrigin::Rustide, SHOP);

        // Assert
        assert_eq!(opening, Opening::Waits, "deleted: {is_deleted}");
    }
}

/// Covers MCPOPTIONS-067, "The note is on the disk before the writing begins": what the disk holds right before the new text is put in place is what a crash
/// leaves, and a Rustide that starts with it waits, although the file was never written.
#[test]
fn open_when_the_session_crashed_right_before_the_file_was_written_should_wait() {
    // Arrange
    let files = files_with_solutions();
    let session = Session::of_a_person(&files, SHOP);
    let path = files.path("Shop/New.props");
    let saves = session.run_for(AGENT, OpenSolutionSaves::now);
    let crash = |_: bool| {
        for (name, content) in files.everything_below(COMPUTER) {
            if let Some(bytes) = content {
                files.write(&name.replacen(COMPUTER, "Crashed", 1), bytes);
            }
        }
        Err("the session crashed".to_owned())
    };

    // Act
    let result = saves.save_if_allowed(&path, ("<Project />", TextEncoding::Utf8), &[], &crash);
    drop(session);
    let opening = Session::start(Some(files.path("Crashed/Rustide"))).open(CommandOrigin::Rustide, &files.path(SHOP));

    // Assert
    assert!(result.is_err() && !path.exists(), "{result:?}");
    assert_eq!(opening, Opening::Waits);
}

/// Covers MCPOPTIONS-067, "Notes that cannot be written": an agent's write of a file that counts fails before it begins, where the private folder cannot be
/// made and where there is none. Other files, and those that a person writes, are written.
#[test]
fn write_when_it_cannot_be_noted_should_fail_only_for_an_agent_and_a_file_that_counts() {
    for has_folder in [true, false] {
        // Arrange
        let files = files_with_solutions();
        files.write(COMPUTER, "a file where the folder should be");
        let session = Session::start(has_folder.then(|| files.key_folder()));
        let opening = session.open(CommandOrigin::User, &files.path(SHOP));
        let new_file = files.path("Shop/New.targets");

        // Act
        let changed = session.write(AGENT, &files.path(BUILD_FILE), "<Project></Project>\n");
        let created = session.write(AGENT, &new_file, "<Project />\n");
        let text = fs::read_to_string(files.path(BUILD_FILE)).unwrap_or_default();
        let was_created = new_file.exists();
        let harmless = session.write(AGENT, &files.path("Shop/notes.md"), "text\n");
        let by_a_person = session.write(CommandOrigin::User, &files.path(BUILD_FILE), "<Project></Project>\n");

        // Assert
        assert_eq!(opening, Opening::Loaded, "a private folder: {has_folder}");
        for refused in [changed, created] {
            assert!(refused.as_ref().is_err_and(|reason| reason.contains(NOT_NOTED)), "a private folder: {has_folder}: {refused:?}");
        }
        assert_eq!((text.as_str(), was_created), (OLD_TEXT, false), "a private folder: {has_folder}: something was written");
        assert_eq!((harmless, by_a_person), (Ok(()), Ok(())), "a private folder: {has_folder}");
    }
}

/// Covers MCPOPTIONS-067 for documents: the text of an agent is noted also when a person saves it, and what only a person has typed is not.
#[test]
fn save_when_a_document_holds_text_of_an_agent_should_be_noted_whoever_saves_it() {
    for (editor, saver, expected) in [
        (AGENT, CommandOrigin::User, Opening::Waits),
        (CommandOrigin::User, AGENT, Opening::Waits),
        (CommandOrigin::User, CommandOrigin::User, Opening::Loaded),
    ] {
        // Arrange
        let files = files_with_solutions();
        let path = files.write("Shop/Shared.txt", "text\n");
        let session = Session::of_a_person(&files, WITH_PROJECT);

        // Act
        let save_count = session.edit_and_save(&path, editor, saver);
        drop(session);
        let opening = opened_later(&files, CommandOrigin::Rustide, WITH_PROJECT);

        // Assert
        assert_eq!((save_count, opening), (1, expected), "case: typed by {editor:?}, saved by {saver:?}");
    }
}

/// Covers MCPOPTIONS-067, "A person's save never fails for this": where nothing can be noted, a person saves the text of an agent, and an agent does not.
#[test]
fn save_when_a_document_holds_text_of_an_agent_and_cannot_be_noted_should_fail_only_for_an_agent() {
    for (saver, expected) in [(CommandOrigin::User, 1), (AGENT, 0)] {
        // Arrange
        let files = files_with_solutions();
        files.write(COMPUTER, "a file where the folder should be");
        let path = files.write("Shop/Shared.txt", "text\n");
        let session = Session::of_a_person(&files, WITH_PROJECT);

        // Act
        let save_count = session.edit_and_save(&path, AGENT, saver);

        // Assert
        assert_eq!(save_count, expected, "saved by {saver:?}");
    }
}

/// Covers MCPOPTIONS-067, "One that counts only because nobody knows yet what the projects read": such a file is noted, and the note goes once it is known that
/// no project reads the file. So an agent gains nothing by writing before the projects were read.
#[test]
fn open_when_the_file_was_written_before_the_projects_were_read_should_wait_only_if_they_never_were() {
    for (are_read, expected) in [(false, Opening::Waits), (true, Opening::Loaded)] {
        // Arrange
        let sample = SampleSolutionFolder::new(0).expect("the files can be written");
        let private = tempfile::tempdir().expect("a temporary folder can be created");
        let session = Session::start(Some(private.path().join("Rustide")));
        session.run_for(CommandOrigin::User, |app| {
            session.shell.solution.update(app, |service, context| service.open_load(sample.load(), context));
        });
        sample.read_solution();
        session.shell.context.run_until_parked();

        // Act
        let written = session.write(AGENT, &sample.path("readme.md"), "# Changed\n");
        if are_read {
            for project in ["Sample.Library", "Sample.Listing", "Sample.Standard"] {
                sample.evaluate_project(project);
            }
        }
        session.shell.context.run_until_parked();
        drop(session);
        let opening = Session::start(Some(private.path().join("Rustide"))).open(CommandOrigin::Rustide, &sample.path("SampleSolution.slnx"));

        // Assert
        assert_eq!((written, opening), (Ok(()), expected), "the projects were read: {are_read}");
    }
}

/// Covers MCPOPTIONS-067, "Several Rustides": two sessions at once lose no note of each other, and a person who goes on in one of them ends what an agent has
/// written in the other.
#[test]
fn open_when_two_sessions_have_written_should_know_of_both_until_a_person_goes_on_in_either() {
    // Arrange
    let files = files_with_solutions();
    let [first, second] = [SHOP, "Other/Other.slnx"].map(|name| Session::of_a_person(&files, name));

    // Act
    let written = [
        first.write(AGENT, &files.path(BUILD_FILE), "<Project></Project>\n"),
        second.write(AGENT, &files.path("Other/Shared.props"), "<Project />\n"),
        first.write(AGENT, &files.path("Shop/Another.props"), "<Project />\n"),
    ];
    let both = [SHOP, "Other/Other.slnx"].map(|name| opened_later(&files, CommandOrigin::Rustide, name));
    let by_a_person = second.open(CommandOrigin::User, &files.path(SHOP));
    let afterwards = [SHOP, "Other/Other.slnx"].map(|name| opened_later(&files, CommandOrigin::Rustide, name));

    // Assert
    assert_eq!(written, [Ok(()), Ok(()), Ok(())]);
    assert_eq!(both, [Opening::Waits, Opening::Waits]);
    assert_eq!((by_a_person, afterwards), (Opening::Loaded, [Opening::Loaded, Opening::Waits]));
}

/// Covers MCPOPTIONS-067, "What is being written at that moment stays noted, also when another Rustide writes it": a person goes on in one Rustide while the
/// file of an agent in another one is about to be put in place, which the person has not seen.
#[test]
fn open_when_a_person_went_on_while_another_session_was_writing_should_wait() {
    // Arrange
    let files = files_with_solutions();
    let [writing, of_a_person] = [(); 2].map(|()| Session::of_a_person(&files, SHOP));
    let saves = writing.run_for(AGENT, OpenSolutionSaves::now);
    let go_on = |_: bool| {
        assert_eq!(of_a_person.open(CommandOrigin::User, &files.path(SHOP)), Opening::Loaded);
        Ok(())
    };

    // Act
    let result = saves.save_if_allowed(&files.path("Shop/New.props"), ("<Project />", TextEncoding::Utf8), &[], &go_on);
    drop((saves, writing, of_a_person));
    let opening = opened_later(&files, CommandOrigin::Rustide, SHOP);

    // Assert
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(opening, Opening::Waits);
}

/// Covers MCPOPTIONS-067, "Before Rustide evaluates something by itself, it looks at them again": what an agent writes in a session without a window keeps the
/// Rustide with a window, in which the same solution is open, from reading the project by itself.
#[test]
fn add_items_when_an_agent_of_another_session_has_written_a_project_file_should_wait() {
    // Arrange
    let sample = SampleSolutionFolder::new(0).expect("the files can be written");
    let private = tempfile::tempdir().expect("a temporary folder can be created");
    let host = FakeLanguageHost::default();
    let [first, second] = [(); 2].map(|()| Session::start(Some(private.path().join("Rustide"))));
    first.run_for(CommandOrigin::User, |app| {
        LanguageHost::set(app, host.client());
        first.shell.solution.update(app, |service, context| service.open_load(sample.load(), context));
    });
    sample.finish_everything();
    first.shell.context.run_until_parked();
    let opening = second.open(CommandOrigin::User, &sample.path("SampleSolution.slnx"));
    let written = second.write(AGENT, &sample.project_path("Sample.Library"), "<Project Sdk=\"Microsoft.NET.Sdk\"></Project>\n");
    let added = sample.path("Sample.Library/Order.cs");
    fs::write(&added, "").expect("the file can be written");

    // Act
    first.run_for(CommandOrigin::Rustide, |app| {
        first.shell.solution.update(app, |service, context| service.add_items(&[added], &[], context));
    });
    first.shell.context.run_until_parked();

    // Assert
    assert_eq!((opening, written), (Opening::Loaded, Ok(())));
    assert_eq!(first.shell.status(), WAITING);
    assert!(host.try_next_start().is_none(), "a language host was started for what the agent has written");
}

/// Covers MCPOPTIONS-065 and MCPOPTIONS-067: loading the solution again for the language services waits too, when an agent of another session has written, and
/// is made up for once a person goes on.
#[test]
fn change_references_when_an_agent_of_another_session_has_written_should_load_the_solution_once_a_person_goes_on() {
    // Arrange
    let sample = SampleSolutionFolder::new(0).expect("the files can be written");
    let private = tempfile::tempdir().expect("a temporary folder can be created");
    let fake_host = FakeLanguageHost::default();
    let client = fake_host.client();
    let [first, second] = [(); 2].map(|()| Session::start(Some(private.path().join("Rustide"))));
    let mut host = fake_host.start_with_workspace(&client).expect("the host starts");
    first.run_for(CommandOrigin::User, |app| {
        LanguageHost::set(app, client.clone());
        first.shell.solution.update(app, |service, context| service.open_load(sample.load(), context));
    });
    sample.finish_everything();
    first.shell.context.run_until_parked();
    second.open(CommandOrigin::User, &sample.path("SampleSolution.slnx"));
    let library = sample.project_path("Sample.Library");
    second.write(AGENT, &library, "<Project Sdk=\"Microsoft.NET.Sdk\"></Project>\n").expect("the agent can write");

    // Act
    first.run_for(CommandOrigin::Rustide, |app| {
        first.shell.solution.update(app, |service, context| service.change_references(&library, &[sample.project_path("Sample.Standard")], &[], context));
    });
    host.told_changes(&client).expect("the client's messages arrive");
    first.shell.context.run_until_parked();
    let status = first.shell.status();
    let solution = sample.path("SampleSolution.slnx").to_string_lossy().into_owned();
    let is_load = |message: &MessageToHost| matches!(message, MessageToHost::OpenWorkspaceRequest(request) if request.solution_path == solution);
    let was_loaded = host.received().iter().any(is_load);
    first.run_for(CommandOrigin::User, |app| Evaluations::clear_for(app, CommandOrigin::User, EvaluationWork::Build).map(drop)).expect("a person may build");
    first.shell.context.run_until_parked();

    // Assert
    assert_eq!((status.as_str(), was_loaded), (WAITING, false));
    assert!(host.receive_until(is_load).is_some(), "the language services stay without the solution");
}

/// Covers MCPOPTIONS-067, "The same file is noted once, however often it is written".
#[test]
fn write_when_an_agent_writes_the_same_file_again_should_not_make_the_notes_longer() {
    // Arrange
    let files = files_after_an_agent();
    let session = Session::start(Some(files.key_folder()));
    let size = || files.everything_below(COMPUTER).into_values().flatten().map(|content| content.len()).sum::<usize>();
    let write = |number: usize| session.write(AGENT, &files.path(BUILD_FILE), &format!("<Project>{number}</Project>\n"));
    let at_first: Vec<Result<(), String>> = (0..3).map(write).collect();
    let before = size();

    // Act
    let written: Vec<Result<(), String>> = (3..30).map(write).collect();

    // Assert
    assert!(at_first.iter().chain(&written).all(Result::is_ok), "{at_first:?}, {written:?}");
    assert!(before > 0, "nothing was noted in the private folder");
    assert_eq!(size(), before);
}
