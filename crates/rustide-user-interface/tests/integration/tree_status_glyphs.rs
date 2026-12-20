//! Integration tests for the status glyphs of [`TreeView`] rows and their tooltips (GITLINK-020, GITLINK-022, GITLINK-023).

use std::time::Duration;

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Modifiers, ParentElement as _, Pixels, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, TreeRow, TreeStatus, TreeView};

/// The name of the tree that the tests draw.
const NAME: &str = "some-tree";

/// A view around one tree.
struct GlyphHost {
    /// The tree.
    tree: Entity<TreeView>,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for GlyphHost {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for GlyphHost {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus_handle).child(self.tree.clone())
    }
}

/// A window with one tree called [`NAME`].
struct GlyphWindow {
    /// The window.
    window: VisualTestContext,
}

impl GlyphWindow {
    /// Opens a window whose tree shows `rows`.
    fn new(rows: &[TreeRow]) -> Self {
        let mut context = TestAppContext::single();
        context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
        let focus_handle = context.update(|app| app.focus_handle());
        let tree = context.update(|app| {
            let view = app.new(|_| TreeView::new().with_name(NAME));
            view.update(app, |view, tree_context| view.set_rows(rows.to_vec(), None, tree_context));
            view
        });
        let host = GlyphHost { tree, focus_handle };
        let window_handle = context.add_window(|_, _| host);
        let window = VisualTestContext::from_window(window_handle.into(), &context);
        window.simulate_resize(size(px(500.0), px(300.0)));
        window.run_until_parked();
        Self { window }
    }

    /// Returns where the part `part` of the row `index` is drawn, or `None` when it is not.
    fn bounds(&mut self, index: usize, part: &str) -> Option<Bounds<Pixels>> {
        let selector: &'static str = Box::leak(format!("{NAME}-row-{index}-{part}").into_boxed_str());
        self.window.debug_bounds(selector)
    }

    /// Returns where the row `index` is drawn, or `None` when it is not.
    fn row_bounds(&mut self, index: usize) -> Option<Bounds<Pixels>> {
        let selector: &'static str = Box::leak(format!("{NAME}-row-{index}").into_boxed_str());
        self.window.debug_bounds(selector)
    }

    /// Moves the pointer away from every row, so that no tooltip stays.
    fn leave(&mut self) {
        self.window.simulate_mouse_move(point(px(490.0), px(290.0)), None, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Rests the pointer on the part `part` of the row `index` for longer than a tooltip takes to show, and returns whether one shows then.
    fn tooltip_shown_on(&mut self, index: usize, part: &str) -> bool {
        self.leave();
        let Some(bounds) = self.bounds(index, part) else { return false };
        self.window.simulate_mouse_move(bounds.center(), None, Modifiers::none());
        self.window.executor().advance_clock(Duration::from_secs(2));
        self.window.run_until_parked();
        self.window.debug_bounds("tooltip").is_some()
    }

    /// Returns the width of the tooltip that shows while the pointer rests on the part `part` of the row `index`.
    fn tooltip_width_on(&mut self, index: usize, part: &str) -> Option<Pixels> {
        self.leave();
        let bounds = self.bounds(index, part)?;
        self.window.simulate_mouse_move(bounds.center(), None, Modifiers::none());
        self.window.executor().advance_clock(Duration::from_secs(2));
        self.window.run_until_parked();
        self.window.debug_bounds("tooltip").map(|tooltip| tooltip.size.width)
    }
}

/// Returns a file row at depth `depth` with `status`, when it has one.
fn file_row(depth: usize, text: &str, status: Option<TreeStatus>) -> TreeRow {
    let row = TreeRow::new(depth, text.to_owned(), "file");
    match status {
        Some(status) => row.with_status(status),
        None => row,
    }
}

/// Covers GITLINK-020: every status draws its glyph in the status slot, which sits inside the row before the icon.
#[test]
fn render_when_rows_have_statuses_should_draw_their_glyphs_in_the_status_slot() {
    // Arrange
    let cases = [
        (Some(TreeStatus::Unchanged), "status-padlock"),
        (Some(TreeStatus::Modified), "status-check"),
        (Some(TreeStatus::New), "status-plus"),
        (Some(TreeStatus::Ignored), "status-disc"),
        (Some(TreeStatus::InConflict), "warning"),
    ];
    let rows: Vec<TreeRow> = cases.iter().enumerate().map(|(index, (status, _))| file_row(0, &format!("row {index}"), *status)).collect();

    // Act
    let mut window = GlyphWindow::new(&rows);

    // Assert
    for (index, (status, icon)) in cases.iter().enumerate() {
        let slot = window.bounds(index, "status").unwrap_or_else(|| panic!("row {index} has a status slot"));
        let glyph = window.window.debug_bounds(Box::leak(format!("icon-{icon}").into_boxed_str())).unwrap_or_else(|| panic!("row {index} draws {icon}"));
        assert!(slot.contains(&glyph.center()), "row {index}: {glyph:?} is in {slot:?}");
        let row = window.row_bounds(index).expect("the row is drawn");
        assert!(slot.left() >= row.left() && slot.right() <= row.right(), "row {index}: {slot:?} is in {row:?}");
        assert!(status.is_some());
    }
}

/// Covers GITLINK-022 and SETREE-008: a row without a glyph keeps the empty slot, so no text column moves.
#[test]
fn render_when_a_row_has_no_status_should_keep_the_status_slot_and_its_columns() {
    // Arrange
    let rows = vec![file_row(0, "changed", Some(TreeStatus::Modified)), file_row(0, "plain", None)];

    // Act
    let mut window = GlyphWindow::new(&rows);

    // Assert
    let (changed_slot, plain_slot) = (window.bounds(0, "status"), window.bounds(1, "status"));
    let (changed_text, plain_text) = (window.bounds(0, "text"), window.bounds(1, "text"));
    let (Some(changed_slot), Some(plain_slot), Some(changed_text), Some(plain_text)) = (changed_slot, plain_slot, changed_text, plain_text) else {
        panic!("both rows draw their slot and text");
    };
    assert_eq!(changed_slot.size.width, plain_slot.size.width, "the slot is kept for a row without a glyph");
    assert_eq!(plain_slot.left(), changed_slot.left(), "the slot is in the same place");
    assert_eq!(plain_text.left(), changed_text.left(), "the text does not move because of a glyph");
    assert!(window.window.debug_bounds("icon-status-check").is_some(), "the row with a status draws its glyph");
}

/// Covers GITLINK-023: the glyph's tooltip names its state in words, and only the glyph has one.
#[test]
fn tooltip_when_the_pointer_rests_on_a_status_glyph_should_say_the_state_in_words() {
    // Arrange
    let rows = vec![file_row(0, "modified", Some(TreeStatus::Modified)), file_row(0, "new", Some(TreeStatus::New)), file_row(0, "plain", None)];
    let mut window = GlyphWindow::new(&rows);

    // Act
    let modified = window.tooltip_width_on(0, "status");
    let new = window.tooltip_width_on(1, "status");
    let plain = window.tooltip_shown_on(2, "status");
    let on_text = window.tooltip_shown_on(0, "text");

    // Assert
    let (Some(modified), Some(new)) = (modified, new) else { panic!("a glyph has a tooltip") };
    assert!(modified > new, "the words of Modified are wider than those of New: {modified:?}, {new:?}");
    assert!(!plain, "a row without a status glyph has no status tooltip");
    assert!(!on_text, "the tooltip belongs to the glyph, not the whole row");
}

/// Covers GITLINK-022 and SETREE-008: statuses that appear keep the text columns of every row where they were.
#[test]
fn render_when_rows_get_statuses_should_not_move_the_text_or_icons() {
    // Arrange
    let without = vec![file_row(0, "one", None), file_row(1, "two", None)];
    let with = vec![file_row(0, "one", Some(TreeStatus::Unchanged)), file_row(1, "two", Some(TreeStatus::InConflict))];
    let mut plain = GlyphWindow::new(&without);
    let mut marked = GlyphWindow::new(&with);

    // Act
    let plain_texts = [0, 1].map(|index| plain.bounds(index, "text").map(|bounds| bounds.left()));
    let marked_texts = [0, 1].map(|index| marked.bounds(index, "text").map(|bounds| bounds.left()));

    // Assert
    assert_eq!(plain_texts, marked_texts, "the texts keep their columns");
    for index in [0, 1] {
        let row = marked.row_bounds(index).expect("the row is drawn");
        let slot = marked.bounds(index, "status").expect("the status slot is drawn");
        let glyph = marked.window.debug_bounds("icon-warning").or_else(|| marked.window.debug_bounds("icon-status-padlock"));
        assert!(glyph.is_some(), "row {index}: a glyph is drawn");
        assert!(slot.left() >= row.left() && slot.right() < row.right(), "row {index}: the slot is in the row");
    }
    assert!(plain.row_bounds(0).is_some(), "the trees draw their rows");
}
