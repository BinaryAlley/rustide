//! [`ChangesWindow`]: the main window with the Git Changes window in it, for the tests of specs/git/git-changes.md.
//!
//! What the specs leave open and the tests need is assumed here, and nowhere else:
//!
//! - `rustide_git::register_git_changes_window` registers the tool window `git-changes` with its commands and its state, for a [`rustide_git::GitService`].
//! - The state `git.changes` (GITCHANGES-091) has the fields that the functions of [`ChangesWindow`] read: `rows`, `sections`, `message`, `commitButton`,
//!   `amend`, `branchBox`, `toolbar`, `commitsLine`, `text`, `link`, `contextMenu`, `isContextMenuOpen`, `filter` and `view`. A section is named as
//!   `git.changed-files` names it, and the two that hold no files are `related-items` and `stashes`. Toolbars and menus are written as those of other windows.
//! - The parts of the window have the debug selectors below. The row N of a section's tree, counted from 0, has `git-SECTION-row-N`, and its parts follow with
//!   `-chevron`, `-text`, `-letter` and, while they are drawn, `-stage`, `-unstage` and `-undo-changes` for its buttons.

use std::path::MAIN_SEPARATOR_STR;

use gpui::{Bounds, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, TouchPhase, point, px, size};
use rustide_commands::CommandOutcome;
use rustide_git::{
    ChangeKind, ChangeSection, ChangedFile, ConflictKind, OperationOutcome, RepositoryReading, RepositorySnapshot,
    fixtures::{RepositorySnapshotFixture, RepositorySnapshotOverrides},
    register_git_changes_window,
};
use rustide_testkit::Override;
use rustide_user_interface::{StatePart, StateRegistry, ToolWindowId};
use serde_json::{Value, json};

use crate::{
    git_shell::{GitShell, changed, work_folder, work_path},
    git_window::GitWindow,
};

/// The tool window.
pub(crate) const WINDOW: ToolWindowId = ToolWindowId::new("git-changes");

/// The command that shows it.
pub(crate) const SHOW: &str = "view.git-changes";

/// All that the window holds below its title bar.
pub(crate) const CONTENT: &str = "git-changes";

/// The message bar.
pub(crate) const MESSAGE_BAR: &str = "git-message-bar";

/// The box with the name of the branch.
pub(crate) const BRANCH_BOX: &str = "git-branch-box";

/// The line with the outgoing and incoming commits.
pub(crate) const COMMITS_LINE: &str = "git-commits-line";

/// The box that the message is typed in, without the strip below the text.
pub(crate) const MESSAGE_BOX: &str = "git-message-box";

/// The gray text in the message box while that is empty.
pub(crate) const MESSAGE_PLACEHOLDER: &str = "git-message-placeholder";

/// The scroll bar of the message box, which its text field draws.
pub(crate) const MESSAGE_SCROLL_BAR: &str = "text-field-scroll-bar";

/// The part of the Commit button that commits.
pub(crate) const COMMIT_BUTTON: &str = "git-commit-button";

/// The part of the Commit button that opens its menu.
pub(crate) const COMMIT_MENU_BUTTON: &str = "git-commit-menu-button";

/// The thin line that shows that something takes long.
pub(crate) const PROGRESS_LINE: &str = "git-changes-progress";

/// The scroll bar of the whole window.
pub(crate) const WINDOW_SCROLL_BAR: &str = "git-changes-scroll-bar";

/// The text that a window without a repository shows.
pub(crate) const TEXT: &str = "git-changes-text";

/// The link below [`TEXT`].
pub(crate) const LINK: &str = "git-changes-link";

/// The outcome of an operation that makes no commit.
pub(crate) const DONE: OperationOutcome = OperationOutcome::Succeeded { commit: None };

/// The size of the main window, of which the tool window has the width's quarter.
const MAIN_WINDOW_SIZE: (f32, f32) = (1_800.0, 1_000.0);

/// Returns `text` for a place that wants one that is never dropped, such as a debug selector.
pub(crate) fn forever(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Returns the debug selector of the row `index` in the tree of `section`.
pub(crate) fn row_selector(section: &str, index: usize) -> &'static str {
    forever(format!("git-{section}-row-{index}"))
}

/// Returns the debug selector of `part` of the row `index` in the tree of `section`.
pub(crate) fn row_part(section: &str, index: usize, part: &str) -> &'static str {
    forever(format!("git-{section}-row-{index}-{part}"))
}

/// Returns the debug selector of the header of `section`.
pub(crate) fn header(section: &str) -> &'static str {
    forever(format!("git-section-{section}"))
}

/// Returns the debug selector of the box with the tree of `section`.
pub(crate) fn tree(section: &str) -> &'static str {
    forever(format!("git-tree-{section}"))
}

/// Returns `names`, which are divided by slashes, as the window shows folders that are joined into one row (GITCHANGES-046).
pub(crate) fn joined(names: &str) -> String {
    names.replace('/', MAIN_SEPARATOR_STR)
}

/// Returns a changed file that is not staged.
pub(crate) fn modified(path: &str) -> ChangedFile {
    changed(path, ChangeSection::Changes, ChangeKind::Modified)
}

/// Returns a staged file.
pub(crate) fn staged(path: &str) -> ChangedFile {
    changed(path, ChangeSection::Staged, ChangeKind::Modified)
}

/// Returns a file in conflict.
pub(crate) fn in_conflict(path: &str) -> ChangedFile {
    changed(path, ChangeSection::Unmerged, ChangeKind::InConflict(ConflictKind::BothModified))
}

/// Returns files with each kind of change, in folders and not, that are not staged. [`sample_rows`] are their rows.
pub(crate) fn sample_files() -> Vec<ChangedFile> {
    vec![
        modified("Readme.md"),
        modified("app.txt"),
        changed("samples/images/logo.png", ChangeSection::Changes, ChangeKind::Added),
        changed("src/Basket.cs", ChangeSection::Changes, ChangeKind::Deleted),
        modified("src/Cart.cs"),
    ]
}

/// Returns the rows of [`sample_files`]: after two spaces for each level the name, then the letter.
pub(crate) fn sample_rows() -> Vec<String> {
    vec![
        work_folder().display().to_string(),
        format!("  {}", joined("samples/images")),
        "    logo.png A".to_owned(),
        "  src".to_owned(),
        "    Basket.cs D".to_owned(),
        "    Cart.cs M".to_owned(),
        "  app.txt M".to_owned(),
        "  Readme.md M".to_owned(),
    ]
}

/// Returns the repository `Shop` on the branch `main`, which follows one on the server, with the changed files `files`.
pub(crate) fn snapshot_with(files: Vec<ChangedFile>) -> RepositorySnapshot {
    snapshot_of(RepositorySnapshotOverrides { files: Override::Fixed(sorted(files)), ..RepositorySnapshotOverrides::default() })
}

/// Returns the repository `Shop` with the values pinned in `overrides`, on the branch `main` unless they say otherwise.
pub(crate) fn snapshot_of(overrides: RepositorySnapshotOverrides) -> RepositorySnapshot {
    let branch = if matches!(overrides.branch, Override::Random) { Override::Fixed(Some("main".to_owned())) } else { overrides.branch };
    let top_folder = if matches!(overrides.top_folder, Override::Random) { Override::Fixed(work_folder()) } else { overrides.top_folder };
    RepositorySnapshotFixture::default().create_with(RepositorySnapshotOverrides { top_folder, branch, ..overrides })
}

/// Returns `files` in the order in which a snapshot holds them: by the bytes of their paths and then by section.
fn sorted(mut files: Vec<ChangedFile>) -> Vec<ChangedFile> {
    files.sort_by(|one, other| one.path.cmp(&other.path).then(one.section.cmp(&other.section)));
    files
}

/// Returns the field `path` of each of `entries`, sorted.
fn sorted_paths<'state>(entries: impl Iterator<Item = &'state Value>) -> Vec<String> {
    let mut paths: Vec<String> = entries.filter_map(|entry| entry.get("path")?.as_str().map(str::to_owned)).collect();
    paths.sort();
    paths
}

/// Returns the rows of a menu or toolbar as `state` has them: the label, or the tooltip of a button, with a mark for what is not implemented or disabled, and
/// `-` for a separator.
pub(crate) fn entries(state: Option<&Value>) -> Vec<String> {
    let is_not = |row: &Value, field: &str| row.get(field) == Some(&json!(false));
    let rows = state.and_then(Value::as_array).cloned().unwrap_or_default();
    rows.iter()
        .map(|row| {
            let name = ["label", "tooltip"].iter().find_map(|field| row.get(*field)?.as_str()).unwrap_or("-");
            let mark = if is_not(row, "isImplemented") {
                " (not implemented)"
            } else if is_not(row, "isEnabled") {
                " (disabled)"
            } else {
                ""
            };
            format!("{name}{mark}")
        })
        .collect()
}

/// The main window with the Git Changes window open in it.
pub(crate) struct ChangesWindow {
    /// The main window.
    pub(crate) git: GitWindow,
}

impl ChangesWindow {
    /// Opens the window around `shell`, which can also open files.
    ///
    /// # Errors
    ///
    /// Returns why something could not be registered.
    pub(crate) fn new(shell: GitShell) -> Result<Self, String> {
        shell.add_editor();
        let git =
            GitWindow::with_tool_windows(shell, |app, service, docking| register_git_changes_window(app, service, docking).map_err(|error| error.to_string()))?;
        let mut opened = Self { git };
        opened.resize(MAIN_WINDOW_SIZE.0, MAIN_WINDOW_SIZE.1);
        Ok(opened)
    }

    /// Opens the window with the solution `Shop` open, whose repository was read once and is in the state `snapshot`.
    ///
    /// # Errors
    ///
    /// Returns why that could not be set up.
    pub(crate) fn with_snapshot(snapshot: &RepositorySnapshot) -> Result<Self, String> {
        Self::new(GitShell::with_snapshot(snapshot)?)
    }

    /// Opens the window with the changed files `files` in the repository.
    ///
    /// # Errors
    ///
    /// Returns why that could not be set up.
    pub(crate) fn with_files(files: Vec<ChangedFile>) -> Result<Self, String> {
        Self::with_snapshot(&snapshot_with(files))
    }

    /// Makes the main window `width` by `height` pixels large.
    pub(crate) fn resize(&mut self, width: f32, height: f32) {
        self.git.window.simulate_resize(size(px(width), px(height)));
        self.git.window.run_until_parked();
    }

    /// Reads the repository again, now with the changed files `files`.
    ///
    /// # Errors
    ///
    /// Returns that it was not read.
    pub(crate) fn read_again(&mut self, files: Vec<ChangedFile>) -> Result<(), String> {
        self.git.shell.refresh();
        self.git.shell.answer_next(RepositoryReading::Ready(Box::new(snapshot_with(files))))
    }

    /// Returns the part of the state `git.changes` that begins at the row `start` and has up to `count` rows.
    pub(crate) fn part(&self, start: usize, count: usize) -> Value {
        let part = StatePart::new(Some(start), Some(count));
        self.git.shell.context.read(|app| StateRegistry::read_part(app, "git.changes", part)).unwrap_or_default()
    }

    /// Returns the field of the state `git.changes` at `pointer`.
    pub(crate) fn field(&self, pointer: &str) -> Option<Value> {
        self.part(0, 0).pointer(pointer).cloned()
    }

    /// Returns the text of the state `git.changes` at `pointer`, or an empty one.
    pub(crate) fn text(&self, pointer: &str) -> String {
        self.field(pointer).and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default()
    }

    /// Returns the field `name` of the section `section`.
    pub(crate) fn section(&self, section: &str, name: &str) -> Option<Value> {
        let sections = self.field("/sections")?;
        sections.as_array()?.iter().find(|entry| entry.get("section") == Some(&json!(section)))?.get(name).cloned()
    }

    /// Returns the sections, top to bottom, each with the number of its files in brackets when it has one.
    pub(crate) fn sections(&self) -> Vec<String> {
        let sections = self.field("/sections").unwrap_or_default();
        let described = sections.as_array().into_iter().flatten().map(|entry| {
            let name = entry.get("section").and_then(Value::as_str).unwrap_or_default();
            entry.get("count").and_then(Value::as_u64).map_or_else(|| name.to_owned(), |count| format!("{name} ({count})"))
        });
        described.collect()
    }

    /// Returns the rows of `section` among the first 1,000 rows.
    fn rows_of(&self, section: &str) -> Vec<Value> {
        let rows = self.part(0, StatePart::MAXIMUM_COUNT).get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        rows.into_iter().filter(|row| row.get("section") == Some(&json!(section))).collect()
    }

    /// Returns the rows of `section`: after two spaces for each level the name, then the letter if it has one.
    pub(crate) fn outline(&self, section: &str) -> Vec<String> {
        let lines = self.rows_of(section).into_iter().map(|row| {
            let depth = row.get("depth").and_then(Value::as_u64).and_then(|depth| usize::try_from(depth).ok()).unwrap_or_default();
            let text = |field| row.get(field).and_then(Value::as_str).unwrap_or_default();
            format!("{}{} {}", "  ".repeat(depth), text("name"), text("letter")).trim_end().to_owned()
        });
        lines.collect()
    }

    /// Returns the place of the row with the name `name` in `section`.
    pub(crate) fn index_of(&self, section: &str, name: &str) -> Option<usize> {
        self.rows_of(section).iter().position(|row| row.get("name") == Some(&json!(name)))
    }

    /// Returns the field `field` of the row with the name `name` in `section`.
    pub(crate) fn row(&self, section: &str, name: &str, field: &str) -> Option<Value> {
        self.rows_of(section).iter().find(|row| row.get("name") == Some(&json!(name)))?.get(field).cloned()
    }

    /// Returns the paths of the rows of `section` that are a `kind`, sorted.
    pub(crate) fn paths(&self, section: &str, kind: &str) -> Vec<String> {
        sorted_paths(self.rows_of(section).iter().filter(|row| row.get("kind") == Some(&json!(kind))))
    }

    /// Returns the paths that the state `git.changed-files` has for the files of `section`, sorted.
    pub(crate) fn changed_files(&self, section: &str) -> Vec<String> {
        let state = self.git.state("git.changed-files");
        let files = state.get("files").and_then(Value::as_array);
        sorted_paths(files.into_iter().flatten().filter(|file| file.get("section") == Some(&json!(section))))
    }

    /// Returns the names of the selected rows of `section`.
    pub(crate) fn selected(&self, section: &str) -> Vec<String> {
        let rows = self.rows_of(section);
        let selected = rows.iter().filter(|row| row.get("isSelected") == Some(&json!(true)));
        selected.filter_map(|row| row.get("name")?.as_str().map(str::to_owned)).collect()
    }

    /// Returns the text of the message box.
    pub(crate) fn message(&self) -> String {
        self.text("/message")
    }

    /// Returns the text of the message bar, or an empty one.
    pub(crate) fn bar_text(&self) -> String {
        self.git.shell.repository().pointer("/message/text").and_then(Value::as_str).unwrap_or_default().to_owned()
    }

    /// Runs the command `id` with `arguments`.
    pub(crate) fn run(&mut self, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
        self.git.shell.run(id, arguments)
    }

    /// Runs the command `id` on the file or folder `name` of `section`, where the top folder has an empty name.
    pub(crate) fn run_on(&mut self, id: &'static str, section: &str, name: &str) -> CommandOutcome {
        let path = if name.is_empty() { work_folder() } else { work_path(name) };
        self.run(id, &[("section", section), ("path", &path.to_string_lossy())])
    }

    /// Shows the window, which puts the focus into the message box.
    pub(crate) fn show(&mut self) {
        self.run(SHOW, &[]);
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
    pub(crate) fn click(&mut self, selector: &'static str) {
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

    /// Clicks the row `index` in the tree of `section`.
    pub(crate) fn click_row(&mut self, section: &str, index: usize) {
        self.click(row_selector(section, index));
    }

    /// Turns the wheel over the middle of the element with the debug selector `selector`, so that what is there moves up by `distance` pixels.
    pub(crate) fn scroll(&mut self, selector: &'static str, distance: f32) {
        let position = self.bounds(selector).center();
        let delta = ScrollDelta::Pixels(point(px(0.0), px(-distance)));
        self.git.window.simulate_event(ScrollEvent { position, delta, modifiers: Modifiers::none(), touch_phase: TouchPhase::Moved, ..ScrollEvent::default() });
        self.git.window.run_until_parked();
    }

    /// Chooses the row with the label `label` in the context menu that is open, and returns whether it has one.
    pub(crate) fn choose_in_context_menu(&mut self, label: &str) -> bool {
        let rows = self.field("/contextMenu").and_then(|rows| rows.as_array().cloned()).unwrap_or_default();
        let Some(index) = rows.iter().position(|row| row.get("label") == Some(&json!(label))) else { return false };
        self.click(forever(format!("menu-0-row-{index}")));
        true
    }
}
