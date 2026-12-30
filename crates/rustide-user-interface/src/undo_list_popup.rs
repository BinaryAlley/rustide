//! The [`UndoListPopup`] type: the list of steps under Undo or Redo (UNDOREDO-020 to UNDOREDO-029).

use std::ops::Range;

use gpui::{
    AnyElement, BorderStyle, Bounds, ClickEvent, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement, KeyDownEvent, MouseMoveEvent,
    ParentElement as _, Pixels, Point, Render, ScrollEvent, ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    TextOverflow, UnderlineStyle, UniformListScrollHandle, Window, anchored, canvas, deferred, div, point, px, quad, uniform_list,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;

use crate::{
    ActiveTheme, CLOSE_REDO_LIST, CLOSE_UNDO_LIST, CommandDispatcher, MenuPopupEvent, REDO_STEPS, UNDO_STEPS, UndoDirection,
    list_scroll_bar::ListScrollBar,
    popup_layer::{Popup, PopupFocus, popup_backdrop, popup_panel},
    scroll_source::Scrolled as _,
    to_color,
    undo_service::UndoService,
};

/// The most rows the list shows at once; with more steps it scrolls (UNDOREDO-025).
const MAXIMUM_VISIBLE_ROWS: usize = 10;

/// What a step's name ends with when it does not fit (UNDOREDO-025).
const ELLIPSIS: SharedString = SharedString::new_static("...");

/// The list of the steps that can be undone, or redone, with the selected ones as one block from the top, and the count line under the rows. It holds the
/// keyboard focus while it is open. Which rows are selected is the [`UndoService`]'s state, so automation sees the same; the names of the steps are read for
/// the rows in view only, so the list costs the same however long the history is (UNDOREDO-026).
#[derive(Debug)]
pub(crate) struct UndoListPopup {
    /// The steps and the selection.
    service: Entity<UndoService>,
    /// Which of the two lists it is.
    direction: UndoDirection,
    /// The window position of the list's top left corner.
    origin: Point<Pixels>,
    /// The list's own focus, and what held the focus before it opened.
    focus: PopupFocus,
    /// How far the rows are scrolled.
    scroll: UniformListScrollHandle,
    /// The scroll bar beside the rows.
    scroll_bar: ListScrollBar,
    /// Redraw the list when its selection changes, and close it when the window is no longer the active one.
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<MenuPopupEvent> for UndoListPopup {}

impl Popup for UndoListPopup {
    fn focus(&self) -> &PopupFocus {
        &self.focus
    }
}

impl UndoListPopup {
    /// Creates the list of `service` for `direction`, its top left corner at `origin`, and gives it the focus.
    pub(crate) fn new(
        service: Entity<UndoService>,
        direction: UndoDirection,
        origin: Point<Pixels>,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let focus = PopupFocus::take(window, context);
        let subscriptions = [
            context.observe(&service, |_, _, context| context.notify()),
            context.observe_window_activation(window, |_, window, context| {
                if !window.is_window_active() {
                    context.emit(MenuPopupEvent::Dismissed);
                }
            }),
        ];
        Self { service, direction, origin, focus, scroll: UniformListScrollHandle::new(), scroll_bar: ListScrollBar::default(), _subscriptions: subscriptions }
    }

    /// Returns how many rows are selected.
    fn selected_count(&self, context: &Context<'_, Self>) -> usize {
        self.service.read(context).selected_count(self.direction)
    }

    /// Selects the first `count` rows, at least one and at most all of them.
    fn select(&self, count: usize, context: &mut Context<'_, Self>) {
        self.service.update(context, |service, service_context| service.select(count, service_context));
    }

    /// Selects every row from the top down to the one at `position` in the window; nothing changes when there is none.
    fn select_down_to(&self, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        let row_height = ActiveTheme::of(context).metrics.menu_row_height.get();
        let handle = self.scroll.0.borrow().base_handle.clone();
        let offset = handle.offset().y.clamp(-handle.max_offset().y, px(0.0));
        let from_first_row = f32::from(position.y - handle.bounds().top() - offset);
        if from_first_row >= 0.0 {
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "the distance is not negative, and only its whole rows count")]
            let row = (from_first_row / row_height) as usize;
            self.select(row.saturating_add(1), context);
        }
    }

    /// Closes the list and takes the selected steps at once (UNDOREDO-023). The list closes first, so the focus is back where the steps are taken.
    fn choose(&self, context: &mut Context<'_, Self>) {
        let count = self.selected_count(context);
        let (close, take) = match self.direction {
            UndoDirection::Undo => (CLOSE_UNDO_LIST, UNDO_STEPS),
            UndoDirection::Redo => (CLOSE_REDO_LIST, REDO_STEPS),
        };
        let closed = CommandDispatcher::run(close, &CommandArguments::default(), context);
        let taken = CommandDispatcher::run(take, &CommandArguments::default().with("count", count.to_string()), context);
        tracing::debug!(%take, count, ?closed, ?taken, "steps chosen in a list");
    }

    /// Handles a key while the list has the focus (UNDOREDO-027, UNDOREDO-028): the caret keys change how many rows are selected and bring the last one into
    /// view, Enter chooses them, and Esc closes the list.
    fn key_down(&self, event: &KeyDownEvent, context: &mut Context<'_, Self>) {
        let selected = self.selected_count(context);
        let count = match event.keystroke.key.as_str() {
            "up" => selected.saturating_sub(1),
            "down" => selected.saturating_add(1),
            "pageup" => selected.saturating_sub(MAXIMUM_VISIBLE_ROWS),
            "pagedown" => selected.saturating_add(MAXIMUM_VISIBLE_ROWS),
            "home" => 1,
            "end" => usize::MAX,
            "enter" => {
                context.stop_propagation();
                self.choose(context);
                return;
            }
            "escape" => {
                context.stop_propagation();
                context.emit(MenuPopupEvent::Dismissed);
                return;
            }
            _ => return,
        };
        context.stop_propagation();
        self.select(count, context);
        self.scroll.scroll_to_item(self.selected_count(context).saturating_sub(1), ScrollStrategy::Nearest);
    }

    /// Returns the rows in view over the block of the selected ones, `width` by `height`, and what the pointer does to them.
    fn render_rows(&self, count: usize, width: f32, height: f32, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let (direction, names) = (self.direction, ListNames::of(self.direction));
        let selected_count = self.selected_count(context);
        let row_theme = theme.clone();
        let list = uniform_list(names.rows, count, move |range: Range<usize>, _, app| {
            let steps = UndoService::step_names(direction, range.clone(), app);
            range.zip(steps).map(|(index, name)| render_row(names.list, index, name, index < selected_count, &row_theme)).collect::<Vec<AnyElement>>()
        })
        .track_scroll(&self.scroll)
        .size_full();
        div()
            .id(names.list)
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .overflow_hidden()
            .child(self.render_block(selected_count, theme))
            .child(list)
            .on_mouse_move(context.listener(|this, event: &MouseMoveEvent, _, context| {
                if !this.scroll_bar.is_held() {
                    this.select_down_to(event.position, context);
                }
            }))
            .on_scroll(context.listener(|_, event: &ScrollEvent, window, context| {
                let position = event.position;
                // The rows have moved once every handler of the wheel has run.
                context.defer_in(window, move |this, _, context| this.select_down_to(position, context));
            }))
            .on_click(context.listener(|this, event: &ClickEvent, _, context| {
                this.select_down_to(event.position(), context);
                this.choose(context);
            }))
            .into_any_element()
    }

    /// Returns the one filled and bordered block behind the first `selected_count` rows (UNDOREDO-029). It is placed when it is painted, after the rows have
    /// been scrolled, and its part out of view is not drawn.
    fn render_block(&self, selected_count: usize, theme: &Theme) -> AnyElement {
        let handle = self.scroll.0.borrow().base_handle.clone();
        let (fill, border) = (to_color(theme.colors.highlight_fill), to_color(theme.colors.highlight_border));
        let row_height = px(theme.metrics.menu_row_height.get());
        canvas(
            |_, _, _| {},
            move |area, (), window, _| {
                let first_top = area.top() + handle.offset().y;
                // A long block ends just out of view, so that it is never larger than what can be drawn exactly.
                let top = first_top.max(area.top() - row_height);
                let bottom = (first_top + row_height * selected_count).min(area.bottom() + row_height);
                if bottom > top {
                    let block = Bounds::from_corners(point(area.left(), top), point(area.right(), bottom));
                    window.paint_quad(quad(block, px(0.0), fill, px(1.0), border, BorderStyle::default()));
                }
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }

    /// Returns the list's panel: the rows with their scroll bar, and the count line under them (UNDOREDO-024, UNDOREDO-025).
    fn render_panel(&self, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let (colors, metrics, names) = (&theme.colors, &theme.metrics, ListNames::of(self.direction));
        let count = UndoService::step_count(self.direction, context);
        let height = metrics.menu_row_height.get() * f32::from(u16::try_from(count.min(MAXIMUM_VISIBLE_ROWS)).unwrap_or(u16::MAX));
        let scroll = self.scroll.0.borrow().base_handle.with_rows_of(px(metrics.menu_row_height.get()));
        let scroll_bar =
            (count > MAXIMUM_VISIBLE_ROWS).then(|| self.scroll_bar.render(&scroll, names.scroll_bar, |list: &mut Self| &mut list.scroll_bar, theme, context));
        let rows_width = metrics.undo_list_width.get() - 2.0 - if scroll_bar.is_some() { ListScrollBar::WIDTH } else { 0.0 };
        let rows = self.render_rows(count, rows_width, height, theme, context);
        let count_line = div()
            .debug_selector(move || names.count_line.to_owned())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(metrics.undo_list_count_line_height.get() + 1.0))
            .relative()
            .pt(px(1.0))
            .child(render_line(theme))
            .text_color(to_color(colors.text_secondary))
            .children(self.service.read(context).count_line(self.direction));
        popup_panel(theme)
            .debug_selector(move || names.list.to_owned())
            .flex()
            .flex_col()
            .w(px(metrics.undo_list_width.get()))
            .child(div().relative().flex_none().child(rows).children(scroll_bar))
            .child(count_line)
            .into_any_element()
    }
}

impl Render for UndoListPopup {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let list = context.entity().downgrade();
        let backdrop = popup_backdrop(window, move |_, _, app| {
            if list.update(app, |_, list_context| list_context.emit(MenuPopupEvent::Dismissed)).is_err() {
                tracing::debug!("the list of steps closed before its backdrop was pressed");
            }
        });
        let panel = self.render_panel(&theme, context);
        div()
            .id("undo-list-popup")
            .track_focus(self.focus.handle())
            .on_key_down(context.listener(|this, event: &KeyDownEvent, _, key_context| this.key_down(event, key_context)))
            .child(backdrop)
            .child(deferred(anchored().position(self.origin).snap_to_window().child(panel)).with_priority(2))
    }
}

/// The names of one of the two lists' elements, which tests find them by.
#[derive(Debug, Clone, Copy)]
struct ListNames {
    /// The list.
    list: &'static str,
    /// The scrolled rows.
    rows: &'static str,
    /// The count line.
    count_line: &'static str,
    /// The scroll bar.
    scroll_bar: &'static str,
}

impl ListNames {
    /// Returns the names for the list of `direction`.
    const fn of(direction: UndoDirection) -> Self {
        match direction {
            UndoDirection::Undo => Self { list: "undo-list", rows: "undo-list-rows", count_line: "undo-list-count-line", scroll_bar: "undo-list-scroll-bar" },
            UndoDirection::Redo => Self { list: "redo-list", rows: "redo-list-rows", count_line: "redo-list-count-line", scroll_bar: "redo-list-scroll-bar" },
        }
    }
}

/// Returns the row at `index` of the list called `list`: the step's `name` on one line (UNDOREDO-021).
fn render_row(list: &'static str, index: usize, name: SharedString, is_selected: bool, theme: &Theme) -> AnyElement {
    let text_color = if is_selected { theme.colors.text_primary } else { theme.colors.text_secondary };
    div()
        .debug_selector(move || format!("{list}-row-{index}"))
        .flex()
        .items_center()
        .w_full()
        .h(px(theme.metrics.menu_row_height.get()))
        .px(px(theme.metrics.undo_list_text_left.get()))
        .text_color(to_color(text_color))
        .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_overflow(TextOverflow::Truncate(ELLIPSIS)).child(name))
        .into_any_element()
}

/// Returns the line above the count line. It has the color of the selected rows' fill, and is painted as a line so that those rows stay the one filled box of
/// the list (UNDOREDO-029, THEMEDARK-143).
fn render_line(theme: &Theme) -> AnyElement {
    let style = UnderlineStyle { thickness: px(1.0), color: Some(to_color(theme.colors.separator)), wavy: false };
    canvas(|_, _, _| {}, move |area, (), window, _| window.paint_underline(area.origin, area.size.width, &style))
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(1.0))
        .into_any_element()
}
