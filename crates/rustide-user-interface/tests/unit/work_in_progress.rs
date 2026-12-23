//! Unit tests for [`WorkInProgress`].

use std::thread;

use gpui::TestAppContext;

use super::WorkInProgress;

/// Returns whether `work` has finished as far as `context` can tell now.
fn is_finished(context: &TestAppContext, work: &WorkInProgress) -> bool {
    let finished = context.executor().spawn(work.clone().finished());
    context.run_until_parked();
    finished.is_ready()
}

#[test]
fn finished_when_nothing_has_begun_should_be_ready() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let is_ready = is_finished(&context, &WorkInProgress::default());

    // Assert
    assert!(is_ready);
}

#[test]
fn finished_when_work_is_under_way_should_wait_for_every_piece_in_any_order() {
    for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2]] {
        // Arrange
        let context = TestAppContext::single();
        let work = WorkInProgress::default();
        let mut pieces = [(); 3].map(|()| Some(work.begin()));

        for (ended, index) in order.into_iter().enumerate() {
            // Act
            let before = is_finished(&context, &work);
            drop(pieces[index].take());

            // Assert
            assert!(!before, "order: {order:?}, ended: {ended}");
        }
        assert!(is_finished(&context, &work), "order: {order:?}");
    }
}

/// Something is under way from the moment that the first piece begins until the last one ends, as every clone says at once.
#[test]
fn is_under_way_when_pieces_begin_and_end_should_be_true_until_the_last_one_has_ended() {
    // Arrange
    let work = WorkInProgress::default();
    let clone = work.clone();
    let before = clone.is_under_way();

    // Act
    let (first, second) = (work.begin(), work.begin());
    let with_both = clone.is_under_way();
    drop(first);
    let with_one = clone.is_under_way();
    drop(second);

    // Assert
    assert_eq!((before, with_both, with_one, clone.is_under_way()), (false, true, true, false));
}

/// What begins while somebody waits is waited for too, also from another thread and through a clone.
#[test]
fn finished_when_more_begins_meanwhile_should_wait_for_that_too() {
    // Arrange
    let context = TestAppContext::single();
    let work = WorkInProgress::default();
    let first = work.begin();
    let finished = context.executor().spawn(work.clone().finished());
    context.run_until_parked();
    let second = thread::spawn(move || work.begin()).join().expect("the thread ends well");

    // Act
    drop(first);
    context.run_until_parked();
    let after_the_first = finished.is_ready();
    drop(second);
    context.run_until_parked();

    // Assert
    assert_eq!((after_the_first, finished.is_ready()), (false, true));
}
