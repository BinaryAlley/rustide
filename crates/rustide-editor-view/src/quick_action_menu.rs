//! The menu of the quick actions (QUICKACT-006 to QUICKACT-009): the commands that open it and give it up, its rows, and its popup.

use std::{collections::HashMap, rc::Rc};

use gpui::{App, AppContext as _, Context, Entity, MouseButton, MouseDownEvent, Pixels, Point, Subscription, Window, point, px};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOutcome, MenuCommandRow, MenuItem};
use rustide_language::{QuickAction, QuickActionId, QuickActionList, QuickActionListId};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, MenuPopup, MenuPopupEvent, PressBeside};

use crate::{
    AGENT_OPERATION_NOTE, EditorView,
    completion_commands::PATH_PARAMETERS,
    editor_commands::{KEY_CONTEXT, target_editor},
    editor_geometry::EditorArea,
    editor_view::report,
    previewed_change_commands::register_previewed_changes,
    quick_action_application::{APPLY_QUICK_ACTION, register_apply_quick_action},
    quick_action_change_preview::register_preview_quick_action_changes,
    quick_action_glyph::GlyphPlace,
    quick_action_help::register_quick_action_help,
    selected_quick_action::register_select_quick_action,
};

/// Quick Actions and Refactorings... (QUICKACT-006).
pub(crate) const QUICK_ACTIONS: CommandId = CommandId::new("edit.quick-actions");

/// Gives up what was asked for the menu or for a chosen action (QUICKACT-006, QUICKACT-026).
const CANCEL_QUICK_ACTIONS: CommandId = CommandId::new("edit.cancel-quick-actions");

/// The key context that the text has beside its own while an answer for the menu or for a chosen action is on its way, so that Escape gives it up.
pub(crate) const WAITING_KEY_CONTEXT: &str = "QuickActionsWaiting";

/// The popup of the menu.
#[derive(Debug)]
pub(crate) struct QuickActionPopup {
    /// The list that it shows.
    pub(crate) list: QuickActionListId,
    /// The popup.
    pub(crate) popup: Entity<MenuPopup>,
    /// Follow its closing and its selected row.
    _subscriptions: [Subscription; 2],
}

/// Where the menu opens in the window.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MenuOrigin {
    /// Its top left corner when it opens below the glyph, or below the line of the caret.
    pub(crate) below: Point<Pixels>,
    /// The top of the glyph and its line, above which it opens when it has room only there.
    pub(crate) line_top: Pixels,
}

/// Registers the commands of the quick actions.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_quick_actions(app: &mut App) -> Result<(), CommandError> {
    let open = Command::new(QUICK_ACTIONS, "Quick Actions and Refactorings...")
        .with_parameters(PATH_PARAMETERS)
        .with_icon("quick-actions")
        .with_shortcut("Ctrl+.")
        .with_more_shortcuts(&["Alt+Enter"])
        .with_shortcut_context(KEY_CONTEXT)
        .with_result_note(AGENT_OPERATION_NOTE);
    let can_open = |enabled_app: &App| target_editor(None, enabled_app).is_ok_and(|editor| editor.read(enabled_app).check_quick_actions(enabled_app).is_ok());
    CommandDispatcher::set_enablement(app, QUICK_ACTIONS, Rc::new(can_open));
    let run_open =
        |arguments: &CommandArguments, run_app: &mut App| target_editor(arguments.get("path"), run_app)?.update(run_app, EditorView::open_quick_actions);
    CommandDispatcher::register_maybe_starting(app, open, Rc::new(run_open))?;
    let cancel = Command::new(CANCEL_QUICK_ACTIONS, "Cancel Quick Actions")
        .with_parameters(PATH_PARAMETERS)
        .with_shortcut("Esc")
        .with_shortcut_context(WAITING_KEY_CONTEXT);
    let run_cancel =
        |arguments: &CommandArguments, run_app: &mut App| target_editor(arguments.get("path"), run_app)?.update(run_app, EditorView::cancel_quick_actions);
    CommandDispatcher::register(app, cancel, Some(Rc::new(run_cancel)))?;
    register_quick_action_help(app)?;
    register_select_quick_action(app)?;
    register_apply_quick_action(app)?;
    register_preview_quick_action_changes(app)?;
    register_previewed_changes(app)
}

/// Returns the rows for `actions` of the list `list`, with a line between two groups (QUICKACT-007). They name the document at `path`, or none for an editor
/// inside of something else, which has the keyboard while its menu is open. A row for one of the actions in `impossible` is disabled and says why
/// (QUICKACT-027).
fn action_rows(actions: &[QuickAction], list: QuickActionListId, path: Option<&str>, impossible: &HashMap<QuickActionId, String>) -> Vec<MenuItem> {
    let mut rows = Vec::with_capacity(actions.len());
    let mut last_group = None;
    for action in actions {
        if last_group.is_some_and(|group| group != action.group) {
            rows.push(MenuItem::Separator);
        }
        last_group = Some(action.group);
        let mut row = MenuCommandRow::new(APPLY_QUICK_ACTION)
            .with_own_label(action.title.clone())
            .with_argument("list", &list.get().to_string())
            .with_argument("action", &action.id.get().to_string())
            .with_children(action_rows(&action.children, list, path, impossible));
        if let Some(path) = path {
            row = row.with_argument("path", path);
        }
        if let Some(message) = impossible.get(&action.id) {
            row = row.available_when(false).with_tooltip(message.clone());
        }
        rows.push(MenuItem::CommandRow(row));
    }
    rows
}

impl EditorView {
    /// Opens the menu at the caret, or at the pointer while the box there tells something that can be fixed, now or once the answer is there (QUICKACT-005,
    /// QUICKACT-006). That box closes when the menu opens. Returns the number of the operation that an agent reads the end of, when one has started.
    fn open_quick_actions(&mut self, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_quick_actions(context)?;
        self.close_completion(context);
        self.follow_quick_actions(context);
        if self.marked_place_of_pointer().is_none() {
            self.close_information(context);
        }
        if self.pointed_place().is_none() {
            self.reveal_caret();
        }
        let wanted = self.want_quick_action_menu(context);
        if self.quick_actions.menu.is_some() {
            self.close_information(context);
            self.close_parameter_info(context);
        }
        wanted
    }

    /// Gives up the requests that the user waits for.
    fn cancel_quick_actions(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.quick_actions.is_waited_for() {
            return Err("No quick action is waited for.".to_owned());
        }
        self.cancel_quick_action_requests(context);
        context.notify();
        Ok(())
    }

    /// Does with a click on a glyph, or on the link in the box at the pointer, what the command does (QUICKACT-004).
    pub(crate) fn click_quick_action_glyph(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        self.run_for_press(QUICK_ACTIONS, &CommandArguments::default(), window, context);
    }

    /// Runs `command` with `named` on this editor for a press of the mouse on something that stands over its text, and gives the keyboard to the text. The
    /// status bar says why when the command does nothing.
    pub(crate) fn run_for_press(&mut self, command: CommandId, named: &CommandArguments, window: &mut Window, context: &mut Context<'_, Self>) {
        context.stop_propagation();
        window.focus(&self.focus_handle, context);
        self.take_keyboard(context);
        let arguments = self.path_for_commands().map_or_else(|| named.clone(), |path| named.clone().with("path", path));
        // The command updates this editor, which is being updated while its mouse listener runs.
        context.defer(move |app| {
            let outcome = CommandDispatcher::run(command, &arguments, app);
            tracing::debug!(%command, ?outcome, "something over the text was clicked");
            if let CommandOutcome::Failed { message } = outcome {
                report(app, message);
            }
        });
    }

    /// Returns the path that names this editor to a command, or `None` for one inside of something else, such as a comparison: a command without a path finds
    /// it by the keyboard.
    pub(crate) fn path_for_commands(&self) -> Option<String> {
        (!self.embedding.is_inside()).then(|| self.file_path().to_string_lossy().into_owned())
    }

    /// Opens or closes the popup as the state says.
    pub(crate) fn sync_quick_action_menu(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        self.note_keyboard_of_wanted_menu(window, context);
        let wanted = self.quick_actions.menu.clone();
        if let Some(open) = &self.quick_action_popup {
            if wanted.as_ref().is_some_and(|list| list.id == open.list) {
                return;
            }
            let focus = open.popup.read(context).focus_of_popup().clone();
            self.quick_action_popup = None;
            if focus.handle().is_focused(window) {
                window.defer(context, move |deferred_window, app| focus.give_back(deferred_window, app));
            }
        }
        let (Some(list), Some(origin)) = (wanted, self.quick_action_menu_origin(context)) else { return };
        let view = context.weak_entity();
        // The rows ask whether their command can run, which reads this editor.
        window.defer(context, move |deferred_window, app| Self::create_quick_action_popup(&view, &list, origin, deferred_window, app));
    }

    /// Creates the popup with the actions of `list` for the editor `view`, unless its menu has closed since.
    fn create_quick_action_popup(view: &gpui::WeakEntity<Self>, list: &QuickActionList, origin: MenuOrigin, window: &mut Window, app: &mut App) {
        let prepared = view.update(app, |editor, view_context| {
            let is_wanted = editor.quick_actions.menu.as_ref().is_some_and(|menu| menu.id == list.id) && editor.quick_action_popup.is_none();
            is_wanted.then(|| {
                window.focus(&editor.focus_handle, view_context);
                (editor.menu_rows(), Self::press_beside_text_menu(view_context))
            })
        });
        let Ok(Some((Some(rows), press_beside))) = prepared else { return };
        let popup = Self::create_text_menu(view, (rows, press_beside), origin, None, window, app);
        let kept = view.update(app, |editor, view_context| {
            let closing = view_context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
                MenuPopupEvent::Dismissed => {
                    this.quick_actions.close_menu();
                    this.quick_action_popup = None;
                    popup_context.notify();
                }
            });
            let list_id = list.id;
            let selecting = view_context.observe(&popup, move |this, menu, menu_context| this.follow_selected_action(list_id, &menu, menu_context));
            editor.follow_selected_action(list_id, &popup, view_context);
            editor.quick_action_popup = Some(QuickActionPopup { list: list_id, popup, _subscriptions: [closing, selecting] });
            view_context.notify();
        });
        if kept.is_err() {
            tracing::debug!("an editor closed before its quick actions opened");
        }
    }

    /// Creates a popup with `rows` over the text of the editor `view`, at `origin`. A character that is typed closes it and goes into the text, and a press
    /// beside it goes to `press_beside`. With a `title` it is a list of numbered rows, in which characters only choose ([`MenuPopup::with_title`]).
    pub(crate) fn create_text_menu(
        view: &gpui::WeakEntity<Self>,
        (rows, press_beside): (Vec<MenuItem>, PressBeside),
        origin: MenuOrigin,
        title: Option<&'static str>,
        window: &mut Window,
        app: &mut App,
    ) -> Entity<MenuPopup> {
        let typed_view = view.clone();
        let type_text = move |text: &str, _: &mut Window, typing_app: &mut App| {
            let typed = typed_view.update(typing_app, |editor, view_context| editor.type_from_platform(text, false, view_context));
            if let Ok(Err(message)) = typed {
                report(typing_app, message);
            }
        };
        app.new(|popup_context| {
            let popup = MenuPopup::new(rows, origin.below, window, popup_context).handing_on(press_beside);
            let popup = popup.over_text(origin.line_top, type_text, popup_context);
            if let Some(title) = title { popup.with_title(title) } else { popup }
        })
    }

    /// Returns the rows of the open menu, or `None` when none is open.
    pub(crate) fn menu_rows(&self) -> Option<Vec<MenuItem>> {
        let list = self.quick_actions.menu.as_ref()?;
        Some(action_rows(&list.actions, list.id, self.path_for_commands().as_deref(), &self.impossible_actions(list.id)))
    }

    /// Returns where the menu opens: right below the glyph on the caret's line or at the pointer, whose left edge it shares.
    fn quick_action_menu_origin(&self, app: &App) -> Option<MenuOrigin> {
        if let Some(glyph) = self.quick_actions.bounds_at_pointer.get().filter(|_| self.quick_action_glyph_at_pointer().is_some()) {
            return Some(MenuOrigin { below: glyph.bottom_left(), line_top: glyph.top() });
        }
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let row = model.outlining().display_map().row_of_line(model.caret_line());
        let place = GlyphPlace::new(&geometry, &ActiveTheme::of(app));
        let top = bounds.origin.y + px(self.y_of_row(&geometry, row) + place.top);
        Some(MenuOrigin { below: point(bounds.origin.x + px(place.left), top + px(place.side)), line_top: top })
    }

    /// Returns what this editor does with a press beside a menu over its text: one in the text puts the caret there (QUICKACT-009, MENUBAR-062).
    pub(crate) fn press_beside_text_menu(context: &Context<'_, Self>) -> PressBeside {
        let editor = context.weak_entity();
        let other_pane = Self::press_beside_menus(context);
        PressBeside::new(move |event, window, app| {
            let is_done = editor.update(app, |view, view_context| {
                let is_in_text = event.button == MouseButton::Left && view.is_press_in_text(event);
                if is_in_text {
                    view.pointer_down(event, window, view_context);
                }
                is_in_text
            });
            if !is_done.unwrap_or(true) {
                other_pane.hand_on(event, window, app);
            }
        })
    }

    /// Returns whether `event` is in the text of the pane with the focus, and not in its margins or its scroll bars.
    fn is_press_in_text(&self, event: &MouseDownEvent) -> bool {
        let (Some(geometry), Some(bounds)) = (self.geometry, self.text_bounds.get()) else { return false };
        bounds.contains(&event.position) && geometry.area_at(f32::from(event.position.x - bounds.origin.x)) == EditorArea::Text
    }
}
