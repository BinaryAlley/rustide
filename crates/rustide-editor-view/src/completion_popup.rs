//! Drawing the completion list under the word being completed (COMPLETION-100 to COMPLETION-164): its rows, its
//! filter bar and the selected item's description. Pointer input runs the list's commands, as the keys do (rule 22).

use std::ops::Range;

use gpui::{
    Anchor, AnyElement, App, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point,
    ScrollDelta, ScrollEvent, SharedString, Styled as _, StyledText, Window, anchored, deferred, div, point, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_editor::{COMPLETION_PAGE_ROWS, CompletionSelection, CompletionSession, ShownItem, visual_column};
use rustide_language::{Accessibility, CompletionDescription, CompletionItem, CompletionItemKind};
use rustide_text::ByteOffset;
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, icon, to_color, to_pixels};

use crate::{
    EditorView,
    completion_commands::{CompletionAction, completion_commands},
    editor_geometry::to_float,
};

/// The rows one notch of the wheel scrolls the list (COMPLETION-064).
const ROWS_PER_NOTCH: isize = 3;

/// The drawing order of the completion list: above the document well's popups.
const POPUP_PRIORITY: usize = 4;

/// How visible the glyph of a filter button is while no item of its kind matches (COMPLETION-161).
const DIMMED_OPACITY: f32 = 0.4;

impl EditorView {
    /// Returns the completion list, placed under the start of the word being completed, or `None` while no list is
    /// open or before the editor has been drawn.
    pub(crate) fn render_completion_list(&self, theme: &Theme, window: &Window) -> Option<AnyElement> {
        let (session, range, description) = self.completion_for_drawing()?;
        let (origin, corner) = self.list_origin(range.start, list_height(session, theme), theme, window)?;
        let metrics = &theme.metrics;
        let list = div()
            .flex()
            .flex_col()
            .bg(to_color(theme.colors.completion_list_fill))
            .border(to_pixels(metrics.completion_border_width))
            .border_color(to_color(theme.colors.completion_list_border))
            .font_family(theme.fonts.user_interface_family)
            .text_size(to_pixels(theme.fonts.user_interface_size))
            .children(session.typed_text_row().map(|typed| typed_text_row(typed, session.selection(), theme)))
            .child(rows(session, theme, window))
            .child(filter_bar(session, theme, window));
        // The list takes the pointer from the editor beneath it, so a click on it does not move the caret.
        let panel = div().occlude().flex().items_start().child(list).children(description.map(|shown| description_box(shown, theme)));
        Some(deferred(anchored().anchor(corner).position(origin).snap_to_window().child(panel)).with_priority(POPUP_PRIORITY).into_any_element())
    }

    /// Returns where the list goes and which of its corners is there: its top left corner under the word's line, with
    /// the item names lined up with the word's start, or its bottom left corner above the line when a list `height`
    /// tall does not fit below it in the window (COMPLETION-101, COMPLETION-102).
    fn list_origin(&self, word_start: ByteOffset, height: f32, theme: &Theme, window: &Window) -> Option<(Point<Pixels>, Anchor)> {
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let snapshot = model.snapshot();
        let row = model.outlining().display_map().row_of_line(snapshot.line_of(word_start));
        let column = to_float(visual_column(&snapshot, word_start, model.settings().tab_size));
        let metrics = &theme.metrics;
        let name_inset = metrics.completion_border_width.get() + metrics.completion_icon_column_width.get() + metrics.completion_text_inset.get();
        let left = geometry.x_of_column(column, self.scroll_left) - name_inset;
        let line_top = bounds.origin.y + px(geometry.y_of_row(row, self.scroll_top));
        let gap = px(metrics.completion_gap_below_line.get());
        let below = line_top + px(geometry.line_height) + gap;
        let left = bounds.origin.x + px(left.max(0.0));
        if below + px(height) > window.viewport_size().height && line_top - gap - px(height) >= px(0.0) {
            return Some((point(left, line_top - gap), Anchor::BottomLeft));
        }
        Some((point(left, below), Anchor::TopLeft))
    }
}

/// Returns how tall the list is: its rows in view, its typed text row in suggestion mode, its filter bar and borders.
fn list_height(session: &CompletionSession, theme: &Theme) -> f32 {
    let metrics = &theme.metrics;
    let rows = (to_float(session.shown_items().len()) * metrics.completion_row_height.get()).min(metrics.completion_rows_max_height.get());
    let typed_text_row = if session.typed_text_row().is_some() { metrics.completion_row_height.get() } else { 0.0 };
    rows + typed_text_row + metrics.completion_filter_bar_height.get() + metrics.completion_border_width.get() * 3.0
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
        .flex_1()
        .flex()
        .flex_col()
        .children(visible.filter_map(|(index, shown_item)| session.item(shown_item).map(|item| row(index, item, shown_item, selected, theme, window))));
    let scroll_bar = (shown.len() > COMPLETION_PAGE_ROWS).then(|| {
        let track = height;
        let thumb_height = (track * to_float(COMPLETION_PAGE_ROWS) / to_float(shown.len())).max(row_height / 2.0);
        let thumb_top = (track - thumb_height) * to_float(first) / to_float(shown.len().saturating_sub(COMPLETION_PAGE_ROWS).max(1));
        div().w(to_pixels(metrics.completion_scroll_bar_width)).h_full().relative().child(
            div()
                .absolute()
                .top(px(thumb_top.clamp(0.0, track - thumb_height)))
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
    let name = format!("{}{}", item.display_text, item.display_suffix);
    let highlights: Vec<(Range<usize>, HighlightStyle)> =
        shown.matched_ranges.iter().filter(|range| range.end <= item.display_text.len()).map(|range| (range.clone(), bold)).collect();
    let mut element = div()
        .id(("completion-row", index))
        .debug_selector(move || format!("completion-row-{index}"))
        .h(to_pixels(metrics.completion_row_height))
        .flex()
        .items_center()
        .text_color(to_color(text_color))
        .child(item_icon(item, theme, window))
        .child(div().pl(to_pixels(metrics.completion_text_inset)).flex_1().whitespace_nowrap().child(StyledText::new(name).with_highlights(highlights)))
        .children((!item.secondary_text.is_empty()).then(|| {
            div().px(to_pixels(metrics.completion_text_inset)).text_color(to_color(colors.completion_secondary_text)).child(item.secondary_text.clone())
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

/// Returns the icon of `item`'s kind, with its accessibility drawn over it (COMPLETION-120, COMPLETION-121).
fn item_icon(item: &CompletionItem, theme: &Theme, window: &Window) -> AnyElement {
    let overlay = match item.accessibility {
        Accessibility::Public => None,
        Accessibility::Protected => Some("completion-overlay-protected"),
        Accessibility::Internal => Some("completion-overlay-internal"),
        Accessibility::Private => Some("completion-overlay-private"),
    };
    div()
        .w(to_pixels(theme.metrics.completion_icon_column_width))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .relative()
        .children(icon_name(item.kind).map(|name| icon(name, window)))
        .children(overlay.map(|name| div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(icon(name, window))))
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
            .child(icon("completion-expander", window))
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
            .child(icon(name, window))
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
        .h(to_pixels(metrics.completion_filter_bar_height))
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
    let mut lines: Vec<Vec<AnyElement>> = vec![Vec::new()];
    for part in &description.parts {
        let color = part
            .classification
            .as_ref()
            .and_then(|classification| theme.classification_styles.style_for(classification.name()))
            .map_or(colors.completion_description_text, |style| style.color);
        for (index, piece) in part.text.split('\n').enumerate() {
            if index > 0 {
                lines.push(Vec::new());
            }
            if let Some(line) = lines.last_mut()
                && !piece.is_empty()
            {
                line.push(div().text_color(to_color(color)).whitespace_nowrap().child(piece.to_owned()).into_any_element());
            }
        }
    }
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
        .children(lines.into_iter().map(|line| div().min_h(to_pixels(metrics.completion_description_line_height)).flex().children(line)))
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

/// Returns the name of the icon of `kind`'s items and filter button, or `None` for items of no kind the list knows.
const fn icon_name(kind: CompletionItemKind) -> Option<&'static str> {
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
