//! Integration tests for the current frame of [`rustide_user_interface::DebugService`] and the variables that it asks the debugger for
//! (specs/debugger/variables.md).

use std::{cell::RefCell, rc::Rc};

use gpui::App;
use rustide_commands::CommandOrigin;
use rustide_debug_adapter::{AdapterRequest, CallFrame, DebuggedVariable, VariableSetId};
use rustide_user_interface::{ChosenFrame, CommandDispatcher, DebugService, DebugServiceError, DebuggedExpression, DebuggedVariables};
use rustide_workspace::ExpressionAnswer;
use serde_json::{Value, json};

use crate::debug_service::DebuggedShell;

/// Returns the frame `id` of the method `name` as the protocol writes it.
fn frame(id: u32, name: &str) -> Value {
    json!({"id": id, "name": name, "line": 5, "column": 1, "source": {"name": "Cart.cs", "path": "Cart.cs"}})
}

/// Returns the name of the current frame.
fn current(debugged: &DebuggedShell) -> Option<String> {
    debugged.command(|service, _| service.current_frame().map(|frame| frame.name.clone()))
}

/// Covers VARIABLES-060: the current frame is the newest of the pause until another one is chosen, and the newest again at the next pause. One that is not
/// there cannot be chosen, and there is none while the program runs.
#[test]
fn choose_frame_when_the_program_is_paused_should_hold_until_the_next_pause() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    debugged.fake_adapter.set_frames(vec![frame(1, "Add"), frame(2, "Main")]);
    let program = debugged.begin_running(1).expect("the program runs");
    let while_running = (current(&debugged), debugged.command(|service, context| service.choose_frame(0, context)));
    program.pause("breakpoint");
    assert!(debugged.wait_until(|waiting| current(waiting).is_some()), "the frames are not listed");

    // Act
    let at_first = current(&debugged);
    let chosen = debugged.command(|service, context| service.choose_frame(1, context));
    let after = current(&debugged);
    let missing = debugged.command(|service, context| service.choose_frame(2, context));
    let still = current(&debugged);
    program.pause("breakpoint");
    let is_newest_again = debugged.wait_until(|waiting| current(waiting).as_deref() == Some("Add"));

    // Assert
    assert_eq!(while_running, (None, Err(DebugServiceError::NoSuchFrame)));
    assert_eq!((at_first.as_deref(), chosen, after.as_deref()), (Some("Add"), Ok(()), Some("Main")));
    assert_eq!((missing, still.as_deref()), (Err(DebugServiceError::NoSuchFrame), Some("Main")));
    assert!(is_newest_again);
}

/// Covers DEBUGRUN-112: each choice is told with the place of the call and with the one it was made for, also when the current one is chosen again. A call
/// without a source cannot be chosen, and nothing is told of it.
#[test]
fn choose_frame_when_a_call_is_chosen_should_tell_which_one_and_for_whom() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let without_source = json!({"id": 2, "name": "Program.Main()", "line": 0, "column": 0});
    debugged.fake_adapter.set_frames(vec![frame(1, "Add"), without_source, frame(3, "Main")]);
    let told: Rc<RefCell<Vec<ChosenFrame>>> = Rc::default();
    let receiver = Rc::clone(&told);
    let service = debugged.command(|_, context| context.entity());
    let _subscription = debugged.shell.context.update(|app| app.subscribe(&service, move |_, chosen: &ChosenFrame, _| receiver.borrow_mut().push(*chosen)));
    let program = debugged.begin_running(1).expect("the program runs");
    program.pause("breakpoint");
    assert!(debugged.wait_until(|waiting| current(waiting).is_some()), "the frames are not listed");
    let choose = |origin: CommandOrigin, index: usize| {
        let run = |app: &mut App| DebugService::global(app).update(app, |chosen_by, context| chosen_by.choose_frame(index, context));
        debugged.shell.context.update(|app| CommandDispatcher::run_for(app, origin, run))
    };
    let place = || debugged.command(|chosen_by, _| chosen_by.current_frame_index());
    let agent = CommandOrigin::Agent(None);

    // Act
    let at_first = place();
    let outcomes = [choose(CommandOrigin::User, 2), choose(agent, 2), choose(CommandOrigin::User, 1)];

    // Assert
    assert_eq!(outcomes, [Ok(()), Ok(()), Err(DebugServiceError::FrameWithoutSource)]);
    assert_eq!((at_first, place()), (Some(0), Some(2)));
    assert_eq!(*told.borrow(), [ChosenFrame { index: 2, chosen_for: CommandOrigin::User }, ChosenFrame { index: 2, chosen_for: agent }]);
}

/// Covers IMMEDIATE-003, IMMEDIATE-012 and IMMEDIATE-013: an expression is evaluated in the current call, what comes of it is told once with its number, and
/// then the variables are said to be outdated. That is so after a refusal and after an evaluation that was given up as well, but not when the program runs on.
#[test]
fn evaluate_when_the_program_is_paused_should_tell_the_answer_and_that_variables_are_outdated() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let told: Rc<RefCell<Vec<Option<DebuggedExpression>>>> = Rc::default();
    let (receiver, outdated) = (Rc::clone(&told), Rc::clone(&told));
    let emitter = debugged.command(|_, context| context.entity());
    let _subscriptions = debugged.shell.context.update(|app| {
        let expressions = app.subscribe(&emitter, move |_, answer: &DebuggedExpression, _| receiver.borrow_mut().push(Some(answer.clone())));
        let variables = app.subscribe(&emitter, move |_, answer: &DebuggedVariables, _| {
            if matches!(answer, DebuggedVariables::Outdated) {
                outdated.borrow_mut().push(None);
            }
        });
        (expressions, variables)
    });
    debugged.fake_adapter.set_frames(vec![frame(1, "Add"), frame(2, "Main")]);
    debugged.fake_adapter.set_values("depth", &["4"]);
    let evaluate = |expression: &str| debugged.command(|service, context| service.evaluate(expression.to_owned(), context));
    let without_a_session = evaluate("depth");
    let program = debugged.begin_running(1).expect("the program runs");
    let while_running = evaluate("depth");
    program.pause("breakpoint");
    assert!(debugged.wait_until(|waiting| current(waiting).is_some()), "the frames are not listed");
    debugged.command(|service, context| service.choose_frame(1, context)).expect("the call can be chosen");

    // Act
    let first = evaluate("depth");
    let has_answer = debugged.wait_until(|_| told.borrow().len() >= 2);
    let second = evaluate("nothing");
    let has_refusal = debugged.wait_until(|_| told.borrow().len() >= 4);
    let third = evaluate("depth");
    let given_up = [(); 2].map(|()| debugged.command(DebugService::cancel_evaluation));

    // Assert
    assert_eq!(without_a_session, Err(DebugServiceError::NoSession));
    assert!(matches!(while_running, Err(DebugServiceError::Session(_))), "{while_running:?}");
    assert_eq!((first, second, third), (Ok(1), Ok(2), Ok(3)));
    assert_eq!((has_answer, has_refusal, given_up), (true, true, [true, false]));
    let all = told.borrow();
    let [
        Some(DebuggedExpression { number: 1, answer: ExpressionAnswer::Value { text, .. } }),
        None,
        Some(DebuggedExpression { number: 2, answer: ExpressionAnswer::Refused { .. } }),
        None,
        None,
    ] = all.as_slice()
    else {
        panic!("{all:?}")
    };
    assert_eq!(text, "4");
    let asked_in = |request| if let AdapterRequest::Evaluate { frame_id, .. } = request { Some(frame_id.get()) } else { None };
    assert_eq!(program.requests().into_iter().filter_map(asked_in).take(2).collect::<Vec<_>>(), [2, 2]);
}

/// Covers IMMEDIATE-038: expressions that belong together are evaluated in the call that was the current one for the first of them, whichever is chosen
/// meanwhile, and not at all once the program has run on, also when it is paused at the same place again.
#[test]
fn evaluate_in_when_the_program_has_run_on_should_refuse() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    debugged.fake_adapter.set_frames(vec![frame(1, "Add"), frame(2, "Main")]);
    debugged.fake_adapter.set_values("depth", &["4"]);
    let current_call = || debugged.command(|service, _| service.current_call());
    let without_a_session = current_call();
    let program = debugged.begin_running(1).expect("the program runs");
    let while_running = current_call();
    program.pause("breakpoint");
    assert!(debugged.wait_until(|waiting| current(waiting).is_some()), "the frames are not listed");
    let call = current_call().expect("there is a current call");
    let evaluate = || debugged.command(|service, context| service.evaluate_in(call, "depth".to_owned(), context));
    let pause = || debugged.command(|service, _| service.paused_frames().map(|(number, _)| number));

    // Act
    debugged.command(|service, context| service.choose_frame(1, context)).expect("the call can be chosen");
    let in_first_call = evaluate();
    let is_asked = debugged.wait_until(|_| program.requests().iter().any(|request| matches!(request, AdapterRequest::Evaluate { .. })));
    program.pause("breakpoint");
    let is_paused_again = debugged.wait_until(|waiting| pause() == Some(2) && current(waiting).is_some());
    let in_next_pause = evaluate();

    // Assert
    assert_eq!(without_a_session, Err(DebugServiceError::NoSession));
    assert!(matches!(while_running, Err(DebugServiceError::Session(_))), "{while_running:?}");
    assert_eq!((in_first_call, is_asked, is_paused_again), (Ok(1), true, true));
    assert_eq!(in_next_pause, Err(DebugServiceError::PauseOver));
    let asked_in = |request| if let AdapterRequest::Evaluate { frame_id, .. } = request { Some(frame_id.get()) } else { None };
    assert_eq!(program.requests().into_iter().filter_map(asked_in).collect::<Vec<_>>(), [1]);
}

/// Covers IMMEDIATE-012 with DEBUGRUN-027: when the program goes on instead of answering, that is told, and no variables are asked for because of it.
#[test]
fn evaluate_when_the_program_runs_on_should_tell_so_without_outdating_variables() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let told: Rc<RefCell<Vec<ExpressionAnswer>>> = Rc::default();
    let is_outdated: Rc<RefCell<bool>> = Rc::default();
    let (receiver, outdated) = (Rc::clone(&told), Rc::clone(&is_outdated));
    let emitter = debugged.command(|_, context| context.entity());
    let _subscriptions = debugged.shell.context.update(|app| {
        let expressions = app.subscribe(&emitter, move |_, told_answer: &DebuggedExpression, _| receiver.borrow_mut().push(told_answer.answer.clone()));
        let variables =
            app.subscribe(&emitter, move |_, answer: &DebuggedVariables, _| *outdated.borrow_mut() |= matches!(answer, DebuggedVariables::Outdated));
        (expressions, variables)
    });
    debugged.fake_adapter.set_frames(vec![frame(1, "Add")]);
    let program = debugged.begin_running(1).expect("the program runs");
    program.pause("breakpoint");
    assert!(debugged.wait_until(|waiting| current(waiting).is_some()), "the frames are not listed");

    // Act
    debugged.fake_adapter.leave_unanswered("evaluate");
    let has_begun = debugged.command(|service, context| service.evaluate("Slow()".to_owned(), context)).is_ok();
    program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
    let has_told = debugged.wait_until(|_| !told.borrow().is_empty());

    // Assert
    assert!(has_begun && has_told);
    assert_eq!((told.borrow().as_slice(), *is_outdated.borrow()), ([ExpressionAnswer::RanOn].as_slice(), false));
}

/// Covers DEBUGRUN-110: the service knows the modules of the session, and none without one.
#[test]
fn module_name_when_a_module_was_loaded_should_return_its_name_until_the_session_ends() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let name = |shell: &DebuggedShell| shell.command(|service, _| service.module_name("{5f1c}").map(str::to_owned));
    let program = debugged.begin_running(1).expect("the program runs");

    // Act
    program.report("module", json!({"reason": "new", "module": {"id": "{5f1c}", "name": "Shop.App.dll", "path": "shop/Shop.App.dll"}}));
    let is_known = debugged.wait_until(|waiting| name(waiting).as_deref() == Some("Shop.App.dll"));
    program.exit(0);
    let has_ended = debugged.wait_for_state("stopped");

    // Assert
    assert_eq!((is_known, has_ended, name(&debugged)), (true, true, None));
}

/// Covers VARIABLES-010 and VARIABLES-061: the scopes of a frame and a part of the variables of a set reach the subscribers, and so does what the debugger
/// refuses. While the program runs nothing can be asked.
#[test]
fn list_variables_when_the_program_is_paused_should_tell_the_subscribers_the_answer() {
    // Arrange
    let debugged = DebuggedShell::new().expect("the shell can be set up");
    let told: Rc<RefCell<Vec<DebuggedVariables>>> = Rc::default();
    let receiver = Rc::clone(&told);
    let emitter = debugged.command(|_, context| context.entity());
    let _subscription =
        debugged.shell.context.update(|app| app.subscribe(&emitter, move |_, answer: &DebuggedVariables, _| receiver.borrow_mut().push(answer.clone())));
    let variable = |name: &str| json!({"name": name, "value": "1", "type": "int", "evaluateName": name, "variablesReference": 0});
    debugged.fake_adapter.set_frames(vec![frame(1, "Add")]);
    debugged.fake_adapter.set_variables(1, vec![variable("price"), variable("total")]);
    let locals = VariableSetId::from_reference(1).expect("one is a reference");
    let program = debugged.begin_running(1).expect("the program runs");
    let while_running = debugged.command(|service, context| service.list_variables(locals, 0, 0, context));
    program.pause("breakpoint");
    assert!(debugged.wait_until(|waiting| current(waiting).is_some()), "the frames are not listed");
    let frame_id = debugged.command(|service, _| service.current_frame().map(|frame: &CallFrame| frame.id)).expect("there is a frame");
    let has_told = |count: usize| debugged.wait_until(|_| told.borrow().len() >= count);

    // Act
    let scopes_asked = debugged.command(|service, context| service.list_scopes(frame_id, context));
    let has_scopes = has_told(1);
    let variables_asked = debugged.command(|service, context| service.list_variables(locals, 1, 1, context));
    let has_variables = has_told(2);
    debugged.fake_adapter.refuse("variables", "no pears");
    let refused_asked = debugged.command(|service, context| service.list_variables(locals, 0, 0, context));
    let has_refusal = has_told(3);

    // Assert
    assert!(matches!(while_running, Err(DebugServiceError::Session(_))), "{while_running:?}");
    assert_eq!((scopes_asked, variables_asked, refused_asked), (Ok(()), Ok(()), Ok(())));
    assert!(has_scopes && has_variables && has_refusal, "{:?}", told.borrow());
    let all = told.borrow();
    let [
        DebuggedVariables::Scopes { frame_id: answered_for, scopes: Ok(scopes) },
        DebuggedVariables::Members { set, first: 1, variables: Ok(variables) },
        DebuggedVariables::Members { first: 0, variables: Err(reason), .. },
    ] = all.as_slice()
    else {
        panic!("{all:?}")
    };
    assert_eq!((*answered_for, scopes.first().and_then(|scope| scope.variables), *set), (frame_id, Some(locals), locals));
    assert_eq!(variables.iter().map(|listed: &DebuggedVariable| listed.name.as_str()).collect::<Vec<_>>(), ["total"]);
    assert!(reason.contains("no pears"), "{reason}");
}
