//! The [`TestBoxService`] type: the parts that tests have in the line of the reference hints, and the box that a click on one opens (TESTEXP-080 to
//! TESTEXP-084).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{App, AppContext as _, Context, Entity, Global, Subscription};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin};
use rustide_text::LineIndex;
use rustide_user_interface::{
    CLOSE_HINT_BOX, CommandDispatcher, CommandEnablement, CommandHandler, FileAccess, HintPart, HintPartPlace, HintParts, HintedDeclaration, ListRows,
    ListSelection, RegistrationError, SelectionChange, SolutionService, StateRegistry, TextSurfaceHandle, active_document, hint_parts_changed, open_document,
    open_main_at_place, register_hint_parts,
};
use rustide_workspace::SourcePosition;
use serde_json::{Value, json};

use crate::{
    TestExplorerService, TestState,
    method_tests::{MethodTest, worst_state},
    result_text::kept_part,
    run_selection::TestName,
    test_box_view::TestBoxView,
    test_commands::{
        BOX_GO_TO_TEST, BOX_SELECT, BOX_SHOW_IN_TEST_EXPLORER, SHOW_TEST_AT_HINT, SHOW_TEST_AT_HINT_KEY, SHOW_TEST_EXPLORER, SHOW_TESTS_OF_MEMBER,
        SHOW_TESTS_OF_MEMBER_KEY, show_window_with,
    },
    test_duration::duration_text,
    test_explorer_service::solution_folder,
    test_model::test_name,
    test_run_service::TestRunService,
};

/// The state of the box.
const BOX_STATE: &str = "test-box";

/// What a command on the box says while none is open.
const NO_BOX: &str = "No box with tests is open.";

/// Which tests a part of the line and its box are about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoxSubject {
    /// The test that the method itself is.
    Test,
    /// The tests that use the member.
    Callers,
}

impl BoxSubject {
    /// Returns the id of the part.
    const fn part(self) -> &'static str {
        match self {
            Self::Test => "test",
            Self::Callers => "tests",
        }
    }

    /// Returns what the command says when there is no such test.
    const fn nothing(self) -> &'static str {
        match self {
            Self::Test => "This is no test, or it was not found yet.",
            Self::Callers => "No test that was found uses this itself.",
        }
    }
}

/// The tests of a box as a list shows them.
#[derive(Debug, Clone, Default)]
pub(crate) struct BoxTests(pub(crate) Arc<[MethodTest]>);

impl BoxTests {
    /// Creates the list of `tests`: failed, skipped, passed and not run ones, and by name in each (TESTEXP-082).
    fn sorted(tests: Vec<&MethodTest>) -> Self {
        let mut sorted: Vec<MethodTest> = tests.into_iter().cloned().collect();
        sorted.sort_by_cached_key(|test| (test.state, test.item.name.to_lowercase(), test.item.name.clone(), test.key));
        Self(Arc::from(sorted))
    }

    /// Returns the test with the row key `key`.
    fn get(&self, key: u64) -> Option<&MethodTest> {
        self.0.iter().find(|test| test.key == key)
    }
}

impl ListRows for BoxTests {
    type Key = u64;

    fn row_count(&self) -> usize {
        self.0.len()
    }

    fn key_at(&self, position: usize) -> Option<u64> {
        self.0.get(position).map(|test| test.key)
    }

    fn position(&self, key: u64) -> Option<usize> {
        self.0.iter().position(|test| test.key == key)
    }
}

/// The open box.
#[derive(Debug)]
struct OpenBox {
    /// The member at whose hint it is.
    declaration: HintedDeclaration,
    /// Which tests it is about.
    subject: BoxSubject,
    /// The tests as it shows them.
    tests: BoxTests,
    /// The selected one.
    selection: ListSelection<BoxTests>,
}

/// The service of the application.
struct MainTestBox(Entity<TestBoxService>);

impl Global for MainTestBox {}

/// What the tests put into the line of the reference hints, and the box that is open there. The editor draws both; it knows nothing of tests.
#[derive(Debug)]
pub(crate) struct TestBoxService {
    /// The tests.
    tests: Entity<TestExplorerService>,
    /// What runs them.
    run: Entity<TestRunService>,
    /// The open box, if there is one.
    open: Option<OpenBox>,
    /// What nothing is selected in while no box is open.
    no_selection: ListSelection<BoxTests>,
    /// Which change of the tests the editors were told of last.
    seen: u64,
    /// The subscriptions to the tests and the runs.
    _subscriptions: [Subscription; 2],
}

impl TestBoxService {
    /// Registers the parts of the hints and the state `test-box`, and creates the service.
    ///
    /// # Errors
    ///
    /// Returns a [`RegistrationError`] when something with the same name, or parts of the hints, are registered already.
    pub(crate) fn register(app: &mut App, tests: &Entity<TestExplorerService>, run: &Entity<TestRunService>) -> Result<Entity<Self>, RegistrationError> {
        let service = app.new(|context: &mut Context<'_, Self>| Self {
            tests: tests.clone(),
            run: run.clone(),
            open: None,
            no_selection: ListSelection::default(),
            seen: 0,
            _subscriptions: [
                context.observe(tests, |this, _, observer_context| this.follow(observer_context)),
                context.observe(run, |this, _, observer_context| this.follow(observer_context)),
            ],
        });
        app.set_global(MainTestBox(service.clone()));
        let (projects, parts, shown, closed) = (tests.clone(), tests.clone(), service.clone(), service.clone());
        register_hint_parts(
            app,
            HintParts {
                caller_projects: Rc::new(move |reader_app| projects.read(reader_app).rows().methods().projects()),
                parts_of: Rc::new(move |declaration, reader_app| parts_of(declaration, parts.read(reader_app), &FileAccess::now(reader_app))),
                box_view: Rc::new(move |focus, _, view_app| {
                    shown.read(view_app).open.as_ref()?;
                    Some(TestBoxView::hint_box(&shown, focus, view_app))
                }),
                box_closed: Rc::new(move |closed_app| {
                    closed.update(closed_app, |this, context| {
                        this.open = None;
                        context.notify();
                    });
                }),
            },
        )?;
        let read = service.clone();
        StateRegistry::register(
            app,
            BOX_STATE,
            "The box with tests that a part of a reference hint has opened over the text, or null while none is open: the path of the file and the line of the member, isTest, whether it is about the test that this method is rather than the tests that use it, isRunning, whether tests run, so that what it shows is from before and nothing can be started, and rows, the tests from top to bottom, each with its key, by which test-box.select names it, its name, fully qualified name, state (failed, skipped, passed or notRun), duration, message as far as it is kept, whether it is selected, and the file and line of its source. A name and a fully qualified name are given by their first 4,096 characters.",
            Rc::new(move |reader_app| read.read(reader_app).state(reader_app)),
        )
        .map_err(|id| RegistrationError::DuplicateState { id })?;
        Ok(service)
    }

    /// Returns the handlers of the commands of the parts and the box of `service`, except those that run tests.
    pub(crate) fn handlers(service: &Entity<Self>, solution: &Entity<SolutionService>) -> Vec<(CommandId, CommandHandler)> {
        let opener = |subject: BoxSubject| -> CommandHandler {
            let opened = service.clone();
            Rc::new(move |arguments, app| Self::show(&opened, subject, arguments, app))
        };
        let (selecting, going, open, showing) = (service.clone(), service.clone(), solution.clone(), service.clone());
        let select: CommandHandler = Rc::new(move |arguments, app| selecting.update(app, |this, context| this.select(arguments, context)));
        let go_to_test: CommandHandler = Rc::new(move |_, app| {
            let access = FileAccess::now(app);
            let (path, line) = going.read(app).place_of_selected(solution_folder(&open, app), &access)?;
            access.check(&path, None)?;
            close_box(app);
            let position = SourcePosition { line, column: None };
            open_main_at_place(&path, Some(position..position), app)
        });
        let show_in_explorer: CommandHandler = Rc::new(move |_, app| {
            let (key, tests) = {
                let this = showing.read(app);
                (this.selected_test(&FileAccess::now(app)).ok_or_else(|| NO_BOX.to_owned())?.key, this.tests.clone())
            };
            close_box(app);
            tests.update(app, |shown, _| shown.reveal(key));
            show_window_with(SHOW_TEST_EXPLORER, &CommandArguments::default(), "Rustide runs without the Test Explorer here.", app)
        });
        vec![
            (SHOW_TEST_AT_HINT, opener(BoxSubject::Test)),
            (SHOW_TESTS_OF_MEMBER, opener(BoxSubject::Callers)),
            (BOX_SELECT, select),
            (BOX_GO_TO_TEST, go_to_test),
            (BOX_SHOW_IN_TEST_EXPLORER, show_in_explorer),
        ]
    }

    /// Says that the commands on the box of `service` can run while one is open. To be called once they are registered.
    pub(crate) fn enable_commands(service: &Entity<Self>, app: &mut App) {
        let open = service.clone();
        let is_open: CommandEnablement = Rc::new(move |enabled_app: &App| open.read(enabled_app).open.is_some());
        for id in [BOX_SELECT, BOX_GO_TO_TEST, BOX_SHOW_IN_TEST_EXPLORER] {
            CommandDispatcher::set_enablement(app, id, Rc::clone(&is_open));
        }
    }

    /// Returns whether a box is open in `app`.
    pub(crate) fn is_open(app: &App) -> bool {
        app.try_global::<MainTestBox>().is_some_and(|main| main.0.read(app).open.is_some())
    }

    /// Returns what names the tests of the open box that whoever asks may know of: all, or the selected one unless `is_all`.
    ///
    /// # Errors
    ///
    /// Returns that no box is open.
    pub(crate) fn tests_to_run(app: &App, is_all: bool) -> Result<Vec<TestName>, String> {
        let service = app.try_global::<MainTestBox>().ok_or_else(|| NO_BOX.to_owned())?.0.read(app);
        let open = service.open.as_ref().ok_or_else(|| NO_BOX.to_owned())?;
        let selected = open.selection.current(&open.tests);
        let access = FileAccess::now(app);
        let chosen = open.tests.0.iter().filter(|test| (is_all || Some(test.key) == selected) && test.is_told_to(&access));
        let names: Vec<TestName> = chosen.map(|test| test_name(&test.item)).collect();
        if names.is_empty() { Err(NO_BOX.to_owned()) } else { Ok(names) }
    }

    /// Opens the box about `subject` at the hint that `arguments` name, or at the one of the member with the caret.
    fn show(service: &Entity<Self>, subject: BoxSubject, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let surface = surface_of(arguments, app)?;
        let declaration = surface.hinted_declaration(line_of(arguments)?, app)?;
        let tests = {
            let access = FileAccess::now(app);
            let of_subject = tests_about(subject, &declaration, service.read(app).tests.read(app), &access);
            BoxTests::sorted(of_subject)
        };
        if tests.0.is_empty() {
            return Err(subject.nothing().to_owned());
        }
        surface.open_hint_box(declaration.line, subject.part(), app)?;
        service.update(app, |this, context| {
            let mut open = OpenBox { declaration, subject, tests, selection: ListSelection::default() };
            open.select_first();
            this.open = Some(open);
            context.notify();
        });
        Ok(())
    }

    /// Handles [`BOX_SELECT`].
    fn select(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let open = self.open.as_mut().ok_or_else(|| NO_BOX.to_owned())?;
        let text = arguments.get("row").unwrap_or_default();
        let access = FileAccess::now(context);
        let known = text.parse::<u64>().ok().filter(|key| open.tests.get(*key).is_some_and(|test| test.is_told_to(&access)));
        let key = known.ok_or_else(|| "row must be the key of a test in the box, as the state test-box lists it.".to_owned())?;
        drop(open.selection.select(&open.tests, key, SelectionChange::Only));
        context.notify();
        Ok(())
    }

    /// Lets the editors draw the parts again when the tests have changed, and shows the new results in the box unless a run goes on (TESTEXP-082).
    fn follow(&mut self, context: &mut Context<'_, Self>) {
        let sequence = self.tests.read(context).rows().sequence();
        if self.seen != sequence {
            self.seen = sequence;
            context.defer(hint_parts_changed);
        }
        if self.open.is_none() {
            return;
        }
        if !self.run.read(context).is_running() {
            self.refresh_box(context);
        }
        context.notify();
    }

    /// Shows the tests of the box as they are now, and closes it when none is left.
    fn refresh_box(&mut self, context: &mut Context<'_, Self>) {
        let Some(open) = &mut self.open else { return };
        let everything = FileAccess::of(context, CommandOrigin::User);
        let selected = open.selection.current(&open.tests);
        open.tests = BoxTests::sorted(tests_about(open.subject, &open.declaration, self.tests.read(context), &everything));
        match selected.filter(|key| open.tests.get(*key).is_some()) {
            Some(key) => drop(open.selection.select(&open.tests, key, SelectionChange::Only)),
            None => open.select_first(),
        }
        if open.tests.0.is_empty() {
            context.defer(close_box);
        }
    }

    /// Returns the tests that the box shows.
    pub(crate) fn box_tests(&self) -> BoxTests {
        self.open.as_ref().map_or_default(|open| open.tests.clone())
    }

    /// Returns which of them is selected.
    pub(crate) fn selection(&self) -> &ListSelection<BoxTests> {
        self.open.as_ref().map_or(&self.no_selection, |open| &open.selection)
    }

    /// Returns the test that the box shows alone, or `None` when it shows a table (TESTEXP-082).
    pub(crate) fn only_test(&self) -> Option<&MethodTest> {
        let open = self.open.as_ref().filter(|open| open.subject == BoxSubject::Test)?;
        match open.tests.0.as_ref() {
            [test] => Some(test),
            _ => None,
        }
    }

    /// Returns the selected test, or `None` when `access` does not allow to tell of it (TESTEXP-084).
    fn selected_test(&self, access: &FileAccess) -> Option<&MethodTest> {
        let open = self.open.as_ref()?;
        open.tests.get(open.selection.current(&open.tests)?).filter(|test| test.is_told_to(access))
    }

    /// Returns the file and the line of the selected test, of which `access` has to allow to tell, while the solution in `folder` is open.
    fn place_of_selected(&self, folder: Option<&Path>, access: &FileAccess) -> Result<(PathBuf, u32), String> {
        let test = self.selected_test(access).ok_or_else(|| NO_BOX.to_owned())?;
        let (path, line) = test.item.openable_source(folder).ok_or_else(|| "The source of the selected test is not known.".to_owned())?;
        Ok((path.to_path_buf(), line))
    }

    /// Returns the state of the box, with the tests that whoever asks may know of (TESTEXP-084).
    fn state(&self, app: &App) -> Value {
        let access = FileAccess::now(app);
        let Some(open) = self.open.as_ref().filter(|open| access.check(&open.declaration.path, None).is_ok()) else { return Value::Null };
        let selected = open.selection.current(&open.tests);
        let row = |test: &MethodTest| {
            json!({
                "key": test.key.to_string(),
                "name": kept_part(&test.item.name).0,
                "fullyQualifiedName": kept_part(&test.item.fully_qualified_name).0,
                "state": test.state.name(),
                "duration": test.duration_microseconds.map(duration_text),
                "message": test.message(),
                "isSelected": Some(test.key) == selected,
                "file": test.item.source.as_ref().map(|(path, _)| path.to_string_lossy()),
                "line": test.item.source.as_ref().map(|(_, line)| *line),
            })
        };
        json!({
            "path": open.declaration.path.to_string_lossy(),
            "line": open.declaration.line.get().saturating_add(1),
            "isTest": open.subject == BoxSubject::Test,
            "isRunning": self.run.read(app).is_running(),
            "rows": open.tests.0.iter().filter(|test| test.is_told_to(&access)).map(row).collect::<Vec<_>>(),
        })
    }
}

impl OpenBox {
    /// Selects the first test.
    fn select_first(&mut self) {
        self.selection = ListSelection::default();
        if let Some(first) = self.tests.key_at(0) {
            drop(self.selection.select(&self.tests, first, SelectionChange::Only));
        }
    }
}

/// Closes the box in the way in which every box of a hint is closed.
fn close_box(app: &mut App) {
    let outcome = CommandDispatcher::run(CLOSE_HINT_BOX, &CommandArguments::default(), app);
    tracing::debug!(?outcome, "the box with tests was closed");
}

/// Returns the text of the open document that the argument `path` names, or of the active one.
fn surface_of(arguments: &CommandArguments, app: &App) -> Result<TextSurfaceHandle, String> {
    let document = match FileAccess::now(app).path_argument(arguments, "path")? {
        Some(path) => open_document(app, &path).ok_or_else(|| format!("{} is not open.", path.display()))?,
        None => active_document(app).ok_or_else(|| "No document is open.".to_owned())?,
    };
    document.text_surface(app)?.ok_or_else(|| "The document shows no text.".to_owned())
}

/// Returns the line that the argument `line` names, counted from 1 there.
fn line_of(arguments: &CommandArguments) -> Result<Option<LineIndex>, String> {
    let Some(text) = arguments.get("line") else { return Ok(None) };
    let index = text.parse::<usize>().ok().and_then(|number| number.checked_sub(1));
    index.map(|found| Some(LineIndex::new(found))).ok_or_else(|| format!("line {text} is not a line number"))
}

/// Returns the tests about `subject` of the member `declaration` that `access` lets be known.
fn tests_about<'app>(subject: BoxSubject, declaration: &HintedDeclaration, tests: &'app TestExplorerService, access: &FileAccess) -> Vec<&'app MethodTest> {
    let methods = tests.rows().methods();
    let mut found = match subject {
        BoxSubject::Test => methods.at(declaration),
        BoxSubject::Callers => methods.that_call(declaration),
    };
    found.retain(|test| test.is_told_to(access));
    found
}

/// Returns the parts of the line above `declaration` (TESTEXP-080, TESTEXP-081).
fn parts_of(declaration: &HintedDeclaration, tests: &TestExplorerService, access: &FileAccess) -> Vec<HintPart> {
    let itself = tests_about(BoxSubject::Test, declaration, tests, access);
    let callers = tests_about(BoxSubject::Callers, declaration, tests, access);
    let part = |subject: BoxSubject, found: &[&MethodTest]| {
        let state = worst_state(found.iter().copied());
        let passed = found.iter().filter(|test| test.state == TestState::Passed).count();
        let (place, text, what, key, command) = match subject {
            BoxSubject::Test => (HintPartPlace::Before, None, "Show the result of this test", SHOW_TEST_AT_HINT_KEY, SHOW_TEST_AT_HINT),
            BoxSubject::Callers => {
                let text = format!("{passed}/{} passing", found.len());
                (HintPartPlace::After, Some(text), "Show the tests that use this", SHOW_TESTS_OF_MEMBER_KEY, SHOW_TESTS_OF_MEMBER)
            }
        };
        HintPart { id: subject.part(), place, icon: state.icon(false), text, tooltip: format!("{}. {what} ({key})", state.label()), command }
    };
    let subjects = [(BoxSubject::Test, itself), (BoxSubject::Callers, callers)];
    subjects.iter().filter(|(_, found)| !found.is_empty()).map(|(subject, found)| part(*subject, found)).collect()
}
