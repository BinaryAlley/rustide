//! Unit tests for [`CoverageRows`].

use std::path::Path;

use rustide_user_interface::{ColumnSorting, ListRows as _, SortDirection};

use crate::{
    coverage_columns::LINE_COVERAGE,
    coverage_results::CoverageResults,
    coverage_rows::{CoverageRows, FileMarks, row_key},
    sample_results::sample_results,
    table_choices::{CoverageGrouping, GroupName, HiddenKinds, TableChoices},
};

/// Returns two assemblies: `Shop.Core` with three classes, two of which share a file, and `Shop.Tests` with one.
fn shop() -> CoverageResults {
    sample_results(&[
        (("Shop.Core", "Shop.Core.Cart", "/Shop/Cart.cs"), &[1, 0], None),
        (("Shop.Core", "Shop.Core.Import.Reader", "/Shop/Reader.cs"), &[0, 0], None),
        (("Shop.Core", "Shop.Core.CartLine", "/Shop/Cart.cs"), &[1, 1], None),
        (("Shop.Tests", "CartTests", "/Shop/CartTests.cs"), &[3], None),
    ])
}

/// Returns the choices with everything unfolded.
fn unfolded() -> TableChoices {
    let mut choices = TableChoices::default();
    choices.folding.set_all(false);
    choices
}

/// Returns the names in the rows for `choices`, each behind as many dots as it stands far in.
fn names(results: &CoverageResults, choices: &TableChoices, files: &FileMarks) -> Vec<String> {
    let rows = CoverageRows::new(results, choices, files);
    (0..rows.row_count()).filter_map(|position| rows.row(position)).map(|row| format!("{}{}", ".".repeat(row.level), row.name)).collect()
}

/// Covers COVERAGE-054: several assemblies are folded at first, and a single one is not.
#[test]
fn new_when_nothing_was_folded_should_fold_only_several_assemblies() {
    // Arrange
    let single = sample_results(&[(("Shop.Core", "Shop.Core.Cart", "/Shop/Cart.cs"), &[1], None)]);

    // Act
    let shown = [shop(), single].map(|results| names(&results, &TableChoices::default(), &FileMarks::default()));

    // Assert
    assert_eq!(shown, [vec!["Shop.Core", "Shop.Tests"], vec!["Shop.Core", ".Shop.Core.Cart"]]);
}

/// Covers COVERAGE-054: each step of the grouping has its groups.
#[test]
fn new_when_grouped_should_have_the_groups_of_the_step() {
    // Arrange
    let grouped = |grouping| names(&shop(), &TableChoices { grouping, ..unfolded() }, &FileMarks::default());

    // Act
    let [all, assembly, namespace] = [CoverageGrouping::All, CoverageGrouping::Assembly, CoverageGrouping::Namespace(3)].map(grouped);

    // Assert
    assert_eq!(all, ["All", ".CartTests", ".Shop.Core.Cart", ".Shop.Core.CartLine", ".Shop.Core.Import.Reader"]);
    assert_eq!(assembly, ["Shop.Core", ".Shop.Core.Cart", ".Shop.Core.CartLine", ".Shop.Core.Import.Reader", "Shop.Tests", ".CartTests"]);
    let expected = [
        "Shop.Core",
        ".Shop.Core",
        "..Shop.Core.Cart",
        "..Shop.Core.CartLine",
        ".Shop.Core.Import",
        "..Shop.Core.Import.Reader",
        "Shop.Tests",
        ".(no namespace)",
        "..CartTests",
    ];
    assert_eq!(namespace, expected);
}

/// Covers COVERAGE-054: the numbers of a group are those of the classes that the filter leaves, and a file counts once in its lines.
#[test]
fn new_when_filtered_should_count_only_what_is_left() {
    // Arrange
    let numbers = |filter: &str| {
        let choices = TableChoices { filter: filter.to_owned(), ..TableChoices::default() };
        let rows = CoverageRows::new(&shop(), &choices, &FileMarks::default());
        (rows.row_count(), rows.row(0).map(|row| (row.numbers.covered_lines, row.numbers.coverable_lines, row.numbers.total_lines)))
    };

    // Act
    let [everything, carts, core, nothing] = ["", "cart", "core.cart", "basket"].map(numbers);

    // Assert
    assert_eq!(everything, (2, Some((3, 6, 20))));
    assert_eq!(carts, (2, Some((3, 4, 10))));
    assert_eq!(core, (1, Some((3, 4, 10))));
    assert_eq!(nothing, (0, None));
}

/// Covers COVERAGE-058: what a setting hides is counted, and a group without a shown class is gone.
#[test]
fn new_when_kinds_are_hidden_should_count_them() {
    // Arrange
    let choices = TableChoices { hidden: HiddenKinds { not_coverable: true, uncovered: true, fully_covered: true }, ..unfolded() };

    // Act
    let rows = CoverageRows::new(&shop(), &choices, &FileMarks::default());

    // Assert
    assert_eq!(names(&shop(), &choices, &FileMarks::default()), ["Shop.Core", ".Shop.Core.Cart"]);
    assert_eq!(rows.hidden_count(), 3);
}

/// Covers COVERAGE-053: a column sorts the groups and the classes in each of them.
#[test]
fn new_when_sorted_should_sort_groups_and_classes() {
    // Arrange
    let sorted = |direction| TableChoices { sorting: ColumnSorting { column: LINE_COVERAGE, direction }, ..unfolded() };

    // Act
    let [up, down] = [SortDirection::Up, SortDirection::Down].map(|direction| names(&shop(), &sorted(direction), &FileMarks::default()));

    // Assert
    assert_eq!(up, ["Shop.Core", ".Shop.Core.Import.Reader", ".Shop.Core.Cart", ".Shop.Core.CartLine", "Shop.Tests", ".CartTests"]);
    assert_eq!(down, ["Shop.Tests", ".CartTests", "Shop.Core", ".Shop.Core.CartLine", ".Shop.Core.Cart", ".Shop.Core.Import.Reader"]);
}

/// Covers COVERAGE-120: a class in a closed file is in no row and no number.
#[test]
fn new_when_a_file_is_closed_should_tell_nothing_of_its_classes() {
    // Arrange
    let files = FileMarks { closed: [0].into_iter().collect(), ..FileMarks::default() };

    // Act
    let rows = CoverageRows::new(&shop(), &unfolded(), &files);

    // Assert
    assert_eq!(names(&shop(), &unfolded(), &files), ["Shop.Core", ".Shop.Core.Import.Reader", "Shop.Tests", ".CartTests"]);
    assert_eq!(rows.row(0).map(|row| (row.numbers.coverable_lines, row.numbers.total_lines)), Some((2, 10)));
}

/// Covers COVERAGE-041: a class knows that one of its files is another one now.
#[test]
fn new_when_a_file_has_changed_should_mark_its_classes() {
    // Arrange
    let mut files = FileMarks::default();
    files.changed.insert(Path::new("/Shop/Reader.cs"), ());

    // Act
    let rows = CoverageRows::new(&shop(), &unfolded(), &files);

    // Assert
    let marked: Vec<&str> =
        (0..rows.row_count()).filter_map(|position| rows.row(position)).filter(|row| row.is_file_changed).map(|row| row.name.as_str()).collect();
    assert_eq!(marked, ["Shop.Core.Import.Reader"]);
}

/// Covers COVERAGE-054: a row is known by its names, so it is the same row in the next run.
#[test]
fn row_of_when_asked_by_the_names_should_find_the_row() {
    // Arrange
    let rows = CoverageRows::new(&shop(), &unfolded(), &FileMarks::default());
    let group = GroupName { assembly: "Shop.Core".to_owned(), namespace: None };

    // Act
    let [found_group, found_class, unknown] = [None, Some("Shop.Core.Cart"), Some("Shop.Core.Basket")].map(|class| rows.row_of(row_key(&group, class)));

    // Assert
    assert_eq!(found_group.map(|row| row.name.as_str()), Some("Shop.Core"));
    assert_eq!(found_class.and_then(|row| row.class.as_deref()), Some("Shop.Core.Cart"));
    assert_eq!(unknown, None);
}

/// Covers COVERAGE-054, COVERAGE-120: what is folded at first goes by the assemblies that may be told of, so that nobody learns from it that there are more.
#[test]
fn new_when_only_one_assembly_may_be_told_of_should_not_fold_it() {
    // Arrange
    let results = shop();
    let number = (0_u32..).zip(results.files()).find(|(_, file)| file.path.ends_with("CartTests.cs")).map(|(number, _)| number).expect("the file is there");
    let files = FileMarks { closed: [number].into_iter().collect(), ..FileMarks::default() };

    // Act
    let told = names(&results, &TableChoices::default(), &files);

    // Assert
    assert_eq!(told, ["Shop.Core", ".Shop.Core.Cart", ".Shop.Core.CartLine", ".Shop.Core.Import.Reader"]);
}
