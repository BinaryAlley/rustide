//! Integration tests for the box with the value of the name under the pointer or at the caret as a feature provides it with [`PointedValues`] (VARIABLES-041,
//! VARIABLES-100, VARIABLES-103, VARIABLES-105).

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui::{
    AppContext as _, Context, IntoElement, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement as _, Render, Styled as _, Window, div, point, px, size,
};
use rustide_commands::CommandOutcome;
use rustide_language::fixtures::FakeLanguageService;
use rustide_text::ByteOffset;
use rustide_user_interface::{PointedValue, PointedValues, RegistrationError, ValueEnding, ValueRequester, register_pointed_values};
use serde_json::Value;

use crate::symbol_information::{CART, PointerShell, REST, SAMPLE, SHOW_ON_HOVER, VARIABLE, open_box};

/// The debug selector of the box with a value.
const VALUE_BOX: &str = "pointed-value";

/// How large the view of the fake feature wants to be, in pixels.
const WANTED_SIZE: (f32, f32) = (250.0, 20.0);

/// What a test does with a shell.
type Deed = fn(&mut PointerShell);

/// The view of the fake feature, which is a text.
struct FakeView;

impl Render for FakeView {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().child("three pears")
    }
}

/// What a fake feature was asked and what it answers.
#[derive(Default)]
struct FakeValues {
    /// Whether it has values.
    is_there: Cell<bool>,
    /// Whether the name [`VARIABLE`] has one.
    has_value: Cell<bool>,
    /// Whether the box stays when the pointer goes away.
    stays_open: Cell<bool>,
    /// The places that were asked about, and by whom.
    asked: RefCell<Vec<(usize, ValueRequester)>>,
    /// Tells the editor that the value is gone when it is dropped.
    ending: RefCell<Option<async_channel::Sender<ValueEnding>>>,
    /// How many views were let go of.
    closed: Cell<usize>,
}

/// Returns what registers `fake` as the feature with the values.
fn values_of(fake: &Rc<FakeValues>) -> PointedValues {
    let (present, found) = (Rc::clone(fake), Rc::clone(fake));
    PointedValues {
        is_there: Rc::new(move |_| present.is_there.get()),
        find: Rc::new(move |text, app| {
            found.asked.borrow_mut().push((text.position.get(), text.requester));
            let answering = Rc::clone(&found);
            let is_variable = (VARIABLE.0..VARIABLE.1).contains(&text.position.get()) && answering.has_value.get();
            app.spawn(async move |task_context| {
                if !is_variable {
                    return None;
                }
                let (sender, receiver) = async_channel::bounded::<ValueEnding>(1);
                answering.ending.replace(Some(sender));
                let staying = Rc::clone(&answering);
                let view = task_context.update(|view_app| {
                    let view = view_app.new(|_| FakeView);
                    view_app.observe_release(&view, move |_, _| answering.closed.set(answering.closed.get() + 1)).detach();
                    view
                });
                Some(PointedValue {
                    range: ByteOffset::new(VARIABLE.0)..ByteOffset::new(VARIABLE.1),
                    view: view.into(),
                    size: Rc::new(|room, _, _| size(px(WANTED_SIZE.0), px(WANTED_SIZE.1)).min(&room)),
                    stays_open: Rc::new(move |_| staying.stays_open.get()),
                    until: task_context.background_executor().spawn(async move { receiver.recv().await.unwrap_or(ValueEnding::OutOfDate) }),
                })
            })
        }),
    }
}

/// Opens the sample with a language that describes its names and with a feature that has a value for [`VARIABLE`].
fn with_values() -> (PointerShell, Rc<FakeValues>) {
    let shell = PointerShell::with_sample();
    let fake = registered(&shell);
    (shell, fake)
}

/// Registers a feature with a value for [`VARIABLE`] in the window of `shell`.
///
/// # Panics
///
/// Panics when another feature has values, which makes the test fail.
#[expect(clippy::expect_used, reason = "a feature that cannot be registered must fail the test that needs it")]
fn registered(shell: &PointerShell) -> Rc<FakeValues> {
    let fake = Rc::new(FakeValues::default());
    fake.is_there.set(true);
    fake.has_value.set(true);
    shell.shell.fixture.context.update(|app| register_pointed_values(app, values_of(&fake))).expect("nothing else has values");
    fake
}

/// Covers VARIABLES-100: the value comes first, below the name, and nobody is asked what the name means.
#[test]
fn pointer_when_the_name_has_a_value_should_show_it_in_place_of_what_the_name_means() {
    // Arrange
    let (mut shell, fake) = with_values();

    // Act
    shell.hover(24);
    shell.wait(REST - 1);
    let too_early = (shell.drawn(VALUE_BOX), fake.asked.borrow().len());
    shell.wait(1);

    // Assert
    assert_eq!(too_early, (None, 0));
    let drawn = shell.drawn(VALUE_BOX).expect("the box is drawn");
    let name = shell.place(VARIABLE);
    assert!(drawn.top() >= name.bottom() && drawn.top() < name.bottom() + px(5.0), "{drawn:?} below {name:?}");
    assert!(drawn.size.width > px(WANTED_SIZE.0) && drawn.size.width < px(WANTED_SIZE.0 + 5.0), "{drawn:?}");
    assert_eq!(*fake.asked.borrow(), [(24, ValueRequester::Pointer)]);
    assert_eq!((shell.shown(), shell.asked()), (Value::Null, Vec::new()));
}

/// Covers VARIABLES-100: a name without a value has the usual box.
#[test]
fn pointer_when_the_name_has_no_value_should_show_what_it_means() {
    // Arrange
    let (mut shell, fake) = with_values();

    // Act
    shell.rest_on(20);

    // Assert
    assert_eq!(shell.shown(), open_box(CART, "class Cart"));
    assert_eq!(shell.drawn(VALUE_BOX), None);
    assert_eq!(*fake.asked.borrow(), [(20, ValueRequester::Pointer)]);
}

/// Covers VARIABLES-100: while there are no values, nothing is asked and the box is the usual one.
#[test]
fn pointer_when_there_are_no_values_now_should_not_ask_for_one() {
    // Arrange
    let (mut shell, fake) = with_values();
    fake.is_there.set(false);

    // Act
    shell.rest_on(24);

    // Assert
    assert_eq!(shell.shown(), open_box(VARIABLE, "Cart cart"));
    assert!(fake.asked.borrow().is_empty());
}

/// Covers VARIABLES-100: the option about the box of the symbol is not about the value, and no symbol is asked for while it is off.
#[test]
fn pointer_when_the_box_of_the_symbol_is_switched_off_should_show_the_value_only() {
    // Arrange
    let (mut shell, _fake) = with_values();
    shell.choose(SHOW_ON_HOVER, false);

    // Act
    shell.rest_on(20);
    let of_type = (shell.shown(), shell.asked());
    shell.rest_on(24);

    // Assert
    assert_eq!(of_type, (Value::Null, Vec::new()));
    assert!(shell.drawn(VALUE_BOX).is_some());
}

/// Covers VARIABLES-100: a value needs no language service.
#[test]
fn pointer_when_no_language_describes_names_should_show_the_value() {
    // Arrange
    let mut shell = PointerShell::with_service(SAMPLE, FakeLanguageService::default());
    let _fake = registered(&shell);

    // Act
    shell.rest_on(24);

    // Assert
    assert!(shell.drawn(VALUE_BOX).is_some());
}

/// Covers VARIABLES-105: what closes the box about a symbol closes this one, and the feature hears of it.
#[test]
fn value_box_when_the_user_goes_on_should_close() {
    let deeds: [(&str, Deed); 6] = [
        ("the pointer goes elsewhere", |shell| shell.hover(15)),
        ("typing", |shell| shell.shell.run("editor.insert-text", &[("text", "x")])),
        ("a click elsewhere", |shell| shell.press(36, MouseButton::Left)),
        ("scrolling", |shell| shell.shell.run("editor.scroll-line-down", &[])),
        ("Escape", |shell| shell.press_keys("escape")),
        ("the command", |shell| shell.shell.run("edit.close-quick-info", &[])),
    ];
    for (case, deed) in deeds {
        // Arrange
        let (mut shell, fake) = with_values();
        shell.rest_on(24);
        assert!(shell.drawn(VALUE_BOX).is_some(), "case: {case}");

        // Act
        deed(&mut shell);

        // Assert
        assert_eq!((shell.drawn(VALUE_BOX), fake.closed.get()), (None, 1), "case: {case}");
    }
}

/// Covers VARIABLES-105: when the value is out of date, the box goes by itself.
#[test]
fn value_box_when_the_feature_ends_it_should_close() {
    // Arrange
    let (mut shell, fake) = with_values();
    shell.rest_on(24);

    // Act
    fake.ending.replace(None);
    shell.wait(0);

    // Assert
    assert_eq!((shell.drawn(VALUE_BOX), fake.closed.get()), (None, 1));
}

/// Covers VARIABLES-100 and VARIABLES-103: when the feature finds out that there is no value, what the name means comes in place of the box, unless that is
/// switched off.
#[test]
fn value_box_when_there_turns_out_to_be_no_value_should_make_room_for_what_the_name_means() {
    for is_symbol_wanted in [true, false] {
        // Arrange
        let (mut shell, fake) = with_values();
        shell.choose(SHOW_ON_HOVER, is_symbol_wanted);
        shell.rest_on(24);
        let before = (shell.drawn(VALUE_BOX).is_some(), shell.shown());

        // Act
        let is_told = fake.ending.take().is_some_and(|ending| ending.try_send(ValueEnding::NoValue).is_ok());
        shell.wait(0);

        // Assert
        assert_eq!((before, is_told), ((true, Value::Null), true), "wanted: {is_symbol_wanted}");
        let expected = if is_symbol_wanted { open_box(VARIABLE, "Cart cart") } else { Value::Null };
        assert_eq!((shell.shown(), shell.drawn(VALUE_BOX), fake.closed.get()), (expected, None, 1), "wanted: {is_symbol_wanted}");
        assert_eq!(fake.asked.borrow().len(), 1, "wanted: {is_symbol_wanted}");
    }
}

/// Covers VARIABLES-105: the pointer can go into the box and press there, which also a drag in it does not end.
#[test]
fn value_box_when_the_pointer_is_in_it_should_stay_open() {
    // Arrange
    let (mut shell, fake) = with_values();
    shell.rest_on(24);
    let inside = shell.drawn(VALUE_BOX).expect("the box is drawn").center();

    // Act
    shell.move_to(inside, None);
    let modifiers = gpui::Modifiers::none();
    shell.shell.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position: inside, modifiers, click_count: 1, first_mouse: false });
    shell.move_to(point(inside.x + px(500.0), inside.y + px(300.0)), Some(MouseButton::Left));
    shell.move_to(inside, Some(MouseButton::Left));
    shell.shell.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position: inside, modifiers, click_count: 1 });
    shell.shell.draw();

    // Assert
    assert!(shell.drawn(VALUE_BOX).is_some());
    assert_eq!(fake.closed.get(), 0);
}

/// Covers VARIABLES-105 and OPTDEBUG-032: a box that is to stay does not go with the pointer, but with a click elsewhere.
#[test]
fn value_box_when_the_feature_keeps_it_should_close_with_a_click_only() {
    // Arrange
    let (mut shell, fake) = with_values();
    fake.stays_open.set(true);
    shell.rest_on(24);

    // Act
    shell.rest_on(20);
    let after_moving = shell.drawn(VALUE_BOX).is_some();
    shell.press(36, MouseButton::Left);

    // Assert
    assert!(after_moving);
    assert_eq!(shell.drawn(VALUE_BOX), None);
}

/// Covers VARIABLES-103: the command asks for the caret, and its box stays while the pointer moves.
#[test]
fn show_value_when_the_caret_is_at_a_name_should_open_the_box() {
    // Arrange
    let (mut shell, fake) = with_values();
    shell.put_caret(VARIABLE.0);

    // Act
    shell.shell.run("debug.show-value", &[]);
    shell.shell.draw();
    shell.hover(15);

    // Assert
    assert!(shell.drawn(VALUE_BOX).is_some());
    assert_eq!(*fake.asked.borrow(), [(VARIABLE.0, ValueRequester::Command)]);
}

/// Covers VARIABLES-103: without values the command is disabled.
#[test]
fn show_value_when_there_are_no_values_should_refuse() {
    // Arrange
    let (shell, fake) = with_values();
    fake.is_there.set(false);

    // Act
    let outcome = shell.shell.fixture.run("debug.show-value", &[]);

    // Assert
    let CommandOutcome::Failed { message } = outcome else { panic!("the command did something: {outcome:?}") };
    assert!(message.contains("disabled"), "{message}");
}

/// Covers VARIABLES-100: the command for the symbol shows the symbol also where there is a value.
#[test]
fn quick_info_when_the_name_has_a_value_should_show_what_it_means() {
    // Arrange
    let (mut shell, fake) = with_values();
    shell.put_caret(VARIABLE.0);

    // Act
    shell.shell.run("edit.quick-info", &[]);
    shell.shell.draw();

    // Assert
    assert_eq!(shell.shown(), open_box(VARIABLE, "Cart cart"));
    assert!(fake.asked.borrow().is_empty());
}

/// Covers [`register_pointed_values`]: there is one box, so a second feature is refused.
#[test]
fn register_pointed_values_when_some_are_registered_should_fail() {
    // Arrange
    let (shell, fake) = with_values();

    // Act
    let second = shell.shell.fixture.context.update(|app| register_pointed_values(app, values_of(&fake)));

    // Assert
    assert!(matches!(second, Err(RegistrationError::PointedValuesTaken)), "{second:?}");
}
