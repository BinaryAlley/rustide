//! Unit tests for the texts of the window "Code Coverage".

use crate::{
    coverage_rows::FileMarks,
    risk_hotspots::{HotspotChoices, HotspotCount, HotspotLimits, HotspotRows},
    sample_results::sample_results,
    shown_view::ShownView,
    window_controls::{classes_message, hotspots_message, notice_of},
};

/// The limits of the settings at first.
const LIMITS: HotspotLimits = HotspotLimits { cyclomatic: 30, crap: 15, npath: 200 };

/// Returns the hotspots of `count` methods with the cyclomatic complexity `cyclomatic`, of which ten are listed at most.
fn hotspots(count: usize, cyclomatic: Option<u32>) -> HotspotRows {
    let member = (("Shop.Core", "Shop.Core.Cart", "/Shop/Cart.cs"), [1_i64].as_slice(), cyclomatic.map(|number| (number, 1)));
    let choices = HotspotChoices { limits: LIMITS, count: HotspotCount::Ten, ..HotspotChoices::default() };
    HotspotRows::new(&sample_results(&vec![member; count]), &choices, &FileMarks::default())
}

/// Covers COVERAGE-058, COVERAGE-070: the window says what the chosen view leaves out, and nothing when it leaves out nothing.
#[test]
fn notice_of_when_a_view_leaves_something_out_should_say_how_much() {
    // Arrange
    let many = hotspots(12, Some(40));

    // Act
    let notices = [(ShownView::Coverage, 1), (ShownView::Coverage, 1500), (ShownView::RiskHotspots, 3), (ShownView::Summary, 3), (ShownView::Coverage, 0)]
        .map(|(view, hidden)| notice_of(None, view, hidden, &many));

    // Assert
    let [one, several, methods, summary, nothing] = notices.each_ref().map(Option::as_deref);
    assert!(one.is_some_and(|text| text.starts_with("1 class is hidden")), "{one:?}");
    assert!(several.is_some_and(|text| text.starts_with("1,500 classes are hidden")), "{several:?}");
    assert!(methods.is_some_and(|text| text.starts_with("10 of 12 methods")), "{methods:?}");
    assert_eq!((summary, nothing), (None, None));
}

/// Covers COVERAGE-003, COVERAGE-050: why the last run gave no coverage stands first, in every view.
#[test]
fn notice_of_when_the_last_run_gave_nothing_should_say_why_first() {
    // Act
    let notices = ShownView::ALL.map(|view| notice_of(Some("It was cancelled.".to_owned()), view, 2, &HotspotRows::default()));

    // Assert
    assert!(notices.iter().all(|text| text.as_ref().is_some_and(|sentence| sentence.starts_with("It was cancelled."))), "{notices:?}");
}

/// Covers COVERAGE-071, COVERAGE-072: without a method the list names the limits, or says that there are no measures.
#[test]
fn hotspots_message_when_nothing_is_listed_should_say_why() {
    // Act
    let messages = [hotspots(1, Some(2)), hotspots(1, None), hotspots(1, Some(40))].map(|rows| hotspots_message(&rows, false));

    // Assert
    let [harmless, unmeasured, listed] = messages.each_ref().map(Option::as_deref);
    assert!(harmless.is_some_and(|text| ["30", "15", "200"].iter().all(|limit| text.contains(limit))), "{harmless:?}");
    assert!(unmeasured.is_some_and(|text| text.contains("branches")), "{unmeasured:?}");
    assert_eq!(listed, None);
}

/// Covers COVERAGE-054, COVERAGE-058: an empty table says whether the filter or the options are the reason.
#[test]
fn classes_message_when_the_table_is_empty_should_name_the_reason() {
    // Act
    let messages = [("", 0), ("cart", 0), ("cart", 4)].map(|(filter, hidden)| classes_message(filter, hidden));

    // Assert
    let [none, filtered, hidden] = &messages;
    assert!(none != filtered && filtered != hidden && none != hidden, "{messages:?}");
}
