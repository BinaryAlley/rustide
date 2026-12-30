//! The [`RowScrollBar`] type.

use std::{
    cell::{Cell, RefCell},
    fmt,
    rc::Rc,
};

use gpui::{App, Axis, Context, ElementId, IntoElement, RenderOnce, SharedString, Window};

use crate::{ActiveTheme, ListScrollBar, ScrollBarSizes, ScrollDirection, ScrollExtent, ScrollMovement, ScrollSource, to_count, to_float};

/// What scrolls a list by rows, down when the number is positive.
type ScrollRows = Rc<dyn Fn(isize, &mut App)>;

/// The vertical scroll bar of a list that counts which of its rows are in view, such as a list of completions, instead of letting gpui scroll it.
///
/// It keeps what is held of it by itself, so that the list needs no view of its own. It fills the right edge of the element around it.
#[derive(Clone, IntoElement)]
pub struct RowScrollBar {
    /// What tests call it.
    name: SharedString,
    /// The rows.
    rows: RowsInView,
    /// How large its parts are.
    sizes: ScrollBarSizes,
}

impl RowScrollBar {
    /// Creates the scroll bar called `name` of a list with `row_count` rows, of which `visible_rows` are in view from the row `first_row` on. `scroll` scrolls
    /// it by rows, after the update that is under way.
    pub fn new(
        name: impl Into<SharedString>,
        (first_row, visible_rows, row_count): (usize, usize, usize),
        sizes: ScrollBarSizes,
        scroll: impl Fn(isize, &mut App) + 'static,
    ) -> Self {
        let rows = RowsInView { first_row: Rc::new(Cell::new(first_row)), visible_rows, row_count, scroll: Rc::new(scroll) };
        Self { name: name.into(), rows, sizes }
    }
}

impl fmt::Debug for RowScrollBar {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("RowScrollBar").field("name", &self.name).field("rows", &self.rows).field("sizes", &self.sizes).finish()
    }
}

impl RenderOnce for RowScrollBar {
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        let Self { name, rows, sizes } = self;
        let first_rows = rows.clone();
        let kept = window.use_keyed_state(ElementId::Name(name.clone()), app, |_, _| KeptRowBar {
            bar: ListScrollBar::default(),
            rows: LatestRows(Rc::new(RefCell::new(first_rows))),
        });
        kept.update(app, |state, context| {
            state.rows.0.replace(rows);
            state.bar.set_sizes(sizes);
            let theme = ActiveTheme::of(context);
            state.bar.render(&state.rows, name, |held: &mut KeptRowBar| &mut held.bar, &theme, context)
        })
    }
}

/// Which rows of a list are in view.
#[derive(Clone)]
struct RowsInView {
    /// The first row in view. It is moved along with each movement, so that a second one before the list was drawn again counts from there.
    first_row: Rc<Cell<usize>>,
    /// How many rows are in view.
    visible_rows: usize,
    /// How many rows there are.
    row_count: usize,
    /// Scrolls the list.
    scroll: ScrollRows,
}

impl RowsInView {
    /// Returns the furthest row that can be the first one in view.
    const fn last_first_row(&self) -> usize {
        self.row_count.saturating_sub(self.visible_rows)
    }

    /// Returns how far the list is scrolled, or `None` when all rows are in view.
    fn extent(&self) -> Option<ScrollExtent> {
        let last = self.last_first_row();
        (last > 0).then(|| ScrollExtent {
            position: to_float(self.first_row.get()) / to_float(last),
            visible_share: to_float(self.visible_rows) / to_float(self.row_count),
        })
    }

    /// Scrolls as `movement` says, and returns whether the list moved.
    fn move_by(&self, movement: ScrollMovement, app: &mut App) -> bool {
        let (first, last) = (self.first_row.get(), self.last_first_row());
        let towards = |direction: ScrollDirection, count| first.saturating_add_signed(direction.of_count(count));
        let reached = match movement {
            ScrollMovement::Step(direction) => towards(direction, 1),
            ScrollMovement::Page(direction) => towards(direction, self.visible_rows.max(1)),
            ScrollMovement::To(position) => to_count((position * to_float(last)).round()),
        }
        .min(last);
        let rows = isize::try_from(reached).unwrap_or(isize::MAX).saturating_sub(isize::try_from(first).unwrap_or(isize::MAX));
        if rows == 0 {
            return false;
        }
        self.first_row.set(reached);
        (self.scroll)(rows, app);
        true
    }
}

impl fmt::Debug for RowsInView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = formatter.debug_struct("RowsInView");
        shown.field("first_row", &self.first_row).field("visible_rows", &self.visible_rows).field("row_count", &self.row_count).finish_non_exhaustive()
    }
}

/// The rows as they were drawn last. A press that is held asks for them again and again, while the list is drawn anew each time.
#[derive(Clone)]
struct LatestRows(Rc<RefCell<RowsInView>>);

impl ScrollSource<KeptRowBar> for LatestRows {
    fn extent(&self, _: Axis, _: &App) -> Option<ScrollExtent> {
        self.0.borrow().extent()
    }

    fn scroll(&self, _: Axis, movement: ScrollMovement, _: &mut KeptRowBar, context: &mut Context<'_, KeptRowBar>) -> bool {
        let rows = self.0.borrow().clone();
        rows.move_by(movement, context)
    }
}

/// What a [`RowScrollBar`] keeps from one frame to the next.
struct KeptRowBar {
    /// The scroll bar with what is held of it.
    bar: ListScrollBar,
    /// The rows that it scrolls.
    rows: LatestRows,
}

#[cfg(test)]
#[path = "../tests/unit/row_scroll_bar.rs"]
mod tests;
