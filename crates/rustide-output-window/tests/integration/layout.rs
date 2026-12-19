//! Integration tests for the layout and the toolbar of [`OutputWindow`], and for showing the window.

use gpui::{Modifiers, px, size};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_output_window::{OUTPUT_WINDOW, OutputWindow};
use rustide_user_interface::{ActiveTheme, CommandDispatcher};
use serde_json::{Value, json};

use crate::output_window_shell::{OutputWindowShell, SOURCE_BOX, TEXT_AREA, TOOLBAR, numbered, plain};

/// Returns the state of the Output window among the tool windows.
fn tool_window(shell: &OutputWindowShell) -> Value {
    let tool_windows = shell.state("shell.docking").get("toolWindows").and_then(Value::as_array).cloned().unwrap_or_default();
    tool_windows.into_iter().find(|window| window.get("id") == Some(&json!(OUTPUT_WINDOW.as_str()))).unwrap_or_default()
}

/// Covers OUTPUT-001, BUILDBASE-001 and BUILDBASE-003: the command and both shortcuts bring the window back and activate it.
#[test]
fn register_tool_window_when_the_window_was_closed_should_let_the_command_and_both_shortcuts_show_it() {
    // Arrange
    let mut shell = OutputWindowShell::new().expect("the shell can be set up");
    assert_eq!(tool_window(&shell).get("title"), Some(&json!("Output")));
    let place = shell.bounds(TEXT_AREA).center();

    for keys in ["ctrl-w o", "ctrl-alt-o"] {
        shell.run("window.close-tool-window", &[("toolWindow", OUTPUT_WINDOW.as_str())]);
        let is_open_when_closed = tool_window(&shell).get("isOpen").cloned();
        // Closing a tool window that has the focus leaves it nowhere; a click, here where the window was, gives it to the main window.
        shell.window.simulate_click(place, Modifiers::none());

        // Act
        shell.press(keys);

        // Assert
        assert_eq!(is_open_when_closed, Some(json!(false)), "keys: {keys}");
        assert_eq!(tool_window(&shell).get("isOpen"), Some(&json!(true)), "keys: {keys}");
        assert_eq!(shell.state("shell.docking").get("active"), Some(&json!(OUTPUT_WINDOW.as_str())), "keys: {keys}");
    }
    let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new("view.output"))).expect("the command is registered");
    assert_eq!((command.label, command.shortcut), ("Output", Some("Ctrl+W, O")));
}

/// Covers BUILDBASE-001: the window exists once.
#[test]
fn create_when_called_twice_should_return_an_error() {
    // Arrange
    let shell = OutputWindowShell::new().expect("the shell can be set up");

    // Act
    let second = shell.context.update(OutputWindow::create);

    // Assert
    assert!(second.is_err(), "the commands of the window were registered twice");
}

/// Covers OUTPUT-001, OUTPUT-003 and OUTPUT-004: the toolbar above the text, which fills the rest on its own fill; the text 13 px from the left, with no line
/// numbers or other margins before it, in rows as high as the editor's.
#[test]
fn render_when_there_is_text_should_put_it_below_the_toolbar_and_fill_the_rest() {
    // Arrange
    let lines = numbered(100);

    // Act
    let (mut shell, _output) = OutputWindowShell::with_lines(lines).expect("the shell can be set up");

    // Assert
    let (toolbar, area) = (shell.bounds(TOOLBAR), shell.bounds(TEXT_AREA));
    let first = shell.number("firstVisibleLine").expect("the state says which line is first") + 1;
    let (row, text) = (shell.row(first).expect("the line is drawn"), shell.text_bounds(first).expect("the text is drawn"));
    let metrics = shell.context.read(|app| ActiveTheme::of(app).metrics);
    assert_eq!(toolbar.size.height, px(metrics.tool_window_toolbar_height.get()));
    assert!((area.top() - toolbar.bottom()).abs() <= px(1.0), "toolbar: {toolbar:?}, text: {area:?}");
    assert!(area.size.height > toolbar.size.height * 2.0, "the text does not fill the rest: {area:?}");
    assert!(area.size.width > toolbar.size.width * 0.9 && area.right() <= toolbar.right(), "toolbar: {toolbar:?}, text: {area:?}");
    assert_eq!(text.left() - area.left(), px(metrics.output_text_inset.get()));
    assert_eq!(row.size.height, px(metrics.editor_line_height.get()));
    let fill = shell.color(|theme| theme.colors.output_fill);
    assert_eq!((shell.color_at(area.center()), shell.color_at(row.center())), (Some(fill), Some(fill)), "a line has a box of its own");
}

/// Covers OUTPUT-002, OUTPUT-062, NOTDONE-003, NOTDONE-006 and BUILDBASE-040: every control is in its place from stage 1 on, and those of later stages are
/// marked.
#[test]
fn toolbar_when_read_should_list_every_control_in_order() {
    // Arrange
    let expected = [
        json!(["output.select-source", "Show output from", true]),
        json!("separator"),
        json!(["output.go-to-message", "Find Message in Code", true]),
        json!("separator"),
        json!(["output.previous-message", "Go to Previous Message", false]),
        json!(["output.next-message", "Go to Next Message", false]),
        json!("separator"),
        json!(["output.clear", "Clear All", false]),
        json!("separator"),
        json!(["output.toggle-word-wrap", "Toggle Word Wrap", false]),
    ];
    let mut shell = OutputWindowShell::new().expect("the shell can be set up");

    // Act
    let toolbar = shell.field("toolbar").as_array().cloned().unwrap_or_default();

    // Assert
    let is_separator = |entry: &Value| entry["kind"] == json!("separator");
    let shown: Vec<Value> = toolbar
        .iter()
        .map(|entry| if is_separator(entry) { json!("separator") } else { json!([entry["command"], entry["tooltip"], entry["isImplemented"]]) })
        .collect();
    assert_eq!(shown, expected);
    assert!(toolbar.iter().all(|entry| is_separator(entry) || entry["isEnabled"].is_boolean()), "toolbar: {toolbar:?}");
    let wash = shell.color(|theme| theme.colors.not_implemented_icon_wash);
    let mut left = shell.bounds(SOURCE_BOX).right();
    for (button, is_marked) in [
        ("output.go-to-message-button", false),
        ("output.previous-message-button", true),
        ("output.next-message-button", true),
        ("output.clear-button", true),
        ("output.toggle-word-wrap-button", true),
    ] {
        let bounds = shell.bounds(button);
        assert!(bounds.left() >= left, "{button} is not right of what comes before it");
        assert_eq!(shell.color_at(bounds.center()) == Some(wash), is_marked, "{button}: the red of what is not implemented");
        left = bounds.right();
    }
}

/// Covers AGENTS.md rule 30: the commands of later stages say that they do nothing yet, and do nothing.
#[test]
fn create_when_called_should_register_the_commands_of_later_stages_as_not_implemented() {
    // Arrange
    let (shell, _output) = OutputWindowShell::with_lines(numbered(3)).expect("the shell can be set up");

    for command in ["output.previous-message", "output.next-message", "output.clear", "output.toggle-word-wrap"] {
        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{command}: {outcome:?}");
        assert_eq!((shell.number("lineCount"), shell.field("isWrapping")), (Some(3), json!(false)), "{command}");
    }
}

/// Covers OUTPUT-002: the box is 230 px wide, and shorter in a narrow window, down to 80 px. No button is cut off before the box is at its shortest.
#[test]
fn render_when_the_window_is_narrow_should_shorten_the_box_before_it_cuts_off_buttons() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines([plain("one")]).expect("the shell can be set up");
    let wide = shell.bounds(SOURCE_BOX);
    let around_the_box = wide.left() + (shell.bounds("output.toggle-word-wrap-button").right() - wide.right());

    // Act
    shell.window.simulate_resize(size(around_the_box + px(150.0), px(800.0)));
    shell.window.run_until_parked();
    let narrow = (shell.bounds(SOURCE_BOX).size.width, shell.bounds("output.toggle-word-wrap-button").right(), shell.bounds(TOOLBAR).right());
    shell.window.simulate_resize(size(around_the_box + px(40.0), px(800.0)));
    shell.window.run_until_parked();
    let narrowest = shell.bounds(SOURCE_BOX).size.width;

    // Assert
    assert_eq!(wide.size.width, px(230.0));
    assert!(narrow.0 < px(230.0) && narrow.0 > px(80.0), "narrow: {narrow:?}");
    assert!(narrow.1 <= narrow.2 + px(1.0), "a button is cut off while the box can still be shorter: {narrow:?}");
    assert_eq!(narrowest, px(80.0));
}

/// Covers OUTPUT-005: without any output the box is empty and disabled; an output without text is still shown in it.
#[test]
fn render_when_there_is_no_text_should_stay_blank_and_show_the_chosen_output() {
    // Arrange
    let mut shell = OutputWindowShell::new().expect("the shell can be set up");
    let is_enabled = |read: &OutputWindowShell| read.toolbar_entry("output.select-source").get("isEnabled").cloned();
    let without_output = (is_enabled(&shell), shell.drawn_lines());

    // Act
    shell.click(SOURCE_BOX);
    let list_without_output = shell.window.debug_bounds("menu-choice-0");
    let output = shell.register("Build").expect("the name is new");
    output.append([plain("one")]);
    shell.settle();
    let drawn_with_text = shell.drawn_lines();
    drop(output.clear());
    shell.settle();

    // Assert
    assert_eq!(without_output, (Some(json!(false)), vec![]));
    assert_eq!(list_without_output, None, "a disabled box opened a list");
    assert_eq!(drawn_with_text, [0]);
    assert_eq!((is_enabled(&shell), shell.field("selected")), (Some(json!(true)), json!("Build")));
    assert_eq!(shell.drawn_lines(), Vec::<usize>::new());
}

/// Covers the edge case of OUTPUT-010 that the window is closed while text arrives: all of it is there when the window is opened.
#[test]
fn render_when_the_window_was_closed_while_text_arrived_should_show_all_of_it() {
    // Arrange
    let (mut shell, output) = OutputWindowShell::with_lines(numbered(2)).expect("the shell can be set up");
    shell.run("window.close-tool-window", &[("toolWindow", OUTPUT_WINDOW.as_str())]);
    output.append(numbered(3));
    shell.settle();
    let drawn_while_closed = shell.drawn_lines();

    // Act
    shell.show();

    // Assert
    assert_eq!(drawn_while_closed, Vec::<usize>::new());
    assert_eq!(shell.drawn_lines(), [0, 1, 2, 3, 4]);
}
