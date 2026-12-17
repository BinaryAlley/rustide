//! The [`DocumentTab`] type: one tab of the document tab strip, measured and drawn (DOCWELL-005 to DOCWELL-011,
//! DOCWELL-024).

use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    AnyElement, App, Bounds, Div, FontWeight, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, prelude::FluentBuilder as _, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;

use crate::{
    CLOSE_DOCUMENT, CommandDispatcher, DocumentEntry, PIN_TAB, TooltipView, icon, middle_ellipsis::shorten_in_middle, text_measure::text_width_in_weight,
    to_color,
};

/// What pressing a tab does: it gets the tab's path and where the pointer is.
pub(crate) type TabPress = Rc<dyn Fn(&Path, Point<Pixels>, &mut Window, &mut App)>;

/// Where each drawn tab is in the window, by its document's path.
pub(crate) type TabBounds = Rc<RefCell<HashMap<PathBuf, Bounds<Pixels>>>>;

/// How a document tab is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TabState {
    /// The document is the active one.
    pub is_active: bool,
    /// The document has unsaved changes.
    pub is_dirty: bool,
    /// The tab is pinned.
    pub is_pinned: bool,
}

/// One document tab, with its label shortened to fit and its width measured.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DocumentTab {
    /// The document's path.
    path: PathBuf,
    /// The document's file name.
    title: SharedString,
    /// The label drawn: the name with "*" when there are unsaved changes, shortened in the middle when too long.
    label: String,
    /// The tab's width, in logical pixels.
    width: f32,
    /// How the tab is drawn.
    state: TabState,
}

impl DocumentTab {
    /// Measures the tab of `entry` in `state`: the label in the bold weight for the active tab, in the regular weight
    /// otherwise (DOCWELL-008, DOCWELL-024), then the room for the label, the two buttons and the padding.
    pub(crate) fn measure(entry: &DocumentEntry, state: TabState, theme: &Theme, window: &Window, app: &App) -> Self {
        let metrics = &theme.metrics;
        let title = entry.title(app);
        let marked = if state.is_dirty { format!("{title}*") } else { title.to_string() };
        let weight = if state.is_active { FontWeight(theme.fonts.active_document_tab_weight) } else { FontWeight::NORMAL };
        let measure = |text: &str| f32::from(text_width_in_weight(window, theme, text, weight));
        let label = shorten_in_middle(&marked, metrics.document_tab_max_label.get(), measure);
        let button_gap = metrics.document_tab_button_gap.get();
        let width = metrics.document_tab_label_inset.get()
            + measure(&label)
            + 3.0 * button_gap
            + 2.0 * metrics.icon_size.get()
            + metrics.document_tab_end_padding.get();
        Self { path: entry.path().to_path_buf(), title, label, width: width.ceil(), state }
    }

    /// Returns the document's path.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the tab's width, in logical pixels.
    pub(crate) const fn width(&self) -> f32 {
        self.width
    }

    /// Returns how the tab is drawn.
    pub(crate) const fn state(&self) -> TabState {
        self.state
    }

    /// Returns the tab, `height` tall: the active tab is filled with the tab color and shows its pin and close
    /// buttons; an inactive tab is a stripe in the tab color and a dark fill. Pressing it calls `on_press`, and where it
    /// is drawn goes into `drawn`.
    pub(crate) fn render(&self, height: f32, theme: &Theme, window: &Window, on_press: &TabPress, drawn: &TabBounds) -> AnyElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let path_text = self.path.to_string_lossy().into_owned();
        let tab_selector = format!("document-tab-{}", self.title);
        let press_path = self.path.clone();
        let press = Rc::clone(on_press);
        let middle_path = path_text.clone();
        let recorded_path = self.path.clone();
        let bounds_by_path = Rc::clone(drawn);
        let recorder =
            canvas(move |bounds, _, _| bounds_by_path.borrow_mut().insert(recorded_path, bounds), |_, _, _, _| {}).absolute().top_0().left_0().size_full();
        let tab = div()
            .id(SharedString::from(format!("document-tab-{path_text}")))
            .debug_selector(|| tab_selector)
            .relative()
            .flex()
            .flex_row()
            .flex_none()
            .w(px(self.width))
            .h(px(height))
            .child(recorder)
            .tooltip(TooltipView::builder(path_text.clone()))
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, pressed_window, app| press(&press_path, event.position, pressed_window, app))
            .on_mouse_up(MouseButton::Middle, move |_, _, app| run_with_path(CLOSE_DOCUMENT, &middle_path, app));
        let content = self.render_content(&path_text, theme, window);
        let label_inset = metrics.document_tab_label_inset.get();
        if self.state.is_active {
            return tab
                .bg(to_color(colors.document_tab))
                .text_color(to_color(colors.document_tab_active_text))
                .pl(px(label_inset))
                .child(content)
                .into_any_element();
        }
        let stripe = metrics.document_tab_stripe.get();
        let fill_height = metrics.document_tab_height.get() - metrics.document_tab_line.get() - 1.0;
        tab.child(div().w(px(stripe)).h_full().flex_none().bg(to_color(colors.document_tab)))
            .child(div().w(px(1.0)).flex_none())
            .child(
                div()
                    .flex_1()
                    .mt(px(1.0))
                    .h(px(fill_height))
                    .bg(to_color(colors.document_tab_inactive))
                    .text_color(to_color(colors.document_tab_inactive_text))
                    .pl(px(label_inset - stripe - 1.0))
                    .child(content),
            )
            .into_any_element()
    }

    /// Returns the tab's label followed by its pin and close buttons, which only the active tab shows (DOCWELL-005,
    /// DOCWELL-006, DOCWELL-010, DOCWELL-011).
    fn render_content(&self, path_text: &str, theme: &Theme, window: &Window) -> Div {
        let metrics = &theme.metrics;
        let is_active = self.state.is_active;
        let pin_path = path_text.to_owned();
        let close_path = path_text.to_owned();
        let close_selector = format!("document-tab-close-{}", self.title);
        let pin_selector = format!("document-tab-pin-{}", self.title);
        let button = |id: &'static str, selector: String, glyph: &'static str, tooltip: &'static str| {
            div()
                .id(id)
                .debug_selector(|| selector)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .when(!is_active, gpui::Styled::invisible)
                .child(icon(glyph, window))
                .tooltip(TooltipView::builder(tooltip))
                .on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
        };
        div()
            .flex()
            .flex_1()
            .flex_row()
            .items_center()
            .h_full()
            .pr(px(metrics.document_tab_end_padding.get()))
            .gap(px(metrics.document_tab_button_gap.get()))
            .child(
                div()
                    .flex_1()
                    .whitespace_nowrap()
                    .pr(px(metrics.document_tab_button_gap.get()))
                    .when(is_active, |active| active.font_weight(FontWeight(theme.fonts.active_document_tab_weight)))
                    .child(self.label.clone()),
            )
            .child(button("document-tab-pin", pin_selector, "pin", "Pin Tab").on_click(move |_, _, app| run_with_path(PIN_TAB, &pin_path, app)))
            .child(button("document-tab-close", close_selector, "close", "Close").on_click(move |_, _, app| run_with_path(CLOSE_DOCUMENT, &close_path, app)))
    }
}

/// Runs `command` with `path` as its `path` argument, as a click on a tab does.
pub(crate) fn run_with_path(command: CommandId, path: &str, app: &mut App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default().with("path", path), app);
    tracing::debug!(%command, ?outcome, "document tab used");
}
