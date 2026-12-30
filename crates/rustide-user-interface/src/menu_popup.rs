//! The [`MenuPopup`] type: a drop-down or context menu, with its open submenus (MENUBAR-008 to MENUBAR-019, MENUBAR-056,
//! CTXMENU-001 to CTXMENU-009), its rows marked while their commands are not implemented (NOTDONE-001 to NOTDONE-003).

use std::{cmp::Reverse, fmt, ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, Div, ElementId, EventEmitter, HighlightStyle, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Pixels, Point, Render, ScrollHandle, ScrollStrategy, SharedString, Size, Stateful, StatefulInteractiveElement as _, Styled as _,
    StyledText, UnderlineStyle, UniformListScrollHandle, Window, anchored, canvas, deferred, div, point, px, size, transparent_black, uniform_list,
};
use rustide_commands::{CommandArguments, MenuItem};
use rustide_editor::ZoomLevel;
use rustide_theme::Theme;

use crate::{
    ActiveTheme, CommandDispatcher, MenuChoice, MenuGeometry, MenuRowShape, MenuSide, RowHighlight, TooltipView, icon_of_size,
    menu_group::{submenu_icon, visible_rows},
    menu_place::{menu_place, place_beside_line, place_beside_menu, room_beside, submenu_place},
    popup_layer::{Popup, PopupFocus, PressBeside, popup_backdrop, popup_panel},
    text_measure::text_width,
    to_color, to_pixels,
    triangle::triangle,
};

/// The inset of a highlighted row's box from the menu's sides.
const HIGHLIGHT_INSET: f32 = 3.0;

/// The space between the submenu arrow and the menu's right border.
const ARROW_RIGHT: f32 = 11.0;

/// The icon's left edge from the menu's left border.
const ICON_LEFT: f32 = 7.0;

/// The left edge, top edge, width and height of the triangle the submenu arrow icon draws inside its 16 px square.
/// Icons cannot be tinted, so a not-implemented row draws a triangle of its own in this box.
const ARROW_GLYPH_BOX: (f32, f32, f32, f32) = (6.0, 5.0, 3.0, 6.0);

/// The opacity of a disabled row's icon, which turns the light gray of neutral icons on the menu fill into #5B5B5B (THEMEDARK-141).
const DISABLED_ICON_OPACITY: f32 = 0.25;

/// How many of a list's longest labels, by character count, are measured to size it. Measuring every label of a long
/// list would cost a text layout per row each time it opens (NAVHIST-035).
const MEASURED_LABELS: usize = 32;

/// What tests find the rows of a list of choices by, with the index of the row behind it.
const CHOICE_NAME: &str = "menu-choice";

/// The icon of a checked row.
const CHECK_ICON: &str = "menu-check";

/// What a menu popup tells its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuPopupEvent {
    /// The menu closed: a command ran, or the user clicked outside it.
    Dismissed,
}

/// A menu shown over the window at a fixed position, with the submenus the pointer opened. It holds the keyboard
/// focus while open, closes on Esc, and gives the focus back to where it was when it closes.
///
/// It also shows lists that are not menus of commands, such as the navigation history list: rows of
/// [`MenuChoice`], each running its command with its arguments. Such a list is no taller than the room below its
/// origin; past that it scrolls with the mouse wheel, and only its visible rows are drawn, so a list of thousands of
/// rows costs no more to draw than a short one (NAVHIST-035).
#[derive(Debug, Clone)]
pub struct MenuPopup {
    /// The rows.
    content: MenuContent,
    /// The window position of the menu's top left corner, or of its bottom left corner when it opens above the status bar (GITBAR-012).
    origin: Point<Pixels>,
    /// Whether the menu opens with its bottom edge at `origin`, as the menus of the status bar do (GITBAR-012).
    is_above: bool,
    /// The row index of the open submenu at each depth.
    open_path: Vec<usize>,
    /// The highlighted row of the menu opened last, or of the list.
    highlight: RowHighlight,
    /// The menu's own focus, and what held the focus before the menu opened.
    focus: PopupFocus,
    /// The scroll position of a list of choices.
    scroll: UniformListScrollHandle,
    /// Whether the user types in a box while the menu is open, which keeps the focus.
    is_beside_text: bool,
    /// The zoom of the text that the menu lies over, when it belongs to something that has that zoom (QUICKFIND-039).
    zoom: ZoomLevel,
    /// What the owner does with a press beside the menu, if it wants to know of it.
    press_beside: Option<PressBeside>,
    /// How far the menu at each depth is scrolled, which matters only for one that is taller than its room.
    panel_scrolls: Vec<ScrollHandle>,
    /// The text in which the menu has opened at the caret, if it has.
    over_text: Option<TextUnderMenu>,
    /// The title on a tab above the menu, if it has one. Its rows are numbered then.
    title: Option<&'static str>,
    /// What stands beside the selected row.
    side: Option<MenuSide>,
    /// The number of the link in there that the keys are at, if they have gone to one.
    link: Option<usize>,
}

/// The text in which a menu has opened at the caret (QUICKACT-009).
#[derive(Clone)]
struct TextUnderMenu {
    /// The top of the caret's line in the window, which the menu does not cover when it opens above it.
    line_top: Pixels,
    /// Types a text that was typed while the menu was open, once that has closed.
    type_text: TypeText,
}

/// What is called with a text that was typed into a menu over a text.
type TypeText = Rc<dyn Fn(&str, &mut Window, &mut App)>;

impl fmt::Debug for TextUnderMenu {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TextUnderMenu").field("line_top", &self.line_top).finish_non_exhaustive()
    }
}

/// What a menu popup shows.
#[derive(Debug, Clone)]
enum MenuContent {
    /// Menu rows of commands, separators and submenus.
    Items(Vec<MenuItem>),
    /// A list of choices.
    Choices {
        /// The rows.
        choices: Rc<[MenuChoice]>,
        /// The width of the widest label, measured when the list opened.
        longest_label: f32,
        /// How wide the list is at least.
        minimum_width: f32,
        /// What tests find its rows by.
        name: &'static str,
        /// The row above which a line is drawn, because another group begins with it.
        line_above: Option<usize>,
    },
}

impl EventEmitter<MenuPopupEvent> for MenuPopup {}

impl Popup for MenuPopup {
    fn focus(&self) -> &PopupFocus {
        &self.focus
    }
}

/// One row of a menu, resolved for drawing.
#[derive(Debug, Clone)]
struct ResolvedRow {
    /// What the row does.
    action: RowAction,
    /// The label.
    label: SharedString,
    /// The shortcut text, if any.
    shortcut: Option<SharedString>,
    /// The icon's name, if any.
    icon: Option<&'static str>,
    /// Whether the row's command, or a command row of its submenu, is implemented (NOTDONE-001, NOTDONE-002).
    is_implemented: bool,
    /// Whether the row has the arrow of a submenu, which one that cannot be opened now has too (NOTDONE-007).
    has_arrow: bool,
    /// The tooltip of the row, if it has one (GITCONFLICT-023).
    tooltip: Option<SharedString>,
}

/// What clicking a row does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowAction {
    /// Runs the row's command.
    Run,
    /// Nothing: the row is disabled.
    Disabled,
    /// Nothing: the row only informs (SENEST-006).
    Inform,
    /// Opens the submenu at this row's index.
    OpenSubmenu,
    /// Runs the choice at this index of a list of choices.
    Choose(usize),
    /// Nothing: the row is a separator.
    Separator,
}

impl RowAction {
    /// Returns whether the row can be highlighted and chosen.
    const fn does_something(self) -> bool {
        !matches!(self, Self::Disabled | Self::Inform | Self::Separator)
    }
}

impl MenuPopup {
    /// Creates a menu of those of `items` whose commands are visible now ([`CommandDispatcher::set_visibility`]), whose top left corner is at `origin` in
    /// `window`, and gives it the focus.
    pub fn new(items: Vec<MenuItem>, origin: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        Self::with_origin(items, origin, false, window, context)
    }

    /// Creates a menu like [`MenuPopup::new`] whose bottom left corner is at `origin`, as the menus above the status bar open (GITBAR-012).
    pub fn new_above(items: Vec<MenuItem>, origin: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        Self::with_origin(items, origin, true, window, context)
    }

    /// Creates a menu of `items` whose top or bottom left corner is at `origin`, as `is_above` says.
    fn with_origin(items: Vec<MenuItem>, origin: Point<Pixels>, is_above: bool, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let focus = PopupFocus::take(window, context);
        Self {
            content: MenuContent::Items(visible_rows(items, context)),
            origin,
            is_above,
            open_path: Vec::new(),
            highlight: RowHighlight::default(),
            focus,
            scroll: UniformListScrollHandle::new(),
            is_beside_text: false,
            zoom: ZoomLevel::default(),
            press_beside: None,
            panel_scrolls: vec![ScrollHandle::new()],
            over_text: None,
            title: None,
            side: None,
            link: None,
        }
    }

    /// Draws the menu as large as a text at `zoom`, for the menu of a box that lies over it.
    pub fn set_zoom(&mut self, zoom: ZoomLevel, context: &mut Context<'_, Self>) {
        if self.zoom != zoom {
            self.zoom = zoom;
            context.notify();
        }
    }

    /// Creates a list of `choices` whose top left corner is at `origin` in `window`, scrolled so that its first checked
    /// row is in view, and gives it the focus.
    pub fn with_choices(choices: Vec<MenuChoice>, origin: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let focus = PopupFocus::take(window, context);
        Self::of_choices(choices, origin, (focus, false), window, context)
    }

    /// Creates the same list for a box in which the user goes on typing, so that the focus stays there. The owner of the box gives the list its keys with
    /// [`Self::press_key`] before the box gets them, and marks the row that fits the text with [`Self::mark_row`].
    pub fn beside_text(choices: Vec<MenuChoice>, origin: Point<Pixels>, window: &Window, context: &Context<'_, Self>) -> Self {
        Self::of_choices(choices, origin, (PopupFocus::leave(context), true), window, context)
    }

    /// Creates the list of `choices` with its focus, and whether it is beside a text.
    fn of_choices(
        choices: Vec<MenuChoice>,
        origin: Point<Pixels>,
        (focus, is_beside_text): (PopupFocus, bool),
        window: &Window,
        context: &Context<'_, Self>,
    ) -> Self {
        let theme = ActiveTheme::of(context);
        let mut by_length: Vec<(usize, &SharedString)> = choices.iter().map(|choice| (choice.label.chars().count(), &choice.label)).collect();
        by_length.sort_unstable_by_key(|(length, _)| Reverse(*length));
        let longest_label = by_length.iter().take(MEASURED_LABELS).map(|(_, label)| f32::from(text_width(window, &theme, label))).fold(0.0, f32::max);
        let scroll = UniformListScrollHandle::new();
        let checked = choices.iter().position(|choice| choice.is_checked);
        if let Some(row) = checked {
            scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
        let rows = MenuContent::Choices { choices: choices.into(), longest_label, minimum_width: 0.0, name: CHOICE_NAME, line_above: None };
        Self {
            content: rows,
            origin,
            is_above: false,
            open_path: Vec::new(),
            highlight: RowHighlight::starting_at(checked),
            focus,
            scroll,
            is_beside_text,
            zoom: ZoomLevel::default(),
            press_beside: None,
            panel_scrolls: vec![ScrollHandle::new()],
            over_text: None,
            title: None,
            side: None,
            link: None,
        }
    }

    /// Returns the list of choices as the one of a box that is `width` wide: the list is at least as wide. Tests find its rows as `name` with the row's index
    /// behind it.
    #[must_use]
    pub fn of_box(mut self, box_width: Pixels, box_name: &'static str) -> Self {
        if let MenuContent::Choices { minimum_width, name, .. } = &mut self.content {
            *minimum_width = box_width.into();
            *name = box_name;
        }
        self
    }

    /// Returns the list with a line above the row `row`, where another group of choices begins, if there is one (STARTBAR-011). The line takes no room, so that
    /// every row stays as tall as the others.
    #[must_use]
    pub fn with_line_above(mut self, row: Option<usize>) -> Self {
        if let MenuContent::Choices { line_above, .. } = &mut self.content {
            *line_above = row;
        }
        self
    }

    /// Returns the menu as one that hands a press beside it on to `press_beside`, once it has closed. Without this, such a press only closes the menu.
    #[must_use]
    pub fn handing_on(mut self, press_beside: PressBeside) -> Self {
        self.press_beside = Some(press_beside);
        self
    }

    /// Returns the menu as one that has opened at the caret of a text (QUICKACT-009): its first row is highlighted, the keys go round at the ends, Right and
    /// Left open and close submenus, and Esc closes the submenu first. A character closes the menu and goes to `type_text`. The menu opens above the caret's
    /// line, whose top is at `line_top`, when it has room only there.
    #[must_use]
    pub fn over_text(mut self, line_top: Pixels, type_text: impl Fn(&str, &mut Window, &mut App) + 'static, app: &App) -> Self {
        self.over_text = Some(TextUnderMenu { line_top, type_text: Rc::new(type_text) });
        self.mark_first_row(app);
        self
    }

    /// Returns a menu over a text as a list with `title` on a tab above it, whose rows are numbered (MENUBAR-060): the label of each begins with its access
    /// key, which is underlined and chooses the row. Any other character does nothing. What stands beside the menu is level with the selected row.
    #[must_use]
    pub const fn with_title(mut self, title: &'static str) -> Self {
        self.title = Some(title);
        self
    }

    /// Shows `items` in the place of the rows that the menu has. The same row stays selected, also when it does nothing any more.
    pub fn set_items(&mut self, items: Vec<MenuItem>, context: &mut Context<'_, Self>) {
        self.content = MenuContent::Items(visible_rows(items, context));
        context.notify();
    }

    /// Puts `side` beside the selected row of a menu over a text, or takes away what is there. It also goes when another row is selected.
    pub fn set_side(&mut self, side: Option<MenuSide>, context: &mut Context<'_, Self>) {
        self.side = side;
        self.link = None;
        context.notify();
    }

    /// Selects the first row whose arguments `is_wanted` picks, also one of a submenu, which opens for that. Returns whether there is one that is available. A
    /// row with a submenu of its own is selected without opening it.
    pub fn select_row(&mut self, is_wanted: impl Fn(&CommandArguments) -> bool, context: &mut Context<'_, Self>) -> bool {
        let MenuContent::Items(items) = &self.content else { return false };
        let Some((parents, row)) = place_of_row(items, &is_wanted) else { return false };
        let before = self.selection();
        let kept = self.open_path.iter().zip(&parents).take_while(|(open, wanted)| open == wanted).count();
        self.panel_scrolls.truncate(kept.saturating_add(1));
        self.panel_scrolls.resize_with(parents.len().saturating_add(1), ScrollHandle::new);
        self.open_path = parents;
        self.highlight = RowHighlight::marking(Some(row));
        self.follow_selection(&before);
        if let Some(scroll) = self.panel_scrolls.last() {
            scroll.scroll_to_item(row);
        }
        context.notify();
        true
    }

    /// Returns the arguments of the selected row, or `None` when none is, or one that runs no command. An owner that observes the menu hears of every change.
    pub fn selected_arguments(&self) -> Option<&CommandArguments> {
        let row = self.highlight.row()?;
        match self.items_at_depth(self.open_path.len())?.get(row)? {
            MenuItem::CommandRow(found) if found.is_available && found.children.is_empty() => Some(&found.arguments),
            MenuItem::CommandRow(_)
            | MenuItem::Command(_)
            | MenuItem::DisabledCommand(_)
            | MenuItem::Submenu { .. }
            | MenuItem::EmptySubmenu { .. }
            | MenuItem::Separator => None,
        }
    }

    /// Takes away what stands beside the row that was selected, when another one is than `before`: the open submenus and the row in the last one.
    fn follow_selection(&mut self, before: &(Vec<usize>, Option<usize>)) {
        if *before != self.selection() {
            self.side = None;
            self.link = None;
        }
    }

    /// Returns the rows whose submenus are open, and the one that is selected in the last one.
    fn selection(&self) -> (Vec<usize>, Option<usize>) {
        (self.open_path.clone(), self.highlight.row())
    }

    /// Highlights the first row of the menu opened last that does something.
    fn mark_first_row(&mut self, app: &App) {
        let first = self.row_actions(app).iter().position(|action| action.does_something());
        self.highlight = RowHighlight::marking(first);
    }

    /// Returns whether this is the list of choices of a box.
    const fn is_of_box(&self) -> bool {
        matches!(&self.content, MenuContent::Choices { minimum_width, .. } if *minimum_width > 0.0)
    }

    /// Returns how wide a label can be in a list of choices that is `list_width` wide, beside the room for the check marks and the edges. A longer label makes
    /// the list wider.
    pub fn label_room(list_width: Pixels, app: &App) -> f32 {
        let around = MenuGeometry::new(&[MenuRowShape::Item], 0.0, 0.0, &ActiveTheme::of(app).metrics).width;
        (f32::from(list_width) - around).max(0.0)
    }

    /// Marks the row `row`, which Enter takes then, or none, and brings it into view.
    pub fn mark_row(&mut self, row: Option<usize>, context: &mut Context<'_, Self>) {
        self.highlight = RowHighlight::marking(row);
        if let Some(marked) = row {
            self.scroll.scroll_to_item(marked, ScrollStrategy::Nearest);
        }
        context.notify();
    }

    /// Returns the focus that the menu holds, and what held it before, for an owner that takes the menu away itself.
    pub const fn focus_of_popup(&self) -> &PopupFocus {
        &self.focus
    }

    /// Closes the menu, giving the focus back to what held it before, and tells so with [`MenuPopupEvent::Dismissed`]. The menu closes itself when a row is
    /// taken, on Esc and on a press outside of it; its owner calls this when something else closes it, such as a command.
    pub fn dismiss(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        self.focus.give_back(window, context);
        context.emit(MenuPopupEvent::Dismissed);
    }

    /// Returns the rows of the menu at `depth` along the open path, or `None` when no menu is open at that depth.
    fn items_at_depth(&self, depth: usize) -> Option<&[MenuItem]> {
        let MenuContent::Items(items) = &self.content else { return None };
        let mut items = items.as_slice();
        for index in self.open_path.iter().take(depth) {
            items = items.get(*index).and_then(MenuItem::submenu_items).filter(|submenu_items| !submenu_items.is_empty())?;
        }
        Some(items)
    }

    /// Returns the row of the menu opened last that `key` chooses.
    fn row_with_access_key(&self, key: &str) -> Option<usize> {
        let items = self.items_at_depth(self.open_path.len())?;
        items.iter().position(|item| matches!(item, MenuItem::CommandRow(row) if row.access_key.is_some_and(|access_key| key.chars().eq([access_key]))))
    }

    /// Closes the menu after the row `index` of the menu at `depth` was chosen, then runs its command.
    fn choose(&self, (depth, index): (usize, usize), window: &mut Window, context: &mut Context<'_, Self>) {
        let (command, arguments) = match self.items_at_depth(depth).and_then(|items| items.get(index)) {
            Some(MenuItem::Command(command)) => (*command, CommandArguments::default()),
            Some(MenuItem::CommandRow(row)) if !row.is_information => (row.command, row.arguments.clone()),
            Some(MenuItem::CommandRow(_) | MenuItem::DisabledCommand(_) | MenuItem::Submenu { .. } | MenuItem::EmptySubmenu { .. } | MenuItem::Separator)
            | None => return,
        };
        self.dismiss(window, context);
        let outcome = CommandDispatcher::run(command, &arguments, context);
        tracing::debug!(%command, ?outcome, "menu row chosen");
    }

    /// Closes the list after the choice at `index` was chosen, then runs its command.
    fn choose_choice(&self, index: usize, window: &mut Window, context: &mut Context<'_, Self>) {
        let MenuContent::Choices { choices, .. } = &self.content else { return };
        let Some(choice) = choices.get(index).cloned() else { return };
        self.dismiss(window, context);
        let outcome = CommandDispatcher::run(choice.command, &choice.arguments, context);
        tracing::debug!(command = %choice.command, ?outcome, "list row chosen");
    }

    /// Follows the pointer to the row `index` of the menu at `depth`, closing the submenus of others. Its own opens when it `opens_submenu`.
    fn hover_row(&mut self, depth: usize, index: usize, opens_submenu: bool, context: &mut Context<'_, Self>) {
        let before = self.selection();
        self.open_path.truncate(depth);
        self.panel_scrolls.truncate(depth + 1);
        if opens_submenu {
            self.open_submenu(index);
        } else {
            self.highlight.point_to(index, true);
        }
        self.follow_selection(&before);
        context.notify();
    }

    /// Takes note that the pointer left the row `index` of the menu at `depth`, which matters only in the menu opened last. In a menu over a text the row stays
    /// selected, so that the pointer can go to what is beside it (QUICKACT-010).
    fn leave_row(&mut self, depth: usize, index: usize) {
        if depth == self.open_path.len() && self.over_text.is_none() {
            self.highlight.point_to(index, false);
        }
    }

    /// Opens the submenu at row `index` of the menu opened last. None of its rows is highlighted yet.
    fn open_submenu(&mut self, index: usize) {
        self.open_path.push(index);
        self.panel_scrolls.push(ScrollHandle::new());
        self.highlight = RowHighlight::default();
    }

    /// Closes the submenu opened last, whose row is highlighted then. Returns whether one was open.
    fn close_submenu(&mut self) -> bool {
        let Some(row) = self.open_path.pop() else { return false };
        self.panel_scrolls.truncate(self.open_path.len() + 1);
        self.highlight = RowHighlight::marking(Some(row));
        true
    }

    /// Returns what the rows of the menu opened last do, or those of the list.
    fn row_actions(&self, app: &App) -> Vec<RowAction> {
        match &self.content {
            MenuContent::Choices { choices, .. } => (0..choices.len()).map(RowAction::Choose).collect(),
            MenuContent::Items(_) => {
                let items = self.items_at_depth(self.open_path.len()).unwrap_or_default();
                items.iter().map(|item| resolve_row(item, !self.open_path.is_empty(), app).action).collect()
            }
        }
    }

    /// Handles a key: Up and Down go from row to row, passing over those that do nothing, Enter takes the highlighted row, and Esc closes the menu
    /// (NAVHIST-013, QUICKFIND-056). Tab takes the row of the list of a box and closes it. Then it goes on to what is around the box, whose focus it moves
    /// (FINDFILES-084). In every other list and menu it does nothing, as the focus would leave it. Enter without a highlighted row closes a list beside a text
    /// and goes on to that text (FINDFILES-082). Returns whether the key has done its work.
    pub fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) -> bool {
        let actions = self.row_actions(context);
        match event.keystroke.key.as_str() {
            "escape" => self.dismiss(window, context),
            "tab" if self.is_of_box() => {
                match self.highlight.row() {
                    Some(row) => self.choose_choice(row, window, context),
                    None => self.dismiss(window, context),
                }
                return false;
            }
            "tab" => {}
            "enter" => match self.highlight.row().and_then(|row| Some((row, *actions.get(row)?))) {
                Some((row, RowAction::Run)) => self.choose((self.open_path.len(), row), window, context),
                Some((_, RowAction::Choose(choice))) => self.choose_choice(choice, window, context),
                Some((row, RowAction::OpenSubmenu)) => self.open_submenu(row),
                None if self.is_beside_text => {
                    self.dismiss(window, context);
                    return false;
                }
                Some((_, RowAction::Disabled | RowAction::Inform | RowAction::Separator)) | None => {}
            },
            key => {
                let chosen = if event.keystroke.modifiers.modified() { None } else { self.row_with_access_key(key) };
                if let Some(row) = chosen.filter(|row| matches!(actions.get(*row), Some(RowAction::Run))) {
                    self.choose((self.open_path.len(), row), window, context);
                    return true;
                }
                let does_something = |row: usize| actions.get(row).is_some_and(|action| action.does_something());
                if !self.highlight.press(key, actions.len(), does_something) {
                    return false;
                }
                if let Some(row) = self.highlight.row() {
                    self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
                }
            }
        }
        context.notify();
        true
    }

    /// Returns the link of the box beside the menu that Right goes to, or `None` when it has none.
    fn link_after(&self) -> Option<usize> {
        self.side.as_ref()?.link_after(self.link)
    }

    /// Handles a key that a menu over a text takes in its own way (QUICKACT-009), and returns whether it did.
    fn press_key_over_text(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) -> bool {
        let Some(text) = self.over_text.clone() else { return false };
        let actions = self.row_actions(context);
        let does_something = |row: usize| actions.get(row).is_some_and(|action| action.does_something());
        let marked = self.highlight.row();
        let before = self.selection();
        match event.keystroke.key.as_str() {
            key @ ("down" | "up") => {
                self.highlight.press(key, actions.len(), does_something);
                if self.highlight.row() == marked {
                    self.highlight = RowHighlight::default();
                    self.highlight.press(key, actions.len(), does_something);
                }
            }
            "right" | "enter" if marked.is_some_and(|row| actions.get(row) == Some(&RowAction::OpenSubmenu)) => {
                self.open_submenu(marked.unwrap_or_default());
                self.mark_first_row(context);
            }
            "right" if self.link_after().is_some() => self.link = self.link_after(),
            "enter" if self.link.is_some() => {
                if let Some((side, link)) = self.side.clone().zip(self.link) {
                    side.open_link(link, context);
                }
            }
            "left" if self.link.is_some() => self.link = self.link.and_then(|link| link.checked_sub(1)),
            "left" => {
                self.close_submenu();
            }
            "escape" if self.close_submenu() => {}
            _ => {
                let Some(typed) = typed_text(event) else { return false };
                if self.title.is_none() {
                    self.dismiss(window, context);
                    (text.type_text)(typed, window, context);
                } else if let Some(row) = self.row_with_access_key(typed).filter(|row| actions.get(*row) == Some(&RowAction::Run)) {
                    self.choose((self.open_path.len(), row), window, context);
                }
                return true;
            }
        }
        self.follow_selection(&before);
        if let (Some(row), Some(scroll)) = (self.highlight.row(), self.panel_scrolls.last()) {
            scroll.scroll_to_item(row);
        }
        context.notify();
        true
    }

    /// Handles a key as [`Self::press_key`] says, when the menu has the focus.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.press_key_over_text(event, window, context) || self.press_key(event, window, context) {
            context.stop_propagation();
        }
    }

    /// Returns where `rows` go, in a menu that is at least as wide as one with a title when it has one.
    fn geometry_of(&self, rows: &[ResolvedRow], theme: &Theme, window: &Window) -> MenuGeometry {
        let shapes: Vec<MenuRowShape> =
            rows.iter().map(|row| if row.action == RowAction::Separator { MenuRowShape::Separator } else { MenuRowShape::Item }).collect();
        let longest_label = rows.iter().map(|row| f32::from(text_width(window, theme, &row.label))).fold(0.0, f32::max);
        let longest_shortcut =
            rows.iter().filter_map(|row| row.shortcut.as_ref()).map(|shortcut| f32::from(text_width(window, theme, shortcut))).fold(0.0, f32::max);
        let geometry = MenuGeometry::new(&shapes, longest_label, longest_shortcut, &theme.metrics);
        let missing_width = theme.metrics.titled_menu_least_width.get() - geometry.width;
        if self.title.is_none() || missing_width <= 0.0 {
            return geometry;
        }
        MenuGeometry::new(&shapes, longest_label + missing_width, longest_shortcut, &theme.metrics)
    }

    /// Returns where a menu of the size `panel` goes in a window of the size `window`. For a submenu, `parent` is the place of its parent menu and the top of
    /// its row in there. The tab with a title stands above the place.
    fn place_of(&self, parent: Option<(Bounds<Pixels>, Pixels)>, panel: Size<Pixels>, theme: &Theme, window: Size<Pixels>) -> Bounds<Pixels> {
        match (parent, &self.over_text) {
            (None, Some(text)) => {
                let above = if self.title.is_some() { title_rise(theme) } else { px(0.0) };
                let whole = place_beside_line(self.origin, text.line_top, size(panel.width, panel.height + above), window);
                Bounds::new(point(whole.left(), whole.top() + above), size(panel.width, whole.size.height - above))
            }
            (Some((parent_place, row_top)), _) => submenu_place(parent_place, row_top, panel, window),
            (None, None) if self.is_above => menu_place(point(self.origin.x, self.origin.y - panel.height), panel, window),
            (None, None) => menu_place(self.origin, panel, window),
        }
    }

    /// Returns the menu at `depth`. For a submenu, `parent` is the place of its parent menu and the top of its row in there.
    fn render_panel(
        &self,
        depth: usize,
        parent: Option<(Bounds<Pixels>, Pixels)>,
        theme: &Theme,
        window: &Window,
        context: &Context<'_, Self>,
    ) -> Option<PlacedMenu> {
        let items = self.items_at_depth(depth)?;
        let rows: Vec<ResolvedRow> = items.iter().map(|item| resolve_row(item, depth > 0, context)).collect();
        let geometry = self.geometry_of(&rows, theme, window);
        let open_index = self.open_path.get(depth).copied();
        let window_size = window.viewport_size();
        let place = self.place_of(parent, size(px(geometry.width), px(geometry.height).min(window_size.height)), theme, window_size);
        let scroll = self.panel_scrolls.get(depth).filter(|_| place.size.height < px(geometry.height));
        let scrolled = scroll.map_or(px(0.0), |scroll| scroll.offset().y);
        let open_row_top = open_index.and_then(|index| geometry.row_tops.get(index)).map(|top| px(*top) + scrolled);
        let mut row_elements = Vec::with_capacity(rows.len() + 1);
        for (index, (row, top)) in rows.iter().zip(geometry.row_tops.iter().copied()).enumerate() {
            let placement = RowPlacement { depth, index, top, look: self.row_look(depth, index, open_index), is_numbered: self.title.is_some() };
            let row_element = if row.action == RowAction::Separator {
                // The line of a menu over a text begins where the text of its rows does.
                let line_left = geometry.label_left - if self.over_text.is_some() { 0.0 } else { 4.0 };
                render_separator((depth, index), (line_left, top), &geometry, theme)
            } else {
                Self::render_row(&placement, row, &geometry, theme, window, context)
            };
            row_elements.push(row_element);
        }
        let marked = self.highlight.row().filter(|_| self.side.is_some() && depth == self.open_path.len());
        let marked_top = marked.and_then(|row| geometry.row_tops.get(row)).copied();
        if let Some(top) = marked_top.filter(|_| self.title.is_none()) {
            row_elements.push(render_side_arrow(top, theme, window));
        }
        let frame = render_panel_frame(depth, geometry.width, place.size.height.into(), theme);
        let panel = if let Some(scroll) = scroll {
            // The room below the last row is scrolled with the rows.
            row_elements.push(div().absolute().top_0().w(px(1.0)).h(px(geometry.height - 2.0)).into_any_element());
            frame.child(div().id("menu-rows").size_full().overflow_y_scroll().track_scroll(scroll).children(row_elements))
        } else {
            frame.children(row_elements)
        };
        let beside_row = marked_top.filter(|_| self.title.is_some()).map(|top| px(top) + scrolled);
        let side_top = beside_row.unwrap_or_else(|| px(geometry.row_tops.first().copied().unwrap_or_default()));
        Some(PlacedMenu { panel: panel.into_any_element(), place, open_row_top, side_top })
    }

    /// Returns how the row `index` of the menu at `depth` is highlighted, in which the submenu of the row `open_index` is open.
    fn row_look(&self, depth: usize, index: usize, open_index: Option<usize>) -> RowLook {
        let is_last = depth == self.open_path.len();
        let is_selected = if self.over_text.is_some() { self.highlight.row() == Some(index) } else { self.highlight.is_of_keys(index) };
        if open_index == Some(index) || (is_last && is_selected) {
            RowLook::Highlighted
        } else if is_last && (self.over_text.is_some() || !self.highlight.follows_pointer()) {
            RowLook::Plain
        } else {
            RowLook::FollowsPointer
        }
    }

    /// Returns the panel of a list of choices, at the menu's origin: no taller than the room below it, scrolling past
    /// that, with only its visible rows drawn.
    fn render_choice_panel(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Option<AnyElement> {
        let MenuContent::Choices { choices, longest_label, minimum_width, name, line_above } = &self.content else { return None };
        let (name, line_above) = (*name, *line_above);
        let metrics = &theme.metrics;
        let row_height = metrics.menu_row_height.get();
        let label_geometry = MenuGeometry::new(&[MenuRowShape::Item], *longest_label, 0.0, metrics);
        let missing_width = (*minimum_width - label_geometry.width).max(0.0);
        let geometry = MenuGeometry::new(&[MenuRowShape::Item], *longest_label + missing_width, 0.0, metrics);
        let chrome = geometry.height - row_height;
        let all_rows = row_height * f32::from(u16::try_from(choices.len()).unwrap_or(u16::MAX));
        let room = (f32::from(window.viewport_size().height - self.origin.y) - metrics.menu_shadow.get()).max(geometry.height);
        let height = (all_rows + chrome).min(room);
        let (width, top_padding) = (geometry.width, geometry.row_tops.first().copied().unwrap_or_default() - 1.0);
        let list_choices = Rc::clone(choices);
        let list_theme = theme.clone();
        let list = uniform_list(
            "menu-choices",
            choices.len(),
            context.processor(move |this, range: Range<usize>, list_window, list_context| {
                range
                    .filter_map(|index| list_choices.get(index).map(|choice| (index, choice)))
                    .map(|(index, choice)| {
                        let row = Self::render_choice((name, index, this.row_look(0, index, None)), choice, &geometry, &list_theme, list_window, list_context);
                        if line_above != Some(index) {
                            return row;
                        }
                        // The line is drawn at the upper edge of the row, not in the middle of a separator of its own.
                        let top = 1.0 - (list_theme.metrics.menu_separator_height.get() / 2.0).floor();
                        div()
                            .relative()
                            .child(row)
                            .child(render_separator((0, index), (geometry.label_left - 4.0, top), &geometry, &list_theme))
                            .into_any_element()
                    })
                    .collect::<Vec<AnyElement>>()
            }),
        )
        .track_scroll(&self.scroll)
        .h(px(height - chrome));
        Some(render_panel_frame(0, width, height, theme).pt(px(top_padding)).child(list).into_any_element())
    }

    /// Returns the row of `choice`, the `index`-th of a list of choices which tests find by `name` and which looks as `look` says, in a box one row tall.
    fn render_choice(
        (name, index, look): (&'static str, usize, RowLook),
        choice: &MenuChoice,
        geometry: &MenuGeometry,
        theme: &Theme,
        window: &Window,
        context: &Context<'_, Self>,
    ) -> AnyElement {
        let row = ResolvedRow {
            action: RowAction::Choose(index),
            label: choice.label.clone(),
            shortcut: None,
            icon: choice.is_checked.then_some(CHECK_ICON),
            is_implemented: CommandDispatcher::is_implemented(context, choice.command),
            has_arrow: false,
            tooltip: None,
        };
        let placement = RowPlacement { depth: 0, index, top: 1.0, look, is_numbered: false };
        div()
            .relative()
            .h(px(theme.metrics.menu_row_height.get()))
            .debug_selector(move || format!("{name}-{index}"))
            .child(Self::render_row(&placement, &row, geometry, theme, window, context))
            .into_any_element()
    }

    /// Returns a row with a label, placed as `placement` says.
    fn render_row(
        placement: &RowPlacement,
        row: &ResolvedRow,
        geometry: &MenuGeometry,
        theme: &Theme,
        window: &Window,
        context: &Context<'_, Self>,
    ) -> AnyElement {
        let RowPlacement { depth, index, top, look, .. } = *placement;
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let inner_left = HIGHLIGHT_INSET - 1.0;
        let inner_width = geometry.width - 2.0 * HIGHLIGHT_INSET;
        let is_enabled = row.action != RowAction::Disabled;
        let text_color = match (row.is_implemented, is_enabled) {
            (false, _) => colors.not_implemented_text,
            (true, true) => colors.text_secondary,
            (true, false) => colors.text_disabled,
        };
        let mut element = div()
            .id(ElementId::NamedInteger(format!("menu-{depth}-row").into(), u64::try_from(index).unwrap_or(u64::MAX)))
            .debug_selector(move || format!("menu-{depth}-row-{index}"))
            .absolute()
            .top(px(top - 1.0))
            .left(px(inner_left))
            .w(px(inner_width))
            .h(px(metrics.menu_row_height.get()))
            .border_1()
            .border_color(transparent_black())
            .text_color(to_color(text_color));
        element = element.children(render_row_content(row, placement, geometry, theme, window));
        if let Some(tooltip) = &row.tooltip {
            element = element.tooltip(TooltipView::builder(tooltip.clone()));
        }
        if !is_enabled || row.action == RowAction::Inform {
            return element.into_any_element();
        }
        let highlighted_text = if row.is_implemented { colors.text_primary } else { colors.not_implemented_text };
        let (fill, border, text) = (to_color(colors.highlight_fill), to_color(colors.highlight_border), to_color(highlighted_text));
        element = match look {
            RowLook::Highlighted => element.bg(fill).border_color(border).text_color(text),
            RowLook::FollowsPointer => element.hover(move |style| style.bg(fill).border_color(border).text_color(text)),
            RowLook::Plain => element,
        };
        let opens_submenu = row.action == RowAction::OpenSubmenu;
        element = element.on_hover(context.listener(move |this, hovered: &bool, _, context| {
            if *hovered {
                this.hover_row(depth, index, opens_submenu, context);
            } else {
                this.leave_row(depth, index);
            }
        }));
        match row.action {
            RowAction::Run => {
                element =
                    element.on_click(context.listener(move |this, _, event_window, event_context| this.choose((depth, index), event_window, event_context)));
            }
            RowAction::Choose(choice) => {
                element =
                    element.on_click(context.listener(move |this, _, event_window, event_context| this.choose_choice(choice, event_window, event_context)));
            }
            RowAction::Disabled | RowAction::Inform | RowAction::OpenSubmenu | RowAction::Separator => {}
        }
        element.into_any_element()
    }
}

/// A menu along the open path, ready to be drawn.
struct PlacedMenu {
    /// Its panel.
    panel: AnyElement,
    /// Where the panel goes in the window.
    place: Bounds<Pixels>,
    /// The top of the row whose submenu is open, from the top of the panel.
    open_row_top: Option<Pixels>,
    /// The top of the row that the box beside the menu is level with, from the top of the panel.
    side_top: Pixels,
}

/// Where a row goes and how it is drawn.
#[derive(Debug, Clone, Copy)]
struct RowPlacement {
    /// The depth of the row's menu along the open path.
    depth: usize,
    /// The row's index in its menu.
    index: usize,
    /// The row's top, from the menu's top border.
    top: f32,
    /// How it is highlighted.
    look: RowLook,
    /// Whether its label begins with its number, which is underlined.
    is_numbered: bool,
}

/// How a row is highlighted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowLook {
    /// It is, because the keys went to it or its submenu is open.
    Highlighted,
    /// It is while the pointer is on it.
    FollowsPointer,
    /// It is not, because the keys went to another row.
    Plain,
}

/// Returns what `row`, which is placed as `placement` says, shows in its highlight box: its icon, its label, its shortcut and the arrow of a submenu.
fn render_row_content(row: &ResolvedRow, placement: &RowPlacement, geometry: &MenuGeometry, theme: &Theme, window: &Window) -> Vec<Div> {
    let (inner_left, RowPlacement { depth, index, .. }) = (HIGHLIGHT_INSET - 1.0, *placement);
    let factor = theme.metrics.zoom_factor;
    let top = px(theme.metrics.menu_row_text_top.get());
    let text_at = |left: f32, text: AnyElement| div().absolute().left(px(left - inner_left - 2.0)).top(top).whitespace_nowrap().child(text);
    let is_enabled = row.action != RowAction::Disabled;
    let icon = row
        .icon
        .map(|name| render_row_icon(name, is_enabled, row.is_implemented, theme, window).left(px(ICON_LEFT * factor - inner_left - 1.0 - 1.0)).top(top));
    let shortcut = row.shortcut.clone().map(|shortcut| text_at(geometry.shortcut_left, shortcut.into_any_element()));
    let label = if placement.is_numbered { with_first_underlined(&row.label) } else { row.label.clone().into_any_element() };
    let arrow = row.has_arrow.then(|| {
        let shape = render_submenu_arrow(row.is_implemented, theme, window).right(px((ARROW_RIGHT - 8.0) * factor - HIGHLIGHT_INSET)).top(top);
        if is_enabled { shape } else { shape.opacity(DISABLED_ICON_OPACITY).debug_selector(|| "submenu-arrow-dimmed".to_owned()) }
    });
    icon.into_iter()
        .chain([text_at(geometry.label_left, label).debug_selector(move || format!("menu-{depth}-label-{index}"))])
        .chain(shortcut)
        .chain(arrow)
        .collect()
}

/// Returns `label` with a line under its first character.
fn with_first_underlined(label: &SharedString) -> AnyElement {
    let underlined = HighlightStyle { underline: Some(UnderlineStyle { thickness: px(1.0), ..UnderlineStyle::default() }), ..HighlightStyle::default() };
    let first = label.chars().next().map_or(0, char::len_utf8);
    StyledText::new(label.clone()).with_highlights([(0..first, underlined)]).into_any_element()
}

/// Returns how far the tab with the title rises above its menu, whose upper border the two share.
fn title_rise(theme: &Theme) -> Pixels {
    px(theme.metrics.titled_menu_tab_height.get() - 1.0)
}

/// Returns the tab with `title` that stands above a menu.
fn render_title(title: &'static str, theme: &Theme) -> Div {
    popup_panel(theme)
        .debug_selector(|| "menu-title".to_owned())
        .h(px(theme.metrics.titled_menu_tab_height.get()))
        .px(px(theme.metrics.titled_menu_tab_inset.get()))
        .flex()
        .items_center()
        .shadow_none()
        .text_color(to_color(theme.colors.text_primary))
        .child(title)
}

/// Returns the box of the menu panel at `depth`, `width` by `height` with its border included.
fn render_panel_frame(depth: usize, width: f32, height: f32, theme: &Theme) -> Stateful<Div> {
    popup_panel(theme).id(ElementId::Name(format!("menu-{depth}").into())).debug_selector(move || format!("menu-{depth}")).relative().w(px(width)).h(px(height))
}

/// Returns the framed arrow at the end of the row whose top is `top`, which points at what stands beside the menu (QUICKACT-010).
fn render_side_arrow(top: f32, theme: &Theme, window: &Window) -> AnyElement {
    let metrics = &theme.metrics;
    let side = metrics.quick_action_arrow_size.get() * metrics.zoom_factor;
    div()
        .debug_selector(|| "menu-side-arrow".to_owned())
        .absolute()
        .top(px(top - 1.0 - (side - metrics.menu_row_height.get()) / 2.0))
        .right_0()
        .size(px(side))
        .border_1()
        .border_color(to_color(theme.colors.quick_action_arrow_border))
        .bg(to_color(theme.colors.menu_fill))
        .flex()
        .items_center()
        .justify_center()
        .child(icon_of_size("submenu-arrow", metrics.icon_size, window))
        .into_any_element()
}

/// Returns the separator `index` of the menu at `depth`, whose slot starts at `top`: a line from `left`, counted from the menu's outer edge, to just before the
/// right border.
fn render_separator((depth, index): (usize, usize), (left, top): (f32, f32), geometry: &MenuGeometry, theme: &Theme) -> AnyElement {
    let line_left = left - 1.0;
    div()
        .debug_selector(move || format!("menu-{depth}-line-{index}"))
        .absolute()
        .top(px(top - 1.0 + (theme.metrics.menu_separator_height.get() / 2.0).floor()))
        .left(px(line_left))
        .w(px(geometry.width - 1.0 - line_left - 4.0 - 1.0))
        .h(px(1.0))
        .bg(to_color(theme.colors.separator))
        .into_any_element()
}

/// Returns the icon `name` of a row, for its caller to place: dimmed when the row is not `is_enabled`, and under the
/// icon wash when the row is not `is_implemented` (NOTDONE-001, NOTDONE-003).
fn render_row_icon(name: &str, is_enabled: bool, is_implemented: bool, theme: &Theme, window: &Window) -> Div {
    let mut icon_element = icon_of_size(name, theme.metrics.icon_size, window);
    if !is_enabled {
        icon_element = icon_element.opacity(DISABLED_ICON_OPACITY);
    }
    let mut square = div().absolute().size(to_pixels(theme.metrics.icon_size)).child(icon_element);
    if !is_implemented {
        square = square.child(div().absolute().inset_0().bg(to_color(theme.colors.not_implemented_icon_wash)));
    }
    square
}

/// Returns the arrow of a submenu row, for its caller to place. When the row is not `is_implemented`, the arrow
/// has the red of the label (NOTDONE-002).
fn render_submenu_arrow(is_implemented: bool, theme: &Theme, window: &Window) -> Div {
    let square = div().absolute().size(to_pixels(theme.metrics.icon_size));
    if is_implemented {
        return square.child(icon_of_size("submenu-arrow", theme.metrics.icon_size, window));
    }
    let (left, top, width, height) = ARROW_GLYPH_BOX;
    let [left, top, width, height] = [left, top, width, height].map(|length| length * theme.metrics.zoom_factor);
    let shape = triangle(|bounds| [bounds.origin, point(bounds.right(), bounds.center().y), bounds.bottom_left()], to_color(theme.colors.not_implemented_text));
    let glyph = div().debug_selector(|| "submenu-arrow-not-implemented".to_owned()).absolute().left(px(left)).top(px(top)).w(px(width)).h(px(height));
    square.child(glyph.child(shape.size_full()))
}

/// Returns the characters that `event` types, or `None` when it is a key for something else. `AltGr`, which some keyboards need for a character, comes as Ctrl
/// and Alt together.
fn typed_text(event: &KeyDownEvent) -> Option<&str> {
    let modifiers = event.keystroke.modifiers;
    let types = modifiers.control == modifiers.alt && !modifiers.platform;
    event.keystroke.key_char.as_deref().filter(|text| types && !text.is_empty() && !text.contains(char::is_control))
}

/// Returns where the first available row of `items` is whose arguments `is_wanted` picks: the rows whose submenus lead to it, and its own place in the last
/// one.
fn place_of_row(items: &[MenuItem], is_wanted: &impl Fn(&CommandArguments) -> bool) -> Option<(Vec<usize>, usize)> {
    items.iter().enumerate().find_map(|(index, item)| {
        if matches!(item, MenuItem::CommandRow(row) if row.is_available && is_wanted(&row.arguments)) {
            return Some((Vec::new(), index));
        }
        let (mut parents, row) = place_of_row(item.submenu_items()?, is_wanted)?;
        parents.insert(0, index);
        Some((parents, row))
    })
}

/// Returns the row of the submenu `label`, resolved, on which a click does `action`.
fn submenu_row(label: &'static str, action: RowAction, is_implemented: bool, app: &App) -> ResolvedRow {
    ResolvedRow { action, label: label.into(), shortcut: None, icon: submenu_icon(label, app), is_implemented, has_arrow: true, tooltip: None }
}

/// Returns `item`, which `is_in_submenu` or in the menu itself, resolved against the registered commands.
fn resolve_row(item: &MenuItem, is_in_submenu: bool, app: &App) -> ResolvedRow {
    let is_implemented = CommandDispatcher::is_menu_item_implemented(app, item);
    match item {
        MenuItem::Command(id) | MenuItem::DisabledCommand(id) => {
            let command = CommandDispatcher::command(app, *id);
            let is_enabled = matches!(item, MenuItem::Command(_)) && CommandDispatcher::is_enabled(app, *id);
            ResolvedRow {
                action: if is_enabled { RowAction::Run } else { RowAction::Disabled },
                label: if is_in_submenu { CommandDispatcher::label_in_submenu(app, *id) } else { CommandDispatcher::label(app, *id) },
                shortcut: command.as_ref().and_then(|command| command.shortcut).map(SharedString::from),
                icon: command.as_ref().and_then(|command| command.icon),
                is_implemented,
                has_arrow: false,
                tooltip: None,
            }
        }
        MenuItem::CommandRow(row) => {
            let plain = resolve_row(&MenuItem::Command(row.command), is_in_submenu, app);
            let action = match (row.is_information, row.is_available, row.children.is_empty()) {
                (true, _, _) => RowAction::Inform,
                (false, true, true) => plain.action,
                (false, true, false) => RowAction::OpenSubmenu,
                (false, false, _) => RowAction::Disabled,
            };
            ResolvedRow {
                action,
                is_implemented,
                has_arrow: action == RowAction::OpenSubmenu,
                label: row.shown_label().map_or(plain.label, |label| label.to_owned().into()),
                icon: if row.is_checked.is_some() {
                    row.is_checked.and_then(|is_checked| is_checked.then_some(CHECK_ICON))
                } else {
                    row.icon.or_else(|| plain.icon.filter(|_| row.shows_icon))
                },
                shortcut: plain.shortcut.filter(|_| row.shows_shortcut),
                tooltip: row.tooltip.clone().map(SharedString::from),
            }
        }
        MenuItem::Submenu { label, .. } => submenu_row(label, RowAction::OpenSubmenu, is_implemented, app),
        MenuItem::EmptySubmenu { label } => submenu_row(label, RowAction::Disabled, is_implemented, app),
        MenuItem::Separator => ResolvedRow {
            action: RowAction::Separator,
            label: SharedString::default(),
            shortcut: None,
            icon: None,
            is_implemented,
            has_arrow: false,
            tooltip: None,
        },
    }
}

impl Render for MenuPopup {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let theme = match (self.title, &self.over_text) {
            (Some(_), _) => theme.of_titled_menu(),
            (None, Some(_)) => theme.of_quick_action_menu(),
            (None, None) => theme,
        };
        let theme = theme.over_text_at(self.zoom.factor());
        let entity = context.entity().downgrade();
        let press_beside = self.press_beside.clone();
        let backdrop = popup_backdrop(window, move |event, mouse_window, app| {
            if entity.update(app, |this, mouse_context| this.dismiss(mouse_window, mouse_context)).is_err() {
                tracing::debug!("the menu closed before its backdrop was pressed");
            }
            if let Some(owner) = &press_beside {
                owner.hand_on(event, mouse_window, app);
            }
        });
        let mut root = div().id("menu-popup").track_focus(self.focus.handle()).on_key_down(context.listener(Self::key_down)).child(backdrop);
        if let Some(panel) = self.render_choice_panel(&theme, window, context) {
            return root.child(deferred(anchored().position(self.origin).snap_to_window().child(panel)).with_priority(2));
        }
        let mut parent = None;
        let mut depth = 0;
        let mut last_menu = None;
        while let Some(PlacedMenu { panel, place, open_row_top, side_top }) = self.render_panel(depth, parent, &theme, window, context) {
            // The place is inside the window already, so there is nothing left to snap; without it, gpui may turn a panel over that ends at the window's edge.
            root = root.child(deferred(anchored().position(place.origin).snap_to_window().child(panel)).with_priority(2 + depth));
            if let Some(title) = self.title.filter(|_| depth == 0) {
                let above = point(place.left(), place.top() - title_rise(&theme));
                root = root.child(deferred(anchored().position(above).child(render_title(title, &theme))).with_priority(3));
            }
            let gap = if self.title.is_some() { px(theme.metrics.titled_menu_side_gap.get() + 1.0) } else { px(0.0) };
            let with_gap = Bounds::new(point(place.left() - gap, place.top()), size(place.size.width + gap * 2.0, place.size.height));
            last_menu = Some((with_gap, side_top));
            let Some(row_top) = open_row_top else { break };
            parent = Some((place, row_top));
            depth += 1;
        }
        if let (Some(side), Some(menu)) = (self.side.clone(), last_menu) {
            root = root.child(deferred(render_side(&side, menu, self.link, window, context)).with_priority(3 + depth));
        }
        root
    }
}

/// Returns `side`, whose link number `link` is marked, beside a menu: its place, and the top of the row in there that `side` is level with.
fn render_side(side: &MenuSide, (menu, side_top): (Bounds<Pixels>, Pixels), link: Option<usize>, window: &mut Window, app: &mut App) -> AnyElement {
    let (room, upper_edge) = (window.viewport_size(), to_pixels(ActiveTheme::of(app).metrics.menu_strip_height));
    // The box takes the presses, which would close the menu beneath it.
    let mut content = div().occlude().child(side.render(room_beside(menu, upper_edge, room), link, window, app)).into_any_element();
    let placed = canvas(
        move |_, prepaint_window, prepaint_app| {
            let taken = content.layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), prepaint_window, prepaint_app);
            let origin = place_beside_menu(menu, menu.top() + side_top, upper_edge, taken, room);
            content.prepaint_at(origin, prepaint_window, prepaint_app);
            content
        },
        |_, mut drawn, paint_window, paint_app| drawn.paint(paint_window, paint_app),
    );
    placed.absolute().size_0().into_any_element()
}
