//! Integration tests for what an AI agent may read of a comparison and do in it, at the one place of Rustide that answers agents
//! (specs/editor/comparison.md: COMPARE-101, COMPARE-104 and COMPARE-105; specs/options/mcp-page.md: MCPOPTIONS-054, MCPOPTIONS-059 and MCPOPTIONS-062). A
//! person opens the comparisons unless a test says otherwise. The agents may use the solution's folder only, unless they were given another one.

use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use gpui::App;
use rustide_automation::{AgentAccessDescription, AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::{AgentConnectionId, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile};
use rustide_testkit::link_folder;
use rustide_text::{ComparedSide, TextEncoding};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, GIT_FOLDER_REFUSAL, OUTSIDE_REFUSAL, StateRegistry};
use rustide_workspace::TextFile;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{edit_shell::EditShell, editor_context_menu::read_state};

/// The state with the active comparison (COMPARE-101).
pub(crate) const ACTIVE: &str = "comparison.active";

/// The earlier text: its third line was removed since, and a word of its fifth line changed.
pub(crate) const EARLIER: &str = "one\ntwo\nremoved-5512\nthree\nfour before-5512\nfive\n";

/// The text of the file.
pub(crate) const NOW: &str = "one\ntwo\nthree\nfour after-7391\nfive\n";

/// What only the earlier text says.
pub(crate) const EARLIER_WORDS: [&str; 2] = ["removed-5512", "before-5512"];

/// What only the text of the file says.
pub(crate) const NOW_WORDS: [&str; 1] = ["after-7391"];

/// The name of the earlier version's file. No other file has it.
pub(crate) const EARLIER_NAME: &str = "Ledger5512.cs";

/// The name of the file. No other file has it.
pub(crate) const NOW_NAME: &str = "Vault7391.cs";

/// Where one of the two files of a comparison lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// In the solution's folder.
    Inside,
    /// In a folder beside the solution's.
    Outside,
    /// Outside, named through the solution's folder and its parent.
    ThroughTheParentFolder,
    /// Outside, named through a link in the solution's folder.
    ThroughALink,
    /// In Git's own folder, in the solution's folder.
    InGitsFolder,
    /// In the folder in which Rustide remembers things, in the solution's folder.
    InRustidesFolder,
}

/// The places that are closed to an agent of the solution's folder, each with what it is.
pub(crate) const CLOSED_PLACES: [(&str, Place); 5] = [
    ("outside", Place::Outside),
    ("outside, through the parent folder", Place::ThroughTheParentFolder),
    ("outside, through a link", Place::ThroughALink),
    ("in Git's folder", Place::InGitsFolder),
    ("in Rustide's folder", Place::InRustidesFolder),
];

/// Commands that change, save or take back the text with the caret, with their arguments.
const CHANGING_COMMANDS: [(&str, &[(&str, &str)]); 7] = [
    ("editor.insert-text", &[("text", "by an agent ")]),
    ("editor.new-line", &[]),
    ("edit.line-delete", &[]),
    ("edit.line-cut", &[]),
    ("edit.delete", &[]),
    ("edit.undo", &[]),
    ("file.save", &[]),
];

/// The commands that move in a comparison, with their arguments.
const MOVING_COMMANDS: [(&str, &[(&str, &str)]); 4] = [
    ("comparison.next-difference", &[]),
    ("comparison.previous-difference", &[]),
    ("comparison.go-to-difference", &[("index", "0")]),
    ("comparison.switch-side", &[]),
];

/// The workbench with an empty solution, and a folder outside the solution's.
pub(crate) struct ComparisonShell {
    /// The workbench and its window.
    pub(crate) shell: EditShell,
    /// The folder outside; removed when the shell is dropped.
    outside: TempDir,
}

impl ComparisonShell {
    /// Creates the workbench and the folders.
    ///
    /// # Errors
    ///
    /// Returns why one of them could not be made.
    pub(crate) fn new() -> Result<Self, Box<dyn Error>> {
        let shell = EditShell::new()?;
        let outside = tempfile::tempdir()?;
        for folder in [".git", ".rt"] {
            fs::create_dir_all(shell.folder().join(folder))?;
        }
        // Without it the folder is no repository.
        fs::write(shell.folder().join(".git").join("HEAD"), "ref: refs/heads/main\n")?;
        link_folder(outside.path(), &shell.folder().join("link"))?;
        Ok(Self { shell, outside })
    }

    /// Returns what the tests of comparisons ask about, for the workbench `shell`, with a folder outside.
    ///
    /// # Errors
    ///
    /// Returns why the folder could not be made.
    pub(crate) fn around(shell: EditShell) -> Result<Self, Box<dyn Error>> {
        Ok(Self { shell, outside: tempfile::tempdir()? })
    }

    /// Returns the path of the file `name` in `place`.
    pub(crate) fn path(&self, place: Place, name: &str) -> PathBuf {
        let folder = self.shell.folder();
        match place {
            Place::Inside => folder.join(name),
            Place::Outside => self.outside.path().join(name),
            Place::ThroughTheParentFolder => folder.join("..").join(self.outside.path().file_name().unwrap_or_default()).join(name),
            Place::ThroughALink => folder.join("link").join(name),
            Place::InGitsFolder => folder.join(".git").join(name),
            Place::InRustidesFolder => folder.join(".rt").join(name),
        }
    }

    /// Returns the comparison of [`EARLIER`], whose path was `earlier_path`, with the file `file`, and writes [`NOW`] into that file.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written.
    fn comparison(earlier_path: PathBuf, file: PathBuf) -> Result<ComparisonWithFile, Box<dyn Error>> {
        fs::write(&file, NOW)?;
        Ok(ComparisonWithFile {
            earlier_path,
            file,
            earlier_version: "a1b2c3d4".into(),
            earlier_text: TextFile { text: EARLIER.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into(),
            version: "Working tree".into(),
        })
    }

    /// Opens the comparison of [`EARLIER`] in `earlier` with [`NOW`] in `now` as a person, and lets the differences be found.
    ///
    /// # Errors
    ///
    /// Returns why it could not be opened.
    fn compare(&self, earlier: Place, now: Place) -> Result<(), Box<dyn Error>> {
        let comparison = Self::comparison(self.path(earlier, EARLIER_NAME), self.path(now, NOW_NAME))?;
        self.shell.context.update(|app| comparison.open(app))?;
        self.shell.settle();
        Ok(self.active().map(drop)?)
    }

    /// Returns the comparison in the active tab, also when the tab holds it beside something else.
    ///
    /// # Errors
    ///
    /// Returns that the active tab shows something else.
    pub(crate) fn active(&self) -> Result<gpui::Entity<ComparisonDocument>, &'static str> {
        let entry = self.shell.context.read(|app| self.shell.workbench.documents.read(app).active().cloned()).ok_or("no tab is open")?;
        self.shell.context.read(|app| entry.main_view(app)).downcast().map_err(|_| "the active tab is no comparison")
    }

    /// Returns the text at the right of the active comparison.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn right_text(&self) -> Result<String, &'static str> {
        let comparison = self.active()?;
        self.shell.context.read(|app| {
            let model = comparison.read(app).editor(ComparedSide::Right).read(app).model().ok_or("the right text is not there")?;
            Ok(model.snapshot().to_text())
        })
    }

    /// Returns [`ACTIVE`] as an agent reads it that may use the solution's folder, or null when there is no such state.
    pub(crate) fn read_active(&self) -> Value {
        read_state(&self.shell, ACTIVE)
    }

    /// Returns [`ACTIVE`] as the agent of `connection` reads it, or null when there is no such state.
    fn read_active_as(&self, connection: AgentConnectionId) -> Value {
        let read = |app: &mut App| StateRegistry::read(app, ACTIVE);
        self.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(connection)), read)).unwrap_or_default()
    }

    /// Runs the command `id` with the arguments `pairs` as an agent, and lets what it started come to its end.
    pub(crate) fn run_as_an_agent(&self, id: &str, pairs: &[(&str, &str)]) -> AutomationResponse {
        let arguments: BTreeMap<String, String> = pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        let response = self.shell.context.update(|app| answer_request(AutomationRequest::RunCommand { command: id.to_owned(), arguments }, app));
        self.shell.settle();
        response
    }

    /// Returns every state that automation lists, with its name, as an agent reads them.
    pub(crate) fn read_everything(&self) -> Vec<(String, String)> {
        let listed = self.shell.context.update(|app| answer_request(AutomationRequest::ListStates, app));
        let AutomationResponse::States { states } = listed else { return Vec::new() };
        states.into_iter().map(|state| (state.id.clone(), read_state(&self.shell, &state.id).to_string())).collect()
    }

    /// Returns what an agent is told about [`MOVING_COMMANDS`], each with where: every part of a state that names one of them, how the list of commands
    /// describes them, and what comes of running them.
    fn told_of_moving(&self) -> Vec<(String, String)> {
        let states = self.read_everything().into_iter().flat_map(|(id, value)| {
            let state: Value = serde_json::from_str(&value).unwrap_or_default();
            parts_about_moving(&state).into_iter().map(move |part| (id.clone(), part))
        });
        let mut told: Vec<(String, String)> = states.collect();
        if let AutomationResponse::Commands { commands } = self.shell.context.update(|app| answer_request(AutomationRequest::ListCommands, app)) {
            let moving = commands.into_iter().filter(|command| MOVING_COMMANDS.iter().any(|(id, _)| *id == command.id));
            told.extend(moving.map(|command| ("the list of commands".to_owned(), format!("{command:?}"))));
        }
        told.extend(MOVING_COMMANDS.map(|(id, pairs)| (format!("running {id}"), format!("{:?}", self.run_as_an_agent(id, pairs)))));
        told
    }
}

/// Returns the innermost objects in `state` that name one of [`MOVING_COMMANDS`].
fn parts_about_moving(state: &Value) -> Vec<String> {
    let children: Vec<&Value> = match state {
        Value::Array(items) => items.iter().collect(),
        Value::Object(fields) => fields.values().collect(),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => Vec::new(),
    };
    let is_named = state.is_object() && children.iter().any(|child| MOVING_COMMANDS.iter().any(|(id, _)| child.as_str() == Some(*id)));
    if is_named { vec![state.to_string()] } else { children.into_iter().flat_map(parts_about_moving).collect() }
}

/// Returns those of `words` that `told` holds.
fn told_words<'word>(told: &str, words: &[&'word str]) -> Vec<&'word str> {
    words.iter().copied().filter(|word| told.contains(word)).collect()
}

/// Returns the names of the states in `told` that hold one of `words`.
pub(crate) fn states_with<'told>(told: &'told [(String, String)], words: &[&str]) -> Vec<&'told str> {
    told.iter().filter(|(_, value)| !told_words(value, words).is_empty()).map(|(id, _)| id.as_str()).collect()
}

/// Returns the differences that `state` holds.
pub(crate) fn differences(state: &Value) -> Vec<Value> {
    state.get("differences").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns whether `response` says that a command did not run, in the words of `refusal`.
pub(crate) fn is_refused(response: &AutomationResponse, refusal: &str) -> bool {
    matches!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } if message.contains(refusal))
}

/// Covers COMPARE-101 and LONGSTATE-001: the state is there for agents as a long one, and null without a comparison.
#[test]
fn answer_request_when_no_comparison_is_open_should_have_a_long_state_that_is_null() {
    // Arrange
    let comparison = ComparisonShell::new().expect("the workbench opens");

    // Act
    let answer =
        comparison.shell.context.update(|app| answer_request(AutomationRequest::ReadState { state: ACTIVE.to_owned(), start: Some(0), count: Some(1) }, app));

    // Assert
    assert!(matches!(&answer, AutomationResponse::State { value: Value::Null, .. }), "a long state takes a start and a count: {answer:?}");
}

/// Covers COMPARE-101, COMPARE-104 and COMPARE-105: an agent reads the differences between two files in its folders, with their texts, without a permission.
#[test]
fn answer_request_when_both_files_are_in_its_folders_should_tell_an_agent_the_differences() {
    // Arrange
    let comparison = ComparisonShell::new().expect("the workbench opens");
    comparison.compare(Place::Inside, Place::Inside).expect("the comparison opens");

    // Act
    let state = comparison.read_active();

    // Assert
    let field = |name: &str| differences(&state).iter().map(|difference| difference.get(name).cloned().unwrap_or_default()).collect::<Vec<_>>();
    assert_eq!(field("kind"), [json!("removed"), json!("changed")], "{state}");
    assert_eq!(field("index"), [json!(0), json!(1)], "{state}");
    assert_eq!((state.get("differenceCount"), state.get("firstDifference")), (Some(&json!(2)), Some(&json!(0))), "{state}");
    assert_eq!(state.get("isComputing"), Some(&json!(false)), "{state}");
    let told = state.to_string();
    let words = [EARLIER_WORDS.as_slice(), &NOW_WORDS, &[EARLIER_NAME, NOW_NAME]].concat();
    assert_eq!(told_words(&told, &words), words, "{state}");
}

/// Covers COMPARE-101, LONGSTATE-010 and LONGSTATE-020: an agent reads a part of the differences, and the answer says which part of how many it is.
#[test]
fn answer_request_when_an_agent_asks_for_a_part_should_tell_only_those_differences() {
    // Arrange
    let comparison = ComparisonShell::new().expect("the workbench opens");
    comparison.compare(Place::Inside, Place::Inside).expect("the comparison opens");

    // Act
    let answer =
        comparison.shell.context.update(|app| answer_request(AutomationRequest::ReadState { state: ACTIVE.to_owned(), start: Some(1), count: Some(1) }, app));

    // Assert
    let AutomationResponse::State { value: state, .. } = answer else { panic!("{ACTIVE} is a long state: {answer:?}") };
    let indices: Vec<Value> = differences(&state).iter().filter_map(|difference| difference.get("index").cloned()).collect();
    assert_eq!(indices, [json!(1)], "{state}");
    assert_eq!((state.get("differenceCount"), state.get("firstDifference")), (Some(&json!(2)), Some(&json!(1))), "{state}");
}

/// Covers COMPARE-105 and MCPOPTIONS-062: of a comparison that a person opened with the file at the right in a closed place, an agent is told neither its
/// text, name and path nor the differences, but that there is a comparison that is not open to it.
#[test]
fn answer_request_when_the_right_file_is_closed_to_the_agent_should_only_say_that_the_comparison_is_not_open_to_it() {
    let mut untold = Vec::new();
    for (case, place) in CLOSED_PLACES {
        // Arrange
        let comparison = ComparisonShell::new().expect("the workbench opens");
        comparison.compare(Place::Inside, place).expect("a person opens the comparison");

        // Act
        let state = comparison.read_active();

        // Assert
        let told = state.to_string();
        assert_eq!(told_words(&told, &NOW_WORDS), Vec::<&str>::new(), "case: {case}, {state}");
        assert_eq!(told_words(&told, &[NOW_NAME]), Vec::<&str>::new(), "case: {case}, {state}");
        assert_eq!(differences(&state), Vec::<Value>::new(), "case: {case}, {state}");
        if !state.is_object() {
            untold.push(case);
        }
    }
    assert_eq!(untold, Vec::<&str>::new(), "cases in which the agent is not told that a comparison is open, but not to it");
}

/// Covers COMPARE-105 and MCPOPTIONS-062: the same for the earlier version, whose path decides although its text comes from Git and the file itself lies in the
/// agent's folders, as after it was moved there.
#[test]
fn answer_request_when_the_earlier_path_is_closed_to_the_agent_should_only_say_that_the_comparison_is_not_open_to_it() {
    let mut untold = Vec::new();
    for (case, place) in CLOSED_PLACES {
        // Arrange
        let comparison = ComparisonShell::new().expect("the workbench opens");
        comparison.compare(place, Place::Inside).expect("a person opens the comparison");

        // Act
        let state = comparison.read_active();

        // Assert
        let told = state.to_string();
        assert_eq!(told_words(&told, &EARLIER_WORDS), Vec::<&str>::new(), "case: {case}, {state}");
        assert_eq!(told_words(&told, &[EARLIER_NAME]), Vec::<&str>::new(), "case: {case}, {state}");
        assert_eq!(differences(&state), Vec::<Value>::new(), "case: {case}, {state}");
        if !state.is_object() {
            untold.push(case);
        }
    }
    assert_eq!(untold, Vec::<&str>::new(), "cases in which the agent is not told that a comparison is open, but not to it");
}

/// Covers COMPARE-105: what an agent may not read of the earlier version is in no other state either, such as the tabs, the status bar and the navigation.
#[test]
fn answer_request_when_the_earlier_path_is_closed_to_the_agent_should_tell_its_text_and_name_in_no_state() {
    for (case, place) in CLOSED_PLACES {
        // Arrange
        let comparison = ComparisonShell::new().expect("the workbench opens");
        comparison.compare(place, Place::Inside).expect("a person opens the comparison");

        // Act
        let told = comparison.read_everything();

        // Assert
        assert!(!told.is_empty(), "the states are listed");
        assert_eq!(states_with(&told, &EARLIER_WORDS), Vec::<&str>::new(), "case: {case}, states with the text");
        assert_eq!(states_with(&told, &[EARLIER_NAME]), Vec::<&str>::new(), "case: {case}, states with the name");
    }
}

/// Covers COMPARE-105 and MCPOPTIONS-054: the text of a file in a folder that is closed to every agent is in no state while a comparison shows it. That the
/// document is open may be told.
#[test]
fn answer_request_when_the_right_file_is_in_a_closed_folder_should_tell_its_text_in_no_state() {
    for (case, place) in [("in Git's folder", Place::InGitsFolder), ("in Rustide's folder", Place::InRustidesFolder)] {
        // Arrange
        let comparison = ComparisonShell::new().expect("the workbench opens");
        comparison.compare(place, place).expect("a person opens the comparison");

        // Act
        let told = comparison.read_everything();

        // Assert
        let words = [EARLIER_WORDS.as_slice(), &NOW_WORDS].concat();
        assert_eq!(states_with(&told, &words), Vec::<&str>::new(), "case: {case}");
    }
}

/// Covers COMPARE-063 and COMPARE-105: a path decides by where it lies, not by whether something is there, so a comparison stays readable for an agent when the
/// file is deleted meanwhile, and when the folder of the earlier version is gone.
#[test]
fn answer_request_when_the_files_are_gone_should_still_tell_an_agent_the_differences() {
    // Arrange
    let comparison = ComparisonShell::new().expect("the workbench opens");
    let file = comparison.path(Place::Inside, NOW_NAME);
    let earlier_path = comparison.shell.folder().join("Gone").join(EARLIER_NAME);
    let opened = ComparisonShell::comparison(earlier_path, file.clone()).expect("the file can be written");
    comparison.shell.context.update(|app| opened.open(app)).expect("a person opens the comparison");
    comparison.shell.settle();
    fs::remove_file(&file).expect("the file can be deleted");

    // Act
    let state = comparison.read_active();

    // Assert
    assert_eq!(differences(&state).len(), 2, "{state}");
}

/// Covers COMPARE-105 and MCPOPTIONS-059: the folders belong to the connection. The agent that was given the folder outside reads the comparison, and one
/// that was not is told nothing of it, also after the other one has read it.
#[test]
fn read_when_only_one_agent_was_given_the_folder_should_tell_the_differences_to_that_one() {
    // Arrange
    let (given, other) = (AgentConnectionId::new(1), AgentConnectionId::new(2));
    let comparison = ComparisonShell::new().expect("the workbench opens");
    let folder = FolderPlace::new(comparison.outside.path()).follow();
    comparison.shell.context.update(|app| {
        AgentFolders::give(app, given, vec![folder]);
        AgentFolders::give(app, other, Vec::new());
    });
    comparison.compare(Place::Outside, Place::Outside).expect("a person opens the comparison");

    // Act
    let (told_given, told_other) = (comparison.read_active_as(given), comparison.read_active_as(other));

    // Assert
    let words = [EARLIER_WORDS.as_slice(), &NOW_WORDS, &[EARLIER_NAME, NOW_NAME]].concat();
    assert_eq!(told_words(&told_other.to_string(), &words), Vec::<&str>::new(), "{told_other}");
    assert_eq!(told_words(&told_given.to_string(), &words), words, "{told_given}");
}

/// Covers COMPARE-105 and MCPOPTIONS-059: what an agent may read is decided at each reading. When the path of an open comparison leads out of its folders
/// since, the agent is told nothing more of it.
#[test]
fn answer_request_when_the_files_come_to_lie_outside_meanwhile_should_stop_telling_an_agent() {
    // Arrange
    let comparison = ComparisonShell::new().expect("the workbench opens");
    let folder = comparison.shell.folder();
    let (kept, link) = (folder.join("Kept"), folder.join("Shown"));
    fs::create_dir_all(&kept).expect("a folder can be created");
    link_folder(&kept, &link).expect("a folder can be linked");
    let opened = ComparisonShell::comparison(link.join(EARLIER_NAME), link.join(NOW_NAME)).expect("the file can be written");
    comparison.shell.context.update(|app| opened.open(app)).expect("a person opens the comparison");
    comparison.shell.settle();
    let before = comparison.read_active();
    fs::remove_dir(&link).or_else(|_| fs::remove_file(&link)).expect("the link can be removed");
    link_folder(comparison.outside.path(), &link).expect("the link can lead out of the solution's folder");

    // Act
    let after = comparison.read_active();

    // Assert
    assert_eq!(differences(&before).len(), 2, "while the files lie in its folder: {before}");
    let words = [EARLIER_WORDS.as_slice(), &NOW_WORDS, &[EARLIER_NAME, NOW_NAME]].concat();
    assert_eq!(told_words(&after.to_string(), &words), Vec::<&str>::new(), "{after}");
}

/// Covers COMPARE-105 and MCPOPTIONS-059: when the user closes the solution, its folder is no longer one of the agent's, whether the comparison stays or not.
#[test]
fn answer_request_when_the_solution_was_closed_should_stop_telling_an_agent() {
    // Arrange
    let comparison = ComparisonShell::new().expect("the workbench opens");
    comparison.compare(Place::Inside, Place::Inside).expect("the comparison opens");
    let before = comparison.read_active();
    let closed = comparison.shell.run("file.close-solution", &[]);
    comparison.shell.settle();
    assert_eq!(closed, CommandOutcome::Completed);

    // Act
    let after = comparison.read_active();

    // Assert
    assert_eq!(differences(&before).len(), 2, "while the solution is open: {before}");
    let words = [EARLIER_WORDS.as_slice(), &NOW_WORDS, &[EARLIER_NAME, NOW_NAME]].concat();
    assert_eq!(told_words(&after.to_string(), &words), Vec::<&str>::new(), "{after}");
}

/// Covers COMPARE-104 and COMPARE-105: an agent opens a comparison of two files in its folders, whoever makes the comparison for it.
#[test]
fn open_when_an_agent_compares_files_in_its_folders_should_show_them() {
    // Arrange
    let comparison = ComparisonShell::new().expect("the workbench opens");
    let (earlier_path, file) = (comparison.path(Place::Inside, EARLIER_NAME), comparison.path(Place::Inside, NOW_NAME));
    let wanted = ComparisonShell::comparison(earlier_path, file).expect("the file can be written");

    // Act
    let opened = comparison.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| wanted.open(agent_app)));
    comparison.shell.settle();

    // Assert
    assert_eq!(opened, Ok(()));
    assert_eq!(comparison.active().map(drop), Ok(()));
}

/// Covers COMPARE-104, COMPARE-105, MCPOPTIONS-059 and GITBASE-098: an agent opens no comparison with a side in a closed place, whichever side it is, and is
/// told so in the sentence for that place. Where a link leads is not known here, because opening never looks at the disk: that is
/// `open_when_a_link_leads_a_side_outside_should_withhold_the_comparison_from_the_agent`.
#[test]
fn open_when_a_side_is_closed_to_the_agent_should_refuse() {
    let closed = CLOSED_PLACES.into_iter().filter(|(_, place)| ![Place::InRustidesFolder, Place::ThroughALink].contains(place));
    let cases: Vec<(&str, Place, Place)> = closed.flat_map(|(case, place)| [(case, place, Place::Inside), (case, Place::Inside, place)]).collect();
    for (case, earlier, now) in cases {
        // Arrange
        let comparison = ComparisonShell::new().expect("the workbench opens");
        let (earlier_path, file) = (comparison.path(earlier, EARLIER_NAME), comparison.path(now, NOW_NAME));
        let wanted = ComparisonShell::comparison(earlier_path, file).expect("the file can be written");
        let refusal = if [earlier, now].contains(&Place::InGitsFolder) { GIT_FOLDER_REFUSAL } else { OUTSIDE_REFUSAL };

        // Act
        let opened = comparison.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| wanted.open(agent_app)));
        comparison.shell.settle();

        // Assert
        assert!(comparison.active().is_err(), "case: {case}, {earlier:?} and {now:?}: nothing opens");
        assert_eq!(opened, Err(refusal.to_owned()), "case: {case}, {earlier:?} and {now:?}");
    }
}

/// Covers COMPARE-104 and COMPARE-105: opening a comparison never looks at the disk, so one that is opened directly for an agent may show a file to which a
/// link leads out of its folders. The agent is told nothing of that side in any state, and changes and saves nothing there. That the command of Git refuses
/// such a file is `compare_with_unmodified_when_a_link_leads_out_of_the_agents_folders_should_read_and_show_nothing` in `rustide-git`.
#[test]
fn open_when_a_link_leads_a_side_outside_should_withhold_the_comparison_from_the_agent() {
    let link = Place::ThroughALink;
    let mut leaks = Vec::new();
    for (earlier, now) in [(link, Place::Inside), (Place::Inside, link), (link, link)] {
        // Arrange
        let comparison = ComparisonShell::new().expect("the workbench opens");
        let file = comparison.path(now, NOW_NAME);
        let wanted = ComparisonShell::comparison(comparison.path(earlier, EARLIER_NAME), file.clone()).expect("the file can be written");

        // Act
        let opened = comparison.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| wanted.open(agent_app)));
        comparison.shell.settle();

        // Assert
        assert_eq!(opened, Ok(()), "case: {earlier:?} and {now:?}");
        assert_eq!(comparison.read_active(), json!({ "withheld": true }), "case: {earlier:?} and {now:?}");
        let told = comparison.read_everything();
        if earlier == link {
            leaks.extend(states_with(&told, &[EARLIER_WORDS.as_slice(), &[EARLIER_NAME]].concat()).iter().map(|id| format!("earlier: {id}")));
        }
        if now == link {
            leaks.extend(states_with(&told, &NOW_WORDS).iter().map(|id| format!("now: {id}")));
            // The text may be missing, because the file is not opened for the agent.
            let before = comparison.right_text();
            for (id, pairs) in CHANGING_COMMANDS {
                let answer = comparison.run_as_an_agent(id, pairs);
                assert_eq!(comparison.right_text(), before, "case: {id}, {earlier:?}: {answer:?}");
                assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some(NOW), "case: {id}, {earlier:?}: the file on the disk");
            }
        }
    }
    assert_eq!(leaks, Vec::<String>::new(), "states that tell something of the side outside");
}

/// Covers COMPARE-040, COMPARE-101 and COMPARE-105: whether an agent finds Next Difference and its neighbors enabled, in the menus, the toolbars, the list of
/// commands and the answers to running them, tells it whether there are differences. So all of that reads the same in a comparison that is closed to it.
#[test]
fn answer_request_when_a_comparison_is_closed_to_the_agent_should_not_tell_whether_there_are_differences() {
    let mut parting = Vec::new();
    for (earlier, now) in [(Place::Outside, Place::Inside), (Place::Inside, Place::Outside)] {
        // Arrange
        let shells = [EARLIER, NOW].map(|earlier_text| {
            let comparison = ComparisonShell::new().expect("the workbench opens");
            let mut wanted = ComparisonShell::comparison(comparison.path(earlier, EARLIER_NAME), comparison.path(now, NOW_NAME)).expect("the file is written");
            wanted.earlier_text = TextFile { text: earlier_text.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }.into();
            comparison.shell.context.update(|app| wanted.open(app)).expect("a person opens the comparison");
            comparison.shell.settle();
            comparison
        });
        let enabled = shells
            .each_ref()
            .map(|comparison| comparison.shell.context.read(|app| MOVING_COMMANDS.map(|(id, _)| CommandDispatcher::is_enabled(app, CommandId::new(id)))));
        assert_ne!(enabled[0], enabled[1], "for a person the commands are enabled only where there are differences");

        // Act
        let told = shells.each_ref().map(ComparisonShell::told_of_moving);

        // Assert
        let [with, without] = told;
        assert!(!with.is_empty(), "the agent is told something");
        assert_eq!(with.len(), without.len(), "case: {earlier:?} and {now:?}");
        let told_apart = with.into_iter().zip(without).filter(|(first, second)| first != second);
        parting.extend(told_apart.map(|(first, second)| format!("{earlier:?} and {now:?}, {}: {} but {}", first.0, first.1, second.1)));
    }
    assert_eq!(parting, Vec::<String>::new(), "what differs between a comparison with differences and one without");
}

/// Covers COMPARE-105 and AGENTS.md rule 24: looking up where the files of a comparison lie, before an agent reads it, is not done while the window waits.
/// What the disk says only after the preparation was started counts.
#[test]
fn prepare_when_an_agent_is_about_to_read_should_look_at_the_disk_in_the_background() {
    // Arrange
    let agent = AgentConnectionId::new(1);
    let comparison = ComparisonShell::new().expect("the workbench opens");
    let (kept, link) = (comparison.shell.folder().join("Kept"), comparison.shell.folder().join("Shown"));
    fs::create_dir_all(&kept).expect("a folder can be created");
    link_folder(&kept, &link).expect("a folder can be linked");
    let opened = ComparisonShell::comparison(link.join(EARLIER_NAME), link.join(NOW_NAME)).expect("the file can be written");
    comparison.shell.context.update(|app| opened.open(app)).expect("a person opens the comparison");
    comparison.shell.settle();
    let before = comparison.read_active_as(agent);

    // Act
    let origin = CommandOrigin::Agent(Some(agent));
    let looking = comparison.shell.context.update(|app| CommandDispatcher::run_for(app, origin, |agent_app| StateRegistry::prepare(agent_app, ACTIVE)));
    let was_looking = !looking.is_ready();
    fs::remove_dir(&link).or_else(|_| fs::remove_file(&link)).expect("the link can be removed");
    link_folder(comparison.outside.path(), &link).expect("the link can lead out of the solution's folder");
    looking.detach();
    comparison.shell.settle();
    let after = comparison.read_active_as(agent);

    // Assert
    assert_eq!(differences(&before).len(), 2, "while the files lie in its folder: {before}");
    assert!(was_looking, "the window does not wait for the disk");
    assert_eq!(after, json!({ "withheld": true }));
}

/// Covers COMPARE-100 and COMPARE-104: moving in a comparison is harmless for agents, and comparing with a file from the file picker is for the user only.
#[test]
fn answer_request_when_an_agent_lists_the_commands_should_describe_those_of_comparisons() {
    // Arrange
    let comparison = ComparisonShell::new().expect("the workbench opens");
    let harmless = [
        "comparison.next-difference",
        "comparison.previous-difference",
        "comparison.go-to-difference",
        "comparison.switch-side",
        "git.compare-with-unmodified",
    ];

    // Act
    let listed = comparison.shell.context.update(|app| answer_request(AutomationRequest::ListCommands, app));

    // Assert
    let AutomationResponse::Commands { commands } = listed else { panic!("automation lists the commands") };
    let access_of = |id: &str| commands.iter().find(|command| command.id == id).map(|command| &command.agent_access);
    let not_harmless: Vec<&str> = harmless.into_iter().filter(|id| access_of(id) != Some(&AgentAccessDescription::Harmless)).collect();
    assert_eq!(not_harmless, Vec::<&str>::new(), "missing, or not harmless");
    let picking = access_of("solution-explorer.compare-with");
    assert!(matches!(picking, Some(AgentAccessDescription::UserOnly { .. })), "{picking:?}");
}

/// Covers COMPARE-104 and COMPARE-105: an agent does not move in a comparison with a side outside its folders, and is told why.
#[test]
fn answer_request_when_an_agent_moves_in_a_comparison_that_is_closed_to_it_should_refuse() {
    for (earlier, now) in [(Place::Outside, Place::Inside), (Place::Inside, Place::Outside)] {
        // Arrange
        let comparison = ComparisonShell::new().expect("the workbench opens");
        comparison.compare(earlier, now).expect("a person opens the comparison");
        let commands: [(&str, &[(&str, &str)]); 4] = [
            ("comparison.next-difference", &[]),
            ("comparison.previous-difference", &[]),
            ("comparison.go-to-difference", &[("index", "1")]),
            ("comparison.switch-side", &[]),
        ];

        // Act
        let answers = commands.map(|(id, pairs)| (id, comparison.run_as_an_agent(id, pairs)));

        // Assert
        for (id, answer) in answers {
            assert!(is_refused(&answer, OUTSIDE_REFUSAL), "case: {id}, {earlier:?} and {now:?}: {answer:?}");
        }
    }
}

/// Covers COMPARE-104, COMPARE-105 and MCPOPTIONS-059: no command of an agent changes, saves or takes back text at the right of a comparison when that file is
/// closed to it, although it names no file.
#[test]
fn answer_request_when_the_right_file_is_closed_to_the_agent_should_leave_its_text_alone() {
    let commands: [(&str, &[(&str, &str)]); 7] = [
        ("editor.insert-text", &[("text", "by an agent ")]),
        ("editor.new-line", &[]),
        ("edit.line-delete", &[]),
        ("edit.line-cut", &[]),
        ("edit.delete", &[]),
        ("edit.undo", &[]),
        ("file.save", &[]),
    ];
    let mut unexplained = Vec::new();
    for (case, place) in [("outside", Place::Outside), ("through a link", Place::ThroughALink), ("in Git's folder", Place::InGitsFolder)] {
        // Arrange
        let comparison = ComparisonShell::new().expect("the workbench opens");
        let file = comparison.path(place, NOW_NAME);
        let refusal = if place == Place::InGitsFolder { GIT_FOLDER_REFUSAL } else { OUTSIDE_REFUSAL };
        // The first difference is a changed line, so that the caret is at the right (COMPARE-014).
        let mut wanted = ComparisonShell::comparison(comparison.path(place, EARLIER_NAME), file.clone()).expect("the file can be written");
        wanted.earlier_text = TextFile { text: NOW.replace("after-7391", "before-5512"), encoding: TextEncoding::Utf8, line_ending: None }.into();
        comparison.shell.context.update(|app| wanted.open(app)).expect("a person opens the comparison");
        comparison.shell.settle();
        comparison.shell.run("editor.insert-text", &[("text", "by a person ")]);
        let before = comparison.right_text().expect("the right text is there");
        assert!(before.contains("by a person"), "case: {case}, the person types at the right: {before}");

        for (id, pairs) in commands {
            // Act
            let answer = comparison.run_as_an_agent(id, pairs);

            // Assert
            if !is_refused(&answer, refusal) {
                unexplained.push(format!("{id}, {case}: {answer:?}"));
            }
            assert_eq!(comparison.right_text().as_deref(), Ok(before.as_str()), "case: {id}, {case}");
            assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some(NOW), "case: {id}, {case}: the file on the disk");
        }
    }
    assert_eq!(unexplained, Vec::<String>::new(), "commands that do not say why they did not run");
}

/// Covers COMPARE-042 and COMPARE-104: the right side is the document itself, so an agent changes it like any document in its folders, and undoes that.
#[test]
fn answer_request_when_both_files_are_in_its_folders_should_let_an_agent_change_the_right_text() {
    // Arrange
    let comparison = ComparisonShell::new().expect("the workbench opens");
    let (earlier_path, file) = (comparison.path(Place::Inside, EARLIER_NAME), comparison.path(Place::Inside, NOW_NAME));
    let mut wanted = ComparisonShell::comparison(earlier_path, file).expect("the file can be written");
    wanted.earlier_text = TextFile { text: NOW.replace("after-7391", "before-5512"), encoding: TextEncoding::Utf8, line_ending: None }.into();
    comparison.shell.context.update(|app| wanted.open(app)).expect("a person opens the comparison");
    comparison.shell.settle();

    // Act
    let typed = comparison.run_as_an_agent("editor.insert-text", &[("text", "by an agent ")]);
    let after_typing = comparison.right_text();
    let undone = comparison.run_as_an_agent("edit.undo", &[]);

    // Assert
    assert!(matches!(&typed, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { .. } }), "{typed:?}");
    assert!(after_typing.is_ok_and(|text| text.contains("by an agent ")), "the text is typed at the right");
    assert_eq!(comparison.right_text().as_deref(), Ok(NOW), "{undone:?}");
}

/// Covers COMPARE-105: copying is a way of reading, so an agent brings nothing of an earlier version onto the clipboard whose path is closed to it.
#[test]
fn answer_request_when_an_agent_copies_the_earlier_text_of_a_closed_path_should_copy_nothing() {
    for (case, place) in CLOSED_PLACES {
        // Arrange
        let comparison = ComparisonShell::new().expect("the workbench opens");
        comparison.compare(place, Place::Inside).expect("a person opens the comparison");
        comparison.shell.copy_to_clipboard("copied by a person");
        let side = comparison.active().map(|shown| comparison.shell.context.read(|app| shown.read(app).keyboard_side()));
        assert_eq!(side, Ok(ComparedSide::Left), "case: {case}, a removed line comes first, so the caret is at the left (COMPARE-014)");
        comparison.run_as_an_agent("edit.select-all", &[]);

        // Act
        let answer = comparison.run_as_an_agent("edit.copy", &[]);

        // Assert
        assert_eq!(comparison.shell.clipboard().as_deref(), Some("copied by a person"), "case: {case}, {answer:?}");
    }
}

/// Covers COMPARE-105 for people: they read everything of a comparison wherever its files lie.
#[test]
fn read_when_a_person_asks_should_tell_the_differences_of_files_outside() {
    // Arrange
    let comparison = ComparisonShell::new().expect("the workbench opens");
    comparison.compare(Place::Outside, Place::Outside).expect("a person opens the comparison");

    // Act
    let state = comparison.shell.context.read(|app| StateRegistry::read(app, ACTIVE)).unwrap_or_default();

    // Assert
    assert_eq!(differences(&state).len(), 2, "{state}");
    assert!(Path::new(NOW_NAME).file_name().is_some_and(|name| state.to_string().contains(&*name.to_string_lossy())), "{state}");
}
