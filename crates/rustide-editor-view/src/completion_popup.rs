//! Drawing the completion list under the word being completed (COMPLETION-100 to COMPLETION-164): its rows, its
//! filter bar and the selected item's description. Pointer input runs the list's commands, as the keys do (rule 22).

use std::{cell::Cell, ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, ScrollDelta, ScrollEvent, SharedString, Size, StatefulInteractiveElement as _, Styled as _, StyledText, Window, canvas,
    deferred, div, point, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_editor::{COMPLETION_PAGE_ROWS, CompletionSelection, CompletionSession, ShownItem};
use rustide_language::{Accessibility, CompletionItem, CompletionItemKind};
use rustide_text::ByteOffset;
use rustide_theme::{LogicalPixels, Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{CommandDispatcher, RowScrollBar, ScrollBarSizes, SettingsRegistry, icon_of_size, to_color, to_pixels};

use crate::{
    EditorView,
    completion_commands::{CompletionAction, completion_commands},
    completion_description::CompletionDescriptionBox,
    completion_settings::SHOW_ITEM_FILTERS,
    editor_geometry::to_float,
    shown_completion_list::ShownCompletionList,
    split_direction::SplitDirection,
};

/// The rows one notch of the wheel scrolls the list (COMPLETION-064).
const ROWS_PER_NOTCH: isize = 3;

/// The drawing order of the completion list and of the box about a symbol: above the document well's popups.
pub(crate) const POPUP_PRIORITY: usize = 4;

/// Where the word being completed is in the window, which the list is placed by (COMPLETION-101, COMPLETION-102).
#[derive(Debug, Clone, Copy)]
pub struct CompletedWordPlace {
    /// The left edge of the word's first character.
    pub left: Pixels,
    /// The top edge of the word's line.
    pub line_top: Pixels,
    /// The bottom edge of the word's line.
    pub line_bottom: Pixels,
    /// The bottom edge of the text area that the word is in.
    pub area_bottom: Pixels,
    /// The left and the right edge of the text area when the list is kept between them as far as it can be, because another pane is beside it (SPLIT-038).
    pub area_sides: Option<(Pixels, Pixels)>,
    /// How many times as large as at 100% zoom the text is drawn.
    pub scale: f32,
}

impl CompletedWordPlace {
    /// Returns the place with `taken`, a box directly below or above the line, as a part of the line, so that a list goes beyond it (PARAMINFO-011).
    fn beside(mut self, taken: Bounds<Pixels>) -> Self {
        if taken.top() >= self.line_bottom {
            self.line_bottom = taken.bottom();
        } else {
            self.line_top = taken.top();
        }
        self
    }

    /// Returns where the top left corner of a list as large as `list` goes in a window as large as `window`: at the word's left edge, `gap` below its line, or
    /// directly above the line when there is no room below it in the text area. Only as far as the sides of the text area, if they count, and the window need,
    /// the list is moved to the left and up.
    fn list_origin(&self, list: Size<Pixels>, gap: Pixels, window: Size<Pixels>) -> Point<Pixels> {
        let (below, above) = (self.line_bottom + gap, self.line_top - list.height);
        let top = if below + list.height > self.area_bottom && above >= px(0.0) { above } else { below.min(window.height - list.height).max(px(0.0)) };
        let left = self.area_sides.map_or(self.left, |(area_left, area_right)| self.left.min((area_right - list.width).max(area_left)));
        point(left.min(window.width - list.width).max(px(0.0)), top)
    }
}

impl EditorView {
    /// Returns the open completion list ([`ShownCompletionList::render`]), or `None` while no list is open or before the editor has been drawn.
    pub(crate) fn render_completion_list(&self, theme: &Theme, window: &Window, app: &App) -> Option<AnyElement> {
        let (list, word) = self.open_completion_list()?;
        Some(list.render_beside(self.place_of_word(word.start)?, Rc::clone(&self.parameter_info.bounds), theme, window, app))
    }

    /// Returns where the word that starts at `word_start` is in the window, or `None` before the editor has been drawn.
    pub(crate) fn place_of_word(&self, word_start: ByteOffset) -> Option<CompletedWordPlace> {
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let snapshot = model.snapshot();
        let row = model.outlining().display_map().row_of_line(snapshot.line_of(word_start));
        let column = to_float(model.visual_column(word_start));
        let line_top = bounds.origin.y + px(self.y_of_row(&geometry, row));
        Some(CompletedWordPlace {
            left: bounds.origin.x + px(geometry.x_of_column(column, self.scroll_left)),
            line_top,
            line_bottom: line_top + px(geometry.line_height),
            area_bottom: bounds.bottom(),
            area_sides: self.held_pane().filter(|pane| pane.direction() == SplitDirection::SideBySide).map(|_| (bounds.left(), bounds.right())),
            scale: geometry.scale,
        })
    }
}

impl ShownCompletionList {
    /// Returns the list with the description of its selected item, placed at `word`, the word being completed, and as large as the text there is zoomed
    /// (COMPLETION-109). It lies above everything else in the window.
    pub fn render(&self, word: CompletedWordPlace, theme: &Theme, window: &Window, app: &App) -> AnyElement {
        self.render_beside(word, Rc::default(), theme, window, app)
    }

    /// Returns what [`Self::render`] does, beyond the box at the line of the word whose place is in `taken` once that was laid out, which it must be before the
    /// list (PARAMINFO-011).
    pub(crate) fn render_beside(
        &self,
        word: CompletedWordPlace,
        taken: Rc<Cell<Option<Bounds<Pixels>>>>,
        theme: &Theme,
        window: &Window,
        app: &App,
    ) -> AnyElement {
        let session = &self.session;
        let scale = word.scale;
        let theme = &theme.clone().over_text_at(scale);
        let room = window.viewport_size();
        // The rows shown so far have decided the least width. It is kept as it is at 100%, so that it is right after another zoom too (COMPLETION-104).
        let widest = Rc::clone(&self.width);
        let mut list = div()
            .debug_selector(|| "completion-list".to_owned())
            // The list takes the pointer from the editor beneath it, so a click on it does not move the caret.
            .occlude()
            .flex()
            .flex_col()
            .min_w(px(widest.get() * scale).min(room.width))
            .max_w(room.width)
            .bg(to_color(theme.colors.completion_list_fill))
            .border(to_pixels(theme.metrics.completion_border_width))
            .border_color(to_color(theme.colors.completion_list_border))
            .font_family(theme.fonts.user_interface_family)
            .text_size(to_pixels(theme.fonts.user_interface_size))
            .children(session.typed_text_row().map(|typed| typed_text_row(typed, session.selection(), theme)))
            .child(rows(session, theme, window))
            .children(SettingsRegistry::get(app, &SHOW_ITEM_FILTERS).then(|| filter_bar(session, theme, window)))
            .into_any_element();
        let description = self.description.as_ref().map(|shown| CompletionDescriptionBox::new(shown, theme));
        let gap = to_pixels(theme.metrics.completion_gap_below_line);
        let rows_above = self.described_row + usize::from(session.typed_text_row().is_some());
        let row_offset = px(theme.metrics.completion_border_width.get() + to_float(rows_above) * theme.metrics.completion_row_height.get());
        let placed = canvas(
            move |_, prepaint_window, prepaint_app| {
                let largest = Size::new(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
                let list_size = list.layout_as_root(largest, prepaint_window, prepaint_app);
                widest.set(widest.get().max(f32::from(list_size.width) / scale));
                let place = taken.get().map_or(word, |beside| word.beside(beside));
                let origin = place.list_origin(list_size, gap, room);
                list.prepaint_at(origin, prepaint_window, prepaint_app);
                let placed_box =
                    description.and_then(|shown| shown.place(Bounds::new(origin, list_size), origin.y + row_offset, prepaint_window, prepaint_app));
                (list, placed_box)
            },
            |_, (mut drawn_list, drawn_description), paint_window, paint_app| {
                drawn_list.paint(paint_window, paint_app);
                if let Some(mut element) = drawn_description {
                    element.paint(paint_window, paint_app);
                }
            },
        );
        deferred(placed.absolute().size_0()).with_priority(POPUP_PRIORITY).into_any_element()
    }
}

/// Returns the rows in view, with the scroll bar when the list scrolls (COMPLETION-103, COMPLETION-106).
fn rows(session: &CompletionSession, theme: &Theme, window: &Window) -> AnyElement {
    let metrics = &theme.metrics;
    let row_height = metrics.completion_row_height.get();
    let shown = session.shown_items();
    let first = session.first_visible_row();
    let visible = shown.iter().enumerate().skip(first).take(COMPLETION_PAGE_ROWS);
    let height = (to_float(shown.len()) * row_height).min(metrics.completion_rows_max_height.get());
    let selected = session.selection();
    let column = div()
        .flex_grow_1()
        .min_w_0()
        .flex()
        .flex_col()
        .children(visible.filter_map(|(index, shown_item)| session.item(shown_item).map(|item| row(index, item, shown_item, selected, theme, window))));
    let scroll_bar = (shown.len() > COMPLETION_PAGE_ROWS).then(|| {
        // The list is as large as the text over which it is, and so are the arrows (COMPLETION-109).
        let scaled = |size: LogicalPixels| size.get() * metrics.zoom_factor;
        let sizes = ScrollBarSizes {
            width: metrics.completion_scroll_bar_width.get(),
            thumb_width: metrics.completion_scroll_thumb_width.get(),
            minimum_thumb: row_height / 2.0,
            arrow_length: scaled(metrics.scroll_arrow_length),
            arrow_breadth: scaled(metrics.scroll_arrow_breadth),
            arrow_inset: scaled(metrics.scroll_arrow_inset),
        };
        let bar = RowScrollBar::new("completion-scroll-bar", (first, COMPLETION_PAGE_ROWS, shown.len()), sizes, scroll_list);
        div().flex_none().w(to_pixels(metrics.completion_scroll_bar_width)).h_full().relative().child(bar)
    });
    div()
        .id("completion-rows")
        .h(px(height))
        .overflow_hidden()
        .flex()
        .on_scroll(move |event: &ScrollEvent, _, app| {
            let notches = match event.delta {
                ScrollDelta::Lines(lines) => lines.y,
                ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / (row_height * to_float(ROWS_PER_NOTCH.unsigned_abs())),
            };
            let rows = if notches > 0.0 { -ROWS_PER_NOTCH } else { ROWS_PER_NOTCH };
            if notches != 0.0 {
                scroll_list(rows, app);
            }
        })
        .child(column)
        .children(scroll_bar)
        .into_any_element()
}

/// Scrolls the list by `rows` rows, down when positive (COMPLETION-064).
fn scroll_list(rows: isize, app: &mut App) {
    run_list_command(app, CommandId::new("completion.scroll"), &CommandArguments::default().with("rows", rows.to_string()));
}

/// Returns the row of the shown item at `index`: its icon, its name with the matched letters in bold, its suffix, and
/// its secondary text at the right (COMPLETION-020 to COMPLETION-025, COMPLETION-041, COMPLETION-083).
fn row(index: usize, item: &CompletionItem, shown: &ShownItem, selected: Option<CompletionSelection>, theme: &Theme, window: &Window) -> AnyElement {
    let metrics = &theme.metrics;
    let colors = &theme.colors;
    let is_full = selected == Some(CompletionSelection::Full(index));
    let is_soft = selected == Some(CompletionSelection::Soft(index));
    let text_color = if is_full { colors.completion_selected_item_text } else { colors.completion_item_text };
    let bold = HighlightStyle { font_weight: Some(FontWeight::BOLD), ..HighlightStyle::default() };
    let text_inset = to_pixels(metrics.completion_text_inset);
    let name = format!("{}{}", item.display_text, item.display_suffix);
    let highlights: Vec<(Range<usize>, HighlightStyle)> =
        shown.matched_ranges.iter().filter(|range| range.end <= item.display_text.len()).map(|range| (range.clone(), bold)).collect();
    let mut element = div()
        .id(("completion-row", index))
        .debug_selector(move || format!("completion-row-{index}"))
        .flex_none()
        .h(to_pixels(metrics.completion_row_height))
        .flex()
        .items_center()
        .text_color(to_color(text_color))
        .child(symbol_icon(item.kind, item.accessibility, theme, window))
        .child(div().px(text_inset).flex_none().flex_grow_1().whitespace_nowrap().child(StyledText::new(name).with_highlights(highlights)))
        .children((!item.secondary_text.is_empty()).then(|| {
            div().px(text_inset).flex_none().whitespace_nowrap().text_color(to_color(colors.completion_secondary_text)).child(item.secondary_text.clone())
        }))
        .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, app| {
            let id = if event.click_count >= 2 { "completion.commit-item" } else { "completion.select-item" };
            run_list_command(app, CommandId::new(id), &CommandArguments::default().with("index", index.to_string()));
        });
    if is_full {
        element = element.bg(to_color(colors.completion_selected_row_fill));
    } else if is_soft {
        element = element.border(to_pixels(metrics.completion_border_width)).border_color(to_color(colors.completion_soft_selection_outline));
    }
    element.into_any_element()
}

/// Returns the name of the glyph that is drawn over the icon of a symbol with `accessibility`, or `None` for a public one.
pub(crate) const fn overlay_icon(accessibility: Accessibility) -> Option<&'static str> {
    match accessibility {
        Accessibility::Public => None,
        Accessibility::Protected => Some("completion-overlay-protected"),
        Accessibility::Internal => Some("completion-overlay-internal"),
        Accessibility::Private => Some("completion-overlay-private"),
    }
}

/// Returns the icon of `kind`, with `accessibility` drawn over it (COMPLETION-120, COMPLETION-121, SYMINFO-010).
pub(crate) fn symbol_icon(kind: CompletionItemKind, accessibility: Accessibility, theme: &Theme, window: &Window) -> AnyElement {
    let overlay = overlay_icon(accessibility);
    let drawn = |name| icon_of_size(name, theme.metrics.completion_icon_size, window);
    div()
        .flex_none()
        .w(to_pixels(theme.metrics.completion_icon_column_width))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .relative()
        .children(icon_name(kind).map(drawn))
        .children(overlay.map(|name| div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(drawn(name))))
        .into_any_element()
}

/// Returns the row showing the typed text above the items in suggestion mode, outlined while nothing is fully
/// selected (COMPLETION-081).
fn typed_text_row(typed: &str, selection: Option<CompletionSelection>, theme: &Theme) -> AnyElement {
    let metrics = &theme.metrics;
    let is_outlined = !matches!(selection, Some(CompletionSelection::Full(_)));
    let mut element = div()
        .debug_selector(|| "completion-typed-text".to_owned())
        .h(to_pixels(metrics.completion_row_height))
        .flex()
        .items_center()
        .pl(px(metrics.completion_icon_column_width.get() + metrics.completion_text_inset.get()))
        .text_color(to_color(theme.colors.completion_item_text))
        .border_b(to_pixels(metrics.completion_typed_text_line_width))
        .border_color(to_color(theme.colors.completion_typed_text_line))
        .child(typed.to_owned());
    if is_outlined {
        element = element.border(to_pixels(metrics.completion_border_width)).border_color(to_color(theme.colors.completion_soft_selection_outline));
    }
    element.into_any_element()
}

/// Returns the filter bar: the expander, then a button for each kind the list holds (COMPLETION-160 to COMPLETION-164).
fn filter_bar(session: &CompletionSession, theme: &Theme, window: &Window) -> AnyElement {
    let metrics = &theme.metrics;
    let colors = &theme.colors;
    let button_size = to_pixels(metrics.completion_filter_button_size);
    let gap = px(metrics.completion_filter_button_pitch.get() - metrics.completion_filter_button_size.get());
    let has_unimported = session.list().items.iter().any(|item| item.is_from_unimported_namespace);
    let expander = has_unimported.then(|| {
        let mut button = div()
            .id("completion-expander")
            .debug_selector(|| "completion-expander".to_owned())
            .size(button_size)
            .flex()
            .items_center()
            .justify_center()
            .hover(|style| style.bg(to_color(colors.completion_filter_button_hover_fill)))
            .child(icon_of_size("completion-expander", metrics.completion_icon_size, window))
            .on_click(|_, _, app| run_list_command(app, CommandId::new("completion.toggle-expander"), &CommandArguments::default()));
        if session.is_expander_filled() {
            button = button.bg(to_color(colors.completion_expander_on_fill));
        }
        div()
            .flex()
            .items_center()
            .gap(gap)
            .child(button)
            .child(div().w(to_pixels(metrics.completion_expander_separator_width)).h(button_size).bg(to_color(colors.completion_expander_separator)))
    });
    let buttons = session.kind_buttons().into_iter().filter_map(|button| {
        let name = icon_name(button.kind)?;
        let command = filter_command(button.kind)?;
        let opacity = if button.is_dimmed { dimmed_glyph_opacity(colors) } else { 1.0 };
        let mut element = div()
            .id(SharedString::from(command.as_str()))
            .debug_selector(move || command.as_str().to_owned())
            .size(button_size)
            .flex()
            .items_center()
            .justify_center()
            .hover(|style| style.bg(to_color(colors.completion_filter_button_hover_fill)))
            .child(div().opacity(opacity).child(icon_of_size(name, metrics.completion_icon_size, window)))
            .on_click(move |_, _, app| run_list_command(app, command, &CommandArguments::default()));
        if button.is_on {
            element = element.bg(to_color(colors.completion_filter_button_on_fill));
        }

        Some(element)
    });
    div()
        .debug_selector(|| "completion-filter-bar".to_owned())
        // The bar's height is that below its line (COMPLETION-160).
        .h(px(metrics.completion_filter_bar_height.get() + metrics.completion_border_width.get()))
        .flex_none()
        .flex()
        .items_center()
        .gap(gap)
        .px(gap)
        .border_t(to_pixels(metrics.completion_border_width))
        .border_color(to_color(colors.completion_filter_bar_line))
        .children(expander)
        .children(buttons)
        .into_any_element()
}

/// Returns how visible the glyph of a dimmed filter button is: a glyph as bright as the items' text gets the brightness of the theme's dimmed glyphs over the
/// list (COMPLETION-161). The icons have colors of their own, so they cannot be drawn in that color.
fn dimmed_glyph_opacity(colors: &ThemeColors) -> f32 {
    let over_fill = |color: ThemeColor| {
        let difference = color.brightness().abs_diff(colors.completion_list_fill.brightness());
        f32::from(u16::try_from(difference).unwrap_or(u16::MAX))
    };
    (over_fill(colors.completion_filter_button_dimmed) / over_fill(colors.completion_item_text).max(1.0)).min(1.0)
}

/// Runs the list command `id` on the active document, as its keys do.
fn run_list_command(app: &mut App, id: CommandId, arguments: &CommandArguments) {
    let outcome = CommandDispatcher::run(id, arguments, app);
    tracing::trace!(?outcome, %id, "a completion list command ran from the pointer");
}

/// Returns the command that turns the filter of `kind` on or off.
fn filter_command(kind: CompletionItemKind) -> Option<CommandId> {
    completion_commands().into_iter().find(|(_, action)| *action == CompletionAction::Filter(kind)).map(|(command, _)| command.id)
}

/// Returns the name of the icon of `kind`, which its items and its filter button have, or `None` for items of no kind the list knows.
pub(crate) const fn icon_name(kind: CompletionItemKind) -> Option<&'static str> {
    Some(match kind {
        CompletionItemKind::Namespace => "completion-namespace",
        CompletionItemKind::Class => "completion-class",
        CompletionItemKind::Structure => "completion-structure",
        CompletionItemKind::Interface => "completion-interface",
        CompletionItemKind::Enum => "completion-enum",
        CompletionItemKind::Delegate => "completion-delegate",
        CompletionItemKind::Constant => "completion-constant",
        CompletionItemKind::Field => "completion-field",
        CompletionItemKind::Event => "completion-event",
        CompletionItemKind::Property => "wrench",
        CompletionItemKind::Method => "completion-method",
        CompletionItemKind::ExtensionMethod => "completion-extension-method",
        CompletionItemKind::LocalOrParameter => "completion-local",
        CompletionItemKind::Keyword => "completion-keyword",
        CompletionItemKind::Snippet => "completion-snippet",
        CompletionItemKind::EnumMember => "completion-enum-member",
        CompletionItemKind::Other => return None,
    })
}

#[cfg(test)]
#[path = "../tests/unit/completion_popup.rs"]
mod tests;
