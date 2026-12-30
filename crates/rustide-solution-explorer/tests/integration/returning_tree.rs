//! Integration tests for the tree that comes back with a solution (specs/shell/solution-folder-state.md, SOLSTATE-040, SOLSTATE-041).

use gpui::{ScrollDelta, ScrollEvent, VisualTestContext, point, px};
use rustide_commands::{AgentConnectionId, CommandOrigin};
use rustide_user_interface::{CommandDispatcher, RememberedWindows, SolutionService, SolutionState, exit_rustide};
use rustide_workspace::fixtures::SampleSolutionLoad;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::search_shell::{SearchShell, bounds_of, row_selector};

/// The command that expands a node.
const EXPAND_NODE: &str = "solution-explorer.expand-node";

/// The command that selects a node.
const SELECT_NODE: &str = "solution-explorer.select-node";

/// The setting that lets the tree come back.
const RESTORES_TREE: &str = "solution-explorer.restore-expanded-nodes";

/// The folders of a solution and of the key that marks what is remembered about it.
struct Folders {
    /// The folder of the solution.
    solution: TempDir,
    /// The folder of the key.
    key: TempDir,
}

impl Folders {
    /// Creates both.
    #[expect(clippy::expect_used, reason = "folders that cannot be created must fail the test that needs them")]
    fn new() -> Self {
        let create = || tempfile::tempdir().expect("a temporary folder can be created");
        Self { solution: create(), key: create() }
    }

    /// Starts a Rustide that remembers what its windows show, and opens the solution in it, of which nothing arrives until the test sends it.
    #[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that works in it")]
    fn open(&self) -> SearchShell {
        let mut shell = SearchShell::new().expect("the shell can be set up");
        shell.context.update(|app| {
            SolutionState::start(app, Some(self.key.path().to_path_buf()));
            RememberedWindows::start(app);
        });
        shell.load = SampleSolutionLoad::in_folder(self.solution.path());
        shell.open_solution();
        shell
    }

    /// Does what [`Self::open`] does, and lets everything load.
    fn open_loaded(&self) -> SearchShell {
        let shell = self.open();
        shell.load.finish_everything();
        shell.context.run_until_parked();
        shell
    }
}

/// Closes the solution of `shell` and lets everything be written.
fn close(shell: &SearchShell) {
    shell.context.update(|app| shell.solution.update(app, SolutionService::close));
    shell.context.run_until_parked();
}

/// Has the class library of `shell` hold many files in a folder.
fn fill_library(shell: &SearchShell) {
    let names: Vec<String> = (0..300).map(|index| format!("Invoices/Invoice{index:03}.cs")).collect();
    shell.load.evaluate_project_with("Sample.Library", &names.iter().map(String::as_str).collect::<Vec<_>>());
    shell.context.run_until_parked();
}

/// Reports everything but the class library, which gets the files of [`fill_library`], and that all of it was reported.
fn finish_with_filled_library(shell: &SearchShell) {
    shell.load.read_solution();
    for project in ["Sample.App", "Sample.Library.Tests"] {
        shell.load.evaluate_project(project);
    }
    fill_library(shell);
    shell.load.finish();
    shell.context.run_until_parked();
}

/// Returns the index of the first row in view.
fn top_row(shell: &SearchShell) -> usize {
    shell.state().get("topRow").and_then(Value::as_u64).and_then(|row| usize::try_from(row).ok()).unwrap_or_default()
}

/// Returns the text of the first row in view.
fn top(shell: &SearchShell) -> String {
    shell.rows().get(top_row(shell)).map_or_default(|text| text.trim().to_owned())
}

/// Turns the wheel over the tree of `shell` in `window`, down by `pixels`.
fn turn_wheel(shell: &SearchShell, window: &mut VisualTestContext, pixels: f32) {
    let position = bounds_of(window, row_selector(top_row(shell) + 1)).center();
    window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.0), px(-pixels))), ..ScrollEvent::default() });
    window.run_until_parked();
}

/// Covers SOLSTATE-040: what was expanded and selected is so again, after the solution was closed and after Rustide exited, and nothing is opened for it.
#[test]
fn open_when_the_solution_was_closed_should_expand_and_select_the_same_nodes() {
    for exits in [false, true] {
        // Arrange
        let folders = Folders::new();
        let shell = folders.open_loaded();
        for text in ["docs", "Sample.App", "Models"] {
            shell.run_on(EXPAND_NODE, text);
        }
        shell.run_on(SELECT_NODE, "Customer.cs");
        let before = (shell.rows(), shell.selected());
        if exits {
            shell.context.update(exit_rustide);
            shell.context.run_until_parked();
        } else {
            close(&shell);
        }

        // Act
        let restarted = folders.open_loaded();

        // Assert
        assert_eq!(before.1.as_deref(), Some("Customer.cs"));
        assert_eq!((restarted.rows(), restarted.selected()), before, "exited: {exits}");
        assert_eq!(restarted.opened(), Vec::<String>::new(), "exited: {exits}: selecting opens nothing");
    }
}

/// Covers SOLSTATE-040 for several selected nodes.
#[test]
fn open_when_several_nodes_were_selected_should_select_all_of_them() {
    // Arrange
    let folders = Folders::new();
    let shell = folders.open_loaded();
    shell.run_on(EXPAND_NODE, "docs");
    shell.run_on(SELECT_NODE, "readme.md");
    let library = shell.key("Sample.Library");
    shell.run(SELECT_NODE, &[("node", &library), ("selection", "toggle")]);
    close(&shell);

    // Act
    let restarted = folders.open_loaded();

    // Assert
    let is_selected = |text: &str| restarted.row(text).and_then(|row| row.get("isSelected").cloned());
    assert_eq!(["readme.md", "Sample.Library", "Sample.App"].map(is_selected), [true, true, false].map(|is_one| Some(json!(is_one))));
}

/// Covers SOLSTATE-040: what belongs to a project follows when the project is loaded, and a node that is gone does not keep the others from coming back.
#[test]
fn open_when_projects_load_one_after_the_other_should_follow_each() {
    // Arrange
    let folders = Folders::new();
    let shell = folders.open_loaded();
    for text in ["Sample.App", "Models", "Sample.Library", "Helpers", "Services"] {
        shell.run_on(EXPAND_NODE, text);
    }
    shell.run_on(SELECT_NODE, "MyCustomerHelper.cs");
    close(&shell);
    let restarted = folders.open();

    // Act
    restarted.load.read_solution();
    restarted.context.run_until_parked();
    let at_first = (restarted.key("Models"), restarted.selected());
    restarted.load.evaluate_project("Sample.App");
    restarted.context.run_until_parked();
    let after_one = (restarted.expansion("Models"), restarted.selected());
    restarted.load.evaluate_project_with("Sample.Library", &["Helpers/MyCustomerHelper.cs"]);
    restarted.context.run_until_parked();

    // Assert
    assert_eq!(at_first, (String::new(), None), "nothing is read for it");
    assert_eq!(after_one, (Some("expanded".to_owned()), None));
    assert_eq!((restarted.expansion("Helpers"), restarted.selected()), (Some("expanded".to_owned()), Some("MyCustomerHelper.cs".to_owned())));
}

/// Covers SOLSTATE-040 for a solution that is closed while it still loads: what did not come back yet stays remembered.
#[test]
fn close_when_the_projects_are_not_loaded_yet_should_keep_what_is_remembered() {
    // Arrange
    let folders = Folders::new();
    let shell = folders.open_loaded();
    shell.run_on(EXPAND_NODE, "Sample.App");
    shell.run_on(EXPAND_NODE, "Models");
    shell.run_on(SELECT_NODE, "Customer.cs");
    let before = (shell.rows(), shell.selected());
    close(&shell);
    let halfway = folders.open();
    halfway.load.read_solution();
    halfway.context.run_until_parked();

    // Act
    close(&halfway);
    let restarted = folders.open_loaded();

    // Assert
    assert_eq!((restarted.rows(), restarted.selected()), before);
}

/// Covers SOLSTATE-040: the same row is the first in view, once its project is loaded.
#[test]
fn open_when_the_tree_was_scrolled_should_show_the_same_row_at_the_top() {
    // Arrange
    let folders = Folders::new();
    let mut shell = folders.open();
    let mut window = shell.open_window();
    finish_with_filled_library(&shell);
    shell.run_on(EXPAND_NODE, "Sample.Library");
    shell.run_on(EXPAND_NODE, "Invoices");
    window.run_until_parked();
    turn_wheel(&shell, &mut window, 2_000.0);
    let before = top(&shell);
    close(&shell);

    // Act
    let mut restarted = folders.open();
    let _window = restarted.open_window();
    finish_with_filled_library(&restarted);

    // Assert
    assert!(before.starts_with("Invoice"), "the tree was scrolled: {before}");
    assert_eq!(top(&restarted), before);
}

/// Covers SOLSTATE-041: once the user turns the wheel, the tree does not go to the remembered row any more, and the first row in view stays the first while
/// projects are loaded above it.
#[test]
fn scroll_when_the_tree_is_coming_back_should_stay_where_the_user_is() {
    // Arrange
    let folders = Folders::new();
    let mut shell = folders.open();
    let mut window = shell.open_window();
    finish_with_filled_library(&shell);
    for text in ["Sample.App", "Sample.Library", "Invoices"] {
        shell.run_on(EXPAND_NODE, text);
    }
    window.run_until_parked();
    turn_wheel(&shell, &mut window, 4_000.0);
    let remembered = top(&shell);
    close(&shell);
    let mut restarted = folders.open();
    let mut second_window = restarted.open_window();
    restarted.load.read_solution();
    fill_library(&restarted);
    second_window.run_until_parked();
    turn_wheel(&restarted, &mut second_window, -1_000.0);
    let chosen = top(&restarted);

    // Act
    restarted.load.evaluate_project("Sample.App");
    restarted.load.evaluate_project("Sample.Library.Tests");
    restarted.load.finish();
    second_window.run_until_parked();

    // Assert
    assert_ne!(chosen, remembered);
    assert_eq!(restarted.expansion("Sample.App").as_deref(), Some("expanded"), "rows came in above");
    assert_eq!(top(&restarted), chosen);
}

/// Covers SOLSTATE-041: what the user selects and expands while projects are loaded stays, and what was expanded comes back beside it.
#[test]
fn select_when_the_tree_is_coming_back_should_stay_selected() {
    // Arrange
    let folders = Folders::new();
    let shell = folders.open_loaded();
    shell.run_on(EXPAND_NODE, "Sample.App");
    shell.run_on(EXPAND_NODE, "Models");
    shell.run_on(SELECT_NODE, "Customer.cs");
    close(&shell);
    let restarted = folders.open();
    restarted.load.read_solution();
    restarted.context.run_until_parked();

    // Act
    restarted.run_on(EXPAND_NODE, "docs");
    restarted.run_on(SELECT_NODE, "readme.md");
    for project in SampleSolutionLoad::PROJECTS {
        restarted.load.evaluate_project(project);
    }
    restarted.load.finish();
    restarted.context.run_until_parked();

    // Assert
    assert_eq!(restarted.selected().as_deref(), Some("readme.md"));
    assert_eq!(["docs", "Models"].map(|text| restarted.expansion(text)), [Some("expanded".to_owned()), Some("expanded".to_owned())]);
}

/// Covers SOLSTATE-047: more nodes than have their rows worked out at once come back too, in the background.
#[test]
fn open_when_very_many_nodes_were_expanded_should_expand_them_in_the_background() {
    // Arrange
    let folders = Folders::new();
    let names: Vec<String> = (0..600).map(|index| format!("Folder{index:03}/Order{index:03}.cs")).collect();
    let files: Vec<&str> = names.iter().map(String::as_str).collect();
    let load = |shell: &SearchShell| {
        shell.load.read_solution();
        shell.load.evaluate_project_with("Sample.Library", &files);
        shell.load.finish();
    };
    let shell = folders.open();
    load(&shell);
    shell.context.run_until_parked();
    shell.run_on("solution-explorer.expand-all-descendants", "Sample.Library");
    let before = shell.rows();
    close(&shell);
    let restarted = folders.open();
    load(&restarted);
    let mut was_followed = false;

    // Act
    restarted.at_each_step(|state| was_followed |= state.get("isFollowingSolution") == Some(&json!(true)));

    // Assert
    assert!(before.len() > 1_200, "everything was expanded");
    assert!(was_followed, "the rows are worked out in the background");
    assert_eq!(restarted.rows(), before);
}

/// Covers SOLSTATE-050: while the setting is off the tree is as it is at first.
#[test]
fn open_when_the_setting_is_off_should_expand_and_select_nothing() {
    // Arrange
    let folders = Folders::new();
    let shell = folders.open_loaded();
    let at_first = shell.rows();
    shell.run_on(EXPAND_NODE, "docs");
    shell.run_on(SELECT_NODE, "readme.md");
    close(&shell);
    shell.choose_setting(RESTORES_TREE, json!(false));
    let mut again = shell;
    again.load = SampleSolutionLoad::in_folder(folders.solution.path());

    // Act
    again.open_solution();
    again.load.finish_everything();
    again.context.run_until_parked();

    // Assert
    assert_eq!((again.rows(), again.selected()), (at_first, None));
}

/// Covers SOLSTATE-045: an agent that opens the solution gets the tree as it is at first, and learns nothing of what the person had expanded.
#[test]
fn open_when_an_agent_opens_the_solution_should_expand_and_select_nothing() {
    // Arrange
    let folders = Folders::new();
    let shell = folders.open_loaded();
    let at_first = shell.rows();
    shell.run_on(EXPAND_NODE, "docs");
    shell.run_on(SELECT_NODE, "readme.md");
    close(&shell);
    let load = SampleSolutionLoad::in_folder(folders.solution.path());

    // Act
    shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(Some(AgentConnectionId::new(1))), |agent_app| {
            shell.solution.update(agent_app, |solution, context| solution.open_load(load.load(), context));
        });
    });
    load.finish_everything();
    shell.context.run_until_parked();

    // Assert
    assert_eq!((shell.rows(), shell.selected()), (at_first, None));
}
