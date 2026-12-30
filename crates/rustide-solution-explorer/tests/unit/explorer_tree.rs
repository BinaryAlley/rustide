//! Unit tests for the tree the user works in: the full one and the results of a search.

use std::{path::Path, sync::Arc};

use rustide_user_interface::SelectionChange;
use rustide_workspace::{NodeId, SearchQuery, SearchedTree, SolutionFile, SolutionNode, SolutionSession, SolutionTree, fixtures::SampleSolutionLoad};

use crate::{
    expansion::Expansion,
    explorer_tree::{ArrowStep, ExplorerTree, RowDetails},
    shown_tree::ShownTree,
    visible_rows::VisibleRows,
};

/// Something a user does in the tree.
type UserAction = fn(&mut ExplorerTree);

/// Returns the tree of a solution with the folder `src`, which holds `tools` with `notes.md`, and files; `extra` is one more file of `tools`.
fn sample_tree(extra: &str) -> Arc<SolutionTree> {
    let text = format!(
        r#"<Solution>
  <Folder Name="/src/"><File Path="readme.md" /></Folder>
  <Folder Name="/src/tools/"><File Path="{extra}" /><File Path="notes.md" /></Folder>
  <File Path="build.md" />
</Solution>"#
    );
    let solution = SolutionFile::parse(Path::new("/solutions/Sample.slnx"), &text).expect("the sample is a valid slnx file");
    Arc::new(SolutionSession::new(solution).build_tree())
}

/// Returns the visible rows of a finished search for `text` in `tree`, with the nodes of `expansion` expanded.
fn result_rows(tree: &Arc<SolutionTree>, text: &str, expansion: &Expansion) -> VisibleRows {
    let query = SearchQuery::parse(text).expect("the text searches for something");
    let mut searched = SearchedTree::new(Arc::clone(tree), query);
    searched.advance(tree.node_count());
    VisibleRows::new(ShownTree::Results(Arc::new(searched)), expansion)
}

/// Returns the texts of the visible rows of `tree`.
fn texts(tree: &ExplorerTree) -> Vec<String> {
    tree.rows().rows_from(0).filter_map(|row| tree.node(row.node_id)).map(|node| node.text().to_owned()).collect()
}

/// Returns the node of `tree` whose text is `text`.
fn node(tree: &ExplorerTree, text: &str) -> NodeId {
    let mut pending = vec![tree.solution_tree().root()];
    while let Some(node_id) = pending.pop() {
        let found = tree.node(node_id).expect("the node is in the tree");
        if found.text() == text {
            return node_id;
        }
        pending.extend(found.children());
    }
    panic!("no node is called {text}")
}

/// Returns the text of the node `node_id` of `tree`.
fn text_of(tree: &ExplorerTree, node_id: Option<NodeId>) -> Option<&str> {
    node_id.and_then(|found| tree.node(found)).map(SolutionNode::text)
}

/// Covers SETREE-033: the arrow keys stop at the first and the last row.
#[test]
fn neighbor_of_selected_when_a_row_is_selected_should_be_the_next_row_up_to_the_ends() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree("more.md"));
    let solution = "Solution 'Sample' (0 of 0 projects)";
    let cases = [(solution, solution, "src"), ("src", solution, "build.md"), ("build.md", "src", "build.md")];

    for (selected, above, below) in cases {
        let selected_node = node(&tree, selected);
        tree.select(selected_node);

        // Act
        let neighbors = [false, true].map(|is_down| text_of(&tree, tree.neighbor_of_selected(is_down)));

        // Assert
        assert_eq!(neighbors, [Some(above), Some(below)], "from {selected}");
    }
}

/// Returns the texts of the selected nodes of `tree`.
fn selected_texts(tree: &ExplorerTree) -> Vec<String> {
    tree.selected_nodes().into_iter().filter_map(|node_id| text_of(tree, Some(node_id)).map(str::to_owned)).collect()
}

/// Returns the sample tree with all of its rows shown and nothing selected.
fn expanded_tree() -> ExplorerTree {
    let mut tree = ExplorerTree::full(sample_tree("more.md"));
    for text in ["src", "tools"] {
        let folder = node(&tree, text);
        tree.set_expanded(folder, true);
    }
    tree
}

/// Covers FILEOP-144: when a row is taken away the keys go on from it, and the nearest selected row below it, or else above it, counts as the last one.
#[test]
fn change_selection_when_a_row_is_taken_away_should_leave_the_keys_there() {
    // Arrange
    let mut tree = expanded_tree();
    let [more, notes, build] = ["more.md", "notes.md", "build.md"].map(|text| node(&tree, text));
    let mut results = Vec::new();

    for gone in [notes, build] {
        tree.select_nodes(&[more, notes, build]);

        // Act
        tree.change_selection(gone, SelectionChange::Toggle);
        results.push((selected_texts(&tree), text_of(&tree, tree.last_selected()).map(str::to_owned), tree.keyboard_node() == Some(gone)));
    }

    // Assert
    let expected = [
        (vec!["more.md".to_owned(), "build.md".to_owned()], Some("build.md".to_owned()), true),
        (vec!["more.md".to_owned(), "notes.md".to_owned()], Some("notes.md".to_owned()), true),
    ];
    assert_eq!(results, expected);
}

/// Covers FILEOP-144: every visible row is selected, and the place of the keys stays.
#[test]
fn select_all_when_a_row_is_selected_should_select_all_rows_and_keep_the_place() {
    // Arrange
    let mut tree = expanded_tree();
    let notes = node(&tree, "notes.md");
    tree.select(notes);

    // Act
    tree.select_all();

    // Assert
    assert_eq!(selected_texts(&tree), texts(&tree));
    assert_eq!(tree.keyboard_node(), Some(notes));
}

/// Covers FILEOP-144: collapsing takes the rows inside away; the one selected last stays, hidden, when none is left.
#[test]
fn keep_shown_selected_when_rows_are_hidden_should_keep_the_shown_ones_or_the_last() {
    // Arrange
    let mut tree = expanded_tree();
    let [source, more, notes, build] = ["src", "more.md", "notes.md", "build.md"].map(|text| node(&tree, text));

    // Act
    tree.select_nodes(&[build, more, notes]);
    tree.set_expanded(source, false);
    tree.keep_shown_selected();
    let with_one_left = (selected_texts(&tree), tree.is_several_selected());
    tree.select_nodes(&[more, notes]);
    tree.set_expanded(source, false);
    tree.keep_shown_selected();

    // Assert
    assert_eq!(with_one_left, (vec!["build.md".to_owned()], false));
    assert!(!tree.is_several_selected());
    assert_eq!(tree.last_selected(), Some(notes));
}

/// Covers FILEOP-144: a command that acts on one node has none while several are selected, and has it again when only one of them is left.
#[test]
fn only_selected_when_several_nodes_are_selected_should_fail_until_one_is_left() {
    // Arrange
    let mut tree = expanded_tree();
    let nodes = ["more.md", "notes.md"].map(|text| node(&tree, text));
    tree.select_nodes(&nodes);

    // Act
    let of_several = tree.only_selected();
    drop(tree.follow(sample_tree("other.md")));
    let of_the_one_left = tree.only_selected().map(|node_id| text_of(&tree, Some(node_id)).map(str::to_owned));

    // Assert
    assert!(of_several.is_err(), "{of_several:?}");
    assert_eq!(of_the_one_left, Ok(Some("notes.md".to_owned())));
}

/// Covers SETREE-033: from a node inside a collapsed one the arrow keys go on from that one, and without a selection from the top.
#[test]
fn neighbor_of_selected_when_the_selected_node_is_hidden_or_none_is_selected_should_start_at_a_visible_row() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree("more.md"));
    let without_selection = tree.neighbor_of_selected(true);
    let notes = node(&tree, "notes.md");
    let source = node(&tree, "src");
    tree.select(notes);
    tree.set_expanded(source, false);

    // Act
    let below = tree.neighbor_of_selected(true);

    // Assert
    assert_eq!(without_selection, Some(tree.solution_tree().root()));
    assert_eq!((tree.selected(), tree.selected_row()), (Some(notes), None), "the selected node is inside src");
    assert_eq!(text_of(&tree, below), Some("build.md"));
}

/// Covers SETREE-035: a page goes as many rows as it is told, and stops at the ends.
#[test]
fn node_at_distance_when_there_are_fewer_rows_should_stop_at_the_ends() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree("more.md"));
    let source = node(&tree, "src");
    tree.set_expanded(source, true);
    let cases = [
        (1, "Solution 'Sample' (0 of 0 projects)", "tools"),
        (2, "Solution 'Sample' (0 of 0 projects)", "readme.md"),
        (usize::MAX, "Solution 'Sample' (0 of 0 projects)", "build.md"),
    ];
    let without_selection = tree.node_at_distance(3, true);
    tree.select(source);

    for (distance, above, below) in cases {
        // Act
        let found = [false, true].map(|is_down| text_of(&tree, tree.node_at_distance(distance, is_down)));

        // Assert
        assert_eq!(found, [Some(above), Some(below)], "distance {distance}");
    }
    assert_eq!(without_selection, Some(tree.solution_tree().root()));
}

/// Covers SETREE-037: only visible rows are looked at, from the selected one on and around the end, without regard to case.
#[test]
fn next_beginning_with_when_rows_match_should_give_the_next_visible_one() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree("\u{c4}hre.md"));
    let source = node(&tree, "src");
    tree.set_expanded(source, true);
    let cases = [
        ("src", "S", true, Some("Solution 'Sample' (0 of 0 projects)")),
        ("src", "s", false, Some("src")),
        ("src", "sr", true, Some("src")),
        ("build.md", "t", true, Some("tools")),
        ("tools", "READ", true, Some("readme.md")),
        ("src", "notes", true, None),
        ("src", "srcs", false, None),
    ];

    for (selected, word, is_after_selected, expected) in cases {
        let selected_node = node(&tree, selected);
        tree.select(selected_node);

        // Act
        let found = tree.next_beginning_with(word, is_after_selected);

        // Assert
        assert_eq!(text_of(&tree, found), expected, "from {selected}: {word}");
    }
    tree.clear_selected();
    let tools = node(&tree, "tools");
    tree.set_expanded(tools, true);
    let from_the_top = tree.next_beginning_with("\u{e4}h", true);
    assert_eq!(text_of(&tree, from_the_top), Some("\u{c4}hre.md"), "with nothing selected it begins at the first row");
}

/// Covers OUTSIDE-062: what is still there stays expanded and selected.
#[test]
fn follow_when_the_solution_changed_should_keep_what_is_expanded_and_selected() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree("more.md"));
    let notes = node(&tree, "notes.md");
    tree.select(notes);

    // Act
    let replaced = tree.follow(sample_tree("other.md"));

    // Assert
    assert_eq!(replaced.row_count(), 7);
    assert_eq!(texts(&tree).get(1..), Some(["src", "tools", "notes.md", "other.md", "readme.md", "build.md"].map(str::to_owned).as_slice()));
    assert_eq!(text_of(&tree, tree.selected()), Some("notes.md"));
}

/// Covers OUTSIDE-062: the next sibling that is left is selected, else the previous one, else the parent, and the same for a parent that is gone too.
#[test]
fn follow_when_the_selected_node_is_gone_should_select_what_is_beside_it() {
    const FILES: &[&str] = &["Helpers/One.cs", "Helpers/Two.cs", "a.txt", "b.txt", "c.txt", "settings.json", "settings.Development.json"];
    let cases: [(&str, &[&str], &str); 7] = [
        ("a.txt", &["a.txt"], "b.txt"),
        ("a.txt", &["a.txt", "b.txt"], "c.txt"),
        ("settings.json", &["settings.json", "settings.Development.json"], "c.txt"),
        ("b.txt", &["b.txt", "c.txt", "settings.json", "settings.Development.json"], "a.txt"),
        ("Two.cs", &["Helpers/Two.cs"], "One.cs"),
        ("settings.Development.json", &["settings.Development.json"], "settings.json"),
        ("One.cs", &["Helpers/One.cs", "Helpers/Two.cs"], "a.txt"),
    ];
    let load = SampleSolutionLoad::new();
    for (selected, gone, expected) in cases {
        // Arrange
        let mut tree = ExplorerTree::full(Arc::new(load.tree_with_files("Sample.Library", FILES)));
        let selected_node = node(&tree, selected);
        tree.select(selected_node);
        let left: Vec<&str> = FILES.iter().copied().filter(|file| !gone.contains(file)).collect();

        // Act
        tree.follow(Arc::new(load.tree_with_files("Sample.Library", &left)));

        // Assert
        assert_eq!(text_of(&tree, tree.selected()), Some(expected), "{selected} is selected, gone: {gone:?}");
    }
}

/// Covers OUTSIDE-062: nothing is expanded for the new selection, which stays inside the collapsed node that the old one was in.
#[test]
fn follow_when_the_gone_node_was_inside_a_collapsed_one_should_expand_nothing() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree("more.md"));
    let (more, source) = (node(&tree, "more.md"), node(&tree, "src"));
    tree.select(more);
    tree.set_expanded(source, false);

    // Act
    tree.follow(sample_tree("other.md"));

    // Assert
    assert_eq!((text_of(&tree, tree.selected()), tree.selected_row()), (Some("notes.md"), None));
    assert_eq!(texts(&tree).get(1..), Some(["src", "build.md"].map(str::to_owned).as_slice()));
}

/// Covers OUTSIDE-062: a file of a project that is not read is not known to be gone, so it is remembered.
#[test]
fn follow_when_the_project_is_not_read_should_remember_what_was_selected() {
    // Arrange
    let load = SampleSolutionLoad::new();
    let with_library = Arc::new(load.tree_with_files("Sample.Library", &["a.txt", "b.txt"]));
    let mut tree = ExplorerTree::full(Arc::clone(&with_library));
    let file = node(&tree, "a.txt");
    tree.select(file);

    // Act
    tree.follow(Arc::new(load.tree_with_files("Sample.App", &["Program.cs"])));

    // Assert
    let while_not_read = (tree.selected(), tree.selected_key().is_some());
    tree.follow(with_library);
    assert_eq!(while_not_read, (None, true), "it is not there, but not forgotten");
    assert_eq!(text_of(&tree, tree.selected()), Some("a.txt"), "it is back");
}

/// Covers SESEARCH-056: what the user collapses or expands while results are brought up to date holds for the new ones.
#[test]
fn replace_rows_when_the_user_changed_the_expansion_meanwhile_should_apply_the_changes() {
    // Arrange
    let solution_tree = sample_tree("more.md");
    let cases: [(&str, UserAction, &[&str]); 4] = [
        ("nothing", |_| {}, &["src", "tools", "more.md", "notes.md", "readme.md", "build.md"]),
        (
            "a collapsed folder",
            |tree| {
                let tools = node(tree, "tools");
                tree.set_expanded(tools, false);
            },
            &["src", "tools", "readme.md", "build.md"],
        ),
        ("everything collapsed", ExplorerTree::collapse_all, &["src", "build.md"]),
        (
            "everything collapsed and a folder expanded",
            |tree| {
                tree.collapse_all();
                let source = node(tree, "src");
                tree.set_expanded(source, true);
            },
            &["src", "tools", "readme.md", "build.md"],
        ),
    ];

    for (case, change, expected) in cases {
        let mut tree = ExplorerTree::results(result_rows(&solution_tree, "md", &Expansion::all()));
        let expansion = tree.expansion().clone();
        let rows = result_rows(&solution_tree, "md", &expansion);
        change(&mut tree);
        let before = texts(&tree);

        // Act
        tree.replace_rows(rows, &expansion);

        // Assert
        let after = texts(&tree);
        assert_eq!(after.get(1..).unwrap_or_default(), expected, "case: {case}");
        assert_eq!(after, before, "case: {case}");
    }
}

/// Covers SETREE-044: what the user expands and collapses while the rows of a new tree are built holds for the new ones, as long as it can be listed.
#[test]
fn finish_following_when_the_user_changed_the_expansion_meanwhile_should_apply_the_changes() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree("more.md"));
    let source = node(&tree, "src");
    tree.set_expanded(source, true);
    let expansion = tree.begin_following();
    let rows = VisibleRows::new(ShownTree::Full(sample_tree("another.md")), &expansion);
    let tools = node(&tree, "tools");
    tree.set_expanded(tools, true);
    let before = texts(&tree);
    let lists_changes = tree.lists_changes();

    // Act
    let replaced = tree.finish_following(rows);

    // Assert
    assert_eq!(before.get(1..), Some(["src", "tools", "more.md", "notes.md", "readme.md", "build.md"].map(str::to_owned).as_slice()));
    assert_eq!(texts(&tree).get(1..), Some(["src", "tools", "another.md", "notes.md", "readme.md", "build.md"].map(str::to_owned).as_slice()));
    assert_eq!(replaced.row_count(), before.len());
    assert_eq!((lists_changes, tree.lists_changes()), (true, false), "nothing is listed once the rows are shown");
}

/// Covers SETREE-036 and SETREE-044: nodes that begin to expand while the rows of a new tree are built do not hide what was expanded and collapsed before.
#[test]
fn begin_expanding_when_a_later_snapshot_is_followed_should_leave_its_list_of_changes_as_it_is() {
    let cases: [(&str, UserAction, bool); 2] = [
        (
            "one node collapsed",
            |tree| {
                let source = node(tree, "src");
                tree.set_expanded(source, false);
            },
            true,
        ),
        ("everything collapsed", ExplorerTree::collapse_all, false),
    ];

    for (case, change, is_listed) in cases {
        let mut tree = ExplorerTree::full(sample_tree("more.md"));
        let source = node(&tree, "src");
        tree.set_expanded(source, true);
        let expansion = tree.begin_following();
        let rows = VisibleRows::new(ShownTree::Full(sample_tree("another.md")), &expansion);
        change(&mut tree);

        // Act
        tree.begin_expanding();

        // Assert
        assert_eq!(tree.lists_changes(), is_listed, "case: {case}");
        if is_listed {
            tree.finish_following(rows);
            assert_eq!(texts(&tree).get(1..), Some(["src", "build.md"].map(str::to_owned).as_slice()), "case: {case}");
        }
    }
}

/// Covers SETREE-044: when very much is expanded or collapsed at once while the rows of a new tree are built, they are to be built again.
#[test]
fn lists_changes_when_very_much_changed_at_once_should_be_false() {
    let cases: [(&str, UserAction, bool); 5] = [
        ("nothing", |_| {}, true),
        (
            "one node expanded",
            |tree| {
                let source = node(tree, "src");
                tree.set_expanded(source, true);
            },
            true,
        ),
        ("everything collapsed", ExplorerTree::collapse_all, false),
        (
            "a folder with everything below it collapsed",
            |tree| {
                let source = node(tree, "src");
                tree.collapse_descendants(source);
            },
            false,
        ),
        (
            "everything expanded",
            |tree| {
                let rows = VisibleRows::new(tree.rows().tree().clone(), &Expansion::all());
                tree.replace(Expansion::all(), rows);
            },
            false,
        ),
    ];

    for (case, change, expected) in cases {
        let mut tree = ExplorerTree::full(sample_tree("more.md"));
        tree.begin_following();
        change(&mut tree);

        // Act
        let lists_changes = tree.lists_changes();

        // Assert
        assert_eq!(lists_changes, expected, "case: {case}");
    }
}
#[test]
fn tree_rows_when_a_range_is_asked_for_should_build_only_those_rows_with_their_highlights() {
    // Arrange
    let tree = ExplorerTree::results(result_rows(&sample_tree("more.md"), "re", &Expansion::all()));
    let all = tree.tree_rows(0..100, |_| RowDetails::default());

    // Act
    let some = tree.tree_rows(2..4, |_| RowDetails::default());

    // Assert
    let row_texts: Vec<&str> = all.iter().map(|row| row.text.as_ref()).collect();
    assert_eq!(row_texts.get(1..), Some(["src", "tools", "more.md", "readme.md"].as_slice()));
    assert_eq!(Some(some.as_slice()), all.get(2..4));
    let highlight_counts: Vec<usize> = all.iter().map(|row| row.highlights.len()).collect();
    assert_eq!(highlight_counts, [0, 0, 0, 1, 1], "parents have none");
}

/// Covers SETREE-012: no row is bold, not even that of the solution.
#[test]
fn tree_rows_when_called_should_have_every_text_in_the_regular_weight() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree("more.md"));
    let source = node(&tree, "src");
    tree.set_expanded(source, true);

    // Act
    let rows = tree.tree_rows(0..100, |_| RowDetails::default());

    // Assert
    assert_eq!(rows.iter().map(|row| row.is_bold).collect::<Vec<_>>(), [false; 5]);
}

/// Covers FILEOP-121 and FILEOP-214: a row that was cut is drawn so, and its state says it.
#[test]
fn tree_rows_when_a_node_was_cut_should_mark_its_row_alone() {
    // Arrange
    let tree = ExplorerTree::full(sample_tree("more.md"));
    let details = |node: &SolutionNode| RowDetails { is_cut: node.text() == "src", ..RowDetails::default() };

    // Act
    let rows = tree.tree_rows(0..100, details);

    // Assert
    let cut: Vec<&str> = rows.iter().filter(|row| row.is_cut).map(|row| row.text.as_ref()).collect();
    assert_eq!(cut, ["src"]);
    assert!(rows.iter().all(|row| !row.is_dimmed), "the text is as in any row");
}

/// Covers SETREE-034: what Left and Right Arrow do to each kind of selected node.
#[test]
fn arrow_step_when_a_node_is_selected_should_expand_collapse_or_go_to_a_relative() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree("more.md"));
    let without_selection = [false, true].map(|is_right| tree.arrow_step(is_right));
    let solution = tree.solution_tree().root();
    let (source, tools, notes) = (node(&tree, "src"), node(&tree, "tools"), node(&tree, "notes.md"));
    let cases = [
        ("the solution", solution, false, None, None),
        ("a collapsed folder", source, false, Some(ArrowStep::Select(solution)), Some(ArrowStep::Expand(source))),
        ("an expanded folder", source, true, Some(ArrowStep::Collapse(source)), Some(ArrowStep::Select(tools))),
        ("a file", notes, false, Some(ArrowStep::Select(tools)), None),
    ];

    for (case, selected, is_expanded, left, right) in cases {
        tree.select(selected);
        tree.set_expanded(source, is_expanded || selected == notes);

        // Act
        let steps = [false, true].map(|is_right| tree.arrow_step(is_right));

        // Assert
        assert_eq!(steps, [left, right], "SETREE-034: {case}");
    }
    assert_eq!(without_selection, [None, None], "nothing is selected");
}

/// Covers SECTX-003 and SETREE-011: the solution always shows what is below it, and a node without children never does, also in the results of a search, where
/// every node counts as expanded.
#[test]
fn shows_children_when_asked_should_hold_for_expanded_nodes_that_have_children() {
    // Arrange
    let mut tree = ExplorerTree::full(sample_tree("more.md"));
    let source = node(&tree, "src");
    let names = ["Solution 'Sample' (0 of 0 projects)", "src", "build.md"];
    let answers = |asked: &ExplorerTree| names.map(|name| asked.shows_children(node(asked, name)));

    // Act
    let collapsed = answers(&tree);
    tree.set_expanded(source, true);
    let expanded = answers(&tree);
    let results = ExplorerTree::results(result_rows(&sample_tree("more.md"), "md", &Expansion::all()));
    let found = answers(&results);

    // Assert
    assert_eq!([collapsed, expanded, found], [[true, false, false], [true, true, false], [true, true, false]]);
}
