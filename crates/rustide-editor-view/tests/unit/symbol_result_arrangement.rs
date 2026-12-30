//! Unit tests for [`SymbolResultArrangement`].

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_language::{DescriptionPart, ReferenceKind, ReferencePlace};
use rustide_text::ByteOffset;

use crate::{
    symbol_result_arrangement::{ArrangementRequest, PlacesInScope, SymbolResultArrangement},
    symbol_result_files::SymbolResultFiles,
    symbol_result_grouping::SymbolResultGrouping,
    symbol_result_places::SymbolResultPlaces,
    symbol_results_rows::SymbolResultEntry,
};

/// Returns the places of an example search: each with its project, the number of its definition, its file, its line and its kind.
fn places() -> SymbolResultPlaces {
    let told = [
        ("Orchard.Web", 1, "web/Zebra.cs", 4, ReferenceKind::Read),
        ("Orchard.App (net8.0)", 0, "app/market.cs", 9, ReferenceKind::Constructor),
        ("Orchard.App (net8.0)", 0, "app/Basket.cs", 7, ReferenceKind::Write),
        ("Orchard.App (net8.0)", 1, "app/Basket.cs", 2, ReferenceKind::Other),
        ("Orchard.App (net8.0)", 0, "app/Basket.cs", 3, ReferenceKind::Name),
    ];
    let mut files = SymbolResultFiles::default();
    let entry = |(project, definition, path, line, kind): (&str, u32, &str, u32, ReferenceKind)| {
        let code = vec![DescriptionPart { text: format!("Use{line}();"), classification: None }];
        let place = ReferencePlace {
            definition,
            project: Arc::from(project),
            path: Arc::from(Path::new(path)),
            start_line: line,
            start_column: 100,
            end_line: line,
            end_column: 103,
            kind,
            code,
            name_in_code: ByteOffset::new(0)..ByteOffset::new(3),
        };
        SymbolResultEntry::of_reference(place, files.add(Path::new(path)).0, 0)
    };
    let entries = told.map(entry);
    let mut places = SymbolResultPlaces::default();
    places.push(Arc::from(entries));
    places
}

/// Returns the groups of `arrangement`, each with its id, its level, its first place and how many it has.
fn groups(arrangement: &SymbolResultArrangement) -> Vec<(String, usize, usize, usize)> {
    arrangement.groups().iter().map(|group| (group.id(), group.level, group.first, group.count)).collect()
}

/// Covers FINDREF-007 and FINDREF-017: projects stand by name, definitions by number, and the places by file name, line and column, in the groups that were
/// chosen.
#[test]
fn new_when_a_grouping_is_chosen_should_order_and_group_the_places() {
    let (app, web) = ("Orchard.App (net8.0)", "Orchard.Web");
    let group = |id: String, level: usize, first: usize, count: usize| (id, level, first, count);
    let cases = [
        (
            SymbolResultGrouping::ProjectThenDefinition,
            vec![4, 2, 1, 3, 0],
            vec![
                group(app.to_owned(), 0, 0, 4),
                group(format!("{app} > definition 0"), 1, 0, 3),
                group(format!("{app} > definition 1"), 1, 3, 1),
                group(web.to_owned(), 0, 4, 1),
                group(format!("{web} > definition 1"), 1, 4, 1),
            ],
        ),
        (SymbolResultGrouping::DefinitionOnly, vec![4, 2, 1, 3, 0], vec![group("definition 0".to_owned(), 0, 0, 3), group("definition 1".to_owned(), 0, 3, 2)]),
        (
            SymbolResultGrouping::DefinitionThenProject,
            vec![4, 2, 1, 3, 0],
            vec![
                group("definition 0".to_owned(), 0, 0, 3),
                group(format!("definition 0 > {app}"), 1, 0, 3),
                group("definition 1".to_owned(), 0, 3, 2),
                group(format!("definition 1 > {app}"), 1, 3, 1),
                group(format!("definition 1 > {web}"), 1, 4, 1),
            ],
        ),
        (SymbolResultGrouping::NoGrouping, vec![3, 4, 2, 1, 0], Vec::new()),
        (SymbolResultGrouping::ProjectOnly, vec![3, 4, 2, 1, 0], vec![group(app.to_owned(), 0, 0, 4), group(web.to_owned(), 0, 4, 1)]),
    ];

    for (grouping, expected_order, expected_groups) in cases {
        // Act
        let arrangement = SymbolResultArrangement::new(&places(), &ArrangementRequest { grouping, ..ArrangementRequest::default() });

        // Assert
        assert_eq!(arrangement.order(), expected_order, "{grouping:?}");
        assert_eq!(groups(&arrangement), expected_groups, "{grouping:?}");
        let found: Vec<Option<usize>> = expected_order.iter().map(|index| arrangement.position(*index)).collect();
        assert_eq!(found, (0..5).map(Some).collect::<Vec<_>>(), "{grouping:?}");
    }
}

/// Covers REFHINT-054: below files, which stand by their paths, places stand by line, and one that several projects have stands there once.
#[test]
fn new_when_places_are_listed_by_file_should_have_each_place_once() {
    // Arrange
    let mut twice = places();
    let same: Vec<SymbolResultEntry> = places().iter_from(1).map(|(_, entry)| entry.clone()).collect();
    twice.push(Arc::from(same));
    let request = ArrangementRequest { grouping: SymbolResultGrouping::ByFile, ..ArrangementRequest::default() };

    // Act
    let arrangement = SymbolResultArrangement::new(&twice, &request);

    // Assert
    assert_eq!(arrangement.order(), [3, 4, 2, 1, 0]);
    let group = |id: &str, first: usize, count: usize| (id.to_owned(), 0, first, count);
    assert_eq!(groups(&arrangement), [group("app/Basket.cs", 0, 3), group("app/market.cs", 3, 1), group("web/Zebra.cs", 4, 1)]);
}

/// Covers FINDREF-017 and FINDREF-019: the scope and the text leave only the places that they fit, the text in any column and whatever its capitals.
#[test]
fn new_when_the_places_are_filtered_should_leave_those_that_fit() {
    let project = |name: &str| PlacesInScope::Project(Some(name.to_owned()));
    let cases = [
        ("everything", PlacesInScope::All, "", vec![0, 1, 2, 3, 4]),
        ("a project with a target framework", project("Orchard.App"), "", vec![1, 2, 3, 4]),
        ("a project whose name goes on", project("Orchard"), "", Vec::new()),
        ("no project", PlacesInScope::Project(None), "", Vec::new()),
        ("a file", PlacesInScope::Files(vec![PathBuf::from("app/Basket.cs")]), "", vec![2, 3, 4]),
        ("no file", PlacesInScope::Files(Vec::new()), "", Vec::new()),
        ("the file's name", PlacesInScope::All, "MARK", vec![1]),
        ("the code", PlacesInScope::All, "use7", vec![2]),
        ("the project", PlacesInScope::All, "web", vec![0]),
        ("the kind", PlacesInScope::All, "write", vec![2]),
        ("the column", PlacesInScope::All, "100", vec![0, 1, 2, 3, 4]),
        ("nowhere", PlacesInScope::All, "wardrobe", Vec::new()),
        ("both", project("Orchard.App"), "basket", vec![2, 3, 4]),
    ];

    for (case, scope, text, expected) in cases {
        // Act
        let arrangement = SymbolResultArrangement::new(&places(), &ArrangementRequest { scope, text: text.to_owned(), ..ArrangementRequest::default() });

        // Assert
        let mut shown = arrangement.order().to_vec();
        shown.sort_unstable();
        assert_eq!(shown, expected, "case: {case}");
        assert_eq!(arrangement.widest().is_some(), !expected.is_empty(), "case: {case}");
    }
}

/// Covers FINDREF-022: what a reader is not told leaves the counts, and a group without places that are told goes.
#[test]
fn keeping_when_places_are_left_out_should_count_the_others() {
    // Arrange
    let request = ArrangementRequest { grouping: SymbolResultGrouping::ProjectThenDefinition, ..ArrangementRequest::default() };
    let arrangement = SymbolResultArrangement::new(&places(), &request);

    // Act
    let kept = arrangement.keeping(|index| [1, 4].contains(&index));

    // Assert
    let app = "Orchard.App (net8.0)";
    assert_eq!(kept.order(), [4, 1]);
    assert_eq!(groups(&kept), [(app.to_owned(), 0, 0, 2), (format!("{app} > definition 0"), 1, 0, 2)]);
    assert_eq!((kept.position(1), kept.position(2)), (Some(1), None));
}
