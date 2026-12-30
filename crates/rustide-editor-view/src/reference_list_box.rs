//! The [`ReferenceListBox`] view: the box over the text with the references of a declaration (REFHINT-050, REFHINT-053 to REFHINT-057).

use std::mem;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, ColumnListLook, ColumnListPointerEvent, CommandDispatcher, ListRows as _, PopupFocus, PopupKeyboard, PressBeside,
    SelectionChange, TooltipView, icon_of_size, progress_line, to_color, to_pixels,
};

use crate::{
    code_around_box::{CodeAroundBox, ShowsCodeAround},
    editor_geometry::to_float,
    hint_box_frame::{BORDER, HintBoxFrame, HintBoxNames, HintPlace},
    reference_list::{CLOSE, MOVE_TO_WINDOW},
    symbol_result_arrangement::SymbolResultGroup,
    symbol_results::SymbolResults,
    symbol_results_columns::file_content,
    symbol_results_commands::{COLLAPSE_ALL, OPEN_RESULT, SELECT_RESULT, TOGGLE_GROUP},
    symbol_results_rows::{SymbolResultKey, SymbolResultRowRef, SymbolResultsRows},
    symbol_results_window::run_later,
};

/// How many rows show at most (REFHINT-053).
const MOST_ROWS: usize = 7;

/// What the box is called.
const NAMES: HintBoxNames = HintBoxNames { panel: "reference-list", popup: "reference-list-popup", close: CLOSE };

/// Returns how high the box for `row_count` rows is (REFHINT-053).
pub(crate) fn list_height(row_count: usize, theme: &Theme) -> Pixels {
    let metrics = &theme.metrics;
    let rows = metrics.reference_list_row_height.get() * to_float(row_count.clamp(1, MOST_ROWS));
    px(rows + metrics.reference_list_padding.get() + metrics.reference_list_footer_height.get() + 2.0 * BORDER)
}

/// The box with the list of references of a declaration. It has the keyboard while it is open. What the user does in it runs the commands for the results,
/// which act on its list as long as it is there.
#[derive(Debug)]
pub(crate) struct ReferenceListBox {
    /// The list.
    results: Entity<SymbolResults>,
    /// The list control.
    list: Entity<ColumnList<SymbolResultsRows>>,
    /// The box around it, and its keyboard.
    frame: HintBoxFrame,
    /// The row that was selected last when the list was refreshed, to show it once another is.
    current: Option<SymbolResultKey>,
    /// The lines around the place under the pointer (FINDREF-011).
    code_box: Option<CodeAroundBox>,
    /// The subscriptions to the results and the list control.
    _subscriptions: Vec<Subscription>,
}

impl ShowsCodeAround for ReferenceListBox {
    fn code_box(&mut self) -> &mut Option<CodeAroundBox> {
        &mut self.code_box
    }
}

impl ReferenceListBox {
    /// Creates the box of `results` for the hint at `place`, and gives it the keyboard when `keyboard` says so. A press beside it closes it and goes on to
    /// `press_beside`.
    pub(crate) fn new(
        results: &Entity<SymbolResults>,
        place: HintPlace,
        (keyboard, press_beside): (PopupKeyboard, PressBeside),
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let frame = HintBoxFrame::new(NAMES, place, (keyboard, press_beside), window, context);
        let theme = ActiveTheme::of(context);
        let (rows, reading, list_focus) = (results.read(context).rows(), results.clone(), frame.focus().handle().clone());
        let list = context.new(|list_context| {
            let created = ColumnList::new("reference-list", file_content(), rows, move |app| reading.read(app).selection(), list_focus);
            let mut list = created.with_row_height(theme.metrics.reference_list_row_height).with_background(theme.colors.reference_list_fill);
            list.set_content(file_content(), ColumnListLook::Rows, list_context);
            list.with_hovered_rows().with_fold_clicks()
        });
        let subscriptions = vec![
            context.observe(results, |this, _, results_context| this.refresh(results_context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<SymbolResultKey>, list_context| this.handle_list_event(*event, list_context)),
            context.subscribe(&list, |this, _, event: &ColumnListPointerEvent<SymbolResultKey>, list_context| match event {
                ColumnListPointerEvent::ExpanderClicked(key) => this.toggle(*key, list_context),
                ColumnListPointerEvent::RowHovered(key) => this.show_code_around(*key, list_context),
                // The list has none of these.
                ColumnListPointerEvent::LinkClicked { .. }
                | ColumnListPointerEvent::ButtonClicked { .. }
                | ColumnListPointerEvent::SortingAdded(_)
                | ColumnListPointerEvent::CellOpened { .. }
                | ColumnListPointerEvent::RowDropped { .. } => {}
            }),
        ];
        let mut created = Self { results: results.clone(), list, frame, current: None, code_box: None, _subscriptions: subscriptions };
        created.refresh(context);
        created
    }

    /// Returns whether the box shows `results`.
    pub(crate) fn shows(&self, results: &Entity<SymbolResults>) -> bool {
        self.results == *results
    }

    /// Returns the keyboard of the box, and what had it before.
    pub(crate) const fn focus(&self) -> &PopupFocus {
        self.frame.focus()
    }

    /// Follows the hint, which is at `place` now.
    pub(crate) const fn set_place(&mut self, place: HintPlace) {
        self.frame.set_place(place);
    }

    /// Shows the results as they are now, and the row selected last if that is another one than before.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let results = self.results.read(context);
        let (rows, message) = (results.rows(), results.message(results.places().count()));
        let current = results.selection().current(&rows);
        let is_moved = mem::replace(&mut self.current, current) != current;
        self.list.update(context, |list, list_context| {
            list.set_rows(rows, message.map(Into::into), list_context);
            if let Some(key) = current.filter(|_| is_moved) {
                list.scroll_to(key, list_context);
            }
        });
        context.notify();
    }

    /// Runs the command that the mouse or the keys in the list stand for.
    fn handle_list_event(&self, event: ColumnListEvent<SymbolResultKey>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, change } => self.select(key, change, context),
            ColumnListEvent::Activated(SymbolResultKey::Location(row)) => {
                run_later(OPEN_RESULT, CommandArguments::default().with("row", row.to_string()), context);
            }
            ColumnListEvent::Activated(key @ SymbolResultKey::Group(_)) => self.toggle(key, context),
            // The box has no menu and no headings.
            ColumnListEvent::ContextMenuRequested { .. }
            | ColumnListEvent::CheckClicked(_)
            | ColumnListEvent::HeadingClicked(_)
            | ColumnListEvent::FilterRequested(_)
            | ColumnListEvent::WidthsChanged
            | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Returns the id of the group with the number `number`.
    fn group_id(&self, number: usize, app: &App) -> Option<String> {
        self.results.read(app).rows().group(number).map(SymbolResultGroup::id)
    }

    /// Selects the row `key` in the way `change` says.
    fn select(&self, key: SymbolResultKey, change: SelectionChange, context: &mut Context<'_, Self>) {
        let named = match key {
            SymbolResultKey::Location(row) => Some(("row", row.to_string())),
            SymbolResultKey::Group(number) => self.group_id(number, context).map(|id| ("group", id)),
        };
        if let Some((name, value)) = named {
            run_later(SELECT_RESULT, CommandArguments::default().with(name, value).with("selection", change.name()), context);
        }
    }

    /// Folds or unfolds the file of the heading `key`.
    fn toggle(&self, key: SymbolResultKey, context: &mut Context<'_, Self>) {
        let SymbolResultKey::Group(number) = key else { return };
        if let Some(id) = self.group_id(number, context) {
            run_later(TOGGLE_GROUP, CommandArguments::default().with("project", id), context);
        }
    }

    /// Shows the lines around the place of the row `key`, which the pointer is on now, or none for a file and beside the rows.
    fn show_code_around(&mut self, key: Option<SymbolResultKey>, context: &mut Context<'_, Self>) {
        let index = key.and_then(|hovered| match hovered {
            SymbolResultKey::Location(index) => Some(index),
            SymbolResultKey::Group(_) => None,
        });
        if index != self.code_box.as_ref().map(|shown| shown.index) {
            self.code_box = index.and_then(|place| CodeAroundBox::for_place(place, self.results.read(context), context));
            context.notify();
        }
    }

    /// Handles a key: Esc closes the box, Right and Left unfold and fold, and the list has the others (REFHINT-056).
    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        let is_plain = !event.keystroke.modifiers.modified();
        match event.keystroke.key.as_str() {
            "escape" if is_plain => run_later(CLOSE, CommandArguments::default(), context),
            "right" if is_plain => self.unfold(context),
            "left" if is_plain => self.fold(context),
            _ => {
                if !self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
                    return;
                }
            }
        }
        context.stop_propagation();
    }

    /// Unfolds the selected file.
    fn unfold(&self, context: &mut Context<'_, Self>) {
        let rows = self.results.read(context).rows();
        if let Some((key, position)) = self.current.and_then(|key| Some((key, rows.position(key)?)))
            && rows.is_collapsed_at(position)
        {
            self.toggle(key, context);
        }
    }

    /// Folds the selected file, or selects the file of the selected place.
    fn fold(&self, context: &mut Context<'_, Self>) {
        let rows = self.results.read(context).rows();
        let Some((key, position)) = self.current.and_then(|key| Some((key, rows.position(key)?))) else { return };
        match key {
            SymbolResultKey::Group(_) if rows.is_collapsed_at(position) => {}
            SymbolResultKey::Group(_) => self.toggle(key, context),
            SymbolResultKey::Location(_) => {
                let heading = (0..position).rev().find(|above| matches!(rows.row_at(*above), Some(SymbolResultRowRef::Group(_))));
                if let Some(file) = heading.and_then(|above| rows.key_at(above)) {
                    self.select(file, SelectionChange::Only, context);
                }
            }
        }
    }

    /// Returns the button that moves the list into a window (REFHINT-052).
    fn render_move_button(theme: &Theme, window: &Window) -> impl IntoElement {
        let highlight = to_color(theme.colors.highlight_fill);
        div()
            .id("reference-list-move-to-window")
            .debug_selector(|| "reference-list-move-to-window".to_owned())
            .flex_none()
            .cursor_pointer()
            .hover(move |style| style.bg(highlight))
            .tooltip(TooltipView::builder("Show the references in a window"))
            .on_click(|_, _, app| run_later(MOVE_TO_WINDOW, CommandArguments::default(), app))
            .child(icon_of_size("undock-to-window", theme.metrics.icon_size, window))
    }

    /// Returns what is in the box.
    fn render_content(&self, theme: &Theme, window: &Window, app: &App) -> AnyElement {
        let metrics = &theme.metrics;
        let progress = self.results.read(app).is_searching().then(|| progress_line(("reference-list-progress", "reference-list-progress-part"), app));
        let rows = div().flex_1().min_h_0().flex().child(div().flex_1().min_w_0().child(self.list.clone()));
        let footer = div().flex_none().h(to_pixels(metrics.reference_list_footer_height)).flex().items_center().px(to_pixels(metrics.reference_list_padding));
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(div().absolute().top_0().left_0().w_full().children(progress))
            .child(rows.pt(to_pixels(metrics.reference_list_padding)).child(Self::render_move_button(theme, window)))
            .child(footer.child(list_link("reference-list-collapse-all", "Collapse All", COLLAPSE_ALL, app)))
            .into_any_element()
    }
}

/// Returns `label` as a link that runs `command`, or in the color of what cannot be used while the command cannot run.
pub(crate) fn list_link(id: &'static str, label: &'static str, command: CommandId, app: &App) -> AnyElement {
    let theme = ActiveTheme::of(app);
    let link = div().id(id).debug_selector(move || id.to_owned()).flex_none().child(label);
    if !CommandDispatcher::is_enabled(app, command) {
        return link.text_color(to_color(theme.colors.text_disabled)).into_any_element();
    }
    link.text_color(to_color(theme.colors.link_text))
        .cursor_pointer()
        .hover(gpui::Styled::underline)
        .on_click(move |_, _, click_app| run_later(command, CommandArguments::default(), click_app))
        .into_any_element()
}

#[cfg(test)]
#[path = "../tests/unit/reference_list_box.rs"]
mod tests;

impl Render for ReferenceListBox {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let height = list_height(self.results.read(context).rows().row_count(), &theme);
        let body = self.render_content(&theme, window, context);
        let drawn = self.frame.render(height, body, context.listener(Self::key_down), window, &theme);
        let code_box = self.code_box.as_mut().and_then(|shown| shown.render(window, context));
        drawn.children(code_box)
    }
}
