//! Unit tests for [`HotspotRows`].

use rustide_user_interface::ListRows as _;

use crate::{
    class_names::method_name,
    coverage_results::CoverageResults,
    coverage_rows::FileMarks,
    risk_hotspots::{HotspotChoices, HotspotCount, HotspotLimits, HotspotRows, hotspot_key, score_text},
    sample_results::sample_results,
};

/// The limits of the settings at first.
const LIMITS: HotspotLimits = HotspotLimits { cyclomatic: 30, crap: 15, npath: 200 };

/// Returns methods of which the second is four times over a limit, the third twice, and the first and the last over none.
fn shop() -> CoverageResults {
    sample_results(&[
        (("Shop.Core", "Shop.Core.Cart", "/Shop/Cart.cs"), &[1], Some((2, 2))),
        (("Shop.Core", "Shop.Core.Cart", "/Shop/Cart.cs"), &[1], Some((10, 800))),
        (("Shop.Tests", "Shop.Tests.CartTests", "/Shop/CartTests.cs"), &[1], Some((30, 8))),
        (("Shop.Tests", "Shop.Tests.CartTests", "/Shop/CartTests.cs"), &[1], Some((15, 200))),
    ])
}

/// Returns the methods of `rows`, by the names of the source.
fn names(rows: &HotspotRows) -> Vec<String> {
    rows.hotspots().iter().map(|hotspot| method_name(&hotspot.member)).collect()
}

/// Covers COVERAGE-070, COVERAGE-071: only what is over a limit is listed, and what is over its limit by the greatest factor comes first.
#[test]
fn new_when_methods_are_over_a_limit_should_list_the_worst_first() {
    // Act
    let rows = HotspotRows::new(&shop(), &HotspotChoices { limits: LIMITS, ..HotspotChoices::default() }, &FileMarks::default());

    // Assert
    assert_eq!(names(&rows), ["Run1()", "Run2()"]);
    assert_eq!((rows.found_count(), rows.has_measures()), (2, true));
}

/// Covers COVERAGE-070, COVERAGE-120: the assembly, the filter and closed files narrow the list.
#[test]
fn new_when_narrowed_should_list_only_what_fits() {
    // Arrange
    let choices = |assembly: Option<&str>, filter: &str| HotspotChoices {
        limits: LIMITS,
        assembly: assembly.map(str::to_owned),
        filter: filter.to_owned(),
        ..HotspotChoices::default()
    };
    let closed = FileMarks { closed: [0].into_iter().collect(), ..FileMarks::default() };

    // Act
    let of_tests = HotspotRows::new(&shop(), &choices(Some("Shop.Tests"), ""), &FileMarks::default());
    let filtered = HotspotRows::new(&shop(), &choices(None, "run1"), &FileMarks::default());
    let told = HotspotRows::new(&shop(), &choices(None, ""), &closed);

    // Assert
    assert_eq!([names(&of_tests), names(&filtered), names(&told)], [["Run2()"], ["Run1()"], ["Run2()"]]);
}

/// Covers COVERAGE-070: a list that is cut knows how many methods there are.
#[test]
fn new_when_there_are_more_than_are_listed_should_know_how_many() {
    // Arrange
    let members: Vec<_> = (0..12).map(|_| (("Shop.Core", "Shop.Core.Cart", "/Shop/Cart.cs"), [1_i64].as_slice(), Some((40, 1)))).collect();
    let choices = HotspotChoices { limits: LIMITS, count: HotspotCount::Ten, ..HotspotChoices::default() };

    // Act
    let rows = HotspotRows::new(&sample_results(&members), &choices, &FileMarks::default());

    // Assert
    assert_eq!((rows.row_count(), rows.found_count()), (10, 12));
}

/// Covers COVERAGE-071: results that do not say where branches begin have no measures.
#[test]
fn new_when_the_results_have_no_measures_should_say_so() {
    // Arrange
    let results = sample_results(&[(("Shop.Core", "Shop.Core.Cart", "/Shop/Cart.cs"), &[0], None)]);

    // Act
    let rows = HotspotRows::new(&results, &HotspotChoices::default(), &FileMarks::default());

    // Assert
    assert_eq!((rows.row_count(), rows.has_measures()), (0, false));
}

/// Covers COVERAGE-122: a method is found by the names that the state has for it.
#[test]
fn hotspot_of_when_asked_by_the_names_should_find_the_method() {
    // Arrange
    let rows = HotspotRows::new(&shop(), &HotspotChoices { limits: LIMITS, ..HotspotChoices::default() }, &FileMarks::default());

    // Act
    let found = rows.hotspot_of(hotspot_key("Shop.Core", "Shop.Core.Cart", "System.Void Shop.Core.Cart::Run1()"));

    // Assert
    assert_eq!(found.map(|hotspot| score_text(hotspot.crap)), Some("10.0".to_owned()));
}

/// Covers COVERAGE-070.
#[test]
fn from_name_when_given_a_count_should_know_the_three_choices() {
    // Act
    let counts = ["10", "100", "all", "12"].map(HotspotCount::from_name);

    // Assert
    assert_eq!(counts, [Some(HotspotCount::Ten), Some(HotspotCount::Hundred), Some(HotspotCount::All), None]);
}
