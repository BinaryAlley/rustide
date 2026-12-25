//! Unit tests for [`ReplacedCalls`]: how the search for the calls of the stopped program goes with debuggers that answer in ways of their own (DEBUGRUN-129).

use rustide_debug_adapter::{AdapterRequest, CallFrame, CallFrameId, DebuggedThreadId, SourceFile};

use crate::{
    LISTED_FRAME_LIMIT, PausedFrames,
    replaced_calls::{CallSearch, ReplacedCalls},
};

/// The thread of these tests.
const THREAD: DebuggedThreadId = DebuggedThreadId::new(7);

/// Returns `count` calls of the method `name` as the debugger lists those of a stopped program.
fn calls(name: &str, count: u32) -> Vec<CallFrame> {
    let call = |index: u32| CallFrame {
        id: CallFrameId::new(i64::from(index)),
        name: name.to_owned(),
        source: Some(SourceFile { name: "Cart.cs".to_owned(), path: "shop/Cart.cs".to_owned() }),
        line: 7,
        column: 9,
        end_line: 7,
        end_column: 20,
        module_id: "shop".to_owned(),
    };
    (0..count).map(call).collect()
}

/// Returns `count` calls as the debugger reads them out of the text of an exception.
fn calls_from_text(count: u32) -> Vec<CallFrame> {
    calls("Text()", count).into_iter().map(|call| CallFrame { column: 0, end_column: 0, module_id: String::new(), ..call }).collect()
}

/// Returns `frames` as the debugger's answer, with `total_count`.
const fn listed(frames: Vec<CallFrame>, total_count: Option<u64>) -> PausedFrames {
    PausedFrames::Listed { frames, total_count }
}

/// Begins the search with `count` calls out of a text and answers each request with what `answer` gives for its first call. Returns how it ends, and the first
/// call of each request.
fn search(count: u32, answer: impl Fn(u32) -> PausedFrames) -> (PausedFrames, Vec<u32>) {
    let mut asked = Vec::new();
    let mut state = ReplacedCalls::search(THREAD, listed(calls_from_text(count), None));
    loop {
        match state {
            CallSearch::Over(known) => return (known, asked),
            CallSearch::GoesOn(replaced) => {
                let first = if let AdapterRequest::StackTrace { thread_id: THREAD, first_frame, .. } = replaced.request() { first_frame } else { 0 };
                asked.push(first);
                state = replaced.take(answer(first));
            }
        }
    }
}

/// Covers DEBUGRUN-129: what is no list of calls out of a text is what is known, and nothing is asked.
#[test]
fn search_when_the_calls_are_not_from_a_text_should_be_over_at_once() {
    // Arrange
    let mut one_with_a_module = calls_from_text(2);
    one_with_a_module.extend(calls("Main()", 1));
    let refused = PausedFrames::Refused { reason: "gone".to_owned() };

    for frames in [listed(calls("Total()", 2), Some(2)), listed(one_with_a_module, None), listed(Vec::new(), None), refused, PausedFrames::Unknown] {
        // Act
        let outcome = ReplacedCalls::search(THREAD, frames.clone());

        // Assert
        assert!(matches!(&outcome, CallSearch::Over(known) if *known == frames), "{frames:?}: {outcome:?}");
    }
}

/// Covers DEBUGRUN-129: a debugger that lists the same calls whatever part it is asked for is asked for as many parts as the text has calls and no more, and
/// one that lists nothing or refuses is asked once. The calls of the text stay.
#[test]
fn take_when_the_debugger_never_lists_other_calls_should_end_with_those_of_the_text() {
    // Act
    let ignoring = search(3, |_| listed(calls_from_text(3), Some(3)));
    let refusing = search(3, |_| PausedFrames::Refused { reason: "gone".to_owned() });
    let empty = search(3, |_| listed(Vec::new(), Some(0)));

    // Assert
    let text = listed(calls_from_text(3), None);
    assert_eq!(ignoring, (text.clone(), vec![1, 2, 3]));
    assert_eq!((refusing, empty), ((text.clone(), vec![1]), (text, vec![1])));
}

/// Covers DEBUGRUN-129 and DEBUGRUN-056: of a debugger that lists more calls than it was asked for the newest 1,000 stay, and a total that cannot be or is not
/// told makes no other one.
#[test]
fn take_when_the_answer_is_longer_than_asked_should_keep_the_newest_1000() {
    for (told, expected) in [(Some(1), Some(0)), (None, None), (Some(u64::MAX), Some(u64::MAX - 2))] {
        // Act
        let answer = |first: u32| if first < 5 { listed(calls_from_text(1), None) } else { listed(calls("Real()", LISTED_FRAME_LIMIT), told) };
        let (known, asked) = search(9, answer);

        // Assert
        let PausedFrames::Listed { frames, total_count } = known else { panic!("the calls are known") };
        let names: Vec<&str> = frames.iter().take(4).map(|frame| frame.name.as_str()).collect();
        assert_eq!(names, ["[External Code]", "[External Code]", "[External Code]", "Real()"]);
        assert_eq!((u32::try_from(frames.len()), total_count, asked), (Ok(LISTED_FRAME_LIMIT), expected, vec![1, 2, 3, 4, 5]));
    }
}
