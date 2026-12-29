//! Integration tests for the dialog that every question is drawn in (QUESTION-010 to QUESTION-037), in headless windows.

use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, Bounds, Empty, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext, point, px,
    size,
};
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{FLOAT, Question, QuestionError, QuestionId, QuestionItem, QuestionKind, QuestionService};
use serde_json::Value;

use crate::{
    asked_questions::{AskedQuestions, DELETE, SAVE, give_answer, label_of, many_items, question_of, question_state},
    file_command_shell::{EXPLORER, FileCommandShell},
};

/// Room for rounding when two lengths are compared.
const TOLERANCE: f32 = 1.0;

/// More items than the list shows at once.
const SCROLLING: usize = 50;

/// The shell with its main window, and what its features asked.
pub(crate) struct QuestionShell {
    /// The shell.
    shell: FileCommandShell,
    /// The main window.
    window: VisualTestContext,
    /// The questions and their answers.
    asked: AskedQuestions,
}

impl QuestionShell {
    /// Sets up the shell, opens its main window and registers the kinds of the tests.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        let mut shell = FileCommandShell::new()?;
        let window = shell.open_window();
        let asked = AskedQuestions::with_kinds(&shell.context).map_err(|error| error.to_string())?;
        Ok(Self { shell, window, asked })
    }

    /// Returns the app.
    pub(crate) const fn context(&self) -> &TestAppContext {
        &self.shell.context
    }

    /// Asks `question` without waiting for its dialog.
    ///
    /// # Errors
    ///
    /// Returns why it is not asked.
    fn ask(&self, question: Question) -> Result<QuestionId, QuestionError> {
        self.context().update(|app| self.asked.ask("it", question, app))
    }

    /// Asks `question` and returns its dialog's window, or `None` when not exactly one window opened.
    fn open(&self, question: Question) -> Option<VisualTestContext> {
        let before = self.context().windows();
        self.ask(question).ok()?;
        self.context().run_until_parked();
        self.window_besides(&before)
    }

    /// Returns the one window that is not among `known`, or `None` when there is none or more than one.
    pub(crate) fn window_besides(&self, known: &[AnyWindowHandle]) -> Option<VisualTestContext> {
        let opened: Vec<AnyWindowHandle> = self.context().windows().into_iter().filter(|handle| !known.contains(handle)).collect();
        let [handle] = opened.as_slice() else { return None };
        let dialog = VisualTestContext::from_window(*handle, self.context());
        dialog.run_until_parked();
        Some(dialog)
    }

    /// Returns the answers that the questions got.
    fn answers(&self) -> Vec<&'static str> {
        self.asked.answers().into_iter().map(|(_, answer)| answer).collect()
    }
}

/// Returns a question of `kind` with `count` items.
fn with_items(kind: &QuestionKind, count: usize) -> Question {
    Question { items: many_items(count), ..question_of(kind) }
}

/// Returns where the element with the debug selector `selector` is drawn, if it is. gpui looks selectors up as static text, so the selector is leaked; a test
/// leaks a few short strings.
pub(crate) fn bounds_of(window: &mut VisualTestContext, selector: &str) -> Option<Bounds<Pixels>> {
    window.debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
}

/// Returns where the button of the answer `id` is drawn.
pub(crate) fn button(dialog: &mut VisualTestContext, id: &str) -> Option<Bounds<Pixels>> {
    bounds_of(dialog, &format!("dialog-button-{}", label_of(id)))
}

/// Returns the width and height of the whole dialog, its title bar included.
pub(crate) fn dialog_size(dialog: &mut VisualTestContext) -> (f32, f32) {
    let bounds = dialog.update(|window, _| window.bounds());
    (f32::from(bounds.size.width), f32::from(bounds.size.height))
}

/// Returns the keystroke of `key`, which the tests spell as gpui does.
fn keystroke(key: &'static str) -> Keystroke {
    Keystroke { key: key.to_owned(), ..Keystroke::default() }
}

/// Presses `key`, which was down before when `is_held`.
pub(crate) fn press(dialog: &mut VisualTestContext, key: &'static str, is_held: bool) {
    dialog.simulate_event(KeyDownEvent { keystroke: keystroke(key), is_held, prefer_character_input: false });
}

/// Releases `key`.
fn release(dialog: &mut VisualTestContext, key: &'static str) {
    dialog.simulate_event(KeyUpEvent { keystroke: keystroke(key) });
}

/// Covers QUESTION-010 and QUESTION-011.
#[test]
fn ask_when_the_question_has_every_part_should_draw_them_from_top_to_bottom() {
    // Arrange
    let shell = QuestionShell::new().expect("the shell can be set up");
    let question = Question { note: Some("Open documents are closed.".into()), ..with_items(&DELETE, 3) };

    // Act
    let mut dialog = shell.open(question).expect("the dialog opens in one window of its own");

    // Assert
    assert_eq!(dialog.window_title().as_deref(), Some("Delete Files"));
    let parts = ["question-text", "question-list", "question-note"].map(|selector| bounds_of(&mut dialog, selector));
    let [Some(text), Some(list), Some(note)] = parts else { panic!("a part is not drawn: {parts:?}") };
    let cancel = button(&mut dialog, "cancel").expect("the button is drawn");
    assert!(text.bottom() <= list.top() && list.bottom() <= note.top() && note.bottom() <= cancel.top(), "{text:?}, {list:?}, {note:?}, {cancel:?}");
    assert!((list.right() - cancel.right()).abs() < px(TOLERANCE), "EDITOR-121: the last button ends where the list does");
}

/// Covers QUESTION-010, QUESTION-030 and QUESTION-031: with a line of text and a list the dialog has the captured size, and a part that it does not have leaves
/// no gap.
#[test]
fn ask_when_parts_are_missing_should_make_the_dialog_lower_by_them() {
    // Arrange
    let shell = QuestionShell::new().expect("the shell can be set up");
    let noted = Question { note: Some("Open documents are closed.".into()), ..with_items(&SAVE, 1) };
    let questions = [with_items(&SAVE, 1), noted, question_of(&SAVE), with_items(&SAVE, SCROLLING)];

    // Act
    let drawn = questions.map(|question| {
        let mut dialog = shell.open(question).expect("the dialog opens");
        let (list, note) = (bounds_of(&mut dialog, "question-list"), bounds_of(&mut dialog, "question-note"));
        let dialog_bounds = dialog_size(&mut dialog);
        dialog.simulate_keystrokes("escape");
        (dialog_bounds, list, note)
    });

    // Assert
    let [with_list, with_note, without_list, with_long_list] = drawn;
    assert_eq!(with_list.0, (336.0, 292.0), "EDITOR-121: the captured size");
    let metrics = Theme::dark().metrics;
    assert!(with_list.1.is_some_and(|list| (f32::from(list.size.height) - metrics.question_list_height.get()).abs() < TOLERANCE), "{:?}", with_list.1);
    assert!(with_note.0.1 > with_list.0.1 && with_note.2.is_some(), "the note needs room");
    let difference = with_list.0.1 - without_list.0.1;
    assert!((difference - metrics.question_list_height.get() - metrics.dialog_list_gap.get()).abs() < TOLERANCE, "{without_list:?}");
    assert_eq!((without_list.1, without_list.2), (None, None));
    assert!((with_long_list.0.1 - with_list.0.1).abs() < TOLERANCE, "the list scrolls instead of growing");
}

/// Covers QUESTION-030 and the edge case of a very long word.
#[test]
fn ask_when_the_contents_are_wide_should_grow_up_to_the_widest_dialog_and_wrap_the_text() {
    // Arrange
    let shell = QuestionShell::new().expect("the shell can be set up");
    let metrics = Theme::dark().metrics;
    let (narrowest, widest) = (metrics.question_minimum_width.get(), metrics.question_maximum_width.get());
    let wide_row = |length: usize| {
        let mut items = many_items(500);
        items.push(QuestionItem::new("w".repeat(length)));
        Question { items, ..question_of(&SAVE) }
    };
    let wide_labels = vec![("save", "Save the Documents".into()), ("dont-save", "Delete Branch and 3 Commits".into()), ("cancel", "Cancel".into())];
    let questions = [
        question_of(&SAVE),
        Question { text: "One more sentence of the question. ".repeat(6).into(), ..question_of(&SAVE) },
        Question { text: "w".repeat(400).into(), ..question_of(&SAVE) },
        Question { labels: wide_labels, ..question_of(&SAVE) },
        wide_row(55),
        wide_row(100_000),
    ];

    // Act
    let sizes = questions.map(|question| {
        let mut dialog = shell.open(question).expect("the dialog opens");
        let dialog_bounds = dialog_size(&mut dialog);
        let text = bounds_of(&mut dialog, "question-text");
        dialog.simulate_keystrokes("escape");
        assert!(text.is_some_and(|text| text.right() <= px(dialog_bounds.0)), "the text stays inside the dialog: {text:?} in {dialog_bounds:?}");
        dialog_bounds
    });

    // Assert
    let is = |width: f32, expected: f32| (width - expected).abs() < TOLERANCE;
    let [short, sentences, one_word, labels, row, hostile_row] = sizes;
    assert!(is(short.0, narrowest), "{short:?}");
    assert!(is(sentences.0, narrowest) && is(one_word.0, narrowest), "the text wraps at the dialog's width: {sentences:?}, {one_word:?}");
    assert!(sentences.1 > short.1 && one_word.1 > short.1, "and makes the dialog higher: {sentences:?}, {one_word:?}");
    assert!(labels.0 > narrowest && labels.0 <= widest, "the buttons stand in one row: {labels:?}");
    assert!(row.0 > narrowest && row.0 < widest, "the longest row counts, also when it is the last one: {row:?}");
    assert!(is(hostile_row.0, widest), "{hostile_row:?}");
}

/// Covers QUESTION-068: the dialog shows line breaks in the question and the note, and the title as the state has it.
#[test]
fn ask_when_the_texts_have_line_breaks_should_keep_them_in_the_question_and_the_note_only() {
    // Arrange
    let shell = QuestionShell::new().expect("the shell can be set up");
    let noted = |text: &'static str, note: &'static str| Question { text: text.into(), note: Some(note.into()), ..question_of(&SAVE) };
    let questions =
        [noted("a b", "c d"), noted("a\nb", "c d"), noted("a b", "c\nd"), Question { title: "Delete\nFiles\u{202E}".into(), ..noted("a b", "c d") }];

    // Act
    let drawn = questions.map(|question| {
        let mut dialog = shell.open(question).expect("the dialog opens");
        let seen = (dialog_size(&mut dialog).1, dialog.window_title());
        dialog.simulate_keystrokes("escape");
        seen
    });

    // Assert
    let [plain, question, note, title] = drawn;
    assert!(question.0 > plain.0, "the question has two lines: {question:?}, {plain:?}");
    assert!(note.0 > plain.0, "the note has two lines: {note:?}, {plain:?}");
    assert_eq!(title, (plain.0, Some("Delete\u{FFFD}Files\u{FFFD}".to_owned())), "the title stays on one line");
}

/// Covers QUESTION-014 and QUESTION-061: a click on each button gives its answer, and the buttons stand in the order of the kind.
#[test]
fn simulate_click_when_a_button_is_clicked_should_give_its_answer() {
    for (index, answer) in ["save", "dont-save", "cancel"].into_iter().enumerate() {
        // Arrange
        let shell = QuestionShell::new().expect("the shell can be set up");
        let labels = vec![("save", "Save".into()), ("dont-save", "Delete Branch and 3 Commits".into()), ("cancel", "Cancel".into())];
        let mut dialog = shell.open(Question { labels, ..question_of(&SAVE) }).expect("the dialog opens");
        let buttons = ["dialog-button-Save", "dialog-button-Delete Branch and 3 Commits", "dialog-button-Cancel"]
            .map(|selector| dialog.debug_bounds(selector).expect("the button is drawn"));

        // Act
        dialog.simulate_click(buttons[index].center(), Modifiers::none());
        shell.context().run_until_parked();

        // Assert
        let [save, delete, cancel] = buttons;
        assert!(save.right() < delete.left() && delete.right() < cancel.left(), "{buttons:?}");
        assert!(delete.size.width > save.size.width && save.size.width == cancel.size.width, "a button is as wide as its label needs: {buttons:?}");
        assert_eq!(shell.answers(), [answer]);
        assert_eq!(shell.context().windows().len(), 1, "the dialog closed");
    }
}

/// Covers QUESTION-020, QUESTION-021 and QUESTION-025: which button has the focus, seen by the answer that the keys give.
#[test]
fn simulate_keystrokes_when_the_dialog_has_the_focus_should_press_the_button_the_keys_lead_to() {
    // Arrange
    let cases = [
        ("Enter presses the default", question_of(&SAVE), "enter", "save"),
        ("also when that is the last button", question_of(&DELETE), "enter", "cancel"),
        ("Space presses the focused button", question_of(&SAVE), "space", "save"),
        ("Esc gives the way out", question_of(&SAVE), "escape", "cancel"),
        ("Esc gives it from every button", question_of(&SAVE), "tab escape", "cancel"),
        ("Tab goes on", question_of(&SAVE), "tab enter", "dont-save"),
        ("Tab goes around", question_of(&SAVE), "tab tab tab enter", "save"),
        ("Shift+Tab goes back and around", question_of(&SAVE), "shift-tab enter", "cancel"),
        ("Right goes to the next button", question_of(&SAVE), "right space", "dont-save"),
        ("Left goes back", question_of(&SAVE), "right right left enter", "dont-save"),
        ("Left goes around from the first button", question_of(&SAVE), "left enter", "cancel"),
        ("Right goes around from the last button", question_of(&DELETE), "right enter", "delete"),
        ("Right leads back to where it began", question_of(&SAVE), "right right right enter", "save"),
        ("Left from the default at the right end", question_of(&DELETE), "left enter", "delete-unsaved"),
        ("Tab passes a list that does not scroll", with_items(&DELETE, 2), "tab enter", "delete"),
        ("a list that scrolls is in the round", with_items(&DELETE, SCROLLING), "tab tab enter", "delete"),
        ("also backward", with_items(&SAVE, SCROLLING), "shift-tab shift-tab enter", "cancel"),
        ("Enter in the list presses the default", with_items(&DELETE, SCROLLING), "tab enter", "cancel"),
        ("also in a question that goes on by default", with_items(&SAVE, SCROLLING), "shift-tab enter", "save"),
        ("Esc in the list gives the way out", with_items(&SAVE, SCROLLING), "shift-tab escape", "cancel"),
    ];

    for (case, question, keys, expected) in cases {
        let shell = QuestionShell::new().expect("the shell can be set up");
        let mut dialog = shell.open(question).expect("the dialog opens");

        // Act
        for key in keys.split(' ') {
            assert_eq!(shell.answers(), Vec::<&str>::new(), "case: {case}: answered before {key}");
            dialog.simulate_keystrokes(key);
        }
        shell.context().run_until_parked();

        // Assert
        assert_eq!(shell.answers(), [expected], "case: {case}");
        assert_eq!(shell.context().windows().len(), 1, "case: {case}: the dialog closed");
    }
}

/// Covers QUESTION-026: a key that was down when the dialog opened answers neither by repeating nor by being released, and does once it is pressed again.
#[test]
fn simulate_event_when_a_key_was_down_when_the_dialog_opened_should_not_answer_until_it_is_pressed_again() {
    for (key, expected) in [("enter", "save"), ("space", "save"), ("escape", "cancel")] {
        // Arrange
        let shell = QuestionShell::new().expect("the shell can be set up");
        let mut dialog = shell.open(question_of(&SAVE)).expect("the dialog opens");

        // Act
        for _ in 0..3 {
            press(&mut dialog, key, true);
        }
        let while_held = shell.answers();
        release(&mut dialog, key);
        shell.context().run_until_parked();
        let after_release = shell.answers();
        press(&mut dialog, key, false);
        shell.context().run_until_parked();

        // Assert
        assert_eq!((while_held, after_release), (vec![], vec![]), "{key}");
        assert_eq!(shell.answers(), [expected], "{key}");
    }
}

/// Covers QUESTION-013 and the edge case of 10,000 items: all are in the list, and only the visible ones are drawn. Covers the keys of QUESTION-025 that
/// scroll.
#[test]
fn simulate_keystrokes_when_the_list_has_the_focus_should_scroll_through_every_item() {
    // Arrange
    let shell = QuestionShell::new().expect("the shell can be set up");
    let mut dialog = shell.open(with_items(&SAVE, 10_000)).expect("the dialog opens");
    let list = bounds_of(&mut dialog, "question-list").expect("the list is drawn");
    let is_shown = |window: &mut VisualTestContext, index: usize| {
        let row = bounds_of(window, &format!("question-item-{index}"));
        row.is_some_and(|row| row.top() >= list.top() - px(TOLERANCE) && row.bottom() <= list.bottom() + px(TOLERANCE))
    };
    let drawn_at_first = [0, 100, 5_000, 9_999].map(|index| bounds_of(&mut dialog, &format!("question-item-{index}")).is_some());
    dialog.simulate_keystrokes("shift-tab");
    let cases = [("down", 1, 0), ("up", 0, 9), ("pagedown", 9, 0), ("pageup", 0, 9), ("end", 9_999, 0), ("home", 0, 9_999)];

    for (key, shown, gone) in cases {
        // Act
        dialog.simulate_keystrokes(key);
        dialog.run_until_parked();

        // Assert
        assert!(is_shown(&mut dialog, shown), "{key} shows item {shown}");
        assert!(!is_shown(&mut dialog, gone), "{key} leaves item {gone}");
    }
    assert_eq!(drawn_at_first, [true, false, false, false], "only the rows that can be seen are drawn");
    assert_eq!(shell.answers(), Vec::<&str>::new());
}

/// Covers QUESTION-013 and QUESTION-030: the dimmer text stands after the item's, and a row that is too long is cut and shows all of it in a tooltip.
#[test]
fn simulate_mouse_move_when_the_pointer_rests_on_a_row_should_show_a_tooltip_only_if_the_row_is_cut() {
    // Arrange
    let shell = QuestionShell::new().expect("the shell can be set up");
    let items = vec![QuestionItem::new("a.txt").with_detail("folder"), QuestionItem::new("w".repeat(300)).with_detail("folder")];
    let mut dialog = shell.open(Question { items, ..question_of(&SAVE) }).expect("the dialog opens");
    let list = bounds_of(&mut dialog, "question-list").expect("the list is drawn");
    let rows = [0, 1].map(|index| {
        let row = bounds_of(&mut dialog, &format!("question-item-{index}")).expect("the row is drawn");
        (row, bounds_of(&mut dialog, &format!("question-item-{index}-detail")).expect("the dimmer text is drawn"))
    });

    // Act
    let tooltips = rows.map(|(row, _)| {
        dialog.simulate_mouse_move(point(row.left() + px(10.0), row.center().y), None, Modifiers::none());
        dialog.executor().advance_clock(Duration::from_secs(1));
        dialog.run_until_parked();
        dialog.debug_bounds("tooltip").is_some()
    });

    // Assert
    assert_eq!(tooltips, [false, true]);
    for (row, detail) in rows {
        assert!(row.right() <= list.right() && detail.right() <= list.right(), "everything stays inside the list: {row:?}, {detail:?}");
        assert!(detail.left() > row.left() && detail.top() >= row.top() && detail.bottom() <= row.bottom(), "{row:?}, {detail:?}");
    }
}

/// Covers QUESTION-031: on a screen that is too low the list gets smaller, and the buttons stay.
#[test]
fn simulate_resize_when_the_dialog_is_too_low_should_shrink_the_list_and_keep_the_buttons() {
    // Arrange
    let shell = QuestionShell::new().expect("the shell can be set up");
    let question = Question { note: Some("Open documents are closed.".into()), ..with_items(&SAVE, SCROLLING) };
    let mut dialog = shell.open(question).expect("the dialog opens");
    let list_before = bounds_of(&mut dialog, "question-list").expect("the list is drawn");
    let (width, height) = dialog_size(&mut dialog);
    let low = height - 100.0;

    // Act
    dialog.simulate_resize(size(px(width), px(low)));
    dialog.run_until_parked();

    // Assert
    let list = bounds_of(&mut dialog, "question-list").expect("the list is drawn");
    let save = button(&mut dialog, "save").expect("the button is drawn");
    let note = bounds_of(&mut dialog, "question-note").expect("the note is drawn");
    assert!(list.size.height < list_before.size.height, "{list:?} was {list_before:?}");
    assert!(list.bottom() <= note.top() && note.bottom() <= save.top() && save.bottom() <= px(low), "{list:?}, {note:?}, {save:?} in {low}");
}

/// Covers QUESTION-032: the dialog is centered over the window that asked.
#[test]
fn ask_when_another_window_is_active_should_center_the_dialog_over_that_one() {
    // Arrange
    let mut shell = QuestionShell::new().expect("the shell can be set up");
    let main_center = shell.window.update(|window, _| window.bounds().center());
    let mut over_main = shell.open(question_of(&SAVE)).expect("the dialog opens");
    let center_over_main = over_main.update(|window, _| window.bounds().center());
    over_main.simulate_keystrokes("escape");
    let other = shell.shell.context.open_window(size(px(600.0), px(400.0)), |_, _| Empty);
    let other_center = other
        .update(&mut shell.shell.context, |_, window, _| {
            window.activate_window();
            window.bounds().center()
        })
        .expect("the window is open");
    shell.context().run_until_parked();

    // Act
    let mut over_other = shell.open(question_of(&SAVE)).expect("the dialog opens");

    // Assert
    assert_eq!(center_over_main, main_center);
    assert_ne!(other_center, main_center, "the test needs windows in different places");
    assert_eq!(over_other.update(|window, _| window.bounds().center()), other_center);
}

/// Covers QUESTION-027.
#[test]
fn ask_when_the_question_is_answered_should_leave_the_keyboard_focus_where_it_was() {
    // Arrange
    let mut shell = QuestionShell::new().expect("the shell can be set up");
    shell.shell.show(EXPLORER);
    let focus = shell.shell.explorer_focus();
    let was_focused = shell.window.update(|window, _| focus.is_focused(window));

    // Act
    let mut dialog = shell.open(question_of(&SAVE)).expect("the dialog opens");
    dialog.simulate_keystrokes("tab enter");
    shell.context().run_until_parked();

    // Assert
    assert_eq!(shell.answers(), ["dont-save"]);
    assert!(was_focused && shell.window.update(|window, _| focus.is_focused(window)));
}

/// Covers QUESTION-035: the main window takes no clicks and keys while a question is open, and does again afterwards.
#[test]
fn simulate_event_when_a_question_is_open_should_do_nothing_in_the_main_window() {
    // Arrange
    let mut shell = QuestionShell::new().expect("the shell can be set up");
    let (first, second) = (shell.shell.open("modal-first.txt"), shell.shell.open("modal-second.txt"));
    shell.shell.change(&second);
    shell.context().run_until_parked();
    let id = shell.ask(question_of(&SAVE)).expect("no question is open");
    shell.context().run_until_parked();
    let save_all = shell.window.debug_bounds("file.save-all-button").expect("the button is drawn").center();
    let observed = |observed_shell: &QuestionShell| (observed_shell.shell.tabs().1, observed_shell.shell.changes_and_saves(&second));
    let use_window = |used_shell: &mut QuestionShell| {
        used_shell.window.simulate_click(save_all, Modifiers::none());
        used_shell.window.simulate_keystrokes("ctrl-f6");
        used_shell.window.run_until_parked();
    };

    // Act
    use_window(&mut shell);
    let while_open = observed(&shell);
    give_answer(shell.context(), id, "cancel");
    use_window(&mut shell);

    // Assert
    assert_eq!(while_open, (Some(second.clone()), Some((true, 0))), "neither the click nor the key reached the main window");
    assert_eq!(observed(&shell), (Some(first), Some((false, 1))), "both work again after the answer");
}

/// Covers the edge case of a click on its way: pressed while the question is open, released after somebody else has answered.
#[test]
fn simulate_mouse_up_when_the_question_was_answered_after_the_press_should_not_click_in_the_main_window() {
    // Arrange
    let mut shell = QuestionShell::new().expect("the shell can be set up");
    let document = shell.shell.open("late-click.txt");
    shell.shell.change(&document);
    shell.context().run_until_parked();
    let id = shell.ask(question_of(&SAVE)).expect("no question is open");
    shell.context().run_until_parked();
    let save_all = shell.window.debug_bounds("file.save-all-button").expect("the button is drawn").center();

    // Act
    shell.window.simulate_mouse_down(save_all, MouseButton::Left, Modifiers::none());
    give_answer(shell.context(), id, "cancel");
    shell.window.simulate_mouse_up(save_all, MouseButton::Left, Modifiers::none());
    shell.context().run_until_parked();

    // Assert
    assert_eq!(shell.shell.changes_and_saves(&document), Some((true, 0)));
}

/// Covers QUESTION-035: a tool window that floats in a window of its own is as closed as the main window.
#[test]
fn simulate_click_when_a_question_is_open_should_do_nothing_in_a_floating_tool_window() {
    // Arrange
    let shell = QuestionShell::new().expect("the shell can be set up");
    let before = shell.context().windows();
    shell.shell.run(FLOAT.as_str(), &[("toolWindow", EXPLORER.as_str())]);
    let mut floating = shell.window_besides(&before).expect("the tool window floats in a window of its own");
    let width = floating.update(|window, _| window.viewport_size().width);
    let close_button = point(width - px(10.0), px(10.0));
    let is_open = || shell.context().read(|app| shell.shell.docking.read(app).layout().is_open(EXPLORER));
    let id = shell.ask(question_of(&SAVE)).expect("no question is open");
    shell.context().run_until_parked();

    // Act
    floating.simulate_click(close_button, Modifiers::none());
    shell.context().run_until_parked();
    let is_open_during_the_question = is_open();
    give_answer(shell.context(), id, "cancel");
    floating.simulate_click(close_button, Modifiers::none());
    shell.context().run_until_parked();

    // Assert
    assert!(is_open_during_the_question);
    assert!(!is_open(), "the same click closes it after the answer");
}

/// Covers QUESTION-036 and the edge case of closing Rustide while a question is open.
#[test]
fn simulate_close_when_a_question_is_open_should_keep_the_main_window_and_the_question() {
    // Arrange
    let mut shell = QuestionShell::new().expect("the shell can be set up");
    let dialog = shell.open(question_of(&DELETE));
    let before = question_state(shell.context());

    // Act
    let is_closed = shell.window.simulate_close();
    shell.context().run_until_parked();

    // Assert
    assert!(!is_closed && dialog.is_some());
    assert_eq!(question_state(shell.context()), before);
    assert_eq!(shell.answers(), Vec::<&str>::new());
}

/// Covers QUESTION-065: a person sees that an agent caused the question, and nothing of the kind otherwise.
#[test]
fn ask_when_an_agent_caused_the_question_should_say_so_under_the_question() {
    for (origin, is_expected) in [(CommandOrigin::Agent(None), true), (CommandOrigin::User, false), (CommandOrigin::Rustide, false)] {
        // Arrange
        let mut shell = QuestionShell::new().expect("the shell can be set up");
        let before = shell.context().windows();
        // The window of an agent's question waits for a quiet moment in the main window (QUESTION-069).
        shell.window.update(|window, _| window.activate_window());

        // Act
        shell.ask(Question { origin, ..with_items(&SAVE, 1) }).expect("no question is open");
        shell.context().executor().advance_clock(Duration::from_secs(1));
        shell.context().run_until_parked();
        let mut dialog = shell.window_besides(&before).expect("the dialog opens");

        // Assert
        let line = bounds_of(&mut dialog, "question-agent-line");
        let (text, list) = (bounds_of(&mut dialog, "question-text"), bounds_of(&mut dialog, "question-list"));
        let (Some(text), Some(list)) = (text, list) else { panic!("{origin:?}: a part is not drawn: {text:?}, {list:?}") };
        assert_eq!(line.is_some(), is_expected, "{origin:?}");
        assert!(line.is_none_or(|line| text.bottom() <= line.top() && line.bottom() <= list.top()), "{text:?}, {line:?}, {list:?}");
    }
}

/// Covers QUESTION-022 and QUESTION-036: after an answer that led to a new question there is one dialog, with the new facts.
#[test]
fn ask_when_called_from_an_answer_should_show_one_dialog_with_the_new_question() {
    // Arrange
    let shell = QuestionShell::new().expect("the shell can be set up");
    let before = shell.context().windows();
    let asked = shell.asked.clone();
    let ask_twice = move |app: &mut App| {
        QuestionService::ask(app, question_of(&SAVE), move |_, answer_app| {
            let question = Question { title: "Asked Again".into(), ..with_items(&DELETE, 2) };
            asked.ask("again", question, answer_app).expect("the first question is closed");
        })
    };
    shell.context().update(ask_twice).expect("no question is open");
    shell.context().run_until_parked();
    let mut first = shell.window_besides(&before).expect("the first dialog is open");

    // Act
    first.simulate_keystrokes("enter");
    shell.context().run_until_parked();

    // Assert
    let mut second = shell.window_besides(&before).expect("there is exactly one dialog");
    assert_eq!(second.window_title().as_deref(), Some("Asked Again"));
    assert!(bounds_of(&mut second, "question-item-1").is_some());
    second.simulate_keystrokes("enter");
    shell.context().run_until_parked();
    assert_eq!(shell.answers(), ["cancel"], "the default button of the new question");
    assert_eq!(shell.context().windows(), before);
}

/// Covers QUESTION-065: whoever answers first decides, and the dialog does not outlive its question, even when it had no time to open.
#[test]
fn ask_when_somebody_else_answers_should_close_the_dialog() {
    for is_dialog_open in [true, false] {
        // Arrange
        let shell = QuestionShell::new().expect("the shell can be set up");
        let before = shell.context().windows();
        let id = shell.ask(question_of(&SAVE)).expect("no question is open");
        if is_dialog_open {
            shell.context().run_until_parked();
        }

        // Act
        let outcome = give_answer(shell.context(), id, "save");

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed);
        assert_eq!(shell.answers(), ["save"]);
        assert_eq!(shell.context().windows(), before, "the dialog was open: {is_dialog_open}");
        assert_eq!(question_state(shell.context()).get("id"), Some(&Value::Null));
    }
}
