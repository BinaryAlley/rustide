//! The [`DocumentWellView`] type: the document tabs and, under them, the active document.

use std::{fmt, path::Path};

use gpui::{
    AnyElement, Context, Div, Entity, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;

use crate::{
    ACTIVATE_DOCUMENT, ActiveTheme, CLOSE_DOCUMENT, CommandDispatcher, DocumentWell, DocumentWellEvent, PIN_TAB, TooltipView, icon,
    middle_ellipsis::shorten_in_middle, text_measure::text_width, to_color,
};

/// The button at the right end of the tab strip that lists every open document (DOCWELL-015, DOCWELL-016).
const TAB_LIST: CommandId = CommandId::new("window.tab-list");
/// The gear at the right end of the tab strip, which opens the tab well's options (DOCWELL-015, DOCWELL-018).
const TAB_WELL_OPTIONS: CommandId = CommandId::new("window.tab-well-options");

/// The document well as drawn: a strip of tabs, one for each open document, and the active document under it.
pub struct DocumentWellView {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The subscriptions that keep the view up to date.
    _subscriptions: Vec<Subscription>,
}

impl fmt::Debug for DocumentWellView {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("DocumentWellView").finish_non_exhaustive()
    }
}

impl DocumentWellView {
    /// Creates the view of `documents`; a document that becomes active takes the focus.
    pub fn new(documents: Entity<DocumentWell>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = vec![
            context.observe(&documents, |_, _, context| context.notify()),
            context.subscribe_in(&documents, window, |this, _, event: &DocumentWellEvent, window, context| {
                let DocumentWellEvent::Activated(path) = event;
                if let Some(entry) = this.documents.read(context).find(path) {
                    let handle = entry.focus_handle().clone();
                    window.focus(&handle, context);
                }
            }),
        ];
        Self { documents, _subscriptions: subscriptions }
    }

    /// Returns the tab of the document at `path` (DOCWELL-005 to DOCWELL-011): the active tab is filled with the tab
    /// color and shows its pin and close buttons; an inactive tab is a stripe in the tab color and a dark fill.
    fn render_tab(path: &Path, title: &SharedString, state: TabState, theme: &Theme, window: &Window) -> AnyElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let path_text = path.to_string_lossy().into_owned();
        let activate_path = path_text.clone();
        let middle_path = path_text.clone();
        let tab_selector = format!("document-tab-{title}");
        let marked = if state.is_dirty { format!("{title}*") } else { title.to_string() };
        let label = shorten_in_middle(&marked, metrics.document_tab_max_label.get(), |text| f32::from(text_width(window, theme, text)));
        let strip_height = metrics.document_tab_height.get();
        let inactive_height = strip_height - metrics.document_tab_line.get() - 1.0;
        let content = Self::render_tab_content(label, &path_text, title, state.is_active, theme, window);
        let tab = div()
            .id(SharedString::from(format!("document-tab-{path_text}")))
            .debug_selector(|| tab_selector)
            .flex()
            .flex_row()
            .flex_none()
            .tooltip(TooltipView::builder(path_text))
            .on_click(move |_, _, app| run_with_path(ACTIVATE_DOCUMENT, &activate_path, app))
            .on_mouse_up(MouseButton::Middle, move |_, _, app| run_with_path(CLOSE_DOCUMENT, &middle_path, app));
        let label_inset = metrics.document_tab_label_inset.get();
        if state.is_active {
            tab.h(px(strip_height))
                .bg(to_color(colors.document_tab))
                .text_color(to_color(colors.document_tab_active_text))
                .pl(px(label_inset))
                .child(content)
                .into_any_element()
        } else {
            let stripe = metrics.document_tab_stripe.get();
            tab.h(px(strip_height))
                .child(div().w(px(stripe)).h_full().flex_none().bg(to_color(colors.document_tab)))
                .child(div().w(px(1.0)).flex_none())
                .child(
                    div()
                        .mt(px(1.0))
                        .h(px(inactive_height))
                        .bg(to_color(colors.document_tab_inactive))
                        .text_color(to_color(colors.document_tab_inactive_text))
                        .pl(px(label_inset - stripe - 1.0))
                        .child(content),
                )
                .into_any_element()
        }
    }

    /// Returns a tab's label followed by its pin and close buttons, which only the active tab shows (DOCWELL-005,
    /// DOCWELL-006, DOCWELL-010, DOCWELL-011).
    fn render_tab_content(label: String, path_text: &str, title: &SharedString, is_active: bool, theme: &Theme, window: &Window) -> Div {
        let metrics = &theme.metrics;
        let pin_path = path_text.to_owned();
        let close_path = path_text.to_owned();
        let close_selector = format!("document-tab-close-{title}");
        let pin_selector = format!("document-tab-pin-{title}");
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
            .flex_row()
            .items_center()
            .h_full()
            .pr(px(metrics.document_tab_end_padding.get()))
            .gap(px(metrics.document_tab_button_gap.get()))
            .child(div().whitespace_nowrap().pr(px(metrics.document_tab_button_gap.get())).child(label))
            .child(button("document-tab-pin", pin_selector, "pin", "Pin Tab").on_click(move |_, _, app| run_with_path(PIN_TAB, &pin_path, app)))
            .child(button("document-tab-close", close_selector, "close", "Close").on_click(move |_, _, app| run_with_path(CLOSE_DOCUMENT, &close_path, app)))
    }
}

/// How a document tab is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TabState {
    /// The document is the active one.
    is_active: bool,
    /// The document has unsaved changes.
    is_dirty: bool,
    /// The tab is pinned.
    is_pinned: bool,
}

/// Runs `command` with `path` as its `path` argument, as a click on a tab does.
fn run_with_path(command: CommandId, path: &str, app: &mut gpui::App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default().with("path", path), app);
    tracing::debug!(%command, ?outcome, "document tab used");
}

impl Render for DocumentWellView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let well = self.documents.read(context);
        let active_path = well.active().map(|entry| entry.path().to_path_buf());
        let tabs: Vec<AnyElement> = well
            .documents()
            .into_iter()
            .map(|entry| {
                let state = TabState {
                    is_active: active_path.as_deref() == Some(entry.path()),
                    is_dirty: entry.is_dirty(context),
                    is_pinned: well.is_pinned(entry.path()),
                };
                Self::render_tab(entry.path(), &entry.title(context), state, &theme, window)
            })
            .collect();
        let active_view = well.active().map(|entry| entry.view().clone());
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let has_documents = active_view.is_some();
        let end_button = |id: &'static str, command: CommandId, glyph: &'static str, tooltip: &'static str| {
            div()
                .id(id)
                .debug_selector(|| id.to_owned())
                .flex()
                .flex_none()
                .items_center()
                .child(icon(glyph, window))
                .tooltip(TooltipView::builder(tooltip))
                .on_click(move |_, _, app| {
                    let outcome = CommandDispatcher::run(command, &CommandArguments::default(), app);
                    tracing::debug!(?outcome, %command, "a button at the end of the tab strip was clicked");
                })
        };
        let end_buttons = div()
            .flex()
            .flex_row()
            .flex_none()
            .pr(px(1.0))
            .gap(px(metrics.document_tab_button_gap.get()))
            .child(end_button("document-tab-list", TAB_LIST, "dropdown-arrow", "Tab List"))
            .child(end_button("document-tab-well-options", TAB_WELL_OPTIONS, "gear", "Tab Well Options"));
        let strip = div()
            .flex()
            .flex_row()
            .flex_none()
            .h(px(metrics.document_tab_height.get()))
            .pl(px(1.0))
            .gap(px(metrics.document_tab_gap.get()))
            .overflow_hidden()
            .children(tabs)
            .child(div().flex_1())
            .when(has_documents, |strip| strip.child(end_buttons));
        let line = div().flex_none().h(px(metrics.document_tab_line.get())).when(has_documents, |line| line.bg(to_color(colors.document_tab)));
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(to_color(colors.frame_background))
            .child(div().relative().flex_none().child(strip).child(line.absolute().bottom_0().left_0().right_0()))
            .child(div().flex_1().min_h_0().border_1().border_t_0().border_color(to_color(colors.document_well_border)).children(active_view))
    }
}
