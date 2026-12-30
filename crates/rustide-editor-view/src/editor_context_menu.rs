//! The text editor's context menu (specs/editor/editor-context-menu.md): its rows and their commands, the commands that do
//! nothing yet, and opening the menu with a right click or a key.

use gpui::{App, AppContext as _, Context, KeyDownEvent, MouseDownEvent, Pixels, Point, Window, point};
use rustide_commands::{AgentAccess, Command, CommandError, CommandId, MenuItem, PermissionNeed};
use rustide_editor::Selection;
use rustide_user_interface::{
    CommandDispatcher, MenuPopup, MenuPopupEvent, RUN_PROGRAMS, is_context_menu_key, menu_group_rows, menu_group_submenu, outlining_menu_items,
};

use crate::{
    EditorView,
    difference_actions::difference_menu_rows,
    editor_commands::KEY_CONTEXT,
    editor_view::report,
    peek_definition::PEEK_DEFINITION,
    peek_difference::{PEEK_DIFFERENCE, offers_difference},
    quick_action_menu::QUICK_ACTIONS,
    reference_search_command::FIND_ALL_REFERENCES,
    rename::RENAME,
    symbol_navigation::{GO_TO_BASE, GO_TO_DEFINITION, GO_TO_IMPLEMENTATION},
};

/// View Call Hierarchy (EDCTX-001).
const VIEW_CALL_HIERARCHY: &str = "edit.view-call-hierarchy";
/// Track Value Source (EDCTX-001).
const TRACK_VALUE_SOURCE: &str = "edit.track-value-source";
/// Run Tests (EDCTX-001).
const RUN_TESTS: &str = "editor.run-tests";
/// Debug Tests (EDCTX-001).
const DEBUG_TESTS: &str = "editor.debug-tests";
/// Show in Test Explorer (EDCTX-001, EDCTX-008).
const SHOW_IN_TEST_EXPLORER: &str = "editor.show-in-test-explorer";
/// Create Unit Tests (EDCTX-001).
const CREATE_UNIT_TESTS: &str = "editor.create-unit-tests";
/// Run To Cursor (EDCTX-001).
const RUN_TO_CURSOR: &str = "editor.run-to-cursor";
/// Force Run To Cursor (EDCTX-001).
const FORCE_RUN_TO_CURSOR: &str = "editor.force-run-to-cursor";
/// Execute in Interactive (EDCTX-001).
const EXECUTE_IN_INTERACTIVE: &str = "editor.execute-in-interactive";

/// Commands of other features that the menu shows: Remove and Sort Usings, Cut, Copy and Paste. This one is Edit > Completion List > Remove and Sort Usings.
const REMOVE_AND_SORT_USINGS: CommandId = CommandId::new("edit.remove-and-sort-usings");
/// Edit > Cut.
const CUT: CommandId = CommandId::new("edit.cut");
/// Edit > Copy.
const COPY: CommandId = CommandId::new("edit.copy");
/// Edit > Paste.
const PASTE: CommandId = CommandId::new("edit.paste");

/// A row of the menu whose command does nothing yet: identifier, label, shortcut text and icon (EDCTX-004).
struct Placeholder {
    /// The command's identifier.
    id: &'static str,
    /// Its label.
    label: &'static str,
    /// The shortcut text, when the row has one.
    shortcut: Option<&'static str>,
    /// The icon's name, when the row has one.
    icon: Option<&'static str>,
    /// Whether running it will need the permission to run programs (ADR 0006).
    needs_programs: bool,
}

/// The rows of the menu whose commands do nothing yet (EDCTX-004).
const PLACEHOLDERS: [Placeholder; 9] = [
    Placeholder {
        id: VIEW_CALL_HIERARCHY,
        label: "View Call Hierarchy",
        shortcut: Some("Ctrl+K, Ctrl+T"),
        icon: Some("call-hierarchy"),
        needs_programs: false,
    },
    Placeholder { id: TRACK_VALUE_SOURCE, label: "Track Value Source", shortcut: None, icon: None, needs_programs: false },
    Placeholder { id: RUN_TESTS, label: "Run Tests", shortcut: Some("Ctrl+R, T"), icon: Some("run-tests"), needs_programs: true },
    Placeholder { id: DEBUG_TESTS, label: "Debug Tests", shortcut: Some("Ctrl+R, Ctrl+T"), icon: Some("debug-tests"), needs_programs: true },
    Placeholder { id: SHOW_IN_TEST_EXPLORER, label: "Show in Test Explorer", shortcut: None, icon: None, needs_programs: false },
    Placeholder { id: CREATE_UNIT_TESTS, label: "Create Unit Tests", shortcut: None, icon: None, needs_programs: false },
    Placeholder { id: RUN_TO_CURSOR, label: "Run To Cursor", shortcut: Some("Ctrl+F10"), icon: None, needs_programs: true },
    Placeholder { id: FORCE_RUN_TO_CURSOR, label: "Force Run To Cursor", shortcut: None, icon: None, needs_programs: true },
    Placeholder { id: EXECUTE_IN_INTERACTIVE, label: "Execute in Interactive", shortcut: Some("Ctrl+E, Ctrl+E"), icon: None, needs_programs: true },
];

/// Lists the commands of the context menu that do nothing yet as not implemented, so that their rows are red (EDCTX-004, NOTDONE-001). Each is listed
/// until a feature registers a command with the same identifier, which takes its place: Run Tests is the Test Explorer's (TESTEXP-031).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already listed so.
pub(crate) fn register_editor_context_menu(app: &mut App) -> Result<(), CommandError> {
    for placeholder in PLACEHOLDERS {
        let mut command = Command::new(CommandId::new(placeholder.id), placeholder.label).with_shortcut_context(KEY_CONTEXT);
        if let Some(shortcut) = placeholder.shortcut {
            command = command.with_shortcut(shortcut);
        }
        if let Some(icon) = placeholder.icon {
            command = command.with_icon(icon);
        }
        if placeholder.needs_programs {
            command = command.with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]));
        }
        CommandDispatcher::register_placeholder(app, command)?;
    }
    Ok(())
}

/// The rows of the Git submenu of the editor's context menu, as an identifier for [`register_menu_group_rows`](rustide_user_interface::register_menu_group_rows):
/// a feature gives them for the file of the [`TextInUse`](crate::TextInUse) (GITLINK-025, COMPARE-107). Without such a feature the submenu is empty and marked
/// as not implemented; while the feature has no rows it is dimmed (NOTDONE-007).
pub const EDITOR_GIT_ROWS: &str = "editor.context-menu.git";

/// The rows of the Breakpoint submenu of the editor's context menu, with the contract of [`EDITOR_GIT_ROWS`]: the feature with the breakpoints gives them for
/// the line of the caret (EDCTX-010).
pub const EDITOR_BREAKPOINT_ROWS: &str = "editor.context-menu.breakpoint";

/// The rows of the editor's context menu that are there while a program is debugged, directly above Run To Cursor, as an identifier for
/// [`register_menu_group_rows`](rustide_user_interface::register_menu_group_rows): the feature with the watches gives them (VARIABLES-081). A separator is
/// below them while there are any.
pub const EDITOR_WATCH_ROWS: &str = "editor.context-menu.watch";

/// Returns the rows of the editor's context menu, as the capture shows them without the Copilot row (EDCTX-001, EDCTX-002). In a comparison they begin with
/// what can be done with the difference that has the caret (COMPARE-085).
pub(crate) fn editor_context_menu(app: &App) -> Vec<MenuItem> {
    let mut rows = difference_menu_rows(app);
    rows.extend([
        MenuItem::Command(QUICK_ACTIONS),
        MenuItem::Command(RENAME),
        MenuItem::Command(REMOVE_AND_SORT_USINGS),
        MenuItem::Separator,
        MenuItem::Command(PEEK_DEFINITION),
    ]);
    rows.extend(offers_difference(app).then_some(MenuItem::Command(PEEK_DIFFERENCE)));
    rows.extend([
        MenuItem::Command(GO_TO_DEFINITION),
        MenuItem::Command(GO_TO_BASE),
        MenuItem::Command(GO_TO_IMPLEMENTATION),
        MenuItem::Command(FIND_ALL_REFERENCES),
        MenuItem::Command(CommandId::new(VIEW_CALL_HIERARCHY)),
        MenuItem::Command(CommandId::new(TRACK_VALUE_SOURCE)),
        MenuItem::Separator,
        MenuItem::Command(CommandId::new(RUN_TESTS)),
        MenuItem::Command(CommandId::new(DEBUG_TESTS)),
        MenuItem::Command(CommandId::new(SHOW_IN_TEST_EXPLORER)),
        MenuItem::Command(CommandId::new(CREATE_UNIT_TESTS)),
        MenuItem::Separator,
        menu_group_submenu("Breakpoint", EDITOR_BREAKPOINT_ROWS, app),
        MenuItem::Separator,
    ]);
    let watch_rows = menu_group_rows(EDITOR_WATCH_ROWS, app).unwrap_or_default();
    let has_watch_rows = !watch_rows.is_empty();
    rows.extend(watch_rows);
    rows.extend(has_watch_rows.then_some(MenuItem::Separator));
    rows.extend([
        MenuItem::Command(CommandId::new(RUN_TO_CURSOR)),
        MenuItem::Command(CommandId::new(FORCE_RUN_TO_CURSOR)),
        MenuItem::Separator,
        MenuItem::Command(CommandId::new(EXECUTE_IN_INTERACTIVE)),
        MenuItem::Separator,
        MenuItem::Submenu { label: "Snippet", items: Vec::new() },
        MenuItem::Separator,
        MenuItem::Command(CUT),
        MenuItem::Command(COPY),
        MenuItem::Command(PASTE),
        MenuItem::Separator,
        MenuItem::Submenu { label: "Annotation", items: Vec::new() },
        MenuItem::Separator,
        MenuItem::Submenu { label: "Outlining", items: outlining_menu_items() },
        MenuItem::Separator,
        menu_group_submenu("Git", EDITOR_GIT_ROWS, app),
    ]);
    rows
}

impl EditorView {
    /// Opens a context menu with the rows that `items` returns at `position` in the window after the current update, so that reading the active editor for
    /// the rows and for the visibility of their commands does not happen while this editor is being updated (EDCTX-003).
    pub(crate) fn defer_open_context_menu(
        items: impl FnOnce(&App) -> Vec<MenuItem> + 'static,
        position: Point<Pixels>,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) {
        let view = context.weak_entity();
        window.defer(context, move |deferred_window, app| {
            let Ok(press_beside) = view.update(app, |_, view_context| Self::press_beside_menus(view_context)) else { return };
            let rows = items(app);
            let popup = app.new(|popup_context| MenuPopup::new(rows, position, deferred_window, popup_context).handing_on(press_beside));
            let Ok(()) = view.update(app, |editor, view_context| {
                let subscription = view_context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
                    MenuPopupEvent::Dismissed => {
                        this.context_menu = None;
                        popup_context.notify();
                    }
                });
                editor.context_menu = Some((popup, subscription));
                view_context.notify();
            }) else {
                return;
            };
        });
    }

    /// Handles a press of the right button in the text: places the caret at the click when it is outside the selection, and
    /// asks for the menu to open there at the next drawing (EDCTX-003).
    pub(crate) fn pointer_down_secondary(&mut self, event: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(bounds) = self.text_bounds.get() else { return };
        if !bounds.contains(&event.position) {
            return;
        }
        window.focus(&self.focus_handle, context);
        self.take_keyboard(context);
        if !self.is_on_hint(event.position)
            && let Some(offset) = self.offset_at(event.position)
        {
            let is_inside_selection = self.model().is_some_and(|model| {
                model.selections().all().any(|selection| {
                    let range = selection.range();
                    range.start <= offset && offset < range.end
                })
            });
            if !is_inside_selection && let Err(message) = self.set_selection(Selection::caret(offset), context) {
                report(context, message);
            }
        }
        self.pending_context_menu = Some(event.position);
        context.notify();
    }

    /// Handles a key pressed in the text that is no shortcut: Shift+F10 and the menu key ask for the menu to open directly below the main caret, which is
    /// scrolled into view first (EDCTX-009). A completion list and a box about a symbol close, because the menu takes the keyboard.
    pub(crate) fn context_menu_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !is_context_menu_key(&event.keystroke) || !self.focus_handle.is_focused(window) {
            return;
        }
        self.close_completion(context);
        self.close_information(context);
        self.close_parameter_info(context);
        self.reveal_caret();
        let caret = self.model().map(|model| model.selection().head);
        self.pending_context_menu = caret.and_then(|head| self.place_of_word(head)).map(|place| point(place.left, place.line_bottom));
        context.notify();
        context.stop_propagation();
    }
}
