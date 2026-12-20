//! Unit tests for [`SearchedTree`].

use std::{collections::HashSet, ops::Range, sync::Arc};

use rustide_text::ByteOffset;

use crate::{NodeId, SearchQuery, SearchedTree, SolutionNode, SolutionTree, fixtures::SampleSolutionLoad};

/// Returns the search for `text` in `tree`, finished.
fn searched(tree: SolutionTree, text: &str) -> SearchedTree {
    let query = SearchQuery::parse(text).expect("the text is not only white space");
    let mut searched = SearchedTree::new(Arc::new(tree), query);
    while !searched.is_finished() {
        searched.advance(1_000);
    }
    searched
}

/// Returns what `searched` shows, one line per row: two spaces per level, then the node's text, with its highlighted parts in square brackets. A match with
/// nothing highlighted ends in ` (match)`.
fn outline(searched: &SearchedTree) -> Vec<String> {
    let tree = searched.tree();
    let mut lines = Vec::new();
    let mut pending = if searched.contains(tree.root()) { vec![(tree.root(), 0)] } else { Vec::new() };
    while let Some((node_id, depth)) = pending.pop() {
        let text = tree.node(node_id).map(SolutionNode::text).expect("a searched tree shows nodes of its tree");
        let shown = match searched.highlights(node_id) {
            None => text.to_owned(),
            Some([]) => format!("{text} (match)"),
            Some(ranges) => marked(text, ranges),
        };
        lines.push(format!("{}{shown}", "  ".repeat(depth)));
        pending.extend(searched.children(node_id).iter().rev().map(|child| (*child, depth + 1)));
    }
    lines
}

/// Returns the matches of `searched` from the top, each as the texts of the rows from below the solution down to it, joined with `/`.
fn match_paths(searched: &SearchedTree) -> Vec<String> {
    let tree = searched.tree();
    let text_of = |node_id: NodeId| tree.node(node_id).map_or("", SolutionNode::text);
    let mut paths = Vec::new();
    let mut pending = vec![(tree.root(), text_of(tree.root()).to_owned())];
    while let Some((node_id, path)) = pending.pop() {
        let prefix = if node_id == tree.root() { String::new() } else { format!("{path}/") };
        pending.extend(searched.children(node_id).iter().rev().map(|child| (*child, format!("{prefix}{}", text_of(*child)))));
        if searched.highlights(node_id).is_some() {
            paths.push(path);
        }
    }
    paths
}

/// Returns `text` with square brackets around each of `ranges`.
fn marked(text: &str, ranges: &[Range<ByteOffset>]) -> String {
    let mut marked = text.to_owned();
    for range in ranges.iter().rev() {
        marked.insert(range.end.get(), ']');
        marked.insert(range.start.get(), '[');
    }
    marked
}

/// Returns every node of `tree` in the order a fully expanded tree shows them.
fn nodes_in_order(tree: &SolutionTree) -> Vec<NodeId> {
    let mut nodes = Vec::new();
    let mut pending = vec![tree.root()];
    while let Some(node_id) = pending.pop() {
        nodes.push(node_id);
        pending.extend(tree.node(node_id).map_or_else(Vec::new, |node| node.children().iter().rev().copied().collect()));
    }
    nodes
}

/// Covers SESEARCH-036, SESEARCH-040, SESEARCH-041 and SESEARCH-043: the matches and their parents, in the order and at the depth of the full tree, and
/// nothing else.
#[test]
fn advance_when_the_search_finishes_should_show_the_matches_below_their_parents() {
    // Arrange
    let query = SearchQuery::parse("customer").expect("the text is not only white space");
    let tree = Arc::new(SampleSolutionLoad::new().tree());
    let mut searched = SearchedTree::new(Arc::clone(&tree), query);

    // Act
    searched.advance(tree.node_count());

    // Assert
    assert!(searched.is_finished(), "every node was examined");
    assert_eq!(
        outline(&searched),
        [
            "Solution 'SampleSolution' (3 of 3 projects)",
            "  docs",
            "    Big [Customer] Notes.txt",
            "  Sample.App",
            "    wwwroot",
            "      [customer].css",
            "    Models",
            "      [Customer].cs",
            "      [Customer]Order.cs",
            "  Sample.Library",
            "    Helpers",
            "      My[Customer]Helper.cs",
            "    [customer].json",
            "    [CUSTOMER]UPPER.txt",
        ]
    );
    assert_eq!(searched.match_count(), 7);
    let first = searched.first_match().and_then(|node_id| tree.node(node_id)).map(SolutionNode::text);
    assert_eq!(first, Some("Big Customer Notes.txt"), "SESEARCH-046: the first match from the top");
}

/// Covers SESEARCH-035 and SESEARCH-036: every kind of node is searched by the text its row shows, however deep it is.
#[test]
fn advance_when_searching_for_each_kind_of_node_should_find_it() {
    // Arrange
    let cases: [(&str, &str, &[&str]); 13] = [
        ("the solution", "solution '", &["Solution 'SampleSolution' (3 of 3 projects)"]),
        ("a solution folder", "docs", &["docs"]),
        ("a file of a solution folder", "readme", &["docs/readme.md"]),
        (
            "projects, and the references to one",
            "library",
            &[
                "Sample.App/Dependencies/Projects/Sample.Library",
                "Sample.Library",
                "Sample.Library.Tests",
                "Sample.Library.Tests/Dependencies/Projects/Sample.Library",
            ],
        ),
        ("the dependencies", "dependencies", &["Sample.App/Dependencies", "Sample.Library/Dependencies", "Sample.Library.Tests/Dependencies"]),
        ("a dependency group", "packages", &["Sample.App/Dependencies/Packages"]),
        ("a package", "1.2.0", &["Sample.App/Dependencies/Packages/Sample.Package (1.2.0)"]),
        ("an analyzer", "sample.analyzer", &["Sample.App/Dependencies/Analyzers/Sample.Analyzer"]),
        ("the properties folder", "properties", &["Sample.App/Properties"]),
        ("the web root folder", "wwwroot", &["Sample.App/wwwroot"]),
        ("a folder", "helpers", &["Sample.Library/Helpers"]),
        ("a file", "program", &["Sample.App/Program.cs"]),
        ("a nested file", "development", &["Sample.App/appsettings.json/appsettings.Development.json"]),
    ];

    for (case, text, expected) in cases {
        // Act
        let searched = searched(SampleSolutionLoad::new().tree(), text);

        // Assert
        assert_eq!(match_paths(&searched), expected, "case: {case}");
        assert_eq!(searched.match_count(), expected.len(), "case: {case}");
    }
}

/// Covers the edge case of the same entry under the Dependencies of several projects.
#[test]
fn advance_when_several_projects_have_the_same_dependency_should_find_it_at_every_place() {
    // Arrange
    let tree = SampleSolutionLoad::new().tree();

    // Act
    let searched = searched(tree, "netcore");

    // Assert
    assert_eq!(searched.match_count(), 3);
    assert_eq!(
        outline(&searched).into_iter().skip(1).collect::<Vec<_>>(),
        [
            "  Sample.App",
            "    Dependencies",
            "      Frameworks",
            "        Microsoft.[NETCore].App",
            "  Sample.Library",
            "    Dependencies",
            "      Frameworks",
            "        Microsoft.[NETCore].App",
            "  Sample.Library.Tests",
            "    Dependencies",
            "      Frameworks",
            "        Microsoft.[NETCore].App",
        ]
    );
}

/// Covers SESEARCH-041 and the edge case of a match inside a match.
#[test]
fn children_when_a_folder_matches_should_hold_only_those_that_match_or_lead_to_a_match() {
    // Arrange
    let files = ["Orders/Order.cs", "Orders/Invoice.cs", "Orders/Old/Archive.cs", "OrderNotes/Text.txt", "OrderNotes/More/Deep/Order.txt"];
    let tree = SampleSolutionLoad::new().tree_with_files("Sample.Library", &files);

    // Act
    let searched = searched(tree, "order");

    // Assert
    assert_eq!(
        outline(&searched),
        [
            "Solution 'SampleSolution' (3 of 3 projects)",
            "  Sample.Library",
            "    [Order]Notes",
            "      More",
            "        Deep",
            "          [Order].txt",
            "    [Order]s",
            "      [Order].cs",
        ]
    );
    let full_tree = searched.tree();
    let query = SearchQuery::parse("ordernotes").expect("the text is not only white space");
    let mut folder_only = SearchedTree::new(Arc::clone(full_tree), query);
    folder_only.advance(full_tree.node_count());
    let folder = folder_only.first_match().expect("the folder matches");
    assert!(folder_only.children(folder).is_empty(), "a matching folder brings none of its children along");
    assert!(full_tree.node(folder).is_some_and(|node| !node.children().is_empty()), "though it has some");
}

/// Covers SESEARCH-042: a nested file is shown below the file it nests under, whether that matches or not.
#[test]
fn children_when_a_nested_file_matches_should_show_it_below_the_file_it_nests_under() {
    // Arrange
    let cases = [
        ("the parent does not match", "development", "    appsettings.json", "      appsettings.[Development].json"),
        ("the parent matches too", "appsettings", "    [appsettings].json", "      [appsettings].Development.json"),
    ];

    for (case, text, parent, nested) in cases {
        // Act
        let searched = searched(SampleSolutionLoad::new().tree(), text);

        // Assert
        assert_eq!(outline(&searched).get(2..), Some([parent.to_owned(), nested.to_owned()].as_slice()), "case: {case}");
    }
}

/// Covers SESEARCH-044: a node found by separate words is a match without a highlight, and a parent is not a match.
#[test]
fn highlights_when_a_node_was_found_by_words_should_be_empty_and_absent_for_a_node_that_does_not_match() {
    // Arrange
    let tree = SampleSolutionLoad::new().tree();

    // Act
    let searched = searched(tree, "order customer");

    // Assert
    assert_eq!(outline(&searched), ["Solution 'SampleSolution' (3 of 3 projects)", "  Sample.App", "    Models", "      CustomerOrder.cs (match)"]);
}

/// Covers SESEARCH-045: with no matches nothing is shown, not even the solution.
#[test]
fn advance_when_nothing_matches_should_finish_with_an_empty_tree() {
    // Arrange
    let cases = [("a name no node has", "invoice"), ("the extension of project files", "csproj"), ("a file outside the project", "outside.txt")];

    for (case, text) in cases {
        // Act
        let searched = searched(SampleSolutionLoad::new().tree(), text);

        // Assert
        let root = searched.tree().root();
        assert_eq!((searched.match_count(), searched.first_match()), (0, None), "case: {case}");
        assert!(!searched.contains(root) && searched.children(root).is_empty(), "case: {case}");
    }
}

/// Covers SESEARCH-066 and SESEARCH-067: a search goes on in steps, so it can be left at any step, and each step keeps what is found already and adds the
/// new matches at their places in the tree.
#[test]
fn advance_when_called_in_small_steps_should_add_matches_at_their_places_until_it_finishes() {
    // Arrange
    let tree = Arc::new(SampleSolutionLoad::new().tree());
    let query = SearchQuery::parse("customer").expect("the text is not only white space");
    let mut searched = SearchedTree::new(Arc::clone(&tree), query);
    let order = nodes_in_order(&tree);
    let before = (searched.is_finished(), searched.match_count());
    let mut steps = 0;
    let mut shown_before: Vec<NodeId> = Vec::new();
    let mut match_counts = Vec::new();

    while !searched.is_finished() {
        // Act
        searched.advance(1);

        // Assert
        steps += 1;
        assert!(steps <= tree.node_count(), "each step examines a node");
        let shown: Vec<NodeId> = order.iter().copied().filter(|node_id| searched.contains(*node_id)).collect();
        assert!(shown_before.iter().all(|node_id| shown.contains(node_id)), "step {steps}: nothing found before is taken away");
        assert_eq!(outline(&searched).len(), shown.len(), "step {steps}: every node shown is below a parent that is shown");
        let children_follow_the_tree = shown.iter().all(|node_id| {
            let children = tree.node(*node_id).map_or(&[][..], SolutionNode::children);
            let expected: Vec<NodeId> = children.iter().copied().filter(|child| shown.contains(child)).collect();
            searched.children(*node_id) == expected
        });
        assert!(children_follow_the_tree, "step {steps}: the children are in the tree's order");
        shown_before = shown;
        match_counts.push(searched.match_count());
    }
    assert_eq!(before, (false, 0), "creating a search examines nothing");
    assert!(steps > 1 && match_counts.is_sorted(), "matches come in parts: {match_counts:?}");
    assert!(match_counts.iter().any(|count| (1..7).contains(count)), "some are known before the search finishes: {match_counts:?}");
    assert_eq!(match_counts.last(), Some(&7));
}

#[test]
fn advance_when_the_search_has_finished_should_change_nothing() {
    // Arrange
    let mut searched = searched(SampleSolutionLoad::new().tree(), "customer");
    let finished = outline(&searched);

    // Act
    searched.advance(usize::MAX);

    // Assert
    assert!(searched.is_finished());
    assert_eq!(outline(&searched), finished);
    assert_eq!(searched.match_count(), 7);
}

/// Covers GITLINK-024: a search limited to a set of nodes examines those nodes alone, and skips everything below a node that is not among them.
#[test]
fn advance_when_limited_to_some_nodes_should_search_only_them_and_nothing_below_the_others() {
    // Arrange
    let tree = Arc::new(SampleSolutionLoad::new().tree());
    let find = |text: &str| {
        nodes_in_order(&tree).into_iter().find(|node_id| tree.node(*node_id).is_some_and(|node| node.text() == text)).expect("the sample tree has the node")
    };
    let included: HashSet<NodeId> =
        [tree.root(), find("Sample.App"), find("Models"), find("CustomerOrder.cs"), find("Big Customer Notes.txt")].into_iter().collect();
    let query = SearchQuery::parse("customer").expect("the text is not only white space");

    // Act
    let mut searched = SearchedTree::within(Arc::clone(&tree), query, Arc::new(included));
    searched.advance(tree.node_count());

    // Assert
    assert_eq!(outline(&searched), ["Solution 'SampleSolution' (3 of 3 projects)", "  Sample.App", "    Models", "      [Customer]Order.cs",]);
    assert_eq!(searched.match_count(), 1, "a node below one that is not included is not searched");
}

/// Covers SESEARCH-057: projects that are still loading are matched by the text of their rows.
#[test]
fn advance_when_projects_are_still_loading_should_match_the_texts_of_their_rows() {
    // Arrange
    let tree = SampleSolutionLoad::new().tree_with_files("Sample.App", &["Customer.cs"]);

    // Act
    let searched = searched(tree, "sample.library");

    // Assert
    let lines = outline(&searched);
    assert!(lines.contains(&"  [Sample.Library]".to_owned()) && lines.contains(&"  [Sample.Library].Tests".to_owned()), "{lines:?}");
}

/// Covers SESEARCH-069: there is no limit on the number of matches.
#[test]
fn advance_when_very_many_nodes_match_should_show_them_all() {
    // Arrange
    const FILE_COUNT: usize = 20_000;
    let names: Vec<String> = (0..FILE_COUNT).map(|index| format!("Folder{:03}/Invoice{index:05}.cs", index % 200)).collect();
    let files: Vec<&str> = names.iter().map(String::as_str).collect();
    let tree = SampleSolutionLoad::new().tree_with_files("Sample.Library", &files);

    // Act
    let searched = searched(tree, "invoice");

    // Assert
    assert_eq!(searched.match_count(), FILE_COUNT);
    assert_eq!(outline(&searched).len(), FILE_COUNT + 200 + 2, "the files, their folders, the project and the solution");
}
