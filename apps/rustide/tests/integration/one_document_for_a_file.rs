//! Integration tests for opening the same file under two spellings of its path in the [`Workbench`]: it is one document, as two would overwrite each other when
//! they are saved (the edge cases of specs/shell/changes-outside.md).

use std::{
    error::Error,
    fs,
    path::{Component, MAIN_SEPARATOR, Path, PathBuf},
    time::Duration,
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{AutomationResponse, RunOutcome};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, ErrorListService, LanguageHost, OutputService};
use rustide_workspace::{
    EntryPlace, ErrorListEntry, FilePlace, OutputEntry, OutputMessage, Severity,
    fixtures::{FakeHostProgram, FakeLanguageHost},
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::workbench::{git_that_reads_nothing, open_solution_as_a_person, read_state, run_command, tree_row_key, wait_until_loaded};

/// What the files hold at first.
const ORIGINAL: &str = "one\ntwo\n";

/// What the tests type.
const TYPED: &str = "typed ";

/// The files beside the folder of the solution, which the solution, or a project in it, reaches with `..`.
const LINKED_FILES: [&str; 2] = ["notes.txt", "Shared.cs"];

/// A workbench with the solution `Work/Shop.slnx`. The solution holds `Shared/notes.txt`, and its project holds `Shared/Shared.cs` as a linked file.
struct LinkedFiles {
    /// The application.
    context: TestAppContext,
    /// The folder of everything, spelled as the system does; removed when this is dropped.
    folder: TempDir,
    /// What the application shows.
    _workbench: Workbench,
    /// The program that reports the project.
    _host: FakeHostProgram,
    /// The host that language services would talk to.
    _language_host: FakeLanguageHost,
}

/// A way to open the file `Shared/<name>`, which the last argument names.
type WayToOpen = (&'static str, fn(&LinkedFiles, &str));

/// Every way to open a file, with every way to spell a path that means the same without a look at the disk.
const WAYS_TO_OPEN: [WayToOpen; 8] = [
    ("the Solution Explorer", LinkedFiles::open_in_the_explorer),
    ("its plain path", |files, name| files.open_file(&files.plain(name))),
    ("a path with ..", |files, name| files.open_file(&files.through_parent(name))),
    ("a path with . and //", |files, name| {
        let separator = MAIN_SEPARATOR;
        files.open_file(&format!("{}{separator}.{separator}Shared{separator}{separator}{name}", files.folder.path().display()));
    }),
    ("a path with the other slash", |files, name| {
        let plain = files.plain(name);
        files.open_file(&if cfg!(windows) { plain.replace('\\', "/") } else { plain });
    }),
    ("an entry of the Error List with ..", |files, name| files.go(name, "error-list.open-entry")),
    ("a message of the output with ..", |files, name| files.go(name, "output.go-to-message")),
    ("a path in other letters", |files, name| {
        let plain = files.plain(name);
        files.open_file(&if files.does_disk_ignore_case() { plain.to_uppercase() } else { plain });
    }),
];

impl LinkedFiles {
    /// Writes the files, and opens the solution in a new workbench by `solution_path`, which is joined to the folder of everything.
    ///
    /// # Errors
    ///
    /// Returns why the files could not be written or the workbench not be made.
    fn open(solution_path: &str) -> Result<Self, Box<dyn Error>> {
        let folder = tempfile::tempdir()?;
        for name in ["Work", "Shared"] {
            fs::create_dir_all(folder.path().join(name))?;
        }
        for name in LINKED_FILES {
            fs::write(folder.path().join("Shared").join(name), ORIGINAL)?;
        }
        let work = folder.path().join("Work");
        let project = work.join("Shop.csproj");
        fs::write(&project, "<Project />")?;
        let listed = "<Folder Name=\"/docs/\"><File Path=\"../Shared/notes.txt\" /></Folder>";
        fs::write(work.join("Shop.slnx"), format!("<Solution>{listed}<Project Path=\"Shop.csproj\" /></Solution>\n"))?;
        let linked = work.join("..").join("Shared").join("Shared.cs");
        let host = FakeHostProgram::reporting(&[(&project, vec![&linked])])?;
        let language_host = FakeLanguageHost::default();
        let context = TestAppContext::single();
        let workbench = context.update(|app| Workbench::create_with_git(app, host.launch_options(), git_that_reads_nothing()))?;
        context.update(|app| LanguageHost::set(app, language_host.client()));
        let spelled = solution_path.split('/').fold(folder.path().to_path_buf(), |path, part| path.join(part));
        let opened = open_solution_as_a_person(&context, &spelled);
        if opened != CommandOutcome::Completed {
            return Err(format!("the solution did not open: {opened:?}").into());
        }
        wait_until_loaded(&context, &workbench);
        let files = Self { context, folder, _workbench: workbench, _host: host, _language_host: language_host };
        files.report_places()?;
        files.expand_everything();
        Ok(files)
    }

    /// Makes an entry of the Error List and a message for each of [`LINKED_FILES`], whose paths go through `..`, as those of a compiler can.
    ///
    /// # Errors
    ///
    /// Returns the name that is taken.
    fn report_places(&self) -> Result<(), &'static str> {
        let (output, source) =
            self.context.update(|app| Ok::<_, &'static str>((OutputService::register(app, "Test")?, ErrorListService::source(app, "Test")?)))?;
        for name in LINKED_FILES {
            let path = PathBuf::from(self.through_parent(name));
            let place = FilePlace { path: path.clone(), line: 1, column: None };
            let message = OutputMessage { severity: Severity::Error, place: Some(place) };
            output.append([OutputEntry { text: name.to_owned(), project_number: None, message: Some(message) }]);
            source.add(ErrorListEntry {
                severity: Severity::Error,
                code: None,
                description: name.to_owned(),
                project: None,
                place: Some(EntryPlace { path, start: None, end: None }),
                tool: None,
                help_address: None,
            });
        }
        source.publish();
        self.settle();
        run_command(&self.context, "output.select-source", &[("name", "Test")]);
        Ok(())
    }

    /// Expands every row of the Solution Explorer.
    fn expand_everything(&self) {
        for text in ["docs", "Shop"] {
            let key = tree_row_key(&read_state(&self.context, "solution-explorer.tree"), text);
            run_command(&self.context, "solution-explorer.expand-node", &[("node", &key)]);
        }
    }

    /// Lets work that waits for a moment be done.
    fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(1));
        self.context.run_until_parked();
    }

    /// Returns the plain path of the shared file `name`.
    fn plain(&self, name: &str) -> String {
        self.folder.path().join("Shared").join(name).display().to_string()
    }

    /// Returns the path of the shared file `name` from the folder of the solution.
    fn through_parent(&self, name: &str) -> String {
        self.folder.path().join("Work").join("..").join("Shared").join(name).display().to_string()
    }

    /// Returns whether the disk with the files finds a file by its name in other letters.
    fn does_disk_ignore_case(&self) -> bool {
        self.folder.path().join("SHARED").join("NOTES.TXT").exists()
    }

    /// Opens the file at `path`, as an agent does, and Open File.
    fn open_file(&self, path: &str) {
        let response = run_command(&self.context, "file.open-file", &[("path", path)]);
        assert!(matches!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "{path}: {response:?}");
    }

    /// Opens the shared file `name` from its row in the Solution Explorer.
    fn open_in_the_explorer(&self, name: &str) {
        let key = tree_row_key(&read_state(&self.context, "solution-explorer.tree"), name);
        let response = run_command(&self.context, "solution-explorer.open", &[("node", &key)]);
        assert!(matches!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "{name}: {response:?}");
    }

    /// Goes to the place in the shared file `name` with `command`, that of the Error List or that of the output.
    fn go(&self, name: &str, command: &str) {
        let (state, list, text, argument) = if command == "output.go-to-message" {
            ("output.text", "lines", "text", "line")
        } else {
            ("error-list.entries", "entries", "description", "entry")
        };
        let all = read_state(&self.context, state).get(list).and_then(Value::as_array).cloned().unwrap_or_default();
        let index = all.iter().position(|each| each.get(text) == Some(&json!(name))).unwrap_or(usize::MAX);
        let value =
            if argument == "line" { index.to_string() } else { all.get(index).and_then(|entry| entry.get("id")).map_or_else(String::new, Value::to_string) };
        let response = run_command(&self.context, command, &[(argument, &value)]);
        assert!(matches!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "{name}: {response:?}");
    }

    /// Returns the open documents, as the state shows them.
    fn documents(&self) -> Vec<Value> {
        read_state(&self.context, "shell.documents").get("documents").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Closes the active document without saving it.
    fn close_without_saving(&self) {
        self.run_as_a_person("window.close-document", &CommandArguments::default());
        let question = read_state(&self.context, "shell.question").get("id").map_or_else(String::new, Value::to_string);
        self.run_as_a_person("window.answer-question", &CommandArguments::default().with("question", question).with("answer", "dont-save"));
    }

    /// Runs the command `id` as a person does, who needs no permission to lose what was typed.
    fn run_as_a_person(&self, id: &'static str, arguments: &CommandArguments) {
        self.context.update(|app| CommandDispatcher::run(CommandId::new(id), arguments, app));
        self.context.run_until_parked();
    }
}

/// Returns the path and the text of `document`.
fn path_and_text(document: &Value) -> (PathBuf, String) {
    let text = |pointer: &str| document.pointer(pointer).and_then(Value::as_str).unwrap_or_default().to_owned();
    (PathBuf::from(text("/path")), text("/state/text"))
}

/// The edge case of the same file under two paths: however the file was opened first and however it is opened again, there is one document, which keeps what
/// was typed, and its path, which its tab shows, has no `..`.
#[test]
fn open_when_the_file_is_open_under_another_spelling_should_go_to_the_open_document() {
    let files = LinkedFiles::open("Work/Shop.slnx").expect("the workbench can be created");
    for name in LINKED_FILES {
        for (first_name, open_first) in WAYS_TO_OPEN {
            // Arrange
            open_first(&files, name);
            run_command(&files.context, "editor.insert-text", &[("text", TYPED)]);

            for (second_name, open_second) in WAYS_TO_OPEN {
                // Act
                open_second(&files, name);

                // Assert
                let case = format!("{name}: first by {first_name}, then by {second_name}");
                let documents = files.documents();
                let opened: Vec<(PathBuf, String)> = documents.iter().map(path_and_text).collect();
                let [(path, text)] = opened.as_slice() else { panic!("{case}: there is not one document, but {opened:?}") };
                assert_eq!(text, &format!("{TYPED}{ORIGINAL}"), "{case}");
                assert!(!path.components().any(|component| component == Component::ParentDir), "{case}: {}", path.display());
            }
            files.close_without_saving();
            assert_eq!(files.documents(), Vec::<Value>::new(), "{name}, opened by {first_name}, did not close");
        }
    }
}

/// The harm that two documents do: what was typed in one is written, and opening the file again by another path does not bring back, or write, the old text.
#[test]
fn save_all_when_the_file_was_opened_by_two_paths_should_write_everything_that_was_typed() {
    // Arrange
    let files = LinkedFiles::open("Work/Shop.slnx").expect("the workbench can be created");
    files.open_in_the_explorer("notes.txt");
    run_command(&files.context, "editor.insert-text", &[("text", "first ")]);
    files.open_file(&files.plain("notes.txt"));
    run_command(&files.context, "editor.insert-text", &[("text", "second ")]);
    files.context.executor().allow_parking();

    // Act
    run_command(&files.context, "file.save-all", &[]);
    files.settle();

    // Assert
    let written = fs::read_to_string(files.plain("notes.txt")).expect("the file can be read");
    assert!(written.contains("first ") && written.contains("second ") && written.ends_with(ORIGINAL), "written: {written:?}");
}

/// The command line and File > Open name the solution by a path of their own, which the files that it lists are found by.
#[test]
fn open_when_the_solution_was_opened_by_a_path_with_parent_folders_should_open_one_document() {
    // Arrange
    let files = LinkedFiles::open("Shared/../Work/./Shop.slnx").expect("the workbench can be created");

    // Act
    files.open_in_the_explorer("notes.txt");
    files.open_file(&files.plain("notes.txt"));

    // Assert
    let opened: Vec<PathBuf> = files.documents().iter().map(|document| path_and_text(document).0).collect();
    assert_eq!(opened, [PathBuf::from(files.plain("notes.txt"))]);
}

/// An agent, or a menu, names an open document by its path: every spelling of it means that document.
#[test]
fn run_when_an_open_document_is_named_by_another_spelling_should_act_on_it() {
    // Arrange
    let files = LinkedFiles::open("Work/Shop.slnx").expect("the workbench can be created");
    files.open_file(&files.plain("notes.txt"));
    files.open_file(&files.plain("Shared.cs"));
    let other_spelling = files.through_parent("notes.txt");

    // Act
    run_command(&files.context, "window.activate-document", &[("path", &other_spelling)]);
    let active = read_state(&files.context, "shell.documents").get("active").cloned();
    run_command(&files.context, "window.close-document", &[("path", &other_spelling)]);

    // Assert
    assert_eq!(active, Some(json!(files.plain("notes.txt"))));
    let left: Vec<PathBuf> = files.documents().iter().map(|document| path_and_text(document).0).collect();
    assert_eq!(left, [PathBuf::from(files.plain("Shared.cs"))]);
}

/// Where the disk tells upper from lower case, two names are two files, and so two documents. Where it does not, they are one.
#[test]
fn open_when_the_names_differ_in_case_only_should_open_what_the_disk_holds() {
    // Arrange
    let files = LinkedFiles::open("Work/Shop.slnx").expect("the workbench can be created");
    let is_one_file = files.does_disk_ignore_case();
    let other = Path::new(&files.plain("notes.txt")).with_file_name("NOTES.txt");
    if !is_one_file {
        fs::write(&other, "another file").expect("the file can be written");
    }

    // Act
    files.open_file(&files.plain("notes.txt"));
    files.open_file(&other.display().to_string());

    // Assert
    assert_eq!(files.documents().len(), if is_one_file { 1 } else { 2 });
}
