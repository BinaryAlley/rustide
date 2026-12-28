//! Drawing the box about the symbol under the pointer or at the caret (SYMINFO-010 to SYMINFO-022).

use std::rc::Rc;

use gpui::{
    AnyElement, AvailableSpace, Bounds, Context, Div, InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _, Pixels, Size, Styled as _,
    Window, canvas, deferred, div, point, px, size,
};
use rustide_language::{Accessibility, InformationSection, InformationSectionKind, SymbolInformation};
use rustide_theme::Theme;
use rustide_user_interface::{text_width, to_color, to_pixels};

use crate::{
    EditorView,
    completion_popup::{POPUP_PRIORITY, icon_name, symbol_icon},
    description_text::DescriptionLine,
    diagnostics_in_box::id_of,
    pointed_value::value_box,
};

impl EditorView {
    /// Returns the box about a symbol or with a value, below the line of its name or above it, or `None` while none is open or its line is out of view. Left of
    /// the box that tells what is wrong at the pointer stands the glyph of the quick actions, for which it always leaves room (QUICKACT-005).
    pub(crate) fn render_information(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Option<AnyElement> {
        let value = self.information.value.as_ref().map(|value| (value.view.clone(), Rc::clone(&value.size)));
        let information = self.information_to_show(context).filter(|_| value.is_none());
        if information.is_none() && value.is_none() {
            return self.render_glyph_of_menu_at_pointer(theme, window, context);
        }
        let (name, left) = self.place_of_information()?;
        let text_area = self.text_bounds.get()?;
        if name.bottom() <= text_area.top() || name.top() >= text_area.bottom() {
            return None;
        }
        let room = window.viewport_size();
        let gap = to_pixels(theme.metrics.symbol_information_line_gap);
        let (top_below, bottom_above) = (name.bottom() + gap, name.top() - gap);
        let room_below = room.height - top_below;
        // Where neither side has room for all of it, the box takes the larger one and is cut there.
        let metrics = &theme.metrics;
        let glyph_size = size(to_pixels(metrics.editor_quick_action_box_width), to_pixels(metrics.editor_quick_action_box_height));
        let has_room_for_glyph = self.marked_place_of_pointer().is_some();
        let beside = if has_room_for_glyph { glyph_size.width + to_pixels(metrics.quick_action_pointer_gap) } else { px(0.0) };
        let largest = size((room.width - beside).max(px(0.0)).min(to_pixels(metrics.symbol_information_maximum_width)), room_below.max(bottom_above));
        let mut glyph = self.render_glyph_at_pointer(theme, window, context);
        let link = glyph.is_some().then(|| self.render_link_to_fixes(theme, context));
        let described = information.map(|(symbol, sections)| {
            let help_links = sections.iter().map(|section| self.render_link_to_help(section, theme, window, context)).collect();
            information_box((symbol, &sections), (help_links, link), largest, theme, window)
        });
        let glyph_place = Rc::clone(&self.quick_actions.bounds_at_pointer);
        let box_theme = theme.clone();
        let recorded = Rc::clone(&self.information.bounds);
        let placed = canvas(
            move |_, prepaint_window, prepaint_app| {
                let valued = value.map(|(view, view_size)| value_box((view, &view_size), largest, &box_theme, prepaint_window, prepaint_app));
                let mut described_box = described.or(valued).unwrap_or_else(|| div().into_any_element());
                let taken = described_box.layout_as_root(Size::new(AvailableSpace::MaxContent, AvailableSpace::MaxContent), prepaint_window, prepaint_app);
                let is_below = taken.height <= room_below;
                let top = if is_below { top_below } else { bottom_above - taken.height };
                let origin = point(left.min(room.width - taken.width).max(beside), top);
                described_box.prepaint_at(origin, prepaint_window, prepaint_app);
                let drawn = Bounds::new(origin, taken);
                let glyph_top = if is_below { top } else { bottom_above - glyph_size.height };
                let glyph_bounds = Bounds::new(point(origin.x - beside, glyph_top), glyph_size);
                if has_room_for_glyph {
                    glyph_place.set(Some(glyph_bounds));
                }
                if let Some(shown) = &mut glyph {
                    shown.layout_as_root(Size::new(AvailableSpace::MaxContent, AvailableSpace::MaxContent), prepaint_window, prepaint_app);
                    shown.prepaint_at(glyph_bounds.origin, prepaint_window, prepaint_app);
                }
                // The pointer can go to the glyph as it can go into the box.
                recorded.set(Some(if glyph.is_some() { drawn.union(&glyph_bounds) } else { drawn }));
                (described_box, glyph)
            },
            |_, (mut drawn, glyph), paint_window, paint_app| {
                drawn.paint(paint_window, paint_app);
                if let Some(mut beside_box) = glyph {
                    beside_box.paint(paint_window, paint_app);
                }
            },
        );
        Some(deferred(placed.absolute().size_0()).with_priority(POPUP_PRIORITY).into_any_element())
    }

    /// Returns what lies over the id in `section` and opens its help when it is pressed, or `None` when the section has no such id (DIAG-064).
    fn render_link_to_help(&self, section: &InformationSection, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Option<AnyElement> {
        let id = id_of(section).filter(|id| self.information.linked_ids.iter().any(|linked| linked == id))?.to_owned();
        let width = text_width(window, theme, &id);
        let press = context.listener(move |this, _, press_window, press_context| this.click_diagnostic_help(&id, press_window, press_context));
        let link = div().debug_selector(|| "symbol-information-help".to_owned()).absolute().top_0().left_0().w(width);
        let link = link.h(to_pixels(theme.metrics.symbol_information_line_height)).cursor_pointer().on_mouse_down(MouseButton::Left, press);
        Some(link.into_any_element())
    }

    /// Returns the line below the messages with the link that opens the menu of the quick actions, and its keys (QUICKACT-005).
    fn render_link_to_fixes(&self, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let recorded = Rc::clone(&self.quick_actions.link_bounds);
        let place = canvas(move |bounds, _, _| recorded.set(Some(bounds)), |_, (), _, _| {}).absolute().inset_0();
        let link = div()
            .debug_selector(|| "symbol-information-fixes".to_owned())
            .relative()
            .text_color(to_color(theme.colors.link_text))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                context.listener(|this, _, press_window, press_context| this.click_quick_action_glyph(press_window, press_context)),
            )
            .child("Show potential fixes")
            .child(place);
        let keys = div().child("\u{a0}(Alt+Enter or Ctrl+.)");
        div().flex().flex_none().whitespace_nowrap().mt(to_pixels(theme.metrics.quick_action_link_gap)).child(link).child(keys).into_any_element()
    }
}

/// Returns the box with the sections of the information and `link` below them, at most as large as `largest`. `help_links` has what lies over the id of each
/// section that is a link.
fn information_box(
    (information, sections): (&SymbolInformation, &[&InformationSection]),
    (help_links, link): (Vec<Option<AnyElement>>, Option<AnyElement>),
    largest: Size<Pixels>,
    theme: &Theme,
    window: &Window,
) -> AnyElement {
    let (metrics, colors) = (&theme.metrics, &theme.colors);
    let border = metrics.completion_border_width.get();
    let (text_inset, line_inset) = (metrics.symbol_information_text_inset.get(), metrics.symbol_information_line_inset.get());
    let text_room = (largest.width - px(text_inset * 2.0)).max(px(0.0));
    // The box takes the pointer from the editor beneath it, so that resting in it asks for no other name.
    div()
        .debug_selector(|| "symbol-information".to_owned())
        .occlude()
        .flex()
        .flex_col()
        .overflow_hidden()
        .max_h(largest.height)
        .px(px(text_inset - border))
        .py(px(line_inset - border))
        .bg(to_color(colors.completion_description_fill))
        .border(to_pixels(metrics.completion_border_width))
        .border_color(to_color(colors.completion_description_border))
        .text_color(to_color(colors.completion_description_text))
        .font_family(theme.fonts.user_interface_family)
        .text_size(to_pixels(theme.fonts.user_interface_size))
        .line_height(to_pixels(metrics.symbol_information_line_height))
        .children(sections.iter().zip(help_links).enumerate().map(|(index, (section, help_link))| {
            let has_gap =
                index > 0 && matches!(section.kind, InformationSectionKind::Remarks | InformationSectionKind::More | InformationSectionKind::Diagnostic);
            let element = if section.kind == InformationSectionKind::Signature {
                signature(information, section, text_room, theme, window)
            } else {
                let linked_length = help_link.as_ref().and_then(|_| id_of(section)).map_or(0, str::len);
                section_text(section, linked_length, text_room, theme, window).relative().children(help_link)
            };
            let gap = if has_gap { to_pixels(metrics.symbol_information_section_gap) } else { px(0.0) };
            element.flex_none().mt(gap).debug_selector(|| format!("symbol-information-{}", section_name(section.kind)))
        }))
        .children(link)
        .into_any_element()
}

/// Returns the signature in `section` behind the icon of the symbol, as wide as `room` at most. Its further lines stay behind the icon's column.
fn signature(information: &SymbolInformation, section: &InformationSection, room: Pixels, theme: &Theme, window: &Window) -> Div {
    let shown_kind = information.kind.filter(|kind| icon_name(*kind).is_some());
    let column = if shown_kind.is_some() { to_pixels(theme.metrics.completion_icon_column_width) } else { px(0.0) };
    let icon = shown_kind.map(|kind| {
        let drawn = symbol_icon(kind, information.accessibility.unwrap_or(Accessibility::Public), theme, window);
        let place = div().debug_selector(|| "symbol-information-icon".to_owned());
        place.flex_none().w(column).h(to_pixels(theme.metrics.symbol_information_line_height)).child(drawn)
    });
    let text = section_text(section, 0, (room - column).max(px(0.0)), theme, window).flex_none();
    div().flex().items_start().children(icon).child(text.debug_selector(|| "symbol-information-signature-text".to_owned()))
}

/// Returns the lines of `section` below each other, wrapped where they are longer than `room`. The first `linked_length` bytes have the color of links.
fn section_text(section: &InformationSection, linked_length: usize, room: Pixels, theme: &Theme, window: &Window) -> Div {
    let line_height = to_pixels(theme.metrics.symbol_information_line_height);
    let lines = DescriptionLine::all_of(&section.parts, theme).into_iter().enumerate();
    div().flex().flex_col().children(lines.map(|(index, line)| {
        let line = if index == 0 && linked_length > 0 { line.with_link(linked_length, theme) } else { line };
        // A pixel more than the measured width, so that rounding wraps nothing that fits.
        let width = (line.width(theme, window).ceil() + px(1.0)).min(room);
        div().flex_none().w(width).min_h(line_height).child(line.styled_text())
    }))
}

/// Returns the name automation shows for a section of `kind` (SYMINFO-032).
pub(crate) const fn section_name(kind: InformationSectionKind) -> &'static str {
    match kind {
        InformationSectionKind::Signature => "signature",
        InformationSectionKind::Documentation => "documentation",
        InformationSectionKind::Remarks => "remarks",
        InformationSectionKind::More => "more",
        InformationSectionKind::Diagnostic => "diagnostic",
    }
}
