//! Drawing the completion list under the word being completed (COMPLETION-100 to COMPLETION-164): its rows, its
//! filter bar and the selected item's description. Pointer input runs the list's commands, as the keys do (rule 22).

use std::{ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, AvailableSpace, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, ParentElement as _,
    Pixels, Point, ScrollDelta, ScrollEvent, SharedString, Size, Styled as _, StyledText, Window, canvas, deferred, div, point, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_editor::{COMPLETION_PAGE_ROWS, CompletionSelection, CompletionSession, ShownItem, visual_column};
use rustide_language::{Accessibility, CompletionDescription, CompletionItem, CompletionItemKind};
use rustide_text::ByteOffset;
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, icon_of_size, to_color, to_pixels};

use crate::{
    EditorView,
    completion_commands::{CompletionAction, completion_commands},
    description_text::DescriptionLine,
    editor_geometry::{row_thumb, to_float},
};

/// The rows one notch of the wheel scrolls the list (COMPLETION-064).
const ROWS_PER_NOTCH: isize = 3;

/// The drawing order of the completion list and of the box about a symbol: above the document well's popups.
pub(crate) const POPUP_PRIORITY: usize = 4;

/// How visible the glyph of a filter button is while no item of its kind matches (COMPLETION-161).
const DIMMED_OPACITY: f32 = 0.4;

/// Where the word being completed is in the window, which the list is placed by (COMPLETION-101, COMPLETION-102).
#[derive(Debug, Clone, Copy)]
struct WordPlace {
    /// The left edge of the word's first character.
    left: Pixels,
    /// The top edge of the word's line.
    line_top: Pixels,
    /// The bottom edge of the word's line.
    line_bottom: Pixels,
    /// The bottom edge of the editor's text area.
    editor_bottom: Pixels,
}

impl WordPlace {
    /// Returns where the top left corner of a list as large as `list` goes in a window as large as `window`: at the word's left edge, `gap` below its line, or
    /// directly above the line when there is no room below it in the editor. Only as far as the window needs, the list is moved to the left and up.
    fn list_origin(&self, list: Size<Pixels>, gap: Pixels, window: Size<Pixels>) -> Point<Pixels> {
        let (below, above) = (self.line_bottom + gap, self.line_top - list.height);
        let top = if below + list.height > self.editor_bottom && above >= px(0.0) { above } else { below.min(window.height - list.height).max(px(0.0)) };
        point(self.left.min(window.width - list.width).max(px(0.0)), top)
    }
}

impl EditorView {
    /// Returns the completion list with the description of its selected item, placed at the word being completed and as large as the text is zoomed
    /// (COMPLETION-109), or `None` while no list is open or before the editor has been drawn.
    pub(crate) fn render_completion_list(&self, theme: &Theme, window: &Window) -> Option<AnyElement> {
        let drawing = self.completion_for_drawing()?;
        let word = self.place_of_word(drawing.word.start)?;
        let scale = self.geometry?.scale;
        let theme = theme.clone().over_text_at(scale);
        let session = drawing.session;
        let room = window.viewport_size();
        // The rows shown so far have decided the least width. It is kept as it is at 100%, so that it is right after another zoom too (COMPLETION-104).
        let widest = Rc::clone(drawing.width);
        let mut list = div()
            .debug_selector(|| "completion-list".to_owned())
            // The list takes the pointer from the editor beneath it, so a click on it does not move the caret.
            .occlude()
            .flex()
            .flex_col()
            .min_w(px(widest.get() * scale))
            .max_w(room.width)
            .bg(to_color(theme.colors.completion_list_fill))
            .border(to_pixels(theme.metrics.completion_border_width))
            .border_color(to_color(theme.colors.completion_list_border))
            .font_family(theme.fonts.user_interface_family)
            .text_size(to_pixels(theme.fonts.user_interface_size))
            .children(session.typed_text_row().map(|typed| typed_text_row(typed, session.selection(), &theme)))
            .child(rows(session, &theme, window))
            .child(filter_bar(session, &theme, window))
            .into_any_element();
        let mut description = drawing.description.map(|shown| description_box(shown, &theme));
        let gap = to_pixels(theme.metrics.completion_gap_below_line);
        let placed = canvas(
            move |_, prepaint_window, app| {
                let largest = Size::new(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
                let taken = list.layout_as_root(largest, prepaint_window, app);
                widest.set(widest.get().max(f32::from(taken.width) / scale));
                let origin = word.list_origin(taken, gap, room);
                list.prepaint_at(origin, prepaint_window, app);
                if let Some(element) = &mut description {
                    element.layout_as_root(largest, prepaint_window, app);
                    element.prepaint_at(point(origin.x + taken.width, origin.y), prepaint_window, app);
                }
                (list, description)
            },
            |_, (mut drawn_list, drawn_description), paint_window, app| {
                drawn_list.paint(paint_window, app);
                if let Some(mut element) = drawn_description {
                    element.paint(paint_window, app);
                }
            },
        );
        Some(deferred(placed.absolute().size_0()).with_priority(POPUP_PRIORITY).into_any_element())
    }

    /// Returns where the word that starts at `word_start` is in the window, or `None` before the editor has been drawn.
    fn place_of_word(&self, word_start: ByteOffset) -> Option<WordPlace> {
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let snapshot = model.snapshot();
        let row = model.outlining().display_map().row_of_line(snapshot.line_of(word_start));
        let column = to_float(visual_column(&snapshot, word_start, model.settings().tab_size));
        let line_top = bounds.origin.y + px(self.y_of_row(&geometry, row));
        Some(WordPlace {
            left: bounds.origin.x + px(geometry.x_of_column(column, self.scroll_left)),
            line_top,
            line_bottom: line_top + px(geometry.line_height),
            editor_bottom: bounds.bottom(),
        })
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
        let (thumb_top, thumb_height) = row_thumb(first, shown.len(), COMPLETION_PAGE_ROWS, height, row_height / 2.0);
        div().flex_none().w(to_pixels(metrics.completion_scroll_bar_width)).h_full().relative().child(
            div()
                .absolute()
                .top(px(thumb_top))
                .left(px((metrics.completion_scroll_bar_width.get() - metrics.completion_scroll_thumb_width.get()) / 2.0))
                .w(to_pixels(metrics.completion_scroll_thumb_width))
                .h(px(thumb_height))
                .bg(to_color(theme.colors.scroll_bar_thumb)),
        )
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
                run_list_command(app, CommandId::new("completion.scroll"), &CommandArguments::default().with("rows", rows.to_string()));
            }
        })
        .child(column)
        .children(scroll_bar)
        .into_any_element()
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
            .child(icon_of_size("completion-expander", metrics.completion_icon_size, window))
            .on_mouse_down(MouseButton::Left, |_, _, app| run_list_command(app, CommandId::new("completion.toggle-expander"), &CommandArguments::default()));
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
        let mut element = div()
            .id(SharedString::from(command.as_str()))
            .debug_selector(move || command.as_str().to_owned())
            .size(button_size)
            .flex()
            .items_center()
            .justify_center()
            .hover(|style| style.bg(to_color(colors.completion_filter_button_hover_fill)))
            .child(icon_of_size(name, metrics.completion_icon_size, window))
            .on_mouse_down(MouseButton::Left, move |_, _, app| run_list_command(app, command, &CommandArguments::default()));
        if button.is_on {
            element = element.bg(to_color(colors.completion_filter_button_on_fill));
        }
        if button.is_dimmed {
            element = element.opacity(DIMMED_OPACITY);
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

/// Returns the box describing the selected item beside the list, its code colored like the editor's (COMPLETION-141
/// to COMPLETION-147).
fn description_box(description: &CompletionDescription, theme: &Theme) -> AnyElement {
    let metrics = &theme.metrics;
    let colors = &theme.colors;
    let lines = DescriptionLine::all_of(&description.parts, theme);
    div()
        .debug_selector(|| "completion-description".to_owned())
        .ml(px(-metrics.completion_border_width.get()))
        .pl(to_pixels(metrics.completion_description_padding_left))
        .pt(to_pixels(metrics.completion_description_padding_top))
        .pr(to_pixels(metrics.completion_description_padding_right))
        .pb(to_pixels(metrics.completion_description_padding_top))
        .bg(to_color(colors.completion_description_fill))
        .border(to_pixels(metrics.completion_border_width))
        .border_color(to_color(colors.completion_description_border))
        .font_family(theme.fonts.user_interface_family)
        .text_size(to_pixels(theme.fonts.user_interface_size))
        .flex()
        .flex_col()
        .text_color(to_color(colors.completion_description_text))
        .whitespace_nowrap()
        .children(lines.into_iter().map(|line| div().min_h(to_pixels(metrics.completion_description_line_height)).flex().child(line.styled_text())))
        .into_any_element()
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
