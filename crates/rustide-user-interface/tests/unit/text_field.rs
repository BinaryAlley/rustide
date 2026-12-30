//! Unit tests for [`TextField`].

use std::{cell::RefCell, ops::Range, rc::Rc, time::Duration};

use gpui::{
    Bounds, ClipboardItem, Context, Entity, EntityInputHandler as _, Focusable as _, Hsla, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels,
    Subscription, TestAppContext, VisualTestContext, point, px, size,
};
use rustide_commands::{CommandOrigin, Guarded, ReadingNeeds};

use super::{TextField, TextFieldEvent, TextFieldStyle};
use crate::{ClipboardHistory, CommandDispatcher, READ_PROGRAM_OUTPUT, SharedSearch, UndoDirection};

/// The style the tests draw fields in.
const STYLE: TextFieldStyle =
    TextFieldStyle { caret: Hsla { h: 0.0, s: 0.0, l: 1.0, a: 1.0 }, caret_width: px(1.0), selection: Hsla { h: 0.6, s: 0.5, l: 0.3, a: 1.0 } };

/// A window with a field showing `text`, given the focus, and the events it reports.
struct FieldFixture {
    /// The field.
    field: Entity<TextField>,
    /// The window holding it.
    window: VisualTestContext,
    /// What the field reported, in order.
    events: Rc<RefCell<Vec<TextFieldEvent>>>,
    /// Keeps the events coming.
    _subscription: Subscription,
}

impl FieldFixture {
    /// Opens a window holding a field showing `text`, with the focus in it.
    fn new(text: &str) -> Self {
        let mut context = TestAppContext::single();
        let shown = text.to_owned();
        let window_handle = context.add_window(|_, field_context| TextField::new(&shown, STYLE, field_context));
        let mut window = VisualTestContext::from_window(window_handle.into(), &context);
        let field = window_handle.root(&mut window).expect("the window holds the field");
        let events = Rc::new(RefCell::new(Vec::new()));
        let recorded = Rc::clone(&events);
        let subscription = window.update(|_, app| app.subscribe(&field, move |_, event: &TextFieldEvent, _| recorded.borrow_mut().push(event.clone())));
        let focus = window.update(|_, app| field.focus_handle(app));
        window.update(|window, app| window.focus(&focus, app));
        window.run_until_parked();
        Self { field, window, events, _subscription: subscription }
    }

    /// Returns the field's text and selection.
    fn read(&mut self) -> (String, Range<usize>) {
        self.field.read_with(&self.window, |field, _| (field.text().to_owned(), field.selection()))
    }

    /// Returns where the characters `range` are drawn, where every one of them has one byte, or `None` before the first frame.
    fn place_of(&mut self, range: Range<usize>) -> Option<Bounds<Pixels>> {
        let field = self.field.clone();
        let element = Bounds::new(point(px(0.0), px(0.0)), size(px(100.0), px(20.0)));
        self.window.update(|window, app| field.update(app, |shown, context| shown.bounds_for_range(range, element, window, context)))
    }

    /// Forgets what the field reported so far.
    fn forget_events(&self) {
        self.events.borrow_mut().clear();
    }

    /// Returns the text on the clipboard.
    fn clipboard(&self) -> Option<String> {
        self.window.read_from_clipboard().and_then(|item| item.text())
    }
}

#[test]
fn simulate_input_when_the_field_has_the_focus_should_type_at_the_caret() {
    // Arrange
    let mut fixture = FieldFixture::new("15");

    // Act
    fixture.window.simulate_input("0%");

    // Assert
    assert_eq!(fixture.read(), ("150%".to_owned(), 4..4), "EDITOR-042: typing goes into the zoom box");
}

#[test]
fn key_down_when_editing_keys_are_pressed_should_move_select_and_delete() {
    // Arrange
    let mut fixture = FieldFixture::new("abc");

    // Act
    fixture.window.simulate_keystrokes("left backspace");
    let deleted = fixture.read();
    fixture.window.simulate_keystrokes("home delete");
    let at_start = fixture.read();
    fixture.window.simulate_keystrokes("shift-end");
    let extended = fixture.read();
    fixture.window.simulate_keystrokes("right");
    let collapsed = fixture.read();
    fixture.window.simulate_keystrokes("ctrl-a");
    let all = fixture.read();
    fixture.window.simulate_keystrokes("shift-left left");

    // Assert
    assert_eq!(deleted, ("ac".to_owned(), 1..1));
    assert_eq!(at_start, ("c".to_owned(), 0..0));
    assert_eq!(extended, ("c".to_owned(), 0..1), "Shift extends the selection");
    assert_eq!(collapsed, ("c".to_owned(), 1..1), "Right collapses a selection to its end");
    assert_eq!(all, ("c".to_owned(), 0..1), "Ctrl+A selects all");
    assert_eq!(fixture.read(), ("c".to_owned(), 0..0));
}

#[test]
fn key_down_when_enter_or_esc_is_pressed_should_report_it() {
    // Arrange
    let mut fixture = FieldFixture::new("150");

    // Act
    fixture.window.simulate_keystrokes("enter escape");

    // Assert
    assert_eq!(*fixture.events.borrow(), [TextFieldEvent::Submitted("150".to_owned()), TextFieldEvent::Cancelled], "EDITOR-042");
}

#[test]
fn pointer_down_when_the_field_lacks_the_focus_should_take_it_and_select_all_then_give_it_back_on_esc() {
    // Arrange
    let mut fixture = FieldFixture::new("100 %");
    let other = fixture.window.update(|_, app| app.focus_handle());
    fixture.window.update(|window, app| window.focus(&other, app));
    let inside = point(px(10.0), px(10.0));

    // Act
    fixture.window.simulate_mouse_down(inside, MouseButton::Left, Modifiers::none());
    fixture.window.simulate_mouse_up(inside, MouseButton::Left, Modifiers::none());
    let selected = fixture.read();
    let field = fixture.field.clone();
    let field_focus = fixture.window.update(|_, app| field.focus_handle(app));
    let has_focus = fixture.window.update(|window, _| field_focus.is_focused(window));
    fixture.window.simulate_keystrokes("escape");
    let given_back = fixture.window.update(|window, _| other.is_focused(window));

    // Assert
    assert_eq!(selected, ("100 %".to_owned(), 0..5), "EDITOR-042: a click selects the zoom, so typing replaces it");
    assert!(has_focus);
    assert!(given_back, "EDITOR-042: Esc gives the focus back");
}

#[test]
fn set_text_when_text_has_line_breaks_should_keep_one_line_with_the_caret_at_its_end() {
    // Arrange
    let mut fixture = FieldFixture::new("x");

    // Act
    fixture.field.update(&mut fixture.window, |field, field_context| field.set_text("a\nb", field_context));

    // Assert
    assert_eq!(fixture.read(), ("a b".to_owned(), 3..3));
}

#[test]
fn replace_text_in_range_when_an_input_method_composes_should_mark_then_commit() {
    // Arrange
    let mut fixture = FieldFixture::new("ab");
    let field = fixture.field.clone();

    // Act
    let marked = fixture.window.update(|window, app| {
        field.update(app, |field, field_context| {
            gpui::EntityInputHandler::replace_and_mark_text_in_range(field, None, "é", Some(1..1), window, field_context);
            gpui::EntityInputHandler::marked_text_range(field, window, field_context)
        })
    });
    fixture.window.update(|window, app| {
        field.update(app, |field, field_context| gpui::EntityInputHandler::replace_text_in_range(field, None, "è", window, field_context));
    });

    // Assert
    assert_eq!(marked, Some(2..3), "the composed character is marked");
    assert_eq!(fixture.read().0, "abè", "committing replaces the composed text");
}

/// Covers SESEARCH-030: the owner hears of every change the user makes to the text, and of nothing else.
#[test]
fn key_down_when_the_user_changes_the_text_should_report_each_change_and_no_caret_movement() {
    // Arrange
    let mut fixture = FieldFixture::new("abc");
    fixture.window.write_to_clipboard(ClipboardItem::new_string("xy".to_owned()));
    let cases = [
        ("backspace", "backspace", 1),
        ("backspace at the start", "home backspace", 0),
        ("delete", "delete", 1),
        ("delete at the end", "end delete", 0),
        ("the caret keys", "left right home end shift-left ctrl-a", 0),
        ("copy", "ctrl-c", 0),
        ("cut", "ctrl-x", 1),
        ("paste", "ctrl-v", 1),
    ];

    for (case, keys, expected) in cases {
        fixture.forget_events();

        // Act
        fixture.window.simulate_keystrokes(keys);

        // Assert
        assert_eq!(*fixture.events.borrow(), vec![TextFieldEvent::Changed; expected], "case: {case}");
    }
}

/// Covers SESEARCH-030: typing reports each character, and an owner that sets the text itself is not told about it.
#[test]
fn set_text_when_the_owner_sets_the_text_should_not_report_a_change_that_typing_reports() {
    // Arrange
    let mut fixture = FieldFixture::new("");

    // Act
    fixture.field.update(&mut fixture.window, |field, field_context| field.set_text("owner", field_context));
    fixture.window.run_until_parked();
    let after_owner = fixture.events.borrow().clone();
    fixture.window.simulate_input("ab");

    // Assert
    assert_eq!(after_owner, []);
    assert_eq!(*fixture.events.borrow(), [TextFieldEvent::Changed, TextFieldEvent::Changed]);
    assert_eq!(fixture.read().0, "ownerab");
}

/// Covers SESEARCH-008: copying, cutting and pasting work on the selected text.
#[test]
fn key_down_when_copying_cutting_and_pasting_should_use_the_clipboard_for_the_selection() {
    // Arrange
    let mut fixture = FieldFixture::new("customer order");

    // Act
    fixture.window.simulate_keystrokes("home shift-right shift-right ctrl-c");
    let copied = (fixture.clipboard(), fixture.read());
    fixture.window.simulate_keystrokes("ctrl-x");
    let cut = (fixture.clipboard(), fixture.read());
    fixture.window.simulate_keystrokes("end ctrl-v");
    let pasted = fixture.read();

    // Assert
    assert_eq!(copied, (Some("cu".to_owned()), ("customer order".to_owned(), 0..2)), "copying changes nothing");
    assert_eq!(cut, (Some("cu".to_owned()), ("stomer order".to_owned(), 0..0)));
    assert_eq!(pasted, ("stomer ordercu".to_owned(), 14..14));
}

/// Covers SESEARCH-008: without a selection there is nothing to copy or cut, so the clipboard stays as it is.
#[test]
fn key_down_when_copying_or_cutting_without_a_selection_should_leave_the_text_and_the_clipboard_alone() {
    // Arrange
    let mut fixture = FieldFixture::new("abc");
    fixture.window.write_to_clipboard(ClipboardItem::new_string("kept".to_owned()));

    // Act
    fixture.window.simulate_keystrokes("ctrl-c ctrl-x");

    // Assert
    let without_selection = (fixture.clipboard(), fixture.read());
    fixture.window.simulate_keystrokes("ctrl-a ctrl-x");
    assert_eq!(without_selection, (Some("kept".to_owned()), ("abc".to_owned(), 3..3)));
    assert_eq!((fixture.clipboard(), fixture.read()), (Some("abc".to_owned()), (String::new(), 0..0)), "with a selection the same keys cut it");
}

/// Covers SESEARCH-008: pasted line breaks become spaces, and the pasted text replaces the selection.
#[test]
fn key_down_when_text_with_line_breaks_is_pasted_should_keep_one_line() {
    // Arrange
    let mut fixture = FieldFixture::new("old");
    fixture.window.write_to_clipboard(ClipboardItem::new_string("big\ncustomer".to_owned()));

    // Act
    fixture.window.simulate_keystrokes("ctrl-a ctrl-v");

    // Assert
    assert_eq!(fixture.read(), ("big customer".to_owned(), 12..12));
}

/// Covers SESEARCH-008: undo takes the last change back, and does nothing when there is none.
#[test]
fn key_down_when_undoing_should_bring_back_the_text_before_the_last_change() {
    // Arrange
    let cases = [("a deleted selection", "ctrl-a delete"), ("a cut", "ctrl-a ctrl-x"), ("a paste", "ctrl-a ctrl-v"), ("no change", "left right")];

    for (case, keys) in cases {
        let mut fixture = FieldFixture::new("customer");
        fixture.window.write_to_clipboard(ClipboardItem::new_string("pasted".to_owned()));
        fixture.window.simulate_keystrokes(keys);
        let changed = fixture.read().0;

        // Act
        fixture.window.simulate_keystrokes("ctrl-z");

        // Assert
        assert_eq!(changed == "customer", case == "no change", "case: {case}: the text before undoing");
        assert_eq!(fixture.read().0, "customer", "case: {case}");
    }
}

/// Covers SESEARCH-008: text longer than the field scrolls sideways, so the caret is always in view.
#[test]
fn render_when_the_text_is_longer_than_the_field_should_keep_the_caret_in_view() {
    // Arrange
    let mut fixture = FieldFixture::new("");
    fixture.window.simulate_resize(size(px(100.0), px(20.0)));
    fixture.window.simulate_input(&"customer ".repeat(20));
    let cases = [("at the end", "end"), ("at the start", "home"), ("back at the end", "end"), ("one character back", "left")];

    for (case, keys) in cases {
        // Act
        fixture.window.simulate_keystrokes(keys);

        // Assert
        let (quads, scale_factor) = fixture.window.update(|window, _| (window.painted_quads(), window.scale_factor()));
        let caret = quads.iter().find(|quad| quad.background.as_solid() == Some(STYLE.caret)).map(|quad| quad.bounds);
        let caret = caret.unwrap_or_else(|| panic!("case: {case}: the caret is painted"));
        assert!(caret.left().as_f32() >= 0.0 && caret.right().as_f32() <= 100.0 * scale_factor, "case: {case}: {caret:?}");
    }
}

/// Covers SESEARCH-008: what an input method composes is taken back as one change.
#[test]
fn key_down_when_undoing_composed_text_should_take_all_of_it_back_at_once() {
    // Arrange
    let mut fixture = FieldFixture::new("ab");
    let composing = fixture.field.clone();
    fixture.window.update(|window, app| {
        composing.update(app, |field, field_context| {
            for composed in ["k", "ka", "か"] {
                gpui::EntityInputHandler::replace_and_mark_text_in_range(field, None, composed, None, window, field_context);
            }
            gpui::EntityInputHandler::replace_text_in_range(field, None, "か", window, field_context);
        });
    });
    let composed = fixture.read().0;

    // Act
    fixture.window.simulate_keystrokes("ctrl-z");

    // Assert
    let undone = fixture.read();
    fixture.window.simulate_keystrokes("ctrl-z");
    assert_eq!(composed, "abか");
    assert_eq!(undone, ("ab".to_owned(), 2..2));
    assert_eq!(fixture.read().0, "ab", "there is nothing before it");
}

/// Covers SESEARCH-008: changes are taken back one after the other, and a text the owner sets is where they end.
#[test]
fn key_down_when_undoing_several_changes_should_go_back_one_by_one_to_the_text_the_owner_set() {
    // Arrange
    let mut fixture = FieldFixture::new("old");
    fixture.window.simulate_input("x");
    fixture.field.update(&mut fixture.window, |field, field_context| field.set_text("new", field_context));
    fixture.window.simulate_input("ab");
    fixture.window.simulate_keystrokes("shift-home ctrl-x");
    let mut texts = Vec::new();

    // Act
    for _ in 0..3 {
        fixture.window.simulate_keystrokes("ctrl-z");
        texts.push(fixture.read().0);
    }

    // Assert
    assert_eq!(texts, ["newab", "new", "new"]);
}

/// Something done with a field between two runs of typing.
type FieldChange = fn(&mut FieldFixture);

/// Covers UNDOREDO-012 with EDITOR-069: a run of typing is taken back at once, and it ends when the caret moves, something is selected, or an input method
/// composes something.
#[test]
fn key_down_when_undoing_what_was_typed_should_take_back_one_run_at_a_time() {
    let cases: [(&str, FieldChange, &str); 6] = [
        ("typing goes on", |_| (), ""),
        ("the caret moves and comes back", |fixture| fixture.window.simulate_keystrokes("left right"), "one"),
        ("something is selected", |fixture| fixture.window.simulate_keystrokes("shift-left"), "one"),
        ("the owner selects something", |fixture| fixture.field.update(&mut fixture.window, |field, context| field.select_range(3..3, context)), "one"),
        ("everything is selected", |fixture| fixture.window.simulate_keystrokes("ctrl-a"), "one"),
        ("something is composed", compose_one_character, "oneか"),
    ];
    for (case, between, expected) in cases {
        // Arrange
        let mut fixture = FieldFixture::new("");
        fixture.window.simulate_input("one");
        between(&mut fixture);
        fixture.window.simulate_input(" two");

        // Act
        fixture.window.simulate_keystrokes("ctrl-z");

        // Assert
        assert_eq!(fixture.read().0, expected, "{case}");
    }
}

/// Lets an input method put a character into the field of `fixture`.
fn compose_one_character(fixture: &mut FieldFixture) {
    let composing = fixture.field.clone();
    fixture.window.update(|window, app| {
        composing.update(app, |field, field_context| {
            gpui::EntityInputHandler::replace_and_mark_text_in_range(field, None, "か", None, window, field_context);
            gpui::EntityInputHandler::replace_text_in_range(field, None, "か", window, field_context);
        });
    });
}

/// Covers UNDOREDO-012 and UNDOREDO-035: several changes are taken back or made again at once, which the owner is told once.
#[test]
fn take_steps_when_several_are_taken_should_change_the_text_once_and_restore_the_selection() {
    // Arrange
    let mut fixture = FieldFixture::new("old");
    fixture.window.simulate_input("a");
    fixture.window.simulate_keystrokes("left right b shift-home ctrl-x");
    fixture.window.simulate_input("c");
    let typed = fixture.read();
    fixture.forget_events();
    let names = |field: &TextField, direction: UndoDirection| field.step_names(direction, 0..9).iter().map(ToString::to_string).collect::<Vec<String>>();

    // Act
    let undone = fixture.field.update(&mut fixture.window, |field, field_context| {
        field.take_steps(UndoDirection::Undo, 3, field_context);
        (names(field, UndoDirection::Undo), names(field, UndoDirection::Redo), field.step_count(UndoDirection::Redo))
    });
    let after_undo = (fixture.read(), fixture.events.borrow().clone());
    fixture.forget_events();
    fixture.field.update(&mut fixture.window, |field, field_context| field.take_steps(UndoDirection::Redo, 3, field_context));

    // Assert
    assert_eq!(undone, (vec!["Typing".to_owned()], ["Typing", "Cut", "Typing"].map(str::to_owned).to_vec(), 3));
    assert_eq!(after_undo, (("olda".to_owned(), 4..4), vec![TextFieldEvent::Changed]));
    assert_eq!((fixture.read(), fixture.events.borrow().clone()), (typed, vec![TextFieldEvent::Changed]));
}

/// Covers SESEARCH-008 and UNDOREDO-012: what an input method composes is one step, also when it is made again.
#[test]
fn take_steps_when_composed_text_was_undone_should_make_all_of_it_again() {
    // Arrange
    let mut fixture = FieldFixture::new("ab");
    let composing = fixture.field.clone();
    fixture.window.update(|window, app| {
        composing.update(app, |field, field_context| {
            for composed in ["k", "ka", "か"] {
                gpui::EntityInputHandler::replace_and_mark_text_in_range(field, None, composed, None, window, field_context);
            }
            gpui::EntityInputHandler::replace_text_in_range(field, None, "か", window, field_context);
        });
    });
    let step_count = fixture.field.read_with(&fixture.window, |field, _| field.step_count(UndoDirection::Undo));

    // Act
    fixture.field.update(&mut fixture.window, |field, field_context| field.take_steps(UndoDirection::Undo, 1, field_context));
    let undone = fixture.read();
    fixture.field.update(&mut fixture.window, |field, field_context| field.take_steps(UndoDirection::Redo, 1, field_context));

    // Assert
    assert_eq!((step_count, undone), (1, ("ab".to_owned(), 2..2)));
    assert_eq!(fixture.read(), ("abか".to_owned(), 5..5));
}

#[test]
fn scroll_to_caret_when_the_caret_moves_should_scroll_as_little_as_needed() {
    // Arrange
    let cases = [
        ("a short text", (0.0, 30.0, 30.0), 0.0),
        ("the caret past the right edge", (0.0, 150.0, 200.0), 50.0),
        ("the caret in view", (50.0, 100.0, 200.0), 50.0),
        ("the caret past the left edge", (50.0, 20.0, 200.0), 20.0),
        ("a text that got shorter", (80.0, 120.0, 120.0), 20.0),
        ("a text that fits again", (80.0, 10.0, 10.0), 0.0),
    ];

    for (case, (scrolled, caret, text_width), expected) in cases {
        // Act
        let result = super::scroll_to_caret(px(scrolled), px(caret), px(text_width), px(100.0));

        // Assert
        assert_eq!(result, px(expected), "case: {case}");
    }
}

/// Covers FILEOP-022: the owner selects the part that typing replaces.
#[test]
fn select_range_when_called_should_select_that_part_so_that_typing_replaces_it() {
    // Arrange
    let mut fixture = FieldFixture::new("Class1.cs");

    // Act
    fixture.field.update(&mut fixture.window, |field, field_context| field.select_range(0..6, field_context));
    let selected = fixture.read();
    fixture.window.simulate_input("Ü");

    // Assert
    assert_eq!(selected, ("Class1.cs".to_owned(), 0..6));
    assert_eq!(fixture.read(), ("Ü.cs".to_owned(), 2..2));
}

#[test]
fn select_range_when_it_does_not_fit_the_text_should_select_whole_characters_inside_it() {
    // Arrange
    let mut fixture = FieldFixture::new("aüb");

    // Act
    fixture.field.update(&mut fixture.window, |field, field_context| field.select_range(2..99, field_context));

    // Assert
    let (text, selection) = fixture.read();
    assert!(text.get(selection.clone()).is_some(), "{selection:?}");
}

/// Covers FINDFILES-082: a text is completed only after something was put in at its end, and not after it was deleted, taken back or set by the owner.
#[test]
fn was_extended_when_the_text_changes_should_be_so_only_after_typing_at_its_end() {
    for (keys, expected) in [
        ("x", true),
        ("x y", true),
        ("ctrl-a x", true),
        ("x left", false),
        ("left x", false),
        ("backspace", false),
        ("x backspace", false),
        ("shift-left backspace", false),
        ("x y ctrl-z", false),
        ("x shift-left", false),
    ] {
        // Arrange
        let mut fixture = FieldFixture::new("abc");
        let before = fixture.field.read_with(&fixture.window, |field, _| field.was_extended());

        // Act
        fixture.window.simulate_keystrokes(keys);

        // Assert
        assert_eq!((before, fixture.field.read_with(&fixture.window, |field, _| field.was_extended())), (false, expected), "{keys}");
    }
}

/// Covers TEXTFIELD-002: a click on the left half of a character puts the caret before it and one on the right half behind it, also for the last character.
/// Right of the text it goes to the end.
#[test]
fn pointer_down_when_on_one_half_of_a_character_should_put_the_caret_at_that_side() {
    // Arrange
    let mut fixture = FieldFixture::new("one");

    for index in 0..3_usize {
        for (share, expected) in [(0.25, index), (0.75, index + 1)] {
            let character = fixture.place_of(index..index + 1).expect("the text is drawn");
            let position = point(character.left() + character.size.width * share, character.center().y);

            // Act
            fixture.window.simulate_click(position, Modifiers::none());

            // Assert
            assert_eq!(fixture.read().1, expected..expected, "{share} of the character at {index}");
        }
    }
    fixture.window.simulate_click(point(px(90.0), px(10.0)), Modifiers::none());
    assert_eq!(fixture.read().1, 3..3, "right of the text");
}

/// Covers TEXTFIELD-001 and EDITOR-051: with Ctrl the arrow keys go by words, and with Shift too they select them.
#[test]
fn key_down_when_control_and_an_arrow_are_pressed_should_go_by_words() {
    // Arrange
    let mut fixture = FieldFixture::new("one  two_b, three");
    let steps = [
        ("ctrl-left", 12..12),
        ("ctrl-left", 10..10),
        ("ctrl-left", 5..5),
        ("right ctrl-left", 5..5),
        ("ctrl-left ctrl-left", 0..0),
        ("ctrl-right", 5..5),
        ("ctrl-right ctrl-right", 12..12),
        ("ctrl-right ctrl-right", 17..17),
        ("ctrl-shift-left", 12..17),
        ("home ctrl-shift-right", 0..5),
    ];

    for (index, (keys, expected)) in steps.into_iter().enumerate() {
        // Act
        fixture.window.simulate_keystrokes(keys);

        // Assert
        assert_eq!(fixture.read().1, expected, "step {index}: {keys}");
    }
}

/// Covers TEXTFIELD-001, EDITOR-065, UNDOREDO-012 and UNDOREDO-030: Ctrl+Backspace and Ctrl+Delete delete a word in one step, or just what is selected.
#[test]
fn key_down_when_control_and_a_deleting_key_are_pressed_should_delete_a_word() {
    // Arrange
    let cases = [
        ("ctrl-backspace", ("one two ", 8)),
        ("left left ctrl-backspace", ("one two ee", 8)),
        ("ctrl-left ctrl-delete", ("one two ", 8)),
        ("left left ctrl-delete", ("one two thr", 11)),
        ("shift-left ctrl-backspace", ("one two thre", 12)),
        ("home shift-right ctrl-delete", ("ne two three", 0)),
    ];

    for (keys, (text, caret)) in cases {
        let mut fixture = FieldFixture::new("one two three");

        // Act
        fixture.window.simulate_keystrokes(keys);
        let deleted = fixture.read();
        let names = fixture.field.read_with(&fixture.window, |field, _| field.step_names(UndoDirection::Undo, 0..9));
        fixture.window.simulate_keystrokes("ctrl-z");

        // Assert
        assert_eq!(deleted, (text.to_owned(), caret..caret), "case: {keys}");
        assert_eq!(names, ["Delete Word"], "case: {keys}");
        assert_eq!(fixture.read().0, "one two three", "case: {keys}");
    }
}

/// Covers TEXTFIELD-001 and EDITOR-050: Home goes to the first character that is not blank, then to the start, and back again. In a text of blanks it goes to
/// the start at once.
#[test]
fn key_down_when_home_is_pressed_should_stop_at_the_first_character_that_is_not_blank() {
    // Arrange
    let mut fixture = FieldFixture::new("  one");
    let mut blanks = FieldFixture::new("   ");

    // Act
    let steps = ["home", "home", "home", "end shift-home"].map(|keys| {
        fixture.window.simulate_keystrokes(keys);
        fixture.read().1
    });
    blanks.window.simulate_keystrokes("home");

    // Assert
    assert_eq!(steps, [2..2, 0..0, 2..2, 2..5]);
    assert_eq!(blanks.read().1, 0..0);
}

/// Covers TEXTFIELD-003: dragging selects character by character from where the button went down, also to the left. Once it is up, the pointer selects nothing.
#[test]
fn pointer_down_when_the_pointer_is_dragged_should_select_up_to_it() {
    for (from, to, expected) in [(1, 4, 1..4), (4, 1, 1..4), (2, 2, 2..2)] {
        // Arrange
        let mut fixture = FieldFixture::new("one two");
        let [start, end, far] = [from, to, 6].map(|index| fixture.place_of(index..index).expect("the text is drawn").center());

        // Act
        fixture.window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        fixture.window.simulate_mouse_move(far, Some(MouseButton::Left), Modifiers::none());
        fixture.window.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::none());
        let dragged = fixture.read().1;
        fixture.window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
        fixture.window.simulate_mouse_move(far, None, Modifiers::none());

        // Assert
        assert_eq!(dragged, expected, "from {from} to {to}");
        assert_eq!(fixture.read().1, expected, "after the button is up, from {from} to {to}");
    }
}

/// Covers TEXTFIELD-003: the text scrolls along while the pointer is dragged out of the field at either side.
#[test]
fn pointer_down_when_the_pointer_is_dragged_out_of_the_field_should_scroll_the_text() {
    // Arrange
    let mut fixture = FieldFixture::new(&"x".repeat(60));
    fixture.window.simulate_resize(size(px(100.0), px(20.0)));
    let left = Some(MouseButton::Left);

    for (key, from, to) in [("home", 50.0, 140.0), ("end", 50.0, -40.0)] {
        fixture.window.simulate_keystrokes(key);
        fixture.window.run_until_parked();

        // Act
        fixture.window.simulate_mouse_down(point(px(from), px(10.0)), MouseButton::Left, Modifiers::none());
        fixture.window.simulate_mouse_move(point(px(to), px(10.0)), left, Modifiers::none());
        fixture.window.run_until_parked();
        let at_first = fixture.read().1;
        for step in 0..20_u8 {
            fixture.window.simulate_mouse_move(point(px(to + f32::from(step % 2)), px(10.0)), left, Modifiers::none());
            fixture.window.executor().advance_clock(Duration::from_millis(100));
            fixture.window.run_until_parked();
        }
        let in_the_end = fixture.read().1;
        fixture.window.simulate_mouse_up(point(px(to), px(10.0)), MouseButton::Left, Modifiers::none());

        // Assert
        assert!(in_the_end.len() > at_first.len() && !at_first.is_empty(), "from {key}: {at_first:?}, then {in_the_end:?}");
    }
}

/// Covers TEXTFIELD-003 and EDITOR-060: a double click selects the word under the pointer.
#[test]
fn pointer_down_when_clicked_twice_should_select_the_word() {
    // Arrange
    let mut fixture = FieldFixture::new("one two_b, six");
    let position = fixture.place_of(5..6).expect("the text is drawn").center();

    // Act
    for click_count in [1, 2] {
        let modifiers = Modifiers::none();
        fixture.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count, first_mouse: false });
        fixture.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count });
    }

    // Assert
    assert_eq!(fixture.read().1, 4..9);
}

/// Covers TEXTFIELD-003 and TEXTFIELD-010: a pasted tab stays in the text and is as wide as four spaces, while a line break beside it becomes a space.
#[test]
fn key_down_when_text_with_a_tab_is_pasted_should_keep_the_tab() {
    // Arrange
    let mut fixture = FieldFixture::new("");
    fixture.window.write_to_clipboard(ClipboardItem::new_string("a\tb\nc".to_owned()));

    // Act
    fixture.window.simulate_keystrokes("ctrl-v");
    fixture.window.run_until_parked();

    // Assert
    assert_eq!(fixture.read(), ("a\tb c".to_owned(), 5..5));
    let [tab, space] = [1..2, 3..4].map(|range| fixture.place_of(range).expect("the text is drawn").size.width);
    assert!((tab - space * 4.0).abs() < px(1.0), "tab: {tab:?}, space: {space:?}");
}

/// Covers MENUBAR-057 and MENUBAR-059: what is copied from a field is recorded, unless agents may not read it. The clipboard gets it either way.
#[test]
fn copy_selection_when_the_text_is_kept_from_agents_should_not_record_it() {
    for (is_secret, expected) in [(false, vec!["hunter2".to_owned()]), (true, Vec::new())] {
        // Arrange
        let mut fixture = FieldFixture::new("hunter2");
        fixture.window.update(|_, app| ClipboardHistory::start(app));
        if is_secret {
            fixture.field.update(&mut fixture.window, |field, _| field.set_reading_needs(&ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT))));
        }

        // Act
        fixture.window.simulate_keystrokes("ctrl-a ctrl-c");

        // Assert
        let recorded = fixture.window.update(|_, app| ClipboardHistory::texts(app));
        let recorded: Vec<String> = recorded.iter().map(|entry| entry.text.to_string()).collect();
        assert_eq!(recorded, expected, "case: {is_secret}");
        assert_eq!(fixture.window.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("hunter2"), "case: {is_secret}");
    }
}

/// Covers OPTIONS-082: a field is for everybody until its owner says that it is the user's alone, and the user goes on typing in it then.
#[test]
fn for_user_only_when_called_should_make_the_field_one_that_is_for_the_user_only() {
    // Arrange
    let fixture = FieldFixture::new("1");
    let was_for_user_only = fixture.field.read_with(&fixture.window, |field, _| field.is_for_user_only());
    let mut context = TestAppContext::single();

    // Act
    let window_handle = context.add_window(|_, field_context| TextField::new("1", STYLE, field_context).for_user_only());

    // Assert
    let mut window = VisualTestContext::from_window(window_handle.into(), &context);
    let field = window_handle.root(&mut window).expect("the window holds the field");
    window.update(|opened, app| opened.focus(&field.focus_handle(app), app));
    window.simulate_input("2");
    let (is_for_user_only, text) = field.read_with(&window, |kept, _| (kept.is_for_user_only(), kept.text().to_owned()));
    assert_eq!((was_for_user_only, is_for_user_only, text.as_str()), (false, true, "12"));
}

/// Covers DEBUGRUN-082 (Copying): while the text is kept from agents, one that copies or cuts gets the name of the permission, and neither the clipboard nor
/// the text changes. With the permission, and for a person with the keys, both work.
#[test]
fn copy_and_cut_when_the_text_is_kept_from_agents_should_refuse_only_them() {
    // Arrange
    let mut fixture = FieldFixture::new("token7413");
    fixture.window.write_to_clipboard(ClipboardItem::new_string("kept".to_owned()));
    let field = fixture.field.clone();
    fixture.window.update(|_, app| {
        field.update(app, |shown, context| {
            shown.set_reading_needs(&ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT)));
            shown.select_all(context);
        });
    });
    let as_agent = |asked: &mut FieldFixture, names_on: &[&'static str]| {
        let names_on = names_on.iter().copied().collect();
        let agent_field = asked.field.clone();
        asked.window.update(|_, app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| {
                agent_field.update(agent_app, |shown, context| [shown.copy_selection(context), shown.cut_selection(context)])
            })
        })
    };

    // Act
    let refused = as_agent(&mut fixture, &[]);
    let after_refusal = (fixture.clipboard(), fixture.read().0);
    fixture.window.simulate_keystrokes("ctrl-x");
    let of_person = (fixture.clipboard(), fixture.read().0);
    fixture.window.simulate_keystrokes("ctrl-z");
    let allowed = as_agent(&mut fixture, &[READ_PROGRAM_OUTPUT.name]);

    // Assert
    for outcome in refused {
        assert!(outcome.as_ref().is_err_and(|message| message.contains(READ_PROGRAM_OUTPUT.name)), "{outcome:?}");
    }
    assert_eq!(after_refusal, (Some("kept".to_owned()), "token7413".to_owned()));
    assert_eq!(of_person, (Some("token7413".to_owned()), String::new()));
    assert_eq!((allowed, fixture.read().0), ([Ok(()), Ok(())], String::new()));
}

/// Covers DEBUGRUN-082 (Copying): the steps of a field stay kept from agents as long as one of them can bring the text back, whatever the field shows now, and
/// no longer than that.
#[test]
fn check_steps_when_the_text_was_kept_from_agents_should_refuse_them_until_the_steps_are_gone() {
    // Arrange
    let mut fixture = FieldFixture::new("token7413");
    let field = fixture.field.clone();
    let needs = ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT));
    let check = |asked: &mut FieldFixture| {
        let checked = asked.field.clone();
        asked.window.update(|_, app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), [].into(), |agent_app| {
                (checked.read(agent_app).check_reading(agent_app).is_ok(), checked.read(agent_app).check_steps(agent_app).is_ok())
            })
        })
    };

    // Act
    fixture.window.update(|_, app| field.update(app, |shown, _| shown.set_reading_needs(&needs)));
    let at_first = check(&mut fixture);
    fixture.window.simulate_keystrokes("ctrl-a s");
    fixture.window.update(|_, app| field.update(app, |shown, _| shown.set_reading_needs(&ReadingNeeds::default())));
    let after_typing = check(&mut fixture);
    fixture.window.update(|_, app| {
        field.update(app, |shown, context| {
            shown.set_text("shop", context);
            shown.set_reading_needs(&ReadingNeeds::default());
        });
    });
    let after_another_text = check(&mut fixture);

    // Assert
    assert_eq!([at_first, after_typing, after_another_text], [(false, false), (true, false), (true, true)]);
}

/// Does `change` with the field of `fixture`, whose text is kept from agents, for an agent with the permissions `names_on`.
fn change_as_agent<T>(fixture: &mut FieldFixture, names_on: &[&'static str], change: impl FnOnce(&mut TextField, &mut Context<'_, TextField>) -> T) -> T {
    let (field, names_on) = (fixture.field.clone(), names_on.iter().copied().collect());
    fixture.window.update(|_, app| {
        field.update(app, |shown, _| shown.set_reading_needs(&ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT))));
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| field.update(agent_app, change))
    })
}

/// Covers DEBUGRUN-082 (Changing): an agent changes a field only when it may read it. Whichever way the change goes, the text and the steps stay as they are.
#[test]
fn change_by_command_when_the_text_is_kept_from_agents_should_refuse_only_them() {
    let changes: [fn(&mut TextField, &mut Context<'_, TextField>); 4] = [
        TextField::delete_forward,
        TextField::paste_clipboard,
        |field, context| field.type_text("x", context),
        |field, context| field.replace_text("x", "Replace", context),
    ];
    for (index, change) in changes.into_iter().enumerate() {
        // Arrange
        let mut fixture = FieldFixture::new("token7413");
        fixture.window.write_to_clipboard(ClipboardItem::new_string("pasted".to_owned()));
        fixture.window.simulate_keystrokes("home");

        // Act
        let refused = change_as_agent(&mut fixture, &[], |field, context| field.change_by_command(change, context));
        change_as_agent(&mut fixture, &[], change);
        let after_refusal = fixture.read().0;
        let step_count = fixture.field.read_with(&fixture.window, |field, _| field.step_count(UndoDirection::Undo));
        let allowed = change_as_agent(&mut fixture, &[READ_PROGRAM_OUTPUT.name], |field, context| field.change_by_command(change, context));
        let after_agent = fixture.read().0;
        let field = fixture.field.clone();
        let of_person = fixture.window.update(|_, app| field.update(app, |typed, context| typed.change_by_command(change, context)));

        // Assert
        assert!(refused.as_ref().is_err_and(|message| message.contains(READ_PROGRAM_OUTPUT.name)), "{index}: {refused:?}");
        assert_eq!((after_refusal.as_str(), step_count), ("token7413", 0), "{index}");
        assert_eq!((allowed, of_person), (Ok(()), Ok(())), "{index}");
        assert_ne!(after_agent, "token7413", "{index}");
    }
}

/// A command that finds the field disabled changes nothing and says so (AGENTS.md rule 30).
#[test]
fn change_by_command_when_the_field_is_disabled_should_say_so() {
    // Arrange
    let mut fixture = FieldFixture::new("one");
    let field = fixture.field.clone();

    // Act
    let outcome = fixture.window.update(|_, app| {
        field.update(app, |shown, context| {
            shown.set_enabled(false, context);
            shown.change_by_command(TextField::delete_forward, context)
        })
    });

    // Assert
    assert!(outcome.is_err(), "{outcome:?}");
    assert_eq!(fixture.read().0, "one");
}

/// Covers DEBUGRUN-082 (Changing): what an agent with the permission makes of the text is remembered, so that it is kept from agents again once the permission
/// is off and a person brings it back.
#[test]
fn delete_forward_when_an_agent_may_read_the_text_should_remember_what_it_leaves() {
    // Arrange
    let mut fixture = FieldFixture::new("to7");
    fixture.window.simulate_keystrokes("home");

    // Act
    change_as_agent(&mut fixture, &[READ_PROGRAM_OUTPUT.name], TextField::delete_forward);

    // Assert
    let left = fixture.read().0;
    let typed = fixture.window.update(|_, app| SharedSearch::with_typed_text(app, &Guarded::open("s".to_owned()), left.clone()));
    assert_eq!((left.as_str(), typed.needs()), ("o7", &ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT))));
}

/// Covers DEBUGRUN-082: Enter tells the owner the text, and a log of that event does not have it.
#[test]
fn fmt_when_a_text_was_submitted_should_not_show_it() {
    // Act
    let shown = format!("{:?}", TextFieldEvent::Submitted("token7413".to_owned()));

    // Assert
    assert!(shown.contains("Submitted") && !shown.contains("token7413"), "{shown}");
}

/// Covers DEBUGRUN-082: a text that is kept from agents does not get into a log with the field.
#[test]
fn fmt_when_the_text_is_kept_from_agents_should_not_show_it() {
    // Arrange
    let mut fixture = FieldFixture::new("token7413");
    let field = fixture.field.clone();

    // Act
    let shown = [ReadingNeeds::default(), ReadingNeeds::from(Some(&READ_PROGRAM_OUTPUT))].map(|needs| {
        fixture.window.update(|_, app| {
            field.update(app, |shown, _| shown.set_reading_needs(&needs));
            format!("{:?}", field.read(app))
        })
    });

    // Assert
    assert_eq!(shown.map(|text| text.contains("token7413")), [true, false]);
}
