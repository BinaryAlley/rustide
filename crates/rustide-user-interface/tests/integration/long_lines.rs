//! Integration tests for very long lines in a [`ColumnList`] of plain text, of which only the part that can be seen is drawn (FINDFILES-036, AGENTS.md rule
//! 24).

use std::{ops::Range, sync::Arc};

use gpui::{
    AppContext as _, Bounds, Context, Entity, IntoElement, Modifiers, ParentElement as _, Render, ScaledPixels, ScrollDelta, ScrollEvent, Styled as _,
    TestAppContext, VisualTestContext, Window, div, point, px,
};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListContent, ColumnListLook, ColumnWidth, ListCell, ListColumn, ListRows, ListSelection, to_color,
};

/// Where the match is in each line: to the right of what is seen at first, and not so far that adding up the widths of the letters rounds visibly.
const MATCH: Range<usize> = 1_000..1_010;

/// Lines of text.
#[derive(Debug, Clone)]
struct Lines(Arc<[String]>);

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

    fn widest_row(&self) -> Option<usize> {
        Some(0)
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

/// Opens a window with `lines` as plain text.
fn open(context: &mut TestAppContext, lines: Vec<String>) -> &mut VisualTestContext {
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (_, window) = context.add_window_view(|_, view_context| {
        let shown_text = || ColumnListContent {
            columns: vec![ListColumn { id: "text", heading: "", width: ColumnWidth::Rest, has_tooltip: false }],
            cells: |rows: &Lines, position| vec![ListCell::long_text(rows.0.get(position).map_or("", String::as_str)).with_matches([MATCH])],
            full_text: |_, _, _| None,
        };
        let selection = view_context.new(|_| ListSelection::default());
        let (selected, focus_handle) = (selection.clone(), view_context.focus_handle());
        let list = view_context.new(|list_context| {
            let mut list = ColumnList::new("lines", shown_text(), Lines(lines.into()), move |app| selected.read(app), focus_handle);
            list.set_content(shown_text(), ColumnListLook::Text, list_context);
            list
        });
        ListWindow { list, _selection: selection }
    });
    window.run_until_parked();
    window
}

/// Scrolls the list by `distance` to the side.
fn scroll(window: &mut VisualTestContext, distance: f32) {
    let delta = ScrollDelta::Pixels(point(px(-distance), px(0.0)));
    window.simulate_event(ScrollEvent { position: point(px(100.0), px(50.0)), delta, modifiers: Modifiers::none(), ..ScrollEvent::default() });
    window.run_until_parked();
}

/// Returns where the fills of matches are painted, from top to bottom.
fn matches(window: &mut VisualTestContext) -> Vec<Bounds<ScaledPixels>> {
    let fill = to_color(Theme::dark().colors.search_match_fill);
    let quads = window.update(|drawn, _| drawn.painted_quads());
    let mut filled: Vec<_> = quads.iter().filter(|quad| quad.background.as_solid() == Some(fill)).map(|quad| quad.bounds).collect();
    filled.sort_by(|one, other| one.top().as_f32().total_cmp(&other.top().as_f32()));
    filled
}

/// Covers FINDFILES-036 and AGENTS.md rule 24: of a long line only what can be seen is drawn. Its box is as wide as the whole text, and a match is in the same
/// place as in a line that is drawn whole because it has other letters than those that are all as wide.
#[test]
fn render_when_a_line_is_very_long_should_have_its_letters_where_they_are_in_the_whole() {
    // Arrange
    let mut context = TestAppContext::single();
    let letters: String = ('a'..='z').cycle().take(9_999).collect();
    let window = open(&mut context, vec![format!("{letters}."), format!("{letters}\u{e9}")]);
    let boxes = ["lines-row-0-text", "lines-row-1-text"].map(|name| window.debug_bounds(name).expect("the line is drawn"));
    let letter = f32::from(boxes[1].size.width) / 10_000.0;
    let before = matches(window).len();

    // Act
    scroll(window, letter * 990.0);

    // Assert
    assert!((boxes[0].size.width - boxes[1].size.width).abs() < px(1.0), "{boxes:?}");
    let seen = matches(window);
    assert_eq!((before, seen.len()), (0, 2), "{seen:?}");
    let [part, whole] = [seen[0], seen[1]];
    let is_near = |one: ScaledPixels, other: ScaledPixels| (one.as_f32() - other.as_f32()).abs() <= 2.0;
    assert!(is_near(part.left(), whole.left()) && is_near(part.size.width, whole.size.width), "{seen:?}");
}
