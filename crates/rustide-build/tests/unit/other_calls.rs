//! Unit tests for [`OtherCalls`]: which places the frames of a pause tell, and where their marks are. What a user sees of them is tested through a session, in
//! the integration tests.

use rustide_debug_adapter::{CallFrame, CallFrameId, SourceFile};
use rustide_text::ByteOffset;
use rustide_theme::Theme;
use rustide_workspace::PausedFrames;

use crate::other_calls::{OTHER_CALL, OtherCalls, without_overlaps};

/// Returns a frame at `line` of the file at `path`, if there is one.
fn frame_at(path: Option<&str>, line: u32) -> CallFrame {
    CallFrame {
        id: CallFrameId::new(10),
        name: "Shop.Cart.Total()".to_owned(),
        source: path.map(|file| SourceFile { name: "Cart.cs".to_owned(), path: file.to_owned() }),
        line,
        column: 9,
        end_line: line,
        end_column: 20,
        module_id: "m".to_owned(),
    }
}

/// Returns the paths of the files in which `calls` has any, each with the lines of the calls.
fn lines_by_file(calls: &OtherCalls) -> Vec<(String, Vec<u32>)> {
    let lines = |file: &super::CallsInFile| file.calls.iter().map(|call| call.start().line).collect();
    calls.files.iter().map(|file| (file.path.to_string_lossy().into_owned(), lines(file))).collect()
}

/// Covers DEBUGRUN-041: the mark has the gray fill of the theme and no arrow, and the text keeps its colors.
#[test]
fn other_call_when_read_should_name_the_fill_of_the_theme_and_no_icon() {
    // Arrange
    let colors = Theme::dark().colors;

    // Act
    let look = ((OTHER_CALL.fill)(&colors), OTHER_CALL.text.is_some(), OTHER_CALL.margin_icon);

    // Assert
    assert_eq!(look, (colors.other_call_fill, false, None));
}

/// Covers DEBUGRUN-041: the newest frame is no other call, a frame without a place has nothing to mark, and frames at the same place count once.
#[test]
fn of_when_frames_are_listed_should_take_each_place_below_the_newest_frame_once() {
    // Arrange
    let mut frames = vec![frame_at(Some("/shop/Cart.cs"), 7), frame_at(None, 0), frame_at(Some("/shop/Cart.cs"), 0)];
    frames.extend((0..500).flat_map(|_| [frame_at(Some("/shop/Cart.cs"), 8), frame_at(Some("/shop/Order.cs"), 3)]));
    frames.push(frame_at(Some("/shop/Cart.cs"), 4));

    // Act
    let calls = OtherCalls::of(&PausedFrames::Listed { frames, total_count: None });

    // Assert
    assert_eq!(lines_by_file(&calls), [("/shop/Cart.cs".to_owned(), vec![8, 4]), ("/shop/Order.cs".to_owned(), vec![3])]);
}

/// Covers DEBUGRUN-041: without a list of frames there is no other call.
#[test]
fn of_when_no_frames_are_listed_should_have_no_call() {
    for frames in [PausedFrames::Unknown, PausedFrames::Refused { reason: "gone".to_owned() }, PausedFrames::Listed { frames: Vec::new(), total_count: None }] {
        // Act
        let calls = OtherCalls::of(&frames);

        // Assert
        assert_eq!(lines_by_file(&calls), [], "frames: {frames:?}");
    }
}

/// Covers DEBUGRUN-041: marks of one kind may not overlap, so calls that do have one mark together.
#[test]
fn without_overlaps_when_ranges_overlap_should_make_them_one_in_the_order_of_the_text() {
    // Arrange
    let range = |start: usize, end: usize| ByteOffset::new(start)..ByteOffset::new(end);
    let cases = [
        ("none", vec![], vec![]),
        ("out of order", vec![range(20, 25), range(3, 9)], vec![range(3, 9), range(20, 25)]),
        ("the same twice", vec![range(3, 9), range(3, 9)], vec![range(3, 9)]),
        ("one inside another", vec![range(5, 7), range(3, 9)], vec![range(3, 9)]),
        ("one over the end of another", vec![range(3, 9), range(8, 12), range(11, 13)], vec![range(3, 13)]),
        ("one right behind another", vec![range(3, 9), range(9, 12)], vec![range(3, 9), range(9, 12)]),
    ];

    for (case, ranges, expected) in cases {
        // Act
        let separate = without_overlaps(ranges);

        // Assert
        assert_eq!(separate, expected, "case: {case}");
    }
}
