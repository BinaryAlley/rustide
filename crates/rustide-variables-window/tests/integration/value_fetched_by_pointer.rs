//! Integration tests for what resting the pointer on a member asks of the debugger, and what the box shows meanwhile (VARIABLES-103).

use std::time::Duration;

use rustide_debug_adapter::AdapterRequest;
use rustide_user_interface::{DebugService, ValueEnding, ValueRequester};
use serde_json::{Value, json};

use crate::{
    value_shell::{CART, VALUE, ValueShell},
    variables_shell::{AUTOS, LOCALS, VariablesShell, parts_asked, plain, text_in, with_members},
};

/// How many milliseconds the box waits before it opens without the value (VARIABLES-103).
const PATIENCE: u64 = 300;

/// The number of the set with the members of `basket`.
const BASKET: u32 = 2;

/// The number of the set with the members of `this`.
const THIS: u32 = 3;

/// The number of the set with the members of `basket.Label`.
const LABEL: u32 = 4;

/// What a debugger is told before a test asks it.
type Preparation = fn(&VariablesShell);

/// Returns the members of `basket`.
fn basket_members() -> Vec<Value> {
    vec![with_members("Label", "Label", LABEL, 1)]
}

/// Pauses a program with a number, a basket with a label that has a length, and the object that has a total.
///
/// # Errors
///
/// Returns what could not be set up or did not happen.
fn with_basket() -> Result<ValueShell, String> {
    let variables = vec![with_members("this", "Cart", THIS, 1), plain("count", "3", "int"), with_members("basket", "Basket", BASKET, 1)];
    let shell = ValueShell::paused_with(variables)?;
    shell.shell.fake_adapter.set_variables(BASKET, basket_members());
    shell.shell.fake_adapter.set_variables(THIS, vec![plain("_total", "7", "int")]);
    shell.shell.fake_adapter.set_variables(LABEL, vec![plain("Length", "4", "int")]);
    Ok(shell)
}

/// Returns how often the members of `basket`, of `this` and of `basket.Label` were asked for.
fn counts(shell: &ValueShell) -> [usize; 3] {
    [BASKET, THIS, LABEL].map(|set| parts_asked(&shell.program, set).len())
}

/// Returns the names in the rows of the box.
fn names(shell: &ValueShell) -> Vec<String> {
    shell.shell.names(VALUE)
}

/// Lets `milliseconds` pass.
fn let_pass(shell: &ValueShell, milliseconds: u64) {
    shell.shell.context.executor().advance_clock(Duration::from_millis(milliseconds));
    shell.shell.context.run_until_parked();
}

/// Lets the debugger give the answers that it held back, and waits until the members of `basket` have come.
fn answer_late(shell: &ValueShell) -> bool {
    shell.program.answer_late();
    shell.shell.wait_until(VariablesShell::is_settled)
}

/// Covers VARIABLES-103: resting on a member fetches the row that it is in, once in a pause, and opens no row in Locals or Autos.
#[test]
fn find_when_the_pointer_rests_on_a_member_should_fetch_it_once() {
    // Arrange
    let shell = with_basket().expect("the program pauses");
    let windows = || [LOCALS, AUTOS].map(|state| shell.shell.names(state));
    let before = windows();

    // Act
    let is_found = shell.ask("Label", ValueRequester::Pointer).is_some();
    let found = shell.ask("Label", ValueRequester::Pointer);
    let of_label = (shell.rows(), counts(&shell));
    let of_total = shell.ask("_total", ValueRequester::Pointer);

    // Assert
    assert!(is_found && found.is_some() && of_total.is_some());
    assert_eq!(of_label, (vec![("basket.Label".to_owned(), "{Label}".to_owned())], [1, 0, 0]));
    assert_eq!((names(&shell), counts(&shell)), (vec!["_total".to_owned()], [1, 1, 0]));
    assert_eq!(windows(), before);
}

/// Covers VARIABLES-103: what stands before the last name is fetched on the way, one after the other.
#[test]
fn find_when_the_pointer_rests_on_a_member_of_a_member_should_fetch_both() {
    // Arrange
    let shell = with_basket().expect("the program pauses");

    // Act
    let found = shell.ask("Length", ValueRequester::Pointer);

    // Assert
    assert!(found.is_some());
    assert_eq!((shell.rows(), counts(&shell)), (vec![("basket.Label.Length".to_owned(), "4".to_owned())], [1, 0, 1]));
}

/// Covers VARIABLES-100: the name that the box is about is the last one of the expression, so that the pointer can go on to the one before it.
#[test]
fn find_when_the_name_is_a_member_should_be_about_that_name_only() {
    // Arrange
    let shell = with_basket().expect("the program pauses");

    // Act
    let found = shell.ask("Label", ValueRequester::Pointer).expect("the member has a value");

    // Assert
    let start = CART.find("Label").unwrap_or_default();
    assert_eq!((found.range.start.get(), found.range.end.get()), (start, start + "Label".len()));
}

/// Covers VARIABLES-103: for a name that is there, that can have no value or that nothing has, in another file and without a pause, nothing is asked.
#[test]
fn find_when_no_value_can_be_fetched_should_ask_for_nothing() {
    // Arrange
    let shell = with_basket().expect("the program pauses");
    let count = |waiting: &ValueShell| waiting.program.requests().len();
    let before = count(&shell);

    // Act
    let of_names = ["count", "Add", "{"].map(|name| shell.ask(name, ValueRequester::Pointer).is_some());
    let elsewhere = shell.begin_asking_in(&shell.cart().with_file_name("Other.cs"), "Label", ValueRequester::Pointer);
    shell.shell.wait_until(|_| elsewhere.borrow().is_some());
    let while_paused = count(&shell);
    shell.program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
    let runs = shell.shell.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("running")));
    let while_running = shell.ask("Label", ValueRequester::Pointer).is_some();

    // Assert
    assert_eq!((of_names, runs, while_running), ([true, false, false], true, false));
    assert!(matches!(&*elsewhere.borrow(), Some(None)), "{elsewhere:?}");
    assert_eq!((while_paused, count(&shell)), (before, before));
}

/// Covers VARIABLES-103: what comes after the pointer has gone on is kept without a box, and is there when the pointer comes back.
#[test]
fn find_when_the_pointer_has_gone_on_should_keep_what_comes() {
    // Arrange
    let shell = with_basket().expect("the program pauses");
    shell.shell.fake_adapter.hold_next_answer(BASKET, json!({"variables": basket_members()}));
    let (resting, answer) = shell.rest_on("Label");
    let is_asked = shell.shell.wait_until(|_| counts(&shell) == [1, 0, 0]);

    // Act
    drop(resting);
    let has_come = answer_late(&shell);
    let_pass(&shell, PATIENCE);
    let is_shown = shell.is_shown();
    let back = shell.ask("Label", ValueRequester::Pointer);

    // Assert
    assert_eq!((is_asked, has_come, is_shown), (true, true, false));
    assert!(answer.borrow().is_none() && back.is_some());
    assert_eq!((names(&shell), counts(&shell)), (vec!["basket.Label".to_owned()], [1, 0, 0]));
}

/// Covers VARIABLES-103: while a slow property holds up one request there is no second one, and afterwards only the name that the pointer is on now is asked
/// for.
#[test]
fn find_when_another_request_is_slow_should_wait_and_ask_for_the_present_name_only() {
    for stays in [true, false] {
        // Arrange
        let shell = with_basket().expect("the program pauses");
        shell.shell.fake_adapter.hold_next_answer(BASKET, json!({"variables": basket_members()}));
        let (first, _) = shell.rest_on("Label");
        assert!(shell.shell.wait_until(|_| counts(&shell) == [1, 0, 0]), "stays: {stays}");
        drop(first);

        // Act
        let (second, answer) = shell.rest_on("_total");
        let meanwhile = counts(&shell);
        let kept = stays.then_some(second);
        let has_come = answer_late(&shell);
        let is_answered = !stays || shell.shell.wait_until(|_| answer.borrow().is_some());

        // Assert
        assert_eq!((meanwhile, has_come, is_answered), ([1, 0, 0], true, true), "stays: {stays}");
        assert_eq!(counts(&shell), [1, usize::from(stays), 0], "stays: {stays}");
        assert_eq!(shell.is_shown(), stays, "stays: {stays}");
        drop(kept);
    }
}

/// Covers VARIABLES-103: only when the value takes a moment does the box open without it, and it gets the value when that comes.
#[test]
fn find_when_the_value_takes_long_should_say_that_it_is_loading() {
    // Arrange
    let shell = with_basket().expect("the program pauses");
    shell.shell.fake_adapter.hold_next_answer(BASKET, json!({"variables": basket_members()}));
    let answer = shell.begin_asking("Label", ValueRequester::Pointer);
    shell.shell.wait_until(|_| counts(&shell) == [1, 0, 0]);

    // Act
    let_pass(&shell, PATIENCE - 1);
    let too_early = (answer.borrow().is_some(), shell.is_shown());
    let_pass(&shell, 1);
    let found = answer.take().flatten();
    let loading = shell.shell.state(VALUE);
    let has_come = answer_late(&shell);

    // Assert
    assert_eq!(too_early, (false, false));
    let found = found.expect("the box opens");
    assert!(text_in(&loading, "message").contains("Loading"), "{loading}");
    assert_eq!((loading.get("isShown"), loading.get("isFetching")), (Some(&json!(true)), Some(&json!(true))));
    assert_eq!((has_come, names(&shell), counts(&shell)), (true, vec!["basket.Label".to_owned()], [1, 0, 0]));
    assert!(!found.until.is_ready());
}

/// Covers VARIABLES-103 and VARIABLES-100: when it turns out that there is no value, the open box ends so that the one about the symbol can come.
#[test]
fn value_when_nothing_has_the_name_after_loading_should_make_room() {
    // Arrange
    let shell = with_basket().expect("the program pauses");
    shell.shell.fake_adapter.hold_next_answer(BASKET, json!({"variables": [plain("Name", "4", "int")]}));
    let answer = shell.begin_asking("Label", ValueRequester::Pointer);
    shell.shell.wait_until(|_| counts(&shell) == [1, 0, 0]);
    let_pass(&shell, PATIENCE);
    let found = answer.take().flatten().expect("the box opens");
    let ending = shell.ending_of(found.until);

    // Act
    shell.program.answer_late();
    let has_ended = shell.shell.wait_until(|_| ending.get().is_some());

    // Assert
    assert_eq!((has_ended, ending.get(), shell.is_shown()), (true, Some(ValueEnding::NoValue), false));
}

/// Covers VARIABLES-103: a row that the debugger refused to list, or in which nothing has the name, is asked for once in a pause and again in the next.
#[test]
fn find_when_there_is_no_value_should_not_ask_again_in_the_pause() {
    let cases: [(&str, Preparation); 2] = [
        ("refused", |shell| shell.fake_adapter.refuse("variables", "the pears are gone")),
        ("no such member", |shell| shell.fake_adapter.set_variables(BASKET, vec![plain("Name", "4", "int")])),
    ];
    for (case, prepare) in cases {
        // Arrange
        let shell = with_basket().expect("the program pauses");
        prepare(&shell.shell);

        // Act
        let found = [(); 2].map(|()| shell.ask("Label", ValueRequester::Pointer).is_some());

        // Assert
        assert_eq!((found, counts(&shell), shell.is_shown()), ([false, false], [1, 0, 0], false), "case: {case}");
    }
}

/// Covers VARIABLES-103 with DEBUGRUN-027: Continue goes before what the pointer asked for. When the debugger refuses to run on, only a pointer that still
/// rests there asks again.
#[test]
fn find_when_the_user_continues_should_cancel_the_request_first() {
    for stays in [true, false] {
        // Arrange
        let shell = with_basket().expect("the program pauses");
        shell.shell.fake_adapter.refuse("continue", "no pears");
        shell.shell.fake_adapter.hold_next_answer(BASKET, json!({"variables": []}));
        let (resting, answer) = shell.rest_on("Label");
        assert!(shell.shell.wait_until(|_| counts(&shell) == [1, 0, 0]), "stays: {stays}");
        let kept = stays.then_some(resting);
        // The application lets go of a request in its next turn, which comes before anything that the debugger answers later. The scheduler of the tests
        // takes the turns in any order.
        shell.shell.context.run_until_parked();

        // Act
        let resumed = shell.shell.context.update(|app| DebugService::global(app).update(app, DebugService::resume));
        let position = |is_wanted: fn(&AdapterRequest) -> bool| shell.program.requests().iter().position(is_wanted);
        let is_refused =
            shell.shell.wait_until(|waiting| position(|request| matches!(request, AdapterRequest::Resume { .. })).is_some() && waiting.is_settled());
        let is_answered = !stays || shell.shell.wait_until(|_| answer.borrow().is_some());

        // Assert
        let cancelled = position(|request| matches!(request, AdapterRequest::Cancel { .. }));
        let continued = position(|request| matches!(request, AdapterRequest::Resume { .. }));
        assert_eq!((resumed, is_refused, is_answered), (Ok(()), true, true), "stays: {stays}");
        assert!(cancelled.is_some() && cancelled < continued, "stays: {stays}: {cancelled:?}, {continued:?}");
        assert_eq!(counts(&shell), [1 + usize::from(stays), 0, 0], "stays: {stays}");
        drop(kept);
    }
}
