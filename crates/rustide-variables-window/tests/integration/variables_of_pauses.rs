//! Integration tests for what Locals and Autos show from pause to pause (VARIABLES-005 to VARIABLES-011, VARIABLES-060 to VARIABLES-064).

use rustide_commands::CommandOutcome;
use rustide_debug_adapter::{AdapterRequest, VariableSetId, fixtures::ReceivedMessage};
use rustide_user_interface::DebugService;
use serde_json::{Value, json};

use crate::variables_shell::{AUTOS, LOCALS, VariablesShell, frame, parts_asked, plain, text_in, with_members};

/// The length of a text that alone makes an answer of the debugger too long, which is one of more than 16 MiB (DEBUGRUN-026).
const LONG_TEXT_LENGTH: usize = 17_000_000;

/// Covers VARIABLES-005, VARIABLES-007 and VARIABLES-010: the variables are listed as the debugger tells them and in its order, stay dimmed while the program
/// runs, and go with the session.
#[test]
fn locals_when_a_program_is_paused_runs_and_ends_should_follow_it() {
    // Arrange
    let variables = vec![plain("$exception", "{Shop.CartException}", "Shop.CartException"), plain("name", "\"pear\"", "string"), plain("price", "4", "int")];
    let without_a_session = VariablesShell::new().expect("the shell can be set up").rows(LOCALS);

    // Act
    let (shell, program) = VariablesShell::paused_with(variables).expect("the program pauses");
    let paused: Vec<[String; 3]> = shell.rows(LOCALS).iter().map(|row| ["name", "value", "type"].map(|field| text_in(row, field))).collect();
    let dimmed_while_paused = shell.names_with("isDimmed");
    program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
    let is_dimmed = shell.wait_until(|waiting| waiting.names_with("isDimmed").len() == 3);
    program.exit(0);
    let is_empty = shell.wait_until(|waiting| waiting.rows(LOCALS).is_empty());

    // Assert
    assert_eq!(without_a_session, Vec::<Value>::new());
    let expected = [["$exception", "{Shop.CartException}", "Shop.CartException"], ["name", "\"pear\"", "string"], ["price", "4", "int"]];
    assert_eq!(paused, expected.map(|row| row.map(str::to_owned)));
    assert_eq!((dimmed_while_paused, is_dimmed, is_empty), (Vec::new(), true, true));
}

/// Covers VARIABLES-004, VARIABLES-008 and VARIABLES-061: members are fetched only when their row is opened, a hundred at a time, and at the next pause as many
/// again. What is closed is not fetched any more.
#[test]
fn toggle_row_when_a_value_has_many_members_should_fetch_them_in_parts() {
    // Arrange
    let (shell, program) = VariablesShell::paused_with(vec![with_members("many", "int[250]", 2, 250)]).expect("the program pauses");
    shell.fake_adapter.set_variables(2, (0..250).map(|index| plain(&format!("[{index}]"), "0", "int")).collect());
    let before = parts_asked(&program, 2);

    // Act
    let opened = shell.toggle("many");
    let after_opening = shell.state(LOCALS);
    let more = shell.part(LOCALS, 101, 5).pointer("/rows/0").cloned().unwrap_or_default();
    let fetched = shell.run("variables.toggle-row", &[("row", &text_in(&more, "id"))]);
    shell.wait_until(VariablesShell::is_settled);
    let after_more = shell.state(LOCALS).get("rowCount").cloned();
    let asked_once = parts_asked(&program, 2);
    shell.pause(&program).expect("the program pauses");
    let next_pause = shell.state(LOCALS).get("rowCount").cloned();
    let asked_twice = parts_asked(&program, 2);
    shell.toggle("many");
    let closed = shell.names(LOCALS);
    shell.pause(&program).expect("the program pauses");

    // Assert
    assert_eq!((before, opened, fetched), (Vec::new(), CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(after_opening.get("rowCount"), Some(&json!(102)), "the value, a hundred members and the row for more");
    assert!(text_in(&more, "name").contains("100 of 250"), "{more}");
    assert_eq!((after_more, next_pause), (Some(json!(202)), Some(json!(202))));
    assert_eq!((asked_once.as_slice(), asked_twice.len()), ([(0, 100), (100, 100)].as_slice(), 4));
    assert_eq!(closed, ["many"]);
    assert_eq!(parts_asked(&program, 2).len(), 4, "a closed row is not fetched");
}

/// Covers VARIABLES-061: a part ends with the answer, also with fewer members than were asked for. The rest is asked for only when the last row is opened, at
/// the next pause as many parts again, and an answer without members ends the list.
#[test]
fn toggle_row_when_an_answer_is_short_should_ask_for_the_rest_only_when_the_last_row_is_opened() {
    // Arrange
    let (shell, program) = VariablesShell::paused_with(vec![with_members("many", "List", 2, 250)]).expect("the program pauses");
    let answer = |names: &[&str]| json!({"variables": names.iter().map(|name| plain(name, "0", "int")).collect::<Vec<Value>>()});
    shell.fake_adapter.answer_set_with(2, answer(&["a", "b"]));
    let open_more = || {
        let last = shell.rows(LOCALS).last().map_or_default(|row| text_in(row, "id"));
        shell.run("variables.toggle-row", &[("row", &last)]);
        shell.wait_until(VariablesShell::is_settled);
    };

    // Act
    shell.toggle("many");
    let (opened, asked_first) = (shell.names(LOCALS), parts_asked(&program, 2));
    open_more();
    let (more, asked_more) = (shell.names(LOCALS), parts_asked(&program, 2));
    shell.pause(&program).expect("the program pauses");
    let (next_pause, asked_next) = (shell.names(LOCALS), parts_asked(&program, 2));
    shell.fake_adapter.answer_set_with(2, answer(&[]));
    open_more();

    // Assert
    assert!(matches!(opened.as_slice(), [_, _, _, last] if last.contains("2 of 250")), "{opened:?}");
    assert_eq!(asked_first, [(0, 100)]);
    assert!(matches!(more.as_slice(), [_, _, _, _, _, last] if last.contains("4 of 250")), "{more:?}");
    assert_eq!(asked_more, [(0, 100), (2, 100)]);
    assert_eq!((next_pause, asked_next.get(2..)), (more, Some([(0, 100), (2, 100)].as_slice())));
    assert_eq!(shell.names(LOCALS), ["many", "a", "b", "a", "b"], "an empty answer ends the list");
}

/// Covers VARIABLES-061: at most 10,000 variables of a frame are kept. The last row says that there are more and cannot be opened.
#[test]
fn locals_when_a_frame_has_more_than_ten_thousand_variables_should_keep_the_first_of_them() {
    for (count, expected_rows) in [(10_000, 10_000), (10_001, 10_001), (20_000, 10_001)] {
        // Arrange
        let variables: Vec<Value> = (0..count).map(|index| plain(&format!("v{index}"), "0", "int")).collect();
        let shell = VariablesShell::new().expect("the shell can be set up");
        shell.fake_adapter.set_frames(vec![frame(1, "Add")]);
        shell.fake_adapter.answer_set_with(1, json!({"variables": variables}));
        let program = shell.begin().expect("the program runs");

        // Act
        shell.pause(&program).expect("the program pauses");

        // Assert
        let state = shell.part(LOCALS, 9_999, 5);
        let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        assert_eq!((state.get("rowCount"), rows.first().map(|row| text_in(row, "name"))), (Some(&json!(expected_rows)), Some("v9999".to_owned())), "{count}");
        if let Some(last) = rows.get(1) {
            assert!(text_in(last, "name").contains("more") && last.get("isExpanded").is_none(), "{count}: {last}");
            let refusal = shell.refusal("variables.toggle-row", &[("row", &text_in(last, "id"))]);
            assert!(refusal.contains("nothing inside"), "{count}: {refusal}");
        }
    }
}

/// Covers VARIABLES-061: the variables of all groups of a frame are listed in the order of the groups, and those of a group that the debugger tells twice once.
#[test]
fn locals_when_a_frame_has_several_groups_should_list_each_group_once() {
    // Arrange
    let shell = VariablesShell::new().expect("the shell can be set up");
    shell.fake_adapter.set_frames(vec![frame(1, "Add")]);
    shell.fake_adapter.set_scopes(vec![5, 0, 6, 5, 6]);
    shell.fake_adapter.set_variables(5, vec![plain("a", "1", "int")]);
    shell.fake_adapter.set_variables(6, vec![plain("b", "2", "int")]);
    let program = shell.begin().expect("the program runs");

    // Act
    shell.pause(&program).expect("the program pauses");

    // Assert
    assert_eq!(shell.names(LOCALS), ["a", "b"]);
    assert_eq!([5, 6].map(|set| parts_asked(&program, set).len()), [1, 1]);
}

/// Covers VARIABLES-061: at most 100 groups of a frame are asked for, and none after the one with which there are too many variables. The last row says that
/// there are more.
#[test]
fn locals_when_a_frame_has_very_many_groups_should_ask_for_a_hundred_at_most() {
    for (variables_of_each, groups_asked, expected_rows) in [(1, 100, 101), (4_000, 3, 10_001)] {
        // Arrange
        let shell = VariablesShell::new().expect("the shell can be set up");
        shell.fake_adapter.set_frames(vec![frame(1, "Add")]);
        shell.fake_adapter.set_scopes((1..=150).collect());
        for set in 1..=150 {
            shell.fake_adapter.set_variables(set, (0..variables_of_each).map(|index| plain(&format!("v{set}-{index}"), "0", "int")).collect());
        }
        let program = shell.begin().expect("the program runs");

        // Act
        shell.pause(&program).expect("the program pauses");

        // Assert
        let asked = (1..=150).filter(|set| !parts_asked(&program, *set).is_empty()).count();
        let last = shell.part(LOCALS, expected_rows - 1, 1).pointer("/rows/0").map_or_default(|row| text_in(row, "name"));
        assert_eq!((asked, shell.state(LOCALS).get("rowCount")), (groups_asked, Some(&json!(expected_rows))));
        assert!(last.contains("more"), "{last}");
    }
}

/// Covers IMMEDIATE-013: after an expression was evaluated the variables are asked for again in the same pause, the open rows stay open, and what the
/// expression changed counts as changed.
#[test]
fn locals_when_an_expression_was_evaluated_should_be_read_again() {
    // Arrange
    let locals = |depth: &str| vec![plain("depth", depth, "int"), with_members("cart", "Cart", 2, 1)];
    let (shell, program) = VariablesShell::paused_with(locals("4")).expect("the program pauses");
    shell.fake_adapter.set_variables(2, vec![plain("Count", "1", "int")]);
    shell.toggle("cart");
    let pause_count = shell.state("debug.session").get("pauseCount").cloned();
    let asked_before = parts_asked(&program, 1).len();
    shell.fake_adapter.set_values("depth = 9", &["9"]);
    shell.fake_adapter.set_variables(1, locals("9"));

    // Act
    let evaluated = shell.context.update(|app| DebugService::global(app).update(app, |service, context| service.evaluate("depth = 9".to_owned(), context)));
    let is_read_again = shell.wait_until(|waiting| waiting.value_of("depth") == "9" && waiting.is_settled());

    // Assert
    assert!(evaluated.is_ok() && is_read_again, "{:?}", shell.rows(LOCALS));
    assert_eq!(shell.names(LOCALS), ["depth", "cart", "Count"]);
    assert_eq!((shell.state("debug.session").get("pauseCount").cloned(), parts_asked(&program, 1).len()), (pause_count, asked_before + 1));
}

/// Covers VARIABLES-006 and VARIABLES-063: only a value with another text than at the pause before has changed, also below an open row, and of two variables
/// with one name each is compared with its own.
#[test]
fn locals_when_a_value_is_another_one_at_the_next_pause_should_say_that_it_changed() {
    // Arrange
    let locals = |total: &str, second: &str| {
        vec![plain("total", total, "int"), plain("step", "1", "int"), plain("step", second, "int"), with_members("cart", "Cart", 2, 1)]
    };
    let (shell, program) = VariablesShell::paused_with(locals("0", "2")).expect("the program pauses");
    shell.fake_adapter.set_variables(2, vec![plain("Count", "1", "int")]);
    shell.toggle("cart");
    let at_first = shell.names_with("isChanged");

    // Act
    let mut next = locals("12", "3");
    next.push(plain("fresh", "1", "int"));
    shell.fake_adapter.set_variables(1, next);
    shell.fake_adapter.set_variables(2, vec![plain("Count", "2", "int")]);
    shell.pause(&program).expect("the program pauses");
    let changed: Vec<String> = shell
        .rows(LOCALS)
        .iter()
        .filter(|row| row.get("isChanged") == Some(&json!(true)))
        .map(|row| text_in(row, "name") + "=" + &text_in(row, "value"))
        .collect();
    shell.pause(&program).expect("the program pauses");

    // Assert
    assert_eq!(at_first, Vec::<String>::new());
    assert_eq!(changed, ["total=12", "step=3", "Count=2"]);
    assert_eq!(shell.names_with("isChanged"), Vec::<String>::new(), "nothing has changed since the last pause");
}

/// Covers VARIABLES-008, VARIABLES-060 and VARIABLES-063: in another method all rows are closed and nothing has changed, also when the user chooses the frame.
#[test]
fn locals_when_the_current_frame_is_in_another_method_should_begin_anew() {
    // Arrange
    let (shell, program) = VariablesShell::paused_with(vec![with_members("cart", "Cart", 2, 1)]).expect("the program pauses");
    shell.fake_adapter.set_variables(2, vec![plain("Count", "1", "int")]);
    shell.toggle("cart");
    let opened = shell.names(LOCALS);
    shell.fake_adapter.set_variables(1, vec![with_members("cart", "Other", 2, 1)]);

    // Act
    let chosen = shell.context.update(|app| DebugService::global(app).update(app, |service, context| service.choose_frame(1, context)));
    let has_come = shell.wait_until(|waiting| waiting.value_of("cart") == "{Other}");
    let (of_frame, changed) = (shell.names(LOCALS), shell.names_with("isChanged"));
    let asked_for = |request| if let AdapterRequest::Scopes { frame_id } = request { serde_json::to_value(frame_id).ok()?.as_i64() } else { None };
    let frames_asked: Vec<i64> = program.requests().into_iter().filter_map(asked_for).collect();
    shell.toggle("cart");
    shell.fake_adapter.set_frames(vec![frame(3, "Remove")]);
    shell.pause(&program).expect("the program pauses");

    // Assert
    assert_eq!((opened, chosen, has_come), (vec!["cart".to_owned(), "Count".to_owned()], Ok(()), true));
    assert_eq!((of_frame, changed), (vec!["cart".to_owned()], Vec::new()));
    assert_eq!(frames_asked, [1, 2]);
    assert_eq!(shell.names(LOCALS), ["cart"], "another method begins with closed rows");
}

/// Covers VARIABLES-060 with AGENTS.md rule 25: a call that is left and chosen again before the debugger has answered lists its variables once, and none of the
/// other call.
#[test]
fn locals_when_calls_are_chosen_faster_than_the_debugger_answers_should_list_each_variable_once() {
    // Arrange
    let (shell, _program) = VariablesShell::paused_with(vec![with_members("cart", "Cart", 2, 1)]).expect("the program pauses");
    shell.fake_adapter.set_variables(2, vec![plain("Count", "1", "int")]);
    let choose = |index| shell.context.update(|app| DebugService::global(app).update(app, |service, context| service.choose_frame(index, context)));

    // Act
    let chosen = [1, 0, 1, 0].map(choose);
    let is_settled = shell.wait_until(VariablesShell::is_settled);
    // Its answer comes after all others.
    shell.toggle("cart");

    // Assert
    assert_eq!((chosen, is_settled), ([Ok(()), Ok(()), Ok(()), Ok(())], true));
    assert_eq!(shell.names(LOCALS), ["cart", "Count"]);
}

/// Covers VARIABLES-062: what the debugger refuses is said in place of the rows, for the members of a value below it, and the debugger is asked again when the
/// row is opened again.
#[test]
fn locals_when_the_debugger_refuses_should_say_why() {
    // Arrange
    let (shell, program) = VariablesShell::paused_with(vec![with_members("slow", "Slow", 2, 6)]).expect("the program pauses");
    shell.fake_adapter.refuse("variables", "it timed out");

    // Act
    shell.toggle("slow");
    let refused = shell.names(LOCALS);
    shell.toggle("slow");
    shell.toggle("slow");
    let asked = parts_asked(&program, 2).len();
    shell.pause(&program).expect("the program pauses");
    let at_the_next = shell.state(LOCALS);

    // Assert
    assert!(matches!(refused.as_slice(), [_, note] if note.contains("it timed out")), "{refused:?}");
    assert_eq!(asked, 2);
    assert!(text_in(&at_the_next, "message").contains("it timed out"), "{at_the_next}");
    assert_eq!(at_the_next.get("rowCount"), Some(&json!(0)));
}

/// Covers VARIABLES-062 and DEBUGRUN-026: when one text makes the answer about the variables too long, Locals says so in place of the rows, the session stays
/// paused, and the variables of the next pause are listed.
#[test]
fn locals_when_the_answer_is_too_long_should_say_so_and_list_the_next_one() {
    // Arrange
    let long_text = "a".repeat(LONG_TEXT_LENGTH);
    let variables = vec![plain("price", "4", "int"), plain("text", &long_text, "string")];

    // Act
    let (shell, program) = VariablesShell::paused_with(variables).expect("the program pauses");
    let (too_long, session) = (shell.state(LOCALS), shell.state("debug.session"));
    shell.fake_adapter.set_variables(1, vec![plain("price", "5", "int")]);
    let is_paused = session.get("state") == Some(&json!("paused"));
    let paused_again = if is_paused { shell.pause(&program) } else { Err("the session has ended".to_owned()) };

    // Assert
    assert!(is_paused, "{session}");
    assert!(text_in(&too_long, "message").contains("too long"), "{too_long}");
    assert_eq!(too_long.get("rowCount"), Some(&json!(0)));
    assert_eq!((paused_again, shell.value_of("price")), (Ok(()), "5".to_owned()));
}

/// Covers VARIABLES-062 and DEBUGRUN-026: when the answer about the variables is too long, Autos gives that reason in place of the rows as Locals does, also
/// while the file of the statement is not open.
#[test]
fn autos_when_the_answer_is_too_long_should_say_so() {
    // Arrange
    let long_text = "a".repeat(LONG_TEXT_LENGTH);

    // Act
    let (shell, _program) = VariablesShell::paused_with(vec![plain("text", &long_text, "string")]).expect("the program pauses");
    let state = shell.state(AUTOS);

    // Assert
    assert!(text_in(&state, "message").contains("too long"), "{state}");
    assert_eq!(state.get("rowCount"), Some(&json!(0)));
}

/// Covers VARIABLES-062 and DEBUGRUN-026: when the answer about the members of a value is too long, the row below the value says so, and the other rows and the
/// session stay as they are.
#[test]
fn toggle_row_when_the_answer_is_too_long_should_say_so_below_the_value() {
    // Arrange
    let (shell, _program) = VariablesShell::paused_with(vec![with_members("letter", "Letter", 2, 1), plain("price", "4", "int")]).expect("the program pauses");
    shell.fake_adapter.set_variables(2, vec![plain("Text", &"a".repeat(LONG_TEXT_LENGTH), "string")]);

    // Act
    shell.toggle("letter");

    // Assert
    let names = shell.names(LOCALS);
    assert!(matches!(names.as_slice(), [value, note, other] if value == "letter" && note.contains("too long") && other == "price"), "{names:?}");
    assert_eq!(shell.state("debug.session").get("state"), Some(&json!("paused")));
}

/// Covers VARIABLES-062: when the debugger lists no frames, the windows say so.
#[test]
fn locals_when_the_debugger_lists_no_frames_should_say_why() {
    // Arrange
    let shell = VariablesShell::new().expect("the shell can be set up");
    shell.fake_adapter.refuse("stackTrace", "no pears");
    let program = shell.begin().expect("the program runs");

    // Act
    program.pause("breakpoint");
    let has_said = shell.wait_until(|waiting| text_in(&waiting.state(LOCALS), "message").contains("no pears"));

    // Assert
    assert!(has_said, "{}", shell.state(LOCALS));
}

/// Covers AGENTS.md rule 25 with VARIABLES-061: nothing can be fetched while the program runs, and a debugger that tells more than it was asked for, or a value
/// that holds itself, does no harm.
#[test]
fn toggle_row_when_the_debugger_or_the_moment_is_unusual_should_stay_correct() {
    // Arrange
    let (shell, program) =
        VariablesShell::paused_with(vec![with_members("ring", "Ring", 1, 2), with_members("other", "Ring", 1, 2)]).expect("the program pauses");

    // Act
    shell.toggle("ring");
    let inside = shell.names(LOCALS);
    program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
    shell.wait_until(|waiting| waiting.names_with("isDimmed").len() == 4);
    let last = shell.rows(LOCALS).last().map_or_default(|row| text_in(row, "id"));
    let while_running = shell.refusal("variables.toggle-row", &[("row", &last)]);

    // Assert
    assert_eq!(inside, ["ring", "ring", "other", "other"]);
    assert!(while_running.contains("paused"), "{while_running}");
    assert_eq!(shell.names(LOCALS).len(), 4);
}

/// Covers VARIABLES-064: while the file of the statement is not open, Autos says so and lists nothing.
#[test]
fn autos_when_the_file_is_not_open_should_say_so() {
    // Arrange
    let (shell, _program) = VariablesShell::paused_with(vec![plain("price", "4", "int")]).expect("the program pauses");

    // Act
    let state = shell.state(AUTOS);

    // Assert
    assert!(text_in(&state, "message").contains("open"), "{state}");
    assert_eq!(state.get("rowCount"), Some(&json!(0)));
}

/// Covers VARIABLES-006 and VARIABLES-063: at the next pause the values are compared with those of the newest call of the pause before, also when another call
/// was chosen since, of the same method or of another one.
#[test]
fn locals_when_another_call_was_chosen_should_compare_with_the_newest_one_before() {
    for chosen_method in ["Fact", "Main"] {
        // Arrange
        let shell = VariablesShell::new().expect("the shell can be set up");
        shell.fake_adapter.set_frames(vec![frame(1, "Fact"), frame(2, chosen_method)]);
        shell.fake_adapter.set_variables(1, vec![plain("n", "3", "int"), plain("total", "1", "int")]);
        let program = shell.begin().expect("the program runs");
        shell.pause(&program).expect("the program pauses");
        shell.fake_adapter.set_variables(1, vec![plain("n", "4", "int"), plain("total", "2", "int")]);

        // Act
        let chosen = shell.choose_frame(1);
        let has_come = shell.wait_until(|waiting| waiting.value_of("n") == "4");
        let changed_by_choosing = shell.names_with("isChanged");
        shell.fake_adapter.set_variables(1, vec![plain("n", "3", "int"), plain("total", "2", "int")]);
        shell.pause(&program).expect("the program pauses");

        // Assert
        assert_eq!((chosen, has_come, changed_by_choosing), (Ok(()), true, Vec::new()), "{chosen_method}");
        assert_eq!(shell.names_with("isChanged"), ["total"], "{chosen_method}");
    }
}

/// Covers VARIABLES-063: when the newest call of the pause before was of another method, nothing has changed, also when a call of this method was chosen then.
/// Its open rows stay open.
#[test]
fn locals_when_the_newest_call_before_was_of_another_method_should_mark_nothing_as_changed() {
    // Arrange
    let shell = VariablesShell::new().expect("the shell can be set up");
    shell.fake_adapter.set_frames(vec![frame(1, "Fact"), frame(2, "Main")]);
    shell.fake_adapter.set_variables(1, vec![plain("n", "3", "int")]);
    shell.fake_adapter.set_variables(2, vec![plain("Count", "1", "int")]);
    let program = shell.begin().expect("the program runs");
    shell.pause(&program).expect("the program pauses");
    shell.fake_adapter.set_variables(1, vec![plain("n", "4", "int"), with_members("cart", "Cart", 2, 1)]);
    let chosen = shell.choose_frame(1);
    let has_come = shell.wait_until(|waiting| waiting.value_of("n") == "4");
    shell.toggle("cart");

    // Act
    shell.fake_adapter.set_frames(vec![frame(3, "Main")]);
    shell.fake_adapter.set_variables(1, vec![plain("n", "5", "int"), with_members("cart", "Cart", 2, 1)]);
    shell.pause(&program).expect("the program pauses");

    // Assert
    assert_eq!((chosen, has_come), (Ok(()), true));
    assert_eq!((shell.names(LOCALS), shell.names_with("isChanged")), (["n", "cart", "Count"].map(str::to_owned).to_vec(), Vec::new()));
}

/// Covers VARIABLES-070: when the session ends before the debugger has listed the calls of its first pause, nothing is fetched any more.
#[test]
fn locals_when_the_session_ends_before_the_frames_came_should_fetch_nothing() {
    // Arrange
    let shell = VariablesShell::new().expect("the shell can be set up");
    shell.fake_adapter.hold_next_frames(json!({"stackFrames": [frame(1, "Add")], "totalFrames": 1}));
    let program = shell.begin().expect("the program runs");
    let is_fetching = |of: &VariablesShell| [LOCALS, AUTOS].map(|state| of.state(state).get("isFetching") == Some(&json!(true)));
    program.pause("breakpoint");
    let has_fetched = shell.wait_until(|waiting| is_fetching(waiting) == [true, true]);

    // Act
    program.exit(0);
    let has_ended = shell.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("stopped")));

    // Assert
    assert_eq!((has_fetched, has_ended), (true, true));
    assert_eq!(is_fetching(&shell), [false, false]);
}

/// Covers DEBUGRUN-027: what was asked about the variables of a call that is left is cancelled at the debugger, by the number of its request.
#[test]
fn choosing_a_frame_when_variables_are_asked_for_should_cancel_them() {
    // Arrange
    let (shell, program) = VariablesShell::paused_with(vec![with_members("slow", "Slow", 2, 1)]).expect("the program pauses");
    shell.fake_adapter.hold_next_answer(2, json!({"variables": []}));
    shell.run("variables.toggle-row", &[("row", &shell.id_of("slow"))]);
    let is_members = |request: &AdapterRequest| matches!(request, AdapterRequest::Variables { set, .. } if set.get() == 2);
    let is_asked = program.wait_for_request(is_members).is_some();

    // Act
    let chosen = shell.choose_frame(1);
    let cancelled = program.wait_for_request(|request| matches!(request, AdapterRequest::Cancel { .. }));

    // Assert
    assert_eq!((is_asked, chosen), (true, Ok(())));
    let process = program.take_over().expect("the debugger is still there");
    let number = process.received().iter().find_map(|message| match message {
        ReceivedMessage::Request { sequence, request } if is_members(request) => Some(*sequence),
        ReceivedMessage::Request { .. } | ReceivedMessage::Refusal { .. } => None,
    });
    assert_eq!(cancelled, number.map(|request_id| AdapterRequest::Cancel { request_id }));
}

/// Covers DEBUGRUN-027 and VARIABLES-061: the members of open rows are asked for one row after the other, so that no more than one request holds up what the
/// user does next.
#[test]
fn locals_when_several_rows_are_open_should_ask_for_the_members_of_one_after_the_other() {
    // Arrange
    let (shell, program) =
        VariablesShell::paused_with(vec![with_members("first", "Slow", 2, 1), with_members("second", "Slow", 3, 1)]).expect("the program pauses");
    shell.fake_adapter.set_variables(2, vec![plain("a", "1", "int")]);
    shell.fake_adapter.set_variables(3, vec![plain("b", "1", "int")]);
    shell.toggle("first");
    shell.toggle("second");
    shell.fake_adapter.hold_next_answer(2, json!({"variables": [plain("a", "2", "int")]}));

    // Act
    program.pause("breakpoint");
    let is_first_asked = shell.wait_until(|_| parts_asked(&program, 2).len() == 2);
    // The debugger gets this request after everything that was asked together with the members of the first row.
    let marker = VariableSetId::from_reference(9).expect("nine names a set");
    let outcome = shell.context.update(|app| DebugService::global(app).update(app, |service, context| service.list_variables(marker, 0, 1, context)));
    let is_marked = program.wait_for_request(|request| matches!(request, AdapterRequest::Variables { set, .. } if *set == marker)).is_some();
    let asked_meanwhile = parts_asked(&program, 3).len();
    program.answer_late();
    let is_settled = shell.wait_until(VariablesShell::is_settled);

    // Assert
    assert_eq!((is_first_asked, outcome, is_marked, is_settled), (true, Ok(()), true, true));
    assert_eq!((asked_meanwhile, parts_asked(&program, 3).len()), (1, 2));
    assert_eq!(shell.names(LOCALS), ["first", "a", "second", "b"]);
}

/// Covers DEBUGRUN-027 with VARIABLES-062: before Continue what was asked about variables is cancelled. When the debugger refuses to let the program run on,
/// the program is still paused, so what is still wanted is asked for again.
#[test]
fn locals_when_the_debugger_refuses_to_run_on_should_ask_again_for_what_was_cancelled() {
    for set in [1, 2] {
        // Arrange
        let (shell, program) = VariablesShell::paused_with(vec![with_members("cart", "Cart", 2, 1)]).expect("the program pauses");
        shell.fake_adapter.set_variables(2, vec![plain("Count", "1", "int")]);
        shell.toggle("cart");
        shell.fake_adapter.refuse("continue", "no pears");
        shell.fake_adapter.hold_next_answer(set, json!({"variables": []}));
        let asked_before = parts_asked(&program, set).len();
        program.pause("breakpoint");
        let is_asked = shell.wait_until(|_| parts_asked(&program, set).len() > asked_before);

        // Act
        let resumed = shell.context.update(|app| DebugService::global(app).update(app, DebugService::resume));
        let is_settled = shell.wait_until(VariablesShell::is_settled);

        // Assert
        let position = |is_wanted: fn(&AdapterRequest) -> bool| program.requests().iter().position(is_wanted);
        let cancelled = position(|request| matches!(request, AdapterRequest::Cancel { .. }));
        let continued = position(|request| matches!(request, AdapterRequest::Resume { .. }));
        assert_eq!((is_asked, resumed, is_settled), (true, Ok(()), true), "set {set}");
        assert!(cancelled.is_some() && cancelled < continued, "set {set}: {cancelled:?}, {continued:?}");
        assert_eq!(shell.names(LOCALS), ["cart", "Count"], "set {set}");
    }
}

/// Covers VARIABLES-062: a debugger that lists no call at all for the paused thread leaves both windows without variables, and they say so.
#[test]
fn locals_when_the_list_of_frames_is_empty_should_say_so() {
    // Arrange
    let shell = VariablesShell::new().expect("the shell can be set up");
    let program = shell.begin().expect("the program runs");

    // Act
    program.pause("breakpoint");
    let has_said = shell.wait_until(|waiting| [LOCALS, AUTOS].iter().all(|state| text_in(&waiting.state(state), "message").contains("no calls")));

    // Assert
    assert!(has_said, "{} {}", shell.state(LOCALS), shell.state(AUTOS));
    assert_eq!(shell.state(LOCALS).get("isFetching"), Some(&json!(false)));
}

/// Covers DEBUGRUN-056 and VARIABLES-062: when no thread of a pause is known, both windows say so and nothing is being fetched. When the debugger tells of a
/// thread during that pause, its variables come.
#[test]
fn locals_when_the_pause_names_no_thread_should_say_so_until_one_is_known() {
    // Arrange
    let shell = VariablesShell::new().expect("the shell can be set up");
    shell.fake_adapter.set_frames(vec![frame(1, "Add")]);
    shell.fake_adapter.set_variables(1, vec![plain("price", "4", "int")]);
    let program = shell.begin().expect("the program runs");
    program.report("thread", json!({"reason": "exited", "threadId": 1}));

    // Act
    program.report("stopped", json!({"reason": "breakpoint", "allThreadsStopped": true}));
    let has_said = shell.wait_until(|waiting| [LOCALS, AUTOS].iter().all(|state| text_in(&waiting.state(state), "message").contains("which thread")));
    let without_thread = [LOCALS, AUTOS].map(|state| shell.state(state));
    program.report("thread", json!({"reason": "started", "threadId": 1}));
    let has_come = shell.wait_until(|waiting| waiting.value_of("price") == "4");

    // Assert
    assert!(has_said, "{without_thread:?}");
    assert!(without_thread.iter().all(|state| state.get("isFetching") == Some(&json!(false))), "{without_thread:?}");
    assert!(has_come, "{}", shell.state(LOCALS));
}

/// Covers VARIABLES-062 with AGENTS.md rule 30: while the rows are those of the pause before, because the variables of the present one have not come, a row
/// neither opens nor closes and says why, and nothing changes that would show only later.
#[test]
fn toggle_row_when_the_rows_are_of_the_pause_before_should_refuse() {
    // Arrange
    let (shell, program) = VariablesShell::paused_with(vec![with_members("cart", "Cart", 2, 1)]).expect("the program pauses");
    shell.fake_adapter.set_variables(2, vec![plain("Count", "1", "int")]);
    shell.toggle("cart");
    shell.run("variables.select-row", &[("row", &shell.id_of("Count"))]);
    shell.fake_adapter.hold_next_answer(1, json!({"variables": []}));
    program.pause("breakpoint");
    let is_waiting = shell.wait_until(|waiting| waiting.names_with("isDimmed").len() == 2 && parts_asked(&program, 1).len() == 2);

    // Act
    let while_paused = shell.refusal("variables.toggle-row", &[("row", &shell.id_of("cart"))]);
    let of_parent = shell.refusal("variables.collapse-parent", &[]);
    program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
    let is_running = shell.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("running")));
    let while_running = shell.refusal("variables.toggle-row", &[("row", &shell.id_of("cart"))]);
    shell.pause(&program).expect("the program pauses");

    // Assert
    assert_eq!((is_waiting, is_running), (true, true));
    assert!(while_paused.contains("fetched") && of_parent == while_paused, "{while_paused} {of_parent}");
    assert!(while_running.contains("only while the program is paused"), "{while_running}");
    assert_eq!((shell.names(LOCALS), shell.names_with("isSelected")), (vec!["cart".to_owned(), "Count".to_owned()], vec!["Count".to_owned()]));
}

/// Covers VARIABLES-062: when the debugger refuses to list the variables, Autos gives its reason too, also while the file of the statement is not open.
#[test]
fn autos_when_the_debugger_refuses_should_say_why() {
    // Arrange
    let shell = VariablesShell::new().expect("the shell can be set up");
    shell.fake_adapter.set_frames(vec![frame(1, "Add")]);
    shell.fake_adapter.refuse("variables", "no pears");
    let program = shell.begin().expect("the program runs");

    // Act
    shell.pause(&program).expect("the program pauses");

    // Assert
    let messages = [LOCALS, AUTOS].map(|state| text_in(&shell.state(state), "message"));
    assert!(messages.iter().all(|message| message.contains("no pears")), "{messages:?}");
}

/// Covers VARIABLES-061: while the next members are coming, opening the last row again asks for no further ones, and says why.
#[test]
fn toggle_row_when_a_part_is_coming_should_not_ask_for_more() {
    // Arrange
    let (shell, program) = VariablesShell::paused_with(vec![with_members("many", "int[450]", 2, 450)]).expect("the program pauses");
    let members: Vec<Value> = (0..450).map(|index| plain(&format!("[{index}]"), "0", "int")).collect();
    shell.fake_adapter.set_variables(2, members.clone());
    shell.toggle("many");
    let more = shell.part(LOCALS, 101, 1).pointer("/rows/0").map_or_default(|row| text_in(row, "id"));
    shell.fake_adapter.hold_next_answer(2, json!({"variables": members.get(100..200)}));

    // Act
    let first = shell.run("variables.toggle-row", &[("row", &more)]);
    let again = [(); 3].map(|()| shell.refusal("variables.toggle-row", &[("row", &more)]));
    let is_asked = shell.wait_until(|_| parts_asked(&program, 2).len() == 2);
    program.answer_late();
    let is_settled = shell.wait_until(VariablesShell::is_settled);

    // Assert
    assert_eq!((first, is_asked, is_settled), (CommandOutcome::Completed, true, true));
    assert!(again.iter().all(|refusal| refusal.contains("being fetched")), "{again:?}");
    assert_eq!((shell.state(LOCALS).get("rowCount"), parts_asked(&program, 2)), (Some(&json!(202)), vec![(0, 100), (100, 100)]));
}
