//! The list that opens from an inheritance margin icon (specs/editor/inheritance-margin.md, INHERIT-010 to INHERIT-015): its rows, and the popup that shows
//! them.

use std::cmp::Reverse;

use gpui::{
    AnyElement, Context, EventEmitter, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Pixels, Point, Render, ScrollDelta,
    ScrollEvent, StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div, point, px, transparent_black,
};
use rustide_language::{InheritanceMarginItem, InheritanceRelationship, InheritanceTarget};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{ActiveTheme, PopupFocus, PressBeside, RowHighlight, icon_of_size, popup_backdrop, popup_panel, text_width, to_color};

use crate::{
    completion_popup::{POPUP_PRIORITY, icon_name},
    editor_geometry::{row_thumb, to_count, to_float},
};

/// The border width of the list, which the panel's frame draws.
const BORDER: f32 = 1.0;

/// The inset of a highlighted target row's box from the list's sides, as of a menu row (INHERIT-011).
const HIGHLIGHT_INSET: f32 = 3.0;

/// How many rows one notch of the wheel scrolls the list.
const ROWS_PER_NOTCH: isize = 3;

/// How many of the list's longest labels, by character count, are measured to size it, as for a list of choices (NAVHIST-035).
const MEASURED_LABELS: usize = 32;

/// The opacity of the icon of a target that cannot be chosen (INHERIT-013).
const DISABLED_OPACITY: f32 = 0.4;

/// The icon of the global imports groups (INHERIT-004, INHERIT-005).
const GLOBAL_IMPORTS_ICON: &str = "inheritance-global-imports";

/// What kind of row a row of the list is (INHERIT-011, INHERIT-015, INHERIT-041).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InheritanceMenuRowKind {
    /// The heading of a relationship group, or of a global imports group.
    Heading,
    /// The heading of one of several declarations that begin on the same line.
    Member,
    /// A target of the relationship group above it.
    Target,
}

impl InheritanceMenuRowKind {
    /// Returns the name automation shows for this kind (INHERIT-041).
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Heading => "heading",
            Self::Member => "member",
            Self::Target => "target",
        }
    }
}

/// Where a target of the list is declared, as the command arguments carry it (INHERIT-013, INHERIT-042).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InheritanceMenuTarget {
    /// The absolute path of the file the target is declared in.
    pub(crate) path: String,
    /// The line of the declaration, counted from 1.
    pub(crate) line: u32,
    /// The column of the declaration's name, counted from 1 in UTF-16 code units.
    pub(crate) column: u32,
}

/// One row of the list, as automation reads it and as the popup draws it (INHERIT-011, INHERIT-041).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InheritanceMenuRow {
    /// What kind of row it is.
    pub(crate) kind: InheritanceMenuRowKind,
    /// Its label.
    pub(crate) text: String,
    /// The name of the image it shows, or `None` when it shows no image.
    pub(crate) icon: Option<&'static str>,
    /// Where choosing it goes, or `None` when it cannot be chosen.
    pub(crate) target: Option<InheritanceMenuTarget>,
}

impl InheritanceMenuRow {
    /// Returns whether the row can be chosen: only a target whose declaration is in the source files can (INHERIT-013).
    pub(crate) const fn is_enabled(&self) -> bool {
        self.target.is_some()
    }
}

/// Returns the image name of `relationship` alone, as a heading row shows it (INHERIT-004).
pub(crate) const fn relationship_icon(relationship: InheritanceRelationship) -> &'static str {
    match relationship {
        InheritanceRelationship::ImplementedInterface | InheritanceRelationship::InheritedInterface | InheritanceRelationship::ImplementedMember => {
            "inheritance-interface-up"
        }
        InheritanceRelationship::ImplementingType | InheritanceRelationship::ImplementingMember => "inheritance-interface-down",
        InheritanceRelationship::BaseType | InheritanceRelationship::OverriddenMember => "inheritance-class-up",
        InheritanceRelationship::DerivedType | InheritanceRelationship::OverridingMember => "inheritance-class-down",
        InheritanceRelationship::InheritedImport => GLOBAL_IMPORTS_ICON,
    }
}

/// Returns the heading of a group of `relationship` (INHERIT-004).
pub(crate) const fn relationship_title(relationship: InheritanceRelationship) -> &'static str {
    match relationship {
        InheritanceRelationship::ImplementedInterface => "Implemented interfaces",
        InheritanceRelationship::InheritedInterface => "Inherited interfaces",
        InheritanceRelationship::BaseType => "Base types",
        InheritanceRelationship::DerivedType => "Derived types",
        InheritanceRelationship::ImplementingType => "Implementing types",
        InheritanceRelationship::ImplementedMember => "Implemented members",
        InheritanceRelationship::OverriddenMember => "Overridden members",
        InheritanceRelationship::OverridingMember => "Overriding members",
        InheritanceRelationship::ImplementingMember => "Implementing members",
        InheritanceRelationship::InheritedImport => "Global using directives",
    }
}

/// Returns the name automation shows for `relationship` (INHERIT-041).
pub(crate) const fn relationship_name(relationship: InheritanceRelationship) -> &'static str {
    match relationship {
        InheritanceRelationship::ImplementedInterface => "implementedInterface",
        InheritanceRelationship::InheritedInterface => "inheritedInterface",
        InheritanceRelationship::BaseType => "baseType",
        InheritanceRelationship::DerivedType => "derivedType",
        InheritanceRelationship::ImplementingType => "implementingType",
        InheritanceRelationship::ImplementedMember => "implementedMember",
        InheritanceRelationship::OverriddenMember => "overriddenMember",
        InheritanceRelationship::OverridingMember => "overridingMember",
        InheritanceRelationship::ImplementingMember => "implementingMember",
        InheritanceRelationship::InheritedImport => "inheritedImport",
    }
}

/// Returns the groups of `item`, in the order of the relationship table (INHERIT-004, INHERIT-012), each with its relationship, heading and targets in
/// their order from the language service. A global imports item's group has its own title (INHERIT-022).
pub(crate) fn groups_of_item(item: &InheritanceMarginItem) -> Vec<(InheritanceRelationship, String, Vec<&InheritanceTarget>)> {
    const ORDER: [InheritanceRelationship; 10] = [
        InheritanceRelationship::ImplementedInterface,
        InheritanceRelationship::InheritedInterface,
        InheritanceRelationship::BaseType,
        InheritanceRelationship::DerivedType,
        InheritanceRelationship::ImplementingType,
        InheritanceRelationship::ImplementedMember,
        InheritanceRelationship::OverriddenMember,
        InheritanceRelationship::OverridingMember,
        InheritanceRelationship::ImplementingMember,
        InheritanceRelationship::InheritedImport,
    ];
    ORDER
        .iter()
        .filter_map(|relationship| {
            let targets: Vec<&InheritanceTarget> = item.targets.iter().filter(|target| target.relationship == *relationship).collect();
            if targets.is_empty() {
                return None;
            }
            let title = match (relationship, &item.title) {
                (InheritanceRelationship::InheritedImport, Some(title)) => title.clone(),
                _ => relationship_title(*relationship).to_owned(),
            };
            Some((*relationship, title, targets))
        })
        .collect()
}

/// Returns the name of the image that `items`, all of which begin on one line, show in the margin (INHERIT-005).
pub(crate) fn line_icon(items: &[&InheritanceMarginItem]) -> &'static str {
    let (mut interface_up, mut interface_down, mut class_up, mut class_down) = (false, false, false, false);
    for item in items {
        for target in &item.targets {
            match target.relationship {
                InheritanceRelationship::ImplementedInterface | InheritanceRelationship::InheritedInterface | InheritanceRelationship::ImplementedMember => {
                    interface_up = true;
                }
                InheritanceRelationship::ImplementingType | InheritanceRelationship::ImplementingMember => {
                    interface_down = true;
                }
                InheritanceRelationship::BaseType | InheritanceRelationship::OverriddenMember => {
                    class_up = true;
                }
                InheritanceRelationship::DerivedType | InheritanceRelationship::OverridingMember => {
                    class_down = true;
                }
                InheritanceRelationship::InheritedImport => {}
            }
        }
    }
    match (interface_up, interface_down, class_up, class_down) {
        (true, _, _, true) => "inheritance-interface-and-class-both",
        (true, _, true, _) => "inheritance-interface-and-class-up",
        (true, true, _, _) => "inheritance-interface-both",
        (_, _, true, true) => "inheritance-class-both",
        (true, _, _, _) => "inheritance-interface-up",
        (_, true, _, _) => "inheritance-interface-down",
        (_, _, true, _) => "inheritance-class-up",
        (_, _, _, true) => "inheritance-class-down",
        _ => GLOBAL_IMPORTS_ICON,
    }
}

/// Returns the tooltip of the icon on a line that begins the declarations `items` (INHERIT-007).
pub(crate) fn line_tooltip(items: &[&InheritanceMarginItem]) -> String {
    let declarations: Vec<&&InheritanceMarginItem> = items.iter().filter(|item| item.title.is_none()).collect();
    match declarations.as_slice() {
        [] => "Global imports".to_owned(),
        [one] => format!("Inheritance of {}", one.name),
        _ => "Inheritance of several members".to_owned(),
    }
}

/// Returns the name automation shows for the icon of a line that begins `items` (INHERIT-023, INHERIT-041).
pub(crate) fn line_name(items: &[&InheritanceMarginItem]) -> String {
    let declarations: Vec<&&InheritanceMarginItem> = items.iter().filter(|item| item.title.is_none()).collect();
    match declarations.as_slice() {
        [] => "Global imports".to_owned(),
        [one] => one.name.clone(),
        several => several.iter().map(|item| item.name.as_str()).collect::<Vec<_>>().join(", "),
    }
}

/// Returns the rows of the list for the declarations or global import groups that begin on one line (INHERIT-015).
pub(crate) fn menu_rows(items: &[&InheritanceMarginItem]) -> Vec<InheritanceMenuRow> {
    let declarations = items.iter().filter(|item| item.title.is_none()).count();
    let show_members = declarations > 1;
    let mut rows = Vec::new();
    for item in items {
        if let Some(title) = &item.title {
            rows.push(InheritanceMenuRow { kind: InheritanceMenuRowKind::Heading, text: title.clone(), icon: Some(GLOBAL_IMPORTS_ICON), target: None });
            for target in &item.targets {
                rows.push(target_row(target));
            }
            continue;
        }
        if show_members {
            rows.push(InheritanceMenuRow { kind: InheritanceMenuRowKind::Member, text: item.name.clone(), icon: icon_name(item.kind), target: None });
        }
        for (relationship, title, targets) in groups_of_item(item) {
            rows.push(InheritanceMenuRow { kind: InheritanceMenuRowKind::Heading, text: title, icon: Some(relationship_icon(relationship)), target: None });
            for target in targets {
                rows.push(target_row(target));
            }
        }
    }
    rows
}

/// Returns the target row of `target` (INHERIT-011, INHERIT-013).
fn target_row(target: &InheritanceTarget) -> InheritanceMenuRow {
    let place = target.place.as_ref().map(|place| InheritanceMenuTarget {
        path: place.path.to_string_lossy().into_owned(),
        line: u32::try_from(place.line.get().saturating_add(1)).unwrap_or(u32::MAX),
        column: place.column.get().saturating_add(1),
    });
    InheritanceMenuRow { kind: InheritanceMenuRowKind::Target, text: target.name.clone(), icon: icon_name(target.kind), target: place }
}

/// What the list tells its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InheritanceMenuEvent {
    /// The list closed without a choice: Esc, or a press outside it.
    Dismissed,
    /// The target row `target` was chosen (INHERIT-013).
    Chosen(InheritanceMenuTarget),
}

/// The list that opens from an inheritance margin icon. It holds the keyboard focus while open, closes on Esc or a press outside it, gives the focus back to
/// the editor when it closes, and scrolls when its rows are taller than it is (INHERIT-010 to INHERIT-015).
#[derive(Debug)]
pub(crate) struct InheritanceMenu {
    /// Which opening of the list this is, so that the editor can tell when a new one replaces it.
    generation: u64,
    /// The rows, in order.
    rows: Vec<InheritanceMenuRow>,
    /// The window position of the list's top left corner, before it is moved to stay inside the window.
    origin: Point<Pixels>,
    /// The highlighted target row, by keys or by the pointer.
    highlight: RowHighlight,
    /// The row at the top of the visible part.
    scroll_row: usize,
    /// How many whole rows fit in the list, as it was drawn last.
    visible_rows: usize,
    /// The width the rows need, measured when the list was first drawn, or `None` until then.
    rows_width: Option<f32>,
    /// The list's own focus, and what held the focus before it opened.
    focus: PopupFocus,
    /// What the editor does with a press beside the list.
    press_beside: PressBeside,
}

impl EventEmitter<InheritanceMenuEvent> for InheritanceMenu {}

/// Where the list's pieces go on the screen, in logical pixels.
struct ListLayout {
    /// The width of the whole panel, border included.
    width: f32,
    /// The height of the whole panel, border included.
    height: f32,
    /// The width of the rows, up to the scroll bar's column.
    rows_width: f32,
    /// The width of the scroll bar's column, or 0 when the list does not scroll.
    scroll_column: f32,
    /// The height of the part of the panel that holds the rows.
    viewport_height: f32,
    /// How many whole rows fit in the viewport.
    visible_rows: usize,
    /// How far the list scrolls, in rows.
    max_scroll: usize,
    /// Where the list's top left corner is in the window.
    origin: Point<Pixels>,
}

/// What drawing a row needs besides its place: the theme, the window and the list's context.
struct RowDraw<'a, 'ctx> {
    /// The active theme.
    theme: &'a Theme,
    /// The window the list is drawn in.
    window: &'a Window,
    /// The list's context.
    context: &'a Context<'ctx, InheritanceMenu>,
}

impl InheritanceMenu {
    /// Creates the list of `rows` whose top left corner is at `origin`, and gives it the focus. A press beside it closes it and goes on to `press_beside`.
    pub(crate) fn new(
        generation: u64,
        rows: Vec<InheritanceMenuRow>,
        origin: Point<Pixels>,
        press_beside: PressBeside,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let focus = PopupFocus::take(window, context);
        Self { generation, rows, origin, highlight: RowHighlight::default(), scroll_row: 0, visible_rows: 1, rows_width: None, focus, press_beside }
    }

    /// Returns which opening of the list this is.
    pub(crate) const fn generation(&self) -> u64 {
        self.generation
    }

    /// Returns the focus the list holds, and what held it before.
    pub(crate) const fn focus(&self) -> &PopupFocus {
        &self.focus
    }

    /// Makes the list show another opening with `generation`, whose rows and origin are those given.
    pub(crate) fn reset(&mut self, generation: u64, rows: Vec<InheritanceMenuRow>, origin: Point<Pixels>, context: &mut Context<'_, Self>) {
        if self.generation == generation {
            return;
        }
        self.generation = generation;
        self.rows = rows;
        self.origin = origin;
        self.highlight = RowHighlight::default();
        self.scroll_row = 0;
        self.rows_width = None;
        context.notify();
    }

    /// Closes the list without a choice, giving the focus back.
    fn dismiss(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        self.focus.give_back(window, context);
        context.emit(InheritanceMenuEvent::Dismissed);
    }

    /// Closes the list after choosing the target of its row `index`, and tells its owner (INHERIT-013).
    fn choose(&self, index: usize, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(target) = self.rows.get(index).and_then(|row| row.target.clone()) else { return };
        self.focus.give_back(window, context);
        context.emit(InheritanceMenuEvent::Chosen(target));
    }

    /// Returns the rows that can be chosen, by their indices in the list (INHERIT-014).
    fn enabled_rows(&self) -> Vec<usize> {
        self.rows.iter().enumerate().filter_map(|(index, row)| row.is_enabled().then_some(index)).collect()
    }

    /// Scrolls the list so that the highlighted row is in view.
    fn reveal_highlight(&mut self, layout_visible_rows: usize) {
        let Some(row) = self.highlight.row() else { return };
        if row < self.scroll_row {
            self.scroll_row = row;
        } else if row >= self.scroll_row.saturating_add(layout_visible_rows.max(1)) {
            self.scroll_row = row.saturating_add(1).saturating_sub(layout_visible_rows.max(1));
        }
    }

    /// Scrolls the list by `rows` rows, keeping the scroll inside its rows (INHERIT-010).
    fn scroll_by(&mut self, rows: isize, context: &mut Context<'_, Self>) {
        let visible = self.visible_rows.max(1);
        let max_scroll = self.rows.len().saturating_sub(visible);
        let next = if rows >= 0 {
            self.scroll_row.saturating_add(usize::try_from(rows).unwrap_or(usize::MAX))
        } else {
            self.scroll_row.saturating_sub(rows.unsigned_abs())
        };
        let next = next.min(max_scroll);
        if next != self.scroll_row {
            self.scroll_row = next;
            context.notify();
        }
    }

    /// Handles the wheel over the list (INHERIT-010).
    fn scrolled(&mut self, event: &ScrollEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        let row_height = ActiveTheme::of(context).metrics.menu_row_height.get().max(1.0);
        let notches = match event.delta {
            ScrollDelta::Lines(lines) => lines.y,
            ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / (row_height * to_float(ROWS_PER_NOTCH.unsigned_abs())),
        };
        if notches != 0.0 {
            let rows = if notches > 0.0 { -ROWS_PER_NOTCH } else { ROWS_PER_NOTCH };
            self.scroll_by(rows, context);
        }
        context.stop_propagation();
    }

    /// Handles a key while the list has the focus (INHERIT-014): Up and Down move over the choosable rows, Home and End to the first and last, Page Up and Page
    /// Down by a page, Enter chooses the highlighted row, and Esc closes the list. Other keys do nothing and do not reach the editor.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let enabled = self.enabled_rows();
        match event.keystroke.key.as_str() {
            "escape" => {
                self.dismiss(window, context);
            }
            "enter" => {
                if let Some(row) = self.highlight.row().filter(|row| self.rows.get(*row).is_some_and(InheritanceMenuRow::is_enabled)) {
                    self.choose(row, window, context);
                }
            }
            "up" | "down" => {
                let key = event.keystroke.key.as_str();
                let rows = &self.rows;
                self.highlight.press(key, rows.len(), |row| rows.get(row).is_some_and(InheritanceMenuRow::is_enabled));
                self.reveal_highlight(self.visible_rows);
                context.notify();
            }
            "home" | "end" => {
                if let Some(row) = if event.keystroke.key == "home" { enabled.first().copied() } else { enabled.last().copied() } {
                    self.highlight = RowHighlight::marking(Some(row));
                    self.reveal_highlight(self.visible_rows);
                    context.notify();
                }
            }
            "pageup" | "pagedown" if !enabled.is_empty() => {
                let page = self.visible_rows.max(1);
                let current = self.highlight.row().and_then(|row| enabled.iter().position(|enabled_row| *enabled_row == row));
                let next = match (event.keystroke.key.as_str(), current) {
                    ("pagedown", Some(position)) => position.saturating_add(page).min(enabled.len() - 1),
                    ("pagedown", None) => 0,
                    (_, Some(position)) => position.saturating_sub(page),
                    (_, None) => enabled.len() - 1,
                };
                if let Some(row) = enabled.get(next) {
                    self.highlight = RowHighlight::marking(Some(*row));
                    self.reveal_highlight(self.visible_rows);
                    context.notify();
                }
            }
            _ => {}
        }
        context.stop_propagation();
    }

    /// Returns how wide the rows need, measuring the longest labels the first time (INHERIT-010, INHERIT-011).
    fn rows_width(&mut self, theme: &Theme, window: &Window) -> f32 {
        if let Some(width) = self.rows_width {
            return width;
        }
        let metrics = &theme.metrics;
        let mut order: Vec<usize> = (0..self.rows.len()).collect();
        order.sort_by_key(|index| Reverse(self.rows.get(*index).map_or(0, |row| row.text.chars().count())));
        let widest = order
            .into_iter()
            .take(MEASURED_LABELS)
            .filter_map(|index| self.rows.get(index))
            .map(|row| {
                let text_left = match row.kind {
                    InheritanceMenuRowKind::Heading | InheritanceMenuRowKind::Member => metrics.inheritance_menu_heading_text_left.get(),
                    InheritanceMenuRowKind::Target => metrics.inheritance_menu_target_text_left.get(),
                };
                text_left + f32::from(text_width(window, theme, &row.text))
            })
            .fold(0.0, f32::max);
        let width = (widest + metrics.inheritance_menu_trailing_space.get()).ceil();
        self.rows_width = Some(width);
        width
    }

    /// Works out where the panel and its pieces go for `window` (INHERIT-010, INHERIT-011).
    fn layout(&mut self, theme: &Theme, window: &Window) -> ListLayout {
        let metrics = &theme.metrics;
        let row_height = metrics.menu_row_height.get();
        let padding = metrics.inheritance_menu_padding.get();
        let max_height = metrics.inheritance_menu_max_height.get();
        let scroll_column = metrics.inheritance_menu_scroll_column.get();
        let rows_width = self.rows_width(theme, window);
        let all_rows_height = row_height * to_float(self.rows.len());
        let content_room = (max_height - 2.0 * BORDER - 2.0 * padding).max(row_height);
        let natural_viewport = all_rows_height.min(content_room);
        let natural_scrolls = all_rows_height > content_room + 0.01;
        let inner_width = rows_width + if natural_scrolls { scroll_column } else { 0.0 };
        let mut width = inner_width + 2.0 * BORDER;
        let mut height = natural_viewport + 2.0 * padding + 2.0 * BORDER;
        let viewport = window.viewport_size();
        if width > f32::from(viewport.width) {
            width = f32::from(viewport.width).max(1.0);
        }
        if height > f32::from(viewport.height) {
            height = f32::from(viewport.height).max(1.0);
        }
        let inner_height = (height - 2.0 * BORDER).max(0.0);
        let viewport_height = (inner_height - 2.0 * padding).max(1.0);
        let visible_rows = to_count(viewport_height / row_height.max(1.0)).max(1);
        let scrolls = self.rows.len() > visible_rows;
        let max_scroll = self.rows.len().saturating_sub(visible_rows);
        self.scroll_row = self.scroll_row.min(max_scroll);
        self.visible_rows = visible_rows;
        let x = f32::from(self.origin.x).min(f32::from(viewport.width) - width).max(0.0);
        let y = f32::from(self.origin.y).min(f32::from(viewport.height) - height).max(0.0);
        ListLayout {
            width,
            height,
            rows_width: (width - 2.0 * BORDER - if scrolls { scroll_column } else { 0.0 }).max(0.0),
            scroll_column: if scrolls { scroll_column } else { 0.0 },
            viewport_height,
            visible_rows,
            max_scroll,
            origin: point(px(x), px(y)),
        }
    }

    /// Returns the row `index` of the list, as the popup draws it (INHERIT-011).
    fn render_row(&self, index: usize, row: &InheritanceMenuRow, top: f32, layout: &ListLayout, draw: &RowDraw<'_, '_>) -> AnyElement {
        match row.kind {
            InheritanceMenuRowKind::Heading | InheritanceMenuRowKind::Member => Self::render_heading_row(index, row, top, layout, draw),
            InheritanceMenuRowKind::Target => self.render_target_row(index, row, top, layout, draw),
        }
    }

    /// Returns a heading or member row: a filled row with an icon and its label (INHERIT-011, INHERIT-015).
    fn render_heading_row(index: usize, row: &InheritanceMenuRow, top: f32, layout: &ListLayout, draw: &RowDraw<'_, '_>) -> AnyElement {
        let (metrics, colors) = (&draw.theme.metrics, &draw.theme.colors);
        let row_height = metrics.menu_row_height.get();
        let icon_size = metrics.icon_size.get();
        let heading_selector = format!("inheritance-menu-row-{index}");
        let icon_left = metrics.inheritance_menu_heading_icon_left.get() - BORDER;
        let text_left = metrics.inheritance_menu_heading_text_left.get() - BORDER;
        let icon_top = (row_height - icon_size) / 2.0;
        let icon =
            row.icon.map(|name| div().absolute().left(px(icon_left)).top(px(icon_top)).child(icon_of_size(name, LogicalPixels::new(icon_size), draw.window)));
        div()
            .id(("inheritance-menu-heading", index))
            .debug_selector(move || heading_selector)
            .absolute()
            .top(px(top))
            .left_0()
            .w(px(layout.rows_width))
            .h(px(row_height))
            .bg(to_color(colors.inheritance_menu_heading_fill))
            .text_color(to_color(colors.text_secondary))
            .children(icon)
            .child(div().absolute().left(px(text_left)).top_0().h_full().flex().items_center().whitespace_nowrap().child(row.text.clone()))
            .into_any_element()
    }

    /// Returns a target row: the completion icon and name of the target, highlighted when chosen by the pointer or the keys, and choosable when its
    /// declaration is in the source files (INHERIT-011, INHERIT-013).
    fn render_target_row(&self, index: usize, row: &InheritanceMenuRow, top: f32, layout: &ListLayout, draw: &RowDraw<'_, '_>) -> AnyElement {
        let (metrics, colors, context) = (&draw.theme.metrics, &draw.theme.colors, draw.context);
        let row_height = metrics.menu_row_height.get();
        let icon_size = metrics.icon_size.get();
        let is_enabled = row.is_enabled();
        let is_highlighted = is_enabled && self.highlight.row() == Some(index);
        let row_left = HIGHLIGHT_INSET - BORDER;
        let row_width = (layout.rows_width - 2.0 * HIGHLIGHT_INSET).max(0.0);
        let icon_left = metrics.inheritance_menu_target_icon_left.get() - HIGHLIGHT_INSET - BORDER;
        let text_left = metrics.inheritance_menu_target_text_left.get() - HIGHLIGHT_INSET - BORDER;
        let icon_top = (row_height - icon_size) / 2.0 - BORDER;
        let text_color = if is_enabled { colors.text_secondary } else { colors.text_disabled };
        let icon = row.icon.map(|name| {
            let mut image = icon_of_size(name, LogicalPixels::new(icon_size), draw.window);
            if !is_enabled {
                image = image.opacity(DISABLED_OPACITY);
            }
            div().absolute().left(px(icon_left)).top(px(icon_top)).child(image)
        });
        let mut element = div()
            .id(("inheritance-menu-row", index))
            .debug_selector(move || format!("inheritance-menu-row-{index}"))
            .absolute()
            .top(px(top))
            .left(px(row_left))
            .w(px(row_width))
            .h(px(row_height))
            .border_1()
            .border_color(transparent_black())
            .text_color(to_color(text_color))
            .children(icon)
            .child(div().absolute().left(px(text_left)).top_0().h_full().flex().items_center().whitespace_nowrap().child(row.text.clone()));
        if is_highlighted {
            element = element.bg(to_color(colors.highlight_fill)).border_color(to_color(colors.highlight_border));
        }
        if !is_enabled {
            return element.into_any_element();
        }
        let highlight = (to_color(colors.highlight_fill), to_color(colors.highlight_border));
        element
            .on_hover(context.listener(move |this: &mut Self, hovered: &bool, _: &mut Window, hover_context: &mut Context<'_, Self>| {
                this.highlight.point_to(index, *hovered);
                hover_context.notify();
            }))
            .hover(move |style| style.bg(highlight.0).border_color(highlight.1))
            .on_click(context.listener(move |this: &mut Self, _: &gpui::ClickEvent, click_window: &mut Window, click_context: &mut Context<'_, Self>| {
                this.choose(index, click_window, click_context);
            }))
            .into_any_element()
    }

    /// Returns the scroll bar of the list: its arrows, its thumb and its track (INHERIT-010).
    fn render_scroll_bar(&self, layout: &ListLayout, theme: &Theme) -> Vec<AnyElement> {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let padding = metrics.inheritance_menu_padding.get();
        let arrow_width = metrics.inheritance_menu_scroll_arrow_width.get();
        let arrow_height = metrics.inheritance_menu_scroll_arrow_height.get();
        let column_left = layout.rows_width;
        let arrow_left = column_left + (layout.scroll_column - arrow_width) / 2.0;
        let track_top = padding + arrow_height + padding;
        let track_height = (layout.viewport_height - 2.0 * (arrow_height + padding)).max(0.0);
        let (thumb_offset, thumb_height) = if layout.max_scroll == 0 {
            (0.0, track_height)
        } else {
            row_thumb(self.scroll_row, self.rows.len(), layout.visible_rows, track_height, metrics.menu_row_height.get())
        };
        let inner_width = layout.width - 2.0 * BORDER;
        let thumb_left = inner_width - metrics.inheritance_menu_scroll_inset.get() - metrics.inheritance_menu_scroll_width.get();
        let arrow_color = to_color(colors.inheritance_menu_scroll_arrow);
        let up = scroll_arrow(true, arrow_width, arrow_height, arrow_color);
        let down = scroll_arrow(false, arrow_width, arrow_height, arrow_color);
        vec![
            up.absolute().left(px(arrow_left)).top(px(padding)).into_any_element(),
            down.absolute().left(px(arrow_left)).top(px(padding + layout.viewport_height - arrow_height)).into_any_element(),
            div()
                .debug_selector(|| "inheritance-menu-scroll-thumb".to_owned())
                .absolute()
                .left(px(thumb_left))
                .top(px(track_top + thumb_offset))
                .w(px(metrics.inheritance_menu_scroll_width.get()))
                .h(px(thumb_height))
                .bg(to_color(colors.scroll_bar_thumb))
                .into_any_element(),
        ]
    }

    /// Returns the panel with its rows and scroll bar.
    fn render_panel(&mut self, layout: &ListLayout, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let row_height = metrics.menu_row_height.get();
        let padding = metrics.inheritance_menu_padding.get();
        let first = self.scroll_row;
        let end = self.scroll_row.saturating_add(layout.visible_rows).saturating_add(1).min(self.rows.len());
        let scroll_px = row_height * to_float(first);
        let rows: Vec<AnyElement> = (first..end)
            .filter_map(|index| {
                let row = self.rows.get(index)?;
                let top = row_height * to_float(index) - scroll_px;
                let draw = RowDraw { theme, window, context };
                Some(self.render_row(index, row, top, layout, &draw))
            })
            .collect();
        let viewport = div()
            .debug_selector(|| "inheritance-menu-rows".to_owned())
            .absolute()
            .left(px(BORDER))
            .top(px(padding))
            .w(px(layout.width - 2.0 * BORDER))
            .h(px(layout.viewport_height))
            .overflow_hidden()
            .children(rows);
        let scroll_bar = (layout.scroll_column > 0.0).then(|| self.render_scroll_bar(layout, theme));
        let scroll_listener = context.listener(Self::scrolled);
        popup_panel(theme)
            .id("inheritance-menu")
            .debug_selector(|| "inheritance-menu".to_owned())
            .occlude()
            .relative()
            .w(px(layout.width))
            .h(px(layout.height))
            .overflow_hidden()
            .on_scroll(scroll_listener)
            .child(viewport)
            .children(scroll_bar.unwrap_or_default())
            .into_any_element()
    }
}

impl Render for InheritanceMenu {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let layout = self.layout(&theme, window);
        let panel = self.render_panel(&layout, &theme, window, context);
        let entity = context.entity().downgrade();
        let press_beside = self.press_beside.clone();
        let backdrop = popup_backdrop(window, move |event, press_window, app| {
            if entity.update(app, |this, popup_context| this.dismiss(press_window, popup_context)).is_err() {
                tracing::debug!("the inheritance margin list closed before its backdrop was pressed");
            }
            press_beside.hand_on(event, press_window, app);
        });
        div()
            .id("inheritance-menu-popup")
            .debug_selector(|| "inheritance-menu-popup".to_owned())
            .track_focus(self.focus.handle())
            .on_key_down(context.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, app| app.stop_propagation())
            .child(backdrop)
            .child(deferred(anchored().position(layout.origin).child(panel)).with_priority(POPUP_PRIORITY))
    }
}

/// Returns an arrow of the scroll bar, pointing up when `is_up`, centered in the box it fills (INHERIT-010).
fn scroll_arrow(is_up: bool, width: f32, height: f32, color: gpui::Hsla) -> gpui::Div {
    div().w(px(width)).h(px(height)).child(gpui::canvas(
        |_, _, _| (),
        move |bounds, (), paint_window, _| {
            let (left, top, right, bottom) = (bounds.origin.x, bounds.origin.y, bounds.right(), bounds.bottom());
            let points = if is_up {
                [point((left + right) / 2.0, top), point(right, bottom), point(left, bottom)]
            } else {
                [point(left, top), point(right, top), point((left + right) / 2.0, bottom)]
            };
            let mut builder = gpui::PathBuilder::fill();
            builder.add_polygon(&points, true);
            match builder.build() {
                Ok(path) => paint_window.paint_path(path, color),
                Err(error) => tracing::debug!(%error, "an arrow of the inheritance margin list could not be built"),
            }
        },
    ))
}

#[cfg(test)]
#[path = "../tests/unit/inheritance_menu.rs"]
mod tests;
