//! Unit tests for [`search_names`].

use std::{path::PathBuf, sync::Arc};

use gpui::TestAppContext;
use parking_lot::Mutex;
use rustide_host_protocol::{CompletionEntryKind, Declaration, DeclaringFile};
use rustide_user_interface::FileAccess;
use rustide_workspace::fixtures::SampleSolutionLoad;

use super::{FoundRows, NameSources, search_names};
use crate::{
    MAXIMUM_ROW_COUNT,
    declaration_index::DeclarationIndex,
    search_place::{SearchPlace, SearchReach},
    solution_files::SolutionFiles,
    typed_query::TypedQuery,
};

/// The project whose files the tests look in.
const PROJECT: &str = "Sample.Library";

/// Returns a place to search in a solution.
type PlaceIn = fn(&SampleSolutionLoad) -> SearchPlace;

/// Returns a declaration called `name` in `container`.
fn declaration(name: &str, container: &str, icon: CompletionEntryKind) -> Declaration {
    Declaration { name: name.to_owned(), signature: String::new(), container: container.to_owned(), icon, line: 3, column: 14 }
}

/// Returns what a solution with the files `Basket.cs` and `Order.cs` gives, where the first declares a class, its constructor and a method.
fn sources(place: impl FnOnce(&SampleSolutionLoad) -> SearchPlace) -> NameSources {
    let load = SampleSolutionLoad::new();
    let declarations = DeclarationIndex::default();
    let mut add = declaration("Add", "Basket", CompletionEntryKind::Method);
    add.signature = "(string, int)".to_owned();
    let path = load.project_file(PROJECT, "Basket.cs");
    declarations.take(vec![DeclaringFile {
        path: path.display().to_string(),
        declarations: vec![declaration("Basket", "", CompletionEntryKind::Class), declaration("Basket", "Basket", CompletionEntryKind::Method), add],
    }]);
    NameSources {
        files: Arc::new(SolutionFiles::of(&load.tree_with_files(PROJECT, &["Order.cs", "Basket.cs"]))),
        declarations: Arc::new(declarations),
        active_document: Some(path),
        reach: SearchReach { place: place(&load), access: TestAppContext::single().update(|app| FileAccess::now(app)) },
    }
}

/// Searches for `typed` in `sources`.
fn search(typed: &str, sources: NameSources) -> FoundRows {
    let context = TestAppContext::single();
    let executor = context.executor();
    let found = Arc::new(Mutex::new(None));
    let (kept, query) = (Arc::clone(&found), TypedQuery::of(typed));
    let searching = search_names(query, sources, executor.clone());
    executor.spawn(async move { *kept.lock() = Some(searching.await) }).detach();
    context.run_until_parked();
    let rows = found.lock().take();
    rows.expect("the search ends")
}

/// Returns the kind and the title of each row for `typed`.
fn told(typed: &str) -> Vec<(&'static str, String)> {
    search(typed, sources(|_| SearchPlace::Solution)).rows.iter().map(|row| (row.kind.name(), row.title.clone())).collect()
}

/// Covers GOTOALL-010: for the same quality of match types come first, then members, then files.
#[test]
fn search_names_when_all_kinds_match_should_order_them() {
    // Act
    let found = told("basket");

    // Assert
    assert_eq!(found, [("type", "Basket".to_owned()), ("member", "Basket".to_owned()), ("file", "Basket.cs".to_owned())]);
}

/// Covers GOTOALL-006 and GOTOALL-009.
#[test]
fn search_names_when_a_filter_is_on_should_find_only_its_kind() {
    let cases: [(&str, &[(&str, &str)]); 5] = [
        ("f:basket", &[("file", "Basket.cs")]),
        ("t:basket", &[("type", "Basket")]),
        ("m:basket", &[("member", "Basket")]),
        ("Basket.Add", &[("member", "Add(string, int)")]),
        ("t:add", &[]),
    ];
    for (typed, expected) in cases {
        // Act
        let found = told(typed);

        // Assert
        assert_eq!(found, expected.iter().map(|(kind, title)| (*kind, (*title).to_owned())).collect::<Vec<_>>(), "{typed}");
    }
}

/// Covers GOTOALL-011: what the lines of a row say.
#[test]
fn search_names_when_a_member_is_found_should_tell_its_container_its_project_and_its_file() {
    // Act
    let found = search("Basket.Add", sources(|_| SearchPlace::Solution));

    // Assert
    let row = found.rows.first().expect("the method is found");
    let access = TestAppContext::single().update(|app| FileAccess::now(app));
    assert_eq!((row.detail.as_str(), row.place.text(&access)), ("Basket.cs", format!("in Basket (project {PROJECT})")));
    assert_eq!(row.position.map(|place| (place.line, place.column)), Some((3, Some(14))));
}

/// Covers GOTOALL-009: `:20`, `basket:20` and `basket(12,5)`.
#[test]
fn search_names_when_the_text_names_a_line_should_find_files_at_that_line() {
    for (typed, detail) in [(":20", "ln 20"), ("basket:20", "ln 20"), ("basket(12,5)", "ln 12, ch 5")] {
        // Act
        let found = search(typed, sources(|_| SearchPlace::Solution));

        // Assert
        let rows: Vec<_> = found.rows.iter().map(|row| (row.title.as_str(), row.detail.as_str())).collect();
        assert_eq!(rows, [("Basket.cs", detail)], "{typed}");
    }
}

/// Covers GOTOALL-007.
#[test]
fn search_names_when_the_scope_is_smaller_should_find_only_what_is_in_it() {
    let places: [(PlaceIn, usize); 5] = [
        (|load| SearchPlace::Project(load.project_path(PROJECT)), 3),
        (|load| SearchPlace::Project(load.project_path("Sample.App")), 0),
        (|load| SearchPlace::Document(load.project_file(PROJECT, "Basket.cs")), 3),
        (|load| SearchPlace::Document(load.project_file(PROJECT, "Order.cs")), 0),
        (|_| SearchPlace::Nothing, 0),
    ];
    for (place, count) in places {
        // Arrange
        let sources = sources(place);
        let place_name = format!("{:?}", sources.reach.place);

        // Act
        let found = search("basket", sources);

        // Assert
        assert_eq!(found.rows.len(), count, "{place_name}");
    }
}

/// Covers the edge case "very many results" of the spec: the best ones are kept, wherever they stood.
#[test]
fn search_names_when_very_many_names_match_should_keep_the_best() {
    // Arrange
    let mut sources = sources(|_| SearchPlace::Solution);
    let file = |number: usize| DeclaringFile {
        path: PathBuf::from(format!("many/{number}.cs")).display().to_string(),
        declarations: vec![declaration(&format!("Needle{number}"), "", CompletionEntryKind::Class)],
    };
    let mut files: Vec<DeclaringFile> = (0..MAXIMUM_ROW_COUNT * 6).map(file).collect();
    files.push(DeclaringFile { path: "many/last.cs".to_owned(), declarations: vec![declaration("Needle", "", CompletionEntryKind::Class)] });
    let declarations = DeclarationIndex::default();
    declarations.take(files);
    sources.declarations = Arc::new(declarations);

    // Act
    let found = search("needle", sources);

    // Assert
    assert_eq!((found.rows.len(), found.has_more), (MAXIMUM_ROW_COUNT, true));
    assert_eq!(found.rows.first().map(|row| row.title.as_str()), Some("Needle"));
}
