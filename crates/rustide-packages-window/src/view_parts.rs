//! The small parts of which the NuGet window is drawn: links, icons that can be pressed and check boxes. Each runs a command.

use gpui::{
    AnyElement, App, ClickEvent, FocusHandle, FontWeight, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, relative,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, TooltipView, WebPages, check_box, icon, to_color, to_pixels};

use crate::{harmless_text::harmless_line, packages_view_commands::OPEN_LINK};

/// A command with what it is run with.
pub(crate) type Action = (CommandId, CommandArguments);

/// Runs `command` with `arguments`, as every part of the window does.
pub(crate) fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "NuGet window");
}

/// Returns arguments with one value.
pub(crate) fn with_argument(name: &str, value: &str) -> CommandArguments {
    CommandArguments::default().with(name, value)
}

/// Returns a handler of clicks that runs `action`. The click does nothing else, such as selecting the row below.
pub(crate) fn on_click((command, arguments): Action) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, app| {
        app.stop_propagation();
        run(command, &arguments, app);
    }
}

/// Returns `text` in bold.
pub(crate) fn bold(text: impl Into<SharedString>) -> gpui::Div {
    div().min_w_0().truncate().font_weight(FontWeight::BOLD).child(text.into())
}

/// Returns `text` as a link that runs `action` and tells `tooltip` when the pointer rests on it.
pub(crate) fn action_link(name: impl Into<SharedString>, text: &str, tooltip: &str, action: Action, app: &App) -> AnyElement {
    let name = name.into();
    let selector = name.to_string();
    let color = to_color(ActiveTheme::of(app).colors.link_text);
    div()
        .id(name)
        .debug_selector(move || selector)
        .min_w_0()
        .truncate()
        .text_color(color)
        .cursor_pointer()
        .hover(|style| style.underline())
        .tooltip(TooltipView::builder(harmless_line(tooltip)))
        .on_click(on_click(action))
        .child(harmless_line(text))
        .into_any_element()
}

/// Returns `text` as a link to the page at `address`, or as plain text when that is no whole address of a page (NUGET-080).
pub(crate) fn web_link(name: impl Into<SharedString>, text: &str, address: Option<&str>, app: &App) -> AnyElement {
    match address.filter(|address| WebPages::is_address(address)) {
        Some(address) => action_link(name, text, address, (OPEN_LINK, with_argument("address", address)), app),
        None => div().min_w_0().truncate().child(harmless_line(text)).into_any_element(),
    }
}

/// Returns the icon `picture` as a button that runs `action`. It is under the not-implemented wash while its command does nothing (AGENTS.md rule 30).
pub(crate) fn icon_button(
    name: impl Into<SharedString>,
    (picture, tooltip): (&'static str, impl Into<SharedString>),
    action: Action,
    window: &Window,
    app: &App,
) -> AnyElement {
    let is_implemented = CommandDispatcher::is_implemented(app, action.0);
    icon_button_when(name, (picture, tooltip), is_implemented, on_click(action), window, app)
}

/// Returns the icon `picture` as a button that calls `press`, under the not-implemented wash unless it `is_implemented`.
pub(crate) fn icon_button_when(
    name: impl Into<SharedString>,
    (picture, tooltip): (&'static str, impl Into<SharedString>),
    is_implemented: bool,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &Window,
    app: &App,
) -> AnyElement {
    let name = name.into();
    let selector = name.to_string();
    let theme = ActiveTheme::of(app);
    let wash = to_color(theme.colors.not_implemented_icon_wash);
    let hover_fill = to_color(theme.colors.search_box_hover_fill);
    div()
        .id(name.clone())
        .debug_selector(move || selector)
        .relative()
        .flex_none()
        .size(to_pixels(theme.metrics.icon_size))
        .hover(move |style| style.bg(hover_fill))
        .tooltip(TooltipView::builder(tooltip))
        .on_click(press)
        .child(icon(picture, window))
        .when(!is_implemented, |button| button.child(div().debug_selector(move || format!("{name}-not-implemented")).absolute().inset_0().bg(wash)))
        .into_any_element()
}

/// Returns a check box with `label` that runs `action`. The label is red while the command does nothing.
pub(crate) fn labelled_check_box(name: &'static str, (label, is_checked): (&'static str, bool), action: Action, window: &Window, app: &App) -> AnyElement {
    let theme = ActiveTheme::of(app);
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let color = if CommandDispatcher::is_implemented(app, action.0) { colors.text_primary } else { colors.not_implemented_text };
    div()
        .id(name)
        .group(name)
        .debug_selector(|| name.to_owned())
        .flex_none()
        .flex()
        .items_center()
        .gap(to_pixels(metrics.packages_control_gap))
        .text_color(to_color(color))
        .on_click(on_click(action))
        .child(check_box(is_checked, name, (metrics.check_box_width, metrics.check_box_height), window, app))
        .child(label)
        .into_any_element()
}

/// Returns one of the buttons Install, Update and Uninstall (NUGET-021).
pub(crate) fn change_button(
    (label, selector): (&'static str, &'static str),
    (command, arguments): Action,
    is_enabled: bool,
    focus: &FocusHandle,
    app: &App,
) -> AnyElement {
    let metrics = &ActiveTheme::of(app).metrics;
    let button = DialogButton::new(label.into(), command, arguments, DialogButtonRole::Plain, focus.clone())
        .with_size(metrics.packages_button_width, metrics.packages_button_height)
        .with_selector(selector)
        .enabled_when(is_enabled);
    div().flex_none().child(button).into_any_element()
}

/// Returns a line across the whole width.
pub(crate) fn line(app: &App) -> gpui::Div {
    div().flex_none().w(relative(1.0)).h_px().bg(to_color(ActiveTheme::of(app).colors.packages_line))
}
