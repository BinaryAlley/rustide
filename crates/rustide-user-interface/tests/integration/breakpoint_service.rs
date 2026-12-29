//! Integration tests for [`BreakpointService`] (specs/debugger/breakpoints.md): the list, what edits do to it, what is kept, and what a debugging session is
//! told of it and tells of it.

use std::{
    cell::{Cell, RefCell},
    fs,
    ops::Range,
    path::Path,
    rc::Rc,
};

use gpui::{App, Context, Entity, Subscription};
use rustide_commands::CommandOrigin;
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_user_interface::{BreakpointId, BreakpointService, ChangedBreakpoints, DebugService, FileAccess, RenamedFiles};
use rustide_workspace::{
    Breakpoint, BreakpointAction, BreakpointBinding, BreakpointMessage, BreakpointSettings, BreakpointSettingsError, BreakpointsFile, HitComparison,
    HitCondition, KeptBreakpoints, SourcePosition,
};
use serde_json::json;
use tempfile::TempDir;

use crate::{debug_service::DebuggedShell, file_command_shell::FileCommandShell};

/// The service in a shell with a fake debugger.
pub(crate) struct BreakpointShell {
    /// The shell.
    pub(crate) debugged: DebuggedShell,
    /// The service.
    pub(crate) service: Entity<BreakpointService>,
    /// The folder of the user's own files.
    pub(crate) settings: TempDir,
}

impl BreakpointShell {
    /// Sets up the shell.
    pub(crate) fn new() -> Result<Self, String> {
        let debugged = DebuggedShell::new()?;
        let settings = tempfile::tempdir().map_err(|error| error.to_string())?;
        let folder = settings.path().to_path_buf();
        let solution = debugged.shell.solution.clone();
        let service = debugged.shell.context.update(|app| BreakpointService::register(app, &solution, Some(folder))).map_err(|error| error.to_string())?;
        Ok(Self { debugged, service, settings })
    }

    /// Returns the shell without the debugger.
    pub(crate) fn shell(&self) -> &FileCommandShell {
        &self.debugged.shell
    }

    /// Changes the service with `change` and lets what follows be done.
    pub(crate) fn change<Output>(&self, change: impl FnOnce(&mut BreakpointService, &mut Context<'_, BreakpointService>) -> Output) -> Output {
        let output = self.shell().context.update(|app| self.service.update(app, change));
        self.shell().context.run_until_parked();
        output
    }

    /// Sets a breakpoint on `line` of the file at `path`.
    pub(crate) fn set(&self, path: &Path, line: u32) -> BreakpointId {
        self.change(|service, context| service.set(path, statement(line), context))
    }

    /// Returns the name of the file and the line of each breakpoint, and whether it is on.
    pub(crate) fn list(&self) -> Vec<(String, u32, bool)> {
        let name = |path: &Path| path.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
        self.shell().context.read(|app| {
            let all = self.service.read(app).all();
            all.iter().map(|listed| (name(&listed.breakpoint.path), listed.breakpoint.line(), listed.breakpoint.is_enabled)).collect()
        })
    }

    /// Answers the open question with `answer`, if there is one.
    fn answer_if_asked(&self, answer: &str) {
        let question = self.shell().state("shell.question").get("id").cloned().unwrap_or_default();
        if !question.is_null() {
            self.shell().run("window.answer-question", &[("question", &question.to_string()), ("answer", answer)]);
        }
        self.shell().settle();
    }

    /// Returns the lines that the user's own file has for the solution in `folder`, in order.
    fn kept_lines(&self, folder: &Path) -> Vec<u32> {
        let kept = BreakpointsFile::new(self.settings.path()).read(&folder.join("Sample.slnx")).unwrap_or_default();
        let mut lines: Vec<u32> = kept.breakpoints.iter().map(Breakpoint::line).collect();
        lines.sort_unstable();
        lines
    }

    /// Returns what the debugger says of the breakpoint `id`.
    fn binding(&self, id: BreakpointId) -> Option<BreakpointBinding> {
        self.shell().context.read(|app| self.service.read(app).binding(id, app))
    }

    /// Returns how often the program has paused at the breakpoint `id`.
    fn hits(&self, id: BreakpointId) -> u64 {
        self.shell().context.read(|app| self.service.read(app).hit_count(id))
    }

    /// Returns the names of the groups, and the group of each breakpoint.
    fn groups(&self) -> (Vec<String>, Vec<Option<String>>) {
        self.shell().context.read(|app| {
            let service = self.service.read(app);
            (service.groups().names().map(str::to_owned).collect(), service.all().iter().map(|listed| listed.breakpoint.group.clone()).collect())
        })
    }

    /// Returns how often the service has told its observers something from now on, and what keeps that being counted.
    fn count_notifications(&self) -> (Rc<Cell<usize>>, Subscription) {
        let count = Rc::new(Cell::new(0));
        let counted = Rc::clone(&count);
        let subscription = self.shell().context.update(|app| app.observe(&self.service, move |_, _| counted.set(counted.get() + 1)));
        (count, subscription)
    }
}

/// Returns a statement on `line`.
fn statement(line: u32) -> Range<SourcePosition> {
    let at = |column| SourcePosition { line, column: Some(column) };
    at(9)..at(20)
}

/// Returns the lines of each request to set breakpoints that `program` has received.
pub(crate) fn told_lines(program: &FakeDebuggedProgram) -> Vec<Vec<u32>> {
    let lines = |request: AdapterRequest| {
        let AdapterRequest::SetBreakpoints { breakpoints, .. } = request else { return None };
        Some(breakpoints.iter().map(|breakpoint| breakpoint.line).collect())
    };
    program.requests().into_iter().filter_map(lines).collect()
}

/// Covers BREAKPOINT-001 and BREAKPOINT-010: the list is in order, holds one breakpoint at a place, and tells its observers of each change once and of
/// nothing else.
#[test]
fn set_remove_and_set_enabled_when_called_should_change_the_list_and_tell_once() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let folder = shell.settings.path().to_path_buf();
    let (cart, basket) = (folder.join("Cart.txt"), folder.join("Basket.txt"));
    let (count, _subscription) = shell.count_notifications();

    // Act
    let later = shell.set(&cart, 9);
    let earlier = shell.set(&cart, 4);
    let other = shell.set(&basket, 7);
    let again = shell.set(&cart, 9);
    let set = (shell.list(), count.get());
    shell.change(|service, context| service.set_enabled(&[later, other], false, context));
    shell.change(|service, context| service.set_enabled(&[later], false, context));
    let disabled = (shell.list(), count.get());
    shell.change(|service, context| service.remove(&[earlier, other], context));
    shell.change(|service, context| service.remove(&[earlier], context));

    // Assert
    let entry = |name: &str, line, is_enabled| (name.to_owned(), line, is_enabled);
    assert_eq!(again, later);
    assert_eq!(set, (vec![entry("Basket.txt", 7, true), entry("Cart.txt", 4, true), entry("Cart.txt", 9, true)], 3));
    assert_eq!(disabled, (vec![entry("Basket.txt", 7, false), entry("Cart.txt", 4, true), entry("Cart.txt", 9, false)], 4));
    assert_eq!((shell.list(), count.get()), (vec![entry("Cart.txt", 9, false)], 5));
    assert_eq!((shell.binding(later), shell.hits(later)), (None, 0), "there is no session");
}

/// Covers BREAKPOINT-004 and BREAKPOINT-018: breakpoints move with the text, and back when the document is closed without saving; edits below them tell
/// nobody anything.
#[test]
fn follow_edits_when_lines_are_put_in_should_move_the_breakpoints_until_the_edits_are_given_up() {
    for (answer, expected) in [("dont-save", 4), ("save", 6)] {
        // Arrange
        let shell = BreakpointShell::new().expect("the shell can be set up");
        let path = shell.shell().open("Cart.txt");
        shell.shell().change(&path);
        shell.set(&path, 4);
        let (count, _subscription) = shell.count_notifications();

        // Act
        shell.shell().insert_lines(&path, 9, 1);
        let count_below = count.get();
        shell.shell().insert_lines(&path, 0, 2);
        let moved = shell.list();
        shell.shell().run("window.close-document", &[]);
        let question = shell.shell().state("shell.question")["id"].to_string();
        shell.shell().run("window.answer-question", &[("question", &question), ("answer", answer)]);
        shell.shell().settle();

        // Assert
        assert_eq!(count_below, 0, "answer: {answer}");
        assert_eq!(moved, [("Cart.txt".to_owned(), 6, true)], "answer: {answer}");
        assert_eq!(shell.list(), [("Cart.txt".to_owned(), expected, true)], "answer: {answer}");
    }
}

/// Covers BREAKPOINT-004 and BREAKPOINT-017: the breakpoints of a solution go when it closes, come back when it is opened again, and are in the user's own
/// folder and not in that of the solution.
#[test]
fn follow_solution_when_it_is_closed_and_opened_again_should_bring_its_breakpoints_back() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Cart.txt");
    shell.set(&path, 2);
    shell.shell().open_solution_in(folder.path()).expect("the solution opens");
    let id = shell.set(&path, 4);
    shell.change(|service, context| service.set_enabled(&[id], false, context));

    // Act
    shell.shell().close_solution();
    let closed = shell.list();
    shell.shell().open_solution_in(folder.path()).expect("the solution opens");
    let is_back = shell.debugged.wait_until(|_| shell.list().len() == 2);

    // Assert
    assert_eq!(closed, []);
    assert!(is_back, "the breakpoints are not back: {:?}", shell.list());
    assert_eq!(shell.list(), [("Cart.txt".to_owned(), 2, true), ("Cart.txt".to_owned(), 4, false)]);
    let kept = BreakpointsFile::new(shell.settings.path()).read(&folder.path().join("Sample.slnx")).expect("the file reads");
    assert_eq!(kept.breakpoints.len(), 2);
    assert!(!folder.path().join("breakpoints.json").exists(), "the solution's folder has a file of breakpoints");
}

/// Covers BREAKPOINT-017: when what is kept cannot be read, it stays as it is, the status bar says so once, and what is set meanwhile is added to it as soon as
/// it can be read.
#[test]
fn follow_solution_when_the_kept_ones_cannot_be_read_should_add_what_is_set_to_them() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Cart.txt");
    shell.shell().open_solution_in(folder.path()).expect("the solution opens");
    shell.set(&path, 4);
    shell.shell().close_solution();
    let (kept, away) = (shell.settings.path().join("breakpoints.json"), shell.settings.path().join("away.json"));
    fs::rename(&kept, &away).expect("the file can be moved");
    fs::create_dir_all(&kept).expect("a folder can take its place");

    // Act
    shell.shell().open_solution_in(folder.path()).expect("the solution opens");
    let is_told = shell.debugged.wait_until(|_| shell.shell().status().contains("breakpoints of the solution could not be read"));
    shell.shell().set_status("Something else");
    (0..10).for_each(|_| shell.shell().settle());
    let status_later = shell.shell().status();
    shell.set(&path, 8);
    fs::remove_dir(&kept).expect("the folder can be removed");
    fs::rename(&away, &kept).expect("the file can be moved back");
    (0..10).for_each(|_| shell.shell().settle());

    // Assert
    assert!(is_told, "the status bar says: {}", shell.shell().status());
    assert_eq!(status_later, "Something else", "it is said once");
    assert_eq!(shell.list(), [("Cart.txt".to_owned(), 4, true), ("Cart.txt".to_owned(), 8, true)]);
    assert_eq!(shell.kept_lines(folder.path()), [4, 8]);
}

/// Covers BREAKPOINT-017: what is set before the kept breakpoints have been read is added to them, also when the solution closes or Rustide exits first, and
/// when they cannot be read until then.
#[test]
fn follow_solution_when_it_goes_before_the_kept_ones_are_read_should_keep_what_was_set() {
    for (command, can_be_read) in [("file.close-solution", true), ("file.close-solution", false), ("file.exit", true)] {
        // Arrange
        let shell = BreakpointShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let path = folder.path().join("Cart.txt");
        shell.shell().open_solution_in(folder.path()).expect("the solution opens");
        shell.set(&path, 4);
        shell.shell().close_solution();
        let (kept, away) = (shell.settings.path().join("breakpoints.json"), shell.settings.path().join("away.json"));
        fs::rename(&kept, &away).expect("the file can be moved");
        fs::create_dir_all(&kept).expect("a folder can take its place");
        let bring_back = || {
            fs::remove_dir(&kept).expect("the folder can be removed");
            fs::rename(&away, &kept).expect("the file can be moved back");
        };

        // Act
        shell.shell().open_solution_in(folder.path()).expect("the solution opens");
        shell.set(&path, 8);
        if can_be_read {
            bring_back();
        }
        shell.shell().run(command, &[]);
        let closed = shell.list().len();
        if !can_be_read {
            bring_back();
            shell.shell().open_solution_in(folder.path()).expect("the solution opens");
            (0..10).for_each(|_| shell.shell().settle());
        }

        // Assert
        assert_eq!(closed, usize::from(command == "file.exit"), "{command}, can be read: {can_be_read}");
        assert_eq!(shell.kept_lines(folder.path()), [4, 8], "{command}, can be read: {can_be_read}");
    }
}

/// Covers BREAKPOINT-017 and BREAKPOINT-018: what is kept when Rustide exits or the solution closes is where the statements stand in the file on the disk, also
/// for a breakpoint that was changed after the edit.
#[test]
fn follow_solution_when_edits_are_not_saved_should_keep_the_lines_of_the_file() {
    for command in ["file.exit", "file.close-solution"] {
        // Arrange
        let shell = BreakpointShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        shell.shell().open_solution_in(folder.path()).expect("the solution opens");
        let path = shell.shell().open("Cart.txt");
        shell.set(&path, 4);
        shell.shell().change(&path);
        shell.shell().insert_lines(&path, 0, 2);

        // Act
        shell.set(&path, 12);
        shell.shell().run(command, &[]);
        shell.answer_if_asked("dont-save");

        // Assert
        assert_eq!(shell.kept_lines(folder.path()), [4, 10], "{command}");
    }
}

/// Covers BREAKPOINT-017: a document that is open without its solution, as when Rustide starts with it, puts the lines right when it is saved, whether or not
/// the solution is open by then. A breakpoint in text that is in no file yet is not lost.
#[test]
fn follow_edits_when_a_document_is_saved_after_its_solution_closed_should_put_the_lines_right() {
    for is_opened_again in [false, true] {
        // Arrange
        let shell = BreakpointShell::new().expect("the shell can be set up");
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        shell.shell().open_solution_in(folder.path()).expect("the solution opens");
        let path = shell.shell().open("Cart.txt");
        shell.set(&path, 4);
        shell.shell().change(&path);
        shell.shell().insert_lines(&path, 0, 2);
        shell.set(&path, 2);
        shell.shell().close_solution();
        let closed = shell.kept_lines(folder.path());

        // Act
        shell.shell().insert_lines(&path, 0, 1);
        if is_opened_again {
            shell.shell().start_with_solution_in(folder.path()).expect("the solution opens");
            shell.shell().settle();
        }
        let shown = shell.list();
        shell.shell().run("file.save", &[]);
        shell.shell().settle();

        // Assert
        let expected = if is_opened_again { vec![("Cart.txt".to_owned(), 3, true), ("Cart.txt".to_owned(), 7, true)] } else { Vec::new() };
        assert_eq!((closed, shown), (vec![4], expected), "opened again: {is_opened_again}");
        assert_eq!(shell.kept_lines(folder.path()), [3, 7], "opened again: {is_opened_again}");
    }
}

/// Covers BREAKPOINT-017 and BREAKPOINT-018: a solution that opens beside a document with edits that are not saved, as at the start of Rustide, shows its
/// breakpoints where their text is now.
#[test]
fn follow_solution_when_a_document_has_unsaved_edits_should_show_the_breakpoints_at_their_text() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = shell.shell().open("Cart.txt");
    shell.shell().start_with_solution_in(folder.path()).expect("the solution opens");
    shell.set(&path, 4);
    shell.shell().close_solution();
    shell.shell().change(&path);
    shell.shell().insert_lines(&path, 0, 2);

    // Act
    shell.shell().start_with_solution_in(folder.path()).expect("the solution opens");
    shell.shell().settle();
    let shown = shell.list();
    shell.shell().run("file.save", &[]);
    shell.shell().settle();

    // Assert
    assert_eq!(shown, [("Cart.txt".to_owned(), 6, true)]);
    assert_eq!(shell.kept_lines(folder.path()), [6]);
}

/// Covers GITCHANGES-066 for breakpoints: they stay with a file that is renamed.
#[test]
fn follow_rename_when_a_file_is_renamed_should_keep_its_breakpoints() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let (old, new) = (shell.settings.path().join("Cart.txt"), shell.settings.path().join("Basket.txt"));
    shell.set(&old, 4);

    // Act
    shell.shell().context.update(|app| RenamedFiles::report(app, &old, &new));

    // Assert
    assert_eq!(shell.list(), [("Basket.txt".to_owned(), 4, true)]);
}

/// Covers BREAKPOINT-004, BREAKPOINT-010, BREAKPOINT-018, BREAKPOINT-019 and BREAKPOINT-051: the debugger is told what is on when the session begins and
/// each change after that, by the lines of the program that was started, and nothing for an edit.
#[test]
fn set_breakpoints_when_a_session_runs_should_tell_the_debugger_the_lines_of_its_program() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let path = shell.shell().open("Cart.txt");
    let first = shell.set(&path, 4);
    let off = shell.set(&path, 8);
    shell.change(|service, context| service.set_enabled(&[off], false, context));
    let program = shell.debugged.begin_running(1).expect("the program runs");
    let at_start = told_lines(&program);
    let is_bound = shell.debugged.wait_until(|_| shell.binding(first) == Some(BreakpointBinding::Bound { line: 4 }));

    // Act
    shell.shell().insert_lines(&path, 0, 2);
    shell.set(&path, 12);
    let is_added = shell.debugged.wait_until(|_| told_lines(&program).len() == 2);
    shell.change(|service, context| service.set_enabled(&[off], true, context));
    let is_on = shell.debugged.wait_until(|_| told_lines(&program).len() == 3);
    shell.change(|service, context| service.remove(&[first], context));
    let is_removed = shell.debugged.wait_until(|_| told_lines(&program).len() == 4);

    // Assert
    assert_eq!(at_start, [vec![4]]);
    assert!(is_bound, "the breakpoint is not bound: {:?}", shell.binding(first));
    assert!(is_added && is_on && is_removed, "the debugger was told: {:?}", told_lines(&program));
    assert_eq!(told_lines(&program), [vec![4], vec![4, 10], vec![4, 8, 10], vec![8, 10]]);
}

/// Covers BREAKPOINT-013 and BREAKPOINT-055: a pause at a breakpoint counts as a hit of it once, and the session's knowledge goes with the session.
#[test]
fn hit_count_when_the_program_pauses_at_a_breakpoint_should_count_that_pause_once() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let path = shell.settings.path().join("Cart.txt");
    let (hit, other) = (shell.set(&path, 4), shell.set(&path, 8));
    let source = json!({"name": "Cart.txt", "path": path.to_string_lossy()});
    shell.debugged.fake_adapter.set_frames(vec![json!({"id": 1, "name": "Shop.Cart.Add()", "line": 4, "column": 9, "source": source})]);
    let program = shell.debugged.begin_running(1).expect("the program runs");
    let is_bound = shell.debugged.wait_until(|_| shell.binding(hit) == Some(BreakpointBinding::Bound { line: 4 }));

    // Act
    program.pause("breakpoint");
    let is_counted = shell.debugged.wait_until(|_| shell.hits(hit) == 1);
    shell.set(&path, 20);
    shell.shell().settle();
    let hits = (shell.hits(hit), shell.hits(other));
    program.exit(0);
    let has_ended = shell.debugged.wait_for_state("stopped");

    // Assert
    assert!(is_bound && is_counted, "bound: {is_bound}, session: {}", shell.debugged.session());
    assert_eq!(hits, (1, 0));
    assert!(has_ended, "the session goes on: {}", shell.debugged.session());
    assert_eq!((shell.binding(hit), shell.hits(hit)), (None, 0));
}

/// Covers BREAKPOINT-070: what happens in a session tells the observers of the breakpoints only what is new about breakpoints. A pause elsewhere is not, and
/// the hit of one is.
#[test]
fn follow_session_when_nothing_has_changed_should_not_notify() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let path = shell.settings.path().join("Cart.txt");
    let hit = shell.set(&path, 4);
    let program = shell.debugged.begin_running(1).expect("the program runs");
    let is_bound = shell.debugged.wait_until(|_| shell.binding(hit) == Some(BreakpointBinding::Bound { line: 4 }));
    let frame = |name: &str, line: u32| json!({"id": 1, "name": "Shop.Cart.Add()", "line": line, "column": 9, "source": {"name": name, "path": name}});
    shell.debugged.fake_adapter.set_frames(vec![frame("Basket.txt", 90)]);
    let (count, _subscription) = shell.count_notifications();

    // Act
    program.pause("pause");
    let is_paused = shell.debugged.wait_for_state("paused");
    let are_listed = shell.debugged.wait_until(|debugged| debugged.shell.context.update(|app| DebugService::global(app).read(app).current_frame().is_some()));
    let count_elsewhere = count.get();
    shell.debugged.fake_adapter.set_frames(vec![frame(&path.to_string_lossy(), 4)]);

    program.pause("breakpoint");
    let is_counted = shell.debugged.wait_until(|_| shell.hits(hit) == 1);

    // Assert
    assert_eq!((is_bound, is_paused, are_listed, is_counted), (true, true, true, true), "session: {}", shell.debugged.session());
    assert_eq!(count_elsewhere, 0);
    assert!(count.get() > 0, "the hit was told to nobody");
}

/// Covers BREAKPOINT-070: whoever marks breakpoints in documents is told the file whose breakpoints an edit has moved, the files of which the debugger has said
/// something, and that all can have changed after any other change.
#[test]
fn subscribers_when_breakpoints_change_should_be_told_in_which_file() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let (path, other) = (shell.shell().open("Cart.txt"), shell.settings.path().join("Basket.txt"));
    let told = Rc::new(RefCell::new(Vec::new()));
    let kept = Rc::clone(&told);
    let keep = move |_: Entity<BreakpointService>, event: &ChangedBreakpoints, _: &mut App| kept.borrow_mut().push(event.clone());
    let _subscription = shell.shell().context.update(|app| app.subscribe(&shell.service, keep));

    // Act
    let first = shell.set(&path, 4);
    shell.set(&other, 4);
    let when_set = told.take();
    shell.shell().insert_lines(&path, 9, 1);
    let below = told.take();
    shell.shell().insert_lines(&path, 0, 2);
    let moved = told.take();
    shell.debugged.begin_running(1).expect("the program runs");
    let is_bound = shell.debugged.wait_until(|_| shell.binding(first) == Some(BreakpointBinding::Bound { line: 6 }));
    let bound = told.take();

    // Assert
    assert!(is_bound, "the breakpoint is not bound: {:?}", shell.binding(first));
    assert_eq!(when_set, [ChangedBreakpoints::All, ChangedBreakpoints::All]);
    assert_eq!((below, moved), (Vec::new(), vec![ChangedBreakpoints::InFile(path.clone())]));
    assert!(bound.contains(&ChangedBreakpoints::InFile(path)) && bound.contains(&ChangedBreakpoints::InFile(other)), "told: {bound:?}");
    assert!(!bound.contains(&ChangedBreakpoints::All), "told: {bound:?}");
}

/// Covers BREAKPOINT-055: an agent may use a breakpoint in the folder of the open solution once it is known where its path leads, and none elsewhere. The user
/// may use every one at once.
#[test]
fn may_use_when_an_agent_asks_should_allow_only_the_files_that_it_may_use() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let (inside, outside) = (tempfile::tempdir().expect("a folder can be made"), tempfile::tempdir().expect("a folder can be made"));
    shell.shell().open_solution_in(inside.path()).expect("the solution opens");
    let usable = || {
        shell.shell().context.read(|app| {
            let service = shell.service.read(app);
            let may_use = |origin| service.all().iter().filter(|listed| service.may_use(listed, &FileAccess::of(app, origin))).count();
            (may_use(CommandOrigin::User), may_use(CommandOrigin::Agent(None)))
        })
    };

    // Act
    shell.shell().context.update(|app| {
        shell.service.update(app, |service, context| {
            service.set(&inside.path().join("Cart.cs"), statement(4), context);
            service.set(&outside.path().join("Cart.cs"), statement(4), context);
        });
    });
    let at_once = usable();
    shell.shell().context.run_until_parked();

    // Assert
    assert_eq!((at_once, usable()), ((2, 0), (2, 1)));
}

/// Covers BREAKPOINT-065 to BREAKPOINT-067: a group is made once whatever its capitals, holds breakpoints, and lets go of them when it is removed. Observers
/// are told of each change once and of nothing else.
#[test]
fn groups_when_made_filled_and_removed_should_keep_their_breakpoints() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let path = shell.settings.path().join("Cart.txt");
    let (first, second) = (shell.set(&path, 4), shell.set(&path, 8));
    let (count, _subscription) = shell.count_notifications();

    // Act
    let made = ["Totals", "TOTALS", "\n"].map(|name| shell.change(|service, context| service.add_group(name, context)));
    let count_made = count.get();
    shell.change(|service, context| service.set_group(&[first, second], Some("totals"), context));
    shell.change(|service, context| service.set_group(&[second], None, context));
    shell.change(|service, context| service.set_group(&[second], Some("Missing"), context));
    let grouped = (shell.groups(), count.get());
    shell.change(|service, context| service.remove_groups(&["totals".to_owned()], context));
    shell.change(|service, context| service.remove_groups(&["totals".to_owned()], context));

    // Assert
    assert_eq!(made, [Some("Totals".to_owned()), Some("Totals".to_owned()), None]);
    assert_eq!((count_made, grouped), (1, ((vec!["Totals".to_owned()], vec![Some("Totals".to_owned()), None]), 3)));
    assert_eq!((shell.groups(), count.get()), ((Vec::new(), vec![None, None]), 4));
}

/// Covers BREAKPOINT-069: labels are added to and taken from each breakpoint, and its others stay.
#[test]
fn change_labels_when_called_should_leave_the_other_labels() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let path = shell.settings.path().join("Cart.txt");
    let (first, second) = (shell.set(&path, 4), shell.set(&path, 8));
    let labels = |texts: &[&str]| texts.iter().map(|text| (*text).to_owned()).collect::<Vec<_>>();
    shell.change(|service, context| service.change_labels(&[first], &labels(&["own", "shared"]), &[], context));
    shell.change(|service, context| service.change_labels(&[second], &labels(&["shared"]), &[], context));

    // Act
    shell.change(|service, context| service.change_labels(&[first, second], &labels(&["new", "OWN"]), &labels(&["Shared"]), context));

    // Assert
    let read = |id| shell.shell().context.read(|app| shell.service.read(app).get(id).map(|listed| listed.breakpoint.labels.clone()));
    assert_eq!((read(first), read(second)), (Some(labels(&["own", "new"])), Some(labels(&["new", "OWN"]))));
}

/// Covers BREAKPOINT-072 and BREAKPOINT-070: many are added at once and told once, and one that stands at a place already stays as it is.
#[test]
fn import_when_one_is_there_already_should_add_the_others_and_leave_it() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let path = shell.settings.path().join("Cart.txt");
    let there = shell.set(&path, 4);
    let mut kept = KeptBreakpoints::default();
    kept.groups.add("Totals").expect("the name can be used");
    kept.breakpoints =
        (1..=5_000).map(|line| Breakpoint { is_enabled: false, group: Some("Totals".to_owned()), ..Breakpoint::new(path.clone(), statement(line)) }).collect();
    let (count, _subscription) = shell.count_notifications();

    // Act
    let added = shell.change(|service, context| service.import(kept.clone(), context));
    let added_again = shell.change(|service, context| service.import(kept, context));

    // Assert
    assert_eq!((added, added_again, count.get(), shell.list().len()), (4_999, 0, 1, 5_000));
    let old = shell.shell().context.read(|app| shell.service.read(app).get(there).cloned()).expect("the breakpoint is still there");
    assert!(old.breakpoint.is_enabled && old.breakpoint.group.is_none(), "{old:?}");
    let lines: Vec<u32> = shell.list().into_iter().map(|(_, line, _)| line).collect();
    assert!(lines.is_sorted(), "the list is not in order");
}

/// Covers BREAKPOINT-017 with BREAKPOINT-063: labels and groups come back with the solution, a group without a breakpoint too, and so does the order in which
/// the breakpoints were set.
#[test]
fn follow_solution_when_it_is_opened_again_should_bring_labels_and_groups_back() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("Cart.txt");
    shell.shell().open_solution_in(folder.path()).expect("the solution opens");
    let (later, earlier) = (shell.set(&path, 8), shell.set(&path, 4));
    shell.change(|service, context| {
        for name in ["Totals", "Empty"] {
            service.add_group(name, context);
        }
        service.set_group(&[later], Some("Totals"), context);
        service.change_labels(&[earlier], &["slow".to_owned()], &[], context);
    });

    // Act
    shell.shell().close_solution();
    let closed = shell.groups();
    shell.shell().open_solution_in(folder.path()).expect("the solution opens");
    let is_back = shell.debugged.wait_until(|_| shell.list().len() == 2);

    // Assert
    assert!(is_back, "the breakpoints are not back");
    assert_eq!(closed, (Vec::new(), Vec::new()));
    assert_eq!(shell.groups(), (vec!["Empty".to_owned(), "Totals".to_owned()], vec![None, Some("Totals".to_owned())]));
    let listed = shell.shell().context.read(|app| shell.service.read(app).all().to_vec());
    assert_eq!(listed.first().map(|one| one.breakpoint.labels.clone()), Some(vec!["slow".to_owned()]));
    assert!(listed.first().map(|one| one.id) > listed.last().map(|one| one.id), "the order in which they were set is lost: {listed:?}");
}

/// Returns settings that change nothing but what `change` does to them.
fn settings(change: impl FnOnce(&mut BreakpointSettings)) -> BreakpointSettings {
    let mut settings = BreakpointSettings::default();
    change(&mut settings);
    settings
}

/// Covers BREAKPOINT-080 and BREAKPOINT-086: settings are kept over a restart, also what a breakpoint waits for, and one that waits for a breakpoint that is
/// deleted waits no longer.
#[test]
fn set_settings_when_the_solution_is_opened_again_should_have_kept_them() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    shell.shell().open_solution_in(folder.path()).expect("the solution opens");
    let path = folder.path().join("Cart.txt");
    let (later, first) = (shell.set(&path, 8), shell.set(&path, 2));
    let hits = HitCondition::new(HitComparison::AtLeast, 3).ok();
    let given = settings(|settings| {
        settings.hit_condition = hits;
        settings.waits_for = Some(later);
    });
    let settings_of = |line: u32| {
        shell.shell().context.read(|app| {
            let all = shell.service.read(app).all();
            all.iter().find(|listed| listed.breakpoint.line() == line).map(|listed| (listed.id, listed.breakpoint.settings.clone()))
        })
    };

    // Act
    let result = shell.change(|service, context| service.set_settings(vec![(first, given)], context));
    shell.shell().close_solution();
    shell.shell().open_solution_in(folder.path()).expect("the solution opens");
    let is_back = shell.debugged.wait_until(|_| shell.list().len() == 2);
    let (kept, awaited) = (settings_of(2), settings_of(8).map(|(id, _)| id));
    shell.change(|service, context| service.remove(awaited.as_slice(), context));

    // Assert
    assert_eq!(result, Ok(()));
    assert!(is_back, "the breakpoints are not back: {:?}", shell.list());
    let expected = settings(|settings| {
        settings.hit_condition = hits;
        settings.waits_for = awaited;
    });
    assert_eq!(kept.map(|(_, kept)| kept), Some(expected));
    assert_eq!(settings_of(2).map(|(_, freed)| freed.waits_for), Some(None));
}

/// Covers BREAKPOINT-086: a breakpoint cannot wait for itself, also not through others, and nothing changes then.
#[test]
fn set_settings_when_a_breakpoint_would_wait_for_itself_should_fail_and_change_nothing() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let path = shell.settings.path().join("Cart.txt");
    let (first, second) = (shell.set(&path, 2), shell.set(&path, 8));
    let waiting_for = |id| settings(|settings| settings.waits_for = Some(id));
    shell.change(|service, context| service.set_settings(vec![(second, waiting_for(first))], context)).expect("the breakpoint can wait");
    let (count, _subscription) = shell.count_notifications();

    // Act
    let results = [first, second].map(|awaited| shell.change(|service, context| service.set_settings(vec![(first, waiting_for(awaited))], context)));

    // Assert
    assert_eq!(results, [Err(BreakpointSettingsError::WaitsForItself), Err(BreakpointSettingsError::WaitsForItself)]);
    let waits = shell.shell().context.read(|app| shell.service.read(app).get(first).map(|listed| listed.breakpoint.settings.waits_for));
    assert_eq!((waits, count.get()), (Some(None), 0));
}

/// Covers BREAKPOINT-034, BREAKPOINT-082, BREAKPOINT-084 and BREAKPOINT-085: a message is a line of the output "Debug", the session never shows a pause, and
/// the breakpoint is switched off once it was hit.
#[test]
fn follow_session_when_a_breakpoint_with_a_message_is_hit_once_should_write_it_and_switch_the_breakpoint_off() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let path = shell.settings.path().join("Cart.txt");
    let id = shell.set(&path, 4);
    let given = settings(|settings| {
        let message = BreakpointMessage::new("total {total}".to_owned()).ok();
        settings.action = message.map(|message| BreakpointAction { message, should_go_on: true });
        settings.is_disabled_once_hit = true;
    });
    shell.change(|service, context| service.set_settings(vec![(id, given)], context)).expect("the settings can be set");
    let program = begin_at_line_4(&shell, &path).expect("the program runs");
    shell.debugged.fake_adapter.set_values("total", &["12"]);

    // Act
    program.pause("breakpoint");
    let is_off = shell.debugged.wait_until(|_| shell.list() == [("Cart.txt".to_owned(), 4, false)]);

    // Assert
    assert!(is_off, "the breakpoints: {:?}", shell.list());
    assert_eq!(shell.hits(id), 1);
    assert_eq!(shell.debugged.wait_for_line("total 12"), Some("buildText".to_owned()));
    let session = shell.debugged.session();
    assert_eq!((&session["state"], &session["pauseCount"]), (&json!("running"), &json!(0)));
}

/// Covers BREAKPOINT-035 and BREAKPOINT-083: when a message cannot be evaluated, the program pauses, the output says why, and the status bar, which agents read
/// without a permission, names neither the expression nor the reason.
#[test]
fn follow_session_when_a_message_cannot_be_evaluated_should_pause_and_tell_the_reason_only_in_the_output() {
    // Arrange
    let shell = BreakpointShell::new().expect("the shell can be set up");
    let path = shell.settings.path().join("Cart.txt");
    let id = shell.set(&path, 4);
    let given = settings(|settings| {
        let message = BreakpointMessage::new("{secret}".to_owned()).ok();
        settings.action = message.map(|message| BreakpointAction { message, should_go_on: true });
    });
    shell.change(|service, context| service.set_settings(vec![(id, given)], context)).expect("the settings can be set");
    let program = begin_at_line_4(&shell, &path).expect("the program runs");

    // Act
    program.pause("breakpoint");
    let has_paused = shell.debugged.wait_for_state("paused");

    // Assert
    assert!(has_paused, "the session: {}", shell.debugged.session());
    let told = shell.debugged.wait_for_line("could not be evaluated: error: the expression has no value here");
    assert_eq!(told, Some("warning".to_owned()));
    let status = shell.shell().status();
    assert!(status.contains("message of a breakpoint could not be evaluated") && !status.contains("secret") && !status.contains("no value"), "{status}");
}

/// Begins a session whose program is on line 4 of the file at `path` whenever it pauses, and returns the program once the breakpoint there is bound.
///
/// # Errors
///
/// Returns why the program does not run, or that the breakpoint was not bound.
fn begin_at_line_4(shell: &BreakpointShell, path: &Path) -> Result<FakeDebuggedProgram, String> {
    let source = json!({"name": "Cart.txt", "path": path.to_string_lossy()});
    shell.debugged.fake_adapter.set_frames(vec![json!({"id": 1, "name": "Shop.Cart.Add()", "line": 4, "column": 9, "source": source})]);
    let program = shell.debugged.begin_running(1)?;
    let ids: Vec<BreakpointId> = shell.shell().context.read(|app| shell.service.read(app).all().iter().map(|listed| listed.id).collect());
    let is_bound = shell.debugged.wait_until(|_| ids.iter().all(|id| shell.binding(*id) == Some(BreakpointBinding::Bound { line: 4 })));
    if is_bound { Ok(program) } else { Err("the breakpoint is not bound".to_owned()) }
}
