//! Hostile-input tests for messages of a debugger whose lists and objects lie too deep in each other, in the whole workbench
//! (specs/debugger/running-and-stepping.md, DEBUGRUN-025, DEBUGRUN-026 and DEBUGRUN-125; VARIABLES-062), written from the specification by a session that knows
//! no implementation.

use serde_json::{Value, json};

use crate::{
    exception_limits_shell::{EXCEPTION, beginning_of},
    variables_limits_shell::{AUTOS, FRAME_SET, LOCALS, VariablesLimitsShell, plain, text_in},
};

/// How many lists lie in each other in the messages of these tests: more than Rustide takes, and few enough for the stack of the fake debugger.
const TOO_DEEP: usize = 200;

/// Returns [`TOO_DEEP`] lists, each inside the one before.
fn deep() -> Value {
    (0..TOO_DEEP).fold(json!([]), |inner, _| json!([inner]))
}

/// Returns the field `field` of the session.
fn session(paused: &VariablesLimitsShell, field: &str) -> Value {
    paused.shell.state("debug.session").get(field).cloned().unwrap_or_default()
}

/// Returns how often the output says that a message was too long or nested too deeply.
fn times_left_out(paused: &VariablesLimitsShell) -> usize {
    let output = paused.shell.state("output.text").to_string();
    output.matches("too long").count() + output.matches("nested too deeply").count()
}

/// Lets the program write `text`, and waits until the output has it, so that everything the debugger sent before has been read, or until the session is over.
fn write_and_wait(paused: &VariablesLimitsShell, text: &str) -> bool {
    paused.program.write("stdout", &format!("{text}\n"));
    paused.wait_until(|waiting| waiting.shell.state("output.text").to_string().contains(text) || session(waiting, "state") == json!("stopped"));
    session(paused, "state") != json!("stopped")
}

/// Covers DEBUGRUN-026 with VARIABLES-062: the answer about the variables is nested too deeply. Locals and Autos say so in place of the rows, the session stays
/// paused, and at the next pause ordinary variables are there again.
#[test]
fn variables_when_the_answer_is_nested_too_deeply_should_say_why_and_be_there_at_the_next_pause() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(vec![plain("pears", "12", "int")]).expect("the program pauses");
    paused.shell.fake_adapter.answer_set_with(FRAME_SET, json!({"variables": [plain("pears", "13", "int")], "more": deep()}));

    // Act
    let pausing = paused.begin_pause();
    let is_answered = paused.wait_until(|waiting| {
        !text_in(&waiting.shell.state(LOCALS), "message").is_empty() && waiting.is_settled() || session(waiting, "state") == json!("stopped")
    });
    let messages = [LOCALS, AUTOS].map(|state| text_in(&paused.shell.state(state), "message").to_lowercase());
    let after_the_answer = paused.shell.state("debug.session");
    paused.shell.fake_adapter.answer_set_with(FRAME_SET, json!({"variables": [plain("pears", "14", "int")]}));

    // Assert
    assert_eq!((pausing, is_answered, after_the_answer.get("state")), (Ok(()), true, Some(&json!("paused"))), "{after_the_answer}");
    assert!(messages.iter().all(|message| message.contains("nested too deeply")), "{messages:?}");
    assert_eq!(paused.pause(), Ok(()));
    assert_eq!(text_in(&paused.row("pears"), "value"), "14", "{}", paused.told(LOCALS));
}

/// Covers DEBUGRUN-026: events that are nested too deeply are left out like very long ones. The output says so once in a session, and the session goes on.
#[test]
fn events_when_they_are_nested_too_deeply_should_be_left_out_and_told_once() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(Vec::new()).expect("the program pauses");
    let before = times_left_out(&paused);

    // Act
    for text in ["the first persimmon", "the second persimmon"] {
        paused.program.report("output", json!({"category": "stdout", "output": text, "data": deep()}));
    }
    let goes_on = write_and_wait(&paused, "written after the deep events");

    // Assert
    assert!(goes_on, "{}", paused.shell.state("debug.session"));
    let output = paused.shell.state("output.text").to_string();
    assert_eq!((before, times_left_out(&paused), output.contains("persimmon")), (0, 1, false), "{output}");
    assert_eq!(paused.pause(), Ok(()));
}

/// Covers DEBUGRUN-026 (what the session takes from an event that is left out is what its name alone tells): a pause that is told in a message nested too
/// deeply is a pause without a reason, and the next one is as every other.
#[test]
fn pause_when_its_event_is_nested_too_deeply_should_be_one_without_a_reason() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(Vec::new()).expect("the program pauses");
    let count = session(&paused, "pauseCount").as_u64().unwrap_or_default();

    // Act
    paused.program.report("stopped", json!({"reason": "exception", "threadId": 1, "allThreadsStopped": true, "more": deep()}));
    let goes_on = write_and_wait(&paused, "written after the deep pause");
    let after = ["state", "pauseReason", "pauseCount"].map(|field| session(&paused, field));

    // Assert
    assert!(goes_on, "{}", paused.shell.state("debug.session"));
    assert_eq!(after, [json!("paused"), json!("unknown"), json!(count + 1)]);
    assert_eq!((paused.pause(), session(&paused, "pauseReason")), (Ok(()), json!("breakpoint")));
}

/// Covers DEBUGRUN-125 with DEBUGRUN-025 and DEBUGRUN-026: the exception of a pause is nested too deeply. The output "Debug" says too that there are too many
/// inside each other to show them.
#[test]
fn output_when_the_exception_is_nested_too_deeply_should_say_so() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(Vec::new()).expect("the program pauses");
    paused.shell.fake_adapter.set_exception(json!({
        "breakMode": "unhandled", "description": "", "exceptionId": "CLR/Shop.CartException",
        "details": {"evaluateName": "$exception", "fullTypeName": "Shop.CartException", "message": "empty", "innerException": [], "more": deep()},
    }));

    // Act
    paused.program.pause("exception");
    let is_over = paused.wait_until(|waiting| waiting.shell.state(EXCEPTION).get("heading").is_some() || session(waiting, "state") == json!("stopped"));

    // Assert
    assert_eq!((is_over, session(&paused, "state")), (true, json!("paused")), "{}", paused.shell.state("debug.session"));
    let output = paused.shell.state("output.text").to_string();
    assert!(output.to_lowercase().contains("too many exceptions"), "{}", beginning_of(&output));
}
