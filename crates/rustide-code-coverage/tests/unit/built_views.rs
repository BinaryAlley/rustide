//! Unit tests for [`BuiltTable`].

use std::collections::HashSet;

use super::BuiltTable;
use crate::{coverage_results::CoverageResults, coverage_rows::FileMarks, sample_results::sample_results, table_choices::TableChoices};

/// Returns two assemblies: `Shop.Core` with two classes and `Shop.Tests` with one, each class in a file of its own.
fn shop() -> CoverageResults {
    sample_results(&[
        (("Shop.Core", "Shop.Core.Cart", "/Shop/Cart.cs"), &[1, 0], None),
        (("Shop.Core", "Shop.Core.Reader", "/Shop/Reader.cs"), &[0, 0], None),
        (("Shop.Tests", "CartTests", "/Shop/CartTests.cs"), &[3], None),
    ])
}

/// Returns the names of the classes at the places of `table`.
fn names_at_places(results: &CoverageResults, table: &BuiltTable) -> Vec<String> {
    let class_at = |(assembly, class): &(usize, usize)| results.assemblies().get(*assembly)?.classes.get(*class).map(|found| found.name.clone());
    table.places.iter().filter_map(class_at).collect()
}

/// Covers COVERAGE-120: the places lead to every class in the order of the results, whatever the window hides, and to none in a closed file.
#[test]
fn new_when_a_file_is_closed_should_have_the_places_of_the_other_classes() {
    // Arrange
    let results = shop();
    let all: Vec<String> = results.assemblies().iter().flat_map(|assembly| &assembly.classes).map(|class| class.name.clone()).collect();
    let number = (0..).zip(results.files()).find(|(_, file)| file.path.ends_with("Reader.cs")).map(|(number, _)| number).expect("the file is there");
    let filtered = TableChoices { filter: "nothing has this name".to_owned(), ..TableChoices::default() };

    // Act
    let open = BuiltTable::new(&results, &filtered, &FileMarks::default());
    let closed = BuiltTable::new(&results, &filtered, &FileMarks { closed: HashSet::from([number]), ..FileMarks::default() });

    // Assert
    assert_eq!(names_at_places(&results, &open), all);
    let others: Vec<String> = all.iter().filter(|name| !name.contains("Reader")).cloned().collect();
    assert_eq!(names_at_places(&results, &closed), others);
    assert_eq!((all.len(), others.len()), (3, 2));
}
