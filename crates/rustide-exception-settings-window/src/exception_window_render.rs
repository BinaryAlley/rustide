//! How the [`ExceptionWindow`] is drawn (DEBUGRUN-061, DEBUGRUN-062, THEMEDARK-760, THEMEDARK-762).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, Div, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _,
    Render, SharedString, Stateful, StatefulInteractiveElement as _, Styled, StyledText, Window, canvas, div, fill, point, prelude::FluentBuilder as _, px,
    size,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, CommandDispatcher, ToolbarButton, outlined_check_box, pointer_capture, to_color, to_pixels, triangle};

use crate::{
    exception_window::{ExceptionWindow, ShownException},
    exception_window_commands::{CLOSE_WINDOW, COPY_DETAILS, SET_SIZE, SHOW_PART, TOGGLE_BREAK, TOGGLE_MODULE, TOGGLE_PIN, TOGGLE_SETTINGS, VIEW_DETAILS},
    window_commands::{EDIT_CONDITIONS, SHOW_EXCEPTION_SETTINGS},
};

/// Shows the window Call Stack, which another feature brings.
const SHOW_CALL_STACK: CommandId = CommandId::new("view.call-stack");

/// How many dots stand side by side at the bottom of the corner; each row above has one less.
const CORNER_DOTS: u8 = 3;

impl Render for ExceptionWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let inset = to_pixels(metrics.exception_window_inset);
        let room = window.viewport_size();
        let bounds = Rc::clone(&self.bounds);
        // The border, which belongs to the size, is around the recorder.
        let recorder = canvas(move |area, _, _| bounds.set(Some(area.dilate(px(1.0)))), |_, (), _, _| {}).absolute().inset_0();
        let whole = div()
            .debug_selector(|| "exception-window".to_owned())
            .relative()
            .flex()
            .flex_col()
            .map(|frame| match self.size() {
                Some(chosen) => frame.w(chosen.width.min(room.width)).h(chosen.height.min(room.height)),
                None => frame.w(to_pixels(metrics.exception_window_width).min(room.width)).max_h(room.height),
            })
            .overflow_hidden()
            .bg(to_color(colors.note_window_fill))
            .border_1()
            .border_color(to_color(colors.note_window_border))
            .font_family(theme.fonts.user_interface_family)
            .text_size(to_pixels(theme.fonts.user_interface_size))
            .text_color(to_color(colors.text_primary))
            // The focus stays in the text.
            .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
            .child(recorder);
        let Some(shown) = self.shown() else { return whole };
        whole
            .child(heading(shown, &theme))
            .child(self.render_text(shown, &theme))
            .children(parts_row(shown, &theme, context))
            .child(
                links_row(&[(SHOW_CALL_STACK, "Show Call Stack"), (VIEW_DETAILS, "View Details"), (COPY_DETAILS, "Copy Details")], &theme, context)
                    .px(inset)
                    .pb(inset),
            )
            .children(self.breaks_when_thrown(context).map(|breaks| settings_part(shown, breaks, &theme, context)))
            .child(render_corner(&theme, context))
            .children(self.is_dragged().then(|| render_drag(context)))
    }
}

impl ExceptionWindow {
    /// Returns the shown part of the text, with the type in bold. It scrolls when it has no room.
    fn render_text(&self, shown: &ShownException, theme: &Theme) -> Stateful<Div> {
        let metrics = &theme.metrics;
        let part = shown.text.parts.get(shown.part).cloned().unwrap_or_default();
        let bold_length = if shown.part == 0 { shown.text.bold_length } else { 0 };
        let bold = (bold_length > 0).then(|| (0..bold_length, HighlightStyle { font_weight: Some(FontWeight::BOLD), ..HighlightStyle::default() }));
        let area = div()
            .id("exception-window-text")
            .debug_selector(|| "exception-window-text".to_owned())
            .px(to_pixels(metrics.exception_window_inset))
            .mb(to_pixels(metrics.exception_window_inset))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        let area = if self.size().is_some() { area.flex_1().min_h_0() } else { area.max_h(to_pixels(metrics.exception_window_text_height)) };
        area.child(StyledText::new(part).with_highlights(bold))
    }
}

/// Returns the row with the heading and the buttons.
fn heading(shown: &ShownException, theme: &Theme) -> Div {
    let (pin, tooltip) = if shown.is_pinned { ("pin", "Unpin") } else { ("pin-lying", "Pin") };
    div()
        .flex()
        .flex_none()
        .items_center()
        .p(to_pixels(theme.metrics.exception_window_inset))
        .child(div().flex_1().min_w_0().truncate().child(shown.text.heading))
        .child(ToolbarButton::new(TOGGLE_PIN, pin, tooltip).keeping_focus())
        .child(ToolbarButton::new(CLOSE_WINDOW, "close", "Close").keeping_focus())
}

/// Returns which part of a long text is shown, with links to the ones before and after it; `None` for a text of one part (DEBUGRUN-125).
fn parts_row(shown: &ShownException, theme: &Theme, app: &App) -> Option<Div> {
    let count = shown.text.parts.len();
    let number = shown.part.saturating_add(1);
    let to_part = |selector: &'static str, label: &'static str, part: usize| {
        link(selector, SHOW_PART, CommandArguments::default().with("part", part.to_string()), theme, app).child(label)
    };
    let inset = to_pixels(theme.metrics.exception_window_inset);
    (count > 1).then(|| {
        let place = div().debug_selector(|| "exception-window-part".to_owned()).child(format!("Part {number} of {count}"));
        let previous = (number > 1).then(|| to_part("exception-window-previous-part", "Previous", shown.part));
        let next = (number < count).then(|| to_part("exception-window-next-part", "Next", number.saturating_add(1)));
        div().flex().flex_none().gap(inset).px(inset).pb(inset).child(place).children(previous).children(next)
    })
}

/// Returns the links `links`, each a command and what it says, with lines between them. One whose command is not implemented is red (AGENTS.md rule 30).
fn links_row(links: &[(CommandId, &'static str)], theme: &Theme, app: &App) -> Div {
    let inset = to_pixels(theme.metrics.exception_window_inset);
    let separator = to_color(theme.colors.note_window_border);
    let items = links.iter().enumerate().map(|(index, (command, label))| {
        let element = link(format!("{command}-link"), *command, CommandArguments::default(), theme, app).child(*label);
        if index == 0 { element } else { element.border_l_1().border_color(separator).pl(inset).ml(inset) }
    });
    div().flex().flex_none().flex_wrap().children(items)
}

/// Returns a link with the debug selector `selector` that runs `command` with `arguments`.
fn link(selector: impl Into<SharedString>, command: CommandId, arguments: CommandArguments, theme: &Theme, app: &App) -> Stateful<Div> {
    let selector = selector.into();
    let name = selector.to_string();
    let color = if CommandDispatcher::is_implemented(app, command) { theme.colors.link_text } else { theme.colors.not_implemented_text };
    div()
        .id(selector)
        .debug_selector(move || name)
        .text_color(to_color(color))
        .cursor_pointer()
        .hover(Styled::underline)
        .on_click(move |_, _, click_app| run(command, &arguments, click_app))
}

/// Returns the part Exception Settings: its heading, and while it is unfolded the check boxes of the type and of the module, and the links (DEBUGRUN-062).
/// The program `breaks` where the type is thrown, or not.
fn settings_part(shown: &ShownException, breaks: bool, theme: &Theme, app: &App) -> Div {
    let inset = to_pixels(theme.metrics.exception_window_inset);
    let is_open = shown.are_settings_open;
    let arrow = triangle(
        move |area: Bounds<_>| {
            if is_open {
                [area.top_right(), area.bottom_right(), area.bottom_left()]
            } else {
                [area.origin, point(area.right(), area.center().y), area.bottom_left()]
            }
        },
        to_color(theme.colors.text_primary),
    );
    let name = || format!("{TOGGLE_SETTINGS}-link");
    let title = div()
        .id(SharedString::from(name()))
        .debug_selector(name)
        .flex()
        .items_center()
        .gap(inset)
        .cursor_pointer()
        .on_click(|_, _, click_app| run(TOGGLE_SETTINGS, &CommandArguments::default(), click_app))
        .child(div().flex_none().size(inset).child(arrow.size_full()))
        .child("Exception Settings");
    let contents = is_open.then(|| {
        let module = shown
            .text
            .module
            .as_ref()
            .map(|module| div().pl(inset + inset).child("Except when thrown from:").child(check_row(TOGGLE_MODULE, false, module.clone(), theme, app)));
        div()
            .pl(inset + inset)
            .child(check_row(TOGGLE_BREAK, breaks, "Break when this exception type is thrown".into(), theme, app))
            .children(module)
            .child(links_row(&[(SHOW_EXCEPTION_SETTINGS, "Open Exception Settings"), (EDIT_CONDITIONS, "Edit Conditions")], theme, app))
    });
    div().flex_none().px(inset).pb(inset).child(title).children(contents)
}

/// Returns a check box with `label` that runs `command`, red when the command is not implemented.
fn check_row(command: CommandId, is_checked: bool, label: SharedString, theme: &Theme, app: &App) -> Stateful<Div> {
    let colors = &theme.colors;
    let side = theme.metrics.exception_window_check_box;
    let is_implemented = CommandDispatcher::is_implemented(app, command);
    let red = colors.not_implemented_text;
    let (outline, mark, text) =
        if is_implemented { (colors.dialog_check_box_outline, colors.dialog_check_box_mark, colors.text_primary) } else { (red, red, red) };
    let name = || format!("{command}-box");
    div()
        .id(SharedString::from(name()))
        .debug_selector(name)
        .flex()
        .items_center()
        .gap(to_pixels(theme.metrics.exception_window_inset))
        .text_color(to_color(text))
        .on_click(move |_, _, click_app| run(command, &CommandArguments::default(), click_app))
        .child(outlined_check_box(is_checked, format!("{command}-state"), (side, side), outline, mark).flex_none())
        .child(div().min_w_0().truncate().child(label))
}

/// Returns the corner by which the window is made larger, a triangle of dots.
fn render_corner(theme: &Theme, context: &Context<'_, ExceptionWindow>) -> Div {
    let color = to_color(theme.colors.text_secondary);
    let dots = canvas(
        |_, _, _| {},
        move |area, (), window, _| {
            // A dot and the gap before it have the same width.
            let step = area.size.width / f32::from(CORNER_DOTS) / 2.0;
            let place = |index: u8| step * (f32::from(index) * 2.0 + 1.0);
            for row in 0..CORNER_DOTS {
                for column in (CORNER_DOTS - 1 - row)..CORNER_DOTS {
                    window.paint_quad(fill(Bounds::new(area.origin + point(place(column), place(row)), size(step, step)), color));
                }
            }
        },
    );
    div()
        .debug_selector(|| "exception-window-corner".to_owned())
        .absolute()
        .right_0()
        .bottom_0()
        .size(to_pixels(theme.metrics.exception_window_corner))
        .cursor_nwse_resize()
        .on_mouse_down(MouseButton::Left, context.listener(|this, event: &MouseDownEvent, _, press_context| this.begin_drag(event.position, press_context)))
        .child(dots.size_full())
}

/// Returns what follows the pointer anywhere while the corner is dragged. The window takes each size on the way by the command for it.
fn render_drag(context: &Context<'_, ExceptionWindow>) -> AnyElement {
    let dragged = context.entity().downgrade();
    pointer_capture(
        move |event, _, app| {
            let wanted = dragged.upgrade().and_then(|window| window.read(app).dragged_size(event.position));
            if let Some(size) = wanted {
                let [width, height] = [size.width, size.height].map(|length| f32::from(length).to_string());
                run(SET_SIZE, &CommandArguments::default().with("width", width).with("height", height), app);
            }
        },
        context.listener(|this, _, _, release_context| this.end_drag(release_context)),
    )
}

/// Runs `command` with `arguments`.
fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "the exception window");
}
