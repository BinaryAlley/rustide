//! Unit tests for how the Solution Explorer's tree follows the snapshots of the solution.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_user_interface::SolutionService;
use rustide_workspace::{HostLaunchOptions, SolutionFile, SolutionNode, SolutionSession, SolutionTree};

use crate::{SolutionExplorer, explorer_tree::ExplorerTree};

/// How many folders the solution has: more than have their rows built at once.
const FOLDER_COUNT: usize = 600;

/// How the names of the files begin that tell the snapshots apart.
const CHANGE: &str = "change";

/// Returns the snapshot with the number `number` of a solution with [`FOLDER_COUNT`] folders. Its only file outside of them is named after `number`.
fn snapshot(number: usize) -> Arc<SolutionTree> {
    let folders: Vec<String> = (0..FOLDER_COUNT).map(|index| format!(r#"<Folder Name="/folder{index}/"><File Path="notes{index}.md" /></Folder>"#)).collect();
    let text = format!(r#"<Solution>{}<File Path="{CHANGE}{number}.md" /></Solution>"#, folders.concat());
    let solution = SolutionFile::parse(Path::new("/solutions/Sample.slnx"), &text).expect("the sample is a valid slnx file");
    Arc::new(SolutionSession::new(solution).build_tree())
}

/// Returns the Solution Explorer showing snapshot 0 with every folder expanded, and the service that it observes, which has no solution.
fn explorer_with_everything_expanded(context: &TestAppContext) -> (Entity<SolutionExplorer>, Entity<SolutionService>) {
    let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let service = context.update(|app| app.new(|_| SolutionService::new(options)));
    let explorer = context.update(|app| SolutionExplorer::create(&service, app)).expect("the commands are registered once");
    let mut tree = ExplorerTree::full(snapshot(0));
    let folders = tree.node(tree.solution_tree().root()).map_or_default(|root| root.children().to_vec());
    for folder in folders {
        tree.set_expanded(folder, true);
    }
    context.update(|app| explorer.update(app, |this, _| this.full_tree = Some(tree)));
    (explorer, service)
}

/// Has `explorer` follow `tree`, and lets nothing else happen yet.
fn follow(context: &TestAppContext, explorer: &Entity<SolutionExplorer>, tree: Arc<SolutionTree>) {
    context.update(|app| explorer.update(app, |this, explorer_context| this.follow_tree(tree, explorer_context)));
}

/// Returns the names of the files with a row in `explorer` that tell the snapshots apart: one, or several when rows are mixed.
fn shown_changes(context: &TestAppContext, explorer: &Entity<SolutionExplorer>) -> Vec<String> {
    context.read(|app| {
        let Some(tree) = &explorer.read(app).full_tree else { return Vec::new() };
        let texts = tree.rows().rows_from(0).filter_map(|row| tree.node(row.node_id)).map(SolutionNode::text);
        texts.filter(|text| text.starts_with(CHANGE)).map(str::to_owned).collect()
    })
}

/// Lets everything that waits run one step at a time, and returns what [`shown_changes`] gives before the first step and whenever it is something else.
fn shown_changes_until_done(context: &TestAppContext, explorer: &Entity<SolutionExplorer>) -> Vec<Vec<String>> {
    let mut seen = vec![shown_changes(context, explorer)];
    while context.executor().tick() {
        let now = shown_changes(context, explorer);
        if seen.last() != Some(&now) {
            seen.push(now);
        }
    }
    seen
}

/// Covers SETREE-044: the rows that are being built are finished and shown, and of the changes that came meanwhile only the latest follows.
#[test]
fn follow_tree_when_the_solution_changes_several_times_meanwhile_should_show_the_rows_being_built_and_then_the_latest() {
    // Arrange
    let context = TestAppContext::single();
    let (explorer, _service) = explorer_with_everything_expanded(&context);
    let latest = snapshot(3);

    // Act
    for tree in [snapshot(1), snapshot(2), Arc::clone(&latest), latest] {
        follow(&context, &explorer, tree);
    }

    // Assert
    assert_eq!(shown_changes_until_done(&context, &explorer), [["change0.md"], ["change1.md"], ["change3.md"]]);
    assert!(context.read(|app| explorer.read(app).following.is_none()), "nothing is left to follow");
}

/// Covers SETREE-044: a solution that changes on and on, as while it loads, is shown meanwhile and not only once it stops.
#[test]
fn follow_tree_when_the_solution_changes_faster_than_rows_are_built_should_show_changes_meanwhile() {
    // Arrange
    let context = TestAppContext::single();
    let (explorer, _service) = explorer_with_everything_expanded(&context);
    let mut shown_meanwhile = Vec::new();

    // Act
    for number in 1..=20 {
        follow(&context, &explorer, snapshot(number));
        context.executor().tick();
        shown_meanwhile.push(shown_changes(&context, &explorer));
    }

    // Assert
    shown_meanwhile.dedup();
    assert!(shown_meanwhile.len() > 2, "shown while the solution changed: {shown_meanwhile:?}");
    assert_eq!(shown_changes_until_done(&context, &explorer).last(), Some(&vec!["change20.md".to_owned()]));
}

/// Covers SETREE-044: when everything was collapsed while a change waits, the rows being built are of no use any more, and the latest change shows next.
#[test]
fn follow_tree_when_everything_is_collapsed_while_a_change_waits_should_show_the_latest_next() {
    // Arrange
    let context = TestAppContext::single();
    let (explorer, _service) = explorer_with_everything_expanded(&context);

    // Act
    follow(&context, &explorer, snapshot(1));
    follow(&context, &explorer, snapshot(2));
    context.update(|app| explorer.update(app, |this, _| this.full_tree.as_mut().map(ExplorerTree::collapse_all)));

    // Assert
    assert_eq!(shown_changes_until_done(&context, &explorer), [["change0.md"], ["change2.md"]]);
}

/// Covers SETREE-044: with few nodes left expanded, a change shows at once, and the rows of the earlier one never come after it.
#[test]
fn follow_tree_when_few_nodes_are_expanded_by_then_should_show_the_change_at_once() {
    // Arrange
    let context = TestAppContext::single();
    let (explorer, _service) = explorer_with_everything_expanded(&context);
    follow(&context, &explorer, snapshot(1));
    context.update(|app| explorer.update(app, |this, _| this.full_tree.as_mut().map(ExplorerTree::collapse_all)));

    // Act
    follow(&context, &explorer, snapshot(2));

    // Assert
    assert_eq!(shown_changes_until_done(&context, &explorer), [["change2.md"]]);
}

/// Covers SETREE-044: closing the solution gives up the rows being built and the change that waits, so neither shows in a solution opened next.
#[test]
fn follow_tree_when_the_solution_is_closed_while_a_change_waits_should_give_up_everything() {
    // Arrange
    let mut context = TestAppContext::single();
    let (explorer, service) = explorer_with_everything_expanded(&context);
    follow(&context, &explorer, snapshot(1));
    follow(&context, &explorer, snapshot(2));

    // Act
    service.update(&mut context, SolutionService::close);
    let after_closing = shown_changes(&context, &explorer);
    context.update(|app| explorer.update(app, |this, _| this.full_tree = Some(ExplorerTree::full(snapshot(9)))));

    // Assert
    assert_eq!(after_closing, Vec::<String>::new());
    assert_eq!(shown_changes_until_done(&context, &explorer), [["change9.md"]]);
}
