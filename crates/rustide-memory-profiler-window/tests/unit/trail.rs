//! Unit tests for [`Trail`].

use crate::{
    profiler_view::ProfilerView,
    table_kind::TableKind,
    trail::{Trail, TrailDirection},
    trail_block::{Subject, TrailBlock},
};

/// The view that the blocks have at first.
const VIEW: ProfilerView = ProfilerView::Table(TableKind::Programs);

/// Returns a block with the text `text`. What it is about does not matter to the trail.
fn block(text: &str) -> TrailBlock {
    TrailBlock::new(Subject::Programs, text.to_owned(), None, VIEW)
}

/// Returns a trail with the blocks `texts`, each opened from the one before.
fn trail_of(texts: &[&str]) -> Trail {
    let mut trail = Trail::default();
    for text in texts {
        trail.open(trail.present_id(), block(text));
    }
    trail
}

/// Returns the texts of the blocks from top to bottom, and that of the present one.
fn texts(trail: &Trail) -> (Vec<&str>, Option<&str>) {
    (trail.shown().map(|(_, shown)| shown.text.as_str()).collect(), trail.present().map(|shown| shown.text.as_str()))
}

/// Covers MEMPROF-060: the blocks below the present one stay until something else is opened from there.
#[test]
fn open_when_the_user_has_gone_up_should_replace_the_blocks_below() {
    // Arrange
    let mut trail = trail_of(&["snapshot", "type", "object"]);
    let first = trail.shown().next().map(|(id, _)| id).expect("there is a first block");
    trail.go_to(first, None).expect("the block is there");
    let gone_up = (texts(&trail).0.len(), texts(&trail).1.map(str::to_owned));

    // Act
    trail.open(trail.present_id(), block("other type"));

    // Assert
    assert_eq!(gone_up, (3, Some("snapshot".to_owned())));
    assert_eq!(texts(&trail), (vec!["snapshot", "other type"], Some("other type")));
}

/// Covers MEMPROF-060: Back and Forward go through the views, also to blocks that another one has replaced.
#[test]
fn step_when_a_block_was_replaced_should_show_the_trail_as_it_was() {
    // Arrange
    let mut trail = trail_of(&["snapshot", "type"]);
    let first = trail.shown().next().map(|(id, _)| id).expect("there is a first block");
    trail.open(Some(first), block("other type"));

    // Act
    let is_moved = trail.step(TrailDirection::Back);
    let back = texts(&trail);

    // Assert
    assert_eq!((is_moved, back), (true, (vec!["snapshot", "type"], Some("type"))));
    assert!(trail.step(TrailDirection::Forward) && !trail.can_move(TrailDirection::Forward));
    assert_eq!(texts(&trail).1, Some("other type"));
}

/// Covers MEMPROF-060: a block that no view leads to any more is given back, so that its rows can go.
#[test]
fn take_unused_when_the_way_forward_was_cut_should_return_its_blocks() {
    // Arrange
    let mut trail = trail_of(&["snapshot", "type"]);
    trail.step(TrailDirection::Back);
    trail.open(trail.present_id(), block("other type"));

    // Act
    let unused = trail.take_unused();

    // Assert
    assert_eq!(unused.iter().map(|gone| gone.text.as_str()).collect::<Vec<_>>(), ["type"]);
    assert!(trail.take_unused().is_empty());
}

/// Covers MEMPROF-038 and MEMPROF-060: when what is shown is deleted, the view before it that is left comes back, or none.
#[test]
fn retain_when_the_present_block_goes_should_show_the_one_before() {
    // Arrange
    let mut trail = trail_of(&["snapshot", "type"]);

    // Act
    trail.retain(|known| known.text != "type");
    let left = texts(&trail).1.map(str::to_owned);
    trail.retain(|_| false);

    // Assert
    assert_eq!((left, texts(&trail)), (Some("snapshot".to_owned()), (Vec::new(), None)));
    assert!(!trail.can_move(TrailDirection::Back) && !trail.can_move(TrailDirection::Forward));
}

/// Covers MEMPROF-017: the page of the session leaves the blocks as they are and is a place of Back and Forward.
#[test]
fn show_page_when_something_was_opened_should_be_a_place_of_its_own() {
    // Arrange
    let mut trail = trail_of(&["snapshot", "type"]);

    // Act
    trail.show_page();
    trail.show_page();
    let page = (texts(&trail).0.len(), texts(&trail).1.map(str::to_owned));
    let is_back = trail.step(TrailDirection::Back);
    let back = texts(&trail).1.map(str::to_owned);
    let is_forward = trail.step(TrailDirection::Forward);

    // Assert
    assert_eq!((page, back), ((2, None), Some("type".to_owned())));
    assert!(is_back && is_forward && trail.present_id().is_none() && !trail.can_move(TrailDirection::Forward));
}

/// Covers MEMPROF-017: before anything was opened there is nothing to go back to.
#[test]
fn show_page_when_nothing_was_opened_should_be_no_place() {
    let mut trail = Trail::default();
    trail.show_page();
    trail.open(None, block("snapshot"));
    assert!(!trail.can_move(TrailDirection::Back));
}

/// Covers MEMPROF-060: a number that no block of the trail has is refused.
#[test]
fn go_to_when_there_is_no_such_block_should_be_refused() {
    // Arrange
    let mut trail = trail_of(&["snapshot"]);

    // Act
    let outcome = trail.go_to(99, None);

    // Assert
    assert!(outcome.is_err() && texts(&trail).1 == Some("snapshot"));
}
