//! Integration tests for a [`ColumnList`] whose rows are cards, in a dialog as large as a window of its own ([`wide_dialog_frame`]; NEWPROJ-003, NEWPROJ-012
//! and NEWPROJ-017).

use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, Modifiers, MouseMoveEvent, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, div, px,
};
use rustide_theme::{LogicalPixels, Theme, ThemeColor};
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListContent, ColumnWidth, DialogGiveUp, ListCell, ListColumn, ListRows, ListSelection, SelectionChange, to_color,
    wide_dialog_frame,
};

/// Rows that are only a text each.
#[derive(Debug, Clone)]
struct Cards(Arc<[&'static str]>);

impl ListRows for Cards {
    type Key = usize;

    fn row_count(&self) -> usize {
        self.0.len()
    }

    fn key_at(&self, position: usize) -> Option<usize> {
        (position < self.0.len()).then_some(position)
    }

    fn position(&self, key: usize) -> Option<usize> {
        self.key_at(key)
    }
}

/// A dialog with a list of cards, of which the first one is selected.
struct CardWindow {
    /// The list.
    list: Entity<ColumnList<Cards>>,
    /// The focus of the list.
    focus: FocusHandle,
    /// How often the dialog was given up.
    give_up_count: Rc<Cell<usize>>,
}

impl CardWindow {
    /// Creates the content of the window.
    fn new(context: &mut Context<'_, Self>) -> Self {
        let rows = Cards(Arc::new(["River", "Brook"]));
        let selection = context.new(|_| {
            let mut selected = ListSelection::default();
            drop(selected.select(&rows, 0, SelectionChange::Only));
            selected
        });
        let focus = context.focus_handle();
        let list_focus = focus.clone();
        let shown_texts = ColumnListContent {
            columns: vec![ListColumn { id: "name", heading: "Name", width: ColumnWidth::Rest, has_tooltip: false }],
            cells: |shown: &Cards, position| shown.0.get(position).map(|text| ListCell::text(text)).into_iter().collect(),
            full_text: |_, _, _| None,
        };
        let list = context.new(|_| {
            ColumnList::new("cards", shown_texts, rows, move |app| selection.read(app), list_focus).with_cards(|shown, position, _, _| {
                let text = shown.0.get(position).copied().unwrap_or_default();
                div().debug_selector(move || format!("card-{text}")).size_full().child(text).into_any_element()
            })
        });
        Self { list, focus, give_up_count: Rc::default() }
    }
}

impl Render for CardWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let count = Rc::clone(&self.give_up_count);
        let give_up: DialogGiveUp = Rc::new(move |_| count.set(count.get() + 1));
        wide_dialog_frame(&give_up, div().track_focus(&self.focus).child(self.list.clone()), window, context)
    }
}

/// Opens the window.
fn opened(context: &mut TestAppContext) -> (Entity<CardWindow>, &mut VisualTestContext) {
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    context.add_window_view(|_, view_context| CardWindow::new(view_context))
}

/// Returns how many filled places have the color `color`.
fn fill_count(window: &mut VisualTestContext, color: ThemeColor) -> usize {
    window.run_until_parked();
    let quads = window.update(|drawn, _| drawn.painted_quads());
    quads.iter().filter(|quad| quad.background.as_solid() == Some(to_color(color))).count()
}

/// Covers NEWPROJ-012: the owner draws the whole row, there are no headings, and the rows get as tall as the owner says.
#[test]
fn with_cards_when_drawn_should_give_each_card_its_whole_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);
    let before = window.debug_bounds("cards-row-0").expect("the row is drawn");

    // Act
    window.update(|_, app| {
        let list = view.read(app).list.clone();
        list.update(app, |shown, list_context| shown.set_row_height(LogicalPixels::new(70.0), list_context));
    });
    window.run_until_parked();

    // Assert
    let row = window.debug_bounds("cards-row-1").expect("the row is drawn");
    assert_eq!(window.debug_bounds("card-Brook"), Some(row));
    assert!(row.size.height > before.size.height);
    assert_eq!(window.debug_bounds("cards-heading-name"), None);
}

/// Covers NEWPROJ-017: the selected card looks different with the focus, and the card under the pointer looks as one that is selected then.
#[test]
fn with_cards_when_the_focus_or_the_pointer_moves_should_show_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);
    let colors = Theme::dark().colors;
    let (focused, unfocused) = (colors.highlight_fill, colors.card_unfocused_selection_fill);

    // Act
    let without_focus = [focused, unfocused].map(|color| fill_count(window, color));
    window.update(|shown, app| {
        let focus = view.read(app).focus.clone();
        shown.focus(&focus, app);
    });
    let with_focus = [focused, unfocused].map(|color| fill_count(window, color));
    let other = window.debug_bounds("card-Brook").expect("the card is drawn").center();
    window.simulate_event(MouseMoveEvent { position: other, pressed_button: None, modifiers: Modifiers::default() });
    let with_pointer = fill_count(window, focused);

    // Assert
    assert_eq!((without_focus, with_focus, with_pointer), ([0, 1], [1, 0], 2));
}

/// Covers NEWPROJ-003: the frame has a button that maximizes the dialog beside the cross, which gives it up, and its content begins below them.
#[test]
fn wide_dialog_frame_when_its_cross_is_clicked_should_give_up() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);
    let [maximize, close, card] = ["dialog-maximize", "dialog-close", "card-River"].map(|name| window.debug_bounds(name).expect("it is drawn"));

    // Act
    window.simulate_click(close.center(), Modifiers::default());

    // Assert
    let give_up_count = window.read(|app| view.read(app).give_up_count.get());
    assert_eq!(give_up_count, 1);
    assert!(maximize.right() <= close.left() && maximize.bottom() <= card.top() && card.left() >= px(0.0));
}
