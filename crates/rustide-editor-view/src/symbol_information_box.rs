//! Drawing the box about the symbol under the pointer or at the caret (SYMINFO-010 to SYMINFO-022).

use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, Size, Styled as _, Window, canvas,
    deferred, div, point, px, size,
};
use rustide_language::{Accessibility, InformationSection, InformationSectionKind, SymbolInformation};
use rustide_theme::Theme;
use rustide_user_interface::{to_color, to_pixels};

use crate::{
    EditorView,
    completion_popup::{POPUP_PRIORITY, icon_name, symbol_icon},
    description_text::DescriptionLine,
    pointed_value::value_box,
};

impl EditorView {
    /// Returns the box about a symbol or with a value, below the line of its name or above it, or `None` while none is open or its line is out of view.
    pub(crate) fn render_information(&self, theme: &Theme, window: &Window, app: &App) -> Option<AnyElement> {
        let value = self.information.value.as_ref().map(|value| (value.view.clone(), Rc::clone(&value.size)));
        let information = self.information_to_show(app).filter(|_| value.is_none());
        if information.is_none() && value.is_none() {
            return None;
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
        let largest = size(room.width.min(to_pixels(theme.metrics.symbol_information_maximum_width)), room_below.max(bottom_above));
        let described = information.map(|(symbol, sections)| information_box(symbol, &sections, largest, theme, window));
        let box_theme = theme.clone();
        let recorded = Rc::clone(&self.information.bounds);
        let placed = canvas(
            move |_, prepaint_window, prepaint_app| {
                let valued = value.map(|(view, view_size)| value_box((view, &view_size), largest, &box_theme, prepaint_window, prepaint_app));
                let mut content = described.or(valued).unwrap_or_else(|| div().into_any_element());
                let taken = content.layout_as_root(Size::new(AvailableSpace::MaxContent, AvailableSpace::MaxContent), prepaint_window, prepaint_app);
                let top = if taken.height <= room_below { top_below } else { bottom_above - taken.height };
                let origin = point(left.min(room.width - taken.width).max(px(0.0)), top);
                content.prepaint_at(origin, prepaint_window, prepaint_app);
                recorded.set(Some(Bounds::new(origin, taken)));
                content
            },
            |_, mut drawn, paint_window, paint_app| drawn.paint(paint_window, paint_app),
        );
        Some(deferred(placed.absolute().size_0()).with_priority(POPUP_PRIORITY).into_any_element())
    }
}

/// Returns the box with `sections` of `information`, at most as large as `largest`.
fn information_box(information: &SymbolInformation, sections: &[&InformationSection], largest: Size<Pixels>, theme: &Theme, window: &Window) -> AnyElement {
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
        .children(sections.iter().enumerate().map(|(index, section)| {
            let has_gap =
                index > 0 && matches!(section.kind, InformationSectionKind::Remarks | InformationSectionKind::More | InformationSectionKind::Diagnostic);
            let element = if section.kind == InformationSectionKind::Signature {
                signature(information, section, text_room, theme, window)
            } else {
                section_text(section, text_room, theme, window)
            };
            let gap = if has_gap { to_pixels(metrics.symbol_information_section_gap) } else { px(0.0) };
            element.flex_none().mt(gap).debug_selector(|| format!("symbol-information-{}", section_name(section.kind)))
        }))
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
    let text = section_text(section, (room - column).max(px(0.0)), theme, window).flex_none();
    div().flex().items_start().children(icon).child(text.debug_selector(|| "symbol-information-signature-text".to_owned()))
}

/// Returns the lines of `section` below each other, wrapped where they are longer than `room`.
fn section_text(section: &InformationSection, room: Pixels, theme: &Theme, window: &Window) -> Div {
    let line_height = to_pixels(theme.metrics.symbol_information_line_height);
    let lines = DescriptionLine::all_of(&section.parts, theme);
    div().flex().flex_col().children(lines.into_iter().map(|line| {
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
