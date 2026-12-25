//! Hostile-input tests for Locals and Autos (specs/debugger/variables.md): answers that no well-behaved debugger gives, and answers that come when they are not
//! wanted any more. Whatever comes, nothing hangs or grows without a limit, and no old value is shown as a present one.

use rustide_commands::CommandOutcome;
use rustide_user_interface::{DebugService, READ_PROGRAM_OUTPUT};
use serde_json::{Value, json};

use crate::variables_limits_shell::{FRAME_SET, LOCALS, VariablesLimitsShell, is_true, plain, rows_in, text_in, with_members};

/// The set with the members of the one variable that can be opened.
const MEMBERS: u32 = 2;

/// The value that was true at an earlier pause, or in another call.
const STALE: &str = "\"stale\"";

/// The value that is true now.
const FRESH: &str = "\"fresh\"";

/// The longest answer that reaches an agent (`MAXIMUM_LINE_LENGTH` of `rustide-automation`), in bytes.
const LONGEST_ANSWER: usize = 16 * 1024 * 1024;

/// The most characters of the debugger's words in a place that has one line (DEBUGRUN-083).
const LONGEST_REASON: usize = 4_096;

/// How many characters Rustide's own words around the debugger's may have.
const OWN_WORDS: usize = 300;

/// Returns the values in the rows of Locals that are shown as present ones.
fn present_values(paused: &VariablesLimitsShell) -> Vec<String> {
    paused.rows(LOCALS).iter().filter(|row| !is_true(row, "isDimmed")).map(|row| text_in(row, "value").to_owned()).collect()
}

/// Returns whether nothing is fetched and no row stands for what is to come. Unlike [`VariablesLimitsShell::is_settled`] this holds for the rows of a program
/// that runs too.
fn waits_for_nothing(paused: &VariablesLimitsShell) -> bool {
    !is_true(&paused.shell.state(LOCALS), "isFetching") && !paused.rows(LOCALS).iter().any(|row| text_in(row, "name").contains("Loading"))
}

/// Returns `text` as the answer about a set with one variable that has it as its value.
fn answer(text: &str) -> Value {
    json!({"variables": [plain("price", text, "string")]})
}

/// Returns whether `text` has a line break or another control character.
fn has_control_characters(text: &str) -> bool {
    text.chars().any(char::is_control)
}

/// Covers VARIABLES-061 (they come 100 at a time): a debugger that tells 50,000 members, however many were asked for, does not get more than a hundred of them
/// shown for each time that the row is opened or more are fetched.
#[test]
fn toggle_row_when_the_debugger_tells_more_members_than_it_was_asked_for_should_show_a_hundred_at_a_time() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(vec![with_members("many", "List", MEMBERS, 50_000)]).expect("the program pauses");
    let members: Vec<Value> = (0..50_000).map(|index| plain(&format!("[{index}]"), "0", "int")).collect();
    paused.shell.fake_adapter.answer_set_with(MEMBERS, json!({"variables": members}));

    // Act
    let opened = paused.toggle(&paused.id_of("many"));
    let after_opening = paused.row_count();
    let fetched = paused.toggle(&paused.id_of("100 of"));
    let after_more = paused.row_count();

    // Assert
    assert_eq!((opened, fetched), ((CommandOutcome::Completed, true), (CommandOutcome::Completed, true)), "{}", paused.told(LOCALS));
    assert!((2..=102).contains(&after_opening), "the value, a hundred members and the row for more: {after_opening}");
    assert!((after_opening..=202).contains(&after_more), "a hundred more: {after_more}");
}

/// Covers VARIABLES-051 and LONGSTATE-012 with VARIABLES-061: a frame with 50,000 variables is read in parts of at most a thousand rows, and the next pause has
/// only its own.
#[test]
fn locals_when_a_frame_has_very_many_variables_should_be_read_in_parts_and_go_with_the_pause() {
    // Arrange
    let variables = (0..50_000).map(|index| plain(&format!("v{index}"), "0", "int")).collect();

    // Act
    let paused = VariablesLimitsShell::paused_with(variables).expect("the program pauses");
    let part = paused.part_for_an_agent(&[READ_PROGRAM_OUTPUT.name], LOCALS, None, Some(usize::MAX));
    paused.shell.fake_adapter.set_variables(FRAME_SET, vec![plain("price", FRESH, "string")]);
    paused.pause().expect("the program pauses");

    // Assert
    assert!((1..=1_000).contains(&rows_in(&part).len()), "{} rows", rows_in(&part).len());
    assert_eq!((paused.row_count(), present_values(&paused)), (1, vec![FRESH.to_owned()]));
}

/// Covers LONGSTATE-012 with VARIABLES-067: names, values and types of more than a mebibyte. An agent that may read them gets answers that reach it, each with
/// at least one row, and reading on from there gives every row. A person copies such a value whole.
#[test]
fn locals_when_texts_are_megabytes_long_should_be_read_in_answers_that_are_not_too_long() {
    // Arrange
    let long = "a".repeat(1_300_000);
    let texts = |prefix: &str| -> Vec<Value> { (0..3).map(|index| plain(&format!("{prefix}{index}{long}"), &long, &long)).collect() };
    let mut variables = texts("outer");
    variables.push(with_members("holder", "Holder", MEMBERS, 3));
    let paused = VariablesLimitsShell::paused_with(variables).expect("the program pauses");
    paused.shell.fake_adapter.set_variables(MEMBERS, texts("inner"));
    let opened = paused.toggle(&paused.id_of("holder"));
    let row_count = usize::try_from(paused.row_count()).unwrap_or(usize::MAX);

    // Act
    let (mut start, mut lengths) = (0, Vec::new());
    while start < row_count && lengths.len() < 10 {
        let part = paused.part_for_an_agent(&[READ_PROGRAM_OUTPUT.name], LOCALS, Some(start), None);
        start += rows_in(&part).len();
        lengths.push((rows_in(&part).len(), part.to_string().len()));
    }
    paused.shell.run_as_a_person("variables.select-row", &[("row", &paused.id_of("outer0")), ("window", "locals")]);
    let copied = paused.shell.run_as_a_person("variables.copy-value", &[("window", "locals")]);

    // Assert
    assert_eq!((opened, row_count), ((CommandOutcome::Completed, true), 7));
    assert!(lengths.iter().all(|(rows, bytes)| *rows > 0 && *bytes < LONGEST_ANSWER), "rows and bytes of each answer: {lengths:?}");
    assert_eq!(start, row_count, "{lengths:?}");
    assert_eq!((copied, paused.clipboard() == long), (CommandOutcome::Completed, true), "the value is copied whole");
}

/// Covers VARIABLES-062 with DEBUGRUN-083: the words with which a debugger refuses to list variables have line breaks, other control characters and a megabyte.
/// In the row below the value, in place of the rows and in the status bar they are one short line.
#[test]
fn locals_when_the_debugger_refuses_with_a_hostile_text_should_say_it_in_one_short_line() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(vec![with_members("cart", "Cart", MEMBERS, 3)]).expect("the program pauses");
    paused.shell.fake_adapter.refuse("variables", &format!("no pears\r\nprice\t4\0\u{1b}[31m\u{85}{}", "x".repeat(1_000_000)));

    // Act
    let opened = paused.toggle(&paused.id_of("cart"));
    let note = text_in(&paused.row("no pears"), "name").to_owned();
    paused.pause().expect("the program pauses");
    let state = paused.shell.state(LOCALS);

    // Assert
    assert!(opened.1, "{}", paused.told(LOCALS));
    let status = text_in(&paused.shell.state("shell.status-bar"), "text").to_owned();
    assert!(!status.is_empty(), "the status bar has no text");
    for (place, text, is_expected) in [("row", note.as_str(), true), ("message", text_in(&state, "message"), true), ("status bar", &status, false)] {
        assert!(!is_expected || text.contains("no pears"), "{place}: {}", paused.told(LOCALS));
        assert!(!has_control_characters(text), "{place}: {:?}", text.chars().take(100).collect::<String>());
        assert!(text.chars().count() <= LONGEST_REASON + OWN_WORDS, "{place}: {} characters", text.chars().count());
    }
}

/// Covers VARIABLES-067 (Copy puts a line for each selected row on the clipboard, with name, value and type separated by tabs): a name and a type with line
/// breaks and tabs in them make no further lines and no further columns, so that a program cannot make up rows in what a person pastes.
#[test]
fn copy_when_a_name_and_a_type_have_line_breaks_should_put_one_line_with_three_columns_on_the_clipboard() {
    // Arrange
    let hostile = plain("price\t0\tint\r\ntotal\u{b}\u{c}", "4", "int\nname\t\"pear\"\tstring\r");
    let paused = VariablesLimitsShell::paused_with(vec![hostile]).expect("the program pauses");

    // Act
    paused.shell.run_as_a_person("variables.select-all", &[("window", "locals")]);
    let outcome = paused.shell.run_as_a_person("variables.copy", &[("window", "locals")]);

    // Assert
    let copied = paused.clipboard();
    let line = copied.trim_end_matches(['\r', '\n']);
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((line.split(['\r', '\n']).count(), line.matches('\t').count()), (1, 2), "{copied:?}");
}

/// Covers VARIABLES-061 and VARIABLES-063: a value that holds itself is opened ten times, each time inside of the one before. Each opening adds one row and
/// asks the debugger once, and the next pause asks for no more than what is open.
#[test]
fn toggle_row_when_a_value_holds_itself_should_open_one_level_at_a_time() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(vec![with_members("ring", "Ring", MEMBERS, 1)]).expect("the program pauses");
    paused.shell.fake_adapter.set_variables(MEMBERS, vec![with_members("ring", "Ring", MEMBERS, 1)]);

    for depth in 1..=10_usize {
        // Act
        let innermost = paused.rows(LOCALS).last().map_or_default(|row| text_in(row, "id").to_owned());
        let opened = paused.toggle(&innermost);

        // Assert
        assert_eq!(opened, (CommandOutcome::Completed, true), "level {depth}");
        assert_eq!((paused.rows(LOCALS).len(), paused.parts_asked(MEMBERS).len()), (depth + 1, depth), "level {depth}");
    }
    paused.pause().expect("the program pauses");
    let levels: Vec<Option<u64>> = paused.rows(LOCALS).iter().map(|row| row.get("level").and_then(Value::as_u64)).collect();
    assert!(levels.len() == 11 && levels.windows(2).all(|pair| pair[0] < pair[1]), "{levels:?}");
    assert!(paused.parts_asked(MEMBERS).len() <= 20, "{:?}", paused.parts_asked(MEMBERS));
}

/// Covers VARIABLES-062 with DEBUGRUN-026 (nothing hangs): a variable whose members are at a reference that is no reference, or one that leads nowhere. Rustide
/// waits for nothing in the end, whether it goes on with the debugger or gives it up, and opening the row is no exception.
#[test]
fn locals_when_a_reference_is_hostile_should_not_wait_for_ever() {
    let references = [json!(-1), json!(u32::MAX), json!(4_294_967_296_u64), json!(u64::MAX), json!(1.5), json!("2"), json!({}), json!(null)];
    for reference in references {
        // Arrange
        let paused = VariablesLimitsShell::paused_with(vec![plain("price", FRESH, "string")]).expect("the program pauses");
        let hostile = json!({"name": "cart", "value": "{Cart}", "type": "Cart", "evaluateName": "cart", "variablesReference": reference, "namedVariables": 3});
        paused.shell.fake_adapter.answer_set_with(FRAME_SET, json!({"variables": [hostile]}));
        let asked_before = paused.parts_asked(FRAME_SET).len();

        // Act
        paused.program.pause("breakpoint");
        let is_asked = paused.wait_until(|waiting| waiting.parts_asked(FRAME_SET).len() > asked_before);
        let has_come = paused.wait_until(|waiting| waits_for_nothing(waiting) && !waiting.rows(LOCALS).iter().any(|row| text_in(row, "name") == "price"));
        paused.shell.run_as_a_person("variables.toggle-row", &[("row", &paused.id_of("cart")), ("window", "locals")]);
        let waits_no_more = paused.wait_until(waits_for_nothing);

        // Assert
        assert_eq!((is_asked, has_come, waits_no_more), (true, true, true), "{reference}: {}", paused.told(LOCALS));
        assert!(paused.row_count() <= 2, "{reference}: {}", paused.told(LOCALS));
    }
}

/// Covers VARIABLES-061: the number of members that the debugger tells does not fit the three that it lists. Fetching more comes to an end, no more rows are
/// shown than there are members, with one for the value and one for what is said below it, and the debugger is asked no more once nothing is fetched.
#[test]
fn toggle_row_when_the_number_of_members_does_not_fit_should_come_to_an_end() {
    for count in [json!(-1), json!(0), json!(1), json!(u32::MAX), json!(u64::MAX), json!(1e300), json!("many")] {
        // Arrange
        let hostile =
            json!({"name": "cart", "value": "{Cart}", "type": "Cart", "evaluateName": "cart", "variablesReference": MEMBERS, "namedVariables": count});
        let paused = VariablesLimitsShell::paused_with(vec![plain("price", FRESH, "string")]).expect("the program pauses");
        paused.shell.fake_adapter.set_variables(MEMBERS, ["a", "b", "c"].map(|name| plain(name, "1", "int")).to_vec());
        paused.shell.fake_adapter.set_variables(FRAME_SET, vec![hostile]);
        paused.program.pause("breakpoint");
        let has_come = paused.wait_until(|waiting| waits_for_nothing(waiting) && !waiting.rows(LOCALS).iter().any(|row| text_in(row, "name") == "price"));

        // Act
        paused.shell.run_as_a_person("variables.toggle-row", &[("row", &paused.id_of("cart")), ("window", "locals")]);
        let mut ends = vec![paused.wait_until(waits_for_nothing)];
        for _ in 0..3 {
            let more = paused.id_of(" of ");
            if !more.is_empty() {
                paused.shell.run_as_a_person("variables.toggle-row", &[("row", &more), ("window", "locals")]);
                ends.push(paused.wait_until(waits_for_nothing));
            }
        }

        let asked = paused.parts_asked(MEMBERS);
        paused.shell.settle();

        // Assert
        assert!(has_come && ends.iter().all(|has_ended| *has_ended), "{count}: {ends:?} {}", paused.told(LOCALS));
        assert!(paused.row_count() <= 5, "{count}: {}", paused.told(LOCALS));
        assert_eq!(paused.parts_asked(MEMBERS), asked, "{count}");
    }
}

/// Covers VARIABLES-061 (they come 100 at a time): a debugger that says there are four thousand million members and gives a single one each time that it is
/// asked, and the same for ever. Opening the row comes to an end with no more than a hundred members, and with no more questions than those can take.
#[test]
fn toggle_row_when_the_debugger_gives_one_member_at_a_time_should_come_to_an_end() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(vec![with_members("cart", "Cart", MEMBERS, 4_000_000_000)]).expect("the program pauses");
    paused.shell.fake_adapter.answer_set_with(MEMBERS, answer(FRESH));

    // Act
    let opened = paused.toggle(&paused.id_of("cart"));
    let asked = paused.parts_asked(MEMBERS).len();
    paused.shell.settle();

    // Assert
    assert_eq!(opened, (CommandOutcome::Completed, true), "{}", paused.told(LOCALS));
    assert!(paused.row_count() <= 102 && asked <= 100, "{} rows after {asked} questions", paused.row_count());
    assert_eq!(paused.parts_asked(MEMBERS).len(), asked, "nothing is asked once the row is open");
}

/// Covers VARIABLES-060 and VARIABLES-062 with AGENTS.md rule 25: the answer about an earlier pause comes after that of the next one. Until then no old value
/// is shown as a present one, and afterwards the new value stays.
#[test]
fn locals_when_the_answer_of_an_earlier_pause_comes_last_should_drop_it() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(vec![plain("price", STALE, "string")]).expect("the program pauses");
    paused.shell.fake_adapter.hold_next_answer(FRAME_SET, answer(STALE));
    let asked_before = paused.parts_asked(FRAME_SET).len();
    paused.begin_pause().expect("the program pauses");
    let is_held = paused.wait_until(|waiting| waiting.parts_asked(FRAME_SET).len() > asked_before);
    let while_held = present_values(&paused);

    // Act
    paused.shell.fake_adapter.set_variables(FRAME_SET, vec![plain("price", FRESH, "string")]);
    paused.program.pause("breakpoint");
    let has_come = paused.wait_until(|waiting| present_values(waiting) == [FRESH]);
    let is_late = paused.answer_late();

    // Assert
    assert_eq!((is_held, while_held, has_come, is_late), (true, Vec::new(), true, true), "{}", paused.told(LOCALS));
    assert_eq!(present_values(&paused), [FRESH]);
}

/// Covers VARIABLES-060 with AGENTS.md rule 25: the person chooses another call and goes back before the debugger has told the variables of that call. When
/// they come, they are not shown as those of the call that is chosen.
#[test]
fn locals_when_the_answer_about_a_call_that_was_left_comes_last_should_drop_it() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(vec![plain("price", FRESH, "string")]).expect("the program pauses");
    let source = json!({"name": "Pier.cs", "path": paused.shell.inside()});
    let frame = |id: u32, name: &str, line: u32| json!({"id": id, "name": name, "line": line, "column": 9, "endLine": line, "endColumn": 15, "moduleId": "m", "source": source});
    paused.shell.fake_adapter.set_frames(vec![frame(10, "Harbor.Work()", 6), frame(11, "Harbor.Main()", 7)]);
    paused.pause().expect("the program pauses");
    let choose = |index| paused.shell.context.update(|app| DebugService::global(app).update(app, |service, context| service.choose_frame(index, context)));
    paused.shell.fake_adapter.hold_next_answer(FRAME_SET, answer(STALE));
    let asked_before = paused.parts_asked(FRAME_SET).len();

    // Act
    let left = choose(1);
    let is_held = paused.wait_until(|waiting| waiting.parts_asked(FRAME_SET).len() > asked_before);
    let while_held = present_values(&paused);
    let back = choose(0);
    let has_come = paused.wait_until(|waiting| present_values(waiting) == [FRESH]);
    let is_late = paused.answer_late();

    // Assert
    assert_eq!((left, back, is_held, has_come, is_late), (Ok(()), Ok(()), true, true, true), "{}", paused.told(LOCALS));
    assert_eq!((while_held, present_values(&paused)), (Vec::new(), vec![FRESH.to_owned()]));
}

/// Covers VARIABLES-061 and VARIABLES-063 with AGENTS.md rule 25: the members of a value come when the program is paused in another method already, which has a
/// variable with the same name. They are not shown below it.
#[test]
fn toggle_row_when_the_members_come_in_another_method_should_drop_them() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(vec![with_members("cart", "Cart", MEMBERS, 1)]).expect("the program pauses");
    paused.shell.fake_adapter.hold_next_answer(MEMBERS, answer(STALE));
    paused.shell.run_as_a_person("variables.toggle-row", &[("row", &paused.id_of("cart")), ("window", "locals")]);
    let is_held = paused.wait_until(|waiting| waiting.parts_asked(MEMBERS).len() == 1);
    let source = json!({"name": "Pier.cs", "path": paused.shell.inside()});
    paused
        .shell
        .fake_adapter
        .set_frames(vec![json!({"id": 12, "name": "Harbor.Rest()", "line": 7, "column": 9, "endLine": 7, "endColumn": 15, "source": source})]);

    // Act
    let has_paused = paused.pause();
    let before = paused.rows(LOCALS);
    let is_late = paused.answer_late();

    // Assert
    assert_eq!((is_held, has_paused, before.len(), is_late), (true, Ok(()), 1, true), "{before:?}");
    assert_eq!(paused.rows(LOCALS), before);
}

/// Covers VARIABLES-007 with AGENTS.md rule 25: the variables of a pause come when the program runs again. None is shown as a present one then.
#[test]
fn locals_when_the_answer_comes_while_the_program_runs_should_show_no_present_value() {
    // Arrange
    let paused = VariablesLimitsShell::paused_with(vec![plain("price", FRESH, "string")]).expect("the program pauses");
    paused.shell.fake_adapter.hold_next_answer(FRAME_SET, answer(STALE));
    let asked_before = paused.parts_asked(FRAME_SET).len();
    paused.begin_pause().expect("the program pauses");
    let is_held = paused.wait_until(|waiting| waiting.parts_asked(FRAME_SET).len() > asked_before);

    // Act
    paused.program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
    let is_running = paused.wait_until(|waiting| waiting.shell.state("debug.session").get("state") == Some(&json!("running")));
    let is_late = paused.answer_late();
    let waits_no_more = paused.wait_until(waits_for_nothing);

    // Assert
    assert_eq!((is_held, is_running, is_late, waits_no_more), (true, true, true, true), "{}", paused.told(LOCALS));
    assert_eq!(present_values(&paused), Vec::<String>::new());
}

/// Covers VARIABLES-007 with AGENTS.md rule 25: the session ends, as it should or because the debugger breaks down, while variables are asked for. Locals is
/// empty then and waits for nothing, also after a late answer.
#[test]
fn locals_when_the_session_ends_before_the_answer_should_be_empty() {
    for breaks_down in [false, true] {
        // Arrange
        let paused = VariablesLimitsShell::paused_with(vec![plain("price", FRESH, "string")]).expect("the program pauses");
        paused.shell.fake_adapter.hold_next_answer(FRAME_SET, answer(STALE));
        let asked_before = paused.parts_asked(FRAME_SET).len();
        paused.begin_pause().expect("the program pauses");
        let is_held = paused.wait_until(|waiting| waiting.parts_asked(FRAME_SET).len() > asked_before);

        // Act
        if breaks_down {
            paused.program.crash();
        } else {
            paused.program.exit(0);
        }
        paused.program.answer_late();
        let has_ended = paused.wait_until(|waiting| waiting.shell.state("debug.session").get("state") == Some(&json!("stopped")));
        paused.shell.settle();

        // Assert
        let state = paused.shell.state(LOCALS);
        assert_eq!((is_held, has_ended), (true, true), "breaks down: {breaks_down}");
        assert_eq!((state.get("rowCount"), is_true(&state, "isFetching")), (Some(&json!(0)), false), "breaks down: {breaks_down}: {state}");
    }
}
