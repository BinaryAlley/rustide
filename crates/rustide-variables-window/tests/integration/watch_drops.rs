//! Integration tests for dropping text and rows on the windows Watch 1 to Watch 4 (VARIABLES-114, VARIABLES-135, TEXTDRAG-033).

use gpui::{Bounds, Modifiers, MouseButton, Pixels, Point, VisualTestContext, point, px, size};
use rustide_commands::CommandOutcome;
use rustide_theme::Theme;
use rustide_user_interface::{READ_PROGRAM_OUTPUT, RUN_PROGRAMS, to_color};
use serde_json::{Value, json};

use crate::{
    value_shell::{CART, ValueShell},
    variables_shell::{VariablesShell, plain, text_in, with_members},
    watch_shell::{SECOND_WATCH, WATCH, run_shell_as_agent},
};

/// Opens the main window of `paused` with Watch 1 beside Locals, and with what is between `text` and `end` in [`CART`] selected.
fn open(paused: &mut ValueShell, (text, end): (&str, &str)) -> VisualTestContext {
    let window = paused.shell.open_window();
    paused.shell.run("view.watch-1", &[]);
    paused.shell.run("window.dock-tool-window", &[("toolWindow", "watch-1"), ("target", "edge:right")]);
    let start = CART.find(text).unwrap_or_default();
    let head = start + CART.get(start..).and_then(|rest| rest.find(end)).unwrap_or_default();
    paused.shell.run("editor.set-selection", &[("anchor", &start.to_string()), ("head", &head.to_string())]);
    window.run_until_parked();
    window
}

/// Returns where the element `selector` is drawn.
#[expect(clippy::panic, reason = "a test cannot go on without the element")]
fn bounds_of(window: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    window.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not drawn"))
}

/// Returns a place on the selected text of the editor: a little inside the first of its lines.
#[expect(clippy::expect_used, reason = "a test cannot go on without the text")]
fn place_of_selection(window: &mut VisualTestContext) -> Point<Pixels> {
    let area = bounds_of(window, "editor-text-area");
    let colors = Theme::dark().colors;
    let fill = to_color(colors.selection_fill);
    window.update(|drawn, _| {
        let scale = drawn.scale_factor();
        let places = drawn.painted_quads().into_iter().filter(|quad| quad.background.as_solid() == Some(fill));
        let mut places = places.map(|quad| point(px(quad.bounds.left().as_f32() / scale + 3.0), px(quad.bounds.center().y.as_f32() / scale)));
        places.find(|place| area.contains(place)).expect("the selected text is in view")
    })
}

/// Presses the button at `from` and takes what is there to `to`.
fn take(window: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    window.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
    for place in [from + point(px(12.0), px(0.0)), to] {
        window.simulate_mouse_move(place, Some(MouseButton::Left), Modifiers::none());
        window.run_until_parked();
    }
}

/// Lets go of the button at `place`.
fn release(window: &mut VisualTestContext, place: Point<Pixels>) {
    window.simulate_mouse_up(place, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

/// Returns what the editor holds that a drop must leave alone: its text, its selection and its scrolled place.
fn editor_state(shell: &VariablesShell) -> (String, Value, Value) {
    let active = active_document(shell);
    let field = |name: &str| active.get(name).cloned().unwrap_or_default();
    (text_in(&active, "text"), field("selections"), field("firstVisibleLine"))
}

/// Returns the state of the active document, which has to be there.
#[expect(clippy::expect_used, reason = "without the document the comparisons of the tests would say nothing")]
fn active_document(shell: &VariablesShell) -> Value {
    let documents = shell.state("shell.documents").get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let active = documents.into_iter().find(|document| document.get("isActive") == Some(&json!(true)));
    active.and_then(|document| document.get("state").cloned()).expect("a document is active")
}

/// Returns the names of the rows of `state` that are selected.
fn selected(shell: &VariablesShell, state: &str) -> Vec<String> {
    shell.rows(state).iter().filter(|row| row.get("isSelected") == Some(&json!(true))).map(|row| text_in(row, "name")).collect()
}

/// Covers VARIABLES-114 and TEXTDRAG-033: selected text goes to the end of the list, one watch for each line, and the editor keeps everything.
#[test]
fn drop_when_text_comes_from_an_editor_should_add_its_lines_and_leave_the_editor_alone() {
    for (case, range, expected) in
        [("one line", ("basket.Label", ".Length"), vec!["basket.Label"]), ("lines", ("count;", "_total"), vec!["count;", "basket.Label.Length;"])]
    {
        // Arrange
        let mut paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
        paused.shell.run("watch.add", &[("expression", "first"), ("window", "watch-1")]);
        let mut window = open(&mut paused, range);
        let before = editor_state(&paused.shell);
        let (from, to) = (place_of_selection(&mut window), bounds_of(&mut window, "watch-1-row-0").center());

        // Act
        take(&mut window, from, to);
        // The press has given the editor the focus.
        let focused = window.update(|drawn, app| drawn.focused(app));
        let (has_badge, has_mark) = (window.debug_bounds("editor-drag-copy-badge").is_some(), window.debug_bounds("editor-drop-caret").is_some());
        let drag = active_document(&paused.shell).get("textDrag").cloned();
        release(&mut window, to);

        // Assert
        let all: Vec<&str> = ["first"].into_iter().chain(expected.iter().copied()).collect();
        assert_eq!(paused.shell.names(WATCH), all, "{case}");
        assert_eq!(selected(&paused.shell, WATCH), expected.iter().copied().take(1).collect::<Vec<_>>(), "{case}");
        assert_eq!((has_badge, has_mark), (true, false), "{case}");
        assert_eq!(drag, Some(json!({ "source": "document", "isCopy": true, "place": null, "dropArea": "watch-1" })), "{case}");
        assert_eq!(editor_state(&paused.shell), before, "{case}");
        assert_eq!(window.update(|drawn, app| drawn.focused(app)), focused, "{case}");
    }
}

/// Covers VARIABLES-114 and VARIABLES-135: a row of Locals adds its whole expression and stays, and it can be dropped below the rows too. Locals itself takes
/// nothing.
#[test]
fn drop_when_a_row_comes_from_another_window_should_add_its_expression_and_keep_the_row() {
    // Arrange
    let total = json!({"name": "total", "value": "4", "type": "int", "evaluateName": "this.total", "variablesReference": 0});
    let mut paused = ValueShell::paused_with(vec![total]).expect("the program is paused");
    let mut window = open(&mut paused, ("count;", "basket"));
    let from = bounds_of(&mut window, "locals-row-0-name-text").center();
    let empty_row = bounds_of(&mut window, "watch-1-row-0");
    let below = point(empty_row.center().x, empty_row.bottom() + empty_row.size.height * 3.0);

    // Act
    take(&mut window, from, below);
    let has_badge = window.debug_bounds("list-drag-copy-badge").is_some();
    release(&mut window, below);

    // Assert
    assert_eq!((paused.shell.names(WATCH), has_badge), (vec!["this.total".to_owned()], true));
    assert_eq!(paused.shell.names("debug.locals"), ["total"]);

    // Act
    let own = bounds_of(&mut window, "locals-row-0").center();
    take(&mut window, from, own);
    release(&mut window, own);

    // Assert
    assert_eq!(paused.shell.names(WATCH).len(), 1, "Locals takes nothing");
}

/// Covers VARIABLES-114 and VARIABLES-132: a member of a watch, which cannot be moved in its own window, can be dropped on another Watch.
#[test]
fn drop_when_a_member_comes_from_another_watch_should_add_its_expression() {
    // Arrange
    let mut paused = ValueShell::paused_with(vec![with_members("basket", "Basket", 2, 1)]).expect("the program is paused");
    let label = json!({"name": "Label", "value": "\"first\"", "type": "string", "evaluateName": "basket.Label", "variablesReference": 0});
    paused.shell.fake_adapter.set_variables(2, vec![label]);
    let mut window = open(&mut paused, ("count;", "basket"));
    let id = paused.shell.rows("debug.locals").first().map_or_default(|row| text_in(row, "id"));
    paused.shell.run("variables.toggle-row", &[("row", &id), ("window", "locals")]);
    paused.shell.wait_until(|waiting| waiting.names("debug.locals").len() == 2);
    window.run_until_parked();
    let (from, to) = (bounds_of(&mut window, "locals-row-1-name-text").center(), bounds_of(&mut window, "watch-1-row-0").center());

    // Act
    take(&mut window, from, to);
    release(&mut window, to);

    // Assert
    assert_eq!(paused.shell.names(WATCH), ["basket.Label"]);
    assert_eq!(paused.shell.names("debug.locals"), ["basket", "Label"]);
}

/// Covers VARIABLES-114 and VARIABLES-135: a Watch in a window of its own takes what is dragged out of the main window.
#[test]
fn drop_when_the_watch_is_undocked_should_add_there() {
    // Arrange
    let mut paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
    let mut window = open(&mut paused, ("basket.Label", ".Length"));
    paused.shell.run("watch.add", &[("expression", "moved"), ("window", "watch-1")]);
    let main = window.update(|drawn, _| drawn.bounds());
    let place = Bounds::new(point(main.right() + px(50.0), main.top() + px(40.0)), size(px(500.0), px(400.0)));
    let numbers = [("x", place.left()), ("y", place.top()), ("width", place.size.width), ("height", place.size.height)];
    let numbers = numbers.map(|(name, value)| (name, f32::from(value).to_string()));
    paused.shell.run("view.watch-2", &[]);
    let pairs: Vec<(&str, &str)> = [("toolWindow", "watch-2")].into_iter().chain(numbers.iter().map(|(name, value)| (*name, value.as_str()))).collect();
    let floated = paused.shell.run("window.float", &pairs);
    window.run_until_parked();
    let main_handle = window.update(|drawn, _| drawn.window_handle());
    let own_window = paused.shell.context.update(|app| {
        let others = app.windows().into_iter().filter(|handle| *handle != main_handle);
        others.filter_map(|handle| handle.update(app, |_, drawn, _| drawn.bounds()).ok()).next_back()
    });
    let target = own_window.map_or_default(|bounds| bounds.center() - main.origin);

    // Act
    let from = place_of_selection(&mut window);
    take(&mut window, from, target);
    release(&mut window, target);
    let row = bounds_of(&mut window, "watch-1-row-0-name-text").center();
    take(&mut window, row, target);
    release(&mut window, target);

    // Assert
    assert_eq!(floated, CommandOutcome::Completed);
    assert_eq!(paused.shell.names(SECOND_WATCH), ["basket.Label", "moved"]);
    assert_eq!(paused.shell.names(WATCH), ["moved"], "the row stays where it was");
}

/// Covers VARIABLES-135: a program that runs on during the drag, and Esc, leave everything as it was.
#[test]
fn drop_when_the_program_runs_on_or_escape_is_pressed_should_add_nothing() {
    for case in ["runs", "escape"] {
        // Arrange
        let mut paused = ValueShell::paused_with(vec![plain("count", "4", "int")]).expect("the program is paused");
        let mut window = open(&mut paused, ("basket.Label", ".Length"));
        let before = editor_state(&paused.shell);
        let (text, row) = (place_of_selection(&mut window), bounds_of(&mut window, "locals-row-0-name-text").center());
        let to = bounds_of(&mut window, "watch-1-row-0").center();

        for from in [text, row] {
            // Act
            take(&mut window, from, to);
            if case == "escape" {
                window.simulate_keystrokes("escape");
            } else {
                paused.program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
                assert!(paused.shell.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("running"))));
                window.simulate_mouse_move(to + point(px(2.0), px(0.0)), Some(MouseButton::Left), Modifiers::none());
            }
            window.run_until_parked();
            let has_badge = ["editor-drag-copy-badge", "list-drag-copy-badge"].into_iter().any(|name| window.debug_bounds(name).is_some());
            release(&mut window, to);

            // Assert
            assert!(!has_badge, "{case}: nothing can be dropped");
            assert_eq!(paused.shell.names(WATCH), Vec::<String>::new(), "{case}");
            assert_eq!(editor_state(&paused.shell).0, before.0, "{case}");
        }
    }
}

/// Covers VARIABLES-113, VARIABLES-119 and VARIABLES-135: text with too many lines, nothing in it, or more than the window has room for adds nothing.
#[test]
fn add_text_when_it_does_not_fit_should_add_nothing_and_say_why() {
    // Arrange
    let shell = VariablesShell::new().expect("the shell can be set up");
    let hundred = ["row"; 100].join("\r\n");

    // Act
    let of_many = shell.refusal("watch.add-text", &[("text", &format!("{hundred}\none")), ("window", "watch-3")]);
    let of_none = shell.refusal("watch.add-text", &[("text", " \r\n\t"), ("window", "watch-3")]);
    let without = shell.refusal("watch.add-text", &[("window", "watch-3")]);
    let too_long = format!("one\n{}", "x".repeat(4_097));
    let of_long = shell.refusal("watch.add-text", &[("text", &too_long), ("window", "watch-3")]);
    let count_before = shell.state("debug.watch-3").get("rowCount").cloned();
    let filled: Vec<CommandOutcome> = (0..10).map(|_| shell.run("watch.add-text", &[("text", &hundred), ("window", "watch-3")])).collect();
    let of_full = shell.refusal("watch.add-text", &[("text", "one"), ("window", "watch-3")]);

    // Assert
    assert!(of_many.contains("100") && of_none.contains("no text") && without.contains("text"), "{of_many}, {of_none}, {without}");
    assert!(of_long.contains("4,096") && of_full.contains("1,000"), "{of_long}, {of_full}");
    assert_eq!(count_before, Some(json!(0)));
    assert!(filled.iter().all(|outcome| *outcome == CommandOutcome::Completed));
    assert_eq!(shell.state("debug.watch-3").get("rowCount"), Some(&json!(1_000)));
}

/// Covers VARIABLES-121 and VARIABLES-124: an agent adds text only with the permission to run programs.
#[test]
fn add_text_when_an_agent_may_not_run_programs_should_be_refused() {
    // Arrange
    let shell = VariablesShell::new().expect("the shell can be set up");

    for (permission, is_done) in [(READ_PROGRAM_OUTPUT.name, false), (RUN_PROGRAMS.name, true)] {
        // Act
        let outcome = run_shell_as_agent(&shell, &[permission], "watch.add-text", &[("text", "one\ntwo"), ("window", "watch-1")]);

        // Assert
        assert_eq!(outcome == CommandOutcome::Completed, is_done, "{permission}: {outcome:?}");
        assert_eq!(shell.names(WATCH).len(), if is_done { 2 } else { 0 }, "{permission}");
    }
}
