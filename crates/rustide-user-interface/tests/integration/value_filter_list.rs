//! Integration tests for [`ValueFilterList`].

use std::{mem, rc::Rc};

use gpui::{
    AppContext as _, Context, Entity, IntoElement, Modifiers, ParentElement as _, Render, Styled as _, Subscription, TestAppContext, VisualTestContext, Window,
    div, point, px,
};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, FilterValue, ValueFilterEvent, ValueFilterList, to_color};
use serde_json::{Value, json};

/// A window with an open list of values.
struct ListWindow {
    /// The list.
    list: Entity<ValueFilterList>,
    /// What it told.
    events: Vec<ValueFilterEvent>,
    /// The subscription to it.
    _subscription: Subscription,
}

impl Render for ListWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().child(self.list.clone())
    }
}

/// Returns the values `values`, each with whether it is shown and one result more than the one before, and whether the column is filtered.
fn listed(values: &[(&str, bool)]) -> (Rc<[FilterValue]>, bool) {
    let value = |(index, (text, is_shown)): (usize, &(&str, bool))| FilterValue { text: (*text).to_owned().into(), count: index + 1, is_shown: *is_shown };
    (values.iter().enumerate().map(value).collect(), values.iter().any(|(_, is_shown)| !is_shown))
}

/// Opens a window with the list of `values`.
fn open<'context>(context: &'context mut TestAppContext, values: &[(&str, bool)]) -> (Entity<ListWindow>, &'context mut VisualTestContext) {
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let shown = listed(values);
    let (opened, window) = context.add_window_view(|list_window, view_context| {
        let list = view_context.new(|list_context| ValueFilterList::new("values", shown, point(px(20.0), px(20.0)), list_window, list_context));
        let subscription = view_context.subscribe(&list, |this: &mut ListWindow, _, event: &ValueFilterEvent, _| this.events.push(event.clone()));
        ListWindow { list, events: Vec::new(), _subscription: subscription }
    });
    window.run_until_parked();
    (opened, window)
}

/// Returns what the list told, and forgets it.
fn told(opened: &Entity<ListWindow>, window: &mut VisualTestContext) -> Vec<ValueFilterEvent> {
    opened.update(window, |this, _| mem::take(&mut this.events))
}

/// Returns the rows of the list as state.
fn rows(opened: &Entity<ListWindow>, window: &mut VisualTestContext) -> Value {
    window.update(|_, app| opened.read(app).list.read(app).rows_state(app))
}

/// Covers FINDFILES-089: the keys go from row to row, not to the line and not to Clear Filter while it is disabled, and Enter or Space does what a click does.
#[test]
fn key_down_when_rows_are_chosen_should_tell_what_they_stand_for() {
    let switched = |value: &'static str, is_shown| ValueFilterEvent::ValueSwitched { value: value.into(), is_shown };
    let cases = [
        (&[("", true), (".cs", true)][..], "down enter", vec![ValueFilterEvent::AllSwitched { is_shown: false }]),
        (&[("", true), (".cs", true)], "down down space", vec![switched("", false)]),
        (&[("", false), (".cs", true)], "down enter", vec![ValueFilterEvent::Cleared]),
        (&[("", false), (".cs", false)], "down down enter", vec![ValueFilterEvent::AllSwitched { is_shown: true }]),
        (&[("", false), (".cs", true)], "up space", vec![switched(".cs", false)]),
        (&[("", false), (".cs", true)], "down x escape", vec![ValueFilterEvent::Dismissed]),
    ];
    for (values, keys, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let (opened, window) = open(&mut context, values);

        // Act
        window.simulate_keystrokes(keys);

        // Assert
        assert_eq!(told(&opened, window), expected, "{values:?}, {keys}");
    }
}

/// Covers FINDFILES-089: the box of (Select All) has a filled square while only some values are shown, and neither that nor a mark while none is.
#[test]
fn render_when_some_values_are_hidden_should_have_a_square_in_the_box_for_all() {
    for (values, is_checked, has_square, has_mark) in [
        (&[("a", true), ("b", true)][..], json!(true), false, true),
        (&[("a", true), ("b", false)], Value::Null, true, false),
        (&[("a", false), ("b", false)], json!(false), false, false),
    ] {
        // Arrange
        let mut context = TestAppContext::single();

        // Act
        let (opened, window) = open(&mut context, values);

        // Assert
        let drawn = ["values-2-some", "values-2-check"].map(|name| window.debug_bounds(name));
        assert_eq!((drawn.map(|bounds| bounds.is_some()), rows(&opened, window)[2]["isChecked"].clone()), ([has_square, has_mark], is_checked), "{values:?}");
        if let [Some(square), _] = drawn {
            let mark = to_color(Theme::dark().colors.dialog_check_box_mark);
            let (quads, scale) = window.update(|painted, _| (painted.painted_quads(), painted.scale_factor()));
            assert!(
                quads.iter().any(|quad| quad.background.as_solid() == Some(mark) && square.scale(scale).contains(&quad.bounds.center())),
                "it is not filled"
            );
        }
    }
}

/// Covers SCROLLBAR-006, SCROLLBAR-010 and SCROLLBAR-014: values that do not all fit have a scroll bar beside them, whose arrow scrolls by one of them and
/// chooses none.
#[test]
fn scroll_bar_when_the_values_do_not_fit_should_be_beside_them_and_scroll_them() {
    let texts: Vec<String> = (0..200).map(|index| format!(".x{index}")).collect();
    for (count, has_bar) in [(2, false), (200, true)] {
        // Arrange
        let mut context = TestAppContext::single();
        let values: Vec<_> = texts.iter().take(count).map(|text| (text.as_str(), true)).collect();
        let (opened, window) = open(&mut context, &values);
        let (first, bar) = (window.debug_bounds("values-3"), window.debug_bounds("values-scroll-bar"));

        // Act
        if let Some(arrow) = window.debug_bounds("values-scroll-arrow-down") {
            window.simulate_click(arrow.center(), Modifiers::none());
            window.run_until_parked();
        }

        // Assert
        assert_eq!((bar.is_some(), window.debug_bounds("values-3").is_none()), (has_bar, has_bar), "{count} values");
        assert!(bar.is_none_or(|place| first.is_some_and(|row| row.right() <= place.left())), "{first:?} is beside {bar:?}");
        assert_eq!(told(&opened, window), vec![], "{count} values");
    }
}

/// Covers FINDFILES-086 and FINDFILES-089: other values take the place of those before, also wider ones, and a column can be filtered by a value that is gone.
#[test]
fn set_values_when_called_should_show_these() {
    // Arrange
    let mut context = TestAppContext::single();
    let (opened, window) = open(&mut context, &[("a", true)]);
    let narrow = window.debug_bounds("values-3").map(|row| row.size.width).expect("the value is drawn");
    let long = "a much longer value than the one that was there before";

    // Act
    opened.update(window, |this, view_context| {
        this.list.update(view_context, |list, list_context| list.set_values((listed(&[("", true), (long, true)]).0, true), list_context));
    });
    window.run_until_parked();

    // Assert
    let state = rows(&opened, window);
    let shown: Vec<_> = state.as_array().into_iter().flatten().map(|row| json!([row["text"], row["count"], row["isEnabled"]])).collect();
    assert_eq!(
        shown,
        [
            json!(["Clear Filter", null, true]),
            json!([null, null, null]),
            json!(["(Select All)", null, true]),
            json!(["<blank>", 1, true]),
            json!([long, 2, true])
        ]
    );
    assert!(window.debug_bounds("values-4").is_some_and(|row| row.size.width > narrow), "the list did not get wider");
}

/// Covers FINDFILES-089: a press beside the list closes it, and one on its line does nothing.
#[test]
fn press_when_beside_the_list_should_close_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let (opened, window) = open(&mut context, &[("a", true)]);
    let line = window.debug_bounds("values-1").expect("the line is drawn").center();

    // Act
    window.simulate_click(line, Modifiers::none());
    let on_the_line = told(&opened, window);
    window.simulate_click(point(px(5.0), px(5.0)), Modifiers::none());

    // Assert
    assert_eq!((on_the_line, told(&opened, window)), (Vec::new(), vec![ValueFilterEvent::Dismissed]));
}
