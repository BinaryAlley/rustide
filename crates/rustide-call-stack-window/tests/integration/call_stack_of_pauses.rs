//! Integration tests for the frames that the Call Stack has at each pause, without a window (DEBUGRUN-050 to DEBUGRUN-056, DEBUGRUN-083, DEBUGRUN-116).

use std::path::Path;

use rustide_user_interface::{StatePart, StateRegistry};
use serde_json::{Value, json};

use crate::call_stack_shell::{CallStackShell, FRAMES, external, frame, list};

/// Returns the field `field` of each frame that the state tells.
fn told(shell: &CallStackShell, field: &str) -> Vec<Value> {
    list(&shell.state(FRAMES), "frames").iter().map(|frame| frame.get(field).cloned().unwrap_or_default()).collect()
}

/// Covers DEBUGRUN-050, DEBUGRUN-055, DEBUGRUN-110 and DEBUGRUN-116: a paused program has its frames with the name of the module, the line and the language,
/// and a program that runs has none.
#[test]
fn frames_when_the_program_pauses_should_be_told_until_it_goes_on() {
    // Arrange
    let shell = CallStackShell::new().expect("the shell can be set up");
    shell.fake_adapter.set_frames(vec![
        frame("Shop.App.Cart.Total()", "Cart.cs", 22),
        frame("Shop.Rules.apply(int count)", "Rules.fs", 7),
        frame("Shop.Old.Run()", "Old.VB", 3),
        frame("Shop.Page.Draw()", "Page.razor", 4),
        external("System.Threading.Thread.Start()"),
    ]);
    let program = shell.begin().expect("the program runs");
    let while_running = shell.state(FRAMES);

    // Act
    program.report("module", json!({"reason": "new", "module": {"id": "m", "name": "Shop.App.dll", "path": "shop/Shop.App.dll"}}));
    shell.pause(&program).expect("the program pauses");
    let names = told(&shell, "name");
    let languages = told(&shell, "language");
    let places = [told(&shell, "frame"), told(&shell, "path"), told(&shell, "line"), told(&shell, "isExternal")];
    program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
    let is_empty = shell.wait_until(|waiting| waiting.state(FRAMES) == json!({}));

    // Assert
    let expected = [
        "Shop.App.dll!Shop.App.Cart.Total() Line 22",
        "Shop.App.dll!Shop.Rules.apply(int count) Line 7",
        "Shop.App.dll!Shop.Old.Run() Line 3",
        "Shop.App.dll!Shop.Page.Draw() Line 4",
        "Shop.App.dll!System.Threading.Thread.Start()",
    ];
    assert_eq!((while_running, is_empty), (json!({}), true));
    assert_eq!(names, expected);
    assert_eq!(languages, ["C#", "F#", "Visual Basic", "", ""]);
    let expected_places = [
        json!([1, 2, 3, 4, 5]),
        json!(["Cart.cs", "Rules.fs", "Old.VB", "Page.razor", null]),
        json!([22, 7, 3, 4, null]),
        json!([false, false, false, false, true]),
    ];
    assert_eq!(places.map(Value::from), expected_places);
}

/// Covers DEBUGRUN-050 and DEBUGRUN-083: without the name of the module the name stands alone, and hostile words of the debugger stay in one line.
#[test]
fn frames_when_the_words_of_the_debugger_are_hostile_should_be_told_in_one_line() {
    // Arrange
    let long = "x".repeat(100_000);

    // Act
    let (shell, _program) = CallStackShell::paused_with(vec![frame("Shop\r\n.Cart\u{2028}\u{7}()", "Cart.cs", 4), external(&long), frame("", "", u32::MAX)])
        .expect("the program pauses");
    let names: Vec<String> = told(&shell, "name").iter().filter_map(Value::as_str).map(str::to_owned).collect();

    // Assert
    assert_eq!(names.first().map(String::as_str), Some("Shop .Cart  () Line 4"));
    assert!(names.get(1).is_some_and(|name| name.len() < long.len()), "the name is not cut off");
    assert_eq!(names.len(), 3);
}

/// Covers DEBUGRUN-051: a breakpoint counts at the line of the frame in its own file only, also while it is off.
#[test]
fn has_breakpoint_when_one_is_at_the_call_should_be_true() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let (cart, order) = (folder.path().join("Cart.cs"), folder.path().join("Order.cs"));
    let written = |path: &Path| path.to_string_lossy().into_owned();
    let frames = vec![frame("Total()", &written(&cart), 5), frame("Pay()", &written(&order), 9), frame("Main()", &written(&order), 5), external("Start()")];
    let (shell, _program) = CallStackShell::paused_with(frames).expect("the program pauses");
    let before = told(&shell, "hasBreakpoint");

    // Act
    shell.set_breakpoint(&cart, 5, true);
    shell.set_breakpoint(&order, 9, false);
    let after = told(&shell, "hasBreakpoint");

    // Assert
    assert_eq!((json!(before), json!(after)), (json!([false, false, false, false]), json!([true, true, false, false])));
}

/// Covers DEBUGRUN-056: a deep call stack tells how many frames are not listed, and a debugger that refuses is told with its words.
#[test]
fn frames_when_there_are_too_many_or_none_come_should_say_so() {
    // Arrange
    let deep = (0..1_005).map(|_| frame("Again()", "Cart.cs", 5)).collect();
    let refusing = CallStackShell::new().expect("the shell can be set up");
    refusing.fake_adapter.refuse("stackTrace", "the thread\nis gone");

    // Act
    let (shell, _program) = CallStackShell::paused_with(deep).expect("the program pauses");
    let (all, listed) = (shell.state(FRAMES), told(&shell, "frame").len());
    let program = refusing.begin().expect("the program runs");
    refusing.pause(&program).expect("the program pauses");
    let refused = refusing.state(FRAMES);

    // Assert
    assert_eq!((all.get("notListedCount"), listed), (Some(&json!(5)), 1_000));
    assert!(refused.get("reason").and_then(Value::as_str).is_some_and(|reason| reason.contains("the thread is gone")), "{refused}");
    assert_eq!((refused.get("frames"), refused.get("notListedCount")), (None, None));
}

/// Covers DEBUGRUN-056: when no thread of a pause is known, the Call Stack says so, and it lists the frames once the debugger tells of a thread.
#[test]
fn frames_when_the_pause_names_no_thread_should_say_so_until_one_is_known() {
    // Arrange
    let shell = CallStackShell::new().expect("the shell can be set up");
    shell.fake_adapter.set_frames(vec![frame("Total()", "Cart.cs", 4)]);
    let program = shell.begin().expect("the program runs");
    program.report("thread", json!({"reason": "exited", "threadId": 1}));

    // Act
    program.report("stopped", json!({"reason": "breakpoint", "allThreadsStopped": true}));
    let says_so = |state: &Value| state.get("reason").and_then(Value::as_str).is_some_and(|reason| reason.contains("which thread"));
    let has_said = shell.wait_until(|waiting| says_so(&waiting.state(FRAMES)));
    program.report("thread", json!({"reason": "started", "threadId": 1}));
    let has_come = shell.wait_until(|waiting| told(waiting, "line") == [json!(4)]);

    // Assert
    assert!(has_said && has_come, "said: {has_said}, {}", shell.state(FRAMES));
}

/// Covers DEBUGRUN-116 with LONGSTATE-011 and LONGSTATE-020: the frames are read in parts, 200 of them when nobody says how many. Beside them stand how many
/// there are and the place of the first one, also when the part is empty; when the debugger refuses to list them, there is neither.
#[test]
fn frames_when_read_in_parts_should_say_how_many_there_are_and_where_the_part_begins() {
    // Arrange
    let frames = (0..305).map(|_| frame("Again()", "Cart.cs", 5)).collect();
    let (shell, _program) = CallStackShell::paused_with(frames).expect("the program pauses");
    let refusing = CallStackShell::new().expect("the shell can be set up");
    refusing.fake_adapter.refuse("stackTrace", "the thread is gone");
    let program = refusing.begin().expect("the program runs");
    refusing.pause(&program).expect("the program pauses");

    for (start, count, expected) in [(None, None, 1..201), (Some(300), Some(10), 301..306), (Some(400), None, 1..1), (Some(7), Some(0), 1..1)] {
        // Act
        let part = shell.context.read(|app| StateRegistry::read_part(app, FRAMES, StatePart::new(start, count))).unwrap_or_default();

        // Assert
        let numbers: Vec<u64> = list(&part, "frames").iter().filter_map(|listed| listed.get("frame")?.as_u64()).collect();
        assert_eq!(numbers, expected.collect::<Vec<u64>>(), "{count:?} from {start:?}");
        assert_eq!((part.get("frameCount"), part.get("firstFrame")), (Some(&json!(305)), Some(&json!(start.unwrap_or(0)))), "{count:?} from {start:?}");
    }
    let refused = refusing.state(FRAMES);
    assert_eq!((refused.get("frameCount"), refused.get("firstFrame"), refused.get("reason").is_some()), (None, None, true), "{refused}");
}

/// Covers DEBUGRUN-112: each pause begins with its newest frame as the current one.
#[test]
fn current_frame_when_the_program_pauses_again_should_be_the_newest() {
    // Arrange
    let (shell, program) = CallStackShell::paused_with(vec![frame("Total()", "Cart.cs", 5), frame("Main()", "Cart.cs", 9)]).expect("the program pauses");
    let first = shell.current();

    // Act
    shell.run("debug.set-current-frame", &[("frame", "2")]);
    let chosen = shell.current();
    shell.pause(&program).expect("the program pauses again");

    // Assert
    assert_eq!((first, chosen, shell.current()), (Some(1), Some(2), Some(1)));
    assert_eq!(json!(told(&shell, "isNewest")), json!([true, false]));
}
