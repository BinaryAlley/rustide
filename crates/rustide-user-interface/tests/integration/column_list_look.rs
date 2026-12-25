//! Integration tests for a [`ColumnList`] that shows plain text in place of its columns (FINDFILES-036).

use std::sync::Arc;

use gpui::{AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div, px};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, ColumnList, ColumnListContent, ColumnListLook, ColumnWidth, ListCell, ListColumn, ListRows, ListSelection};
use serde_json::json;

/// Rows that are only a text each.
#[derive(Debug, Clone)]
struct Lines(Arc<[&'static str]>);

impl ListRows for Lines {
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

/// A window with a list.
struct ListWindow {
    /// The list.
    list: Entity<ColumnList<Lines>>,
    /// What is selected.
    _selection: Entity<ListSelection<Lines>>,
    /// How many pixels wide the list is.
    width: f32,
}

impl Render for ListWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().w(px(self.width)).h(px(200.0)).child(self.list.clone())
    }
}

/// Returns one column called `id` with the text of each row.
fn content(id: &'static str) -> ColumnListContent<Lines> {
    ColumnListContent {
        columns: vec![ListColumn { id, heading: "Heading", width: ColumnWidth::Rest, has_tooltip: false }],
        cells: |rows: &Lines, position| vec![ListCell::text(rows.0.get(position).copied().unwrap_or_default())],
        full_text: |_, _, _| None,
    }
}

/// Covers FINDFILES-036: plain text has no headings, neither on the screen nor in the state, its rows take the room, and the table comes back.
#[test]
fn set_content_when_it_is_plain_text_should_show_the_rows_without_headings() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (list_window, window) = context.add_window_view(|_, view_context| {
        let selection = view_context.new(|_| ListSelection::default());
        let (selected, focus_handle) = (selection.clone(), view_context.focus_handle());
        let rows = Lines(Arc::new(["Cart.cs(3):Total", "Price.cs(1):Total"]));
        let list = view_context.new(|_| ColumnList::new("lines", content("code"), rows, move |app| selected.read(app), focus_handle));
        ListWindow { list, _selection: selection, width: 400.0 }
    });
    let mut look = |changed: Option<(&'static str, ColumnListLook)>| {
        window.update(|_, app| {
            let list = list_window.read(app).list.clone();
            if let Some((id, look)) = changed {
                list.update(app, |shown, list_context| shown.set_content(content(id), look, list_context));
            }
        });
        window.run_until_parked();
        let state = window.update(|_, app| {
            let list = list_window.read(app).list.read(app);
            (list.columns_state(), list.rows_state(app))
        });
        (state, window.debug_bounds("lines-heading-code").is_some(), window.debug_bounds("lines-row-0").map(|bounds| bounds.top()))
    };
    let as_table = look(None);

    // Act
    let as_text = look(Some(("text", ColumnListLook::Text)));
    let as_table_again = look(Some(("code", ColumnListLook::Table)));
    let as_rows = look(Some(("code", ColumnListLook::Rows)));

    // Assert
    assert_eq!((as_text.0.0, as_text.0.1), (json!([]), json!([{ "text": "Cart.cs(3):Total" }, { "text": "Price.cs(1):Total" }])));
    assert_eq!((as_table.1, as_text.1), (true, false));
    assert!(as_text.2 < as_table.2, "{:?}, {:?}", as_text.2, as_table.2);
    assert_eq!(as_table_again, as_table);
    assert_eq!((as_rows.0, as_rows.1, as_rows.2), (as_table.0, false, as_text.2), "the rows of a table without its headings");
}

/// Covers LISTCOL-014: the sentence in place of rows stands in the middle on one line where it has room, and breaks into lines in a narrower list, so that
/// neither its beginning nor its end is cut off.
#[test]
fn message_when_the_list_is_narrower_should_break_into_lines() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (list_window, window) = context.add_window_view(|_, view_context| {
        let selection = view_context.new(|_| ListSelection::default());
        let (selected, focus_handle) = (selection.clone(), view_context.focus_handle());
        let list = view_context.new(|_| ColumnList::new("lines", content("code"), Lines(Arc::default()), move |app| selected.read(app), focus_handle));
        let message = "Nothing was found here: write some lines, or look for something else in another place.";
        list.update(view_context, |empty, list_context| empty.set_rows(Lines(Arc::default()), Some(message.into()), list_context));
        ListWindow { list, _selection: selection, width: 900.0 }
    });
    let mut drawn = |width: f32| {
        window.update(|_, app| {
            list_window.update(app, |shown, view_context| {
                shown.width = width;
                view_context.notify();
            });
        });
        window.run_until_parked();
        ["lines-message", "lines-rows"].map(|selector| window.debug_bounds(selector).unwrap_or_default())
    };

    // Act
    let [on_one_line, wide_list] = drawn(900.0);
    let [in_lines, narrow_list] = drawn(150.0);

    // Assert
    assert!((on_one_line.center().x - wide_list.center().x).abs() < px(2.0), "{on_one_line:?} {wide_list:?}");
    assert!(in_lines.left() >= narrow_list.left() && in_lines.right() <= narrow_list.right(), "{in_lines:?} {narrow_list:?}");
    assert!(in_lines.size.height >= on_one_line.size.height * 2.0, "{in_lines:?} {on_one_line:?}");
}
