//! Integration tests for the fake debugger that answers by itself, [`FakeDebugAdapter::answering`], and the program a test steers it with: what other
//! crates' tests rely on when they run a debugging session without a debugger.

use std::{collections::BTreeMap, time::Duration};

use rustide_debug_adapter::{
    AdapterBreakpointId, AdapterRequest, AdapterResponse, BreakpointLine, BreakpointStatus, CallFrame, CallFrameId, DebugAdapterClient, DebugAdapterError,
    DebugAdapterEvent, DebuggedThread, DebuggedThreadId, DebuggedVariable, EvaluatedValue, LaunchRequest, OutputCategory, PauseReason, SourceFile,
    VariableScope, VariableSetId,
    fixtures::{FakeDebugAdapter, ReceivedMessage},
};
use serde_json::json;

/// Returns the request that launches `Shop.App.dll`, pausing at its first statement when `should_stop_at_entry` says so.
fn launch(should_stop_at_entry: bool) -> AdapterRequest {
    AdapterRequest::Launch(LaunchRequest {
        program: "Shop.App.dll".to_owned(),
        arguments: Vec::new(),
        working_directory: "shop".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    })
}

/// Sends `request` and returns the debugger's answer; `None` when none came in time.
fn ask(fake_adapter: &FakeDebugAdapter, client: &DebugAdapterClient, request: AdapterRequest) -> Option<Result<AdapterResponse, DebugAdapterError>> {
    fake_adapter.wait_for(client.request(request))
}

/// Starts a program through `client` as a debugging session does, and returns the answers to the three requests.
fn start(fake_adapter: &FakeDebugAdapter, client: &DebugAdapterClient, should_stop_at_entry: bool) -> [Option<Result<AdapterResponse, DebugAdapterError>>; 3] {
    [AdapterRequest::initialize(), launch(should_stop_at_entry), AdapterRequest::ConfigurationDone].map(|request| ask(fake_adapter, client, request))
}

/// The thread of the fake's program.
const fn main_thread() -> DebuggedThreadId {
    DebuggedThreadId::new(1)
}

/// Returns the event of a pause of all threads for `reason`, with `text` as what the debugger says about it.
fn paused(reason: PauseReason, text: Option<&str>) -> DebugAdapterEvent {
    DebugAdapterEvent::Paused { reason, thread_id: Some(main_thread()), text: text.map(str::to_owned), are_all_threads_paused: true }
}

#[test]
fn answering_when_a_program_is_started_should_answer_each_request_and_report_the_running_program() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let events = client.events();

    // Act
    let answers = start(&fake_adapter, &client, false);

    // Assert
    assert_eq!(answers, [Some(Ok(AdapterResponse::Done)), Some(Ok(AdapterResponse::Done)), Some(Ok(AdapterResponse::Done))]);
    let reported: Vec<Option<DebugAdapterEvent>> = (0..3).map(|_| fake_adapter.next_event(&events)).collect();
    let expected = [
        Some(DebugAdapterEvent::Initialized),
        Some(DebugAdapterEvent::ProcessStarted { name: "Shop.App.dll".to_owned(), process_id: Some(4242) }),
        Some(DebugAdapterEvent::ThreadStarted { thread_id: main_thread() }),
    ];
    assert_eq!(reported, expected);
    assert_eq!(fake_adapter.start_count(), 1);
    let program = fake_adapter.next_program().expect("the debugger that was started has a program");
    assert_eq!(program.requests(), [AdapterRequest::initialize(), launch(false), AdapterRequest::ConfigurationDone]);
}

#[test]
fn answering_when_the_program_is_to_stop_at_its_entry_should_pause_it_there() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let events = client.events();

    // Act
    let answers = start(&fake_adapter, &client, true);

    // Assert
    assert!(answers.iter().all(|answer| matches!(answer, Some(Ok(AdapterResponse::Done)))), "answers: {answers:?}");
    let reported: Vec<Option<DebugAdapterEvent>> = (0..4).map(|_| fake_adapter.next_event(&events)).collect();
    assert_eq!(reported.last(), Some(&Some(paused(PauseReason::Entry, None))));
}

#[test]
fn answering_when_the_program_is_paused_resumed_and_stepped_should_report_what_a_debugger_reports() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    start(&fake_adapter, &client, false);
    let events = client.events();
    let start_event_count = (0..3).filter_map(|_| fake_adapter.next_event(&events)).count();
    let thread_id = main_thread();

    // Act
    let answers = [
        ask(&fake_adapter, &client, AdapterRequest::Threads),
        ask(&fake_adapter, &client, AdapterRequest::Pause { thread_id }),
        ask(&fake_adapter, &client, AdapterRequest::Resume { thread_id }),
        ask(&fake_adapter, &client, AdapterRequest::Pause { thread_id }),
        ask(&fake_adapter, &client, AdapterRequest::StepOver { thread_id }),
        ask(&fake_adapter, &client, AdapterRequest::StepInto { thread_id }),
        ask(&fake_adapter, &client, AdapterRequest::StepOut { thread_id }),
    ];

    // Assert
    assert_eq!(start_event_count, 3);
    let threads = AdapterResponse::Threads(vec![DebuggedThread { id: thread_id, name: "Main Thread".to_owned() }]);
    assert_eq!(answers.first(), Some(&Some(Ok(threads))));
    assert!(answers.iter().skip(1).all(|answer| matches!(answer, Some(Ok(AdapterResponse::Done)))), "answers: {answers:?}");
    let reported: Vec<Option<DebugAdapterEvent>> = (0..9).map(|_| fake_adapter.next_event(&events)).collect();
    let resumed = || Some(DebugAdapterEvent::Resumed { thread_id: Some(thread_id) });
    let expected = [
        Some(paused(PauseReason::Requested, None)),
        resumed(),
        Some(paused(PauseReason::Requested, None)),
        resumed(),
        Some(paused(PauseReason::Step, None)),
        resumed(),
        Some(paused(PauseReason::Step, None)),
        resumed(),
        Some(paused(PauseReason::Step, None)),
    ];
    assert_eq!(reported, expected);
}

#[test]
fn fake_debugged_program_when_the_test_steers_it_should_report_what_happens_to_the_program() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    start(&fake_adapter, &client, false);
    let events = client.events();
    let start_event_count = (0..3).filter_map(|_| fake_adapter.next_event(&events)).count();
    let program = fake_adapter.next_program().expect("the debugger that was started has a program");

    // Act
    program.write("stdout", "3 items\n");
    program.pause("breakpoint");
    program.pause_saying("exception", "System.InvalidOperationException");
    program.exit(3);

    // Assert
    assert_eq!(start_event_count, 3);
    let reported: Vec<Option<DebugAdapterEvent>> = (0..5).map(|_| fake_adapter.next_event(&events)).collect();
    let expected = [
        Some(DebugAdapterEvent::Output { category: OutputCategory::StandardOutput, text: "3 items\n".to_owned() }),
        Some(paused(PauseReason::Breakpoint, None)),
        Some(paused(PauseReason::Exception, Some("System.InvalidOperationException"))),
        Some(DebugAdapterEvent::Exited { exit_code: 3 }),
        Some(DebugAdapterEvent::Terminated),
    ];
    assert_eq!(reported, expected);
}

#[test]
fn fake_debugged_program_when_told_to_report_an_event_should_send_it_as_the_debugger() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    start(&fake_adapter, &client, false);
    let events = client.events();
    let start_event_count = (0..3).filter_map(|_| fake_adapter.next_event(&events)).count();
    let program = fake_adapter.next_program().expect("the debugger that was started has a program");
    let module = json!({"id": 7, "name": "Shop.App.dll", "path": "shop/Shop.App.dll", "symbolStatus": "Symbols loaded."});

    // Act
    program.report("module", json!({"reason": "new", "module": module}));
    program.report("thread", json!({"reason": "exited", "threadId": 1}));

    // Assert
    assert_eq!(start_event_count, 3);
    let reported = [fake_adapter.next_event(&events), fake_adapter.next_event(&events)];
    let loaded = DebugAdapterEvent::ModuleLoaded {
        id: "7".to_owned(),
        name: "Shop.App.dll".to_owned(),
        path: "shop/Shop.App.dll".to_owned(),
        symbol_status: Some("Symbols loaded.".to_owned()),
    };
    assert_eq!(reported, [Some(loaded), Some(DebugAdapterEvent::ThreadExited { thread_id: main_thread() })]);
}

#[test]
fn fake_debugged_program_when_it_crashes_should_end_the_debugger_without_a_word() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    start(&fake_adapter, &client, false);
    let events = client.events();
    let start_event_count = (0..3).filter_map(|_| fake_adapter.next_event(&events)).count();
    let program = fake_adapter.next_program().expect("the debugger that was started has a program");

    // Act
    program.crash();
    let stopped = fake_adapter.next_event(&events);
    let late = ask(&fake_adapter, &client, AdapterRequest::Threads);

    // Assert
    assert_eq!(start_event_count, 3);
    assert!(matches!(stopped, Some(DebugAdapterEvent::AdapterStopped { .. })), "event: {stopped:?}");
    assert!(matches!(late, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "answer: {late:?}");
}

#[test]
fn refuse_when_the_command_is_asked_for_should_answer_that_it_failed_and_go_on() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.refuse("pause", "the program cannot pause now");
    let client = fake_adapter.client();
    start(&fake_adapter, &client, false);

    // Act
    let refused = ask(&fake_adapter, &client, AdapterRequest::Pause { thread_id: main_thread() });
    let later = ask(&fake_adapter, &client, AdapterRequest::Threads);

    // Assert
    let expected = DebugAdapterError::RequestRefused { command: "pause".to_owned(), message: "the program cannot pause now".to_owned() };
    assert_eq!(refused, Some(Err(expected)));
    assert!(matches!(later, Some(Ok(AdapterResponse::Threads(_)))), "answer: {later:?}");
}

/// The time limit is short only for the request that stays unanswered: the answer before it does not have to be faster than a short limit.
#[test]
fn leave_unanswered_when_the_command_is_asked_for_should_let_the_time_limit_stop_the_debugger() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.leave_unanswered("launch");
    let client = fake_adapter.client();

    // Act
    let opened = ask(&fake_adapter, &client, AdapterRequest::initialize());
    client.set_answer_time_limit(Duration::from_millis(20));
    let unanswered = ask(&fake_adapter, &client, launch(false));

    // Assert
    assert_eq!(opened, Some(Ok(AdapterResponse::Done)));
    assert!(matches!(&unanswered, Some(Err(DebugAdapterError::AdapterStopped { reason })) if reason.contains("launch")), "answer: {unanswered:?}");
}

#[test]
fn wait_for_request_when_the_request_comes_should_return_it() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let pending = client.request(AdapterRequest::Disconnect { should_end_program: true });
    let program = fake_adapter.next_program().expect("the debugger that was started has a program");

    // Act
    let disconnect = program.wait_for_request(|request| matches!(request, AdapterRequest::Disconnect { .. }));
    let answer = fake_adapter.wait_for(pending);

    // Assert
    assert_eq!(disconnect, Some(AdapterRequest::Disconnect { should_end_program: true }));
    assert_eq!(answer, Some(Ok(AdapterResponse::Done)));
    assert!(format!("{program:?}").contains("Disconnect"), "the program shows its requests: {program:?}");
}

/// A debugger that the test takes over comes with what the client wrote to it so far, answers nothing more by itself, and says what the test makes it say.
#[test]
fn take_over_when_the_debugger_answers_by_itself_should_hand_it_to_the_test_with_what_it_received() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let opened = ask(&fake_adapter, &client, AdapterRequest::initialize());
    let program = fake_adapter.next_program().expect("the debugger that was started has a program");

    // Act
    let mut process = program.take_over().expect("the debugger is still there");
    let received_before = process.received().to_vec();
    let pending = client.request(AdapterRequest::Threads);
    let received = process.receive_request();
    let played = received.as_ref().map(|(sequence, _)| process.respond(*sequence, "threads", &json!({"threads": [{"id": 5, "name": "played"}]})).is_ok());

    // Assert
    assert_eq!(opened, Some(Ok(AdapterResponse::Done)));
    assert!(
        matches!(received_before.as_slice(), [ReceivedMessage::Request { request, .. }] if request == &AdapterRequest::initialize()),
        "received before: {received_before:?}"
    );
    assert_eq!((received.map(|(_, request)| request), played), (Some(AdapterRequest::Threads), Some(true)));
    let threads = AdapterResponse::Threads(vec![DebuggedThread { id: DebuggedThreadId::new(5), name: "played".to_owned() }]);
    assert_eq!(fake_adapter.wait_for(pending), Some(Ok(threads)), "the answer is the one that the test gave");
    assert_eq!(program.requests(), [AdapterRequest::initialize()], "the debugger answered nothing by itself after it was taken over");
}

/// A debugger that is gone cannot be taken over.
#[test]
fn take_over_when_the_debugger_is_gone_should_return_none() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let opened = ask(&fake_adapter, &client, AdapterRequest::initialize());
    let program = fake_adapter.next_program().expect("the debugger that was started has a program");
    program.crash();
    let late = ask(&fake_adapter, &client, AdapterRequest::Threads);

    // Act
    let process = program.take_over();

    // Assert
    assert_eq!(opened, Some(Ok(AdapterResponse::Done)));
    assert!(matches!(late, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "answer: {late:?}");
    assert!(process.is_none(), "a debugger that is gone was handed over: {process:?}");
}

#[test]
fn start_count_when_nothing_was_started_should_be_zero_without_waiting() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let connect = fake_adapter.connector();

    // Act
    let before = fake_adapter.start_count();
    let started = [connect().is_ok(), connect().is_ok()];

    // Assert
    assert_eq!(before, 0);
    assert_eq!(started, [true, true], "a connector starts a debugger each time it is called");
    assert_eq!(fake_adapter.start_count(), 2);
}

/// The debugger lists the frames that it reads out of a text, the part that was asked for, in place of frames of which the newest has no line.
#[test]
fn request_when_frames_are_read_out_of_a_text_should_return_them_for_frames_without_a_line() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    start(&fake_adapter, &client, true);
    let frame = |name: &str, line: u32| json!({"id": 1, "name": name, "line": line, "column": 0});
    fake_adapter.set_frames(vec![frame("Throw()", 0), frame("Parse()", 0), frame("Total()", 7), frame("Run()", 0)]);
    fake_adapter.set_frames_from_text(vec![frame("read", 7), frame("read", 9)]);

    // Act
    let answers = [0, 1, 2, 3].map(|first_frame| {
        let answer = ask(&fake_adapter, &client, AdapterRequest::StackTrace { thread_id: main_thread(), first_frame, frame_limit: 0 });
        if let Some(Ok(AdapterResponse::Frames { frames, total_count })) = answer {
            (frames.into_iter().map(|listed| listed.name).collect::<Vec<String>>().join(" "), total_count)
        } else {
            (String::new(), None)
        }
    });

    // Assert
    let expected = [("read read", Some(2)), ("read", Some(2)), ("Total() Run()", Some(4)), ("Run()", Some(4))];
    assert_eq!(answers, expected.map(|(names, total)| (names.to_owned(), total)));
}

/// The debugger lists the frames that the test gave it, the part that was asked for, and says how many there are; without any from the test it lists none.
#[test]
fn request_when_the_frames_of_a_thread_are_asked_for_should_return_the_part_that_was_asked_for() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    start(&fake_adapter, &client, true);
    let thread_id = main_thread();
    let before = ask(&fake_adapter, &client, AdapterRequest::StackTrace { thread_id, first_frame: 0, frame_limit: 0 });
    let source = json!({"name": "Cart.cs", "path": "shop/Cart.cs"});
    fake_adapter.set_frames(vec![
        json!({"id": 10, "name": "Shop.App.Cart.Total()", "line": 22, "column": 9, "endLine": 22, "endColumn": 30, "moduleId": "m", "source": source}),
        json!({"id": 11, "name": "Shop.App.Program.Main()", "line": 9, "column": 5, "endLine": 9, "endColumn": 40, "moduleId": "m", "source": source}),
        json!({"id": 12, "name": "System.Environment.CallEntryPoint()", "line": 0, "column": 0, "endLine": 0, "endColumn": 0, "moduleId": ""}),
    ]);

    // Act
    let all = ask(&fake_adapter, &client, AdapterRequest::StackTrace { thread_id, first_frame: 0, frame_limit: 0 });
    let second = ask(&fake_adapter, &client, AdapterRequest::StackTrace { thread_id, first_frame: 1, frame_limit: 1 });
    let beyond = ask(&fake_adapter, &client, AdapterRequest::StackTrace { thread_id, first_frame: 7, frame_limit: 2 });

    // Assert
    assert_eq!(before, Some(Ok(AdapterResponse::Frames { frames: Vec::new(), total_count: Some(0) })));
    let main = CallFrame {
        id: CallFrameId::new(11),
        name: "Shop.App.Program.Main()".to_owned(),
        source: Some(SourceFile { name: "Cart.cs".to_owned(), path: "shop/Cart.cs".to_owned() }),
        line: 9,
        column: 5,
        end_line: 9,
        end_column: 40,
        module_id: "m".to_owned(),
    };
    assert_eq!(second, Some(Ok(AdapterResponse::Frames { frames: vec![main], total_count: Some(3) })));
    assert_eq!(beyond, Some(Ok(AdapterResponse::Frames { frames: Vec::new(), total_count: Some(3) })));
    let listed = all.and_then(Result::ok).map(|response| {
        if let AdapterResponse::Frames { frames, total_count } = response {
            (frames.into_iter().map(|frame| frame.name).collect::<Vec<String>>(), total_count)
        } else {
            (Vec::new(), None)
        }
    });
    let names = ["Shop.App.Cart.Total()", "Shop.App.Program.Main()", "System.Environment.CallEntryPoint()"].map(str::to_owned);
    assert_eq!(listed, Some((names.to_vec(), Some(3))));
}

/// A breakpoint that is set before the program runs waits for its code, and the debugger says that it is bound once the program has started; one that is
/// set while the program runs is bound at once. Each has an identifier that no other has.
#[test]
fn request_when_breakpoints_are_set_should_bind_them_once_the_program_runs() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let events = client.events();
    let source = SourceFile { name: "Cart.cs".to_owned(), path: "shop/Cart.cs".to_owned() };
    let set = |lines: &[u32]| AdapterRequest::SetBreakpoints {
        source: source.clone(),
        breakpoints: lines.iter().map(|line| BreakpointLine { line: *line, condition: None }).collect(),
    };
    let opened = ask(&fake_adapter, &client, AdapterRequest::initialize());
    let launched = ask(&fake_adapter, &client, launch(false));

    // Act
    let before = ask(&fake_adapter, &client, set(&[22, 9]));
    let configured = ask(&fake_adapter, &client, AdapterRequest::ConfigurationDone);
    let reported: Vec<Option<DebugAdapterEvent>> = (0..5).map(|_| fake_adapter.next_event(&events)).collect();
    let during = ask(&fake_adapter, &client, set(&[30]));

    // Assert
    let has_started = [opened, launched, configured].iter().all(|answer| matches!(answer, Some(Ok(AdapterResponse::Done))));
    assert!(has_started, "the program starts");
    let waiting = |id: i64, line: u32| BreakpointStatus {
        id: AdapterBreakpointId::new(id),
        line,
        is_bound: false,
        message: Some("The breakpoint is pending and will be resolved when debugging starts.".to_owned()),
        end_line: None,
        source: None,
    };
    let bound = |id: i64, line: u32| BreakpointStatus {
        id: AdapterBreakpointId::new(id),
        line,
        is_bound: true,
        message: None,
        end_line: Some(line),
        source: Some(source.clone()),
    };
    assert_eq!(before, Some(Ok(AdapterResponse::Breakpoints(vec![waiting(1, 22), waiting(2, 9)]))));
    let changes: Vec<&DebugAdapterEvent> = reported.iter().flatten().filter(|event| matches!(event, DebugAdapterEvent::BreakpointChanged { .. })).collect();
    assert_eq!(changes, [&DebugAdapterEvent::BreakpointChanged { status: bound(1, 22) }, &DebugAdapterEvent::BreakpointChanged { status: bound(2, 9) }]);
    assert_eq!(during, Some(Ok(AdapterResponse::Breakpoints(vec![bound(3, 30)]))));
}

/// A debugger that answers by itself has one scope, the local variables, and lists the variables that the test gave it for a set, in parts when asked.
#[test]
fn request_when_scopes_and_variables_are_asked_for_should_list_what_the_test_gave() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let variable = |name: &str, members: u32| json!({"name": name, "value": "1", "type": "int", "evaluateName": name, "variablesReference": members});
    fake_adapter.set_variables(1, vec![variable("price", 0), variable("cart", 2), variable("total", 0)]);
    let client = fake_adapter.client();
    let locals = VariableSetId::from_reference(1).expect("a reference that is not zero names a set");
    let unknown = VariableSetId::from_reference(9).expect("a reference that is not zero names a set");

    // Act
    let scopes = ask(&fake_adapter, &client, AdapterRequest::Scopes { frame_id: CallFrameId::new(0) });
    let all = ask(&fake_adapter, &client, AdapterRequest::Variables { set: locals, first: 0, count: 0 });
    let part = ask(&fake_adapter, &client, AdapterRequest::Variables { set: locals, first: 1, count: 1 });
    let none = ask(&fake_adapter, &client, AdapterRequest::Variables { set: unknown, first: 0, count: 0 });

    // Assert
    let listed = |name: &str, members: u32| DebuggedVariable {
        name: name.to_owned(),
        value: "1".to_owned(),
        type_name: "int".to_owned(),
        evaluate_name: name.to_owned(),
        members: VariableSetId::from_reference(members),
        named_count: None,
    };
    let expected_scope = VariableScope { name: "Locals".to_owned(), variables: Some(locals), named_count: Some(3) };
    assert_eq!(scopes, Some(Ok(AdapterResponse::Scopes(vec![expected_scope]))));
    assert_eq!(all, Some(Ok(AdapterResponse::Variables(vec![listed("price", 0), listed("cart", 2), listed("total", 0)]))));
    assert_eq!(part, Some(Ok(AdapterResponse::Variables(vec![listed("cart", 2)]))));
    assert_eq!(none, Some(Ok(AdapterResponse::Variables(Vec::new()))));
}

/// A debugger that answers by itself gives an expression the values that the test gave it, one after the other and the last one from then on, and refuses
/// every other expression.
#[test]
fn request_when_an_expression_is_evaluated_should_return_the_values_of_the_test_in_turn_or_refuse() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.set_values("round", &["1", "2"]);
    let client = fake_adapter.client();
    let evaluate = |expression: &str| ask(&fake_adapter, &client, AdapterRequest::evaluate(expression.to_owned(), CallFrameId::new(0)));

    // Act
    let known = [(); 3].map(|()| evaluate("round"));
    let unknown = evaluate("price");

    // Assert
    assert_eq!(known, ["1", "2", "2"].map(|text| Some(Ok(value(text)))));
    assert!(matches!(unknown, Some(Err(DebugAdapterError::RequestRefused { .. }))), "unexpected answer: {unknown:?}");
}

/// Returns the answer that an expression has the value `text`, which has no members.
fn value(text: &str) -> AdapterResponse {
    AdapterResponse::Value(EvaluatedValue { text: text.to_owned(), type_name: Some(String::new()), members: None, named_count: None })
}

/// A debugger that answers by itself says of a value to which the test gave a set that its members are the variables of that set.
#[test]
fn set_value_members_when_the_expression_is_evaluated_should_return_the_set_and_its_size() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let variable = |name: &str| json!({"name": name, "value": "1", "type": "int", "evaluateName": name, "variablesReference": 0});
    fake_adapter.set_values("gates", &["Count = 2"]);
    fake_adapter.set_variables(7, vec![variable("[0]"), variable("[1]")]);
    fake_adapter.set_value_members("gates", 7);
    let client = fake_adapter.client();

    // Act
    let answer = ask(&fake_adapter, &client, AdapterRequest::evaluate("gates".to_owned(), CallFrameId::new(0)));

    // Assert
    let expected =
        EvaluatedValue { text: "Count = 2".to_owned(), type_name: Some(String::new()), members: VariableSetId::from_reference(7), named_count: Some(2) };
    assert_eq!(answer, Some(Ok(AdapterResponse::Value(expected))));
}

/// A debugger that answers by itself gives an expression that was set the new value from then on.
#[test]
fn request_when_an_expression_is_set_should_have_the_new_value_from_then_on() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.set_values("round", &["1", "2"]);
    let client = fake_adapter.client();
    let frame_id = CallFrameId::new(0);

    // Act
    let answer = ask(&fake_adapter, &client, AdapterRequest::SetExpression { expression: "round".to_owned(), value: "9".to_owned(), frame_id });
    let after = ask(&fake_adapter, &client, AdapterRequest::evaluate("round".to_owned(), frame_id));

    // Assert
    assert_eq!((answer, after), (Some(Ok(AdapterResponse::Done)), Some(Ok(value("9")))));
}

/// A debugger that answers by itself holds back one value of an expression until the test says so, and evaluates it anew meanwhile.
#[test]
fn hold_next_value_when_the_expression_is_evaluated_twice_should_give_the_first_answer_last() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.set_values("round", &["fresh"]);
    fake_adapter.hold_next_value("round", "stale");
    let client = fake_adapter.client();
    let request = AdapterRequest::evaluate("round".to_owned(), CallFrameId::new(0));

    // Act
    let held = client.request(request.clone());
    let meanwhile = ask(&fake_adapter, &client, request);
    fake_adapter.next_program().expect("the debugger that was started has a program").answer_late();
    let late = fake_adapter.wait_for(held);

    // Assert
    assert_eq!((meanwhile, late), (Some(Ok(value("fresh"))), Some(Ok(value("stale")))));
}

/// A debugger that answers by itself answers about a set with the body that the test gave, whatever part was asked for.
#[test]
fn answer_set_with_when_a_part_is_asked_for_should_give_the_whole_body() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let variable = |name: &str| json!({"name": name, "value": "1", "type": "int", "evaluateName": name, "variablesReference": 0});
    let client = fake_adapter.client();
    let set = VariableSetId::from_reference(2).expect("a reference that is not zero names a set");

    // Act
    fake_adapter.answer_set_with(2, json!({"variables": [variable("price"), variable("total")]}));
    let answer = ask(&fake_adapter, &client, AdapterRequest::Variables { set, first: 0, count: 1 });

    // Assert
    assert!(matches!(&answer, Some(Ok(AdapterResponse::Variables(listed))) if listed.len() == 2), "answer: {answer:?}");
}

/// A debugger that answers by itself holds back one answer about a set until the test says so, and answers the next request about it meanwhile.
#[test]
fn hold_next_answer_when_the_set_is_asked_for_twice_should_give_the_first_answer_last() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let variable = |name: &str| json!({"name": name, "value": "1", "type": "int", "evaluateName": name, "variablesReference": 0});
    fake_adapter.set_variables(1, vec![variable("fresh")]);
    fake_adapter.hold_next_answer(1, json!({"variables": [variable("stale")]}));
    let client = fake_adapter.client();
    let set = VariableSetId::from_reference(1).expect("a reference that is not zero names a set");
    let request = AdapterRequest::Variables { set, first: 0, count: 0 };

    // Act
    let held = client.request(request.clone());
    let meanwhile = ask(&fake_adapter, &client, request);
    fake_adapter.next_program().expect("the debugger that was started has a program").answer_late();
    let late = fake_adapter.wait_for(held);

    // Assert
    let is_only = |answer: &Option<Result<AdapterResponse, DebugAdapterError>>, name: &str| matches!(answer, Some(Ok(AdapterResponse::Variables(listed))) if matches!(listed.as_slice(), [only] if only.name == name));
    assert!(is_only(&meanwhile, "fresh"), "answer: {meanwhile:?}");
    assert!(is_only(&late, "stale"), "answer: {late:?}");
}

/// A debugger that answers by itself answers a request for frames with the body that the test gave, whatever part was asked for.
#[test]
fn answer_frames_with_when_a_part_is_asked_for_should_give_the_whole_body() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let frame = |name: &str| json!({"id": 1, "name": name, "line": 0, "column": 0});

    // Act
    fake_adapter.answer_frames_with(json!({"stackFrames": [frame("Total()"), frame("Main()")], "totalFrames": 7}));
    let answer = ask(&fake_adapter, &client, AdapterRequest::StackTrace { thread_id: main_thread(), first_frame: 0, frame_limit: 1 });

    // Assert
    assert!(matches!(&answer, Some(Ok(AdapterResponse::Frames { frames, total_count: Some(7) })) if frames.len() == 2), "answer: {answer:?}");
}

/// A debugger that answers by itself holds back one answer about the frames until the test says so, and answers the next request for them meanwhile.
#[test]
fn hold_next_frames_when_the_frames_are_asked_for_twice_should_give_the_first_answer_last() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let frame = |name: &str| json!({"id": 1, "name": name, "line": 0, "column": 0});
    fake_adapter.set_frames(vec![frame("Fresh()")]);
    fake_adapter.hold_next_frames(json!({"stackFrames": [frame("Stale()")], "totalFrames": 1}));
    let client = fake_adapter.client();
    let request = AdapterRequest::StackTrace { thread_id: main_thread(), first_frame: 0, frame_limit: 0 };

    // Act
    let held = client.request(request.clone());
    let meanwhile = ask(&fake_adapter, &client, request);
    fake_adapter.next_program().expect("the debugger that was started has a program").answer_late();
    let late = fake_adapter.wait_for(held);

    // Assert
    assert!(format!("{meanwhile:?}").contains("Fresh()"), "answer: {meanwhile:?}");
    assert!(format!("{late:?}").contains("Stale()"), "answer: {late:?}");
}

/// A debugger that answers by itself tells of the exception that the test gave it, and refuses to tell of one until then.
#[test]
fn request_when_the_exception_is_asked_for_should_tell_what_the_test_gave_or_refuse() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let thread_id = DebuggedThreadId::new(1);
    let details = json!({
        "evaluateName": "$exception", "formattedDescription": "**System.InvalidOperationException**", "fullTypeName": "System.InvalidOperationException",
        "message": "the cart is empty", "source": "Shop.App", "stackTrace": "   at Shop.App.Program.Main()", "typeName": "InvalidOperationException"
    });
    let exception =
        json!({"breakMode": "unhandled", "description": "An unhandled exception", "details": details, "exceptionId": "CLR/System.InvalidOperationException"});

    // Act
    let before = ask(&fake_adapter, &client, AdapterRequest::ExceptionInfo { thread_id });
    fake_adapter.set_exception(exception);
    let after = ask(&fake_adapter, &client, AdapterRequest::ExceptionInfo { thread_id });

    // Assert
    assert!(matches!(before, Some(Err(DebugAdapterError::RequestRefused { .. }))), "unexpected answer: {before:?}");
    let is_told = matches!(
        &after,
        Some(Ok(AdapterResponse::Exception(thrown)))
            if thrown.details.full_type_name == "System.InvalidOperationException" && thrown.details.message.as_deref() == Some("the cart is empty")
    );
    assert!(is_told, "unexpected answer: {after:?}");
}
