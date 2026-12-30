//! The [`TestExplorerService`] type.

use std::{
    collections::HashMap,
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, Context, Entity, Global, Subscription, Task};
use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::{
    CommandDispatcher, CommandEnablement, CommandHandler, FileAccess, ListSelection, RegistrationError, RowExpansion, SelectionChange, SolutionBuildEvent,
    SolutionBuilds, SolutionService, StatePart, StateRegistry, drop_in_background, open_main_at_place,
};
use rustide_workspace::SourcePosition;
use serde_json::{Value, json};

use crate::{
    TestItem, TestReport,
    folded_groups::FoldedGroups,
    result_text::{ResultTexts, kept_part},
    test_commands::{
        CLEAR_ALL_RESULTS, CLEAR_ALL_RESULTS_IN_VIEW, CLEAR_RESULTS, COLLAPSE, COLLAPSE_ALL, EXPAND, EXPAND_ALL, GO_TO_TEST, NOTHING_TO_ACT_ON, OPEN_TEST_LOG,
        RUNS_TESTS, SELECT,
    },
    test_duration::duration_text,
    test_model::TestModel,
    test_progress::TestProgress,
    test_rows::{TestRow, TestRows},
};

/// The service of the application.
struct MainTestExplorer(Entity<TestExplorerService>);

impl Global for MainTestExplorer {}

/// Something that is done to the tests on a background thread.
pub(crate) type ModelChange = Box<dyn FnOnce(&mut TestModel) + Send>;

/// Returns the folder of the solution that is open in `solution`, if one is.
pub(crate) fn solution_folder<'app>(solution: &Entity<SolutionService>, app: &'app App) -> Option<&'app Path> {
    solution.read(app).session().map(|session| session.solution().folder())
}

/// Returns what a state holds of `text`, which a row has or lacks: its kept part, and whether it was cut (TESTEXP-130).
fn kept_text(text: Option<&str>) -> (Option<&str>, bool) {
    text.map_or((None, false), |whole| {
        let (kept, is_cut) = kept_part(whole);
        (Some(kept), is_cut)
    })
}

/// The tests of the open solution with their results, and what of them the Test Explorer shows: which groups are unfolded and which rows are selected.
///
/// Whatever finds or runs tests hands them over here, with [`Self::replace_tests`] and [`Self::report`]; that need not be a .NET test project. The tests can
/// be tens of thousands, so nothing here works through them on the user interface thread: the changes are made on a background thread, in the order in which
/// they were asked for, and that thread also makes the rows that the list shows afterwards. Changes that wait together are shown together.
#[derive(Debug)]
pub struct TestExplorerService {
    /// Takes the changes, in their order.
    changes: Sender<ModelChange>,
    /// The rows that the list shows.
    rows: TestRows,
    /// Which of the rows are selected.
    selection: ListSelection<TestRows>,
    /// The row to select as soon as it is shown, and then to scroll to.
    revealed: Option<u64>,
    /// Makes the changes and shows the rows. It owns the tests and their tree.
    _changing: Task<()>,
    /// Hears of the builds of the solution, which make results outdated (TESTEXP-025).
    _following_builds: Subscription,
}

impl TestExplorerService {
    /// Returns the service of `app`, which is created when there is none yet.
    pub fn global(app: &mut App) -> Entity<Self> {
        if let Some(main) = app.try_global::<MainTestExplorer>() {
            return main.0.clone();
        }
        let service = app.new(|context| {
            let (changes, waiting) = async_channel::unbounded();
            let builds = SolutionBuilds::global(context);
            let following_builds = context.subscribe(&builds, |this: &mut Self, _, event: &SolutionBuildEvent, _| this.follow_build(event));
            Self {
                changes,
                rows: TestRows::default(),
                selection: ListSelection::default(),
                revealed: None,
                _changing: Self::make_changes(waiting, context),
                _following_builds: following_builds,
            }
        });
        app.set_global(MainTestExplorer(service.clone()));
        service
    }

    /// Follows the builds of the solution, whichever feature builds and whoever asked for the build: when one has ended, the results that the tests of
    /// the projects it built again have by then are outdated (TESTEXP-025). What a run brings afterwards is new.
    fn follow_build(&self, event: &SolutionBuildEvent) {
        match event {
            SolutionBuildEvent::Started { .. } => {}
            SolutionBuildEvent::Ended { rebuilt_project_paths, .. } => {
                if !rebuilt_project_paths.is_empty() {
                    let rebuilt = Arc::clone(rebuilt_project_paths);
                    self.change(move |model| model.outdate_results(&rebuilt));
                }
            }
        }
    }

    /// Returns what makes each of the changes `waiting` to the tests, all that wait at once on a background thread, and then shows the rows.
    fn make_changes(waiting: Receiver<ModelChange>, context: &Context<'_, Self>) -> Task<()> {
        context.spawn(async move |service, task_context| {
            let mut model = TestModel::default();
            while let Ok(first) = waiting.recv().await {
                let mut together = vec![first];
                while let Ok(next) = waiting.try_recv() {
                    together.push(next);
                }
                let changed = task_context.background_executor().spawn(async move {
                    for change in together {
                        change(&mut model);
                    }
                    let rows = model.snapshot();
                    (model, rows)
                });
                let (returned, rows) = changed.await;
                model = returned;
                if service.update(task_context, |this, update_context| this.show(rows, update_context)).is_err() {
                    tracing::debug!("the Test Explorer's service was dropped before its rows were made");
                    return;
                }
            }
        })
    }

    /// Takes `tests` as all tests of the solution. A test that was there before keeps its result, and groups stay as they were folded.
    pub fn replace_tests(&self, tests: Vec<TestItem>) {
        self.change(move |model| model.replace_tests(tests));
    }

    /// Takes the results `reports`. One for a test that is not there is left out.
    pub fn report(&self, reports: Vec<TestReport>) {
        self.change(move |model| model.report(reports));
    }

    /// Folds the groups `folded` and unfolds all others, as they were when the solution was closed (SOLSTATE-043).
    pub(crate) fn put_back(&mut self, folded: FoldedGroups) {
        // What is remembered is taken from the rows, and may be asked for before the model has made new ones.
        self.rows = self.rows.clone().with_folded(folded.clone());
        self.change(move |model| model.put_back(folded));
    }

    /// Returns the rows that the list shows.
    pub(crate) const fn rows(&self) -> &TestRows {
        &self.rows
    }

    /// Returns which rows are selected.
    pub(crate) const fn selection(&self) -> &ListSelection<TestRows> {
        &self.selection
    }

    /// Returns the selected rows that are still shown, top to bottom.
    pub(crate) fn selected_rows(&self) -> Vec<&TestRow> {
        let mut selected: Vec<(usize, &TestRow)> = self.selection.keys().filter_map(|key| self.rows.position_and_row(key)).collect();
        selected.sort_unstable_by_key(|(position, _)| *position);
        selected.into_iter().map(|(_, row)| row).collect()
    }

    /// Makes `change` to the tests on a background thread, after the changes asked for before, and shows the rows as they are afterwards.
    pub(crate) fn change(&self, change: impl FnOnce(&mut TestModel) + Send + 'static) {
        if self.changes.try_send(Box::new(change)).is_err() {
            tracing::debug!("a change of the tests was dropped because nothing makes changes any more");
        }
    }

    /// Asks `question` of the tests as they are after the changes asked for before, and returns what receives the answer.
    pub(crate) fn ask<Answer: Send + 'static>(&self, question: impl FnOnce(&mut TestModel) -> Answer + Send + 'static) -> Receiver<Answer> {
        let (answering, answer) = async_channel::bounded(1);
        self.change(move |model| {
            if answering.try_send(question(model)).is_err() {
                tracing::debug!("nobody waits for an answer about the tests any more");
            }
        });
        answer
    }

    /// Selects the test with the row key `key`, whose groups are unfolded for that (TESTEXP-083).
    pub(crate) fn reveal(&mut self, key: u64) {
        self.revealed = Some(key);
        self.change(move |model| model.unfold_around(key));
    }

    /// Returns the row that was to be selected and is by now, once.
    pub(crate) fn take_revealed(&mut self) -> Option<u64> {
        self.revealed.take_if(|key| self.selection.contains(*key))
    }

    /// Shows `rows`, unless later ones are shown already (AGENTS.md rule 25).
    fn show(&mut self, rows: TestRows, context: &mut Context<'_, Self>) {
        if rows.sequence() <= self.rows.sequence() {
            return;
        }
        drop_in_background(mem::replace(&mut self.rows, rows), context);
        if let Some(key) = self.revealed.filter(|key| self.rows.row(*key).is_some()) {
            self.select(key, SelectionChange::Only, context);
        }
        context.notify();
    }

    /// Selects the row `key` in the way `change` says.
    fn select(&mut self, key: u64, change: SelectionChange, context: &mut Context<'_, Self>) {
        if let Some(replaced) = self.selection.select(&self.rows, key, change) {
            drop_in_background(replaced, context);
        }
        context.notify();
    }

    /// Returns the rows that a command with `arguments` acts on: the one its argument `row` names, or else the selected ones.
    fn rows_of(&self, arguments: &CommandArguments) -> Result<Vec<&TestRow>, String> {
        let Some(text) = arguments.get("row") else { return Ok(self.selected_rows()) };
        let key = text.parse::<u64>().map_err(|_| format!("row must be the key of a row, as the state test-explorer.tests lists it, not \"{text}\""))?;
        self.rows.row(key).map(|row| vec![row]).ok_or_else(|| format!("The list shows no row with the key {key}."))
    }

    /// Returns the keys of the rows that a command with `arguments` acts on: the one its argument `row` names, or else the selected ones.
    ///
    /// # Errors
    ///
    /// Returns what to tell whoever ran the command when `row` names no row that the list shows.
    pub(crate) fn keys_of(&self, arguments: &CommandArguments) -> Result<Vec<u64>, String> {
        Ok(self.rows_of(arguments)?.into_iter().map(|row| row.key).collect())
    }

    /// Handles `test.select`: selects the row that `row` names, or the tests whose fully qualified names `fullNames` lists, one in a line.
    fn run_select(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let change = match arguments.get("selection") {
            None => SelectionChange::Only,
            Some(text) => SelectionChange::from_name(text).ok_or_else(|| format!("selection must be only, toggle or range, not \"{text}\""))?,
        };
        if let Some(names) = arguments.get("fullNames") {
            let keys = self.keys_of_names(names)?;
            for (index, key) in keys.into_iter().enumerate() {
                self.select(key, if index == 0 { change } else { SelectionChange::Toggle }, context);
            }
            return Ok(());
        }
        if arguments.get("row").is_none() {
            return Err("The command needs row, the key of a row, or fullNames, the fully qualified names of tests.".to_owned());
        }
        for key in self.keys_of(arguments)? {
            self.select(key, change, context);
        }
        Ok(())
    }

    /// Returns the keys of the shown tests whose fully qualified name is a line of `names`, top to bottom. Each name must have one.
    ///
    /// The rows are gone through once, and each of their names is looked up among the wanted ones without being copied, so the work grows with the rows
    /// and with the names, not with both together.
    fn keys_of_names(&self, names: &str) -> Result<Vec<u64>, String> {
        let wanted: Vec<&str> = names.lines().map(str::trim).filter(|name| !name.is_empty()).collect();
        if wanted.is_empty() {
            return Err("fullNames must hold the fully qualified name of a test, or several, one in a line.".to_owned());
        }
        let mut is_shown: HashMap<&str, bool> = wanted.iter().map(|name| (*name, false)).collect();
        let mut keys = Vec::new();
        for row in self.rows.rows() {
            let Some(test) = &row.test else { continue };
            if let Some(is_found) = is_shown.get_mut(test.fully_qualified_name.as_str()) {
                *is_found = true;
                keys.push(row.key);
            }
        }
        if let Some(missing) = wanted.iter().find(|name| is_shown.get(*name) == Some(&false)) {
            return Err(format!("The list shows no test named {missing}. A test in a folded group is shown when the group is unfolded."));
        }
        Ok(keys)
    }

    /// Handles `test.expand` and `test.collapse`: unfolds or folds the groups among the rows the command acts on, with all groups in them unless the argument
    /// `deep` is `false`.
    fn run_set_expanded(&self, arguments: &CommandArguments, is_expanded: bool) -> Result<(), String> {
        let is_deep = match arguments.get("deep") {
            None | Some("true") => true,
            Some("false") => false,
            Some(text) => return Err(format!("deep must be true or false, not \"{text}\"")),
        };
        let groups: Vec<u64> = self.rows_of(arguments)?.into_iter().filter(|row| row.expansion != RowExpansion::None).map(|row| row.key).collect();
        if groups.is_empty() {
            return Err("No group is selected.".to_owned());
        }
        self.change(move |model| model.set_expanded(&groups, is_expanded, is_deep));
        Ok(())
    }

    /// Handles `test.clear-results`: makes the tests of the rows the command acts on not run.
    fn run_clear_results(&self, arguments: &CommandArguments) -> Result<(), String> {
        let rows = self.keys_of(arguments)?;
        if rows.is_empty() {
            return Err("No test is selected.".to_owned());
        }
        self.change(move |model| model.clear_results(Some(&rows)));
        Ok(())
    }

    /// Returns the file and the place of the test that `test.go-to-test` goes to while the solution in `solution_folder` is open: the one of the row the
    /// command acts on. A file that may not be opened counts as none (TESTEXP-027).
    fn place_of(&self, arguments: &CommandArguments, solution_folder: Option<&Path>) -> Result<(PathBuf, SourcePosition), String> {
        let rows = self.rows_of(arguments)?;
        let [row] = rows.as_slice() else { return Err("Go To Test needs one selected test.".to_owned()) };
        let test = row.test.as_ref().ok_or_else(|| format!("{} is a group, not a test.", row.name))?;
        let (path, line) = test.openable_source(solution_folder).ok_or_else(|| {
            let reason = if test.source.is_some() { "what the test program names is no file that Rustide opens" } else { "the test program does not name it" };
            format!("The source of {} is not known: {reason}.", test.fully_qualified_name)
        })?;
        Ok((path.to_path_buf(), SourcePosition { line, column: None }))
    }

    /// Returns the texts of the result of the test that `test.go-to-stack-entry` acts on: the one of the row that a command with `arguments` acts on.
    /// `None` when the test has no result.
    ///
    /// # Errors
    ///
    /// Returns what to tell whoever ran the command when it acts on no row, on several, or on a group.
    pub(crate) fn result_texts_of(&self, arguments: &CommandArguments) -> Result<Option<&Arc<ResultTexts>>, String> {
        let rows = self.rows_of(arguments)?;
        let [row] = rows.as_slice() else { return Err("Go To Stack Trace Entry needs one selected test.".to_owned()) };
        if row.test.is_none() {
            return Err(format!("{} is a group, not a test.", row.name));
        }
        Ok(row.texts.as_ref())
    }

    /// Returns the long state `test-explorer.tests`: the rows of `part` with all that the list shows of each (TESTEXP-112).
    fn tests_state(&self, part: StatePart) -> Value {
        let rows = self.rows.rows();
        let listed = part.read_items(rows.iter().skip(part.start()).map(|row| self.row_state(row)));
        json!({ "rows": listed, "rowCount": rows.len(), "firstRow": part.start(), "testCount": self.rows.test_count() })
    }

    /// Returns the row `row` as the state `test-explorer.tests` lists it. Each text that a test program chose is given as far as a state keeps a text,
    /// with a field beside it that says whether it was cut (TESTEXP-130).
    fn row_state(&self, row: &TestRow) -> Value {
        let test = row.test.as_deref();
        let source = test.and_then(|found| found.source.as_ref());
        let expansion = match row.expansion {
            RowExpansion::None => Value::Null,
            RowExpansion::Collapsed => json!("collapsed"),
            RowExpansion::Expanded => json!("expanded"),
        };
        let (project_path, file_path) = (test.map(|found| found.project_path.to_string_lossy()), source.map(|(path, _)| path.to_string_lossy()));
        let (name, is_name_cut) = kept_part(&row.name);
        let (full_name, is_full_name_cut) = kept_text(test.map(|found| found.fully_qualified_name.as_str()));
        let (project, is_project_cut) = kept_text(project_path.as_deref());
        let (target_framework, is_target_framework_cut) = kept_text(test.map(|found| found.target_framework.as_str()));
        let (file, is_file_cut) = kept_text(file_path.as_deref());
        json!({
            "key": row.key.to_string(),
            "level": row.level,
            "name": name,
            "isNameCut": is_name_cut,
            "kind": row.kind.name(),
            "testCount": row.test_count,
            "state": row.state.name(),
            "progress": row.progress.map(TestProgress::name),
            "isOutdated": row.is_outdated,
            "duration": row.duration_microseconds.map(duration_text),
            "durationMicroseconds": row.duration_microseconds,
            "message": row.message(),
            "isMessageCut": row.is_message_cut(),
            "expansion": expansion,
            "isSelected": self.selection.contains(row.key),
            "fullyQualifiedName": full_name,
            "isFullyQualifiedNameCut": is_full_name_cut,
            "project": project,
            "isProjectCut": is_project_cut,
            "targetFramework": target_framework,
            "isTargetFrameworkCut": is_target_framework_cut,
            "file": file,
            "isFileCut": is_file_cut,
            "line": source.map(|(_, line)| *line),
        })
    }

    /// Returns whether exactly one row is selected and it is a test, which Go To Test and Open Test Log need (TESTEXP-060). This looks at one row.
    fn is_one_test_selected(&self) -> bool {
        let selected = self.selection.current_selected(&self.rows).and_then(|key| self.rows.row(key));
        self.selection.count() == 1 && selected.is_some_and(|row| row.test.is_some())
    }

    /// Returns the handlers of the commands that act on the tests of `service` without a window, which are those of the solution that is open in `solution`.
    pub(crate) fn handlers(service: &Entity<Self>, solution: &Entity<SolutionService>) -> Vec<(CommandId, CommandHandler)> {
        let handler = |handle: fn(&mut Self, &CommandArguments, &mut Context<'_, Self>) -> Result<(), String>| -> CommandHandler {
            let handling = service.clone();
            Rc::new(move |arguments, handler_app| handling.update(handler_app, |this, context| handle(this, arguments, context)))
        };
        let clear_all: fn(&mut Self, &CommandArguments, &mut Context<'_, Self>) -> Result<(), String> = |this, _, _| {
            this.change(|model| model.clear_results(None));
            Ok(())
        };
        let (going, open) = (service.clone(), solution.clone());
        let go_to_test: CommandHandler = Rc::new(move |arguments, handler_app| {
            let (path, position) = going.read(handler_app).place_of(arguments, solution_folder(&open, handler_app))?;
            FileAccess::now(handler_app).check(&path, None)?;
            open_main_at_place(&path, Some(position..position), handler_app)
        });
        vec![
            (SELECT, handler(Self::run_select)),
            (EXPAND, handler(|this, arguments, _| this.run_set_expanded(arguments, true))),
            (COLLAPSE, handler(|this, arguments, _| this.run_set_expanded(arguments, false))),
            (
                EXPAND_ALL,
                handler(|this, _, _| {
                    this.change(TestModel::expand_all);
                    Ok(())
                }),
            ),
            (
                COLLAPSE_ALL,
                handler(|this, _, _| {
                    this.change(TestModel::collapse_all);
                    Ok(())
                }),
            ),
            (CLEAR_RESULTS, handler(|this, arguments, _| this.run_clear_results(arguments))),
            (CLEAR_ALL_RESULTS_IN_VIEW, handler(clear_all)),
            (CLEAR_ALL_RESULTS, handler(clear_all)),
            (GO_TO_TEST, go_to_test),
        ]
    }

    /// Registers the state `test-explorer.tests`, and says when the commands of the Test Explorer that do not start or cancel a run can run: those that act
    /// on all tests while there are tests, those that act on one test while one is selected, and those that will run tests in another way while a solution
    /// is open in `solution`. No run can be repeated under the debugger and no filter is on yet, so Debug Last Run and Clear All Filters cannot run
    /// (TESTEXP-002, TESTEXP-030).
    ///
    /// # Errors
    ///
    /// Returns a [`RegistrationError`] when the state is registered already.
    pub(crate) fn register_state(app: &mut App, service: &Entity<Self>, solution: &Entity<SolutionService>) -> Result<(), RegistrationError> {
        let has_tests = service.clone();
        let any_test: CommandEnablement = Rc::new(move |enabled_app: &App| has_tests.read(enabled_app).rows.test_count() > 0);
        for id in [EXPAND_ALL, COLLAPSE_ALL, CLEAR_ALL_RESULTS, CLEAR_ALL_RESULTS_IN_VIEW] {
            CommandDispatcher::set_enablement(app, id, Rc::clone(&any_test));
        }
        let has_selection = service.clone();
        CommandDispatcher::set_enablement(app, CLEAR_RESULTS, Rc::new(move |enabled_app: &App| has_selection.read(enabled_app).selection.count() > 0));
        let has_one_test = service.clone();
        let one_test: CommandEnablement = Rc::new(move |enabled_app: &App| has_one_test.read(enabled_app).is_one_test_selected());
        for id in [GO_TO_TEST, OPEN_TEST_LOG] {
            CommandDispatcher::set_enablement(app, id, Rc::clone(&one_test));
        }
        let open = solution.clone();
        let with_solution: CommandEnablement = Rc::new(move |enabled_app: &App| open.read(enabled_app).session().is_some());
        for id in RUNS_TESTS {
            CommandDispatcher::set_enablement(app, id, Rc::clone(&with_solution));
        }
        for id in NOTHING_TO_ACT_ON {
            CommandDispatcher::set_enablement(app, id, Rc::new(|_: &App| false));
        }
        let listed = service.clone();
        StateRegistry::register_long(
            app,
            "test-explorer.tests",
            "The rows of the Test Explorer's list, top to bottom, groups and tests alike, without what is in folded groups: those from firstRow on out of rowCount, each with its key, by which a command names the row, its level, name, kind (project, namespace, class, method or test), number of tests, state (failed, skipped, passed or notRun), progress in the run that goes on (waiting or running, otherwise null), whether its results are outdated, duration, first line of the message as far as it is kept and whether the message was cut, whether it is folded and whether it is selected, and for a test its fully qualified name, project, target framework, file and line; and testCount, the number of all tests. A name, a fully qualified name, a project, a target framework and a file are given by their first 4,096 characters, and a field beside each, such as isNameCut, says whether it was cut. A test whose fully qualified name was cut is named to a command by row, not by fullNames.",
            Rc::new(move |reader_app, part| listed.read(reader_app).tests_state(part)),
        )
        .map_err(|id| RegistrationError::DuplicateState { id })
    }
}
