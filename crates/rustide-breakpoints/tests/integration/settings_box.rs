//! Integration tests for the box Breakpoint Settings as a person uses it: its place, its rows, its lists and its keys (BREAKPOINT-012, BREAKPOINT-030,
//! BREAKPOINT-031, BREAKPOINT-033, BREAKPOINT-036, BREAKPOINT-090 to BREAKPOINT-099, BREAKPOINT-103).

use std::{fs, time::Duration};

use gpui::{Bounds, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ScaledPixels, VisualTestContext};
use rustide_commands::CommandOutcome;
use rustide_editor_view::{EditorView, EmbeddedEditor};
use rustide_text::LineIndex;
use rustide_theme::Theme;
use rustide_user_interface::{FileAccess, to_color};
use rustide_workspace::SourcePosition;
use serde_json::{Value, json};

use crate::breakpoints_shell::{BreakpointsShell, draw, painted_count};

/// Opens the box as it is.
const SETTINGS: &str = "debug.breakpoint-settings";
/// Opens it with a condition to edit.
const CONDITIONS: &str = "debug.breakpoint-conditions";
/// Opens it with a message to edit.
const ACTIONS: &str = "debug.breakpoint-actions";
/// Closes it.
const CLOSE: &str = "debug.close-breakpoint-settings";

/// Longer than "Saved" stands behind a row.
const SAVED_WAIT: Duration = Duration::from_secs(3);

/// The shell with its window open and breakpoints on the lines 4, 5 and 7.
struct OpenShell {
    /// The shell.
    shell: BreakpointsShell,
    /// The main window.
    window: VisualTestContext,
}

impl OpenShell {
    /// Sets it up.
    fn new() -> Result<Self, String> {
        Ok(Self::of(BreakpointsShell::new()?))
    }

    /// Opens the window of `shell` and sets the breakpoints.
    fn of(mut shell: BreakpointsShell) -> Self {
        for line in [4, 5, 7] {
            shell.run_at("debug.set-breakpoint", &shell.cart(), line);
        }
        let window = shell.open_window();
        Self { shell, window }
    }

    /// Embeds an editor in that of the document, as a peek view does, and draws what came of it.
    ///
    /// # Errors
    ///
    /// Returns why it was not embedded.
    fn embed_editor(&mut self) -> Result<(), String> {
        let (documents, path) = (self.shell.documents.clone(), self.shell.cart());
        let embedded = self.shell.context.update(|app| {
            let view = documents.read(app).active().map(|entry| entry.view().clone()).ok_or("no document is open")?;
            let host = view.downcast::<EditorView>().map_err(|_| "the document shows no text")?;
            host.update(app, |shown, context| {
                let access = FileAccess::now(context);
                let editor = shown.open_embedded(path, SourcePosition { line: 1, column: None }, access, context);
                shown.embed(EmbeddedEditor { editor, line: LineIndex::new(0), height: 100.0, strip: None }, context)
            })
        });
        draw(&mut self.window);
        embedded
    }

    /// Runs the command `id` for the breakpoint on `line`, and draws what came of it.
    fn open(&mut self, id: &'static str, line: u32) -> CommandOutcome {
        let outcome = self.shell.run_at(id, &self.shell.cart(), line);
        draw(&mut self.window);
        outcome
    }

    /// Presses the keys `keys`.
    fn press(&mut self, keys: &str) {
        self.window.simulate_keystrokes(keys);
        draw(&mut self.window);
    }

    /// Types `text`.
    fn type_text(&mut self, text: &str) {
        self.window.simulate_input(text);
        draw(&mut self.window);
    }

    /// Returns where the element `selector` is drawn.
    fn bounds(&mut self, selector: &'static str) -> Option<Bounds<Pixels>> {
        draw(&mut self.window);
        self.window.debug_bounds(selector)
    }

    /// Returns whether the element `selector` is drawn.
    fn is_drawn(&mut self, selector: &'static str) -> bool {
        self.bounds(selector).is_some()
    }

    /// Clicks the middle of the element `selector`.
    ///
    /// # Panics
    ///
    /// Panics when it is not drawn, which makes the test fail.
    fn click(&mut self, selector: &'static str) {
        let drawn = self.bounds(selector);
        assert!(drawn.is_some(), "{selector} is not drawn: {}", self.state());
        self.click_at(drawn.unwrap_or_default().center());
    }

    /// Clicks at `position`. The frame between the press and the release is drawn, as on a screen.
    fn click_at(&mut self, position: Point<Pixels>) {
        let (button, modifiers) = (MouseButton::Left, Modifiers::none());
        self.window.simulate_mouse_move(position, None, modifiers);
        self.window.simulate_event(MouseDownEvent { position, modifiers, button, click_count: 1, first_mouse: false });
        draw(&mut self.window);
        self.window.simulate_event(MouseUpEvent { position, modifiers, button, click_count: 1 });
        draw(&mut self.window);
    }

    /// Returns the open boxes as the state has them.
    fn boxes(&self) -> Vec<Value> {
        self.shell.state("debug.breakpoint-settings").get("boxes").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns the open box, or null when there is none.
    fn state(&self) -> Value {
        self.boxes().into_iter().next().unwrap_or_default()
    }

    /// Returns the part `name` of the open box.
    fn part(&self, name: &str) -> Value {
        self.state().get(name).cloned().unwrap_or_default()
    }

    /// Returns the part `name` of what the breakpoint on `line` has.
    fn setting(&self, line: u32, name: &str) -> Value {
        let entry = self.shell.breakpoints().into_iter().find(|entry| entry.get("line") == Some(&json!(line)));
        entry.and_then(|entry| entry.get(name).cloned()).unwrap_or_default()
    }

    /// Returns the text of the document.
    ///
    /// # Panics
    ///
    /// Panics when the state has none, which makes the test fail.
    fn text(&self) -> String {
        let documents = self.shell.state("shell.documents");
        let text = documents.pointer("/documents/0/state/text").and_then(Value::as_str);
        assert!(text.is_some(), "the document has no text: {documents}");
        text.unwrap_or_default().to_owned()
    }

    /// Returns the line of the caret.
    fn caret_line(&self) -> Option<u64> {
        self.shell.state("shell.documents").pointer("/documents/0/state/caret/line").and_then(Value::as_u64)
    }
}

/// Covers BREAKPOINT-030, BREAKPOINT-031, BREAKPOINT-090, BREAKPOINT-091 and BREAKPOINT-103: the box opens below the line of the breakpoint with the keyboard,
/// and holds a row for each thing.
#[test]
fn box_when_settings_is_run_should_open_below_the_line_with_every_control() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    let text = open.text();

    // Act
    let outcome = open.open(SETTINGS, 5);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed, "status: {}", open.shell.status());
    let state = open.state();
    let expected = [
        ("line", json!(5)),
        ("character", json!(9)),
        ("hasKeyboard", json!(true)),
        ("conditions", json!([])),
        ("canAddCondition", json!(false)),
        ("message", Value::Null),
        ("isDisabledOnceHit", json!(false)),
        ("isWaiting", json!(false)),
        ("waitsFor", Value::Null),
        ("canWaitForCount", json!(2)),
    ];
    for (name, value) in expected {
        assert_eq!(state.get(name), Some(&value), "{name}: {state}");
    }
    assert!(state.get("rows").and_then(Value::as_u64).is_some_and(|rows| rows > 5), "{state}");
    for control in ["location", "conditions", "actions", "once-hit", "waits", "close", "tab", "tab-close"] {
        let selector: &'static str = format!("breakpoint-box-{control}").leak();
        assert!(open.is_drawn(selector), "{control}");
    }
    assert_eq!(open.caret_line(), Some(5));
    assert_eq!(open.text(), text);
    let (drawn, line) = (open.bounds("breakpoint-box").expect("it is drawn"), open.bounds("editor-indicator-margin-5").expect("the line is drawn"));
    assert!(drawn.top() >= line.bottom(), "box {drawn:?}, line {line:?}");
}

/// Covers BREAKPOINT-030 and BREAKPOINT-091: the fill says whether the box has the keyboard.
#[test]
fn box_when_the_text_takes_the_keyboard_should_get_the_other_fill_and_stay_open() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(SETTINGS, 5);
    let fills = |shown: &mut OpenShell| {
        draw(&mut shown.window);
        let focused = painted_count(&mut shown.window, |colors| colors.breakpoint_box_focused_fill);
        (focused > 0, shown.part("hasKeyboard"))
    };
    let before = fills(&mut open);

    // Act
    let area = open.bounds("editor-text-area").expect("the text is drawn");
    open.click_at(gpui::point(area.center().x, area.top() + gpui::px(5.0)));
    let after = fills(&mut open);

    // Assert
    assert_eq!((before, after), ((true, json!(true)), (false, json!(false))));
}

/// Covers BREAKPOINT-090 and BREAKPOINT-031: the button Close has the fill of the accent color and no border.
#[test]
fn box_when_it_is_open_should_draw_close_in_the_accent_color_without_a_border() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(SETTINGS, 5);
    let close = open.bounds("breakpoint-box-close").expect("Close is drawn");

    // Act
    let (quads, scale) = open.window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));

    // Assert
    let is_near = |drawn: f32, place: Pixels| (drawn - f32::from(place) * scale).abs() < 0.5;
    let is_close = |bounds: &Bounds<ScaledPixels>| {
        is_near(bounds.origin.x.0, close.left())
            && is_near(bounds.origin.y.0, close.top())
            && is_near(bounds.size.width.0, close.size.width)
            && is_near(bounds.size.height.0, close.size.height)
    };
    let drawn: Vec<_> = quads.iter().filter(|quad| is_close(&quad.bounds)).map(|quad| (quad.background.as_solid(), quad.border_color.a)).collect();
    assert_eq!(drawn, [(Some(to_color(Theme::dark().colors.dialog_accent_button_fill)), 0.0)]);
}

/// Covers BREAKPOINT-033, BREAKPOINT-092, BREAKPOINT-096 and BREAKPOINT-102: Conditions opens the box with a condition to edit, which has the keyboard, and
/// Enter takes it over. "Saved" stands behind it for a moment.
#[test]
fn condition_when_enter_is_pressed_should_be_taken_over_and_say_so_for_a_moment() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(CONDITIONS, 5);
    let new_row = open.part("conditions");

    // Act
    open.type_text("total == 3");
    let typed = open.setting(5, "expression");
    open.press("enter");
    let is_saved_shown = open.is_drawn("breakpoint-box-saved");
    open.shell.context.executor().advance_clock(SAVED_WAIT);

    // Assert
    assert_eq!(new_row, json!([{ "kind": "expression", "comparison": "isTrue", "text": "", "isEditing": true }]));
    assert_eq!(typed, Value::Null, "nothing is saved while it is typed");
    assert_eq!((open.setting(5, "expression"), open.setting(5, "when")), (json!("total == 3"), json!("isTrue")));
    assert_eq!(open.part("conditions"), json!([{ "kind": "expression", "comparison": "isTrue", "text": "total == 3", "isEditing": false }]));
    assert_eq!((is_saved_shown, open.is_drawn("breakpoint-box-saved")), (true, false));
}

/// Covers DOCWELL-067 with BREAKPOINT-033: a condition and a message that were typed right before the document floats, or is docked again, are taken over.
#[test]
fn texts_when_the_document_goes_to_another_window_should_be_taken_over() {
    for (edit, field, setting) in [(CONDITIONS, "breakpoint-box-condition-text", "expression"), (ACTIONS, "breakpoint-box-message-text", "message")] {
        // Arrange
        let mut open = OpenShell::new().expect("the shell can be set up");
        open.open(edit, 5);
        open.click(field);
        open.type_text("isFull");
        let before = open.setting(5, setting);

        // Act
        let outcome = open.shell.run("window.float-document", &[]);
        open.shell.context.run_until_parked();

        // Assert
        assert_eq!((before, outcome), (Value::Null, CommandOutcome::Completed), "{setting}");
        assert_eq!(open.setting(5, setting), json!("isFull"), "{setting}: {}", open.state());
    }
}

/// Covers BREAKPOINT-033 and BREAKPOINT-098: a text is taken over when another control gets the focus, and an empty one stays to be edited.
#[test]
fn condition_when_another_control_is_clicked_should_be_taken_over_unless_it_is_empty() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(CONDITIONS, 5);

    // Act
    open.click("breakpoint-box-once-hit");
    let empty = open.part("conditions");
    open.click("breakpoint-box-condition-text");
    open.type_text("isFull");
    open.click("breakpoint-box-once-hit");

    // Assert
    assert_eq!(empty.pointer("/0/isEditing"), Some(&json!(true)));
    assert_eq!(open.setting(5, "expression"), json!("isFull"));
    assert_eq!(open.part("isDisabledOnceHit"), json!(false), "both clicks counted");
}

/// Covers BREAKPOINT-096: Esc in a text drops it, a new one and a changed one, and Esc elsewhere closes the box and gives the keyboard to the text.
#[test]
fn escape_when_a_text_is_edited_should_drop_it_and_close_the_box_the_next_time() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(CONDITIONS, 5);

    // Act
    open.type_text("a");
    open.press("escape");
    let dropped = open.part("conditions");
    open.shell.run_at("debug.set-breakpoint-conditions", &open.shell.cart(), 7);
    open.click("breakpoint-box-conditions");
    open.type_text("isFull");
    open.press("enter");
    open.click("breakpoint-box-condition-expression");
    open.type_text("other");
    open.press("escape");
    let as_before = open.part("conditions");
    open.press("escape");
    let closed = open.state();
    let text = open.text();
    open.type_text("x");

    // Assert
    assert_eq!(dropped, json!([]));
    assert_eq!(as_before, json!([{ "kind": "expression", "comparison": "isTrue", "text": "isFull", "isEditing": false }]));
    assert_eq!(closed, Value::Null);
    assert_eq!(open.setting(5, "expression"), json!("isFull"));
    assert_ne!(open.text(), text, "typing goes into the document again");
}

/// Covers BREAKPOINT-092: Cancel behind a text drops it as Esc does.
#[test]
fn cancel_when_it_is_clicked_should_drop_what_is_edited() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");

    for (command, text, cancel) in [
        (CONDITIONS, "breakpoint-box-condition-text", "breakpoint-box-condition-cancel"),
        (ACTIONS, "breakpoint-box-message-text", "breakpoint-box-message-cancel"),
    ] {
        // Act
        open.open(command, 5);
        open.type_text("total");
        let was_there = open.is_drawn(text);
        open.click(cancel);

        // Assert
        assert!(was_there && !open.is_drawn(text), "{command}");
        assert_eq!((open.part("conditions"), open.part("message")), (json!([]), Value::Null), "{command}");
        assert_eq!((open.setting(5, "expression"), open.setting(5, "message")), (Value::Null, Value::Null), "{command}");
    }
}

/// Covers BREAKPOINT-098 and BREAKPOINT-103: Ctrl+Enter takes a text over and closes the box; with a text that makes no sense it stays open and says why, in
/// the words of the command, until the text is another one.
#[test]
fn close_when_a_text_is_not_taken_over_should_take_it_over_or_stay_open() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(ACTIONS, 5);

    // Act
    open.type_text("total {total");
    open.press("ctrl-enter");
    let (refused, is_problem_shown) = (open.part("message"), open.is_drawn("breakpoint-box-problem"));
    let status = open.shell.status();
    open.type_text("}");
    let corrected = open.part("message");
    open.press("ctrl-enter");

    // Assert
    let problem = refused.get("problem").and_then(Value::as_str).unwrap_or_default().to_owned();
    assert!(problem.contains("brace") && is_problem_shown, "{refused}");
    assert_eq!(problem, status, "the words of the command");
    assert_eq!(corrected.get("problem"), None, "{corrected}");
    assert_eq!(open.state(), Value::Null);
    assert_eq!((open.setting(5, "message"), open.setting(5, "continue")), (json!("total {total}"), json!(true)));
}

/// Covers BREAKPOINT-098: closing drops an empty text, so that a plain breakpoint stays.
#[test]
fn close_when_the_text_is_empty_should_leave_a_plain_breakpoint() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");

    for command in [CONDITIONS, ACTIONS] {
        // Act
        open.open(command, 5);
        open.click("breakpoint-box-close");

        // Assert
        assert_eq!(open.state(), Value::Null, "{command}");
        assert_eq!((open.setting(5, "expression"), open.setting(5, "message")), (Value::Null, Value::Null), "{command}");
        assert_eq!(open.shell.lines().len(), 3, "{command}");
    }
}

/// Covers BREAKPOINT-091: the cross of the tab closes the box.
#[test]
fn tab_when_its_cross_is_clicked_should_close_the_box() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(SETTINGS, 5);

    // Act
    open.click("breakpoint-box-tab-close");

    // Assert
    assert_eq!(open.state(), Value::Null);
    assert!(!open.is_drawn("breakpoint-box"));
}

/// Covers BREAKPOINT-090 and BREAKPOINT-092: a second condition has the kind that is left, the box grows by its row, and no third one can be added.
#[test]
fn add_condition_when_there_is_an_expression_should_add_a_hit_count_below_it() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(CONDITIONS, 5);
    let while_editing = open.part("canAddCondition");
    open.type_text("isFull");
    open.press("enter");
    let (can_add, height) = (open.part("canAddCondition"), open.bounds("breakpoint-box").expect("it is drawn").size.height);

    // Act
    open.click("breakpoint-box-add-condition");
    open.type_text("3");
    open.press("enter");

    // Assert
    assert_eq!((while_editing, can_add, open.part("canAddCondition")), (json!(false), json!(true), json!(false)));
    let kinds: Vec<Value> = open.part("conditions").as_array().into_iter().flatten().filter_map(|row| row.get("kind").cloned()).collect();
    assert_eq!(kinds, [json!("expression"), json!("hitCount")]);
    assert_eq!(open.setting(5, "hitCondition"), json!({ "hits": "equal", "count": 3 }));
    assert_eq!(open.setting(5, "expression"), json!("isFull"));
    assert!(!open.is_drawn("breakpoint-box-add-condition"));
    let grown = open.bounds("breakpoint-box").expect("it is drawn").size.height;
    assert!(grown <= height + gpui::px(22.0), "the row of the condition came and that of the button went: {height:?}, {grown:?}");
    let [first, second] = ["breakpoint-box-condition-expression", "breakpoint-box-condition-hitCount"].map(|row| open.bounds(row).expect("it is drawn"));
    assert!(first.bottom() <= second.top(), "{first:?}, {second:?}");
}

/// Covers BREAKPOINT-092: the cross behind a condition removes it, and clearing the check box removes all of them.
#[test]
fn conditions_when_they_are_removed_should_go_from_the_breakpoint() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    let cart = open.shell.cart().to_string_lossy().into_owned();
    let set = [("file", cart.as_str()), ("line", "5"), ("expression", "isFull"), ("hits", "equal"), ("count", "3")];
    open.shell.run("debug.set-breakpoint-conditions", &set);
    open.open(SETTINGS, 5);

    // Act
    open.click("breakpoint-box-remove-expression");
    let after_one = (open.setting(5, "expression"), open.setting(5, "hitCondition"));
    open.shell.run("debug.set-breakpoint-conditions", &set);
    draw(&mut open.window);
    let is_checked = open.is_drawn("breakpoint-box-conditions-check");
    open.click("breakpoint-box-conditions");

    // Assert
    assert_eq!(after_one, (Value::Null, json!({ "hits": "equal", "count": 3 })));
    assert_eq!((is_checked, open.is_drawn("breakpoint-box-conditions-check")), (true, false));
    assert_eq!((open.setting(5, "expression"), open.setting(5, "hitCondition")), (Value::Null, Value::Null));
}

/// Covers BREAKPOINT-093: another comparison of a condition that is taken over is saved at once.
#[test]
fn comparison_when_it_is_chosen_for_a_saved_condition_should_be_saved_at_once() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(CONDITIONS, 5);
    open.type_text("total");
    open.press("enter");

    // Act
    open.click("breakpoint-box-comparison-expression");
    let has_list = open.is_drawn("breakpoint-box-choice-1");
    open.click("breakpoint-box-choice-1");

    // Assert
    assert!(has_list && !open.is_drawn("breakpoint-box-choice-1"));
    assert_eq!((open.setting(5, "expression"), open.setting(5, "when")), (json!("total"), json!("hasChanged")));
}

/// Covers BREAKPOINT-093: another kind makes the condition one that is edited, and the old one stays until the new one is taken over. A choice in the row that
/// is edited saves nothing.
#[test]
fn kind_when_another_one_is_chosen_should_keep_the_old_condition_until_the_new_one_is_taken_over() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(CONDITIONS, 5);
    open.type_text("total");
    open.press("enter");

    // Act
    open.click("breakpoint-box-kind-expression");
    open.click("breakpoint-box-choice-1");
    let (row, kept) = (open.part("conditions"), open.setting(5, "expression"));
    open.click("breakpoint-box-comparison-hitCount");
    open.click("breakpoint-box-choice-2");
    let after_comparison = open.setting(5, "hitCondition");
    open.type_text("4");
    open.press("enter");

    // Assert
    assert_eq!(row, json!([{ "kind": "hitCount", "comparison": "equal", "text": "", "isEditing": true }]));
    assert_eq!((kept, after_comparison), (json!("total"), Value::Null));
    assert_eq!((open.setting(5, "expression"), open.setting(5, "hitCondition")), (Value::Null, json!({ "hits": "atLeast", "count": 4 })));
}

/// Covers BREAKPOINT-093 and BREAKPOINT-096: Esc in an open list closes the list alone, and the text that is edited is not taken over by it.
#[test]
fn list_when_escape_is_pressed_should_close_and_leave_the_box_and_the_text() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(CONDITIONS, 5);
    open.type_text("tot");

    // Act
    open.click("breakpoint-box-comparison-expression");
    let has_list = open.is_drawn("breakpoint-box-choice-0");
    open.press("escape");
    open.type_text("al");

    // Assert
    assert!(has_list && !open.is_drawn("breakpoint-box-choice-0"));
    assert_eq!(open.part("conditions"), json!([{ "kind": "expression", "comparison": "isTrue", "text": "total", "isEditing": true }]));
    assert_eq!(open.setting(5, "expression"), Value::Null);
}

/// Covers BREAKPOINT-094: Actions takes a message, whose check box says whether the program goes on, and clearing it removes the message.
#[test]
fn actions_when_a_message_is_given_should_save_it_with_whether_the_program_goes_on() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(SETTINGS, 5);

    // Act
    open.click("breakpoint-box-actions");
    let new_message = open.part("message");
    open.type_text("total {total}");
    open.click("breakpoint-box-continue");
    let saved = (open.setting(5, "message"), open.setting(5, "continue"));
    let shown = open.part("message");
    open.click("breakpoint-box-actions");

    // Assert
    assert_eq!(new_message, json!({ "text": "", "continue": true, "isEditing": true }));
    assert_eq!(saved, (json!("total {total}"), json!(false)));
    assert_eq!(shown, json!({ "text": "total {total}", "continue": false, "isEditing": false }));
    assert_eq!((open.part("message"), open.setting(5, "message")), (Value::Null, Value::Null));
}

/// Covers BREAKPOINT-031 and BREAKPOINT-094: whether the program goes on can be said before there is a message, and is saved with it.
#[test]
fn continue_when_it_is_cleared_before_the_message_is_typed_should_be_saved_with_it() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(ACTIONS, 5);

    // Act
    open.click("breakpoint-box-continue");
    let before = (open.part("message"), open.setting(5, "message"));
    open.click("breakpoint-box-message-text");
    open.type_text("here");
    open.press("enter");

    // Assert
    assert_eq!(before, (json!({ "text": "", "continue": false, "isEditing": true }), Value::Null));
    assert_eq!((open.setting(5, "message"), open.setting(5, "continue")), (json!("here"), json!(false)));
}

/// Covers BREAKPOINT-095: the list has the others by place, without one that waits for this one, and what is chosen is saved at once.
#[test]
fn waiting_when_a_breakpoint_is_chosen_should_be_saved_and_cleared_with_the_check_box() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    let cart = open.shell.cart().to_string_lossy().into_owned();
    open.shell.run("debug.set-breakpoint-dependency", &[("file", &cart), ("line", "4"), ("awaitedFile", &cart), ("awaitedLine", "5")]);
    open.open(SETTINGS, 5);

    // Act
    open.click("breakpoint-box-waits");
    let empty = (open.part("isWaiting"), open.part("waitsFor"), open.part("canWaitForCount"));
    open.click("breakpoint-box-awaited");
    let has_second = open.is_drawn("breakpoint-box-choice-1");
    open.click("breakpoint-box-choice-0");
    let chosen = (open.part("waitsFor"), open.setting(5, "waitsFor"));
    open.click("breakpoint-box-waits");

    // Assert
    assert_eq!(empty, (json!(true), Value::Null, json!(1)));
    assert!(!has_second, "line 4 waits for this one");
    assert_eq!(chosen, (json!({ "file": cart, "line": 7, "character": 9 }), json!({ "file": cart, "line": 7 })));
    assert_eq!((open.part("isWaiting"), open.setting(5, "waitsFor")), (json!(false), Value::Null));
}

/// Covers BREAKPOINT-031: the check box Disable breakpoint once hit follows the breakpoint, whoever changes it.
#[test]
fn once_hit_when_it_is_pressed_should_change_the_breakpoint_and_follow_it() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(SETTINGS, 5);

    // Act
    open.click("breakpoint-box-once-hit");
    let pressed = (open.setting(5, "isDisabledOnceHit"), open.is_drawn("breakpoint-box-once-hit-check"));
    open.shell.run_at("debug.set-breakpoint-once-hit", &open.shell.cart(), 5);

    // Assert
    assert_eq!(pressed, (json!(true), true));
    assert!(!open.is_drawn("breakpoint-box-once-hit-check"));
}

/// Covers BREAKPOINT-096: the first check box has the keyboard at first, Space and Enter press what has it, and Tab and Shift+Tab go around all controls.
#[test]
fn keys_when_the_box_has_the_keyboard_should_go_around_it_and_press_its_controls() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(SETTINGS, 5);

    // Act
    open.press("space");
    let by_space = open.part("conditions").as_array().map(Vec::len);
    open.press("escape shift-tab shift-tab enter");
    let is_closed = open.state() == Value::Null;
    open.open(SETTINGS, 5);
    open.press("tab tab enter");
    let by_enter = open.part("isDisabledOnceHit");
    // The location, the four check boxes and Close are the whole circle.
    open.press("tab tab tab tab tab tab enter");

    // Assert
    assert_eq!(by_space, Some(1));
    assert!(is_closed, "back from the first check box come the location and Close");
    assert_eq!(by_enter, json!(true));
    assert_eq!(open.part("isDisabledOnceHit"), json!(false), "after a whole circle the same control has it");
}

/// Covers BREAKPOINT-097: what is typed goes into the text box alone, and no shortcut for the document or for breakpoints does anything there.
#[test]
fn shortcuts_when_a_text_box_has_the_keyboard_should_not_act_on_the_document() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(CONDITIONS, 5);
    let before = (open.text(), open.shell.breakpoints(), open.caret_line());

    // Act
    open.type_text("total == 3");
    open.press(
        "f9 ctrl-f9 ctrl-l ctrl-d ctrl-k ctrl-c ctrl-g ctrl-f ctrl-h f3 shift-f3 ctrl-f3 ctrl-i alt-f12 up down pageup pagedown ctrl-home ctrl-end delete",
    );
    let after = (open.text(), open.shell.breakpoints(), open.caret_line());
    let row = open.part("conditions");

    // Assert
    assert_eq!(after, before);
    assert_eq!(row, json!([{ "kind": "expression", "comparison": "isTrue", "text": "total == 3", "isEditing": true }]));
    assert_eq!(open.part("hasKeyboard"), json!(true));
}

/// Covers BREAKPOINT-097: the keys of the clipboard, Undo and Select All act on the text box.
#[test]
fn editing_keys_when_a_text_box_has_the_keyboard_should_act_on_it() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(CONDITIONS, 5);
    let document = open.text();
    let text = |shown: &OpenShell| shown.part("conditions").pointer("/0/text").cloned().unwrap_or_default();

    // Act
    open.type_text("total");
    open.press("ctrl-a ctrl-x");
    let cut = text(&open);
    open.press("ctrl-v ctrl-v");
    let pasted = text(&open);
    open.press("ctrl-z");

    // Assert
    assert_eq!((cut, pasted, text(&open)), (json!(""), json!("totaltotal"), json!("total")));
    assert_eq!(open.text(), document);
}

/// Covers BREAKPOINT-097: a shortcut that has nothing to do with the document works in the box too.
#[test]
fn shortcuts_when_they_belong_to_the_shell_should_work_in_the_box() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(CONDITIONS, 5);
    let before = open.shell.state("shell.docking");

    // Act
    open.press("ctrl-d b");
    let after = open.shell.state("shell.docking");

    // Assert
    assert_ne!(after, before, "the Breakpoints window opened");
    assert!(after.to_string().contains("breakpoints"), "{after}");
}

/// Covers BREAKPOINT-090: the box keeps its size when the text is zoomed, stays below its line when lines are inserted above, and follows its breakpoint.
#[test]
fn box_when_the_text_is_zoomed_or_edited_above_should_keep_its_size_and_its_line() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(SETTINGS, 5);
    let before = open.bounds("breakpoint-box-close").expect("it is drawn");
    let first = open.bounds("breakpoint-box").expect("it is drawn");

    // Act
    open.shell.run("editor.set-zoom", &[("percent", "150")]);
    let zoomed = open.bounds("breakpoint-box-close").expect("it is drawn");
    let zoomed_box = open.bounds("breakpoint-box").expect("it is drawn");
    open.shell.put_caret("class");
    open.shell.run("editor.insert-text", &[("text", "\n\n")]);
    let (state, moved) = (open.state(), open.bounds("breakpoint-box").expect("it is drawn"));

    // Assert
    assert_eq!(zoomed.size, before.size);
    assert_eq!(zoomed.top() - zoomed_box.top(), before.top() - first.top(), "what is in the box keeps its place in it");
    assert_eq!(state.get("line"), Some(&json!(7)));
    assert!(moved.top() > zoomed_box.top());
    assert_eq!(moved.size, zoomed_box.size);
    let line = open.bounds("editor-indicator-margin-7").expect("the line is drawn");
    assert!(moved.top() >= line.bottom());
}

/// Covers BREAKPOINT-090: the box is as high as its content, whatever that is, in whole rows of the text: below Close is its room and less than a row more.
#[test]
fn box_when_its_content_grows_should_grow_with_it() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(SETTINGS, 5);
    let room = |shown: &mut OpenShell| {
        let (whole, close) = (shown.bounds("breakpoint-box").expect("it is drawn"), shown.bounds("breakpoint-box-close").expect("Close is drawn"));
        (whole.bottom() - close.bottom(), whole.size.height)
    };
    let least = gpui::px(Theme::dark().metrics.breakpoint_box_bottom.get());
    let most = least + open.bounds("editor-indicator-margin-5").expect("the line is drawn").size.height;
    let (below, mut height) = room(&mut open);
    assert!(below >= least && below < most, "{below:?}");

    for (selector, keys) in [("breakpoint-box-conditions", "a enter"), ("breakpoint-box-add-condition", "x tab tab"), ("breakpoint-box-actions", "{ tab tab")] {
        // Act
        open.click(selector);
        open.press(keys);

        // Assert
        let (below_now, height_now) = room(&mut open);
        assert!(below_now >= least && below_now < most, "{selector}: {below_now:?}, {}", open.state());
        assert!(height_now >= height, "{selector}: {height:?}, {height_now:?}");
        height = height_now;
    }
    assert!(open.is_drawn("breakpoint-box-problem"), "a wrong text and its reason are part of it: {}", open.state());
}

/// Covers BREAKPOINT-090: a document has one box, which goes with its breakpoint and with its document.
#[test]
fn box_when_its_breakpoint_or_its_document_goes_should_close() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(SETTINGS, 5);

    // Act
    open.open(SETTINGS, 7);
    let lines: Vec<Value> = open.boxes().iter().filter_map(|shown| shown.get("line").cloned()).collect();
    open.shell.run_at("debug.remove-breakpoint", &open.shell.cart(), 7);
    let after_removal = open.boxes().len();
    open.open(SETTINGS, 5);
    let again = open.boxes().len();
    open.shell.run("window.close-document", &[]);

    // Assert
    assert_eq!(lines, [json!(7)]);
    assert_eq!((after_removal, again, open.boxes().len()), (0, 1, 0));
}

/// Covers BREAKPOINT-090 and BREAKPOINT-098: a text that makes no sense keeps the box open also when the box of another breakpoint is asked for.
#[test]
fn box_when_another_one_is_opened_over_a_wrong_text_should_stay() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(ACTIONS, 5);
    open.type_text("{total");

    // Act
    let outcome = open.open(SETTINGS, 7);

    // Assert
    assert_eq!(open.part("line"), json!(5), "{outcome:?}");
    assert!(open.shell.status().contains("brace"), "status: {}", open.shell.status());
}

/// Covers BREAKPOINT-098: a document that closes takes the text of its box over first, and drops one that makes no sense without a question.
#[test]
fn box_when_its_document_closes_should_take_its_text_over_unless_it_makes_no_sense() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");

    for (command, line, text, name, expected) in [
        (CONDITIONS, 5, "isFull", "expression", json!("isFull")),
        (ACTIONS, 5, "here", "message", json!("here")),
        (ACTIONS, 7, "{total", "message", Value::Null),
    ] {
        // Act
        open.open(command, line);
        open.type_text(text);
        // The user works in another program, so that the text does not lose the focus before.
        open.window.deactivate_window();
        let outcome = open.shell.run("window.close-document", &[]);
        open.window.update(|window, _| window.activate_window());
        draw(&mut open.window);

        // Assert
        assert_eq!((outcome, open.boxes().len()), (CommandOutcome::Completed, 0), "{text}");
        assert_eq!(open.setting(line, name), expected, "{text}");
        assert_eq!(open.shell.state("shell.question").get("id"), Some(&Value::Null), "{text}");
    }
}

/// Covers BREAKPOINT-098: what takes the place of the box, as a peek view does, has its text taken over first.
#[test]
fn box_when_an_editor_takes_its_place_should_take_its_text_over() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(CONDITIONS, 5);
    open.type_text("isFull");

    // Act
    let result = open.embed_editor();

    // Assert
    assert_eq!((result, open.boxes().len()), (Ok(()), 0));
    assert_eq!((open.setting(5, "expression"), open.setting(5, "when")), (json!("isFull"), json!("isTrue")));
}

/// Covers BREAKPOINT-098: with a text that makes no sense the box keeps its place, and the reason stands in it and is what the other one gets.
#[test]
fn box_when_an_editor_would_take_its_place_over_a_wrong_text_should_stay_and_say_why() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(ACTIONS, 5);
    open.type_text("{total");

    // Act
    let refused = open.embed_editor();

    // Assert
    assert!(refused.as_ref().is_err_and(|reason| reason.contains("brace")), "{refused:?}");
    assert_eq!(open.part("line"), json!(5));
    assert_eq!(open.part("message").get("problem").and_then(Value::as_str).map(str::to_owned), refused.err());
    assert!(open.is_drawn("breakpoint-box-problem"));
    assert_eq!(open.setting(5, "message"), Value::Null);
}

/// Covers BREAKPOINT-098: Rustide takes the text over before it ends, so that it is in the user's own file, and drops one that makes no sense.
#[test]
fn box_when_rustide_exits_should_have_its_text_in_the_file() {
    for (text, is_kept) in [("here", true), ("{here", false)] {
        // Arrange
        let settings = tempfile::tempdir().expect("a temporary folder can be created");
        let shell = BreakpointsShell::keeping_in(Some(settings.path().to_path_buf())).expect("the shell can be set up");
        let mut open = OpenShell::of(shell);
        open.open(ACTIONS, 5);
        open.type_text(text);

        // Act
        open.shell.run("file.exit", &[]);

        // Assert
        let file = fs::read_to_string(settings.path().join("breakpoints.json")).expect("the breakpoints are kept");
        assert!(file.contains("Cart.cs"), "{file}");
        assert_eq!(file.contains("here"), is_kept, "{text}: {file}");
    }
}

/// Covers BREAKPOINT-099: the location names the place, says whether the source must match while the option is on, and a click shows the statement.
#[test]
fn location_when_it_is_clicked_should_put_the_caret_at_the_statement() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(SETTINGS, 5);
    open.shell.put_caret("done");
    let matching = open.part("location");

    // Act
    open.click("breakpoint-box-location");
    let (line, has_keyboard) = (open.caret_line(), open.part("hasKeyboard"));

    // Assert
    assert_eq!(matching, json!("Cart.cs, Line: 5, Character: 9, Must match source"));
    assert_eq!((line, has_keyboard), (Some(5), json!(false)));
}

/// Covers BREAKPOINT-036: the box stays open while the breakpoint is switched off and on.
#[test]
fn box_when_its_breakpoint_is_disabled_should_stay_open() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.open(SETTINGS, 5);

    // Act
    open.shell.run_at("debug.disable-breakpoint", &open.shell.cart(), 5);

    // Assert
    assert_eq!(open.part("line"), json!(5));
}

/// Covers BREAKPOINT-102: without arguments the commands act at the caret, and a line without a breakpoint is refused.
#[test]
fn open_commands_when_no_place_is_given_should_act_at_the_caret() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.shell.put_caret("total");

    // Act
    let outcome = open.shell.run(CONDITIONS, &[]);
    let line = open.part("line");
    open.press("escape escape");
    open.shell.put_caret("class");
    let without = open.shell.run(CONDITIONS, &[]);

    // Assert
    assert_eq!((outcome, line), (CommandOutcome::Completed, json!(7)));
    assert!(matches!(without, CommandOutcome::Failed { .. }), "{without:?}");
    assert_eq!(open.state(), Value::Null);
}

/// Covers BREAKPOINT-102 and BREAKPOINT-105: the character says which of several breakpoints of a line is meant.
#[test]
fn settings_when_the_character_is_given_should_open_the_box_of_that_breakpoint() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    open.shell.set_on_part(5, 12, 14);
    let cart = open.shell.cart().to_string_lossy().into_owned();

    // Act
    open.shell.run(SETTINGS, &[("file", &cart), ("line", "5"), ("character", "12")]);
    let second = open.part("character");
    open.press("escape");
    open.open(SETTINGS, 5);

    // Assert
    assert_eq!((second, open.part("character")), (json!(12), json!(9)));
}

/// Covers BREAKPOINT-102: a breakpoint that has a condition or a message already is opened as it is.
#[test]
fn open_commands_when_the_breakpoint_has_the_setting_should_edit_nothing() {
    // Arrange
    let mut open = OpenShell::new().expect("the shell can be set up");
    let cart = open.shell.cart().to_string_lossy().into_owned();
    open.shell.run("debug.set-breakpoint-conditions", &[("file", &cart), ("line", "5"), ("expression", "isFull")]);
    open.shell.run("debug.set-breakpoint-action", &[("file", &cart), ("line", "5"), ("message", "here")]);

    // Act
    open.open(CONDITIONS, 5);
    let conditions = open.part("conditions");
    open.press("escape");
    open.open(ACTIONS, 5);

    // Assert
    assert_eq!(conditions.pointer("/0/isEditing"), Some(&json!(false)));
    assert_eq!(open.part("message").get("isEditing"), Some(&json!(false)));
}

/// Covers BREAKPOINT-102: a file that is not open yet is opened with the box in it, also without a window.
#[test]
fn settings_when_the_file_is_not_open_should_open_it_with_the_box() {
    // Arrange
    let shell = BreakpointsShell::new().expect("the shell can be set up");
    shell.run_at("debug.set-breakpoint", &shell.cart(), 5);

    // Act
    let outcome = shell.run_at(SETTINGS, &shell.cart(), 5);
    let open = shell.state("debug.breakpoint-settings");
    let closed = shell.run(CLOSE, &[]);

    // Assert
    assert_eq!((outcome, closed), (CommandOutcome::Completed, CommandOutcome::Completed), "status: {}", shell.status());
    assert_eq!(open.pointer("/boxes/0/line"), Some(&json!(5)), "{open}");
    assert_eq!(shell.state("debug.breakpoint-settings"), json!({ "boxes": [] }));
}
