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
}

impl Render for ListWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().w(px(400.0)).h(px(200.0)).child(self.list.clone())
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
        ListWindow { list, _selection: selection }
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

    // Assert
    assert_eq!((as_text.0.0, as_text.0.1), (json!([]), json!([{ "text": "Cart.cs(3):Total" }, { "text": "Price.cs(1):Total" }])));
    assert_eq!((as_table.1, as_text.1), (true, false));
    assert!(as_text.2 < as_table.2, "{:?}, {:?}", as_text.2, as_table.2);
    assert_eq!(as_table_again, as_table);
}
