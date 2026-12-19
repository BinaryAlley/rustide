//! Unit tests for the tree of the options window: the cases that the tests of the window itself do not reach.

use gpui::TestAppContext;

use super::*;
use crate::{GroupPlace, OptionsPage, OptionsText, register_options_entry, register_options_page};

/// Returns the entry `id`, named like the last part of its identifier, in `parent` at `place`.
fn entry(id: &'static str, parent: Option<&'static str>, place: Option<u32>) -> OptionsEntry {
    OptionsEntry { id, name: id.rsplit('.').next().unwrap_or(id), parent, place: place.map(GroupPlace::new), search_words: &[] }
}

/// Returns the tree with `entries` announced and a page of text for each of `pages`.
fn tree(entries: Vec<OptionsEntry>, pages: &[&'static str]) -> OptionsTree {
    TestAppContext::single().update(|app| {
        for announced in entries {
            register_options_entry(app, announced).expect("an entry can always be announced");
        }
        for id in pages {
            let contents = vec![OptionsItem::Text(OptionsText::Fixed("Information"))];
            register_options_page(app, OptionsPage { entry: entry(id, None, None), contents }).expect("no page has the entry yet");
        }
        OptionsTree::of(app)
    })
}

/// Returns the identifiers of `nodes`.
fn ids<'node>(nodes: impl IntoIterator<Item = &'node OptionsNode>) -> Vec<&'static str> {
    nodes.into_iter().map(|node| node.id).collect()
}

#[test]
fn of_when_entries_are_inside_each_other_should_leave_them_out() {
    // Arrange
    let entries = vec![entry("a", Some("b"), None), entry("b", Some("a"), None), entry("self", Some("self"), None), entry("root", None, None)];

    // Act
    let found = tree(entries, &[]);

    // Assert
    assert_eq!(ids(found.nodes()), ["root"]);
}

#[test]
fn of_when_nothing_is_registered_should_be_empty() {
    // Act
    let found = tree(Vec::new(), &[]);

    // Assert
    assert_eq!((found.nodes().len(), found.first_page(), found.find("a"), found.page_of("a")), (0, None, None, None));
    assert_eq!(found.ancestors("a"), Vec::<&str>::new());
}

#[test]
fn of_when_places_are_equal_should_order_by_identifier() {
    // Arrange
    let entries = vec![entry("b", None, Some(1)), entry("c", None, Some(0)), entry("a", None, Some(1))];

    // Act
    let found = tree(entries, &[]);

    // Assert
    assert_eq!(ids(found.nodes()), ["c", "a", "b"]);
}

#[test]
fn of_when_a_deep_page_works_should_mark_only_what_holds_it_as_implemented() {
    // Arrange
    let names = ["a", "a.b", "a.b.c", "a.d", "e", "e.f"];
    let entries = names.into_iter().map(|id| entry(id, id.rsplit_once('.').map(|(parent, _)| parent), None)).collect();

    // Act
    let found = tree(entries, &["a.b.c"]);

    // Assert
    assert_eq!(ids(found.nodes().iter().filter(|node| node.is_implemented)), ["a", "a.b", "a.b.c"]);
    assert_eq!(found.page_of("a").map(|node| node.id), Some("a.b.c"), "the first page, however deep");
    assert_eq!(found.page_of("e").map(|node| node.id), Some("e"), "a red section shows itself");
    assert_eq!(found.ancestors("a.b.c"), ["a.b", "a"]);
}

#[test]
fn rows_when_an_inner_entry_is_expanded_in_a_collapsed_one_should_hide_both() {
    // Arrange
    let names = ["a", "a.b", "a.b.c", "d"];
    let found = tree(names.into_iter().map(|id| entry(id, id.rsplit_once('.').map(|(parent, _)| parent), None)).collect(), &[]);

    // Act
    let shown = [BTreeSet::from(["a.b"]), BTreeSet::from(["a"]), BTreeSet::from(["a", "a.b"])].map(|expanded| ids(found.rows(&expanded)));

    // Assert
    assert_eq!(shown, [vec!["a", "d"], vec!["a", "a.b", "d"], names.to_vec()]);
}
