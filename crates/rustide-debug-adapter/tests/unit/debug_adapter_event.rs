//! Unit tests for [`DebugAdapterEvent`].

use serde_json::{Value, json};

use crate::{AdapterBreakpointId, BreakpointStatus, DebugAdapterError, DebugAdapterEvent, DebuggedThreadId, OutputCategory, PauseReason, SourceFile};

/// Returns a module as a debugger tells it when it is loaded.
fn loaded_module() -> Value {
    json!({"id": "{0d7e1a}", "name": "Shop.App.dll", "path": "C:\\shop\\Shop.App.dll", "symbolStatus": "Symbols loaded."})
}

#[test]
fn decode_when_the_event_is_one_rustide_uses_should_return_it() {
    // Arrange
    let thread_id = DebuggedThreadId::new(4242);
    let cases = [
        ("initialized", Some(json!({})), DebugAdapterEvent::Initialized),
        (
            "process",
            Some(json!({"name": "C:\\shop\\Shop.App.exe", "systemProcessId": 16116, "isLocalProcess": true, "startMethod": "launch"})),
            DebugAdapterEvent::ProcessStarted { name: "C:\\shop\\Shop.App.exe".to_owned(), process_id: Some(16116) },
        ),
        (
            "stopped",
            Some(json!({"reason": "breakpoint", "threadId": 4242, "allThreadsStopped": true})),
            DebugAdapterEvent::Paused { reason: PauseReason::Breakpoint, thread_id: Some(thread_id), text: None, are_all_threads_paused: true },
        ),
        (
            "stopped",
            Some(json!({"reason": "exception", "text": "System.InvalidOperationException", "threadId": 4242, "allThreadsStopped": true})),
            DebugAdapterEvent::Paused {
                reason: PauseReason::Exception,
                thread_id: Some(thread_id),
                text: Some("System.InvalidOperationException".to_owned()),
                are_all_threads_paused: true,
            },
        ),
        ("continued", Some(json!({"threadId": 4242, "allThreadsContinued": true})), DebugAdapterEvent::Resumed { thread_id: Some(thread_id) }),
        ("continued", Some(json!({"allThreadsContinued": true})), DebugAdapterEvent::Resumed { thread_id: None }),
        ("thread", Some(json!({"reason": "started", "threadId": 4242})), DebugAdapterEvent::ThreadStarted { thread_id }),
        ("thread", Some(json!({"reason": "exited", "threadId": 4242})), DebugAdapterEvent::ThreadExited { thread_id }),
        (
            "module",
            Some(json!({"reason": "new", "module": loaded_module()})),
            DebugAdapterEvent::ModuleLoaded {
                id: "{0d7e1a}".to_owned(),
                name: "Shop.App.dll".to_owned(),
                path: "C:\\shop\\Shop.App.dll".to_owned(),
                symbol_status: Some("Symbols loaded.".to_owned()),
            },
        ),
        (
            "module",
            Some(json!({"reason": "removed", "module": {"id": "{0d7e1a}", "name": "Shop.App.dll", "path": "C:\\shop\\Shop.App.dll"}})),
            DebugAdapterEvent::ModuleUnloaded { name: "Shop.App.dll".to_owned(), path: "C:\\shop\\Shop.App.dll".to_owned() },
        ),
        (
            "output",
            Some(json!({"category": "stdout", "output": "3 items\r\n"})),
            DebugAdapterEvent::Output { category: OutputCategory::StandardOutput, text: "3 items\r\n".to_owned() },
        ),
        (
            "output",
            Some(json!({"category": "console", "output": "thread exited\n", "source": {"name": "Program.cs", "path": "C:\\shop\\Program.cs"}})),
            DebugAdapterEvent::Output { category: OutputCategory::Debugger, text: "thread exited\n".to_owned() },
        ),
        ("exited", Some(json!({"exitCode": -1})), DebugAdapterEvent::Exited { exit_code: -1 }),
        ("terminated", Some(json!({})), DebugAdapterEvent::Terminated),
        ("terminated", None, DebugAdapterEvent::Terminated),
    ];

    for (event, body, expected) in cases {
        // Act
        let decoded = DebugAdapterEvent::decode(event, body);

        // Assert
        assert_eq!(decoded, Ok(Some(expected)), "case: {event}");
    }
}

/// Covers DEBUGRUN-050: the protocol lets a debugger name a module by a number or a text, and a frame names it by the text. Anything else names none.
#[test]
fn decode_when_a_module_is_loaded_should_return_its_identifier_as_the_frames_have_it() {
    for (told, expected) in [(json!("{0d7e1a}"), "{0d7e1a}"), (json!(7), "7"), (json!(null), ""), (json!(["a"]), "")] {
        // Arrange
        let body = json!({"reason": "new", "module": {"id": told, "name": "Shop.App.dll", "path": "shop/Shop.App.dll"}});

        // Act
        let decoded = DebugAdapterEvent::decode("module", Some(body));

        // Assert
        assert!(matches!(&decoded, Ok(Some(DebugAdapterEvent::ModuleLoaded { id, .. })) if id == expected), "case: {expected}, {decoded:?}");
    }
}

#[test]
fn decode_when_the_event_is_one_rustide_has_no_use_for_should_return_none() {
    // Arrange
    let cases =
        [("capabilities", Some(json!({"capabilities": {"supportsCancelRequest": true}}))), ("loadedSource", Some(json!({"reason": "new"}))), ("", None)];

    for (event, body) in cases {
        // Act
        let decoded = DebugAdapterEvent::decode(event, body);

        // Assert
        assert_eq!(decoded, Ok(None), "case: {event}");
    }
}

#[test]
fn decode_when_the_body_is_not_as_the_protocol_gives_it_should_return_malformed_message() {
    // Arrange
    let cases = [
        ("stopped", None),
        ("stopped", Some(json!({"threadId": 1, "allThreadsStopped": true}))),
        ("stopped", Some(json!({"reason": "goto", "threadId": 1, "allThreadsStopped": true}))),
        ("stopped", Some(json!({"reason": "step", "threadId": "one", "allThreadsStopped": true}))),
        ("stopped", Some(json!({"reason": "step", "threadId": 1, "allThreadsStopped": true, "hitBreakpointIds": [1]}))),
        ("continued", Some(json!({"threadId": 1, "allThreadsContinued": true, "extra": 1}))),
        ("thread", Some(json!({"reason": "renamed", "threadId": 1}))),
        ("module", Some(json!({"reason": "new", "module": {"id": 1, "name": "a"}}))),
        ("module", Some(json!({"reason": "new", "module": {"id": 1, "name": "a", "path": "b", "isOptimized": true}}))),
        ("output", Some(json!({"category": "telemetry", "output": "a"}))),
        ("output", Some(json!({"category": "stdout", "output": 1}))),
        ("exited", Some(json!({"exitCode": "zero"}))),
        ("exited", Some(json!({}))),
        ("process", Some(json!({"name": "a", "systemProcessId": -1, "isLocalProcess": true, "startMethod": "launch"}))),
        ("initialized", Some(json!({"extra": true}))),
        ("terminated", Some(json!([]))),
        ("breakpoint", Some(json!({"reason": "changed"}))),
        ("breakpoint", Some(json!({"reason": "moved", "breakpoint": {"id": 1, "line": 1, "verified": true}}))),
        ("breakpoint", Some(json!({"reason": "changed", "breakpoint": {"id": 1, "line": 1, "verified": true}, "extra": 1}))),
    ];

    for (event, body) in cases {
        // Act
        let decoded = DebugAdapterEvent::decode(event, body.clone());

        // Assert
        assert!(matches!(decoded, Err(DebugAdapterError::MalformedMessage { .. })), "case: {event} {body:?}, unexpected result: {decoded:?}");
    }
}

/// The first body is what netcoredbg 3.2.0 reported when the code of a breakpoint was loaded.
#[test]
fn decode_when_the_debugger_says_that_a_breakpoint_changed_should_return_what_it_says_about_it() {
    // Arrange
    let source = json!({"name": "Program.cs", "path": "C:\\shop\\Program.cs"});
    let bound = json!({"endLine": 37, "id": 1, "line": 37, "source": source, "verified": true});
    let status = BreakpointStatus {
        id: AdapterBreakpointId::new(1),
        line: 37,
        is_bound: true,
        message: None,
        end_line: Some(37),
        source: Some(SourceFile { name: "Program.cs".to_owned(), path: "C:\\shop\\Program.cs".to_owned() }),
    };
    let gone = BreakpointStatus { id: AdapterBreakpointId::new(4), line: 9, is_bound: false, message: None, end_line: None, source: None };

    // Act
    let changed = DebugAdapterEvent::decode("breakpoint", Some(json!({"reason": "changed", "breakpoint": bound})));
    let added = DebugAdapterEvent::decode("breakpoint", Some(json!({"reason": "new", "breakpoint": bound})));
    let removed = DebugAdapterEvent::decode("breakpoint", Some(json!({"reason": "removed", "breakpoint": {"id": 4, "line": 9, "verified": false}})));

    // Assert
    assert_eq!(changed, Ok(Some(DebugAdapterEvent::BreakpointChanged { status: status.clone() })));
    assert_eq!(added, Ok(Some(DebugAdapterEvent::BreakpointChanged { status })));
    assert_eq!(removed, Ok(Some(DebugAdapterEvent::BreakpointRemoved { status: gone })));
}
