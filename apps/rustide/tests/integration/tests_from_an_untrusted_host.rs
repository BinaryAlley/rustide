//! Integration tests for what Rustide does with a test host that it cannot trust: one that says what was not asked for, writes what is no message, sends
//! texts of any length, does not answer or ends (TESTEXP-039 and TESTEXP-130), against a real workbench whose hosts a program plays.

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::test_explorer_shell::{
    ADDS, COUNTS, FAILURE, REMOVES, RUN, SHOP_TESTS, ShopFiles, ShopTest, TESTS, TestsShell, WINDOW, discovered, discovery_lines, host_line, host_line_for,
    objects_holding, output_line, result_of, results_line, run_response_line, run_started_line, texts_in,
};

/// The number of another request than any that Rustide sent.
const OTHER_REQUEST: &str = "4000000000";

/// How many characters of a text the state holds at most (TESTEXP-130).
const LONGEST_TEXT: usize = 4_096;

/// Returns the number of objects in the list of tests that hold a name below the namespace of `Shop`: the rows of its tests, and of its classes if they
/// carry such a name.
fn named_row_count(shell: &TestsShell) -> usize {
    /// Counts the objects of `value` that hold such a name.
    fn count(value: &Value) -> usize {
        match value {
            Value::Object(fields) => {
                usize::from(fields.values().any(|field| field.as_str().is_some_and(|text| text.starts_with("Shop.Tests."))))
                    + fields.values().map(count).sum::<usize>()
            }
            Value::Array(items) => items.iter().map(count).sum(),
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => 0,
        }
    }
    count(&shell.state(TESTS))
}

/// Returns why the row `unfinished` does not show a test that failed with a message of its own (TESTEXP-036), or nothing when it does. The row has to agree
/// with the row `failed`, of a test that the host said had failed with [`FAILURE`], in something that tells that row from the row `passed`, and to hold a
/// text of its own where the row `failed` holds its message.
fn shown_as_ended(unfinished: Option<Value>, failed: Option<Value>, passed: Option<Value>) -> Result<(), String> {
    let fields_of = |row: Option<Value>| row.and_then(|value| value.as_object().cloned()).ok_or("a test is not in the list");
    let (unfinished_row, failed_row, passed_row) = (fields_of(unfinished)?, fields_of(failed)?, fields_of(passed)?);
    let is_shown_as_failed =
        failed_row.iter().any(|(name, value)| passed_row.get(name) != Some(value) && unfinished_row.get(name) == Some(value) && !value.is_null());
    let has_message_of_its_own = failed_row.iter().any(|(name, value)| {
        let own = unfinished_row.get(name).and_then(Value::as_str).unwrap_or_default();
        value.as_str().is_some_and(|message| message.contains(FAILURE)) && !own.is_empty() && !own.contains(FAILURE)
    });
    match (is_shown_as_failed, has_message_of_its_own) {
        (true, true) => Ok(()),
        (false, _) => Err(format!("{unfinished_row:?} is not shown as failed, as {failed_row:?} is")),
        (true, false) => Err(format!("{unfinished_row:?} has no message where {failed_row:?} has one")),
    }
}

/// Returns whether `value` holds, at any depth, a field that is `true` and whose name says that something was cut. A shortcut is no cut.
fn says_that_a_text_was_cut(value: &Value) -> bool {
    let names_a_cut = |name: &str| name.to_lowercase().replace("shortcut", "").contains("cut");
    match value {
        Value::Object(fields) => fields.iter().any(|(name, field)| (names_a_cut(name) && field == &json!(true)) || says_that_a_text_was_cut(field)),
        Value::Array(items) => items.iter().any(says_that_a_text_was_cut),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
    }
}

/// Covers TESTEXP-130: a message for another request, a result or a start for a test that Rustide was not told of, a second response and anything after
/// the response are left out without an error, and what belongs to the run is shown.
#[test]
fn run_when_the_host_says_what_was_not_asked_for_should_leave_it_out_and_show_the_rest() {
    // Arrange
    let unknown = "shop-tests|net10.0|999";
    let ended_elsewhere =
        json!({ "outcome": "failed", "missingTestCount": 4, "notBuiltProjectPaths": ["MARKER-OTHER-RESPONSE.csproj"], "durationMilliseconds": 1 });
    let ended_twice =
        json!({ "outcome": "failed", "missingTestCount": 4, "notBuiltProjectPaths": ["MARKER-SECOND-RESPONSE.csproj"], "durationMilliseconds": 1 });
    let for_another_request =
        json!({ "startedTestIdentifiers": [COUNTS.identifier], "results": [result_of(ADDS.identifier, "failed", Some("MARKER-OTHER-REQUEST"))] });
    let lines = [
        run_started_line(4),
        host_line_for(OTHER_REQUEST, "testResultsNotification", &for_another_request),
        host_line_for(OTHER_REQUEST, "testOutputNotification", &json!({ "outputs": [{ "severity": "error", "text": "MARKER-OTHER-OUTPUT" }] })),
        host_line_for(OTHER_REQUEST, "runTestsResponse", &ended_elsewhere),
        results_line(
            &["shop-tests|net10.0|998", ADDS.identifier],
            &[
                result_of(unknown, "failed", Some("MARKER-UNKNOWN-TEST")),
                result_of(ADDS.identifier, "passed", None),
                result_of(REMOVES.identifier, "failed", Some(FAILURE)),
            ],
        ),
        run_response_line("completed"),
        host_line("runTestsResponse", &ended_twice),
        results_line(&[COUNTS.identifier], &[result_of(ADDS.identifier, "failed", Some("MARKER-AFTER-THE-RESPONSE"))]),
        output_line("error", "MARKER-OUTPUT-AFTER-THE-RESPONSE"),
    ];
    let shell = TestsShell::open(&lines).expect("the solution opens and its tests are found");
    let row_count_before = named_row_count(&shell);

    // Act
    let started = shell.run("test.run-all", &[]);
    let has_ended = shell.wait_for_the_end_of_the_run();
    shell.run("output.select-source", &[("name", "Tests")]);
    shell.settle();

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }) && has_ended, "{started:?}: {} with the hosts {:?}", shell.state(RUN), shell.started_hosts());
    assert!(shell.state(TESTS).to_string().contains(FAILURE), "the result of the run is not shown: {}", shell.state(TESTS));
    for marker in [
        "MARKER-OTHER-REQUEST",
        "MARKER-OTHER-OUTPUT",
        "MARKER-OTHER-RESPONSE",
        "MARKER-UNKNOWN-TEST",
        "MARKER-SECOND-RESPONSE",
        "MARKER-AFTER-THE-RESPONSE",
        "MARKER-OUTPUT-AFTER-THE-RESPONSE",
    ] {
        assert_eq!(shell.states_with(marker), Vec::<&str>::new(), "{marker} is shown");
    }
    assert_eq!(named_row_count(&shell), row_count_before, "the list has other rows than before: {}", shell.state(TESTS));
    assert_eq!(shell.is_running(), Some(false));
}

/// Covers TESTEXP-130: a test named twice for one project and target framework is one test, and the later naming replaces the earlier, in one list of the
/// host and from one list to the next.
#[test]
fn open_when_the_host_names_a_test_twice_should_show_it_once_as_it_was_named_last() {
    // Arrange
    let discovery = |files: &ShopFiles| {
        let named = |test: ShopTest, method: &str| {
            let mut naming = discovered(test, files);
            naming["fullyQualifiedName"] = json!(format!("Shop.Tests.CartTests.{method}"));
            naming["name"] = json!(method);
            naming["methodName"] = json!(method);
            naming
        };
        let first_list = vec![named(ADDS, "First_naming"), named(REMOVES, "Earlier_in_the_list"), named(REMOVES, "Later_in_the_list")];
        discovery_lines(files, &[first_list, vec![named(ADDS, "Later_naming")]])
    };

    // Act
    let shell = TestsShell::open_answering(discovery, "Later_naming", &[]).expect("the solution opens and its tests are found");
    shell.settle();

    // Assert
    let tests = shell.state(TESTS);
    for (earlier, later) in [("First_naming", "Later_naming"), ("Earlier_in_the_list", "Later_in_the_list")] {
        assert_eq!(shell.states_with(earlier), Vec::<&str>::new(), "the earlier naming is shown");
        assert_eq!(objects_holding(&tests, &format!("Shop.Tests.CartTests.{later}")).len(), 1, "{later}: {tests}");
    }
}

/// Covers TESTEXP-130 and TESTEXP-039: a line that is not a message of this version ends the run as broken off. What came before it stays, nothing after
/// it is taken, and the tests without a result are shown as failed with a message (TESTEXP-036).
#[test]
fn run_when_a_line_of_the_host_is_no_message_of_this_version_should_end_the_run_as_broken_off() {
    // Arrange
    let cases = [
        ("a line that is no JSON", "the tests ran fine, trust me".to_owned()),
        (
            "a message with a field that this version does not have",
            host_line("testResultsNotification", &json!({ "startedTestIdentifiers": [], "results": [], "attachments": [] })),
        ),
        ("a message of a kind that this version does not have", host_line("testAttachmentsNotification", &json!({ "attachments": [] }))),
    ];

    for (case, line) in cases {
        let lines = [
            run_started_line(4),
            results_line(
                &[ADDS.identifier, REMOVES.identifier, COUNTS.identifier],
                &[result_of(ADDS.identifier, "passed", None), result_of(REMOVES.identifier, "failed", Some(FAILURE))],
            ),
            line,
            results_line(&[], &[result_of(COUNTS.identifier, "failed", Some("MARKER-AFTER-THE-LINE"))]),
            run_response_line("completed"),
        ];
        let shell = TestsShell::open(&lines).expect("the solution opens and its tests are found");

        // Act
        let started = shell.run("test.run-all", &[]);
        let has_ended = shell.wait_for_the_end_of_the_run();
        shell.settle();

        // Assert
        assert!(matches!(started, CommandOutcome::Started { .. }) && has_ended, "case: {case}: {started:?}: {}", shell.state(RUN));
        assert_eq!(shell.states_with("MARKER-AFTER-THE-LINE"), Vec::<&str>::new(), "case: {case}: what came after the line is shown");
        assert_eq!(shown_as_ended(shell.row(COUNTS), shell.row(REMOVES), shell.row(ADDS)), Ok(()), "case: {case}");
    }
}

/// Covers TESTEXP-130: the state cuts a text after 4,096 characters and says so, and a text is shown as text whatever characters it holds.
#[test]
fn select_when_a_result_has_a_very_long_text_should_show_its_first_4096_characters_and_say_that_it_was_cut() {
    // Arrange
    let kept = "a".repeat(LONGEST_TEXT);
    let long_text = format!("{kept}{}", "q".repeat(6_000));
    let past_the_cut = format!("{}q", "a".repeat(16));
    let strange_text = "MARKER \u{0}\u{1b}[31m<b>&amp;</b> é𝄞";
    let mut long_result = result_of(REMOVES.identifier, "failed", Some(&long_text));
    long_result["stackTrace"] = json!(long_text);
    long_result["standardOutput"] = json!(long_text);
    let lines = [
        run_started_line(4),
        results_line(&[REMOVES.identifier, COUNTS.identifier], &[long_result, result_of(COUNTS.identifier, "failed", Some(strange_text))]),
        output_line("warning", &long_text),
        run_response_line("completed"),
    ];
    let shell = TestsShell::open(&lines).expect("the solution opens and its tests are found");
    let started = shell.run("test.run-all", &[]);
    let has_ended = shell.wait_for_the_end_of_the_run();
    shell.run("view.test-explorer", &[]);

    // Act
    let selected_long = shell.run("test.select", &[("fullNames", REMOVES.full_name)]);
    let with_long_text = [shell.state(TESTS), shell.state(WINDOW)];
    let selected_strange = shell.run("test.select", &[("fullNames", COUNTS.full_name)]);
    let with_strange_text = shell.state(WINDOW);

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }) && has_ended, "{started:?}: {}", shell.state(RUN));
    assert_eq!((selected_long, selected_strange), (CommandOutcome::Completed, CommandOutcome::Completed));
    let long_texts: Vec<&str> = with_long_text.iter().flat_map(texts_in).collect();
    assert!(long_texts.iter().any(|text| text.contains(&kept)), "the first {LONGEST_TEXT} characters are not shown");
    assert!(!long_texts.iter().any(|text| text.contains(&past_the_cut)), "a text goes on after {LONGEST_TEXT} characters");
    assert!(with_long_text.iter().any(says_that_a_text_was_cut), "nothing says that a text was cut");
    assert!(!says_that_a_text_was_cut(&with_strange_text), "a short text is said to be cut: {with_strange_text}");
    let strange_row = shell.row(COUNTS).expect("the test is in the list");
    let shown: Vec<&str> = texts_in(&strange_row).into_iter().chain(texts_in(&with_strange_text)).collect();
    assert!(shown.iter().any(|text| text.contains("[31m<b>&amp;</b> é𝄞")), "the text is not shown as it was written: {strange_row} and {with_strange_text}");
}

/// Covers TESTEXP-039 and TESTEXP-036: when the host ends without having said how the run ended, the run ends as broken off. The results that arrived
/// stay, and the tests without one are shown as failed with a message.
#[test]
fn run_when_the_host_ends_without_a_response_should_end_the_run_and_show_the_unfinished_tests_as_failed() {
    // Arrange
    let lines = [
        run_started_line(4),
        results_line(
            &[ADDS.identifier, REMOVES.identifier, COUNTS.identifier],
            &[result_of(ADDS.identifier, "passed", None), result_of(REMOVES.identifier, "failed", Some(FAILURE))],
        ),
    ];
    let shell = TestsShell::open(&lines).expect("the solution opens and its tests are found");
    shell.host.end_after_a_run().expect("this can be noted");

    // Act
    let started = shell.run("test.run-all", &[]);
    let has_ended = shell.wait_for_the_end_of_the_run();
    shell.settle();

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }) && has_ended, "{started:?}: {} with the hosts {:?}", shell.state(RUN), shell.started_hosts());
    assert!(shell.state(TESTS).to_string().contains(FAILURE), "the result that arrived is not shown: {}", shell.state(TESTS));
    assert_eq!(shown_as_ended(shell.row(COUNTS), shell.row(REMOVES), shell.row(ADDS)), Ok(()));
    for test in SHOP_TESTS {
        assert!(shell.row(test).is_some(), "{} is not in the list any more", test.full_name);
    }
}

/// Covers TESTEXP-039 and TESTEXP-036: Cancel always works. A host that does not say that the run has ended when it is asked to stop is ended, the run
/// ends all the same, and the result that had arrived stays.
#[test]
fn cancel_when_the_host_does_not_answer_should_end_the_run_all_the_same() {
    // Arrange
    let lines = [run_started_line(4), results_line(&[ADDS.identifier, REMOVES.identifier], &[result_of(REMOVES.identifier, "failed", Some(FAILURE))])];
    let shell = TestsShell::open(&lines).expect("the solution opens and its tests are found");
    shell.host.read_on().expect("this can be noted");
    let started = shell.run("test.run-all", &[]);
    let is_going_on = shell.wait_until(|waiting| waiting.state(TESTS).to_string().contains(FAILURE));
    let was_running = shell.is_running();

    // Act
    let cancelled = shell.run("test.cancel", &[]);
    let has_ended = shell.wait_for_the_end_of_the_run();

    // Assert
    assert!(matches!(started, CommandOutcome::Started { .. }) && is_going_on, "{started:?}: {} with the hosts {:?}", shell.state(RUN), shell.started_hosts());
    assert_eq!((was_running, cancelled), (Some(true), CommandOutcome::Completed));
    assert!(has_ended, "the run goes on: {}", shell.state(RUN));
    assert!(shell.state(TESTS).to_string().contains(FAILURE), "the result that had arrived is gone: {}", shell.state(TESTS));
}
