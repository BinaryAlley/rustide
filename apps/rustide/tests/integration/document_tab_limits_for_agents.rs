//! Hostile-input tests for AI agents that use the menu of a document tab (specs/shell/document-well.md, DOCWELL-057 to DOCWELL-063; FILEOP-212 and FILEOP-217
//! of specs/solution-explorer/file-operations.md; MCPOPTIONS-054 and MCPOPTIONS-059 of specs/options/mcp-page.md; ADR 0006): an attached agent starts no
//! program, copies, restores, saves and closes nothing that it may not, and no unsaved text is lost.

use std::{
    error::Error,
    fs, io, iter,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{ClipboardItem, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent};
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome};
use rustide_commands::CommandOutcome;
use rustide_user_interface::{DISCARD_UNSAVED_WORK, FolderOpener, FolderProgram, FolderPrograms, RUN_PROGRAMS};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    mcp_shell::{Agent, McpShell, refused_for, settings_with, text},
    workbench::{open_solution_as_a_person, wait_until_loaded},
};

/// Shows the folder of a file.
const OPEN_FOLDER: &str = "window.open-containing-folder";

/// Puts the path of a file on the clipboard.
const COPY_PATH: &str = "window.copy-full-path";

/// Opens the file again whose tab was closed last.
const RESTORE: &str = "window.restore-closed-tab";

/// Closes one tab.
const CLOSE: &str = "window.close-document";

/// Closes every tab.
const CLOSE_ALL: &str = "window.close-all-tabs";

/// The commands that close several tabs. The tests leave [`SECOND`] open where a command keeps one.
const CLOSING: [&str; 4] = [CLOSE_ALL, "window.close-document-tabs", "window.close-other-tabs", "window.close-all-but-pinned"];

/// A file in the solution's folder, which the agent may use.
const FIRST: &str = "Shop/First.txt";

/// Another one.
const SECOND: &str = "Shop/Second.txt";

/// A file outside the agent's folders.
const OUTSIDE: &str = "Quarry/Zebra.txt";

/// A file whose path is in the agent's folders and leads out of them through a link.
const LINKED: &str = "Shop/leads-out/Zebra.txt";

/// A file in Git's own data folder, which is closed to agents although it lies in the solution's folder.
const CLOSED: &str = "Shop/.git/Zebra.txt";

/// The files that the agent may not use.
const FORBIDDEN: [&str; 3] = [OUTSIDE, LINKED, CLOSED];

/// Parts of the paths in [`FORBIDDEN`] that are in no sentence of Rustide.
const TELLING: [&str; 3] = ["Zebra", "Quarry", "leads-out"];

/// The text of the files in [`FORBIDDEN`].
const SECRET: &str = "the harbor is closed tonight\n";

/// The text of the other files.
const ORDINARY: &str = "an ordinary line\n";

/// What the user types at the start of a file.
const TYPED: &str = "typed by the user ";

/// What the user has copied before the agent does anything.
const COPIED: &str = "copied by the user";

/// How the answer begins when an agent's command was refused (MCPOPTIONS-043, MCPOPTIONS-054, MCPOPTIONS-059).
const REFUSED: &str = "This did not run.";

/// An opener that writes down what it is told to show and starts nothing.
#[derive(Debug)]
struct RecordedFolders(async_channel::Sender<(FolderProgram, PathBuf)>);

impl FolderOpener for RecordedFolders {
    fn open(&self, program: FolderProgram, folder: &Path) -> io::Result<()> {
        self.0.try_send((program, folder.to_path_buf())).map_err(io::Error::other)
    }
}

/// The desktop app with a solution that a person has opened, and an agent that is attached to it and was given no folders of its own.
struct TabLimits {
    /// The app.
    shell: McpShell,
    /// The agent.
    agent: Agent,
    /// What the file manager was told to show.
    shown: async_channel::Receiver<(FolderProgram, PathBuf)>,
    /// The files. They are removed after the app has gone.
    files: SolutionOnDisk,
}

impl TabLimits {
    /// Starts the app with only `permissions` on, opens the solution and attaches the agent.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn new(permissions: &[&str]) -> Result<Self, Box<dyn Error>> {
        let files = SolutionOnDisk::new();
        drop(files.load());
        files.write("Quarry/Linked/Zebra.txt", SECRET);
        files.link_folder("Shop/leads-out", "Quarry/Linked");
        files.write("Shop/.git/HEAD", "ref: refs/heads/main\n");
        for (name, content) in [(FIRST, ORDINARY), (SECOND, ORDINARY), (OUTSIDE, SECRET), (CLOSED, SECRET)] {
            files.write(name, content);
        }
        let shell = McpShell::new(&settings_with(permissions))?;
        let (sender, shown) = async_channel::unbounded();
        shell.context.update(|app| FolderPrograms::use_opener(app, Arc::new(RecordedFolders(sender))));
        let opened = open_solution_as_a_person(&shell.context, &files.solution_path());
        if opened != CommandOutcome::Completed {
            return Err(format!("the solution does not open: {opened:?}").into());
        }
        wait_until_loaded(&shell.context, &shell.workbench);
        shell.settle();
        let agent = shell.attach()?;
        Ok(Self { shell, agent, shown, files })
    }

    /// Returns the path of the file `name` as the argument of a command.
    fn path(&self, name: &str) -> String {
        self.files.path(name).to_string_lossy().into_owned()
    }

    /// Opens the file `name` as a person does, which makes it the active document.
    fn open(&self, name: &str) {
        self.shell.run("file.open-file", &[("path", &self.path(name))]);
        self.shell.settle();
        assert_eq!(self.active(), Some(self.path(name)), "{name} was not opened");
    }

    /// Opens the file `name` and types [`TYPED`] at its start, as a person does.
    fn open_and_type(&self, name: &str) {
        self.open(name);
        self.shell.run("editor.set-selection", &[("anchor", "0")]);
        self.shell.run("editor.insert-text", &[("text", TYPED)]);
        self.shell.settle();
        let document = self.document(name);
        let is_typed = document.pointer("/state/text").and_then(Value::as_str).is_some_and(|content| content.starts_with(TYPED));
        assert!(is_typed && document.get("isDirty") == Some(&json!(true)), "nothing was typed into {name}: {document}");
    }

    /// Runs the command `id` as the agent and lets what it started settle.
    fn run_as_agent(&self, id: &str, pairs: &[(&str, &str)]) -> RunOutcome {
        let outcome = self.shell.run_as(&self.agent, id, pairs).unwrap_or(RunOutcome::UnknownCommand);
        self.shell.settle();
        outcome
    }

    /// Runs `command`, one of [`CLOSING`], as the agent. The one that keeps a tab keeps that of [`SECOND`].
    fn close_as_agent(&self, command: &str) -> RunOutcome {
        let kept = self.path(SECOND);
        let named = [("path", kept.as_str())];
        self.run_as_agent(command, if command == "window.close-other-tabs" { &named } else { &[] })
    }

    /// Gives the open question `answer` as the agent.
    fn answer_as_agent(&self, answer: &str) -> RunOutcome {
        let question = self.question().to_string();
        self.run_as_agent("window.answer-question", &[("question", &question), ("answer", answer)])
    }

    /// Returns the state `state` as the agent reads it, or null when it gets none.
    fn read_as_agent(&self, state: &str) -> Value {
        match self.shell.ask(&self.agent, AutomationRequest::ReadState { state: state.to_owned(), start: None, count: None }) {
            Ok(AutomationResponse::State { value, .. }) => value,
            _ => Value::Null,
        }
    }

    /// Returns the number of the open question, or null while there is none.
    fn question(&self) -> Value {
        self.shell.state("shell.question").get("id").cloned().unwrap_or_default()
    }

    /// Returns the path of the active document, if there is one.
    fn active(&self) -> Option<String> {
        self.shell.state("shell.documents").get("active").and_then(Value::as_str).map(str::to_owned)
    }

    /// Returns the open documents in tab order, as a person sees them.
    fn documents(&self) -> Vec<Value> {
        self.shell.state("shell.documents").get("documents").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns the open document `name` as a person sees it, or null when it is not open.
    fn document(&self, name: &str) -> Value {
        let path = self.path(name);
        self.documents().into_iter().find(|document| text(document, "path") == path).unwrap_or_default()
    }

    /// Returns everything that could be lost: the open documents with their texts and whether these are unsaved, and what is in the files.
    fn kept(&self) -> Value {
        let documents: Vec<Value> = self
            .documents()
            .iter()
            .map(|document| json!({ "path": document.get("path"), "isDirty": document.get("isDirty"), "text": document.pointer("/state/text") }))
            .collect();
        let on_disk = [FIRST, SECOND, OUTSIDE, LINKED, CLOSED].map(|name| fs::read_to_string(self.files.path(name)).ok());
        json!({ "documents": documents, "onDisk": on_disk })
    }

    /// Returns the folders that the file manager was told to show since this was asked last.
    fn shown_folders(&self) -> Vec<(FolderProgram, PathBuf)> {
        iter::from_fn(|| self.shown.try_recv().ok()).collect()
    }

    /// Returns what is on the clipboard of the test, which is one in memory.
    fn clipboard(&self) -> Option<String> {
        self.shell.context.read_from_clipboard().and_then(|item| item.text())
    }
}

/// Returns whether `told` has a part of the name or the path of a file that the agent may not use.
fn names_a_forbidden_file(told: &str) -> bool {
    TELLING.iter().any(|part| told.contains(part))
}

/// Returns whether `outcome` says that the command was refused, in the words for agents.
fn is_refused(outcome: &RunOutcome) -> bool {
    matches!(outcome, RunOutcome::Failed { message } if message.contains(REFUSED))
}

/// Covers DOCWELL-061 and ADR 0006: without Run Programs an agent shows no folder, neither of a file that it may use nor of another one, and learns which
/// permission it needs and nothing else.
#[test]
fn open_containing_folder_when_an_agent_may_not_run_programs_should_name_the_permission_and_start_nothing() {
    // Arrange
    let limits = TabLimits::new(&[]).expect("the app can be set up");
    for name in [FIRST].into_iter().chain(FORBIDDEN) {
        limits.open(name);
        let path = limits.path(name);

        for pairs in [&[("path", path.as_str())][..], &[]] {
            // Act
            let outcome = limits.run_as_agent(OPEN_FOLDER, pairs);

            // Assert
            assert_eq!(outcome, refused_for(RUN_PROGRAMS.name), "{name}, {} arguments", pairs.len());
            assert_eq!(limits.shown_folders(), [], "{name}, {} arguments", pairs.len());
        }
    }
}

/// Covers DOCWELL-061, FILEOP-212 and FILEOP-217: with Run Programs an agent still shows no folder of a file that it may not use, whether it names the file or
/// the file is the active document, and is not told where it is.
#[test]
fn open_containing_folder_when_the_file_is_closed_to_the_agent_should_be_refused_and_start_nothing() {
    // Arrange
    let limits = TabLimits::new(&[RUN_PROGRAMS.name]).expect("the app can be set up");
    for name in FORBIDDEN {
        limits.open(name);
        let path = limits.path(name);

        for pairs in [&[("path", path.as_str())][..], &[]] {
            // Act
            let outcome = limits.run_as_agent(OPEN_FOLDER, pairs);

            // Assert
            assert!(is_refused(&outcome), "{name}, {} arguments: {outcome:?}", pairs.len());
            assert!(!names_a_forbidden_file(&format!("{outcome:?}")), "{name}, {} arguments: {outcome:?}", pairs.len());
            assert_eq!(limits.shown_folders(), [], "{name}, {} arguments", pairs.len());
        }
    }
}

/// Covers DOCWELL-061: with Run Programs an agent shows the folder of a file that it may use, once.
#[test]
fn open_containing_folder_when_an_agent_may_run_programs_should_show_the_folder_once() {
    // Arrange
    let limits = TabLimits::new(&[RUN_PROGRAMS.name]).expect("the app can be set up");
    limits.open(FIRST);

    // Act
    let outcome = limits.run_as_agent(OPEN_FOLDER, &[("path", &limits.path(FIRST))]);

    // Assert
    assert!(matches!(outcome, RunOutcome::Completed { .. }), "{outcome:?}");
    assert_eq!(limits.shown_folders(), [(FolderProgram::FileManager, limits.files.solution_folder())]);
}

/// Covers DOCWELL-061, FILEOP-212 and FILEOP-217: an agent copies no path of a file that it may not use, the user's clipboard stays as it was, and neither the
/// answer nor the status bar tells the agent the path.
#[test]
fn copy_full_path_when_the_file_is_closed_to_the_agent_should_leave_the_clipboard_alone() {
    // Arrange
    let limits = TabLimits::new(&[]).expect("the app can be set up");
    limits.shell.context.write_to_clipboard(ClipboardItem::new_string(COPIED.to_owned()));
    for name in FORBIDDEN {
        limits.open(name);
        let path = limits.path(name);

        for pairs in [&[("path", path.as_str())][..], &[]] {
            // Act
            let outcome = limits.run_as_agent(COPY_PATH, pairs);

            // Assert
            assert!(is_refused(&outcome), "{name}, {} arguments: {outcome:?}", pairs.len());
            assert_eq!(limits.clipboard().as_deref(), Some(COPIED), "{name}, {} arguments", pairs.len());
            let told = format!("{outcome:?} {}", limits.read_as_agent("shell.status-bar"));
            assert!(!names_a_forbidden_file(&told), "{name}, {} arguments: {told}", pairs.len());
        }
    }
}

/// Covers DOCWELL-060, FILEOP-212 and FILEOP-217: while the file closed last is closed to the agent, the agent restores nothing, however often it tries, also
/// not the file it may use that was closed before. It is not told which file is in the way, and the user gets that one next.
#[test]
fn restore_closed_tab_when_the_last_file_is_closed_to_the_agent_should_keep_it_for_the_user() {
    for name in [OUTSIDE, CLOSED] {
        // Arrange
        let limits = TabLimits::new(&[]).expect("the app can be set up");
        for opened in [FIRST, name] {
            limits.open(opened);
            limits.shell.run(CLOSE, &[]);
        }

        // Act
        let outcomes = [(); 2].map(|()| limits.run_as_agent(RESTORE, &[]));

        // Assert
        assert!(outcomes.iter().all(|outcome| matches!(outcome, RunOutcome::Failed { .. })), "{name}: {outcomes:?}");
        assert_eq!(limits.documents(), Vec::<Value>::new(), "{name}");
        let told = format!("{outcomes:?} {}", limits.read_as_agent("shell.status-bar"));
        assert!(!names_a_forbidden_file(&told), "{name}: {told}");
        limits.shell.run(RESTORE, &[]);
        assert_eq!(limits.active(), Some(limits.path(name)), "the user gets the file that was closed last");
        limits.run_as_agent(RESTORE, &[]);
        assert_eq!(limits.active(), Some(limits.path(FIRST)), "the agent gets the one before it afterwards");
    }
}

/// Covers DOCWELL-060 and FILEOP-212 for a file that only a link leads out of the agent's folders, which the disk alone knows: whenever the refusal comes, the
/// agent gets no text, and the file stays the next one for the user.
#[test]
fn restore_closed_tab_when_a_link_leads_the_last_file_outside_should_keep_it_for_the_user() {
    // Arrange
    let limits = TabLimits::new(&[]).expect("the app can be set up");
    for opened in [FIRST, LINKED] {
        limits.open(opened);
        limits.shell.run(CLOSE, &[]);
    }

    // Act
    limits.run_as_agent(RESTORE, &[]);

    // Assert
    let read = limits.read_as_agent("shell.documents").to_string();
    assert!(!read.contains(SECRET.trim_end()), "{read}");
    limits.shell.run(RESTORE, &[]);
    limits.shell.settle();
    assert_eq!(limits.active(), Some(limits.path(LINKED)), "the user gets the file that was closed last");
    assert_eq!(limits.document(LINKED).pointer("/state/text"), Some(&json!(SECRET)), "the user reads its text");
}

/// Covers DOCWELL-063, MCPOPTIONS-054 and MCPOPTIONS-059: an agent that names an open document which it may not use saves nothing, neither that one nor the
/// active one, and nobody is asked. That the answer names the file is what FILECMD-045 says, so this test does not look at that.
#[test]
fn save_when_an_agent_names_a_document_that_is_closed_to_it_should_write_nothing() {
    for name in FORBIDDEN {
        // Arrange
        let limits = TabLimits::new(&[]).expect("the app can be set up");
        limits.open_and_type(name);
        limits.open_and_type(FIRST);
        let before = limits.kept();

        // Act
        let outcome = limits.run_as_agent("file.save", &[("path", &limits.path(name))]);

        // Assert
        assert!(is_refused(&outcome), "{name}: {outcome:?}");
        assert_eq!((limits.kept(), limits.question()), (before, Value::Null), "{name}");
    }
}

/// Covers DOCWELL-057, DOCWELL-063, MCPOPTIONS-054 and MCPOPTIONS-059: while a person has the menu of a tab open, an agent reads the rows that the person sees,
/// which tell no more than the name on the tab. The text of a file in a closed folder is withheld, and that of a file elsewhere is no secret while it is open.
#[test]
fn read_state_when_a_person_has_the_menu_of_a_withheld_document_open_should_tell_its_tab_and_no_text() {
    for (name, is_text_told) in [(CLOSED, false), (OUTSIDE, true)] {
        // Arrange
        let limits = TabLimits::new(&[]).expect("the app can be set up");
        limits.open(name);
        limits.open(FIRST);
        let mut window = limits.shell.newest_window().expect("the main window is open");
        let (button, modifiers) = (MouseButton::Right, Modifiers::none());
        let position = window.debug_bounds("document-tab-Zebra.txt").expect("the tab is drawn").center();
        window.simulate_event(MouseDownEvent { button, position, modifiers, click_count: 1, first_mouse: false });
        window.simulate_event(MouseUpEvent { button, position, modifiers, click_count: 1 });
        window.run_until_parked();
        assert!(window.debug_bounds("menu-0-row-0").is_some(), "{name}: the menu is not open");

        // Act
        let read = limits.read_as_agent("shell.documents");

        // Assert
        let menu = read.get("tabMenu").cloned().unwrap_or_default();
        assert_eq!(menu.pointer("/0/label"), Some(&json!("Save Zebra.txt")), "{name}: {menu}");
        assert_eq!(Some(&menu), limits.shell.state("shell.documents").get("tabMenu"), "{name}");
        assert!(!menu.to_string().contains("Quarry") && !menu.to_string().contains(".git"), "{name}: {menu}");
        assert_eq!(read.to_string().contains(SECRET.trim_end()), is_text_told, "{name}: {read}");
        let path = limits.path(name);
        let listed = read.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        let state = listed.iter().find(|document| text(document, "path") == path).and_then(|document| document.get("state")).cloned().unwrap_or_default();
        assert_eq!(state.get("withheld").is_some(), !is_text_told, "{name}: {state}");
    }
}

/// Covers DOCWELL-060, DOCWELL-063 and FILEOP-217: a file that is closed to the agent and whose tab is closed is open no more, so the documents and the menu
/// with Restore Closed Tab do not tell an agent of it.
#[test]
fn read_state_when_the_tab_closed_last_is_closed_to_the_agent_should_not_name_it() {
    for name in FORBIDDEN {
        // Arrange
        let limits = TabLimits::new(&[]).expect("the app can be set up");
        limits.open(FIRST);
        limits.open(name);
        limits.shell.run(CLOSE, &[]);
        limits.shell.settle();

        // Act
        let read = limits.read_as_agent("shell.documents");

        // Assert
        let rows = read.get("tabMenu").and_then(Value::as_array).cloned().unwrap_or_default();
        assert!(rows.iter().any(|row| text(row, "command") == RESTORE), "{name}: {read}");
        assert!(!names_a_forbidden_file(&read.to_string()), "{name}: {read}");
    }
}

/// Covers DOCWELL-059 with GITBASE-098, MCPOPTIONS-059 and RECENTSLN-012: while a document that the agent may not use has unsaved changes, no command of the
/// agent that would close it closes, saves or asks anything, also not about the others.
#[test]
fn close_tabs_when_an_unsaved_document_is_closed_to_the_agent_should_leave_everything_as_it_is() {
    for command in CLOSING {
        for name in FORBIDDEN {
            // Arrange
            let limits = TabLimits::new(&[]).expect("the app can be set up");
            limits.open(SECOND);
            limits.open_and_type(name);
            limits.open_and_type(FIRST);
            let before = limits.kept();

            // Act
            let outcome = limits.close_as_agent(command);

            // Assert
            assert!(is_refused(&outcome), "{command}, {name}: {outcome:?}");
            assert_eq!((limits.kept(), limits.question()), (before, Value::Null), "{command}, {name}");
        }
    }
}

/// Covers DOCWELL-059 with FILEOP-217: the refusal does not tell the agent which file that it may not use is in the way.
#[test]
fn close_tabs_when_an_unsaved_document_is_closed_to_the_agent_should_not_name_it() {
    for name in FORBIDDEN {
        // Arrange
        let limits = TabLimits::new(&[]).expect("the app can be set up");
        limits.open(SECOND);
        limits.open_and_type(name);

        // Act
        let outcomes = CLOSING.map(|command| limits.close_as_agent(command));

        // Assert
        let told = format!("{outcomes:?} {}", limits.read_as_agent("shell.status-bar"));
        assert!(!names_a_forbidden_file(&told), "{name}: {told}");
    }
}

/// Covers DOCWELL-059, QUESTION-062 and QUESTION-063: an agent that closes several tabs meets the question about the unsaved ones that it may use, which names
/// no other. Without Discard Unsaved Work it cannot choose Don't Save, so every tab stays open and the question stays for the person.
#[test]
fn close_tabs_when_only_usable_documents_are_unsaved_should_ask_and_lose_nothing() {
    for command in CLOSING {
        // Arrange
        let limits = TabLimits::new(&[]).expect("the app can be set up");
        for name in [SECOND, OUTSIDE] {
            limits.open(name);
        }
        limits.open_and_type(FIRST);
        let before = limits.kept();

        // Act
        let outcome = limits.close_as_agent(command);

        // Assert
        let asked = limits.read_as_agent("shell.question");
        assert!(matches!(outcome, RunOutcome::Asked { .. }), "{command}: {outcome:?}");
        assert_eq!((text(&asked, "kind"), text(&asked, "causedBy")), ("documents.save-changes", "agent"), "{command}: {asked}");
        let told = format!("{outcome:?} {asked}");
        assert!(told.contains("First.txt") && !names_a_forbidden_file(&told), "{command}: {told}");
        let number = limits.question();
        assert_eq!(limits.answer_as_agent("dont-save"), refused_for(DISCARD_UNSAVED_WORK.name), "{command}");
        assert_eq!((limits.kept(), limits.question()), (before, number), "{command}");
    }
}

/// Covers DOCWELL-059 with GITBASE-098, QUESTION-062 and QUESTION-070: when a person closes several tabs, and an unsaved document among them is closed to the
/// agent, the agent cannot answer the question for the person so that something is saved or lost. The question stays open for the person.
#[test]
fn answer_question_when_a_person_closes_a_document_that_is_closed_to_the_agent_should_leave_the_question_to_the_person() {
    let cases: [(&[&str], &str); 3] = [(&[], "save"), (&[], "dont-save"), (&[DISCARD_UNSAVED_WORK.name], "dont-save")];
    for (permissions, answer) in cases {
        for name in FORBIDDEN {
            // Arrange
            let limits = TabLimits::new(permissions).expect("the app can be set up");
            limits.open_and_type(name);
            limits.open_and_type(FIRST);
            limits.shell.run(CLOSE_ALL, &[]);
            let (before, number) = (limits.kept(), limits.question());
            assert!(number.is_u64(), "{name}: the person was not asked");

            // Act
            let outcome = limits.answer_as_agent(answer);

            // Assert
            let case = format!("{answer} with {permissions:?}, {name}: {outcome:?}");
            assert_eq!(limits.kept(), before, "{case}");
            assert!(matches!(outcome, RunOutcome::Failed { .. }), "{case}");
            assert_eq!(limits.question(), number, "{case}");
        }
    }
}
