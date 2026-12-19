//! Unit tests for which steps of a move the dock area is told of (DOCK-055).

use rustide_platform::{PointerState, WindowMove};

use super::newest_step;

/// Returns the pointer at `x`, without Ctrl.
const fn at(x: i32) -> PointerState {
    PointerState { x, y: 0, is_control_held: false }
}

/// Covers DOCK-055: the guides follow the pointer and not its way, but no end of a drag is skipped, and nothing after it is taken before it was told.
#[test]
fn newest_step_when_several_wait_should_skip_only_moves_that_another_step_follows() {
    let (moved, ended) = (|x| WindowMove::Moved(at(x)), |x| WindowMove::Ended(at(x)));
    let cases = [
        (vec![moved(1)], vec![moved(1)]),
        (vec![moved(1), moved(2), moved(3)], vec![moved(3)]),
        (vec![moved(1), moved(2), ended(3)], vec![ended(3)]),
        (vec![moved(1), WindowMove::Cancelled, moved(2), moved(3), ended(4), moved(5)], vec![WindowMove::Cancelled, ended(4), moved(5)]),
        (vec![ended(1), ended(2)], vec![ended(1), ended(2)]),
    ];

    for (steps, expected) in cases {
        // Arrange
        let (sender, receiver) = async_channel::unbounded();
        for step in &steps {
            sender.try_send(*step).expect("the channel takes every step");
        }

        // Act
        let mut told = Vec::new();
        while let Ok(first) = receiver.try_recv() {
            told.push(newest_step(first, &receiver));
        }

        // Assert
        assert_eq!(told, expected, "{steps:?}");
    }
}
