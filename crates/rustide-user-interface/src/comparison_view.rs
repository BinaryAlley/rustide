//! The [`ComparisonView`] type: the two versions of a file beside each other in the question dialog (FILECMD-043).

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, Div, FocusHandle, InteractiveElement as _, IntoElement, ListHorizontalSizingBehavior, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, ScrollStrategy, SharedString, Styled as _, TextRun, UniformList,
    UniformListScrollHandle, Window, canvas, div, point, prelude::FluentBuilder as _, px, uniform_list,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;

use crate::{
    ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, QuestionService, VersionComparison, character_width,
    clipboard_history::copy_to_clipboard,
    comparison_commands::{NEXT_DIFFERENCE, PREVIOUS_DIFFERENCE},
    comparison_line::ComparisonLine,
    comparison_row::{ComparisonRowStyle, render_comparison_row, sign_width},
    comparison_selection::{ComparisonPlace, ComparisonSelection},
    editor_font,
    list_scroll_bar::ListScrollBar,
    open_comparison::{ComparedLines, ComparisonSide, OpenComparison},
    pointer_capture,
    question_dialog::QuestionDialog,
    scroll_source::Scrolled as _,
    to_color, to_count, to_float,
};

/// What is said while the versions are being compared.
const COMPARING: &str = "Comparing the two versions\u{2026}";

/// What stands in place of a version that could be shown, when the other one cannot.
const NOT_COMPARED: &str = "There is nothing to compare this version with, because the other one cannot be shown.";

/// The two versions beside each other, with the buttons that go through their differences. What is shown is in the [`QuestionService`]; this only keeps where
/// the user has scrolled to and what is marked.
#[derive(Debug)]
pub(crate) struct ComparisonView {
    /// The focus of the buttons for the previous and the next difference.
    button_focus: [FocusHandle; 2],
    /// The focus of the two sides.
    focus_handle: FocusHandle,
    /// Where both sides are scrolled to.
    scroll: UniformListScrollHandle,
    /// Their scroll bar, which is at the right edge of the right side.
    scroll_bar: ListScrollBar,
    /// The scroll bar for long lines, which is at the bottom of each side.
    side_scroll_bar: ListScrollBar,
    /// Which difference was brought into sight last.
    shown: Option<usize>,
    /// What is marked.
    selection: Option<ComparisonSelection>,
    /// Whether the mouse is marking text now.
    is_marking: bool,
    /// Where the left and the right side were drawn last.
    places: [Rc<Cell<Bounds<Pixels>>>; 2],
}

impl ComparisonView {
    /// Creates the view of the versions that the open question is about.
    pub(crate) fn new(context: &mut Context<'_, QuestionDialog>) -> Self {
        Self {
            button_focus: [context.focus_handle(), context.focus_handle()],
            focus_handle: context.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
            side_scroll_bar: ListScrollBar::horizontal(),
            shown: None,
            selection: None,
            is_marking: false,
            places: [Rc::default(), Rc::default()],
        }
    }

    /// Returns the focus of each of its controls, in the order in which Tab goes through them.
    pub(crate) fn controls(&self) -> impl Iterator<Item = FocusHandle> + use<> {
        let [previous, next] = self.button_focus.clone();
        [previous, next, self.focus_handle.clone()].into_iter()
    }

    /// Returns the command whose button has the focus, if one has it.
    pub(crate) fn focused_command(&self, window: &Window) -> Option<CommandId> {
        let commands = [PREVIOUS_DIFFERENCE, NEXT_DIFFERENCE];
        self.button_focus.iter().zip(commands).find(|(focus, _)| focus.is_focused(window)).map(|(_, command)| command)
    }

    /// Returns whether the sides have the focus.
    pub(crate) fn is_focused(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window)
    }

    /// Returns the scroll bar, which the drag of its thumb changes.
    pub(crate) const fn scroll_bar(&mut self) -> &mut ListScrollBar {
        &mut self.scroll_bar
    }

    /// Returns the scroll bar for long lines, which the drag of its thumb changes.
    pub(crate) const fn side_scroll_bar(&mut self) -> &mut ListScrollBar {
        &mut self.side_scroll_bar
    }

    /// Scrolls both sides as the key called `key` says. Returns `false` when it is no key that scrolls.
    pub(crate) fn scroll_by_key(&self, key: &str, theme: &Theme) -> bool {
        let handle = self.scroll.0.borrow().base_handle.clone();
        let (position, maximum) = (handle.offset(), handle.max_offset());
        let row = px(theme.metrics.editor_line_height.get());
        let page = (handle.bounds().size.height - row).max(row);
        let target = match key {
            "up" => point(position.x, position.y + row),
            "down" => point(position.x, position.y - row),
            "pageup" => point(position.x, position.y + page),
            "pagedown" => point(position.x, position.y - page),
            "left" => point(position.x + row, position.y),
            "right" => point(position.x - row, position.y),
            "home" => point(px(0.0), px(0.0)),
            "end" => point(position.x, -maximum.y),
            _ => return false,
        };
        handle.set_offset(point(target.x.clamp(-maximum.x, px(0.0)), target.y.clamp(-maximum.y, px(0.0))));
        true
    }

    /// Copies the marked text, if there is any.
    pub(crate) fn copy(&self, app: &mut App) {
        let copied = self.selection.zip(QuestionService::comparison(app)).and_then(|(selection, comparison)| {
            let (text, _) = comparison.version(selection.side).content.text()?;
            selection.text(comparison.rows(), text)
        });
        if let Some(text) = copied {
            copy_to_clipboard(ClipboardItem::new_string(text), app);
        }
    }

    /// Returns the line above the question that says which of several files it is about, or `None` when there is one.
    pub(crate) fn render_position(versions: &VersionComparison, theme: &Theme) -> Option<Div> {
        (versions.count > 1).then(|| {
            div()
                .debug_selector(|| "comparison-position".to_owned())
                .flex_none()
                .text_color(to_color(theme.colors.text_secondary))
                .child(format!("File {} of {}", versions.number, versions.count))
        })
    }

    /// Returns the two sides with their headings and buttons, which take all the room that there is. A difference that has become the current one is brought
    /// into sight.
    pub(crate) fn render(&mut self, comparison: &OpenComparison, theme: &Theme, window: &Window, context: &mut Context<'_, QuestionDialog>) -> Div {
        if comparison.current != self.shown {
            self.shown = comparison.current;
            if let Some(row) = comparison.current_row() {
                self.scroll.scroll_to_item(row, ScrollStrategy::Center);
            }
        }
        let font = editor_font(&theme.fonts, window, context);
        let column = character_width(&font, px(theme.fonts.editor_size.get()), window);
        let columns = comparison.compared.as_ref().map_or(0, |compared| compared.widest_columns);
        // The scroll bar lies over the right side, so the longest line needs that much more room.
        let covered = if self.scroll_bar.is_needed(&self.scroll.0.borrow().base_handle) { ListScrollBar::WIDTH } else { 0.0 };
        let width = px(column.mul_add(to_float(columns), covered)) + sign_width(theme);
        let style = ComparisonRowStyle { theme: theme.clone(), font, width, sign_left: px(0.0), selection: None };
        let sides = ComparisonSide::BOTH.map(|side| self.render_side(side, comparison, &style, window, context));
        let gap = px(theme.metrics.dialog_list_gap.get());
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(gap)
            .child(self.render_steps(comparison, theme))
            .child(div().flex_1().min_h_0().flex().gap(gap).children(sides))
    }

    /// Returns the row that says which difference is shown, with the buttons that go to the others.
    fn render_steps(&self, comparison: &OpenComparison, theme: &Theme) -> Div {
        let [previous, next] = self.button_focus.clone();
        let button = |label: &'static str, command: CommandId, selector: &'static str, focus: FocusHandle, is_forward: bool| {
            DialogButton::new(label.into(), command, CommandArguments::default(), DialogButtonRole::Plain, focus)
                .with_selector(selector)
                .enabled_when(comparison.neighbor(is_forward).is_some())
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(theme.metrics.dialog_button_gap.get()))
            .child(div().debug_selector(|| "comparison-status".to_owned()).flex_1().min_w_0().truncate().child(status_of(comparison)))
            .child(button("Previous Difference", PREVIOUS_DIFFERENCE, "comparison-previous", previous, false))
            .child(button("Next Difference", NEXT_DIFFERENCE, "comparison-next", next, true))
    }

    /// Returns `side` with its heading.
    fn render_side(
        &self,
        side: ComparisonSide,
        comparison: &OpenComparison,
        style: &ComparisonRowStyle,
        window: &Window,
        context: &Context<'_, QuestionDialog>,
    ) -> Div {
        let (colors, name) = (&style.theme.colors, side.name());
        let border = if self.is_focused(window) { colors.focus_outline } else { colors.dialog_list_border };
        let drawn = match comparison.compared.as_ref().filter(|compared| compared.lines.is_some()) {
            Some(compared) => self.render_rows(side, comparison, compared, style, context),
            None => render_reason(side, comparison, &style.theme),
        };
        let heading = div().debug_selector(move || format!("comparison-{name}-heading")).flex_none().truncate().child(comparison.heading(side));
        let body = div()
            .debug_selector(move || format!("comparison-{name}"))
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .border_1()
            .border_color(to_color(border))
            .bg(to_color(colors.dialog_fill))
            .child(drawn);
        div().flex_1().w(px(0.0)).min_w_0().h_full().flex().flex_col().gap(px(style.theme.metrics.dialog_list_gap.get())).child(heading).child(body)
    }

    /// Returns the lines of `side`. Both sides scroll together because they have one scroll handle.
    fn render_rows(
        &self,
        side: ComparisonSide,
        comparison: &OpenComparison,
        compared: &Rc<ComparedLines>,
        style: &ComparisonRowStyle,
        context: &Context<'_, QuestionDialog>,
    ) -> AnyElement {
        let name = side.name();
        let rows = self.render_list(side, comparison, compared, style);
        let scroll = self.scroll.0.borrow().base_handle.clone();
        let place = match side {
            ComparisonSide::Left => &self.places[0],
            ComparisonSide::Right => &self.places[1],
        };
        let remembered = Rc::clone(place);
        let is_scrolling = self.scroll_bar.is_needed(&scroll);
        let has_bar = side == ComparisonSide::Right;
        let bar = (has_bar && is_scrolling).then(|| {
            self.scroll_bar.render(
                &scroll.with_rows_of(px(style.theme.metrics.editor_line_height.get())),
                "comparison-scroll-bar",
                QuestionDialog::comparison_scroll_bar,
                &style.theme,
                context,
            )
        });
        let keep = has_bar.then(|| self.scroll_bar.keep_in_step(&scroll, is_scrolling, context));
        let has_long_lines = self.side_scroll_bar.is_needed(&scroll);
        let side_bar = has_long_lines.then(|| {
            let selector = format!("comparison-{name}-side-scroll-bar");
            let across = self.side_scroll_bar.render(&scroll, selector, QuestionDialog::comparison_side_scroll_bar, &style.theme, context);
            div().relative().flex_none().w_full().h(px(ListScrollBar::WIDTH)).child(across)
        });
        let keep_side = self.side_scroll_bar.keep_in_step(&scroll, has_long_lines, context);
        let text = div()
            .id(SharedString::from(format!("comparison-{name}-text")))
            .when(side == ComparisonSide::Left, |element| element.track_focus(&self.focus_handle))
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .font(style.font.clone())
            .text_size(px(style.theme.fonts.editor_size.get()))
            .line_height(px(style.theme.metrics.editor_line_height.get()))
            .cursor_text()
            .child(canvas(move |bounds, _, _| remembered.set(bounds), |_, (), _, _| {}).absolute().size_full())
            .child(rows)
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |dialog, event: &MouseDownEvent, window, listener_context| {
                    if let Some(view) = dialog.comparison_view() {
                        view.begin_marking(side, event.position, window, listener_context);
                    }
                }),
            )
            .children(self.render_marking(side, context))
            .children(bar)
            .children(keep)
            .child(keep_side);
        div().size_full().flex().flex_col().child(text).children(side_bar).into_any_element()
    }

    /// Returns the list of the lines of `side`, of which only those in view are drawn.
    fn render_list(&self, side: ComparisonSide, comparison: &OpenComparison, compared: &Rc<ComparedLines>, style: &ComparisonRowStyle) -> UniformList {
        let name = side.name();
        let selection = self.selection.filter(|marked| marked.side == side);
        let (versions, lines, own_style) = (Rc::clone(&comparison.versions), Rc::clone(compared), ComparisonRowStyle { selection, ..style.clone() });
        let sign_scroll = self.scroll.0.borrow().base_handle.clone();
        uniform_list(format!("comparison-{name}-rows"), comparison.rows().len(), move |range, _, _| {
            let all = lines.lines.as_ref().map_or(&[][..], |found| found.rows());
            let visible = all.iter().enumerate().skip(range.start).take(range.len());
            let row_style = ComparisonRowStyle { sign_left: -sign_scroll.offset().x, ..own_style.clone() };
            visible
                .map(|(index, row)| {
                    let text = versions.version(side).content.text().and_then(|(text, _)| text.line_text(side.line_in(row)?));
                    render_comparison_row(side, index, row, text.as_deref(), &row_style)
                })
                .collect()
        })
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .track_scroll(&self.scroll)
        .size_full()
    }

    /// Returns what follows the mouse while it marks text on `side`.
    fn render_marking(&self, side: ComparisonSide, context: &Context<'_, QuestionDialog>) -> Option<AnyElement> {
        (self.is_marking && self.selection.is_some_and(|marked| marked.side == side)).then(|| {
            pointer_capture(
                context.listener(|dialog, event: &MouseMoveEvent, window, listener_context| {
                    if let Some(view) = dialog.comparison_view() {
                        view.go_on_marking(event, window, listener_context);
                    }
                }),
                context.listener(|dialog, _: &MouseUpEvent, _, listener_context| {
                    if let Some(view) = dialog.comparison_view() {
                        view.is_marking = false;
                        listener_context.notify();
                    }
                }),
            )
        })
    }

    /// Begins to mark text at `position`.
    fn begin_marking(&mut self, side: ComparisonSide, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, QuestionDialog>) {
        window.focus(&self.focus_handle, context);
        let is_beside_bar = side == ComparisonSide::Left || !self.scroll_bar.is_needed(&self.scroll.0.borrow().base_handle);
        if !is_beside_bar && position.x > self.bounds_of(side).right() - px(ListScrollBar::WIDTH) {
            return;
        }
        let place = self.place_at(side, position, window, context);
        self.selection = place.map(|at| ComparisonSelection { side, anchor: at, head: at });
        self.is_marking = self.selection.is_some();
        context.notify();
    }

    /// Marks the text up to where the mouse is now. Above and below the lines they scroll by one. Marking is over when the button was released outside of the
    /// window.
    fn go_on_marking(&mut self, event: &MouseMoveEvent, window: &Window, context: &mut Context<'_, QuestionDialog>) {
        let Some(side) = self.selection.map(|marked| marked.side) else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.is_marking = false;
            context.notify();
            return;
        }
        let bounds = self.bounds_of(side);
        let theme = ActiveTheme::of(context);
        if event.position.y < bounds.top() {
            self.scroll_by_key("up", &theme);
        } else if event.position.y > bounds.bottom() {
            self.scroll_by_key("down", &theme);
        }
        let head = self.place_at(side, event.position, window, context);
        if let Some((marked, at)) = self.selection.as_mut().zip(head) {
            marked.head = at;
            context.notify();
        }
    }

    /// Returns where `side` was drawn last.
    fn bounds_of(&self, side: ComparisonSide) -> Bounds<Pixels> {
        match side {
            ComparisonSide::Left => self.places[0].get(),
            ComparisonSide::Right => self.places[1].get(),
        }
    }

    /// Returns which place of `side` is drawn at `position`, or is nearest to it, or `None` when there are no rows.
    fn place_at(&self, side: ComparisonSide, position: Point<Pixels>, window: &Window, app: &mut App) -> Option<ComparisonPlace> {
        let theme = ActiveTheme::of(app);
        let font = editor_font(&theme.fonts, window, app);
        let comparison = QuestionService::comparison(app)?;
        let last = comparison.rows().len().checked_sub(1)?;
        let (bounds, offset) = (self.bounds_of(side), self.scroll.0.borrow().base_handle.offset());
        let row = f32::from(position.y - bounds.top() - offset.y) / theme.metrics.editor_line_height.get();
        let index = to_count(row.max(0.0)).min(last);
        let (text, _) = comparison.version(side).content.text()?;
        let Some(line) = comparison.rows().get(index).and_then(|found| side.line_in(found)).and_then(|line| text.line_text(line)) else {
            return Some((index, 0));
        };
        let shown = ComparisonLine::new(&line);
        let run =
            TextRun { len: shown.text.len(), font, color: to_color(theme.colors.editor_text), background_color: None, underline: None, strikethrough: None };
        let font_size = px(theme.fonts.editor_size.get());
        let shaped = window.text_system().shape_line(shown.text.clone().into(), font_size, &[run], None);
        let across = position.x - bounds.left() - offset.x - sign_width(&theme);
        Some((index, shown.offset_in_line(shaped.closest_index_for_x(across.max(px(0.0))))))
    }
}

/// Returns what is said about the differences: which one is shown, and how many there are.
fn status_of(comparison: &OpenComparison) -> String {
    match (&comparison.compared, comparison.current) {
        (None, _) => COMPARING.to_owned(),
        (Some(_), Some(current)) => format!("Difference {} of {}", current.saturating_add(1), comparison.difference_count()),
        (Some(compared), None) if compared.lines.is_some() => "No line differs".to_owned(),
        (Some(_), None) => String::new(),
    }
}

/// Returns what stands on `side` in place of lines: that they are being compared, or why they are not shown, with the size.
fn render_reason(side: ComparisonSide, comparison: &OpenComparison, theme: &Theme) -> AnyElement {
    let version = comparison.version(side);
    let name = side.name();
    let reason = version.content.reason().map(SharedString::to_string);
    let text = if comparison.compared.is_none() { COMPARING.to_owned() } else { reason.unwrap_or_else(|| NOT_COMPARED.to_owned()) };
    div()
        .debug_selector(move || format!("comparison-{name}-reason"))
        .p(px(theme.metrics.dialog_list_text_inset.get()))
        .flex()
        .flex_col()
        .child(text)
        .child(div().text_color(to_color(theme.colors.text_secondary)).child(format!("{} bytes", version.size)))
        .into_any_element()
}

/// Runs the command that goes to another difference, as F8 and the buttons do.
pub(crate) fn run_step(command: CommandId, app: &mut App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default(), app);
    tracing::debug!(%command, ?outcome, "another difference was asked for");
}
