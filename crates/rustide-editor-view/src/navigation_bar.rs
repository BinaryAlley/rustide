//! The navigation bar above the text: its three drop-down boxes and their lists (DOCWELL-020 to DOCWELL-048).

use std::{
    cell::Cell,
    cmp::{Ordering, Reverse},
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    AnyElement, App, Bounds, BoxShadow, Context, Div, ElementId, FocusHandle, Hsla, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, ScrollDelta, ScrollEvent, StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity,
    Window, anchored, canvas, deferred, div, point, prelude::FluentBuilder as _, px, transparent_black,
};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_editor::{NavigationMember, NavigationType};
use rustide_language::Accessibility;
use rustide_text::{ByteOffset, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, CommandHandler, RowHighlight, Setting, SettingsRegistry, SolutionService, TooltipView, dotted_outline, icon,
    pointer_capture, popup_backdrop, project_icon, text_width, to_color, to_pixels, triangle,
};
use rustide_workspace::{NodeKind, ProjectKind};
use serde_json::{Value, json};

use crate::{
    EditorView,
    completion_commands::PATH_PARAMETER,
    completion_list_view::{accessibility_name, kind_name},
    completion_popup::{icon_name, overlay_icon},
    editor_commands::{KEY_CONTEXT, target_editor},
    editor_geometry::{row_thumb, to_count, to_float},
    editor_navigation::NavigationReport,
    editor_view::PlaceToShow,
};

/// The setting that shows or hides the navigation bar (DOCWELL-047, OPTEDITOR-007).
pub(crate) const SHOW_NAVIGATION_BAR: Setting<bool> = Setting {
    name: "editor.navigation-bar",
    default: true,
    description: "Whether a code document shows the navigation bar above its text, with its project, type and member drop-down boxes.",
};

/// The key context of the commands that work while the keyboard focus is on a navigation bar box: the editor's, with the bar's.
const BAR_KEY_CONTEXT: &str = "Editor && NavigationBar";

/// The key context of the commands that work while a navigation list is open.
const LIST_KEY_CONTEXT: &str = "Editor && NavigationBar && NavigationList";

/// The key context an element holds while the keyboard focus is on a navigation bar box.
const BAR_KEY_CONTEXT_ON_ELEMENT: &str = "Editor NavigationBar";

/// The key context an element holds while a navigation list is open.
const LIST_KEY_CONTEXT_ON_ELEMENT: &str = "Editor NavigationBar NavigationList";

/// How many rows one notch of the wheel scrolls a navigation list.
const ROWS_PER_NOTCH: isize = 3;

/// How many of a list's longest rows are measured to size it. Measuring every row of a long list would cost a text layout per row each time the list is sized.
const MEASURED_ROWS: usize = 32;

/// The command that focuses the navigation bar's project box (DOCWELL-047, EDITOR-115).
const FOCUS_NAVIGATION_BAR: CommandId = CommandId::new("editor.focus-navigation-bar");

/// The command that opens the list of a box.
const OPEN_NAVIGATION_LIST: CommandId = CommandId::new("editor.navigation-bar.open");

/// The command that closes an open navigation list and returns the focus to the text.
const CLOSE_NAVIGATION_LIST: CommandId = CommandId::new("editor.navigation-bar.close");

/// The command that highlights the next row of an open navigation list.
const SELECT_NEXT_ROW: CommandId = CommandId::new("editor.navigation-bar.select-next");

/// The command that highlights the previous row of an open navigation list.
const SELECT_PREVIOUS_ROW: CommandId = CommandId::new("editor.navigation-bar.select-previous");

/// The command that chooses a row of an open navigation list.
const CHOOSE_NAVIGATION_ROW: CommandId = CommandId::new("editor.navigation-bar.choose");

/// The command that scrolls an open navigation list.
const SCROLL_NAVIGATION_LIST: CommandId = CommandId::new("editor.navigation-bar.scroll");

/// The command that moves the keyboard focus to the next navigation bar box.
const NEXT_NAVIGATION_BOX: CommandId = CommandId::new("editor.navigation-bar.next-box");

/// The command that moves the keyboard focus to the previous navigation bar box.
const PREVIOUS_NAVIGATION_BOX: CommandId = CommandId::new("editor.navigation-bar.previous-box");

/// The command that returns the keyboard focus from the navigation bar to the text.
const LEAVE_NAVIGATION_BAR: CommandId = CommandId::new("editor.navigation-bar.leave");

/// The command of the split button at the right end of the navigation bar (DOCWELL-022); splitting is not built yet.
const SPLIT_EDITOR: CommandId = CommandId::new("window.split-editor");

/// The input of the command that opens a box's list.
const OPEN_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "box",
        description: "Which box's list to open: project, type or member. The focused box when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of the command that chooses a row.
const CHOOSE_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "index",
        description: "The 0-based position of the row in the open list, as the state navigationBar lists it; the highlighted row when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of the command that scrolls a list.
const SCROLL_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "rows",
        description: "How many rows to scroll: down when positive, up when negative.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// Which box of the navigation bar (DOCWELL-042).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NavigationBox {
    /// The project the file belongs to.
    Project,
    /// The type the caret is in, or the nearest one when it is in none (DOCWELL-042).
    Type,
    /// The member of that type the caret is in, or the nearest one when it is in none (DOCWELL-042).
    Member,
}

impl NavigationBox {
    /// All boxes, from left to right.
    const ALL: [Self; 3] = [Self::Project, Self::Type, Self::Member];

    /// Returns the name the state and the command arguments use.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Type => "type",
            Self::Member => "member",
        }
    }

    /// Returns the box called `name`, or `None` when there is no such box.
    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|each| each.name() == name)
    }

    /// Returns the position of the box among the three, from left to right.
    const fn style_index(self) -> usize {
        match self {
            Self::Project => 0,
            Self::Type => 1,
            Self::Member => 2,
        }
    }

    /// Returns the name automation and tests find the box by.
    const fn selector(self) -> &'static str {
        match self {
            Self::Project => "navigation-box-project",
            Self::Type => "navigation-box-type",
            Self::Member => "navigation-box-member",
        }
    }

    /// Returns the tooltip of the box (EDITOR-115).
    const fn tooltip(self) -> &'static str {
        match self {
            Self::Project => "Project (Ctrl+F2): the project the file belongs to.",
            Self::Type => "Type (Ctrl+F2): the type the caret is in, or the nearest one.",
            Self::Member => "Member (Ctrl+F2): the member the caret is in, or the nearest one.",
        }
    }
}

/// What choosing a navigation row does (DOCWELL-044).
#[derive(Debug, Clone, PartialEq, Eq)]
enum NavigationChoice {
    /// Makes the project with this path the one the first box shows.
    Project(Option<PathBuf>),
    /// Puts the caret at this offset.
    Caret(ByteOffset),
}

/// A value shown in a navigation box or listed in a navigation list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct NavigationEntry {
    /// The text shown and listed.
    text: String,
    /// The plain name, which members and types are ordered by.
    sort_name: String,
    /// The kind name shown to automation.
    kind: &'static str,
    /// Who may use the item, which chooses the overlay of its icon.
    accessibility: Accessibility,
    /// The icon shown.
    icon: &'static str,
    /// Whether the accessibility overlay is drawn over the icon; projects have none.
    has_overlay: bool,
    /// What choosing the entry does.
    choice: NavigationChoice,
}

impl NavigationEntry {
    /// Returns the entry as the state of a box shows it.
    fn box_value(&self) -> Value {
        json!({
            "name": self.text,
            "kind": self.kind,
            "accessibility": accessibility_name(self.accessibility),
            "icon": self.icon,
        })
    }

    /// Returns the entry as the state of an open list shows it.
    fn list_value(&self) -> Value {
        json!({
            "text": self.text,
            "kind": self.kind,
            "accessibility": accessibility_name(self.accessibility),
            "icon": self.icon,
        })
    }
}

/// The text and caret a navigation list was built for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct NavigationListKey {
    /// The version of the text, or `None` while it is not open.
    version: Option<TextVersion>,
    /// The caret's offset when the list was built.
    caret: ByteOffset,
    /// The project chosen from the project list.
    selected_project: Option<PathBuf>,
    /// The version of the solution tree, or `None` while no solution is open.
    tree_version: Option<u64>,
}

/// A drag of an open list's scroll bar thumb under way.
#[derive(Debug, Clone, Copy)]
struct ThumbDrag {
    /// Where the pointer pressed the thumb.
    press_y: Pixels,
    /// The first visible row when the drag started.
    start_row: usize,
    /// How many rows the list moves for each pixel the pointer moves.
    rows_per_pixel: f32,
}

/// A navigation list that is open.
#[derive(Debug, Clone)]
struct OpenNavigationList {
    /// The box whose list is open.
    box_kind: NavigationBox,
    /// The rows, in the order in which the list shows them.
    entries: Vec<NavigationEntry>,
    /// The text and caret the rows were built for.
    key: NavigationListKey,
    /// The highlighted row, by the pointer or the keys.
    highlight: RowHighlight,
    /// The first visible row.
    first_row: usize,
    /// How wide the widest row's text is, measured when the list was first drawn.
    item_width: Option<f32>,
    /// The drag of the scroll bar's thumb, while one is under way.
    scroll_drag: Option<ThumbDrag>,
}

/// Where the keyboard focus goes with the next drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavigationFocus {
    /// On the navigation bar's focused box, or on its open list.
    Bar,
    /// On the text.
    Text,
}

/// The navigation bar's state of one editor: the focus, the open list and the chosen project.
#[derive(Debug)]
pub(crate) struct NavigationBarState {
    /// The focus handle of the bar while the keyboard focus is on it (DOCWELL-047).
    focus_handle: FocusHandle,
    /// The box the keyboard focus is on, or the box whose list is open.
    focused_box: Option<NavigationBox>,
    /// The open list.
    open: Option<OpenNavigationList>,
    /// The project chosen from the project list, or `None` for the first project the file belongs to.
    selected_project: Option<PathBuf>,
    /// Where the project box was drawn last.
    project_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Where the type box was drawn last.
    type_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Where the member box was drawn last.
    member_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Where the keyboard focus goes with the next drawing.
    wanted_focus: Option<NavigationFocus>,
    /// The editor, to be drawn again after a box recorded where it was drawn.
    view: WeakEntity<EditorView>,
}

impl NavigationBarState {
    /// Creates the navigation bar state of the editor that `context` updates.
    pub(crate) fn new(context: &mut Context<'_, EditorView>) -> Self {
        Self {
            focus_handle: context.focus_handle(),
            focused_box: None,
            open: None,
            selected_project: None,
            project_bounds: Rc::new(Cell::new(None)),
            type_bounds: Rc::new(Cell::new(None)),
            member_bounds: Rc::new(Cell::new(None)),
            wanted_focus: None,
            view: context.weak_entity(),
        }
    }

    /// Returns where `kind` recorded that it was drawn.
    fn bounds_of(&self, kind: NavigationBox) -> Rc<Cell<Option<Bounds<Pixels>>>> {
        match kind {
            NavigationBox::Project => Rc::clone(&self.project_bounds),
            NavigationBox::Type => Rc::clone(&self.type_bounds),
            NavigationBox::Member => Rc::clone(&self.member_bounds),
        }
    }
}

/// What a navigation command does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavigationAction {
    /// Focuses the project box (DOCWELL-047).
    Focus,
    /// Opens the list of a box.
    Open,
    /// Closes an open list and returns the focus to the text.
    Close,
    /// Highlights the next row.
    SelectNext,
    /// Highlights the previous row.
    SelectPrevious,
    /// Chooses a row.
    Choose,
    /// Scrolls the list.
    Scroll,
    /// Moves the keyboard focus to the next box.
    NextBox,
    /// Moves the keyboard focus to the previous box.
    PreviousBox,
    /// Returns the keyboard focus to the text.
    Leave,
}

/// One navigation command's registration: its identifier, label, shortcut text, key context, parameters and action.
struct NavigationCommand {
    /// The command's identifier.
    id: CommandId,
    /// The label the command search and menus show.
    label: &'static str,
    /// The shortcut text, if it has one.
    shortcut: Option<&'static str>,
    /// Other shortcut texts.
    more_shortcuts: &'static [&'static str],
    /// The key context in which its shortcuts work.
    context: &'static str,
    /// Its input.
    parameters: &'static [CommandParameter],
    /// What it does.
    action: NavigationAction,
}

/// Every navigation bar command.
const NAVIGATION_COMMANDS: [NavigationCommand; 10] = [
    NavigationCommand {
        id: FOCUS_NAVIGATION_BAR,
        label: "Focus Navigation Bar",
        shortcut: Some("Ctrl+F2"),
        more_shortcuts: &["Ctrl+Alt+Up Arrow", "Ctrl+Alt+Down Arrow"],
        context: KEY_CONTEXT,
        parameters: &[PATH_PARAMETER],
        action: NavigationAction::Focus,
    },
    NavigationCommand {
        id: OPEN_NAVIGATION_LIST,
        label: "Open Navigation Bar List",
        shortcut: Some("Enter"),
        more_shortcuts: &["Down Arrow"],
        context: BAR_KEY_CONTEXT,
        parameters: OPEN_PARAMETERS,
        action: NavigationAction::Open,
    },
    NavigationCommand {
        id: CLOSE_NAVIGATION_LIST,
        label: "Close Navigation Bar List",
        shortcut: Some("Esc"),
        more_shortcuts: &[],
        context: LIST_KEY_CONTEXT,
        parameters: &[PATH_PARAMETER],
        action: NavigationAction::Close,
    },
    NavigationCommand {
        id: SELECT_NEXT_ROW,
        label: "Next Navigation Bar Row",
        shortcut: Some("Down Arrow"),
        more_shortcuts: &[],
        context: LIST_KEY_CONTEXT,
        parameters: &[PATH_PARAMETER],
        action: NavigationAction::SelectNext,
    },
    NavigationCommand {
        id: SELECT_PREVIOUS_ROW,
        label: "Previous Navigation Bar Row",
        shortcut: Some("Up Arrow"),
        more_shortcuts: &[],
        context: LIST_KEY_CONTEXT,
        parameters: &[PATH_PARAMETER],
        action: NavigationAction::SelectPrevious,
    },
    NavigationCommand {
        id: CHOOSE_NAVIGATION_ROW,
        label: "Choose Navigation Bar Row",
        shortcut: Some("Enter"),
        more_shortcuts: &[],
        context: LIST_KEY_CONTEXT,
        parameters: CHOOSE_PARAMETERS,
        action: NavigationAction::Choose,
    },
    NavigationCommand {
        id: SCROLL_NAVIGATION_LIST,
        label: "Scroll Navigation Bar List",
        shortcut: None,
        more_shortcuts: &[],
        context: LIST_KEY_CONTEXT,
        parameters: SCROLL_PARAMETERS,
        action: NavigationAction::Scroll,
    },
    NavigationCommand {
        id: NEXT_NAVIGATION_BOX,
        label: "Next Navigation Bar Box",
        shortcut: Some("Tab"),
        more_shortcuts: &[],
        context: BAR_KEY_CONTEXT,
        parameters: &[PATH_PARAMETER],
        action: NavigationAction::NextBox,
    },
    NavigationCommand {
        id: PREVIOUS_NAVIGATION_BOX,
        label: "Previous Navigation Bar Box",
        shortcut: Some("Shift+Tab"),
        more_shortcuts: &[],
        context: BAR_KEY_CONTEXT,
        parameters: &[PATH_PARAMETER],
        action: NavigationAction::PreviousBox,
    },
    NavigationCommand {
        id: LEAVE_NAVIGATION_BAR,
        label: "Leave Navigation Bar",
        shortcut: Some("Esc"),
        more_shortcuts: &[],
        context: BAR_KEY_CONTEXT,
        parameters: &[PATH_PARAMETER],
        action: NavigationAction::Leave,
    },
];

/// Registers the navigation bar's setting, its commands and the split button's command.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the setting or one of the commands is already registered.
pub(crate) fn register_navigation_bar(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &SHOW_NAVIGATION_BAR).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
    for command in &NAVIGATION_COMMANDS {
        let id = command.id;
        let mut registered = Command::new(id, command.label).with_parameters(command.parameters).with_shortcut_context(command.context);
        if let Some(shortcut) = command.shortcut {
            registered = registered.with_shortcut(shortcut);
        }
        if !command.more_shortcuts.is_empty() {
            registered = registered.with_more_shortcuts(command.more_shortcuts);
        }
        if command.action == NavigationAction::Focus {
            registered = registered.with_preferred_context(KEY_CONTEXT);
            CommandDispatcher::set_enablement(app, id, Rc::new(|enabled_app| target_editor(None, enabled_app).is_ok()));
        }
        CommandDispatcher::register(app, registered, Some(handler_for(command.action)))?;
    }
    CommandDispatcher::register(app, Command::new(SPLIT_EDITOR, "Split Editor").with_icon("split-editor").not_implemented(), None)
}

/// Returns the handler that runs `action` on the target editor.
fn handler_for(action: NavigationAction) -> CommandHandler {
    Rc::new(move |arguments: &CommandArguments, app: &mut App| {
        let editor = target_editor(arguments.get("path"), app)?;
        editor.update(app, |view, context| {
            if !view.navigation_bar_is_visible(context) {
                return Err("The navigation bar is not available.".to_owned());
            }
            match action {
                NavigationAction::Focus => view.focus_navigation_bar(context),
                NavigationAction::Open => {
                    let box_kind = match arguments.get("box") {
                        Some(name) => {
                            NavigationBox::from_name(name).ok_or_else(|| format!("{name} is not a navigation bar box; write project, type or member"))?
                        }
                        None => view.navigation.focused_box.ok_or_else(|| "No navigation bar box has the keyboard focus.".to_owned())?,
                    };
                    view.open_navigation_box(box_kind, context)
                }
                NavigationAction::Close => view.close_navigation_list(context),
                NavigationAction::SelectNext => view.select_navigation_row(true, context),
                NavigationAction::SelectPrevious => view.select_navigation_row(false, context),
                NavigationAction::Choose => {
                    let index =
                        arguments.get("index").map(|text| text.parse::<usize>().map_err(|_| format!("index {text} is not a whole number"))).transpose()?;
                    view.choose_navigation_row(index, context)
                }
                NavigationAction::Scroll => {
                    let rows = arguments.get("rows").unwrap_or_default().parse::<isize>().map_err(|_| "rows must be a whole number".to_owned())?;
                    if view.navigation.open.is_none() {
                        return Err("No navigation list is open.".to_owned());
                    }
                    view.scroll_navigation_list(rows, context);
                    Ok(())
                }
                NavigationAction::NextBox => view.focus_navigation_box_after(true, context),
                NavigationAction::PreviousBox => view.focus_navigation_box_after(false, context),
                NavigationAction::Leave => view.leave_navigation_bar(context),
            }
        })
    })
}

/// Runs `command` with `arguments`, as a click in the navigation bar does.
fn run_command(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "a navigation bar control was used");
}

/// Returns the rows of the project list for the file at `path`: every project of the solution it belongs to (DOCWELL-046).
fn project_entries(path: &Path, app: &App) -> Vec<NavigationEntry> {
    let Some(solution) = SolutionService::main(app) else { return Vec::new() };
    let solution = solution.read(app);
    let Some(tree) = solution.tree() else { return Vec::new() };
    tree.projects_of(path)
        .into_iter()
        .filter_map(|node_id| {
            let node = tree.node(node_id)?;
            let icon = match node.kind() {
                NodeKind::Project(kind) => project_icon(kind),
                NodeKind::FailedProject => project_icon(ProjectKind::Other),
                NodeKind::Solution
                | NodeKind::SolutionFolder
                | NodeKind::Dependencies
                | NodeKind::DependencyGroup(_)
                | NodeKind::Dependency(_)
                | NodeKind::PropertiesFolder
                | NodeKind::WebRootFolder
                | NodeKind::Folder
                | NodeKind::File(_) => return None,
            };
            Some(NavigationEntry {
                text: node.text().to_owned(),
                sort_name: node.text().to_owned(),
                kind: "project",
                accessibility: Accessibility::Public,
                icon,
                has_overlay: false,
                choice: NavigationChoice::Project(node.path().cloned()),
            })
        })
        .collect()
}

/// Returns the entry of a type for the navigation bar and its list.
fn type_entry(navigation_type: &NavigationType) -> NavigationEntry {
    NavigationEntry {
        text: navigation_type.full_name.clone(),
        sort_name: navigation_type.full_name.clone(),
        kind: kind_name(navigation_type.kind),
        accessibility: navigation_type.accessibility,
        icon: icon_name(navigation_type.kind).unwrap_or("file"),
        has_overlay: true,
        choice: NavigationChoice::Caret(navigation_type.name.start),
    }
}

/// Returns the entry of a member for the navigation bar and its list.
fn member_entry(member: &NavigationMember) -> NavigationEntry {
    NavigationEntry {
        text: member.signature.clone(),
        sort_name: member.name.clone(),
        kind: kind_name(member.kind),
        accessibility: member.accessibility,
        icon: icon_name(member.kind).unwrap_or("file"),
        has_overlay: true,
        choice: NavigationChoice::Caret(member.name_range.start),
    }
}

/// Returns how `first` and `second` order as names: ignoring case, with punctuation such as `_` before digits and letters (DOCWELL-046).
fn compare_names(first: &str, second: &str) -> Ordering {
    let mut left = first.chars().map(rank_of);
    let mut right = second.chars().map(rank_of);
    loop {
        match (left.next(), right.next()) {
            (Some(left_char), Some(right_char)) => {
                let ordering = left_char.cmp(&right_char);
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return Ordering::Equal,
        }
    }
}

/// Returns the rank of `character` in a member's name: punctuation first, then digits, then letters.
fn rank_of(character: char) -> (u8, char) {
    if character.is_alphabetic() {
        (2, character.to_uppercase().next().unwrap_or(character))
    } else if character.is_numeric() {
        (1, character)
    } else {
        (0, character)
    }
}

/// Returns how many rows a list shows at most (DOCWELL-046).
fn max_visible_rows(theme: &Theme) -> usize {
    let border = theme.metrics.navigation_list_border_width.get();
    let row = theme.metrics.navigation_list_row_height.get();
    let limit = theme.metrics.navigation_list_max_height.get();
    to_count(((limit - 2.0 * border) / row).floor()).max(1)
}

/// Returns the first row that shows `highlight`, nearest to `first_row` and in view (DOCWELL-046).
fn first_row_showing(highlight: Option<usize>, first_row: usize, visible: usize, total: usize) -> usize {
    let max_first = total.saturating_sub(visible);
    let mut first = first_row.min(max_first);
    if let Some(index) = highlight {
        if index < first {
            first = index;
        } else if index >= first.saturating_add(visible) {
            first = index.saturating_add(1).saturating_sub(visible);
        }
        first = first.min(max_first);
    }
    first
}

/// Returns the first row that shows the row `highlight` when a list just opened (DOCWELL-046).
fn opening_first_row(highlight: Option<usize>, visible: usize, total: usize) -> usize {
    first_row_showing(highlight, 0, visible, total)
}

/// Which way a triangle points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TriangleDirection {
    /// Apex at the top.
    Up,
    /// Apex at the bottom.
    Down,
}

/// Returns a triangle of `color` that fills a box `width` by `height`.
fn triangle_shape(color: Hsla, direction: TriangleDirection, width: f32, height: f32) -> AnyElement {
    let corners = move |bounds: Bounds<Pixels>| match direction {
        TriangleDirection::Up => [bounds.bottom_left(), point(bounds.center().x, bounds.top()), bounds.bottom_right()],
        TriangleDirection::Down => [bounds.origin, point(bounds.right(), bounds.origin.y), point(bounds.center().x, bounds.bottom())],
    };
    div().w(px(width)).h(px(height)).flex_none().child(triangle(corners, color).size_full()).into_any_element()
}

/// Returns the icon of `entry`, with its accessibility overlay when it has one.
fn entry_icon(entry: &NavigationEntry, theme: &Theme, window: &Window) -> Div {
    let size = to_pixels(theme.metrics.icon_size);
    let mut square = div().relative().flex_none().w(size).h(size).child(icon(entry.icon, window));
    if entry.has_overlay
        && let Some(overlay) = overlay_icon(entry.accessibility)
    {
        square = square.child(div().absolute().top_0().left_0().size_full().flex().items_center().justify_center().child(icon(overlay, window)));
    }
    square
}

/// Returns the arrow a navigation box shows at its right end.
fn box_arrow(theme: &Theme) -> AnyElement {
    let metrics = &theme.metrics;
    div()
        .flex_none()
        .mr(to_pixels(metrics.navigation_box_arrow_right))
        .child(triangle_shape(
            to_color(theme.colors.navigation_box_arrow),
            TriangleDirection::Down,
            metrics.navigation_box_arrow_width.get(),
            metrics.navigation_box_arrow_height.get(),
        ))
        .into_any_element()
}

/// Returns the rows of `entries` shown on the screen, with the index of each.
#[derive(Clone, Copy)]
struct RowDrawing<'entry> {
    /// The entry's index in the whole list.
    index: usize,
    /// The entry.
    entry: &'entry NavigationEntry,
    /// Whether the row is highlighted.
    is_highlighted: bool,
    /// The theme.
    theme: &'entry Theme,
    /// The window.
    window: &'entry Window,
}

/// Where an open list's scroll bar sits.
#[derive(Debug, Clone, Copy)]
struct ScrollBarPlace {
    /// How many rows the list holds.
    total: usize,
    /// How many rows are in view.
    visible: usize,
    /// The first row in view.
    first_row: usize,
    /// The top of the scroll bar's column in the window.
    top: f32,
    /// The height of the scroll bar's column.
    height: f32,
}

/// Returns the panel of an open navigation list, with its rows and scroll bar (DOCWELL-045, DOCWELL-046).
fn navigation_list_panel(
    theme: &Theme,
    width: f32,
    height: f32,
    inner_height: f32,
    row_elements: Vec<AnyElement>,
    scroll_bar: Option<AnyElement>,
) -> AnyElement {
    let metrics = &theme.metrics;
    let border = metrics.navigation_list_border_width.get();
    let padding = metrics.navigation_list_padding.get();
    let row_height = metrics.navigation_list_row_height.get();
    let mut panel = div()
        .id("navigation-list")
        .debug_selector(|| "navigation-list".to_owned())
        .occlude()
        .flex()
        .flex_row()
        .items_start()
        .w(px(width))
        .h(px(height))
        .bg(to_color(theme.colors.navigation_list_fill))
        .border(px(border))
        .border_color(to_color(theme.colors.navigation_list_border))
        .font_family(theme.fonts.user_interface_family)
        .text_size(to_pixels(theme.fonts.user_interface_size))
        .shadow(vec![BoxShadow {
            color: to_color(theme.colors.menu_shadow),
            offset: point(px(theme.metrics.menu_shadow.get() / 2.0), px(theme.metrics.menu_shadow.get() / 2.0)),
            blur_radius: px(theme.metrics.menu_shadow.get() / 2.0),
            spread_radius: px(0.0),
            inset: false,
        }])
        .on_mouse_down(MouseButton::Left, |_, _, press_app| press_app.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, press_app| press_app.stop_propagation())
        .on_scroll(move |event: &ScrollEvent, _, scroll_app| {
            scroll_app.stop_propagation();
            let notches = match event.delta {
                ScrollDelta::Lines(lines) => lines.y,
                ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / (row_height * to_float(ROWS_PER_NOTCH.unsigned_abs())),
            };
            if notches != 0.0 {
                let step = if notches > 0.0 { -ROWS_PER_NOTCH } else { ROWS_PER_NOTCH };
                run_command(SCROLL_NAVIGATION_LIST, &CommandArguments::default().with("rows", step.to_string()), scroll_app);
            }
        })
        .child(div().w(px(padding)).flex_none())
        .child(div().flex().flex_col().flex_1().min_w_0().h(px(inner_height)).overflow_hidden().children(row_elements));
    panel = match scroll_bar {
        Some(bar) => panel.child(bar),
        None => panel.child(div().w(px(padding)).flex_none()),
    };
    panel.into_any_element()
}

/// Returns an element that records where a navigation box was drawn and asks for a drawing again when it moved.
fn box_bounds_recorder(recorded: Rc<Cell<Option<Bounds<Pixels>>>>, view: WeakEntity<EditorView>) -> AnyElement {
    canvas(
        move |bounds, prepaint_window, prepaint_app| {
            let is_new = recorded.get() != Some(bounds);
            recorded.set(Some(bounds));
            if is_new {
                prepaint_window.defer(prepaint_app, move |_, deferred_app| {
                    if view.update(deferred_app, |_, context| context.notify()).is_err() {
                        tracing::debug!("the editor closed before a navigation box recorded its bounds");
                    }
                });
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

impl EditorView {
    /// Returns the navigation bar, or `None` when the setting hides it or the language offers none (DOCWELL-042, DOCWELL-047).
    pub(crate) fn render_navigation_bar(&self, theme: &Theme, window: &Window, app: &App) -> Option<AnyElement> {
        if !self.navigation_bar_is_visible(app) {
            return None;
        }
        let open = self.navigation.open.as_ref().map(|list| list.box_kind);
        let boxes: Vec<AnyElement> =
            NavigationBox::ALL.into_iter().map(|kind| self.render_navigation_box(kind, open == Some(kind), theme, window, app)).collect();
        let implemented = CommandDispatcher::is_implemented(app, SPLIT_EDITOR);
        let wash = (!implemented).then(|| div().absolute().inset_0().bg(to_color(theme.colors.not_implemented_icon_wash)));
        let split = div()
            .id("navigation-split-button")
            .debug_selector(|| "navigation-split-button".to_owned())
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .w(to_pixels(theme.metrics.navigation_split_button_width))
            .h(to_pixels(theme.metrics.navigation_bar_height))
            .bg(to_color(theme.colors.menu_fill))
            .tooltip(TooltipView::builder("Split Editor"))
            .child(div().relative().child(icon("split-editor", window)).children(wash))
            .on_click(|_, _, click_app| run_command(SPLIT_EDITOR, &CommandArguments::default(), click_app));
        Some(
            div()
                .id("navigation-bar")
                .debug_selector(|| "navigation-bar".to_owned())
                .relative()
                .flex_none()
                .flex()
                .flex_row()
                .items_start()
                .track_focus(&self.navigation.focus_handle)
                .key_context(if open.is_some() { LIST_KEY_CONTEXT_ON_ELEMENT } else { BAR_KEY_CONTEXT_ON_ELEMENT })
                .h(to_pixels(theme.metrics.navigation_bar_height))
                .pl(to_pixels(theme.metrics.navigation_bar_left_inset))
                .bg(to_color(theme.colors.navigation_bar_background))
                .font_family(theme.fonts.user_interface_family)
                .text_size(to_pixels(theme.fonts.user_interface_size))
                .text_color(to_color(theme.colors.navigation_box_text))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_1()
                        .min_w_0()
                        .mr(to_pixels(theme.metrics.navigation_split_gap))
                        .gap(to_pixels(theme.metrics.navigation_box_gap))
                        .h(to_pixels(theme.metrics.navigation_box_open_height))
                        .children(boxes),
                )
                .child(split)
                .into_any_element(),
        )
    }

    /// Returns the box `kind`: its fill, icon, text and arrow (DOCWELL-042, DOCWELL-043).
    fn render_navigation_box(&self, kind: NavigationBox, is_open: bool, theme: &Theme, window: &Window, app: &App) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let entry = self.navigation_box_entry(kind, app);
        let is_focused = self.navigation.focused_box == Some(kind) && !is_open;
        let fill = if is_open || is_focused { colors.navigation_box_open_fill } else { colors.navigation_box_fill };
        let hover_fill = to_color(colors.navigation_box_open_fill);
        let mut content = div().flex().flex_row().flex_1().min_w_0().items_center().pl(to_pixels(metrics.navigation_box_icon_left));
        if let Some(entry) = &entry {
            let gap = (metrics.navigation_box_text_left.get() - metrics.navigation_box_icon_left.get() - metrics.icon_size.get()).max(0.0);
            content = content
                .child(entry_icon(entry, theme, window))
                .child(div().ml(px(gap)).flex_1().min_w_0().overflow_hidden().whitespace_nowrap().child(entry.text.clone()));
        } else {
            content = content.child(div().flex_1());
        }
        content = content.child(box_arrow(theme));
        let inner = if is_open {
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(to_pixels(metrics.navigation_box_open_height))
                .bg(to_color(fill))
                .border_1()
                .border_color(to_color(colors.navigation_box_open_border))
        } else {
            let top = metrics.navigation_bar_top_inset.get();
            let mut inner = div().absolute().top(px(top)).left_0().right_0().h(to_pixels(metrics.navigation_box_height)).bg(to_color(fill));
            if !is_focused {
                inner = inner.hover(move |style| style.bg(hover_fill));
            }
            inner
        };
        let inner = inner.flex().flex_row().items_center().child(content).on_mouse_down(MouseButton::Left, move |_, _, click_app| {
            let arguments = CommandArguments::default().with("box", kind.name());
            run_command(OPEN_NAVIGATION_LIST, &arguments, click_app);
        });
        let inner = inner.when(is_focused, |boxed| boxed.child(dotted_outline(to_color(colors.focus_outline)).absolute().top_0().left_0().size_full()));
        let record_bounds = box_bounds_recorder(self.navigation.bounds_of(kind), self.navigation.view.clone());
        let selector = kind.selector();
        div()
            .id(ElementId::Name(selector.into()))
            .debug_selector(move || selector.to_owned())
            .relative()
            .flex_1()
            .min_w_0()
            .h(to_pixels(metrics.navigation_box_open_height))
            .tooltip(TooltipView::builder(kind.tooltip()))
            .child(inner)
            .child(record_bounds)
            .into_any_element()
    }

    /// Returns what the box `kind` shows now, or `None` when it is empty (DOCWELL-042).
    fn navigation_box_entry(&self, kind: NavigationBox, app: &App) -> Option<NavigationEntry> {
        match kind {
            NavigationBox::Project => {
                let entries = project_entries(self.file_path(), app);
                let index = self.project_box_index(&entries)?;
                entries.get(index).cloned()
            }
            NavigationBox::Type => {
                let model = self.model()?;
                let outline = model.navigation_outline()?;
                outline.type_near(model.selection().head).map(type_entry)
            }
            NavigationBox::Member => {
                let model = self.model()?;
                let outline = model.navigation_outline()?;
                let navigation_type = outline.type_near(model.selection().head)?;
                navigation_type.member_near(model.selection().head).map(member_entry)
            }
        }
    }

    /// Returns the index of the project the first box shows among `entries`.
    fn project_box_index(&self, entries: &[NavigationEntry]) -> Option<usize> {
        if entries.is_empty() {
            return None;
        }
        if let Some(selected) = &self.navigation.selected_project
            && let Some(index) = entries.iter().position(|entry| entry.choice == NavigationChoice::Project(Some(selected.clone())))
        {
            return Some(index);
        }
        Some(0)
    }

    /// Returns the rows of `kind`'s list and the index of the row the box shows, in the list's order (DOCWELL-046).
    fn built_navigation_list(&self, kind: NavigationBox, app: &App) -> (Vec<NavigationEntry>, Option<usize>) {
        match kind {
            NavigationBox::Project => {
                let entries = project_entries(self.file_path(), app);
                let index = self.project_box_index(&entries);
                (entries, index)
            }
            NavigationBox::Type => {
                let Some(model) = self.model() else { return (Vec::new(), None) };
                let Some(outline) = model.navigation_outline() else { return (Vec::new(), None) };
                let mut entries: Vec<NavigationEntry> = outline.types().iter().map(type_entry).collect();
                entries.sort_by(|first, second| compare_names(&first.sort_name, &second.sort_name));
                let current = outline.type_near(model.selection().head).map(|navigation_type| NavigationChoice::Caret(navigation_type.name.start));
                let index = current.and_then(|choice| entries.iter().position(|entry| entry.choice == choice));
                (entries, index)
            }
            NavigationBox::Member => {
                let Some(model) = self.model() else { return (Vec::new(), None) };
                let Some(outline) = model.navigation_outline() else { return (Vec::new(), None) };
                let Some(navigation_type) = outline.type_near(model.selection().head) else { return (Vec::new(), None) };
                let mut entries: Vec<NavigationEntry> = navigation_type.members.iter().map(member_entry).collect();
                entries.sort_by(|first, second| compare_names(&first.sort_name, &second.sort_name));
                let current = navigation_type.member_near(model.selection().head).map(|member| NavigationChoice::Caret(member.name_range.start));
                let index = current.and_then(|choice| entries.iter().position(|entry| entry.choice == choice));
                (entries, index)
            }
        }
    }

    /// Returns the text, caret and solution a list is built for (DOCWELL-041, rule 25).
    fn navigation_list_key(&self, app: &App) -> NavigationListKey {
        let (version, caret) = self.model().map_or_else(|| (None, ByteOffset::default()), |model| (Some(model.version()), model.selection().head));
        let tree_version = SolutionService::main(app).and_then(|solution| solution.read(app).tree()).map(|tree| tree.version());
        NavigationListKey { version, caret, selected_project: self.navigation.selected_project.clone(), tree_version }
    }

    /// Returns whether the navigation bar shows (DOCWELL-047).
    pub(crate) fn navigation_bar_is_visible(&self, app: &App) -> bool {
        SettingsRegistry::get(app, &SHOW_NAVIGATION_BAR) && self.model().is_some_and(|model| model.navigation_outline().is_some())
    }

    /// Builds the open list again when the text, the caret or the solution changed, and measures its widest row once.
    fn prepare_navigation_list(&mut self, theme: &Theme, window: &Window, app: &App) {
        let Some(kind) = self.navigation.open.as_ref().map(|open| open.box_kind) else { return };
        let key = self.navigation_list_key(app);
        if self.navigation.open.as_ref().is_some_and(|open| open.key != key) {
            let (entries, current) = self.built_navigation_list(kind, app);
            let visible = max_visible_rows(theme);
            if let Some(open) = self.navigation.open.as_mut() {
                let first_row = first_row_showing(current, open.first_row, visible, entries.len());
                open.entries = entries;
                open.key = key;
                open.highlight = RowHighlight::marking(current);
                open.first_row = first_row;
                open.item_width = None;
            }
        }
        if self.navigation.open.as_ref().is_none_or(|open| open.item_width.is_some()) {
            return;
        }
        let width = {
            let mut rows: Vec<(usize, &str)> = self
                .navigation
                .open
                .as_ref()
                .map_or_default(|open| open.entries.iter().map(|entry| (entry.text.chars().count(), entry.text.as_str())).collect());
            rows.sort_unstable_by_key(|(length, _)| Reverse(*length));
            rows.iter().take(MEASURED_ROWS).map(|(_, text)| f32::from(text_width(window, theme, text))).fold(0.0_f32, f32::max)
        };
        if let Some(open) = self.navigation.open.as_mut() {
            open.item_width = Some(width);
        }
    }

    /// Returns the open navigation list, its backdrop and its panel strung under its box (DOCWELL-044 to DOCWELL-046).
    pub(crate) fn render_navigation_popup(&mut self, theme: &Theme, window: &mut Window, context: &mut Context<'_, Self>) -> Option<AnyElement> {
        self.prepare_navigation_list(theme, window, context);
        let open = self.navigation.open.as_ref()?;
        let bounds = self.navigation.bounds_of(open.box_kind).get()?;
        let metrics = &theme.metrics;
        let border = metrics.navigation_list_border_width.get();
        let padding = metrics.navigation_list_padding.get();
        let row_height = metrics.navigation_list_row_height.get();
        let scroll_width = metrics.navigation_list_scroll_bar_width.get();
        let row_box_width =
            (metrics.navigation_list_text_left.get() - border - padding) + open.item_width.unwrap_or(0.0) + metrics.navigation_list_trailing_space.get();
        let top = f32::from(bounds.bottom());
        let room = (f32::from(window.viewport_size().height) - top).max(0.0);
        let room_rows = to_count(((room - 2.0 * border) / row_height).floor());
        if room_rows == 0 {
            return None;
        }
        let visible_rows = open.entries.len().min(max_visible_rows(theme)).min(room_rows);
        let first_row = open.first_row.min(open.entries.len().saturating_sub(visible_rows));
        let has_scroll_bar = open.entries.len() > visible_rows;
        let panel_width = if has_scroll_bar { row_box_width + 2.0 * border + padding + scroll_width } else { row_box_width + 2.0 * border + 2.0 * padding };
        let right = f32::from(bounds.right());
        let width = panel_width.max(f32::from(bounds.size.width)).min(right).max(1.0);
        let left = right - width;
        let height = to_float(visible_rows) * row_height + 2.0 * border;
        let highlight = open.highlight.row();
        let is_dragging = open.scroll_drag.is_some();
        let entries = open.entries.as_slice();
        let row_elements: Vec<AnyElement> = (first_row..first_row.saturating_add(visible_rows))
            .filter_map(|index| entries.get(index).map(|entry| (index, entry)))
            .map(|(index, entry)| Self::render_navigation_row(RowDrawing { index, entry, is_highlighted: highlight == Some(index), theme, window }, context))
            .collect();
        let inner_height = to_float(visible_rows) * row_height;
        let scroll_bar = has_scroll_bar.then(|| {
            navigation_scroll_bar(
                ScrollBarPlace { total: entries.len(), visible: visible_rows, first_row, top: top + border, height: inner_height },
                theme,
                is_dragging,
                context,
            )
        });
        let panel_row = navigation_list_panel(theme, width, height, inner_height, row_elements, scroll_bar);
        let backdrop = popup_backdrop(window, |_, _, backdrop_app| run_command(CLOSE_NAVIGATION_LIST, &CommandArguments::default(), backdrop_app));
        Some(
            div()
                .child(backdrop)
                .child(deferred(anchored().position(point(px(left), px(top))).snap_to_window().child(panel_row)).with_priority(2))
                .into_any_element(),
        )
    }

    /// Returns one row of an open navigation list (DOCWELL-045).
    fn render_navigation_row(drawing: RowDrawing<'_>, context: &mut Context<'_, Self>) -> AnyElement {
        let RowDrawing { index, entry, is_highlighted, theme, window } = drawing;
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let text_color = if is_highlighted { colors.navigation_list_highlight_text } else { colors.navigation_list_text };
        let border_color = if is_highlighted { to_color(colors.navigation_list_highlight_border) } else { transparent_black() };
        let gap = (metrics.navigation_list_text_left.get()
            - 2.0 * metrics.navigation_list_border_width.get()
            - metrics.navigation_list_padding.get()
            - metrics.icon_size.get())
        .max(0.0);
        div()
            .id(ElementId::NamedInteger("navigation-list-row".into(), u64::try_from(index).unwrap_or(u64::MAX)))
            .debug_selector(move || format!("navigation-list-row-{index}"))
            .h(to_pixels(metrics.navigation_list_row_height))
            .flex()
            .flex_none()
            .items_center()
            .border(px(metrics.navigation_list_border_width.get()))
            .border_color(border_color)
            .when(is_highlighted, |row| row.bg(to_color(colors.navigation_list_highlight_fill)))
            .text_color(to_color(text_color))
            .child(entry_icon(entry, theme, window))
            .child(
                div()
                    .debug_selector(move || format!("navigation-list-row-text-{index}"))
                    .ml(px(gap))
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(entry.text.clone()),
            )
            .on_hover(context.listener(move |view, hovered: &bool, _, hover_context| view.highlight_navigation_row(index, *hovered, hover_context)))
            .on_mouse_down(MouseButton::Left, move |_, _, click_app| {
                let arguments = CommandArguments::default().with("index", index.to_string());
                run_command(CHOOSE_NAVIGATION_ROW, &arguments, click_app);
            })
            .into_any_element()
    }

    /// Focuses the project box of the navigation bar (DOCWELL-047, EDITOR-115).
    fn focus_navigation_bar(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.navigation_bar_is_visible(context) {
            return Err("The navigation bar is not available.".to_owned());
        }
        self.navigation.open = None;
        self.navigation.focused_box = Some(NavigationBox::Project);
        self.navigation.wanted_focus = Some(NavigationFocus::Bar);
        context.notify();
        Ok(())
    }

    /// Opens the list of `kind`, or closes it when it is open already (DOCWELL-044).
    fn open_navigation_box(&mut self, kind: NavigationBox, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.navigation_bar_is_visible(context) {
            return Err("The navigation bar is not available.".to_owned());
        }
        self.navigation.focused_box = Some(kind);
        self.navigation.wanted_focus = Some(NavigationFocus::Bar);
        if self.navigation.open.as_ref().is_some_and(|open| open.box_kind == kind) {
            self.navigation.open = None;
            context.notify();
            return Ok(());
        }
        let (entries, current) = self.built_navigation_list(kind, context);
        if entries.is_empty() {
            self.navigation.open = None;
            context.notify();
            return Ok(());
        }
        let key = self.navigation_list_key(context);
        let visible = max_visible_rows(&ActiveTheme::of(context));
        let first_row = opening_first_row(current, visible, entries.len());
        self.navigation.open = Some(OpenNavigationList {
            box_kind: kind,
            entries,
            key,
            highlight: RowHighlight::marking(current),
            first_row,
            item_width: None,
            scroll_drag: None,
        });
        context.notify();
        Ok(())
    }

    /// Closes the open list and returns the keyboard focus to the text (DOCWELL-047).
    fn close_navigation_list(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.navigation.open.is_none() {
            return Err("No navigation list is open.".to_owned());
        }
        self.navigation.open = None;
        self.navigation.focused_box = None;
        self.navigation.wanted_focus = Some(NavigationFocus::Text);
        context.notify();
        Ok(())
    }

    /// Returns the keyboard focus from the navigation bar to the text without choosing anything (DOCWELL-047).
    fn leave_navigation_bar(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.navigation.focused_box.is_none() {
            return Err("The navigation bar does not have the keyboard focus.".to_owned());
        }
        self.navigation.open = None;
        self.navigation.focused_box = None;
        self.navigation.wanted_focus = Some(NavigationFocus::Text);
        context.notify();
        Ok(())
    }

    /// Highlights the next or previous row of the open list, scrolling to keep it in view (DOCWELL-047).
    fn select_navigation_row(&mut self, is_forward: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(open) = self.navigation.open.as_mut() else { return Err("No navigation list is open.".to_owned()) };
        let key = if is_forward { "down" } else { "up" };
        if open.entries.is_empty() || !open.highlight.press(key, open.entries.len(), |_| true) {
            return Ok(());
        }
        let visible = max_visible_rows(&ActiveTheme::of(context));
        open.first_row = first_row_showing(open.highlight.row(), open.first_row, visible, open.entries.len());
        context.notify();
        Ok(())
    }

    /// Highlights the row at `index`, or stops highlighting it when the pointer left it (DOCWELL-045).
    fn highlight_navigation_row(&mut self, index: usize, is_inside: bool, context: &mut Context<'_, Self>) {
        let Some(open) = self.navigation.open.as_mut() else { return };
        open.highlight.point_to(index, is_inside);
        context.notify();
    }

    /// Chooses the row at `index` of the open list, or the highlighted row when `index` is `None` (DOCWELL-044).
    fn choose_navigation_row(&mut self, index: Option<usize>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let Some(open) = self.navigation.open.as_ref() else { return Err("No navigation list is open.".to_owned()) };
        let row = index.or_else(|| open.highlight.row()).ok_or_else(|| "No row of the navigation list is highlighted.".to_owned())?;
        let entry = open.entries.get(row).cloned().ok_or_else(|| format!("The navigation list has no row {row}."))?;
        self.navigation.open = None;
        self.navigation.focused_box = None;
        self.navigation.wanted_focus = Some(NavigationFocus::Text);
        match entry.choice {
            NavigationChoice::Project(path) => {
                if let Some(path) = path {
                    self.navigation.selected_project = Some(path);
                }
            }
            NavigationChoice::Caret(offset) => self.go_to_navigation_offset(offset, context),
        }
        context.notify();
        Ok(())
    }

    /// Puts the caret at `offset`, scrolls it into view and records the jump (DOCWELL-044).
    fn go_to_navigation_offset(&mut self, offset: ByteOffset, context: &mut Context<'_, Self>) {
        let Some(position) = self.model().map(|model| model.snapshot().position_of(offset)) else { return };
        self.go_to_place(position..position, PlaceToShow::Caret, NavigationReport::MovementsAndEdits, context);
    }

    /// Scrolls the open list by `rows` rows, down when positive (DOCWELL-046).
    fn scroll_navigation_list(&mut self, rows: isize, context: &mut Context<'_, Self>) {
        let Some(open) = self.navigation.open.as_mut() else { return };
        let visible = max_visible_rows(&ActiveTheme::of(context));
        let max_first = open.entries.len().saturating_sub(visible);
        let current = isize::try_from(open.first_row).unwrap_or(isize::MAX);
        let moved = current.saturating_add(rows).clamp(0, isize::try_from(max_first).unwrap_or(isize::MAX));
        open.first_row = usize::try_from(moved).unwrap_or(0);
        context.notify();
    }

    /// Starts dragging the open list's scroll bar thumb from `press_y`, moving `rows_per_pixel` rows for each pixel the pointer moves
    /// (DOCWELL-046).
    fn start_navigation_scroll_drag(&mut self, press_y: Pixels, rows_per_pixel: f32, context: &mut Context<'_, Self>) {
        let Some(open) = self.navigation.open.as_mut() else { return };
        open.scroll_drag = Some(ThumbDrag { press_y, start_row: open.first_row, rows_per_pixel });
        context.notify();
    }

    /// Moves the open list with the scroll bar thumb dragged to the pointer of `event` (DOCWELL-046).
    fn drag_navigation_scroll(&mut self, event: &MouseMoveEvent, context: &mut Context<'_, Self>) {
        let Some(open) = self.navigation.open.as_mut() else { return };
        let Some(drag) = open.scroll_drag else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            open.scroll_drag = None;
            context.notify();
            return;
        }
        let visible = max_visible_rows(&ActiveTheme::of(context));
        let max_first = open.entries.len().saturating_sub(visible);
        let moved = to_float(drag.start_row) + f32::from(event.position.y - drag.press_y) * drag.rows_per_pixel;
        let first_row = to_count(moved.round().clamp(0.0, to_float(max_first)));
        if first_row != open.first_row {
            open.first_row = first_row;
            context.notify();
        }
    }

    /// Ends the drag of the open list's scroll bar thumb (DOCWELL-046).
    fn end_navigation_scroll_drag(&mut self, context: &mut Context<'_, Self>) {
        let Some(open) = self.navigation.open.as_mut() else { return };
        if open.scroll_drag.take().is_some() {
            context.notify();
        }
    }

    /// Moves the keyboard focus to the next or previous box (DOCWELL-047).
    fn focus_navigation_box_after(&mut self, is_forward: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.navigation_bar_is_visible(context) {
            return Err("The navigation bar is not available.".to_owned());
        }
        let current = self.navigation.focused_box.map_or(0, NavigationBox::style_index);
        let next = if is_forward { (current + 1) % NavigationBox::ALL.len() } else { (current + NavigationBox::ALL.len() - 1) % NavigationBox::ALL.len() };
        self.navigation.focused_box = NavigationBox::ALL.get(next).copied();
        self.navigation.wanted_focus = Some(NavigationFocus::Bar);
        context.notify();
        Ok(())
    }

    /// Clears the navigation bar's focus when the text got it (DOCWELL-047).
    pub(crate) fn follow_navigation_focus(&mut self, is_text_focused: bool) {
        if is_text_focused && self.navigation.wanted_focus.is_none() && self.navigation.open.is_none() {
            self.navigation.focused_box = None;
        }
    }

    /// Gives the keyboard focus to what was to get it with this drawing (DOCWELL-047).
    pub(crate) fn take_wanted_navigation_focus(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(target) = self.navigation.wanted_focus.take() else { return };
        let handle = match target {
            NavigationFocus::Bar => self.navigation.focus_handle.clone(),
            NavigationFocus::Text => self.focus_handle.clone(),
        };
        window.defer(context, move |deferred_window, app| deferred_window.focus(&handle, app));
    }

    /// Follows whether the navigation bar may show, closing its list when the setting hides it (DOCWELL-047).
    pub(crate) fn follow_navigation_setting(context: &mut Context<'_, Self>) -> Subscription {
        context.observe_global::<SettingsRegistry>(|this, setting_context| {
            if !SettingsRegistry::get(setting_context, &SHOW_NAVIGATION_BAR) {
                this.navigation.open = None;
                if this.navigation.focused_box.take().is_some() {
                    this.navigation.wanted_focus = Some(NavigationFocus::Text);
                }
            }
            setting_context.notify();
        })
    }

    /// Returns what automation shows about the navigation bar (DOCWELL-048).
    pub(crate) fn navigation_bar_state(&self, app: &App) -> Value {
        let is_visible = self.navigation_bar_is_visible(app);
        let focus = if !is_visible {
            None
        } else if self.navigation.open.is_some() {
            Some("list")
        } else {
            self.navigation.focused_box.map(NavigationBox::name)
        };
        let project = is_visible.then(|| self.navigation_box_entry(NavigationBox::Project, app)).flatten();
        let navigation_type = is_visible.then(|| self.navigation_box_entry(NavigationBox::Type, app)).flatten();
        let member = is_visible.then(|| self.navigation_box_entry(NavigationBox::Member, app)).flatten();
        let list = if is_visible { self.open_navigation_list_state(app) } else { None };
        json!({
            "isVisible": is_visible,
            "focus": focus,
            "project": project.as_ref().map_or(Value::Null, NavigationEntry::box_value),
            "type": navigation_type.as_ref().map_or(Value::Null, NavigationEntry::box_value),
            "member": member.as_ref().map_or(Value::Null, NavigationEntry::box_value),
            "list": list.unwrap_or(Value::Null),
        })
    }

    /// Returns the state of the open navigation list, or `None` when none is open (DOCWELL-048).
    fn open_navigation_list_state(&self, app: &App) -> Option<Value> {
        let open = self.navigation.open.as_ref()?;
        let is_fresh = open.key == self.navigation_list_key(app);
        let entries = if is_fresh { open.entries.clone() } else { self.built_navigation_list(open.box_kind, app).0 };
        let highlighted = if is_fresh { open.highlight.row() } else { self.built_navigation_list(open.box_kind, app).1 };
        let highlighted = highlighted.filter(|index| *index < entries.len());
        let visible = if is_fresh { max_visible_rows(&ActiveTheme::of(app)) } else { open.entries.len().max(1) };
        let first_row = open.first_row.min(entries.len().saturating_sub(visible));
        Some(json!({
            "box": open.box_kind.name(),
            "highlighted": highlighted,
            "firstVisibleRow": first_row,
            "items": entries.iter().map(NavigationEntry::list_value).collect::<Vec<Value>>(),
        }))
    }
}

/// Returns one arrow of an open list's scroll bar, which scrolls the list `rows` rows when clicked (DOCWELL-046).
fn scroll_arrow(theme: &Theme, selector: &'static str, direction: TriangleDirection, at_top: bool, left: f32, rows: isize) -> AnyElement {
    let metrics = &theme.metrics;
    let inset = metrics.navigation_list_scroll_arrow_inset.get();
    let width = metrics.navigation_list_scroll_arrow_width.get();
    let height = metrics.navigation_list_scroll_arrow_height.get();
    let color = to_color(theme.colors.navigation_scroll_arrow);
    let mut arrow = div().debug_selector(move || selector.to_owned()).absolute().left(px(left));
    arrow = if at_top { arrow.top(px(inset)) } else { arrow.bottom(px(inset)) };
    arrow
        .child(triangle_shape(color, direction, width, height))
        .on_mouse_down(MouseButton::Left, move |_, _, click_app| {
            click_app.stop_propagation();
            let arguments = CommandArguments::default().with("rows", rows.to_string());
            run_command(SCROLL_NAVIGATION_LIST, &arguments, click_app);
        })
        .into_any_element()
}

/// Returns the scroll bar of an open list (DOCWELL-046).
fn navigation_scroll_bar(place: ScrollBarPlace, theme: &Theme, is_dragging: bool, context: &Context<'_, EditorView>) -> AnyElement {
    let metrics = &theme.metrics;
    let colors = &theme.colors;
    let width = metrics.navigation_list_scroll_bar_width.get();
    let arrow_width = metrics.navigation_list_scroll_arrow_width.get();
    let arrow_height = metrics.navigation_list_scroll_arrow_height.get();
    let arrow_inset = metrics.navigation_list_scroll_arrow_inset.get();
    let thumb_width = metrics.navigation_list_scroll_thumb_width.get();
    let usable_height = (place.height - 2.0 * (arrow_inset + arrow_height)).max(0.0);
    let (thumb_top, thumb_length) = row_thumb(place.first_row, place.total, place.visible, usable_height, metrics.navigation_list_scroll_min_thumb.get());
    let thumb_top = arrow_inset + arrow_height + thumb_top;
    let arrow_left = (width - arrow_width) / 2.0;
    let thumb_left = (width - thumb_width) / 2.0;
    let column_top = place.top;
    let arrow_up = scroll_arrow(theme, "navigation-list-scroll-up", TriangleDirection::Up, true, arrow_left, -1);
    let arrow_down = scroll_arrow(theme, "navigation-list-scroll-down", TriangleDirection::Down, false, arrow_left, 1);
    let thumb_start = thumb_top;
    let thumb_end = thumb_start + thumb_length;
    let drag = is_dragging.then(|| {
        pointer_capture(
            context.listener(|view, event: &MouseMoveEvent, _, listener_context| view.drag_navigation_scroll(event, listener_context)),
            context.listener(|view, _: &MouseUpEvent, _, listener_context| view.end_navigation_scroll_drag(listener_context)),
        )
    });
    div()
        .debug_selector(|| "navigation-list-scroll-bar".to_owned())
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(place.height))
        .on_mouse_down(
            MouseButton::Left,
            context.listener(move |view, event: &MouseDownEvent, _, listener_context| {
                listener_context.stop_propagation();
                let y = f32::from(event.position.y) - column_top;
                if y >= thumb_start && y < thumb_end {
                    let travel = usable_height - thumb_length;
                    let max_first = place.total.saturating_sub(place.visible);
                    if travel > 0.0 && max_first > 0 {
                        view.start_navigation_scroll_drag(event.position.y, to_float(max_first) / travel, listener_context);
                    }
                    return;
                }
                let page = isize::try_from(place.visible).unwrap_or(isize::MAX);
                let rows = if y < thumb_start { -page } else { page };
                view.scroll_navigation_list(rows, listener_context);
            }),
        )
        .child(arrow_up)
        .child(arrow_down)
        .child(div().absolute().top(px(thumb_top)).left(px(thumb_left)).w(px(thumb_width)).h(px(thumb_length)).bg(to_color(colors.scroll_bar_thumb)))
        .children(drag)
        .into_any_element()
}

#[cfg(test)]
#[path = "../tests/unit/navigation_bar.rs"]
mod tests;
