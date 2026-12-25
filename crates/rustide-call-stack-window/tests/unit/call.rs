//! Unit tests for the frames as the window shows them.

use rustide_debug_adapter::{CallFrame, SourceFile};
use serde_json::json;

use crate::{call::Call, call_mark::CallMark};

/// Returns the frame of `Total()` in the line `line` of `Cart.cs`.
fn frame(line: u32) -> CallFrame {
    let written = json!({"id": 1, "name": "Total()", "source": {"name": "Cart.cs", "path": "Cart.cs"}, "line": line, "column": 1});
    serde_json::from_value(written).expect("the frame can be read")
}

/// Covers DEBUGRUN-051: an arrow takes the place of a dot, and the newest frame has its own arrow whichever is the current one.
#[test]
fn mark_when_several_would_fit_should_return_the_arrow() {
    let call = |is_current, breakpoint| Call { breakpoint, is_current, ..Call::of(&frame(5), None) };
    for (index, is_current, breakpoint, expected) in [
        (0, true, Some(true), Some(CallMark::Newest)),
        (0, false, None, Some(CallMark::Newest)),
        (1, true, Some(true), Some(CallMark::Current)),
        (1, false, Some(true), Some(CallMark::Breakpoint)),
        (1, false, Some(false), Some(CallMark::DisabledBreakpoint)),
        (1, false, None, None),
    ] {
        // Act
        let mark = call(is_current, breakpoint).mark(index);

        // Assert
        assert_eq!(mark, expected, "{index} {is_current} {breakpoint:?}");
    }
}

/// Covers DEBUGRUN-050: a name has only the parts that the debugger has told.
#[test]
fn of_when_a_part_is_not_known_should_leave_it_out_of_the_name() {
    // Act
    let names = [(5, Some("Shop.dll")), (5, Some("")), (5, None), (0, None)].map(|(line, module)| Call::of(&frame(line), module).name);

    // Assert
    assert_eq!(names, ["Shop.dll!Total() Line 5", "Total() Line 5", "Total() Line 5", "Total()"]);
}

/// Covers DEBUGRUN-110: a frame whose path is not known has a source all the same, so it is no external code, and its state has no path.
#[test]
fn state_when_the_path_is_not_known_should_have_none() {
    // Arrange
    let mut unknown = frame(5);
    unknown.source = unknown.source.map(|_| SourceFile { name: String::new(), path: String::new() });

    // Act
    let states = [frame(5), unknown].map(|told| Call::of(&told, None).state(1));

    // Assert
    let fields = states.map(|state| [state["path"].clone(), state["line"].clone(), state["isExternal"].clone(), state["language"].clone()]);
    assert_eq!(fields, [[json!("Cart.cs"), json!(5), json!(false), json!("C#")], [json!(null), json!(5), json!(false), json!("")]]);
}
