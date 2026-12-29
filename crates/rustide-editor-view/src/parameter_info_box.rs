//! Drawing the box about the parameters of the call at the caret (PARAMINFO-005 to PARAMINFO-008).

use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Div, FontStyle, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement as _, MouseButton,
    ParentElement as _, Pixels, Size, Styled as _, Window, canvas, deferred, div, point, px, size,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_language::{CallOverload, DescriptionPart};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, icon_of_size, text_width, to_color, to_pixels};

use crate::{
    EditorView,
    completion_popup::POPUP_PRIORITY,
    description_text::DescriptionLine,
    parameter_info::{NEXT_OVERLOAD, PREVIOUS_OVERLOAD, ShownCall},
};

/// How many lines of a documentation comment the box has at most, so that it does not cover the editor.
const MAXIMUM_DOCUMENTATION_ROWS: usize = 10;

impl EditorView {
    /// Returns the box below the caret's line, or above it where the window has no room below, or `None` while none is open or the line is out of view.
    pub(crate) fn render_parameter_info(&self, theme: &Theme, window: &Window) -> Option<AnyElement> {
        self.parameter_info.bounds.set(None);
        let shown = self.parameter_info.shown()?;
        let line = self.place_of_word(self.model()?.selection().head)?;
        let left = self.place_of_word(shown.start())?.left;
        let text_area = self.text_bounds.get()?;
        if line.line_bottom <= text_area.top() || line.line_top >= text_area.bottom() {
            return None;
        }
        let room = window.viewport_size();
        let largest = size(text_area.size.width.min(room.width), room.height);
        let mut element = parameter_box(shown, largest, theme, window)?;
        let gap = to_pixels(theme.metrics.parameter_info_line_gap);
        let recorded = Rc::clone(&self.parameter_info.bounds);
        let placed = canvas(
            move |_, prepaint_window, prepaint_app| {
                let taken = element.layout_as_root(Size::new(AvailableSpace::MaxContent, AvailableSpace::MaxContent), prepaint_window, prepaint_app);
                let (below, above) = (line.line_bottom + gap, line.line_top - gap - taken.height);
                let top = if below + taken.height > room.height && above >= px(0.0) { above } else { below };
                let origin = point(left.max(text_area.left()).min(room.width - taken.width).max(px(0.0)), top);
                element.prepaint_at(origin, prepaint_window, prepaint_app);
                recorded.set(Some(Bounds::new(origin, taken)));
                element
            },
            |_, mut drawn, paint_window, paint_app| drawn.paint(paint_window, paint_app),
        );
        Some(deferred(placed.absolute().size_0()).with_priority(POPUP_PRIORITY).into_any_element())
    }
}

/// Returns the box about `shown`, at most as large as `largest`.
fn parameter_box(shown: &ShownCall, largest: Size<Pixels>, theme: &Theme, window: &Window) -> Option<AnyElement> {
    let (overload, number, count) = shown.overload()?;
    let current = shown.current_parameter();
    let (metrics, colors) = (&theme.metrics, &theme.colors);
    let inset = to_pixels(metrics.parameter_info_text_inset);
    let room = (largest.width - (inset + to_pixels(metrics.completion_border_width)) * 2.0).max(px(0.0));
    let documentation = DescriptionLine::all_of(&overload.documentation, theme);
    let element = div()
        .debug_selector(|| "parameter-info".to_owned())
        // The box takes the pointer from the editor beneath it, so that a click on it does not move the caret.
        .occlude()
        .flex()
        .flex_col()
        .overflow_hidden()
        .max_h(largest.height)
        .px(inset)
        .bg(to_color(colors.parameter_info_fill))
        .border(to_pixels(metrics.completion_border_width))
        .border_color(to_color(colors.parameter_info_border))
        .text_color(to_color(colors.parameter_info_text))
        .font_family(theme.fonts.user_interface_family)
        .text_size(to_pixels(theme.fonts.user_interface_size))
        .line_height(to_pixels(metrics.parameter_info_line_height))
        .child(heading(overload, current, (number, count), room, theme, window))
        .children((!overload.documentation.is_empty()).then(|| {
            let lines = DescriptionLine::first_rows(documentation, MAXIMUM_DOCUMENTATION_ROWS, room, theme, window);
            text_lines(lines, room, theme, window).debug_selector(|| "parameter-info-documentation".to_owned())
        }))
        .children(current.and_then(|index| {
            let lines = DescriptionLine::first_rows(about_parameter(overload, index, theme)?, MAXIMUM_DOCUMENTATION_ROWS, room, theme, window);
            Some(text_lines(lines, room, theme, window).debug_selector(|| "parameter-info-parameter".to_owned()))
        }));
    Some(element.into_any_element())
}

/// Returns the signature of `overload` with the parameter at `current` in bold, behind the arrows and the number of the overload when there are several.
fn heading(overload: &CallOverload, current: Option<usize>, (number, count): (usize, usize), room: Pixels, theme: &Theme, window: &Window) -> Div {
    let gap = to_pixels(theme.metrics.parameter_info_arrow_gap);
    let (arrows, taken) = if count > 1 {
        let text = format!("{number} of {count}");
        let width = to_pixels(theme.metrics.parameter_info_arrow_size) * 2.0 + text_width(window, theme, &text).ceil() + gap * 3.0;
        let row = div()
            .debug_selector(|| "parameter-info-overloads".to_owned())
            .flex()
            .flex_none()
            .items_center()
            .w(width)
            .h(to_pixels(theme.metrics.parameter_info_line_height))
            .whitespace_nowrap()
            .child(arrow("chevron-up", PREVIOUS_OVERLOAD, theme, window))
            .child(div().flex_none().mx(gap).child(text))
            .child(arrow("chevron-down", NEXT_OVERLOAD, theme, window));
        (Some(row), width)
    } else {
        (None, px(0.0))
    };
    let signature = text_lines(vec![signature(overload, current, theme)], (room - taken).max(px(0.0)), theme, window);
    div().flex().flex_none().items_start().children(arrows).child(signature.flex_none().debug_selector(|| "parameter-info-signature".to_owned()))
}

/// Returns the arrow with the icon `name`, which runs the command `id` when it is pressed, as its key does (AGENTS.md rule 22).
fn arrow(name: &'static str, id: CommandId, theme: &Theme, window: &Window) -> Div {
    let press = move |_: &gpui::MouseDownEvent, _: &mut Window, app: &mut App| {
        app.stop_propagation();
        let outcome = CommandDispatcher::run(id, &CommandArguments::default(), app);
        tracing::trace!(?outcome, %id, "a command of the box about parameters ran from the pointer");
    };
    div().debug_selector(|| format!("parameter-info-{name}")).flex_none().cursor_pointer().on_mouse_down(MouseButton::Left, press).child(icon_of_size(
        name,
        theme.metrics.parameter_info_arrow_size,
        window,
    ))
}

/// Returns the signature of `overload` in one line, the parameter at `current` in bold (PARAMINFO-007).
fn signature(overload: &CallOverload, current: Option<usize>, theme: &Theme) -> DescriptionLine {
    let comma = DescriptionPart { text: ", ".to_owned(), classification: None };
    let (plain, bold) = (HighlightStyle::default(), HighlightStyle { font_weight: Some(FontWeight::BOLD), ..HighlightStyle::default() });
    let mut parts: Vec<(&DescriptionPart, HighlightStyle)> = overload.before_parameters.iter().map(|part| (part, plain)).collect();
    for (index, parameter) in overload.parameters.iter().enumerate() {
        if index > 0 {
            parts.push((&comma, plain));
        }
        let style = if current == Some(index) { bold } else { plain };
        parts.extend(parameter.parts.iter().map(|part| (part, style)));
    }
    parts.extend(overload.after_parameters.iter().map(|part| (part, plain)));
    DescriptionLine::joined(parts, theme)
}

/// Returns the lines about the parameter of `overload` at `index`: its name and what the documentation says, or `None` when that says nothing.
fn about_parameter(overload: &CallOverload, index: usize, theme: &Theme) -> Option<Vec<DescriptionLine>> {
    let parameter = overload.parameters.get(index).filter(|parameter| !parameter.documentation.is_empty())?;
    let italic = HighlightStyle { font_style: Some(FontStyle::Italic), ..HighlightStyle::default() };
    let name = DescriptionPart { text: format!("{}:", parameter.name), classification: None };
    let blank = DescriptionPart { text: " ".to_owned(), classification: None };
    let heading = [(&name, HighlightStyle { font_weight: Some(FontWeight::BOLD), ..italic }), (&blank, italic)];
    Some(DescriptionLine::styled(heading.into_iter().chain(parameter.documentation.iter().map(|part| (part, italic))), theme))
}

/// Returns `lines` below each other, wrapped where they are longer than `room`.
fn text_lines(lines: Vec<DescriptionLine>, room: Pixels, theme: &Theme, window: &Window) -> Div {
    let line_height = to_pixels(theme.metrics.parameter_info_line_height);
    div().flex().flex_col().children(lines.into_iter().map(|line| {
        // A pixel more than the measured width, so that rounding wraps nothing that fits.
        let width = (line.width(theme, window).ceil() + px(1.0)).min(room);
        div().flex_none().w(width).min_h(line_height).child(line.styled_text())
    }))
}
