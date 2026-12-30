//! Hostile-input tests for the tests above methods and the box of them (specs/test/test-explorer.md, TESTEXP-080 to TESTEXP-084 and TESTEXP-111): what an agent
//! is told of tests whose project or source it may not read, what it can do to them, and what it needs to run any.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_language::CallingMethod;
use rustide_test_explorer::{TestItem, TestState, fixtures::TestItemFixture};
use rustide_text::LineIndex;
use rustide_user_interface::{
    AgentFolders, CHANGE_CLOSED_FILES, CommandDispatcher, FolderPlace, HintParts, HintedDeclaration, OPEN_SOLUTIONS, PUSH, READ_PROGRAM_OUTPUT, RUN_PROGRAMS,
    StateRegistry,
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::test_explorer_shell::{TestExplorerShell, report_of, test_of, text_in};

/// The state of the box.
const BOX: &str = "test-box";

/// The command that opens the box of a test.
const SHOW_TEST: &str = "test.show-test-at-hint";

/// The command that opens the box of the tests of a member.
const SHOW_TESTS: &str = "test.show-tests-of-member";

/// The agent.
const AGENT: AgentConnectionId = AgentConnectionId::new(7);

/// A word in every name, path and message that the agent must not learn.
const TELLING: &str = "Vault";

/// The one test that the agent may be told of.
const OPEN_TEST: &str = "Is_open";

/// The tests that it may not, each with whether its project and whether its source are in the folder of the agent.
const CLOSED_TESTS: [(&str, bool, bool); 3] =
    [("Vault_with_source_outside", true, false), ("Vault_with_project_outside", false, true), ("Vault_with_both_outside", false, false)];

/// The Test Explorer with tests in and outside of the folder of an agent.
struct Limits {
    /// The shell.
    shell: TestExplorerShell,
    /// The folder that the agent was given.
    inside: TempDir,
    /// A folder that it was not given.
    outside: TempDir,
}

impl Limits {
    /// Sets up the shell with the tests found: the one that the agent may know passed, and the others failed.
    ///
    /// # Errors
    ///
    /// Returns why the shell or the files could not be made.
    fn new() -> Result<Self, String> {
        let (inside, outside) = (folder()?, folder()?);
        let mut fixture = TestItemFixture::default();
        let place = |is_inside: bool, name: &str| if is_inside { inside.path().join(name) } else { outside.path().join(name) };
        let mut test = |name: &str, has_project: bool, has_source: bool| {
            let project = place(has_project, "Shop.csproj");
            TestItem { project_path: project, source: Some((place(has_source, "Tests.cs"), 9)), ..test_of(&mut fixture, "SafeTests", name, name, 9) }
        };
        let mut tests = vec![test(OPEN_TEST, true, true)];
        tests.extend(CLOSED_TESTS.map(|(name, has_project, has_source)| test(name, has_project, has_source)));
        let shell = TestExplorerShell::with_tests(tests.clone())?;
        let mut reports = vec![report_of(&tests, OPEN_TEST, TestState::Passed, 10, None)];
        reports.extend(CLOSED_TESTS.map(|(name, ..)| report_of(&tests, name, TestState::Failed, 10, Some("Vault message"))));
        shell.report(reports);
        shell.context.update(|app| AgentFolders::give(app, AGENT, vec![FolderPlace::new(inside.path()).follow()]));
        Ok(Self { shell, inside, outside })
    }

    /// Returns the path of the file `name` in the folder of the agent, or in the other one.
    fn file(&self, is_inside: bool, name: &str) -> PathBuf {
        if is_inside { self.inside.path().join(name) } else { self.outside.path().join(name) }
    }

    /// Returns a member in the file at `path` that the tests `names` use themselves.
    fn member(&self, path: &Path, names: &[&str]) -> HintedDeclaration {
        let caller = |project_path: PathBuf, name: &str| CallingMethod {
            project_path,
            type_name: "Shop.Tests.Orders.SafeTests".to_owned(),
            method_name: name.to_owned(),
        };
        let callers: Vec<CallingMethod> =
            names.iter().flat_map(|name| [true, false].map(|is_inside| caller(self.file(is_inside, "Shop.csproj"), name))).collect();
        HintedDeclaration {
            path: Arc::from(path),
            line: LineIndex::new(4),
            type_name: "Shop.Safe".to_owned(),
            member_name: "Open".to_owned(),
            callers: Arc::from(callers),
        }
    }

    /// Returns the member in the folder of the agent that all tests use.
    fn member_of_all(&self) -> HintedDeclaration {
        let names: Vec<&str> = CLOSED_TESTS.iter().map(|(name, ..)| *name).chain([OPEN_TEST]).collect();
        self.member(&self.file(true, "Safe.cs"), &names)
    }

    /// Returns the method of the test `name` in the file at `path`, at whose hint nothing is known to use it.
    fn method(&self, path: &Path, name: &str) -> HintedDeclaration {
        HintedDeclaration { type_name: "Shop.Tests.Orders.SafeTests".to_owned(), member_name: name.to_owned(), ..self.member(path, &[]) }
    }

    /// Opens a document whose caret is in `declaration`, and there the box with `command` as a person.
    fn open_box(&mut self, declaration: &HintedDeclaration, command: &'static str) {
        let document = self.shell.open_document(&declaration.path.to_string_lossy());
        let hinted = declaration.clone();
        document.update(&mut self.shell.context, |shown, _| shown.hinted = Some(hinted));
        assert_eq!(self.shell.run(command, &[]), CommandOutcome::Completed, "a person opens the box");
    }

    /// Does `work` as the agent while the permissions `names_on` are on, and lets what it started settle.
    fn as_the_agent<R>(&self, names_on: &[&'static str], work: impl FnOnce(&mut App) -> R) -> R {
        let permissions: BTreeSet<&'static str> = names_on.iter().copied().collect();
        let result = self.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(Some(AGENT)), permissions, work));
        self.shell.context.run_until_parked();
        result
    }

    /// Runs the command `id` as the agent while the permissions `names_on` are on.
    fn run_as_the_agent(&self, names_on: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        self.as_the_agent(names_on, |app| CommandDispatcher::run(CommandId::new(id), &arguments, app))
    }

    /// Returns the box as the agent reads it, after what has to be looked up for that.
    fn box_for_the_agent(&self) -> Value {
        self.as_the_agent(&[], |app| StateRegistry::prepare(app, BOX).detach());
        self.as_the_agent(&[], |app| StateRegistry::read(app, BOX)).unwrap_or_default()
    }

    /// Returns the glyph and the text of each part above `declaration` as the agent is told, and all that the parts say.
    fn parts_for_the_agent(&self, declaration: &HintedDeclaration) -> (Vec<(&'static str, Option<String>)>, String) {
        let parts = self.as_the_agent(&[], |app| HintParts::of(app).map(|registered| (registered.parts_of)(declaration, app))).unwrap_or_default();
        (parts.iter().map(|part| (part.icon, part.text.clone())).collect(), format!("{parts:?}"))
    }

    /// Returns the field `field` of every row that a person sees in the box.
    fn rows(&self, field: &str) -> Vec<String> {
        rows_of(&self.shell.state(BOX)).iter().map(|row| text_in(row, field)).collect()
    }

    /// Returns whether a run of tests goes on or was there.
    fn has_run(&self) -> bool {
        self.shell.run_state("isRunning") == json!(true) || self.shell.run_state("last") != Value::Null
    }
}

/// Makes a folder with a project and a file of tests.
///
/// # Errors
///
/// Returns why it could not be made.
fn folder() -> Result<TempDir, String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    for (name, text) in [("Shop.csproj", "<Project />"), ("Tests.cs", "class SafeTests;\n"), ("Safe.cs", "class Safe;\n"), ("Vault.cs", "class Vault;\n")] {
        fs::write(folder.path().join(name), text).map_err(|error| error.to_string())?;
    }
    Ok(folder)
}

/// Returns the rows of `state`, the state of the box.
fn rows_of(state: &Value) -> Vec<Value> {
    state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Covers TESTEXP-081 and TESTEXP-084: number and glyph above a member count only the tests that the agent may know, and one that only others use has no part.
#[test]
fn parts_when_some_tests_are_closed_to_an_agent_should_count_only_the_others() {
    // Arrange
    let limits = Limits::new().expect("the shell can be set up");
    let of_all = limits.member_of_all();
    let of_closed = limits.member(&limits.file(true, "Safe.cs"), &CLOSED_TESTS.map(|(name, ..)| name));

    // Act
    let person = limits.shell.context.read(|app| HintParts::of(app).map(|registered| (registered.parts_of)(&of_all, app))).unwrap_or_default();
    let (told, said) = limits.parts_for_the_agent(&of_all);
    let (told_of_closed, _) = limits.parts_for_the_agent(&of_closed);

    // Assert
    assert_eq!(person.iter().map(|part| (part.icon, part.text.clone())).collect::<Vec<_>>(), [("test-failed", Some("1/4 passing".to_owned()))]);
    assert_eq!(told, [("test-passed", Some("1/1 passing".to_owned()))]);
    assert!(!said.contains(TELLING) && !said.contains("Failed"), "{said}");
    assert_eq!(told_of_closed, []);
}

/// Covers TESTEXP-080 and TESTEXP-084: above the method of a test whose project or source is closed to the agent it is told of no part.
#[test]
fn parts_when_the_test_of_a_method_is_closed_to_an_agent_should_be_none() {
    let limits = Limits::new().expect("the shell can be set up");
    for (name, _, has_source) in CLOSED_TESTS {
        // Arrange
        let method = limits.method(&limits.file(has_source, "Tests.cs"), name);

        // Act
        let person = limits.shell.context.read(|app| HintParts::of(app).map(|registered| (registered.parts_of)(&method, app))).unwrap_or_default();
        let (told, _) = limits.parts_for_the_agent(&method);

        // Assert
        assert_eq!(person.len(), 1, "test: {name}");
        assert_eq!(told, [], "test: {name}");
    }
}

/// Covers TESTEXP-084: of the box that a person has open, the agent is told of the rows that it may know, and of the others neither name nor message, file,
/// number or selection.
#[test]
fn state_when_some_tests_of_the_box_are_closed_to_an_agent_should_have_only_the_others() {
    // Arrange
    let mut limits = Limits::new().expect("the shell can be set up");
    let member = limits.member_of_all();
    limits.open_box(&member, SHOW_TESTS);

    // Act
    let told = limits.box_for_the_agent();

    // Assert
    assert_eq!(limits.rows("name").len(), CLOSED_TESTS.len() + 1, "a person sees them all");
    let names: Vec<String> = rows_of(&told).iter().map(|row| text_in(row, "name")).collect();
    assert_eq!(names, [OPEN_TEST], "{told}");
    assert!(!told.to_string().contains(TELLING), "{told}");
    assert!(!told.to_string().contains(&*limits.outside.path().file_name().unwrap_or_default().to_string_lossy()), "{told}");
    assert_eq!(rows_of(&told).first().and_then(|row| row.get("isSelected")).cloned(), Some(json!(false)), "another row is selected");
}

/// Covers TESTEXP-084 with MCPOPTIONS-059: a box at a member in a file outside of the folders of the agent does not say which file that is.
#[test]
fn state_when_the_member_is_in_a_closed_file_should_not_name_the_file() {
    // Arrange
    let mut limits = Limits::new().expect("the shell can be set up");
    let member = limits.member(&limits.file(false, "Vault.cs"), &[OPEN_TEST]);
    limits.open_box(&member, SHOW_TESTS);

    // Act
    let told = limits.box_for_the_agent();

    // Assert
    assert!(limits.shell.state(BOX).to_string().contains(TELLING), "a person is told");
    assert!(!told.to_string().contains(TELLING), "{told}");
}

/// Covers TESTEXP-084 with MCPOPTIONS-059: an agent cannot open the box of a closed test, and what it is answered does not say that there is one.
#[test]
fn show_test_when_the_test_is_closed_to_an_agent_should_answer_as_if_there_were_none() {
    let mut answers = Vec::new();
    for name in [CLOSED_TESTS[1].0, "No_test_at_all"] {
        // Arrange
        let mut limits = Limits::new().expect("the shell can be set up");
        let method = limits.method(&limits.file(true, "Tests.cs"), name);
        let document = limits.shell.open_document(&method.path.to_string_lossy());
        document.update(&mut limits.shell.context, |shown, _| shown.hinted = Some(method));

        // Act
        let outcome = limits.run_as_the_agent(&[], SHOW_TEST, &[]);

        // Assert
        let message = if let CommandOutcome::Failed { message } = &outcome { message.clone() } else { String::new() };
        assert!(!message.is_empty(), "{name}: {outcome:?}");
        assert_eq!(limits.box_for_the_agent(), Value::Null, "{name}");
        answers.push(message.replace(name, ""));
    }
    assert_eq!(answers.first(), answers.last());
}

/// Covers TESTEXP-083 and TESTEXP-084: the key of a closed row is answered like one that no row has, and moves nothing.
#[test]
fn select_when_an_agent_names_a_closed_row_should_answer_as_if_it_were_not_there() {
    // Arrange
    let mut limits = Limits::new().expect("the shell can be set up");
    let member = limits.member_of_all();
    limits.open_box(&member, SHOW_TESTS);
    let before = limits.shell.state(BOX);
    let keys = rows_of(&before).into_iter().filter(|row| text_in(row, "name") != OPEN_TEST).map(|row| text_in(&row, "key"));
    let hostile = ["", "-1", "no key", "18446744073709551616", "../Vault"].map(str::to_owned);

    for key in keys.chain(hostile) {
        // Act
        let outcome = limits.run_as_the_agent(&[], "test-box.select", &[("row", &key)]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.contains(TELLING)), "key: {key}, {outcome:?}");
        assert_eq!(limits.shell.state(BOX), before, "key: {key}");
    }
}

/// Covers TESTEXP-083 and TESTEXP-084 with MCPOPTIONS-059: an agent does not get to a closed test that a person has selected, nor is it told where that is.
#[test]
fn go_to_test_when_the_selected_test_is_closed_to_an_agent_should_go_nowhere() {
    for command in ["test-box.go-to-test", "test-box.show-in-test-explorer"] {
        // Arrange
        let mut limits = Limits::new().expect("the shell can be set up");
        let member = limits.member_of_all();
        limits.open_box(&member, SHOW_TESTS);
        let (document, selected) = (limits.shell.active_document(), limits.shell.selected());

        // Act
        let outcome = limits.run_as_the_agent(&[], command, &[]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.contains(TELLING)), "{command}: {outcome:?}");
        assert_eq!((limits.shell.active_document(), limits.shell.selected()), (document, selected), "{command}");
    }
}

/// Covers TESTEXP-083 and TESTEXP-111: running from the box needs Run Programs, whatever else is on and whether a box is open or not, and without it nothing
/// happens at all.
#[test]
fn run_when_an_agent_may_not_run_programs_should_name_the_permission_and_do_nothing() {
    let others = [CHANGE_CLOSED_FILES.name, OPEN_SOLUTIONS.name, PUSH.name, READ_PROGRAM_OUTPUT.name];
    for has_box in [false, true] {
        for command in ["test-box.run", "test-box.run-all"] {
            // Arrange
            let mut limits = Limits::new().expect("the shell can be set up");
            if has_box {
                let member = limits.member(&limits.file(true, "Safe.cs"), &[OPEN_TEST]);
                limits.open_box(&member, SHOW_TESTS);
            }
            let before = limits.shell.state(BOX);

            // Act
            let outcomes = [&[][..], &others].map(|names_on| limits.run_as_the_agent(names_on, command, &[]));

            // Assert
            for outcome in outcomes {
                assert!(
                    matches!(&outcome, CommandOutcome::Failed { message } if message.contains(RUN_PROGRAMS.name)),
                    "{command}, box: {has_box}, {outcome:?}"
                );
            }
            assert_eq!(limits.shell.state(BOX), before, "{command}, box: {has_box}");
            assert!(!limits.has_run(), "{command}, box: {has_box}");
        }
    }
}
