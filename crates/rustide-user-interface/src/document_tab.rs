//! The [`DocumentTab`] type: one tab of the document tab strip, as it is drawn (DOCWELL-005 to DOCWELL-011, DOCWELL-024,
//! DOCWELL-040).

use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    AnyElement, App, Bounds, Div, FontWeight, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, prelude::FluentBuilder as _, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;

use crate::{
    CLOSE_DOCUMENT, CommandDispatcher, DOCK_DOCUMENT, FLOAT_DOCUMENT, KEEP_TAB_OPEN, PIN_TAB, TooltipMemory, icon, pin::Pin, tab_color::TabColor,
    tab_measurer::TabMeasure, to_color,
};

/// How a tab is placed in its row, and what follows it there.
pub(crate) struct TabPlace<'a> {
    /// How tall the tab is.
    pub(crate) height: f32,
    /// What pressing it does.
    pub(crate) on_press: &'a TabPress,
    /// What pressing it with the right button does: its context menu opens (DOCWELL-057).
    pub(crate) on_menu: &'a TabPress,
    /// Where it is drawn goes in here.
    pub(crate) drawn: &'a TabBounds,
    /// Whether the user works in a tool window: the active tab shows no buttons then (DOCWELL-010).
    pub(crate) is_tool_window_in_use: bool,
    /// Whether the row is that of a floating document (DOCWELL-068).
    pub(crate) is_floating: bool,
}

/// What pressing a tab does: it gets the tab's path and where the pointer is.
pub(crate) type TabPress = Rc<dyn Fn(&Path, Point<Pixels>, &mut Window, &mut App)>;

/// Where each drawn tab is in the window, by its document's path.
pub(crate) type TabBounds = Rc<RefCell<HashMap<PathBuf, Bounds<Pixels>>>>;

/// How a document tab is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TabState {
    /// The document is the active one.
    pub is_active: bool,
    /// The tab is pinned.
    pub is_pinned: bool,
    /// The document is the preview (DOCWELL-023).
    pub is_preview: bool,
    /// The tab's color, if it has one.
    pub color: Option<TabColor>,
}

/// One document tab, with its label and its width measured.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DocumentTab {
    /// The document's path.
    path: PathBuf,
    /// The document's file name.
    title: SharedString,
    /// What its tooltip says.
    tooltip: SharedString,
    /// Its label, its width and which buttons it has room for.
    measure: TabMeasure,
    /// How the tab is drawn.
    state: TabState,
}

impl DocumentTab {
    /// Creates the tab of the document called `title` at `path`, with what its tooltip says.
    pub(crate) const fn new(path: PathBuf, title: SharedString, tooltip: SharedString, measure: TabMeasure, state: TabState) -> Self {
        Self { path, title, tooltip, measure, state }
    }

    /// Returns the document's path.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the tab's width, in logical pixels.
    pub(crate) const fn width(&self) -> f32 {
        self.measure.width
    }

    /// Returns how the tab is drawn.
    pub(crate) const fn state(&self) -> TabState {
        self.state
    }

    /// Returns the tab at `place`: the active tab is filled with the tab color; an inactive tab is a stripe in the tab color and a dark fill. Without a color,
    /// the active tab has a gray fill under a line in the accent color, and an inactive one has no stripe; nothing in them moves (DOCWELL-040). A press on it
    /// keeps its tooltip away.
    pub(crate) fn render(&self, place: &TabPlace<'_>, theme: &Theme, window: &mut Window, app: &mut App) -> AnyElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let path_text = self.path.to_string_lossy().into_owned();
        let tab_selector = format!("document-tab-{}", self.title);
        let press_path = self.path.clone();
        let press = Rc::clone(place.on_press);
        let (is_preview, is_floating) = (self.state.is_preview, place.is_floating);
        let menu_path = self.path.clone();
        let open_menu = Rc::clone(place.on_menu);
        let middle_path = path_text.clone();
        let recorded_path = self.path.clone();
        let bounds_by_path = Rc::clone(place.drawn);
        let recorder =
            canvas(move |bounds, _, _| bounds_by_path.borrow_mut().insert(recorded_path, bounds), |_, _, _, _| {}).absolute().top_0().left_0().size_full();
        let tab = div()
            .id(SharedString::from(format!("document-tab-{path_text}")))
            .debug_selector(|| tab_selector)
            .group(Self::hover_group(&path_text))
            .relative()
            .flex()
            .flex_row()
            .flex_none()
            .w(px(self.measure.width))
            .h(px(place.height))
            .child(recorder)
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, pressed_window, press_app| {
                press(&press_path, event.position, pressed_window, press_app);
                if event.click_count == 2
                    && let Some(command) = double_click_command(is_preview, is_floating, event.modifiers.control)
                {
                    run_with_path(command, &press_path.to_string_lossy(), press_app);
                }
            })
            .on_mouse_down(MouseButton::Right, move |event: &MouseDownEvent, pressed_window, press_app| {
                open_menu(&menu_path, event.position, pressed_window, press_app);
            })
            .on_mouse_up(MouseButton::Middle, move |_, _, release_app| run_with_path(CLOSE_DOCUMENT, &middle_path, release_app));
        let content = self.render_content(&path_text, place, theme, window, app);
        let tooltip = self.tooltip.clone();
        // The tab remembers a press too, so that its own tooltip does not take the place of that of the button that was pressed.
        let tab = TooltipMemory::attach(tab, &format!("document-tab-{path_text}"), move |_| tooltip.clone(), false, window, app);
        let label_inset = metrics.document_tab_label_inset.get();
        if self.state.is_active {
            let (fill, text) = self.state.color.map_or((colors.document_tab_uncolored_fill, colors.document_tab_uncolored_text), |color| {
                (color.value(colors), colors.document_tab_active_text)
            });
            let line = div().absolute().top_0().left_0().right_0().h(px(metrics.document_tab_line.get())).bg(to_color(colors.accent));
            return tab
                .bg(to_color(fill))
                .text_color(to_color(text))
                .pl(px(label_inset))
                .child(content)
                .children(self.state.color.is_none().then_some(line))
                .into_any_element();
        }
        let stripe = self.state.color.map(|color| div().w(px(metrics.document_tab_stripe.get())).h_full().flex_none().bg(to_color(color.value(colors))));
        tab.children(stripe.map(|colored| colored.mr(px(1.0)))).child(self.render_inactive_fill(&path_text, theme).child(content)).into_any_element()
    }

    /// Returns the fill of an inactive tab, which with its label is lighter while the pointer is over the tab (DOCWELL-006).
    fn render_inactive_fill(&self, path_text: &str, theme: &Theme) -> Stateful<Div> {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let (pointed_fill, pointed_text) = (to_color(colors.highlight_fill), to_color(colors.text_primary));
        // Without a color the fill starts at the tab's edge, where the stripe would be.
        let before_fill = if self.state.color.is_some() { metrics.document_tab_stripe.get() + 1.0 } else { 0.0 };
        div()
            .id("document-tab-fill")
            .flex_1()
            .min_w_0()
            .mt(px(1.0))
            .h(px(metrics.document_tab_height.get() - metrics.document_tab_line.get() - 1.0))
            .bg(to_color(colors.document_tab_inactive))
            .text_color(to_color(colors.document_tab_inactive_text))
            .group_hover(Self::hover_group(path_text), move |pointed| pointed.bg(pointed_fill).text_color(pointed_text))
            .pl(px(metrics.document_tab_label_inset.get() - before_fill))
    }

    /// Returns the name of what changes together while the pointer is over the tab of the document at `path_text`.
    fn hover_group(path_text: &str) -> SharedString {
        SharedString::from(format!("document-tab-{path_text}"))
    }

    /// Returns the tab's label followed by the room for its pin and close buttons (DOCWELL-005, DOCWELL-006). The active tab shows them while the user works in
    /// the document, any tab while the pointer is over it, and a pinned tab always shows its pin (DOCWELL-010, DOCWELL-011). A tab too narrow for both has no
    /// pin button (DOCWELL-008). The preview has the button that keeps it in the place of the pin, and always shows both (DOCWELL-023).
    fn render_content(&self, path_text: &str, place: &TabPlace<'_>, theme: &Theme, window: &mut Window, app: &mut App) -> Div {
        let metrics = &theme.metrics;
        let is_active = self.state.is_active;
        let are_buttons_shown = self.state.is_preview || (is_active && !place.is_tool_window_in_use);
        let is_pin_shown = are_buttons_shown || self.state.is_pinned;
        let pin_path = path_text.to_owned();
        let close_path = path_text.to_owned();
        let close_selector = format!("document-tab-close-{}", self.title);
        let pin_selector = format!("document-tab-pin-{}", self.title);
        let mut button = |id: &'static str, selector: String, is_shown: bool, glyph: &'static str, tooltip: &'static str| {
            let shown_selector = format!("{selector}-shown");
            let element = div()
                .id(id)
                .debug_selector(|| selector)
                .relative()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .when(!is_shown, |hidden| hidden.invisible().group_hover(Self::hover_group(path_text), gpui::Styled::visible))
                .child(div().debug_selector(|| shown_selector).child(icon(glyph, window)))
                .on_mouse_down(MouseButton::Left, |_, _, press_app| press_app.stop_propagation());
            TooltipMemory::attach(element, &format!("{id}-{path_text}"), move |_| tooltip.into(), false, window, app)
        };
        let first = if self.state.is_preview {
            button("document-tab-keep", format!("document-tab-keep-{}", self.title), true, "keep-tab-open", "Keep Tab Open (Ctrl+Alt+Home)")
                .on_click(move |_, _, click_app| run_with_path(KEEP_TAB_OPEN, &pin_path, click_app))
        } else {
            let pin_icon = Pin::of(self.state.is_pinned).icon_name();
            let pin_tooltip = if self.state.is_pinned { "Unpin Tab" } else { "Pin Tab" };
            button("document-tab-pin", pin_selector, is_pin_shown, pin_icon, pin_tooltip)
                .on_click(move |_, _, click_app| run_with_path(PIN_TAB, &pin_path, click_app))
        };
        let close = button("document-tab-close", close_selector, are_buttons_shown, "close", "Close")
            .on_click(move |_, _, click_app| run_with_path(CLOSE_DOCUMENT, &close_path, click_app));
        div()
            .flex()
            .flex_1()
            .flex_row()
            .items_center()
            .min_w_0()
            .h_full()
            .pr(px(metrics.document_tab_end_padding.get()))
            .gap(px(metrics.document_tab_button_gap.get()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .pr(px(metrics.document_tab_button_gap.get()))
                    .when(is_active, |active| active.font_weight(FontWeight(theme.fonts.active_document_tab_weight)))
                    .child(self.measure.label.clone()),
            )
            .children(self.measure.has_pin_button.then_some(first))
            .child(close)
    }
}

/// Returns what a double click on a tab does, with Ctrl when `is_control_held`: it floats the document, with Ctrl it also docks a floating one, and it keeps
/// the preview (DOCWELL-051, DOCWELL-071).
const fn double_click_command(is_preview: bool, is_floating: bool, is_control_held: bool) -> Option<CommandId> {
    match (is_floating, is_control_held) {
        (true, true) => Some(DOCK_DOCUMENT),
        (true, false) => None,
        (false, false) if is_preview => Some(KEEP_TAB_OPEN),
        (false, _) => Some(FLOAT_DOCUMENT),
    }
}

/// Runs `command` with `path` as its `path` argument, as a click on a tab does.
pub(crate) fn run_with_path(command: CommandId, path: &str, app: &mut App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default().with("path", path), app);
    tracing::debug!(%command, ?outcome, "document tab used");
}
