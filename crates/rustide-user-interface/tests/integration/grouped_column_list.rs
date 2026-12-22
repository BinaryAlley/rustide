//! Integration tests for what a [`ColumnList`] with groups needs: rows of another height, indented and bold texts, and filled matches (FINDFILES-033), and
//! the expanders of the groups, the guide of the rows under them and the heading behind their strip (GODEF-017).

use std::sync::Arc;

use gpui::{AppContext as _, Bounds, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div, point, px};
use rustide_syntax::Classification;
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{ActiveTheme, ColumnList, ColumnListContent, ColumnWidth, ListCell, ListColumn, ListRows, ListSelection, RowExpansion, to_color};
use serde_json::json;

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

/// Returns the columns Code and File of rows in groups: the rows 0 and 3 stand for a group, the first one expanded and the other one collapsed, and the
/// other rows stand under a group and show a class as code.
fn grouped_content() -> ColumnListContent<Lines> {
    ColumnListContent {
        columns: vec![
            ListColumn { id: "code", heading: "Code", width: ColumnWidth::Rest, has_tooltip: false },
            ListColumn { id: "file", heading: "File", width: ColumnWidth::Fixed(LogicalPixels::new(100.0)), has_tooltip: false },
        ],
        cells: |rows: &Lines, position| {
            let text = rows.0.get(position).copied().unwrap_or_default();
            let first = match position {
                0 => ListCell::text(text).bold().with_expansion(RowExpansion::Expanded),
                3 => ListCell::text(text).bold().with_expansion(RowExpansion::Collapsed),
                _ => ListCell::classified_text([("class", Some(Classification::KEYWORD)), (" ", None), (text, Some(Classification::TYPE_CLASS))]).under_group(),
            };
            vec![first, ListCell::text(if matches!(position, 0 | 3) { "" } else { "Shelf.cs" })]
        },
        full_text: |_, _, _| None,
    }
}

/// Covers GODEF-017, THEMEDARK-336 and THEMEDARK-337: a group's row has its expander and then its text, the rows under it have the guide, and the first
/// heading and the texts under a group begin at the same place behind the strip. Nothing of it is in the state, which still has the text of each column.
#[test]
fn render_when_rows_stand_in_groups_should_draw_the_expanders_the_guide_and_the_heading_behind_the_strip() {
    // Arrange
    let mut context = TestAppContext::single();
    let theme = Theme::dark();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (list_window, window) = context.add_window_view(|_, view_context| {
        let selection = view_context.new(|_| ListSelection::default());
        let (selected, focus_handle) = (selection.clone(), view_context.focus_handle());
        let rows = Lines(Arc::new(["Alpha (2)", "Shelf", "Crate", "Beta (1)"]));
        let list = view_context.new(|_| ColumnList::new("lines", grouped_content(), rows, move |app| selected.read(app), focus_handle).with_groups());
        ListWindow { list, _selection: selection }
    });
    let metrics = &theme.metrics;
    let pixels = |length: LogicalPixels| px(length.get());

    // Act
    let mut bounds = |name: &'static str| window.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn"));
    let rows = ["lines-row-0", "lines-row-1", "lines-row-2", "lines-row-3"].map(&mut bounds);
    let list_left = rows[0].left();
    let texts = ["lines-row-0-code-text", "lines-row-1-code-text", "lines-row-2-code-text", "lines-row-3-code-text"].map(&mut bounds);
    let (heading_text, strip, strip_line) = (bounds("lines-heading-code-text"), bounds("lines-heading-strip"), bounds("lines-heading-strip-line"));
    let expanders = ["icon-chevron-expanded", "icon-chevron-collapsed"].map(&mut bounds);
    let (quads, scale) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let state = window.update(|_, app| list_window.read(app).list.read(app).rows_state(app));

    // Assert
    let guide_color = to_color(theme.colors.list_guide);
    let guides: Vec<_> = quads.iter().filter(|quad| quad.background.as_solid() == Some(guide_color)).map(|quad| quad.bounds).collect();
    let expected_guides: Vec<_> = [1, 2]
        .map(|row| {
            let left = list_left + pixels(metrics.list_guide_left);
            Bounds::from_corners(point(left, rows[row].top()), point(left + pixels(metrics.list_guide_width), rows[row].bottom())).scale(scale)
        })
        .into_iter()
        .collect();
    assert_eq!(guides, expected_guides, "only the rows under a group have the guide, as tall as the row");
    assert_eq!(expanders.map(|expander| expander.left() - list_left), [pixels(metrics.list_expander_left); 2]);
    assert!(rows[0].contains(&expanders[0].center()) && rows[3].contains(&expanders[1].center()), "each expander is in the row of its group");
    assert_eq!([texts[0].left(), texts[3].left()], [expanders[0].right(), expanders[1].right()], "a group's text follows its expander");
    let behind_the_strip = list_left + pixels(metrics.list_group_indent) + pixels(metrics.list_cell_inset);
    assert_eq!([texts[1].left(), texts[2].left(), heading_text.left()], [behind_the_strip; 3]);
    assert_eq!((strip.left(), strip.size.width), (list_left, pixels(metrics.list_group_indent)));
    assert_eq!(strip_line.left(), strip.right(), "the line stands directly behind the strip");
    assert!(strip_line.right() < heading_text.left(), "and before the text of the first heading");
    assert_eq!(
        state,
        json!([
            { "code": "Alpha (2)", "file": "" },
            { "code": "class Shelf", "file": "Shelf.cs" },
            { "code": "class Crate", "file": "Shelf.cs" },
            { "code": "Beta (1)", "file": "" },
        ])
    );
}

/// Covers GODEF-017: a list without groups has no strip, and its first heading and its rows begin at the list's edge as before.
#[test]
fn render_when_the_list_has_no_groups_should_draw_no_strip_and_no_guide() {
    // Arrange
    let mut context = TestAppContext::single();
    let theme = Theme::dark();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (_list_window, window) = context.add_window_view(|_, view_context| {
        let columns = ColumnListContent {
            columns: vec![ListColumn { id: "code", heading: "Code", width: ColumnWidth::Rest, has_tooltip: false }],
            cells: |rows: &Lines, position| vec![ListCell::text(rows.0.get(position).copied().unwrap_or_default())],
            full_text: |_, _, _| None,
        };
        let selection = view_context.new(|_| ListSelection::default());
        let (selected, focus_handle) = (selection.clone(), view_context.focus_handle());
        let list = view_context.new(|_| ColumnList::new("lines", columns, Lines(Arc::new(["class Shelf"])), move |app| selected.read(app), focus_handle));
        ListWindow { list, _selection: selection }
    });

    // Act
    let strip = window.debug_bounds("lines-heading-strip");
    let starts = ["lines-row-0", "lines-heading-code-text", "lines-row-0-code-text"].map(|name| window.debug_bounds(name).map(|bounds| bounds.left()));
    let quads = window.update(|drawn, _| drawn.painted_quads());

    // Assert
    let inset = px(theme.metrics.list_cell_inset.get());
    assert_eq!(strip, None);
    assert_eq!(starts.map(|start| start.map(|left| left - starts[0].unwrap_or_default())), [Some(px(0.0)), Some(inset), Some(inset)]);
    assert!(quads.iter().all(|quad| quad.background.as_solid() != Some(to_color(theme.colors.list_guide))), "no row has a guide");
}
