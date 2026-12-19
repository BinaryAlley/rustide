//! The [`TabListPopup`] type: the list of every open document, dropped down from the tab list button (DOCWELL-029
//! to DOCWELL-033).

use std::path::PathBuf;

use gpui::{
    AnyElement, BoxShadow, Context, ElementId, Entity, EventEmitter, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    ParentElement as _, Pixels, Point, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, anchored, deferred, div,
    point, prelude::FluentBuilder as _, px,
};
use rustide_theme::Theme;
use rustide_workspace::FileKind;

use crate::{
    ActiveTheme, DocumentWell, file_icon, icon,
    popup_layer::{PopupFocus, popup_backdrop},
    tab_color::TabColor,
    text_measure::text_width,
    to_color,
};

/// What the tab list tells its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TabListEvent {
    /// The list closed without a choice: Esc, or a press outside it.
    Dismissed,
    /// The document at this path was chosen.
    Chosen(PathBuf),
}

/// One row of the list, read from the document well.
#[derive(Debug, Clone)]
struct TabListRow {
    /// The document's path.
    path: PathBuf,
    /// The name shown: the file name, with "*" when there are unsaved changes.
    name: SharedString,
    /// The color of the document's tab, if it has one.
    color: Option<TabColor>,
}

/// The list of every open document, sorted by name, with the highlighted row. It holds the keyboard focus while open.
#[derive(Debug)]
pub(crate) struct TabListPopup {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The window position of the list's top left corner.
    origin: Point<Pixels>,
    /// The document whose row is highlighted: the active one at first, then the one under the pointer or the keys.
    highlighted: Option<PathBuf>,
    /// The list's own focus, and what held the focus before it opened.
    focus: PopupFocus,
    /// Keeps the list redrawn when the documents change.
    _subscription: Subscription,
}

impl EventEmitter<TabListEvent> for TabListPopup {}

impl TabListPopup {
    /// Creates the list of the documents in `documents`, its top left corner at `origin`, and gives it the focus.
    pub(crate) fn new(documents: Entity<DocumentWell>, origin: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let focus = PopupFocus::take(window, context);
        let highlighted = documents.read(context).active().map(|entry| entry.path().to_path_buf());
        let subscription = context.observe(&documents, |_, _, context| context.notify());
        Self { documents, origin, highlighted, focus, _subscription: subscription }
    }

    /// Returns the focus the list holds, and what held it before.
    pub(crate) const fn focus(&self) -> &PopupFocus {
        &self.focus
    }

    /// Returns the rows, sorted by name ignoring case (DOCWELL-031).
    fn rows(&self, app: &gpui::App) -> Vec<TabListRow> {
        self.documents
            .read(app)
            .tab_list_entries(app)
            .into_iter()
            .map(|tab| TabListRow { path: tab.entry.path().to_path_buf(), name: tab.entry.label(app), color: tab.color })
            .collect()
    }

    /// Handles a key while the list has the focus: Up and Down move the highlight, Enter chooses the highlighted row,
    /// Esc closes the list, and a letter moves the highlight to the next name starting with it (DOCWELL-032).
    fn key_down(&mut self, event: &KeyDownEvent, context: &mut Context<'_, Self>) {
        let rows = self.rows(context);
        let current = self.highlighted.as_ref().and_then(|path| rows.iter().position(|row| &row.path == path));
        let next = match event.keystroke.key.as_str() {
            "escape" => {
                context.emit(TabListEvent::Dismissed);
                return;
            }
            "enter" => {
                if let Some(path) = self.highlighted.clone() {
                    context.emit(TabListEvent::Chosen(path));
                }
                return;
            }
            "down" => current.map_or(0, |index| (index + 1).min(rows.len().saturating_sub(1))),
            "up" => current.map_or(0, |index| index.saturating_sub(1)),
            key => {
                let mut letters = key.chars();
                let (Some(letter), None) = (letters.next(), letters.next()) else { return };
                let start = current.map_or(0, |index| index + 1);
                let starts_with = |row: &&TabListRow| row.name.chars().next().is_some_and(|first| first.eq_ignore_ascii_case(&letter));
                let Some(found) = rows.iter().cycle().skip(start).take(rows.len()).find(starts_with) else { return };
                rows.iter().position(|row| row.path == found.path).unwrap_or(0)
            }
        };
        self.highlighted = rows.get(next).map(|row| row.path.clone());
        context.stop_propagation();
        context.notify();
    }

    /// Returns the row of `row`, the `index`-th of the list, with a stripe in the color of its tab, which fills the row when it is highlighted (DOCWELL-030,
    /// DOCWELL-032). Without a color it has no stripe, and highlighted it has the fill and the label of an active tab without one (DOCWELL-040).
    fn render_row(&self, index: usize, row: &TabListRow, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let is_highlighted = self.highlighted.as_ref() == Some(&row.path);
        let is_uncolored_highlight = is_highlighted && row.color.is_none();
        let stripe_color = row.color.map(|color| color.value(colors)).or_else(|| is_highlighted.then_some(colors.document_tab_uncolored_fill));
        let text_color = match (is_highlighted, row.color) {
            (false, _) => colors.document_tab_list_text,
            (true, Some(_)) => colors.document_tab_active_text,
            (true, None) => colors.document_tab_uncolored_text,
        };
        let glyph_left = metrics.document_tab_list_glyph_gap.get();
        let name_gap = metrics.document_tab_list_name_left.get()
            - metrics.document_tab_list_inset.get()
            - metrics.document_tab_stripe.get()
            - glyph_left
            - metrics.icon_size.get();
        let hovered_path = row.path.clone();
        let chosen_path = row.path.clone();
        let selector = format!("document-tab-list-row-{}", row.name.trim_end_matches('*'));
        let highlight_area = div()
            .flex()
            .flex_row()
            .flex_1()
            .h_full()
            .items_center()
            .mr(px(metrics.document_tab_list_inset.get()))
            .when_some(stripe_color.filter(|_| is_highlighted), |highlighted, fill| highlighted.bg(to_color(fill)))
            .when(is_uncolored_highlight, |highlighted| highlighted.font_weight(FontWeight(theme.fonts.active_document_tab_weight)))
            .text_color(to_color(text_color))
            .child(icon(file_icon(FileKind::of_path(&row.path)), window).ml(px(glyph_left)))
            .child(div().ml(px(name_gap - 1.0)).whitespace_nowrap().child(row.name.clone()));
        div()
            .id(ElementId::NamedInteger("document-tab-list-row".into(), u64::try_from(index).unwrap_or(u64::MAX)))
            .debug_selector(|| selector)
            .flex()
            .flex_row()
            .flex_none()
            .h(px(metrics.document_tab_list_row_height.get()))
            .child(div().w(px(metrics.document_tab_list_inset.get())).flex_none())
            .child(div().w(px(metrics.document_tab_stripe.get())).h_full().flex_none().when_some(stripe_color, |stripe, color| stripe.bg(to_color(color))))
            .child(highlight_area)
            .on_hover(context.listener(move |this, hovered: &bool, _, context| {
                if *hovered {
                    this.highlighted = Some(hovered_path.clone());
                    context.notify();
                }
            }))
            .on_click(context.listener(move |_, _, _, context| context.emit(TabListEvent::Chosen(chosen_path.clone()))))
            .into_any_element()
    }

    /// Returns the box holding the rows (DOCWELL-029): as wide as its longest name needs, and no taller than the room
    /// between its top and the window's bottom, scrolling when the rows need more.
    fn render_panel(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let rows = self.rows(context);
        let longest = rows.iter().map(|row| f32::from(text_width(window, theme, &row.name))).fold(0.0, f32::max);
        let width = metrics.document_tab_list_name_left.get() + longest + metrics.document_tab_list_trailing_space.get();
        let shadow = metrics.document_tab_list_shadow.get();
        let room = f32::from(window.viewport_size().height - self.origin.y) - shadow;
        let elements: Vec<AnyElement> = rows.iter().enumerate().map(|(index, row)| self.render_row(index, row, theme, window, context)).collect();
        div()
            .id("document-tab-list-panel")
            .debug_selector(|| "document-tab-list-panel".to_owned())
            .flex()
            .flex_col()
            .w(px(width.ceil()))
            .max_h(px(room.max(metrics.document_tab_list_row_height.get())))
            .overflow_y_scroll()
            .py(px(metrics.document_tab_list_inset.get()))
            .bg(to_color(colors.document_tab_list_fill))
            .border_1()
            .border_color(to_color(colors.document_tab_list_border))
            .shadow(vec![BoxShadow {
                color: to_color(colors.document_tab_list_shadow),
                offset: point(px(shadow / 2.0), px(shadow / 2.0)),
                blur_radius: px(shadow / 2.0),
                spread_radius: px(0.0),
                inset: false,
            }])
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, app| app.stop_propagation())
            .children(elements)
            .into_any_element()
    }
}

impl Render for TabListPopup {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let entity = context.entity().downgrade();
        let backdrop = popup_backdrop(window, move |_, _, app| {
            if entity.update(app, |_, popup_context| popup_context.emit(TabListEvent::Dismissed)).is_err() {
                tracing::debug!("the tab list closed before its backdrop was pressed");
            }
        });
        let panel = self.render_panel(&theme, window, context);
        div()
            .id("document-tab-list-popup")
            .track_focus(self.focus.handle())
            .on_key_down(context.listener(|this, event: &KeyDownEvent, _, key_context| this.key_down(event, key_context)))
            .child(backdrop)
            .child(deferred(anchored().position(self.origin).child(panel)).with_priority(2))
    }
}
