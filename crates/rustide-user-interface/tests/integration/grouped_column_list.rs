//! Integration tests for what a [`ColumnList`] with groups needs: rows of another height, indented and bold texts, and filled matches (FINDFILES-033).

use std::sync::Arc;

use gpui::{AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div, px};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{ActiveTheme, ColumnList, ColumnListContent, ColumnWidth, ListCell, ListColumn, ListRows, ListSelection, to_color};

/// The rows of a group and of what is in it.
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

/// Covers FINDFILES-033 and its measurements: the rows have the height that the list is given, and each match has a fill of its own.
#[test]
fn render_when_rows_have_levels_and_matches_should_draw_them() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (list_window, window) = context.add_window_view(|_, view_context| {
        let columns = ColumnListContent {
            columns: vec![ListColumn { id: "text", heading: "Text", width: ColumnWidth::Rest, has_tooltip: false }],
            cells: |rows: &Lines, position| {
                let cell = ListCell::text(rows.0.get(position).copied().unwrap_or_default()).at_level(position);
                vec![if position == 0 { cell.bold() } else { cell.with_matches([0..5, 8..13]) }]
            },
            full_text: |_, _, _| None,
        };
        let selection = view_context.new(|_| ListSelection::default());
        let (selected, focus_handle) = (selection.clone(), view_context.focus_handle());
        let rows = Lines(Arc::new(["Cart.cs (2)", "Total = Total;"]));
        let list = view_context
            .new(|_| ColumnList::new("lines", columns, rows, move |app| selected.read(app), focus_handle).with_row_height(LogicalPixels::new(31.0)));
        ListWindow { list, _selection: selection }
    });

    // Act
    let rows = ["lines-row-0", "lines-row-1"].map(|name| window.debug_bounds(name).expect("the row is drawn"));

    // Assert
    assert_eq!(rows.map(|row| row.size.height), [px(31.0); 2]);
    assert_eq!(rows[1].top() - rows[0].top(), px(31.0));
    let fill = to_color(Theme::dark().colors.search_match_fill);
    let (quads, scale) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let filled = |row: usize| {
        let bounds = rows[row].scale(scale);
        quads.iter().filter(|quad| quad.background.as_solid() == Some(fill) && bounds.contains(&quad.bounds.center())).count()
    };
    assert_eq!([filled(0), filled(1)], [0, 2]);
    let on_screen = window.update(|_, app| list_window.read(app).list.read(app).rows_on_screen(app));
    assert_eq!(on_screen, 0..2);
}
