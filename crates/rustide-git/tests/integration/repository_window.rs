//! [`RepositoryWindow`]: the main window with the Git Repository window open as a tab among the documents, for the tests of
//! specs/git/git-repository-window.md (GITHISTORY-001 to GITHISTORY-091).

#![expect(clippy::expect_used, reason = "the tests set up a real repository and the windows; a setup that fails must fail the test")]

use std::{fmt::Write as _, fs, path::PathBuf, sync::Arc, thread, time::Duration};

use gpui::{Bounds, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, VisualTestContext, point, px, size};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_git::{
    AuthorImageDownloader, DOWNLOAD_AUTHOR_IMAGES,
    fixtures::{FakeAuthorImageDownloader, TestRepository},
    register_git_changes_window, register_git_repository_window,
};
use rustide_user_interface::{CommandDispatcher, SettingsRegistry, StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::{git_shell::GitShell, git_window::GitWindow};

/// The Git Repository window as the tests drive it.
pub(crate) struct RepositoryWindow {
    /// The main window around the shell.
    pub(crate) git: GitWindow,
    /// The temporary repository that the installed Git works in.
    pub(crate) repo: TestRepository,
}

impl RepositoryWindow {
    /// Opens the repository `repo` in the solution `Shop`, registers the Git Repository window and opens the window.
    ///
    /// # Errors
    ///
    /// Returns why the window could not be set up.
    pub(crate) fn open(repo: TestRepository) -> Result<Self, String> {
        let mut repository = Self::registered(repo)?;
        repository.show_repository()?;
        Ok(repository)
    }

    /// Registers the Git Repository window and the Git Changes window over `repo`, without opening either.
    fn registered(repo: TestRepository) -> Result<Self, String> {
        Self::registered_with_downloader(repo, None)
    }

    /// Registers the Git Repository window and the Git Changes window over `repo`, with `downloader` for author pictures, without opening either.
    fn registered_with_downloader(repo: TestRepository, downloader: Option<Arc<dyn AuthorImageDownloader>>) -> Result<Self, String> {
        let mut shell = match downloader {
            Some(downloader) => GitShell::with_program_and_downloader(&repo.program(), downloader),
            None => GitShell::with_program(&repo.program()),
        }
        .map_err(|error| error.to_string())?;
        shell.open_solution(&repo.folder());
        shell.finish_reading();
        let git = GitWindow::with_tool_windows(shell, move |app, service, docking| {
            drop(register_git_repository_window(app, service).map_err(|error| error.to_string())?);
            register_git_changes_window(app, service, docking).map_err(|error| error.to_string())
        })?;
        let repository = Self { git, repo };
        repository.git.shell.context.executor().allow_parking();
        Ok(repository)
    }

    /// Registers the windows over `repo` with `downloader` for author pictures and opens the Git Repository window.
    fn open_with_downloader(repo: TestRepository, downloader: Arc<dyn AuthorImageDownloader>) -> Result<Self, String> {
        let mut repository = Self::registered_with_downloader(repo, Some(downloader))?;
        repository.show_repository()?;
        Ok(repository)
    }

    /// Opens the Git Repository window tab and waits until its history is read.
    pub(crate) fn show_repository(&mut self) -> Result<Value, String> {
        let outcome = self.git.shell.run("view.git-repository", &[]);
        if !matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. }) {
            return Err(format!("opening the Git Repository window: {outcome:?}"));
        }
        Ok(self.wait_until(|state| {
            let loading = state.get("isLoading").and_then(Value::as_bool).unwrap_or(true);
            let commits = state.get("commits").and_then(Value::as_array).map_or(0, Vec::len);
            !loading && commits > 0
        }))
    }

    /// Registers the windows over `repo` and shows the Git Changes window without opening the Git Repository window.
    pub(crate) fn open_changes_only(repo: TestRepository) -> Result<Self, String> {
        let mut repository = Self::registered(repo)?;
        let outcome = repository.git.shell.run("view.git-changes", &[]);
        if !matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. }) {
            return Err(format!("opening the Git Changes window: {outcome:?}"));
        }
        repository.wait_state("git.changes", |state| state.get("rowCount").is_some() || state.get("sections").is_some());
        Ok(repository)
    }

    /// Returns the whole state `git.changes`.
    pub(crate) fn changes(&self) -> Value {
        self.git.shell.context.read(|app| StateRegistry::read_part(app, "git.changes", StatePart::new(Some(0), Some(200)))).unwrap_or_default()
    }

    /// Waits, for as long as the installed Git takes, until the state `git.history` satisfies `done`, and returns it.
    pub(crate) fn wait_until(&mut self, done: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..2000 {
            self.git.shell.finish_reading();
            self.git.window.run_until_parked();
            let state = self.state();
            if done(&state) {
                return state;
            }
            thread::park_timeout(Duration::from_millis(5));
        }
        self.state()
    }

    /// Returns the state `git.history`, the first 200 rows of it.
    pub(crate) fn state(&self) -> Value {
        self.state_part(0, 200)
    }

    /// Returns the part of `git.history` that begins at `start` and has up to `count` commits.
    pub(crate) fn state_part(&self, start: usize, count: usize) -> Value {
        self.git.shell.context.read(|app| StateRegistry::read_part(app, "git.history", StatePart::new(Some(start), Some(count)))).unwrap_or_default()
    }

    /// Returns the whole state `git.branches`.
    pub(crate) fn branches(&self) -> Value {
        self.git.state("git.branches")
    }

    /// Runs the command `id` with `arguments`.
    pub(crate) fn run(&mut self, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
        self.git.shell.run(id, arguments)
    }

    /// Opens a window tab element by clicking its debug selector.
    pub(crate) fn click(&mut self, selector: &'static str) -> bool {
        self.git.click(selector)
    }

    /// Returns where the element with the debug selector `selector` is drawn.
    ///
    /// # Panics
    ///
    /// Panics when it is not drawn, which makes the test fail.
    #[expect(clippy::panic, reason = "an element that is not drawn must fail the test that looks for it")]
    pub(crate) fn bounds(&mut self, selector: &'static str) -> Bounds<Pixels> {
        self.git.bounds(selector).unwrap_or_else(|| panic!("{selector} is not drawn"))
    }

    /// Returns whether the element with the debug selector `selector` is drawn.
    pub(crate) fn is_drawn(&mut self, selector: &'static str) -> bool {
        self.git.bounds(selector).is_some()
    }

    /// Clicks the middle of the element with the debug selector `selector`, which has to be drawn.
    pub(crate) fn click_at(&mut self, selector: &'static str) {
        let position = self.bounds(selector).center();
        self.press_at(position, MouseButton::Left, 1);
    }

    /// Clicks the element with the debug selector `selector` twice, as a double click.
    pub(crate) fn double_click(&mut self, selector: &'static str) {
        let position = self.bounds(selector).center();
        for click_count in [1, 2] {
            self.press_at(position, MouseButton::Left, click_count);
        }
    }

    /// Clicks the middle of the element with the debug selector `selector` with the right button.
    pub(crate) fn right_click(&mut self, selector: &'static str) {
        let position = self.bounds(selector).center();
        self.press_at(position, MouseButton::Right, 1);
    }

    /// Presses and releases `button` at `position`, as the `click_count`-th click there.
    pub(crate) fn press_at(&mut self, position: Point<Pixels>, button: MouseButton, click_count: usize) {
        let modifiers = Modifiers::none();
        self.git.window.simulate_mouse_move(position, None, modifiers);
        self.git.window.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
        self.git.window.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
        self.git.window.run_until_parked();
    }

    /// Presses the keys `keys`, one after the other.
    pub(crate) fn press(&mut self, keys: &str) {
        self.git.window.simulate_keystrokes(keys);
        self.git.window.run_until_parked();
    }

    /// Types `text`.
    pub(crate) fn type_text(&mut self, text: &str) {
        self.git.window.simulate_input(text);
        self.git.window.run_until_parked();
    }

    /// Returns the rows of the context menu that is open, or an empty list.
    pub(crate) fn context_menu(&self) -> Vec<Value> {
        self.state().get("contextMenu").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns the state of the open question, or null when there is none.
    pub(crate) fn question(&self) -> Value {
        self.git.shell.context.read(|app| StateRegistry::read(app, "shell.question")).unwrap_or_default()
    }

    /// Gives the open question the answer `answer`.
    pub(crate) fn answer(&mut self, answer: &str) -> CommandOutcome {
        let number = self.question().get("id").map_or_default(Value::to_string);
        self.run("window.answer-question", &[("question", &number), ("answer", answer)])
    }

    /// Waits until no operation runs and the history is read, and returns the state `git.history`.
    pub(crate) fn settle(&mut self) -> Value {
        self.git.shell.finish_reading();
        self.git.window.run_until_parked();
        self.wait_until(|state| !state.get("isLoading").and_then(Value::as_bool).unwrap_or(true))
    }

    /// Waits until the history has been read again and shows `done`.
    pub(crate) fn wait_history(&mut self, done: impl Fn(&Value) -> bool) -> Value {
        self.wait_until(|state| !state.get("isLoading").and_then(Value::as_bool).unwrap_or(true) && done(state))
    }

    /// Returns the message bar of `git.repository`, or null when closed.
    pub(crate) fn repository_message(&self) -> Value {
        self.git.shell.repository().get("message").cloned().unwrap_or(Value::Null)
    }

    /// Waits for the open question of `kind` to appear and returns its state.
    pub(crate) fn wait_question(&mut self, kind: &str) -> Value {
        for _ in 0..2000 {
            self.git.window.run_until_parked();
            let asked = self.question();
            if asked.get("kind") == Some(&json!(kind)) {
                return asked;
            }
            thread::park_timeout(Duration::from_millis(2));
        }
        self.question()
    }

    /// Waits until the state `name` satisfies `done`, and returns it.
    pub(crate) fn wait_state(&mut self, name: &'static str, done: impl Fn(&Value) -> bool) -> Value {
        for _ in 0..2000 {
            self.git.shell.finish_reading();
            self.git.window.run_until_parked();
            let state = self.git.shell.context.read(|app| StateRegistry::read_part(app, name, StatePart::new(Some(0), Some(200)))).unwrap_or_default();
            if done(&state) {
                return state;
            }
            thread::park_timeout(Duration::from_millis(5));
        }
        self.git.shell.context.read(|app| StateRegistry::read_part(app, name, StatePart::new(Some(0), Some(200)))).unwrap_or_default()
    }

    /// Returns the commits reachable from the current branch, newest first, as "id subject".
    pub(crate) fn log(&self) -> Vec<String> {
        self.repo.git(["log", "--format=%H %s"]).unwrap_or_default().lines().map(str::to_owned).collect()
    }
}

/// Returns a temporary repository with three commits on `main` and a branch `feature/cart-total` with one commit of its own.
pub(crate) fn example_repository() -> TestRepository {
    let repo = TestRepository::new().expect("a temporary repository is made");
    repo.git(["branch", "-m", "main"]).expect("the initial branch is main");
    repo.commit_file("Readme.md", "readme\n").expect("the first commit");
    repo.commit_file("src/Cart.cs", "cart\n").expect("the second commit");
    repo.git(["checkout", "--quiet", "-b", "feature/cart-total"]).expect("a branch is made");
    repo.commit_file("src/Cart.cs", "cart total\n").expect("the branch's commit");
    repo.git(["checkout", "--quiet", "main"]).expect("main is checked out");
    repo.commit_file("src/Order.cs", "order\n").expect("the newest commit on main");
    repo
}

/// The identifier of the Git Repository window's document tab.
pub(crate) const DOCUMENT: &str = "git-repository";

/// Returns the first eight characters of a commit id, as the window shows it.
fn short_of(id: &str) -> String {
    id.chars().take(8).collect()
}

#[test]
fn open_when_called_should_show_the_branches_history_and_title() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head is there");

    // Act
    let mut repository = RepositoryWindow::open(repo).expect("the window opens");

    // Assert
    let state = repository.state();
    assert_eq!(state.get("title").and_then(Value::as_str), Some("Git Repository - Shop (main)"));
    let commits = state.get("commits").and_then(Value::as_array).cloned().unwrap_or_default();
    assert_eq!(commits.len(), 3, "the three commits of main show: {state}");
    assert_eq!(commits.first().and_then(|commit| commit.get("id")).and_then(Value::as_str), Some(head.as_str()));
    let branches = repository.branches();
    assert!(branches.to_string().contains("feature"), "the branch tree is there: {branches}");
    let documents = repository.git.shell.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
    assert!(repository.git.bounds("git-branches-tree").is_some(), "the branches tree is drawn");
    assert!(repository.git.bounds("git-branches-row-0").is_some(), "the repository row is drawn");
    assert!(repository.git.bounds("git-history-area").is_some(), "the history is drawn");
    assert!(repository.git.bounds("git-history-row-2").is_some(), "the newest commit is drawn below the two bands");
    assert!(repository.git.bounds("git-history-band-local").is_some(), "the Local History band is drawn");
    assert!(repository.git.bounds("git-history-band-incoming").is_some(), "the Incoming band is drawn");
    for part in ["labels", "graph", "message", "author", "date", "id"] {
        let selector: &'static str = Box::leak(format!("git-history-row-2-{part}").into_boxed_str());
        assert!(repository.git.bounds(selector).is_some(), "the commit row draws its {part}");
    }
    let is_file = documents
        .get("documents")
        .and_then(Value::as_array)
        .and_then(|entries| entries.iter().find(|entry| entry.get("path").and_then(Value::as_str) == Some(DOCUMENT)))
        .and_then(|entry| entry.get("isFile"));
    assert_eq!(is_file, Some(&Value::Bool(false)), "the window is a non-file document: {documents}");
}

/// Returns the window of the dialog that is open beside the main window `window`, once it has drawn.
fn dialog_window(window: &mut GitWindow) -> Option<VisualTestContext> {
    window.window.run_until_parked();
    window.shell.context.run_until_parked();
    let main = window.window.update(|window, _| window.window_handle());
    let handle = window.shell.context.windows().into_iter().find(|handle| *handle != main)?;
    let dialog = VisualTestContext::from_window(handle, &window.shell.context);
    dialog.run_until_parked();
    Some(dialog)
}

/// Clicks the middle of the element with the debug selector `selector` in `dialog`.
fn click_in(dialog: &mut VisualTestContext, selector: &'static str) -> bool {
    let Some(bounds) = dialog.debug_bounds(selector) else { return false };
    dialog.simulate_click(bounds.center(), Modifiers::none());
    dialog.run_until_parked();
    true
}

/// Returns the message of the commit at `index` of `state`.
fn commit_message(state: &Value, index: usize) -> String {
    state
        .get("commits")
        .and_then(Value::as_array)
        .and_then(|commits| commits.get(index))
        .and_then(|commit| commit.get("message"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// Returns whether the commit at `index` of `state` has a label of `kind` with `name`.
fn has_label(state: &Value, index: usize, kind: &str, name: &str) -> bool {
    state
        .get("commits")
        .and_then(Value::as_array)
        .and_then(|commits| commits.get(index))
        .and_then(|commit| commit.get("labels"))
        .and_then(Value::as_array)
        .is_some_and(|labels| labels.iter().any(|label| label.get("kind") == Some(&json!(kind)) && label.get("name") == Some(&json!(name))))
}

/// Covers GITHISTORY-013, GITHISTORY-021 and GITHISTORY-033: selecting a branch or tag shows its history and its labels without checking it out.
#[test]
fn select_branch_or_tag_should_show_its_history_and_labels_without_checking_it_out() {
    // Arrange
    let repo = example_repository();
    repo.git(["tag", "v1", "HEAD~1"]).expect("a tag");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let branch_outcome = window.run("git.select-branch", &[("branch", "feature/cart-total")]);
    let on_branch =
        window.wait_history(|state| state.get("selectedBranch") == Some(&json!("branch:feature/cart-total")) && state.get("commitCount") == Some(&json!(3)));
    let head_after_branch = window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    let tag_outcome = window.run("git.select-branch", &[("branch", "v1")]);
    let on_tag = window.wait_history(|state| state.get("selectedBranch") == Some(&json!("tag:v1")) && state.get("commitCount") == Some(&json!(2)));
    drop(window.run("git.select-branch", &[("branch", "repository")]));
    let on_repository = window.wait_history(|state| state.get("selectedBranch") == Some(&json!("repository")) && state.get("commitCount") == Some(&json!(3)));

    // Assert
    assert!(matches!(branch_outcome, CommandOutcome::Completed), "{branch_outcome:?}");
    assert_eq!(
        on_branch
            .get("names")
            .and_then(|names| names.get("links"))
            .and_then(Value::as_array)
            .map(|links| links.iter().map(|link| link.get("name").and_then(Value::as_str).unwrap_or_default().to_owned()).collect::<Vec<_>>()),
        Some(vec!["feature/cart-total".to_owned()])
    );
    assert!(has_label(&on_branch, 0, "local-branch", "feature/cart-total"), "the branch label is on its newest commit: {on_branch}");
    assert_eq!(head_after_branch, "main", "the repository stays on its branch");
    assert!(matches!(tag_outcome, CommandOutcome::Completed), "{tag_outcome:?}");
    assert!(has_label(&on_tag, 0, "tag", "v1"), "the tag label is on its commit: {on_tag}");
    assert_eq!(on_tag.get("names").and_then(|names| names.get("label")).and_then(Value::as_str), Some("Branch / Tag:"));
    assert!(has_label(&on_repository, 0, "local-branch", "main"), "the current branch's label is back: {on_repository}");
}

/// Covers GITHISTORY-022 and GITHISTORY-090: Filter History finds commits by message, id, author and file, keeps earlier texts, and clearing brings the whole
/// history back; an unknown field fails.
#[test]
fn filter_history_should_search_the_field_and_remember_earlier_texts() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let short = short_of(&head);
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    drop(window.run("git.set-history-filter", &[("text", "Order"), ("field", "message")]));
    let by_message = window.wait_history(|state| state.get("isFiltering") == Some(&json!(true)) && state.get("commitCount") == Some(&json!(1)));
    drop(window.run("git.set-history-filter", &[("text", &short), ("field", "id")]));
    let by_id = window.wait_history(|state| state.get("commitCount") == Some(&json!(1)));
    drop(window.run("git.set-history-filter", &[("text", "Ada"), ("field", "author")]));
    let by_author = window.wait_history(|state| state.get("commitCount") == Some(&json!(3)));
    let path = window.repo.path("src/Order.cs").to_string_lossy().into_owned();
    drop(window.run("git.set-history-filter", &[("text", &path), ("field", "file")]));
    let by_file = window.wait_history(|state| {
        state.get("filter").and_then(|filter| filter.get("field")) == Some(&json!("file")) && state.get("commitCount") == Some(&json!(1))
    });
    let earlier = window.state().get("filter").and_then(|filter| filter.get("earlier")).cloned().unwrap_or_default();
    let invalid = window.run("git.set-history-filter", &[("text", "x"), ("field", "mood")]);
    drop(window.run("git.set-history-filter", &[("text", ""), ("field", "all")]));
    let cleared = window.wait_history(|state| state.get("isFiltering") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(3)));

    // Assert
    assert_eq!(commit_message(&by_message, 0), "src/Order.cs");
    assert_eq!(
        by_id.get("commits").and_then(Value::as_array).and_then(|commits| commits.first()).and_then(|commit| commit.get("id")).and_then(Value::as_str),
        Some(head.as_str())
    );
    assert_eq!(by_author.get("commitCount"), Some(&json!(3)));
    assert_eq!(commit_message(&by_file, 0), "src/Order.cs");
    assert!(earlier.as_array().is_some_and(|texts| texts.iter().any(|text| text == &json!(short))), "the id filter is remembered: {earlier}");
    assert!(matches!(invalid, CommandOutcome::Failed { .. }), "an unknown field fails: {invalid:?}");
    assert_eq!(cleared.get("filter").and_then(|filter| filter.get("activeText")), Some(&json!(null)));
}

/// Covers GITHISTORY-010, GITHISTORY-011, GITHISTORY-015 and GITHISTORY-016: the branch filter keeps matching branches with their folders, folders collapse,
/// and adding a branch to the history joins its commits in one band that clearing takes away.
#[test]
fn branch_tree_should_filter_collapse_and_toggle_branches_in_history() {
    // Arrange
    let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");
    let before = window.state();

    // Act
    drop(window.run("git.set-branch-filter", &[("text", "cart")]));
    let filtered = window.state();
    drop(window.run("git.set-branch-filter", &[("text", "")]));
    let all = window.state();
    drop(window.run("git.toggle-branch-folder", &[("folder", "local/feature")]));
    let collapsed = window.state();
    drop(window.run("git.toggle-branch-folder", &[("folder", "local/feature")]));
    drop(window.run("git.toggle-branch-in-history", &[("branch", "feature/cart-total")]));
    let toggled =
        window.wait_history(|state| state.get("toggledBranches") == Some(&json!(["feature/cart-total"])) && state.get("commitCount") == Some(&json!(4)));
    let unsynced = window.run("git.toggle-unsynced-only", &[]);
    drop(window.run("git.clear-toggled-branches", &[]));
    let cleared = window.wait_history(|state| state.get("toggledBranches") == Some(&json!([])) && state.get("commitCount") == Some(&json!(3)));

    // Assert
    let key_of = |state: &Value, text: &str| {
        state
            .get("treeRows")
            .and_then(Value::as_array)
            .and_then(|rows| rows.iter().find(|row| row.get("text") == Some(&json!(text))))
            .and_then(|row| row.get("key"))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    assert_eq!(key_of(&filtered, "cart-total").as_deref(), Some("branch:feature/cart-total"));
    assert!(key_of(&filtered, "main").is_none(), "a branch without the text is left out: {filtered}");
    assert!(key_of(&filtered, "feature").is_some(), "its folder stays: {filtered}");
    assert!(key_of(&all, "main").is_some(), "clearing the filter brings it back: {all}");
    assert_eq!(
        collapsed
            .get("treeRows")
            .and_then(Value::as_array)
            .and_then(|rows| rows.iter().find(|row| row.get("key") == Some(&json!("folder:local/feature"))))
            .and_then(|row| row.get("isExpanded")),
        Some(&json!(false))
    );
    assert_eq!(key_of(&collapsed, "cart-total"), None, "the collapsed folder hides its branch");
    assert_eq!(before.get("commitCount"), Some(&json!(3)));
    assert_eq!(toggled.get("bands").and_then(|bands| bands.get("isSingleBand")), Some(&json!(true)), "the history shows one band: {toggled}");
    assert_eq!(toggled.get("bands").and_then(|bands| bands.get("localLinks")).and_then(Value::as_array).map(Vec::len), Some(0));
    assert!(matches!(unsynced, CommandOutcome::Failed { .. }), "unsynced only is not available with several branches: {unsynced:?}");
    assert_eq!(cleared.get("commitCount"), Some(&json!(3)));
}

/// Covers GITHISTORY-003, GITHISTORY-020 and GITHISTORY-039: the toolbar toggles labels and the branches pane collapses to its strip and back.
#[test]
fn toolbar_and_pane_should_toggle_labels_and_collapse() {
    // Arrange
    let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");
    let before = window.state();

    // Act
    drop(window.run("git.toggle-local-branch-labels", &[]));
    let without_local = window.state();
    drop(window.run("git.toggle-first-parent", &[]));
    let first_parent = window.wait_history(|state| {
        state
            .get("toolbar")
            .and_then(Value::as_array)
            .and_then(|toolbar| toolbar.iter().find(|item| item.get("command") == Some(&json!("git.toggle-first-parent"))))
            .and_then(|item| item.get("isChecked"))
            == Some(&json!(true))
    });
    drop(window.run("git.toggle-branches-pane", &[]));
    let collapsed = window.state();
    let collapsed_drawn = window.is_drawn("git-branches-collapsed");
    let expanded_drawn = window.is_drawn("git-branches-pane");
    let expand = window.click("git-expand-branches");
    let back = window.state();

    // Assert
    assert!(has_label(&before, 0, "local-branch", "main"));
    assert!(!has_label(&without_local, 0, "local-branch", "main"), "local labels are hidden: {without_local}");
    assert_eq!(
        first_parent
            .get("toolbar")
            .and_then(Value::as_array)
            .and_then(|toolbar| toolbar.iter().find(|item| item.get("command") == Some(&json!("git.toggle-first-parent"))))
            .and_then(|item| item.get("isChecked")),
        Some(&json!(true))
    );
    assert_eq!(collapsed.get("isLeftCollapsed"), Some(&json!(true)));
    assert!(collapsed_drawn && !expanded_drawn, "the strip replaces the pane while collapsed");
    assert!(expand, "the strip has a button to expand it");
    assert_eq!(back.get("isLeftCollapsed"), Some(&json!(false)));
    assert_eq!(window.bounds("git-branches-pane").size.width, px(290.0), "the pane is 290 px wide as measured");
}

/// Covers GITHISTORY-050 and GITHISTORY-091: the details of a commit show its files and close, take the whole height, and open in a tab called like the title.
#[test]
fn show_commit_details_should_show_its_files_toggle_full_height_and_open_in_a_tab() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let short = short_of(&head);
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let outcome = window.run("git.show-commit-details", &[("commit", &head)]);
    let shown = window.wait_history(|state| state.get("details").and_then(|details| details.get("commit")) == Some(&json!(head)));
    let files = window.wait_state("git.commit-files", |read| read.get("fileCount") == Some(&json!(1)));
    let panel_drawn = window.is_drawn("git-commit-details");
    let details_width = window.bounds("git-details-right").size.width;
    drop(window.run("git.toggle-commit-details-full-height", &[]));
    let full_height = window.state().get("details").and_then(|details| details.get("isFullHeight")).cloned().unwrap_or_default();
    drop(window.run("git.open-commit-details-in-new-tab", &[]));
    window.git.window.run_until_parked();
    let documents = window.git.shell.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
    let tab_drawn = window.is_drawn("git-commit-details-tab");
    drop(window.run("git.close-commit-details", &[]));
    let closed = window.state().get("details").cloned().unwrap_or_default();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(shown.get("details").and_then(|details| details.get("shortId")), Some(&json!(short.as_str())));
    assert_eq!(files.get("commit"), Some(&json!(head)));
    let listed = files.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
    assert_eq!(listed.len(), 1, "the newest commit added one file: {files}");
    assert_eq!(listed.first().and_then(|file| file.get("path")), Some(&json!("src/Order.cs")));
    assert_eq!(listed.first().and_then(|file| file.get("letter")), Some(&json!("A")));
    assert!(panel_drawn, "the details panel is drawn");
    assert_eq!(details_width, px(355.0), "the details' right part is 355 px wide as measured");
    assert_eq!(full_height, json!(true));
    let details_tab = documents
        .get("documents")
        .and_then(Value::as_array)
        .and_then(|entries| entries.iter().find(|entry| entry.get("path") == Some(&json!(format!("commit-details:{head}")))))
        .cloned()
        .unwrap_or_default();
    assert_eq!(details_tab.get("title"), Some(&json!(format!("Commit {short}"))));
    assert_eq!(details_tab.get("isFile"), Some(&json!(false)));
    assert!(tab_drawn, "the details tab is drawn once it is active");
    assert_eq!(closed, Value::Null, "closing removes the details");
}

/// Covers GITHISTORY-050: the details of a commit that is only on another branch are shown too, by the whole id, a short one or the branch, and the selected
/// row of the history stays.
#[test]
fn show_commit_details_when_the_history_does_not_list_the_commit_should_read_it() {
    let branch = "feature/cart-total";
    for digit_count in [Some(40), Some(7), None] {
        // Arrange
        let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");
        let tip = window.repo.git(["rev-parse", branch]).expect("the branch is there");
        let named = digit_count.and_then(|count| tip.get(..count)).unwrap_or(branch);
        let selected = window.state()["selectedCommit"].clone();

        // Act
        let outcome = window.run("git.show-commit-details", &[("commit", named)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "named: {named}");
        let shown = window.wait_history(|state| state["details"]["commit"] == json!(tip));
        assert_eq!((&shown["details"]["commit"], &shown["selectedCommit"]), (&json!(tip), &selected), "named: {named}");
        let files = window.wait_state("git.commit-files", |read| read["fileCount"] == json!(1));
        assert_eq!((&files["commit"], &files["files"][0]["path"]), (&json!(tip), &json!("src/Cart.cs")), "named: {named}");
        assert!(window.is_drawn("git-details-right"), "named: {named}");
        assert_eq!(window.run("git.open-commit-details-in-new-tab", &[]), CommandOutcome::Completed, "named: {named}");
    }
}

/// Covers GITHISTORY-050: what is no commit is told in the message bar, and the details stay as they are.
#[test]
fn show_commit_details_when_there_is_no_such_commit_should_say_so() {
    // Arrange
    let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");
    let head = window.repo.git(["rev-parse", "HEAD"]).expect("the head");
    drop(window.run("git.show-commit-details", &[("commit", &head)]));

    // Act
    drop(window.run("git.show-commit-details", &[("commit", "0123456789")]));

    // Assert
    let state = window.wait_history(|state| state["message"].is_object());
    assert!(state["message"].to_string().contains("no commit"), "{}", state["message"]);
    assert_eq!(state["details"]["commit"], json!(head));
}

/// Covers GITHISTORY-050: while the window is not open there is no history whose details could show, and the command says that.
#[test]
fn show_commit_details_when_the_window_is_not_open_should_say_so() {
    // Arrange
    let mut window = RepositoryWindow::open_changes_only(example_repository()).expect("the window opens");
    let head = window.repo.git(["rev-parse", "HEAD"]).expect("the head");

    // Act
    let outcome = window.run("git.show-commit-details", &[("commit", &head)]);

    // Assert
    let CommandOutcome::Failed { message } = outcome else { panic!("the command must fail: {outcome:?}") };
    assert!(message.contains("not open"), "{message}");
}

/// Returns the answers of a question state as (id, label, isDefault) triples.
fn answers_of(question: &Value) -> Vec<(String, String, bool)> {
    question
        .get("answers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|answer| {
            (
                answer.get("id").and_then(Value::as_str).unwrap_or_default().to_owned(),
                answer.get("label").and_then(Value::as_str).unwrap_or_default().to_owned(),
                answer.get("isDefault").and_then(Value::as_bool).unwrap_or(false),
            )
        })
        .collect()
}

/// Makes a bare repository beside `repo` and adds it as `origin`, and pushes `main` to it.
fn add_origin(repo: &TestRepository) -> PathBuf {
    let remote = repo.root().join("origin.git");
    repo.git_in(repo.root(), ["init", "--quiet", "--bare", remote.to_string_lossy().as_ref()], b"").expect("the bare repository is made");
    repo.git(["remote", "add", "origin", remote.to_string_lossy().as_ref()]).expect("the remote is added");
    repo.git(["push", "--quiet", "--set-upstream", "origin", "main"]).expect("main is pushed");
    remote
}

/// Covers GITBRANCH-033 and GITHISTORY-060: checking out a commit asks, Cancel changes nothing, and checking it out leaves the repository without a branch.
#[test]
fn checkout_commit_should_ask_and_detach_the_head() {
    // Arrange
    let repo = example_repository();
    let target = repo.git(["rev-parse", "HEAD~1"]).expect("the commit to check out");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let first = window.run("git.checkout-commit", &[("commit", &target)]);
    let question = window.wait_question("git.checkout-commit");
    let canceled = window.answer("cancel");
    window.settle();
    let after_cancel = window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).ok();
    drop(window.run("git.checkout-commit", &[("commit", &target)]));
    drop(window.wait_question("git.checkout-commit"));
    let checked = window.answer("checkout");
    let state = window.wait_history(|state| state.get("selectedCommit") == Some(&json!(target)) && state.get("isLoading") == Some(&json!(false)));

    // Assert
    assert!(matches!(first, CommandOutcome::Asked { .. }), "the question opens: {first:?}");
    assert!(
        question
            .get("question")
            .and_then(Value::as_str)
            .is_some_and(|text| text.contains("without a branch") || text.contains("no branch") || text.contains("branch")),
        "{question}"
    );
    assert!(answers_of(&question).iter().any(|(id, label, _)| id == "checkout" && label == "Checkout"), "{question}");
    assert!(matches!(canceled, CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. }), "{canceled:?}");
    assert_eq!(after_cancel.as_deref(), Some("main"), "Cancel leaves the branch checked out");
    assert!(matches!(checked, CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. }), "{checked:?}");
    assert_eq!(window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).ok().as_deref(), Some("HEAD"), "the repository has no branch");
    assert_eq!(window.repo.git(["rev-parse", "HEAD"]).ok().as_deref(), Some(target.as_str()));
    assert!(state.get("error").is_none_or(Value::is_null), "{state}");
}

/// Covers GITHISTORY-060 and GITHISTORY-091: reverting asks first, makes a commit that undoes the chosen one, and the message bar names the new commit as a
/// link in the window.
#[test]
fn revert_commit_should_ask_and_make_the_revert_commit_with_a_link_in_the_bar() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());

    // Act
    let first = window.run("git.revert-commit", &[("commit", &head)]);
    let question = window.wait_question("git.revert-commit");
    drop(window.answer("cancel"));
    window.settle();
    let count_after_cancel = window.log().len();
    drop(window.run("git.revert-commit", &[("commit", &head)]));
    drop(window.wait_question("git.revert-commit"));
    let reverted = window.answer("revert");
    let state = window.wait_history(|state| {
        state.get("commitCount") == Some(&json!(4))
            && state
                .get("commits")
                .and_then(Value::as_array)
                .and_then(|commits| commits.first())
                .and_then(|commit| commit.get("message"))
                .and_then(Value::as_str)
                .is_some_and(|message| message.starts_with("Revert"))
    });
    let bar = window.repository_message();
    let link_drawn = window.is_drawn("git-history-message-bar-commit");

    // Assert
    assert!(matches!(first, CommandOutcome::Asked { .. }), "{first:?}");
    assert_eq!(question.get("kind"), Some(&json!("git.revert-commit")));
    assert!(answers_of(&question).iter().any(|(id, label, is_default)| id == "revert" && label == "Revert" && *is_default), "{question}");
    assert_eq!(count_after_cancel, 3, "Cancel makes no commit");
    assert!(matches!(reverted, CommandOutcome::Completed | CommandOutcome::Started { .. }), "{reverted:?}");
    assert!(commit_message(&state, 0).starts_with("Revert"), "the revert commit is newest: {state}");
    assert!(!window.repo.path("src/Order.cs").exists(), "the reverted commit's change is undone");
    assert_eq!(bar.get("kind"), Some(&json!("information")), "{bar}");
    assert!(bar.get("text").and_then(Value::as_str).is_some_and(|text| text.starts_with("Commit ") && text.ends_with(" was created.")), "{bar}");
    assert!(link_drawn, "the short id in the message bar is a link");
}

/// Covers GITHISTORY-061 and GITHISTORY-063: Reset asks with the number of commits taken off and its default answer, moves the branch, keeps or deletes the
/// files as chosen, and the message bar's Undo moves the branch back.
#[test]
fn reset_branch_should_ask_with_the_count_and_offer_undo() {
    // Arrange
    let repo = example_repository();
    let old_head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let target = repo.git(["rev-parse", "HEAD~2"]).expect("the commit to reset to");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());
    window.repo.write("Readme.md", "local change\n").expect("a local change");

    // Act
    drop(window.run("git.reset-branch", &[("commit", &target), ("mode", "keep-changes")]));
    let keep_question = window.wait_question("git.reset-keep-changes");
    drop(window.answer("reset"));
    let after_keep = window.wait_history(|state| {
        state.get("selectedCommit").is_some_and(|id| id.as_str().is_some_and(|id| id.starts_with(&short_of(&target))))
            && state.get("commitCount") == Some(&json!(1))
    });
    let kept_file = fs::read_to_string(window.repo.path("Readme.md")).unwrap_or_default();
    let reset_short = window.repo.git(["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    let bar = window.repository_message();
    let undo_drawn = window.is_drawn("git-history-message-bar-action");
    if undo_drawn {
        window.click("git-history-message-bar-action");
    }
    let after_undo = window.wait_history(|state| state.get("commitCount") == Some(&json!(3)));
    let restored_head = window.repo.git(["rev-parse", "HEAD"]).unwrap_or_default();

    // Delete changes: modify a tracked file and ask for the reset that loses it.
    window.repo.write("src/Cart.cs", "lost\n").expect("a local change");
    drop(window.run("git.reset-branch", &[("commit", &target), ("mode", "delete-changes")]));
    let delete_question = window.wait_question("git.reset-delete-changes");
    drop(window.answer("cancel"));
    window.settle();
    let still_modified = fs::read_to_string(window.repo.path("src/Cart.cs")).unwrap_or_default();

    // Assert
    let buttons = answers_of(&keep_question);
    assert!(keep_question.get("question").and_then(Value::as_str).is_some_and(|text| text.contains("taking 2 commits off")), "{keep_question}");
    assert!(buttons.iter().any(|(id, label, _)| id == "reset" && label == "Reset and Keep Changes"), "{keep_question}");
    assert!(
        buttons.iter().any(|(id, label, is_default)| id == "cancel" && label == "Cancel" && !is_default),
        "the action is the default for Keep Changes: {keep_question}"
    );
    assert_eq!(kept_file, "local change\n", "Keep Changes leaves the file as it was");
    assert!(matches!(after_keep.get("commitCount"), Some(value) if value == &json!(1)), "{after_keep}");
    assert_eq!(bar.get("text").and_then(Value::as_str), Some(format!("The branch was reset to {reset_short}.").as_str()), "{bar}");
    assert_eq!(bar.get("action").and_then(|action| action.get("label")), Some(&json!("Undo")), "{bar}");
    assert!(undo_drawn, "the bar offers Undo");
    assert_eq!(after_undo.get("commitCount"), Some(&json!(3)), "Undo moves the branch back");
    assert_eq!(restored_head, old_head, "Undo restores the old head");
    assert_eq!(still_modified, "lost\n", "Cancel keeps the local change");
    let delete_buttons = answers_of(&delete_question);
    assert!(delete_buttons.iter().any(|(id, label, is_default)| id == "reset" && label == "Reset and Delete Changes" && !is_default), "{delete_question}");
    assert!(
        delete_buttons.iter().any(|(id, label, is_default)| id == "cancel" && label == "Cancel" && *is_default),
        "Cancel is the default for Delete Changes: {delete_question}"
    );
    assert!(delete_question.get("note").and_then(Value::as_str).is_some_and(|note| note.contains("cannot be brought back")), "{delete_question}");
}

/// Covers GITHISTORY-060: cherry-pick asks and copies the commit onto the current branch.
#[test]
fn cherry_pick_commit_should_ask_and_copy_the_commit() {
    // Arrange
    let repo = example_repository();
    let feature = repo.git(["rev-parse", "feature/cart-total"]).expect("the branch commit");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());

    // Act
    drop(window.run("git.cherry-pick-commit", &[("commit", &feature)]));
    let question = window.wait_question("git.cherry-pick-commit");
    drop(window.answer("cherry-pick"));
    let state = window.wait_history(|state| {
        state.get("commitCount") == Some(&json!(4))
            && state
                .get("commits")
                .and_then(Value::as_array)
                .and_then(|commits| commits.first())
                .and_then(|commit| commit.get("parents"))
                .and_then(Value::as_array)
                .is_some_and(|parents| parents.len() == 1)
    });

    // Assert
    assert_eq!(question.get("kind"), Some(&json!("git.cherry-pick-commit")));
    assert_eq!(state.get("commitCount"), Some(&json!(4)));
    assert_eq!(window.repo.git(["show", "HEAD:src/Cart.cs"]).ok().as_deref(), Some("cart total"), "the copied change is in the new commit");
    assert_eq!(window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).ok().as_deref(), Some("main"));
}

/// Covers GITHISTORY-062: the Squash Commits dialog takes the selected commits, fills their joined message, and squashing asks and joins them into one.
#[test]
fn squash_dialog_should_join_the_selected_commits_after_a_question() {
    // Arrange
    let repo = example_repository();
    let newer = repo.git(["rev-parse", "HEAD"]).expect("the newest commit");
    let older = repo.git(["rev-parse", "HEAD~1"]).expect("the commit before it");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());

    // Act
    let not_enough = window.run("git.show-squash-commits-dialog", &[("commits", &newer)]);
    let shown = window.run("git.show-squash-commits-dialog", &[("commits", &format!("{newer},{older}"))]);
    let form = window.state().get("squash").cloned().unwrap_or_default();
    drop(window.run("git.set-squash-message", &[("message", "Cart and Order")]));
    let message_after = window.state().get("squash").and_then(|squash| squash.get("message")).cloned().unwrap_or_default();
    let confirm = window.run("git.confirm-squash-commits", &[]);
    let question = window.wait_question("git.squash-commits");
    drop(window.answer("squash"));
    let state = window.wait_history(|state| {
        state.get("commitCount") == Some(&json!(2))
            && state.get("commits").and_then(Value::as_array).and_then(|commits| commits.first()).and_then(|commit| commit.get("message"))
                == Some(&json!("Cart and Order"))
    });
    let closed_form = window.state().get("squash").cloned().unwrap_or_default();

    // Assert
    assert!(matches!(not_enough, CommandOutcome::Failed { .. }), "one commit is not enough: {not_enough:?}");
    assert!(matches!(shown, CommandOutcome::Completed), "{shown:?}");
    assert_eq!(form.get("commits"), Some(&json!([older, newer])), "oldest first: {form}");
    assert!(
        form.get("message").and_then(Value::as_str).is_some_and(|message| message.contains("src/Cart.cs") && message.contains("src/Order.cs")),
        "the message joins theirs: {form}"
    );
    assert_eq!(message_after, json!("Cart and Order"));
    assert!(matches!(confirm, CommandOutcome::Completed | CommandOutcome::Asked { .. }), "{confirm:?}");
    assert_eq!(question.get("kind"), Some(&json!("git.squash-commits")));
    assert_eq!(question.get("items").and_then(Value::as_array).map(Vec::len), Some(2), "the question lists the two commits: {question}");
    assert_eq!(state.get("commitCount"), Some(&json!(2)), "{state}");
    assert_eq!(closed_form, Value::Null, "the dialog closes when it confirms");
    let head: Vec<String> = window.repo.git(["log", "--format=%s", "-2"]).unwrap_or_default().lines().map(str::to_owned).collect();
    assert_eq!(head, ["Cart and Order", "Readme.md"], "the branch has the squashed commit on top");
}

/// Covers GITHISTORY-060 and GITHISTORY-064: New Tag creates an annotated tag through its dialog, and Delete Tag asks first and removes the tag.
#[test]
fn new_tag_dialog_and_delete_tag_should_create_and_remove_tags() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    repo.git(["tag", "old", "HEAD~1"]).expect("a tag to delete");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());

    // Act
    let shown = window.run("git.show-new-tag-dialog", &[("commit", &head)]);
    let empty_confirm = window.run("git.confirm-new-tag", &[]);
    drop(window.run("git.set-new-tag-name", &[("name", "v2")]));
    drop(window.run("git.set-new-tag-message", &[("message", "Release 2")]));
    let confirm = window.run("git.confirm-new-tag", &[]);
    drop(window.settle());
    let tags = window.wait_state("git.tags", |state| {
        state.get("tags").and_then(Value::as_array).is_some_and(|listed| listed.iter().any(|tag| tag.get("name") == Some(&json!("v2"))))
    });
    drop(window.run("git.delete-tag", &[("tag", "old")]));
    let question = window.wait_question("git.delete-tag");
    drop(window.answer("delete"));
    drop(window.settle());
    let after_delete = window.wait_state("git.tags", |state| {
        state.get("tags").and_then(Value::as_array).is_some_and(|listed| listed.iter().all(|tag| tag.get("name") != Some(&json!("old"))))
    });

    // Assert
    assert!(matches!(shown, CommandOutcome::Completed), "{shown:?}");
    assert!(matches!(empty_confirm, CommandOutcome::Failed { .. }), "an empty name is refused: {empty_confirm:?}");
    assert!(matches!(confirm, CommandOutcome::Completed | CommandOutcome::Started { .. }), "{confirm:?}");
    assert!(
        tags.get("tags")
            .and_then(Value::as_array)
            .is_some_and(|tags| tags.iter().any(|tag| tag.get("name") == Some(&json!("v2")) && tag.get("commit") == Some(&json!(head)))),
        "{tags}"
    );
    assert_eq!(window.state().get("newTag").cloned().unwrap_or_default(), Value::Null, "the dialog closed");
    assert_eq!(window.repo.git(["tag", "--list", "v2"]).ok().as_deref(), Some("v2"));
    assert!(
        window.repo.git(["for-each-ref", "--format=%(contents)", "refs/tags/v2"]).unwrap_or_default().contains("Release 2"),
        "the tag is annotated with the message"
    );
    assert_eq!(question.get("kind"), Some(&json!("git.delete-tag")));
    assert!(answers_of(&question).iter().any(|(id, label, _)| id == "delete" && label == "Delete"), "{question}");
    assert_eq!(window.repo.git(["tag", "--list", "old"]).ok().as_deref(), Some(""), "the tag is gone");
    assert!(
        after_delete.get("tags").and_then(Value::as_array).is_some_and(|listed| listed.iter().all(|tag| tag.get("name") != Some(&json!("old")))),
        "{after_delete}"
    );
}

/// Covers GITHISTORY-014, GITHISTORY-060 and GITBRANCH-010: Push Tag pushes a tag to the server, Unset Upstream makes the branch follow nothing, and
/// Amending changes the message of the newest commit and offers Undo.
#[test]
fn push_tag_unset_upstream_and_amend_message_should_work_with_a_server() {
    // Arrange
    let repo = example_repository();
    let remote = add_origin(&repo);
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    repo.git(["tag", "v1", &head]).expect("a tag");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());

    // Act
    let pushed = window.run("git.push-tag", &[("tag", "v1")]);
    window.settle();
    let on_server = window.repo.git_in(&remote, ["rev-parse", "refs/tags/v1"], b"").ok();
    drop(window.run("git.unset-upstream-branch", &[("branch", "main")]));
    window.settle();
    let upstream = window.repo.git(["rev-parse", "--abbrev-ref", "main@{upstream}"]);
    let amended = window.run("git.amend-commit-message", &[("commit", &head), ("message", "A better message")]);
    let amend_question = window.wait_question("git.amend-on-server");
    drop(window.answer("amend"));
    let state = window.wait_history(|state| {
        state.get("commits").and_then(Value::as_array).and_then(|commits| commits.first()).and_then(|commit| commit.get("message"))
            == Some(&json!("A better message"))
    });
    let amended_short = window.repo.git(["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    let bar = window.repository_message();
    window.click("git-history-message-bar-action");
    let undone = window.wait_history(|current| {
        current.get("commits").and_then(Value::as_array).and_then(|commits| commits.first()).and_then(|commit| commit.get("id")) == Some(&json!(head))
    });

    // Assert
    assert!(matches!(pushed, CommandOutcome::Started { .. }), "{pushed:?}");
    assert_eq!(on_server.as_deref(), Some(head.as_str()), "the tag reached the server");
    assert!(upstream.is_err(), "the branch follows nothing: {upstream:?}");
    assert!(matches!(amended, CommandOutcome::Asked { .. }), "the last commit is on the server: {amended:?}");
    assert_eq!(amend_question.get("kind"), Some(&json!("git.amend-on-server")));
    assert_eq!(bar.get("text").and_then(Value::as_str), Some(format!("Commit {amended_short} was amended.").as_str()), "{bar}");
    assert_eq!(bar.get("action").and_then(|action| action.get("label")), Some(&json!("Undo")), "{bar}");
    assert_eq!(
        undone.get("commits").and_then(Value::as_array).and_then(|commits| commits.first()).and_then(|commit| commit.get("id")),
        Some(&json!(head)),
        "Undo brings the old commit back"
    );
    assert_eq!(commit_message(&state, 0), "A better message");
}

/// Returns a repository whose `main` and its upstream `origin/main` have one commit each that the other does not.
fn divergent_repository() -> TestRepository {
    let repo = example_repository();
    let remote = add_origin(&repo);
    repo.commit_file("src/Local.cs", "local\n").expect("a local commit");
    let clone = repo.root().join("clone");
    repo.git_in(repo.root(), ["clone", "--quiet", remote.to_string_lossy().as_ref(), clone.to_string_lossy().as_ref()], b"").expect("a clone is made");
    fs::create_dir_all(clone.join("src")).expect("the folder is made");
    fs::write(clone.join("src").join("Remote.cs"), "remote\n").expect("the file is written");
    repo.git_in(&clone, ["add", "--all"], b"").expect("it is staged");
    repo.git_in(&clone, ["-c", "user.name=Ada Example", "-c", "user.email=ada@example.invalid", "commit", "--quiet", "--message", "From the server"], b"")
        .expect("it is committed");
    repo.git_in(&clone, ["push", "--quiet", "origin", "main"], b"").expect("it is pushed");
    repo.git(["fetch", "--quiet", "origin"]).expect("the remote is fetched");
    repo
}

/// Covers GITHISTORY-031, GITHISTORY-032, GITHISTORY-038 and GITHISTORY-020: the incoming and outgoing commits show with their bands, counts and links, and
/// Show Outgoing / Incoming Only keeps just them.
#[test]
#[expect(clippy::too_many_lines, reason = "the test checks the bands, the flags, the filter and the toolbar of one repository together")]
fn history_should_separate_incoming_and_outgoing_commits_and_filter_the_unsynced_ones() {
    // Arrange
    let repo = divergent_repository();
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    let state = window.wait_history(|state| {
        state.get("commitCount") == Some(&json!(5)) && state.get("bands").and_then(|bands| bands.get("incomingCount")) == Some(&json!(1))
    });
    let titles: Vec<String> = state
        .get("commits")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|commit| commit.get("message").and_then(Value::as_str).unwrap_or_default().to_owned())
        .collect();
    let incoming_index = titles.iter().position(|title| title == "From the server").unwrap_or_default();
    let outgoing_index = titles.iter().position(|title| title == "src/Local.cs").unwrap_or_default();

    // Act
    let unsynced = window.run("git.toggle-unsynced-only", &[]);
    let filtered = window.state();
    let _back = window.run("git.toggle-unsynced-only", &[]);
    let toolbar = window.state().get("toolbar").cloned().unwrap_or_default();
    drop(window.run("git.toggle-history-band", &[("band", "incoming")]));
    let band_collapsed = window.state();
    drop(window.run("git.toggle-history-band", &[("band", "incoming")]));
    let band_open = window.state();

    // Assert
    assert_eq!(state.get("bands").and_then(|bands| bands.get("incomingCount")), Some(&json!(1)), "{state}");
    assert_eq!(state.get("bands").and_then(|bands| bands.get("outgoingCount")), Some(&json!(1)), "{state}");
    assert_eq!(state.get("bands").and_then(|bands| bands.get("isIncomingCollapsed")), Some(&json!(false)), "the incoming band opens when it has commits");
    assert_eq!(
        state
            .get("bands")
            .and_then(|bands| bands.get("incomingLinks"))
            .and_then(Value::as_array)
            .map(|links| links.iter().map(|link| link.get("label").and_then(Value::as_str).unwrap_or_default().to_owned()).collect::<Vec<_>>()),
        Some(vec!["Fetch".to_owned(), "Pull".to_owned()])
    );
    assert_eq!(
        state
            .get("bands")
            .and_then(|bands| bands.get("localLinks"))
            .and_then(Value::as_array)
            .map(|links| links.iter().map(|link| link.get("label").and_then(Value::as_str).unwrap_or_default().to_owned()).collect::<Vec<_>>()),
        Some(vec!["Push".to_owned(), "Sync".to_owned()])
    );
    assert!(
        state
            .get("bands")
            .and_then(|bands| bands.get("incomingLinks"))
            .and_then(Value::as_array)
            .is_some_and(|links| links.iter().all(|link| link.get("isImplemented") == Some(&json!(true)))),
        "the server links belong to stage 4, which is implemented: {state}"
    );
    assert_eq!(
        state.get("commits").and_then(Value::as_array).and_then(|commits| commits.get(incoming_index)).and_then(|commit| commit.get("isIncoming")),
        Some(&json!(true)),
        "the server's commit is incoming: {state}"
    );
    assert_eq!(
        state.get("commits").and_then(Value::as_array).and_then(|commits| commits.get(outgoing_index)).and_then(|commit| commit.get("isOutgoing")),
        Some(&json!(true)),
        "the local commit is outgoing: {state}"
    );
    assert!(matches!(unsynced, CommandOutcome::Completed), "Show Outgoing / Incoming Only is now available: {unsynced:?}");
    assert_eq!(filtered.get("commitCount"), Some(&json!(2)), "only the unsynced commits show: {filtered}");
    assert!(
        filtered.get("commits").and_then(Value::as_array).is_some_and(|commits| commits
            .iter()
            .all(|commit| commit.get("isOutgoing") == Some(&json!(true)) || commit.get("isIncoming") == Some(&json!(true)))),
        "{filtered}"
    );
    assert_eq!(band_collapsed.get("bands").and_then(|bands| bands.get("isIncomingCollapsed")), Some(&json!(true)), "the band's chevron collapses it");
    assert_eq!(band_open.get("bands").and_then(|bands| bands.get("isIncomingCollapsed")), Some(&json!(false)), "and opens it again");
    assert_eq!(
        toolbar
            .as_array()
            .and_then(|items| items.iter().find(|item| item.get("command") == Some(&json!("git.toggle-unsynced-only"))))
            .and_then(|item| item.get("isEnabled")),
        Some(&json!(true)),
        "the button is enabled with a server: {toolbar}"
    );
}

/// Covers GITHISTORY-013, GITHISTORY-014 and GITHISTORY-060: the context menus of a branch, a commit and a tag hold the rows of the spec, with the rows of
/// later stages marked as not implemented and those that cannot be used now disabled.
#[test]
#[expect(clippy::too_many_lines, reason = "the test opens the branch, commit and older commit menus and checks their rows together")]
fn context_menus_should_offer_the_rows_of_the_spec_with_later_stages_not_implemented() {
    // Arrange
    let repo = example_repository();
    repo.git(["tag", "v1", "HEAD~1"]).expect("a tag");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    window.right_click("git-branches-row-3");
    let branch_menu = window.context_menu();
    window.press("escape");
    window.right_click("git-history-row-2");
    let commit_menu = window.context_menu();
    window.press("escape");
    window.right_click("git-history-row-3");
    let older_commit_menu = window.context_menu();
    window.press("escape");
    drop(window.run("git.toggle-branch-folder", &[("folder", "tags")]));
    window.git.window.run_until_parked();
    window.right_click("git-branches-row-5");
    let tag_menu = window.context_menu();
    drop(window.run("git.toggle-commit-details-full-height", &[]));
    drop(window.run("git.toggle-tag-labels", &[]));

    // Assert
    let row_of = |menu: &[Value], command: &str| {
        let mut pending: Vec<Value> = menu.to_vec();
        while let Some(row) = pending.pop() {
            if row.get("command") == Some(&json!(command)) {
                return row;
            }
            if let Some(rows) = row.get("rows").and_then(Value::as_array) {
                pending.extend(rows.iter().cloned());
            }
        }
        Value::Null
    };
    let labels: Vec<String> = branch_menu.iter().filter_map(|row| row.get("label")?.as_str().map(str::to_owned)).collect();
    for label in ["Checkout", "Checkout Tip Commit (--detach)", "New Local Branch From...", "Toggle Branch in History", "View History"] {
        assert!(labels.iter().any(|shown| shown == label), "the branch menu has {label}: {labels:?}");
    }
    assert!(
        branch_menu.iter().any(|row| row.get("label").and_then(Value::as_str).is_some_and(|label| label.starts_with("Merge 'main' into 'main'"))),
        "the merge row names both branches: {branch_menu:?}"
    );
    assert_eq!(row_of(&branch_menu, "git.checkout-branch").get("isEnabled"), Some(&json!(false)), "the current branch cannot be checked out: {branch_menu:?}");
    assert_eq!(row_of(&branch_menu, "git.delete-branch").get("isEnabled"), Some(&json!(false)), "{branch_menu:?}");
    assert_eq!(row_of(&branch_menu, "view.git-repository").get("isImplemented"), Some(&json!(true)), "{branch_menu:?}");
    assert_eq!(row_of(&branch_menu, "git.fetch").get("isImplemented"), Some(&json!(true)), "Fetch belongs to stage 4, which is implemented: {branch_menu:?}");
    let commit_labels: Vec<String> = commit_menu.iter().filter_map(|row| row.get("label")?.as_str().map(str::to_owned)).collect();
    for label in [
        "Checkout (--detach)",
        "View Commit Details",
        "Compare Commits...",
        "New Branch...",
        "New Tag...",
        "Revert",
        "Cherry-Pick",
        "Squash Commits...",
        "Go to Child",
        "Go to Parent",
        "Refresh",
        "Show Outgoing / Incoming Only",
    ] {
        assert!(commit_labels.iter().any(|shown| shown == label), "the commit menu has {label}: {commit_labels:?}");
    }
    assert_eq!(row_of(&commit_menu, "git.revert-commit").get("isImplemented"), Some(&json!(true)), "{commit_menu:?}");
    assert_eq!(row_of(&commit_menu, "git.reset-branch").get("isImplemented"), Some(&json!(true)), "{commit_menu:?}");
    assert_eq!(
        row_of(&commit_menu, "git.cherry-pick-commit").get("isEnabled"),
        Some(&json!(false)),
        "the newest commit cannot be cherry-picked onto itself: {commit_menu:?}"
    );
    assert_eq!(row_of(&older_commit_menu, "git.cherry-pick-commit").get("isEnabled"), Some(&json!(true)), "{older_commit_menu:?}");
    assert_eq!(
        row_of(&commit_menu, "git.new-branch").get("isImplemented"),
        Some(&json!(true)),
        "New Branch belongs to stage 3, which is implemented: {commit_menu:?}"
    );
    assert_eq!(row_of(&commit_menu, "git.compare-commits").get("isImplemented"), Some(&json!(true)), "Compare is implemented (COMPARE-073): {commit_menu:?}");
    assert_eq!(row_of(&commit_menu, "git.compare-commits").get("isEnabled"), Some(&json!(false)), "{commit_menu:?}");
    let tag_labels: Vec<String> = tag_menu.iter().filter_map(|row| row.get("label")?.as_str().map(str::to_owned)).collect();
    for label in [
        "Checkout Tip Commit (--detach)",
        "New Local Branch From...",
        "Rebase the current branch onto it",
        "Reset",
        "Cherry-Pick",
        "Delete",
        "View History",
        "Push",
    ] {
        assert!(tag_labels.iter().any(|shown| shown == label), "the tag menu has {label}: {tag_labels:?}");
    }
    assert_eq!(row_of(&tag_menu, "git.push-tag").get("isImplemented"), Some(&json!(true)), "{tag_menu:?}");
    assert_eq!(row_of(&tag_menu, "git.delete-tag").get("isImplemented"), Some(&json!(true)), "{tag_menu:?}");
}

/// Covers GITHISTORY-017: a double click on a branch only selects it unless the setting is on, and with the setting on it checks the branch out; a double
/// click on a folder collapses it whatever the setting says.
#[test]
fn double_click_on_a_branch_should_follow_the_setting_and_on_a_folder_collapse_it() {
    // Arrange
    let repo = example_repository();
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    let before = window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();

    // Act
    window.double_click("git-branches-row-2");
    let after_off =
        (window.state().get("selectedBranch").cloned().unwrap_or_default(), window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default());
    window.git.shell.context.update(|app| SettingsRegistry::set(app, &rustide_git::CHECK_OUT_BRANCHES_WITH_DOUBLE_CLICK_OR_ENTER, true));
    window.double_click("git-branches-row-2");
    let _after_on = window.wait_history(|state| state.get("title").and_then(Value::as_str).is_some_and(|title| title.ends_with("(feature/cart-total)")));
    window.double_click("git-branches-row-1");
    let folder = window
        .state()
        .get("treeRows")
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("key") == Some(&json!("folder:local/feature"))))
        .cloned()
        .unwrap_or_default();

    // Assert
    assert_eq!(before.trim(), "main", "the repository starts on main");
    assert_eq!(after_off.0, json!("branch:feature/cart-total"), "a double click selects the branch");
    assert_eq!(after_off.1.trim(), "main", "off by default, it checks nothing out");
    assert_eq!(
        window.repo.git(["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default().trim(),
        "feature/cart-total",
        "with the setting on it checks the branch out"
    );
    assert_eq!(folder.get("isExpanded"), Some(&json!(false)), "a folder collapses on a double click whatever the setting says: {folder}");
}

/// Covers GITHISTORY-050 and COMPARE-072: a file in the details has a context menu whose rows name Open, View History, Compare with Previous and Blame, with
/// the annotate row of a later stage marked not implemented.
#[test]
fn details_file_context_menu_should_offer_open_history_compare_and_the_later_stage_row_as_not_implemented() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.run("git.show-commit-details", &[("commit", &head)]));
    drop(window.wait_state("git.commit-files", |files| files.get("fileCount") == Some(&json!(1))));
    window.git.window.run_until_parked();

    // Act
    window.right_click("git-commit-files-row-1");
    let menu = window.context_menu();

    // Assert
    let labels: Vec<String> = menu.iter().filter_map(|row| row.get("label")?.as_str().map(str::to_owned)).collect();
    assert_eq!(labels, ["Open", "View History", "Compare with Previous...", "Blame (Annotate)"], "{menu:?}");
    let by_command = |command: &str| menu.iter().find(|row| row.get("command") == Some(&json!(command))).cloned().unwrap_or_default();
    assert_eq!(by_command("git.view-file-history").get("isImplemented"), Some(&json!(true)), "{menu:?}");
    assert_eq!(by_command("git.compare-with-previous").get("isImplemented"), Some(&json!(true)), "{menu:?}");
    assert_eq!(by_command("git.toggle-annotate").get("isImplemented"), Some(&json!(false)), "annotate belongs to L4: {menu:?}");
    let history_row = by_command("git.view-file-history");
    assert!(
        history_row.get("arguments").is_none_or(|arguments| arguments.to_string().contains("Order.cs")),
        "View History carries the file's path: {history_row}"
    );
}

/// Covers GITCHANGES-083 and GITHISTORY-022: View History of a file shows only the commits that changed it, as a plain filtered list that is cleared again.
#[test]
fn view_file_history_should_filter_the_history_to_the_file() {
    // Arrange
    let repo = example_repository();
    let file = repo.path("src/Order.cs").to_string_lossy().into_owned();
    let mut window = RepositoryWindow::open(repo).expect("the window opens");

    // Act
    let outcome = window.run("git.view-file-history", &[("path", &file)]);
    let filtered = window.wait_history(|state| state.get("isFiltering") == Some(&json!(true)) && state.get("commitCount") == Some(&json!(1)));
    let _clear = window.run("git.set-history-filter", &[("text", ""), ("field", "all")]);
    let back = window.wait_history(|state| state.get("isFiltering") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(3)));

    // Assert
    assert!(matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(filtered.get("filter").and_then(|filter| filter.get("field")), Some(&json!("file")), "{filtered}");
    assert_eq!(commit_message(&filtered, 0), "src/Order.cs");
    assert_eq!(back.get("commitCount"), Some(&json!(3)));
}

/// Covers GITCHANGES-023: with the Git Repository window registered, "View all commits" in the Git Changes window is a link that opens the repository
/// window at the current branch.
#[test]
fn view_all_commits_link_should_open_the_repository_window_at_the_current_branch() {
    // Arrange
    let mut window = RepositoryWindow::open_changes_only(example_repository()).expect("the window opens");
    let changes = window.changes();

    // Act
    let link = changes.pointer("/commitsLine/link").cloned().unwrap_or_default();
    window.click("git-commits-link");
    let history = window.wait_until(|state| state.get("commitCount") == Some(&json!(3)) && state.get("isLoading") == Some(&json!(false)));
    let documents = window.git.shell.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();

    // Assert
    assert_eq!(link.get("label"), Some(&json!("View all commits")), "{changes}");
    assert_eq!(link.get("command"), Some(&json!("view.git-repository")), "{changes}");
    assert_eq!(link.get("isImplemented"), Some(&json!(true)), "the link is implemented from stage 6 on: {changes}");
    assert_eq!(history.get("selectedBranch"), Some(&json!("repository")));
    assert_eq!(documents.get("active"), Some(&json!(DOCUMENT)), "the repository window's tab is active: {documents}");
    let is_file = documents
        .get("documents")
        .and_then(Value::as_array)
        .and_then(|entries| entries.iter().find(|entry| entry.get("path") == Some(&json!(DOCUMENT))))
        .and_then(|entry| entry.get("isFile"));
    assert_eq!(is_file, Some(&json!(false)));
}

/// Covers GITCHANGES-037 step 4 and GITCHANGES-071: the commit that the message bar names is a link that opens the repository window at that commit, and so is
/// the short id beside Amend.
#[test]
fn commit_links_in_the_changes_window_should_open_the_repository_window_at_the_commit() {
    // Arrange
    let repo = example_repository();
    let mut window = RepositoryWindow::open_changes_only(repo).expect("the window opens");
    fs::write(window.repo.path("src/New.cs"), "new\n").expect("a change is written");
    drop(window.run("git.refresh", &[]));
    drop(window.settle());
    window.wait_state("git.repository", |state| state.pointer("/fileCounts/changes").and_then(Value::as_u64).is_some_and(|count| count >= 1));
    drop(window.run("git.set-commit-message", &[("text", "A new file")]));
    let committed = window.run("git.commit-all", &[]);
    drop(window.settle());
    let new_head = window.repo.git(["rev-parse", "HEAD"]).unwrap_or_default();
    window.wait_state("git.repository", |state| state.pointer("/message/text").and_then(Value::as_str).is_some_and(|text| text.starts_with("Commit ")));
    window.git.window.run_until_parked();
    let bar_link_drawn = window.is_drawn("git-message-bar-commit");

    // Act
    window.click("git-message-bar-commit");
    let history = window.wait_until(|state| state.get("selectedCommit") == Some(&json!(new_head)) && state.get("isLoading") == Some(&json!(false)));
    let after_commit = window.git.shell.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
    drop(window.run("git.toggle-amend", &[]));
    let amend_state = window.wait_state("git.changes", |state| {
        state.pointer("/amend/shortId").is_some_and(Value::is_string) && state.pointer("/amend/isChecked") == Some(&json!(true))
    });
    let amend_short = amend_state.pointer("/amend/shortId").and_then(Value::as_str).unwrap_or_default().to_owned();
    let amend_link_drawn = window.is_drawn("git-amend-commit");
    window.click("git-amend-commit");
    let selected = window.wait_until(|state| state.get("selectedCommit").and_then(Value::as_str).is_some_and(|id| id.starts_with(&amend_short)));
    let still_checked = window.changes().pointer("/amend/isChecked").cloned().unwrap_or_default();

    // Assert
    assert!(matches!(committed, CommandOutcome::Started { .. } | CommandOutcome::Completed), "the commit starts: {committed:?}");
    assert!(bar_link_drawn, "the short id in the message bar is drawn as a link");
    assert_eq!(after_commit.get("active"), Some(&json!(DOCUMENT)));
    assert_eq!(history.get("selectedCommit"), Some(&json!(new_head)), "the repository window shows the new commit");
    assert!(amend_link_drawn, "the short id beside Amend is drawn as a link");
    assert_eq!(
        selected.get("selectedCommit").and_then(Value::as_str).map(|id| id.starts_with(&amend_short)),
        Some(true),
        "the link opens the repository window at the commit: {selected}"
    );
    assert_eq!(still_checked, json!(true), "clicking the link does not tick or untick Amend");
}

/// Covers GITHISTORY-001, GITBAR-012, GITHISTORY-010, GITHISTORY-022 and GITHISTORY-090: the toolbar buttons open the windows and the states, Filter History
/// starts with Enter and clears with Esc, and the earlier filters keep the texts.
#[test]
fn toolbar_filter_keys_and_earlier_filters_should_work_through_the_window() {
    // Arrange
    let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");
    assert!(window.git.shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new("view.git-repository"))));
    assert!(window.git.shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new("git.manage-branches"))));

    // Act: the filter box with the keyboard.
    window.click_at("git-filter-history");
    window.type_text("Order");
    let before_enter = window.state();
    window.press("enter");
    let filtered = window.wait_history(|state| state.get("isFiltering") == Some(&json!(true)) && state.get("commitCount") == Some(&json!(1)));
    window.press("escape");
    let cleared = window.wait_history(|state| state.get("isFiltering") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(3)));
    let earlier = cleared.get("filter").and_then(|filter| filter.get("earlier")).cloned().unwrap_or_default();
    let names_link = window.click("git-history-name-0");
    window.click_at("git-filter-history-arrow");
    let popup = window.is_drawn("menu-0");
    let menu = window.context_menu();
    window.press("escape");

    // Assert
    assert_eq!(before_enter.get("isFiltering"), Some(&json!(false)), "typing does not filter until Enter");
    assert_eq!(filtered.get("commitCount"), Some(&json!(1)), "{filtered}");
    assert_eq!(cleared.get("isFiltering"), Some(&json!(false)));
    assert!(earlier.as_array().is_some_and(|texts| texts.iter().any(|text| text == &json!("Order"))), "the filter is remembered: {earlier}");
    assert!(popup || !menu.is_empty(), "the arrow opens the list of earlier filters: {menu:?}");
    assert!(menu.iter().any(|row| row.get("label") == Some(&json!("Order"))), "{menu:?}");
    assert!(names_link, "the branch name is drawn as a link");
}

/// Covers GITHISTORY-060 and GITHISTORY-050: the commit's details offer Copy Commit ID and Copy Commit Details, and the Edit link starts editing the message
/// of the newest commit and Cancel ends it.
#[test]
fn commit_details_should_copy_and_edit_the_message_of_the_newest_commit() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.run("git.show-commit-details", &[("commit", &head)]));
    drop(window.wait_state("git.commit-files", |files| files.get("fileCount") == Some(&json!(1))));

    // Act
    let copy_id = window.run("git.copy-commit-id", &[("commit", &head)]);
    let copy_details = window.run("git.copy-commit-details", &[("commit", &head)]);
    let edit = window.run("git.edit-commit-message", &[("commit", &head)]);
    let editing = window.wait_until(|state| state.get("details").and_then(|details| details.get("isEditingMessage")) == Some(&json!(true)));
    let _cancel = window.run("git.cancel-edit-commit-message", &[]);
    let canceled = window.state();
    let older = window.repo.git(["rev-parse", "HEAD~1"]).expect("an older commit");
    let refused = window.run("git.edit-commit-message", &[("commit", &older)]);

    // Assert
    assert!(matches!(copy_id, CommandOutcome::Completed), "{copy_id:?}");
    assert!(matches!(copy_details, CommandOutcome::Completed), "{copy_details:?}");
    assert!(matches!(edit, CommandOutcome::Completed), "{edit:?}");
    assert_eq!(editing.get("details").and_then(|details| details.get("editedMessage")).and_then(Value::as_str).map(str::trim), Some("src/Order.cs"));
    assert_eq!(canceled.get("details").and_then(|details| details.get("isEditingMessage")), Some(&json!(false)));
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "an older commit's message is not edited here: {refused:?}");
}

/// Makes a repository with `count` commits on `main`, the newest "commit 204", through one fast-import run.
fn large_repository(count: usize) -> TestRepository {
    let repo = TestRepository::new().expect("a temporary repository is made");
    let mut stream = String::new();
    for index in 0..count {
        stream.push_str("commit refs/heads/main\n");
        writeln!(stream, "committer Ada Example <ada@example.invalid> {} +0000", 1_700_000_000 + index).expect("writing to a string cannot fail");
        let message = format!("commit {index}");
        writeln!(stream, "data {}\n{message}", message.len()).expect("writing to a string cannot fail");
        if index == 0 {
            stream.push_str("M 100644 inline file.txt\ndata 2\n0\n");
        } else {
            writeln!(stream, "M 100644 inline file.txt\ndata {}\n{index}", index.to_string().len() + 1).expect("writing to a string cannot fail");
        }
        stream.push('\n');
    }
    repo.git_in(&repo.folder(), ["fast-import", "--quiet"], stream.as_bytes()).expect("the history is imported");
    repo
}

/// Covers GITHISTORY-037 and GITHISTORY-091: the first page holds 200 commits and says there are more, and a state read past them makes the window read on.
#[test]
fn large_history_should_read_the_next_page_when_a_state_read_goes_past_it() {
    // Arrange
    let mut window = RepositoryWindow::open(large_repository(205)).expect("the window opens");
    let first = window.wait_history(|state| state.get("isLoading") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(200)));

    // Act
    let _past = window.state_part(200, 10);
    let all = window.wait_history(|state| state.get("isLoading") == Some(&json!(false)) && state.get("commitCount") == Some(&json!(205)));
    let oldest = window.state_part(204, 1);
    let loading_more = first.get("isLoadingMore").cloned().unwrap_or_default();

    // Assert
    assert_eq!(first.get("hasMore"), Some(&json!(true)), "the first page says there are more commits: {first}");
    assert_eq!(loading_more, json!(false), "the first page has been read");
    assert_eq!(all.get("hasMore"), Some(&json!(false)), "after the second page there is no more: {all}");
    assert_eq!(all.get("commitCount"), Some(&json!(205)));
    assert_eq!(
        all.get("commits").and_then(Value::as_array).and_then(|commits| commits.first()).and_then(|commit| commit.get("message")),
        Some(&json!("commit 204"))
    );
    assert_eq!(
        oldest.get("commits").and_then(Value::as_array).and_then(|commits| commits.first()).and_then(|commit| commit.get("message")),
        Some(&json!("commit 0")),
        "the root commit is the last of the second page"
    );
}

/// Covers GITHISTORY-020 and GITHISTORY-060: Alt+PgDn selects the parent of the selected commit and Alt+PgUp its child, while the window has the focus.
#[test]
fn go_to_parent_and_child_shortcuts_should_select_the_commit_before_and_the_newer_one() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let parent = repo.git(["rev-parse", "HEAD~1"]).expect("the parent");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());

    // Act
    window.press("alt-pagedown");
    let after_parent = window.wait_until(|state| state.get("selectedCommit") == Some(&json!(parent)));
    window.press("alt-pageup");
    let after_child = window.wait_until(|state| state.get("selectedCommit") == Some(&json!(head)));

    // Assert
    assert_eq!(after_parent.get("selectedCommit"), Some(&json!(parent)), "Alt+PgDn selects the parent");
    assert_eq!(after_child.get("selectedCommit"), Some(&json!(head)), "Alt+PgUp selects the newer commit again");
}

/// Covers GITHISTORY-060, GITHISTORY-062 and QUESTION-025: the New Tag and Squash Commits dialogs draw their boxes, take typed text, move the focus with
/// Tab and close with Escape or Enter.
#[test]
#[expect(clippy::too_many_lines, reason = "the test walks through the boxes and keys of both dialogs")]
fn history_dialogs_when_used_with_their_boxes_and_keys_should_edit_and_close() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let older = repo.git(["rev-parse", "HEAD~1"]).expect("the commit before it");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());

    // Act: the New Tag dialog shows its boxes, takes text and closes with Escape.
    let shown = window.run("git.show-new-tag-dialog", &[("commit", &head)]);
    let mut dialog = dialog_window(&mut window.git).expect("the New Tag dialog window opens");
    let fields =
        ["new-tag-name-label", "new-tag-message-label", "new-tag-name-box", "new-tag-message-box"].map(|selector| dialog.debug_bounds(selector).is_some());
    assert!(click_in(&mut dialog, "new-tag-name-box"), "the name box is drawn");
    dialog.simulate_input("v2");
    dialog.run_until_parked();
    let after_name = window.state().get("newTag").cloned().unwrap_or_default();
    dialog.simulate_keystrokes("tab");
    dialog.run_until_parked();
    dialog.simulate_input("Release 2");
    dialog.run_until_parked();
    let after_message = window.state().get("newTag").cloned().unwrap_or_default();
    dialog.simulate_keystrokes("escape");
    dialog.run_until_parked();
    let after_escape = window.state().get("newTag").cloned().unwrap_or_default();
    window.git.window.run_until_parked();

    // Act: typing the name of another tag and pressing Enter creates it.
    drop(window.run("git.show-new-tag-dialog", &[("commit", &head)]));
    let mut creating = dialog_window(&mut window.git).expect("the New Tag dialog opens again");
    assert!(click_in(&mut creating, "new-tag-name-box"), "the name box is drawn");
    creating.simulate_input("v3");
    creating.run_until_parked();
    creating.simulate_keystrokes("enter");
    creating.run_until_parked();
    drop(window.settle());
    let tags = window.wait_state("git.tags", |state| {
        state.get("tags").and_then(Value::as_array).is_some_and(|tags| tags.iter().any(|tag| tag.get("name") == Some(&json!("v3"))))
    });

    // Act: the Squash Commits dialog takes text, closes with Escape, and Enter asks the question.
    let commits = format!("{head},{older}");
    drop(window.run("git.show-squash-commits-dialog", &[("commits", &commits)]));
    let mut squash = dialog_window(&mut window.git).expect("the Squash Commits dialog window opens");
    let squash_drawn = squash.debug_bounds("squash-message-label").is_some() && squash.debug_bounds("dialog-text-box").is_some();
    assert!(click_in(&mut squash, "dialog-text-box"), "the message box is drawn");
    squash.simulate_keystrokes("ctrl-a");
    squash.simulate_input("Squashed");
    squash.run_until_parked();
    let squash_form = window.state().get("squash").cloned().unwrap_or_default();
    squash.simulate_keystrokes("tab");
    squash.simulate_keystrokes("shift-tab");
    squash.run_until_parked();
    squash.simulate_keystrokes("escape");
    squash.run_until_parked();
    let squash_after_escape = window.state().get("squash").cloned().unwrap_or_default();
    window.git.window.run_until_parked();

    drop(window.run("git.show-squash-commits-dialog", &[("commits", &commits)]));
    let mut squashing = dialog_window(&mut window.git).expect("the Squash Commits dialog opens again");
    assert!(click_in(&mut squashing, "dialog-text-box"), "the message box is drawn");
    squashing.simulate_keystrokes("ctrl-a");
    squashing.simulate_input("Squashed");
    squashing.run_until_parked();
    squashing.simulate_keystrokes("enter");
    squashing.run_until_parked();
    let question = window.wait_question("git.squash-commits");
    drop(window.answer("cancel"));

    // Assert
    assert!(matches!(shown, CommandOutcome::Completed), "{shown:?}");
    assert_eq!(fields, [true; 4], "the labels and boxes of the New Tag dialog are drawn");
    assert_eq!(after_name.get("name"), Some(&json!("v2")), "{after_name}");
    assert_eq!(after_message.get("message"), Some(&json!("Release 2")), "{after_message}");
    assert_eq!(after_escape, Value::Null, "Escape closes the dialog");
    assert!(tags.get("tags").and_then(Value::as_array).is_some_and(|tags| tags.iter().any(|tag| tag.get("name") == Some(&json!("v3")))), "{tags}");
    assert!(squash_drawn, "the label and box of the Squash Commits dialog are drawn");
    assert_eq!(squash_form.get("message"), Some(&json!("Squashed")), "{squash_form}");
    assert_eq!(squash_after_escape, Value::Null, "Escape closes the dialog");
    assert_eq!(question.get("kind"), Some(&json!("git.squash-commits")), "{question}");
}

/// Covers GITHISTORY-035: a commit's author shows the downloaded picture in place of the initials, and the picture of one address is asked for once.
#[test]
fn render_when_author_picture_downloads_should_show_it_instead_of_initials() {
    // Arrange
    let repo = example_repository();
    let downloader = FakeAuthorImageDownloader::new();
    let mut window = RepositoryWindow::open_with_downloader(repo, Arc::new(downloader.clone())).expect("the repository window opens");

    // Act
    let mut picture_drawn = false;
    for _ in 0..500 {
        window.git.window.run_until_parked();
        picture_drawn = window.is_drawn("git-author-picture-image");
        if picture_drawn {
            break;
        }
        thread::park_timeout(Duration::from_millis(2));
    }

    // Assert
    let requests = downloader.requests();
    assert!(picture_drawn, "the downloaded picture is drawn in the author column");
    assert!(!window.is_drawn("git-author-initials"), "the initials are gone once the picture is there");
    assert_eq!(requests.len(), 1, "the three commits of the same author ask for one picture: {requests:?}");
    assert!(requests[0].starts_with("https://www.gravatar.com/avatar/") && requests[0].ends_with("?s=64&d=404"), "url: {}", requests[0]);
}

/// Covers GITHISTORY-035: with downloading author images switched off, no picture is asked for and the initials stay.
#[test]
fn render_when_downloading_author_images_is_off_should_keep_the_initials_and_ask_for_nothing() {
    // Arrange
    let repo = example_repository();
    let downloader = FakeAuthorImageDownloader::new();
    let mut window = RepositoryWindow::registered_with_downloader(repo, Some(Arc::new(downloader.clone()))).expect("the repository window registers");
    let is_on_by_default = window.git.shell.context.read(|app| SettingsRegistry::get(app, &DOWNLOAD_AUTHOR_IMAGES));
    window.git.shell.context.update(|app| SettingsRegistry::set(app, &DOWNLOAD_AUTHOR_IMAGES, false));

    // Act
    window.show_repository().expect("the repository window opens");
    window.git.window.run_until_parked();

    // Assert
    assert!(is_on_by_default, "downloading author images is on by default");
    assert!(downloader.requests().is_empty(), "nothing is asked for: {:?}", downloader.requests());
    assert!(window.is_drawn("git-author-initials"), "the initials are drawn");
    assert!(!window.is_drawn("git-author-picture-image"), "no picture is drawn");
}

/// Covers GITHISTORY-035: when downloading a picture fails, the author keeps the initials.
#[test]
fn render_when_author_picture_cannot_be_downloaded_should_keep_the_initials() {
    // Arrange
    let repo = example_repository();
    let downloader = FakeAuthorImageDownloader::new();
    downloader.fail_every_download();
    let mut window = RepositoryWindow::open_with_downloader(repo, Arc::new(downloader.clone())).expect("the repository window opens");

    // Act
    for _ in 0..500 {
        window.git.window.run_until_parked();
        if !downloader.requests().is_empty() {
            break;
        }
        thread::park_timeout(Duration::from_millis(2));
    }
    window.git.window.run_until_parked();
    window.git.window.run_until_parked();

    // Assert
    assert!(!downloader.requests().is_empty(), "the picture was asked for");
    assert!(window.is_drawn("git-author-initials"), "the initials stay when no picture arrived");
    assert!(!window.is_drawn("git-author-picture-image"), "no picture is drawn");
}

/// Covers GITHISTORY-035: switching downloading author images on while the window is open asks for the pictures and shows them.
#[test]
fn render_when_downloading_author_images_is_switched_on_should_download_and_show_the_picture() {
    // Arrange
    let repo = example_repository();
    let downloader = FakeAuthorImageDownloader::new();
    let mut window = RepositoryWindow::registered_with_downloader(repo, Some(Arc::new(downloader.clone()))).expect("the repository window registers");
    window.git.shell.context.update(|app| SettingsRegistry::set(app, &DOWNLOAD_AUTHOR_IMAGES, false));
    window.show_repository().expect("the repository window opens");
    window.git.window.run_until_parked();
    let initials_while_off = window.is_drawn("git-author-initials");
    let requests_while_off = downloader.requests().len();

    // Act
    window.git.shell.context.update(|app| SettingsRegistry::set(app, &DOWNLOAD_AUTHOR_IMAGES, true));
    let mut picture_drawn = false;
    for _ in 0..500 {
        window.git.window.run_until_parked();
        picture_drawn = window.is_drawn("git-author-picture-image");
        if picture_drawn {
            break;
        }
        thread::park_timeout(Duration::from_millis(2));
    }

    // Assert
    assert!(initials_while_off && requests_while_off == 0, "while off, the initials show and nothing is asked for");
    assert!(picture_drawn, "the picture is drawn once downloading is switched on");
    assert!(!window.is_drawn("git-author-initials"), "the initials give way to the picture");
}

/// Covers GITHISTORY-035: a GitHub noreply address asks for the author's GitHub picture.
#[test]
fn render_when_author_has_a_github_noreply_address_should_ask_for_the_github_picture() {
    // Arrange
    let repo = TestRepository::new().expect("a temporary repository is made");
    repo.git(["config", "user.email", "42+Octo@users.noreply.github.com"]).expect("the author address is set");
    repo.commit_file("a.txt", "one\n").expect("the commit is made");
    let downloader = FakeAuthorImageDownloader::new();
    let window = RepositoryWindow::open_with_downloader(repo, Arc::new(downloader.clone())).expect("the repository window opens");

    // Act
    for _ in 0..500 {
        window.git.window.run_until_parked();
        if !downloader.requests().is_empty() {
            break;
        }
        thread::park_timeout(Duration::from_millis(2));
    }

    // Assert
    assert_eq!(downloader.requests(), ["https://avatars.githubusercontent.com/u/42?s=64"]);
}

/// Makes a repository with one commit by `ada@example.org` and a GitHub remote `origin`.
fn github_repository_with_one_commit() -> (TestRepository, String) {
    let repo = TestRepository::new().expect("a temporary repository is made");
    repo.git(["branch", "-m", "main"]).expect("the initial branch is main");
    repo.git(["config", "user.name", "Ada Example"]).expect("the author name is set");
    repo.git(["config", "user.email", "ada@example.org"]).expect("the author address is set");
    repo.commit_file("a.txt", "one\n").expect("the commit is made");
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    repo.git(["remote", "add", "origin", "https://github.com/ExampleOwner/ExampleRepo.git"]).expect("the GitHub remote is added");
    (repo, head)
}

/// Waits until `downloader` finished `downloads` and the window has taken their answers in, and returns whether a picture is drawn.
fn wait_for_picture_and_downloads(window: &mut RepositoryWindow, downloader: &FakeAuthorImageDownloader, downloads: usize) -> bool {
    let mut finished = false;
    let mut picture_drawn = false;
    for _ in 0..2_000 {
        window.git.window.run_until_parked();
        finished = downloader.finished_downloads() >= downloads;
        picture_drawn = window.is_drawn("git-author-picture-image");
        if finished && picture_drawn {
            break;
        }
        thread::park_timeout(Duration::from_millis(2));
    }
    window.git.window.run_until_parked();
    window.git.window.run_until_parked();
    finished && picture_drawn
}

/// Covers GITHISTORY-035: for an address that is not a GitHub noreply address, GitHub's public commit API finds the author's GitHub picture by repository and
/// commit id, without sending the e-mail address to GitHub.
#[test]
fn render_when_a_github_remote_can_find_the_author_should_show_the_github_picture() {
    // Arrange
    let (repo, head) = github_repository_with_one_commit();
    let downloader = FakeAuthorImageDownloader::new();
    let api_url = format!("https://api.github.com/repos/ExampleOwner/ExampleRepo/commits/{head}");
    downloader.answer(
        &api_url,
        r#"{"commit":{"author":{"email":"ada@example.org"},"committer":{"email":"ada@example.org"}},"author":{"avatar_url":"https://avatars.githubusercontent.com/u/42?v=4"},"committer":{"avatar_url":"https://avatars.githubusercontent.com/u/42?v=4"}}"#,
    );
    let mut window = RepositoryWindow::open_with_downloader(repo, Arc::new(downloader.clone())).expect("the repository window opens");

    // Act
    let shown = wait_for_picture_and_downloads(&mut window, &downloader, 2);

    // Assert
    let requests = downloader.requests();
    assert!(shown, "the GitHub picture is drawn in the history: {requests:?}");
    assert_eq!(requests, [api_url, "https://avatars.githubusercontent.com/u/42?v=4&s=64".to_owned()], "requests: {requests:?}");
    assert!(!requests[0].contains('@'), "the e-mail address is not part of the request to GitHub: {}", requests[0]);
}

/// Covers GITHISTORY-035: commits are asked about from the oldest in the history read to the newest and the middle, and the picture of the first one that
/// GitHub knows is shown.
#[test]
fn render_when_older_commits_are_not_on_github_should_try_the_next_and_show_the_github_picture() {
    // Arrange
    let repo = TestRepository::new().expect("a temporary repository is made");
    repo.git(["branch", "-m", "main"]).expect("the initial branch is main");
    repo.git(["config", "user.name", "Ada Example"]).expect("the author name is set");
    repo.git(["config", "user.email", "ada@example.org"]).expect("the author address is set");
    for name in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        repo.commit_file(name, "text\n").expect("the commit is made");
    }
    let commits: Vec<String> = repo.git(["rev-list", "HEAD"]).expect("the commits").lines().map(str::to_owned).collect();
    repo.git(["remote", "add", "origin", "https://github.com/ExampleOwner/ExampleRepo.git"]).expect("the GitHub remote is added");
    let downloader = FakeAuthorImageDownloader::new();
    let newest = commits.first().cloned().unwrap_or_default();
    let oldest = commits.last().cloned().unwrap_or_default();
    let middle = commits.get(commits.len() / 2).cloned().unwrap_or_default();
    let middle_api = format!("https://api.github.com/repos/ExampleOwner/ExampleRepo/commits/{middle}");
    downloader
        .answer(&middle_api, r#"{"commit":{"author":{"email":"ada@example.org"}},"author":{"avatar_url":"https://avatars.githubusercontent.com/u/7?v=4"}}"#);
    let mut window = RepositoryWindow::open_with_downloader(repo, Arc::new(downloader.clone())).expect("the repository window opens");

    // Act
    let shown = wait_for_picture_and_downloads(&mut window, &downloader, 2);

    // Assert
    let requests = downloader.requests();
    assert!(shown, "the GitHub picture is drawn: {requests:?}");
    let api_requests: Vec<String> = requests.iter().filter(|url| url.starts_with("https://api.github.com/")).cloned().collect();
    let expected_apis = [
        format!("https://api.github.com/repos/ExampleOwner/ExampleRepo/commits/{oldest}"),
        format!("https://api.github.com/repos/ExampleOwner/ExampleRepo/commits/{newest}"),
        middle_api,
    ];
    assert_eq!(api_requests, expected_apis, "commits are asked about oldest, newest and middle: {requests:?}");
    assert!(
        requests.iter().any(|url| url == "https://avatars.githubusercontent.com/u/7?v=4&s=64"),
        "the avatar of the middle commit is downloaded: {requests:?}"
    );
}

/// Covers GITHISTORY-035: when GitHub gives no picture for the commit, Gravatar is asked for the author's picture as before.
#[test]
fn render_when_github_has_no_picture_for_the_commit_should_fall_back_to_gravatar() {
    // Arrange
    let (repo, _head) = github_repository_with_one_commit();
    let downloader = FakeAuthorImageDownloader::new();
    let mut window = RepositoryWindow::open_with_downloader(repo, Arc::new(downloader.clone())).expect("the repository window opens");

    // Act
    let shown = wait_for_picture_and_downloads(&mut window, &downloader, 2);

    // Assert
    let requests = downloader.requests();
    assert!(shown, "the Gravatar picture is drawn: {requests:?}");
    assert_eq!(requests.len(), 2, "the GitHub commit is asked for, then Gravatar: {requests:?}");
    assert!(requests[0].starts_with("https://api.github.com/repos/ExampleOwner/ExampleRepo/commits/"), "GitHub is asked first: {requests:?}");
    assert!(requests[1].starts_with("https://www.gravatar.com/avatar/") && requests[1].ends_with("?s=64&d=404"), "Gravatar is the fallback: {requests:?}");
}

/// Covers GITHISTORY-031: the chevron of a band is there to click, and clicking it opens or closes the band.
#[test]
fn click_when_on_a_history_band_chevron_should_toggle_the_band() {
    // Arrange
    let repo = divergent_repository();
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    let before = window.wait_history(|state| state.get("bands").and_then(|bands| bands.get("isIncomingCollapsed")) == Some(&json!(false)));

    // Act
    let clicked = window.click("git-history-band-incoming-chevron");
    let after = window.state();

    // Assert
    assert!(clicked, "the chevron is drawn");
    assert_eq!(before.get("bands").and_then(|bands| bands.get("isIncomingCollapsed")), Some(&json!(false)));
    assert_eq!(after.get("bands").and_then(|bands| bands.get("isIncomingCollapsed")), Some(&json!(true)), "the click closes the band");
}

/// Returns how many underlines are painted inside `bounds`.
fn underlines_in(window: &mut RepositoryWindow, bounds: Bounds<Pixels>) -> usize {
    window.git.window.update(|drawn, _| {
        let scale = drawn.scale_factor();
        drawn
            .painted_underlines()
            .iter()
            .filter(|line| {
                let line = line.bounds.map(|length| px(length.as_f32() / scale));
                line.left() >= bounds.left() - px(2.0)
                    && line.right() <= bounds.right() + px(2.0)
                    && line.top() >= bounds.top() - px(1.0)
                    && line.bottom() <= bounds.bottom() + px(3.0)
            })
            .count()
    })
}

/// Covers GITHISTORY-050: the Revert, Reset and Edit links of the commit details underline under the pointer.
#[test]
fn hover_when_on_revert_reset_or_edit_link_should_underline_it() {
    // Arrange
    let repo = example_repository();
    let head = repo.git(["rev-parse", "HEAD"]).expect("the head");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.run("git.show-commit-details", &[("commit", &head)]));
    window.wait_state("git.commit-files", |read| read.get("fileCount") == Some(&json!(1)));
    window.git.window.run_until_parked();
    let revert = window.bounds("git-details-revert");
    let reset = window.bounds("git-details-reset");
    let edit = window.bounds("git-details-edit-message");
    let away = point(px(2.0), px(2.0));
    window.git.window.simulate_mouse_move(away, None, Modifiers::none());
    window.git.window.run_until_parked();
    let before = [underlines_in(&mut window, revert), underlines_in(&mut window, reset), underlines_in(&mut window, edit)];

    // Act
    window.git.window.simulate_mouse_move(revert.center(), None, Modifiers::none());
    window.git.window.run_until_parked();
    let over_revert = underlines_in(&mut window, revert);
    window.git.window.simulate_mouse_move(reset.center(), None, Modifiers::none());
    window.git.window.run_until_parked();
    let over_reset = underlines_in(&mut window, reset);
    window.git.window.simulate_mouse_move(edit.center(), None, Modifiers::none());
    window.git.window.run_until_parked();
    let over_edit = underlines_in(&mut window, edit);

    // Assert
    assert_eq!(before, [0, 0, 0], "no link is underlined while the pointer is away");
    assert!(over_revert > 0, "Revert is underlined under the pointer");
    assert!(over_reset > 0, "Reset is underlined under the pointer");
    assert!(over_edit > 0, "Edit is underlined under the pointer");
}

/// Covers GITHISTORY-021 and GITHISTORY-031: the branch name and band links of the history underline under the pointer.
#[test]
fn hover_when_on_a_history_name_or_band_link_should_underline_it() {
    // Arrange
    let repo = example_repository();
    add_origin(&repo);
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    window.wait_history(|state| state.get("isLoading") == Some(&json!(false)));
    let name = window.bounds("git-history-name-0");
    let push = window.git.bounds("git-history-band-link-git.push").expect("the Push link of the Local History band is drawn");
    let away = point(px(2.0), px(2.0));
    window.git.window.simulate_mouse_move(away, None, Modifiers::none());
    window.git.window.run_until_parked();
    let before = [underlines_in(&mut window, name), underlines_in(&mut window, push)];

    // Act
    window.git.window.simulate_mouse_move(name.center(), None, Modifiers::none());
    window.git.window.run_until_parked();
    let over_name = underlines_in(&mut window, name);
    window.git.window.simulate_mouse_move(push.center(), None, Modifiers::none());
    window.git.window.run_until_parked();
    let over_push = underlines_in(&mut window, push);

    // Assert
    assert_eq!(before, [0, 0], "no link is underlined while the pointer is away");
    assert!(over_name > 0, "the branch name link is underlined under the pointer");
    assert!(over_push > 0, "the Push band link is underlined under the pointer");
}

/// Covers GITHISTORY-050: a long commit message stays inside its box in a small window, scrolls inside it with a scroll bar, and a short message needs no
/// scroll bar.
#[test]
fn render_when_a_commit_message_is_long_and_the_window_small_should_scroll_it_inside_its_box() {
    // Arrange
    let repo = TestRepository::new().expect("a temporary repository is made");
    repo.git(["branch", "-m", "main"]).expect("the initial branch is main");
    repo.commit_file("a.txt", "one\n").expect("a short commit");
    let long_message = (1..=24).map(|line| format!("Line {line} of a commit message that is much longer than its box.")).collect::<Vec<_>>().join("\n");
    repo.write("b.txt", "two\n").expect("the second file");
    repo.git(["add", "--all"]).expect("the files are staged");
    repo.git(["commit", "--quiet", "--message", &long_message]).expect("the long commit");
    let long = repo.git(["rev-parse", "HEAD"]).expect("the long commit's id");
    let short = repo.git(["rev-parse", "HEAD~1"]).expect("the short commit's id");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    window.git.window.simulate_resize(size(px(1_000.0), px(700.0)));
    window.git.window.run_until_parked();

    // Act
    drop(window.run("git.show-commit-details", &[("commit", &long)]));
    window.wait_state("git.commit-files", |read| read.get("commit") == Some(&json!(long)));
    window.git.window.run_until_parked();
    let box_bounds = window.git.bounds("git-details-message");
    let author_bounds = window.git.bounds("git-details-author");
    let scroll_bar_drawn = window.is_drawn("git-details-message-scroll-bar");
    let long_message_shown = window.is_drawn("git-details-message-text");

    drop(window.run("git.show-commit-details", &[("commit", &short)]));
    window.wait_state("git.commit-files", |read| read.get("commit") == Some(&json!(short)));
    window.git.window.run_until_parked();
    let short_scroll_bar_drawn = window.is_drawn("git-details-message-scroll-bar");
    let short_shown = window.is_drawn("git-details-message-text");

    // Assert
    assert!(long_message_shown && short_shown, "the message text is drawn");
    assert!(scroll_bar_drawn, "a long message in a small window has a scroll bar");
    let (Some(box_bounds), Some(author_bounds)) = (box_bounds, author_bounds) else {
        panic!("the message box and the author row are drawn");
    };
    assert!(box_bounds.bottom() <= author_bounds.top() + px(0.5), "the message box ends above the author row: {box_bounds:?} {author_bounds:?}");
    assert!(!short_scroll_bar_drawn, "a short message fits without a scroll bar");
}

/// Covers GITHISTORY-013, GITHISTORY-060 and CTXMENU-010: Shift+F10 and the menu key open the context menu of the selected branch, and that of the selected
/// commit, directly below the row.
#[test]
fn context_menus_when_opened_with_the_keyboard_should_stand_below_the_selected_row() {
    // Arrange
    let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");

    for (row_selector, label) in [("git-branches-row-3", "Checkout"), ("git-history-row-2", "Checkout (--detach)")] {
        for key in ["shift-f10", "menu"] {
            window.click_at(row_selector);
            window.settle();
            let row = window.bounds(row_selector);

            // Act
            window.press(key);

            // Assert
            let labels: Vec<String> = window.context_menu().iter().filter_map(|entry| entry.get("label")?.as_str().map(str::to_owned)).collect();
            assert_eq!(labels.first().map(String::as_str), Some(label), "{key} on {row_selector}");
            let menu = window.bounds("menu-0");
            assert!((menu.top() - row.bottom()).abs() < px(2.0), "{key} on {row_selector}: {menu:?} is not below {row:?}");
            window.press("escape");
            assert_eq!(window.context_menu(), Vec::<Value>::new(), "{key} on {row_selector}: Esc closes the menu");
        }
    }
}

/// Returns the paths of the open documents, with that of the active one first.
fn documents_with_the_active_first(window: &RepositoryWindow) -> Vec<String> {
    let documents = window.git.state("shell.documents");
    let mut listed = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    listed.sort_by_key(|entry| entry.get("isActive") != Some(&json!(true)));
    listed.iter().filter_map(|entry| entry.get("path")?.as_str().map(str::to_owned)).collect()
}

/// Waits until a tab with the details of a commit is open.
fn wait_for_a_details_tab(window: &RepositoryWindow) {
    window.git.shell.wait_until("the details of a commit are open in a tab", |shell| {
        let documents = shell.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or_default();
        documents.to_string().contains("commit-details:")
    });
}

/// Covers GITHISTORY-050: Open in New Tab opens the commit that is named, by its whole id, a short one or a branch, whether or not the history lists it. The
/// selected commit, the details in the window and their files stay as they are.
#[test]
fn open_commit_details_in_new_tab_when_a_commit_is_named_should_open_that_one_and_leave_the_window_as_it_is() {
    for (name, digit_count) in [("HEAD~1", Some(40)), ("HEAD~1", Some(7)), ("feature/cart-total", Some(7)), ("feature/cart-total", None)] {
        // Arrange
        let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");
        let [head, wanted] = ["HEAD", name].map(|known| window.repo.git(["rev-parse", known]).expect("the commit is there").trim().to_owned());
        let named = digit_count.and_then(|count| wanted.get(..count)).unwrap_or(name);
        drop(window.run("git.show-commit-details", &[("commit", &head)]));
        window.wait_state("git.commit-files", |files| files["commit"] == json!(head) && files["isLoading"] == json!(false));
        let told = |shown: &RepositoryWindow| {
            let state = shown.state();
            [state["selectedCommit"].clone(), state["details"]["commit"].clone(), shown.git.state("git.commit-files")]
        };
        let before = told(&window);

        // Act
        let outcome = window.run("git.open-commit-details-in-new-tab", &[("commit", named)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "named: {named}");
        wait_for_a_details_tab(&window);
        assert_eq!(documents_with_the_active_first(&window), [format!("commit-details:{wanted}"), DOCUMENT.to_owned()], "named: {named}");
        window.settle();
        assert_eq!(told(&window), before, "named: {named}");
    }
}

/// Covers GITHISTORY-050: Open in New Tab says in the message bar that there is no such commit, and opens nothing.
#[test]
fn open_commit_details_in_new_tab_when_there_is_no_such_commit_should_say_so() {
    // Arrange
    let mut window = RepositoryWindow::open(example_repository()).expect("the window opens");
    let head = window.repo.git(["rev-parse", "HEAD"]).expect("the head");
    drop(window.run("git.show-commit-details", &[("commit", &head)]));

    // Act
    drop(window.run("git.open-commit-details-in-new-tab", &[("commit", "0123456789")]));

    // Assert
    let state = window.wait_history(|state| state["message"].is_object());
    assert!(state["message"].to_string().contains("no commit"), "{}", state["message"]);
    assert_eq!(documents_with_the_active_first(&window), [DOCUMENT]);
}

/// Covers GITHISTORY-050: a tab of its own needs no history, so Open in New Tab opens a commit that is named by its id while the window is not open, and does
/// not open the window.
#[test]
fn open_commit_details_in_new_tab_when_the_window_is_not_open_should_open_the_named_commit() {
    // Arrange
    let mut window = RepositoryWindow::open_changes_only(example_repository()).expect("the window opens");
    let head = window.repo.git(["rev-parse", "HEAD"]).expect("the head").trim().to_owned();

    // Act
    let outcome = window.run("git.open-commit-details-in-new-tab", &[("commit", &head)]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    wait_for_a_details_tab(&window);
    assert_eq!(documents_with_the_active_first(&window), [format!("commit-details:{head}")]);
}
