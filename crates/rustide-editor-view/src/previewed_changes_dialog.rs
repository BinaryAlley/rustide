//! The [`PreviewedChangesDialog`] type: the window of the dialog Preview Changes (QUICKACT-011).

use std::{ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, Styled as _, Subscription, Window, div, size,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_theme::{Theme, ThemeMetrics};
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, DialogError, DialogGiveUp, DialogKey, ModalDialog, RunCommandAction, TreeRow, TreeView,
    TreeViewEvent, corner_grip, dialog_frame, icon_of_size, move_focus, to_color, to_pixels,
};

use crate::{
    editor_view::report,
    previewed_change_commands::{APPLY_PREVIEWED_CHANGES, CANCEL_PREVIEWED_CHANGES, SELECT_PREVIEWED_CHANGE, TICK_PREVIEWED_CHANGE, TOGGLE_PREVIEWED_CHANGE},
    previewed_changes::PreviewedChanges,
};

/// The commands whose keys work in the code, beside those that begin with one of [`KEYS_OF_CODE`]. All others belong to the main window, which waits.
const COMMANDS_OF_CODE: [&str; 6] =
    ["edit.copy", "edit.select-all", "edit.toggle-outlining-expansion", "edit.toggle-all-outlining", "view.zoom-in", "view.zoom-out"];

/// What the commands begin with that move the caret or the view.
const KEYS_OF_CODE: [&str; 3] = ["editor.caret-", "editor.select-", "editor.scroll-"];

/// The content of the dialog's window. It draws the open [`PreviewedChanges`] and changes them only with the commands that agents use too.
#[derive(Debug)]
pub(crate) struct PreviewedChangesDialog {
    /// What it shows.
    changes: Entity<PreviewedChanges>,
    /// The tree with the changed places.
    tree: Entity<TreeView>,
    /// The focus of the tree.
    tree_focus: FocusHandle,
    /// The focus of Apply.
    apply_focus: FocusHandle,
    /// The focus of Cancel.
    cancel_focus: FocusHandle,
    /// The focus of the code that was shown last. Another file has an editor of its own, which takes the keyboard over from the one before.
    code_focus: Option<FocusHandle>,
    /// The row that was selected when the tree was refreshed last, to scroll to another one once it is.
    selected: Option<usize>,
    /// The subscriptions to the changes, the tree and the theme.
    _subscriptions: [Subscription; 3],
}

impl PreviewedChangesDialog {
    /// Opens the window for `changes`. Without a main window there is none, and they are the whole dialog.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005).
    pub(crate) fn open(changes: &Entity<PreviewedChanges>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let title = changes.read(app).title();
        let changes = changes.clone();
        let metrics = &ActiveTheme::of(app).metrics;
        let smallest = size(to_pixels(metrics.previewed_changes_minimum_width), to_pixels(metrics.previewed_changes_minimum_height));
        ModalDialog::open_resizable(
            app,
            title.into(),
            give_up(),
            smallest,
            |_, measuring_app| {
                let measured = &ActiveTheme::of(measuring_app).metrics;
                size(to_pixels(measured.previewed_changes_width), to_pixels(measured.previewed_changes_height))
            },
            move |window, context| Self::new(changes, window, context),
        )
    }

    /// Creates the content, with the focus in the tree.
    fn new(changes: Entity<PreviewedChanges>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let [tree_focus, apply_focus, cancel_focus] = [(); 3].map(|()| context.focus_handle());
        window.focus(&tree_focus, context);
        let focus = tree_focus.clone();
        let tree = context.new(|_| TreeView::new().with_name("previewed-changes").without_status_slot().with_side_scrolling().with_focus_handle(focus));
        let subscriptions = [
            context.observe_in(&changes, window, |this, _, observer_window, observer_context| {
                this.keep_keyboard_in_code(observer_window, observer_context);
                this.refresh(observer_context);
            }),
            context.subscribe(&tree, |this, _, event: &TreeViewEvent, tree_context| this.handle_tree_event(*event, tree_context)),
            context.observe_global::<ActiveTheme>(|_, theme_context| theme_context.notify()),
        ];
        let mut dialog = Self { changes, tree, tree_focus, apply_focus, cancel_focus, code_focus: None, selected: None, _subscriptions: subscriptions };
        dialog.code_focus = dialog.focus_of_code(context);
        dialog.refresh(context);
        dialog
    }

    /// Shows the changes as they are now. The rows of the tree are made as they scroll into view, so their number does not slow this down.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let reading = self.changes.clone();
        let changes = self.changes.read(context);
        let (count, selected) = (changes.rows().shown_count(), changes.rows().index_of(changes.selected()));
        let moved_to = selected.filter(|_| selected != self.selected);
        self.selected = selected;
        self.tree.update(context, |tree, tree_context| {
            let build_rows = move |range: Range<usize>, app: &App| -> Vec<TreeRow> { reading.read(app).rows().tree_rows(range) };
            tree.set_row_source(count, build_rows, selected, tree_context);
            if let Some(index) = moved_to {
                tree.scroll_to_row(index);
            }
        });
        context.notify();
    }

    /// Runs the commands that the mouse and the keys in the tree stand for, after the current update.
    fn handle_tree_event(&self, event: TreeViewEvent, context: &mut Context<'_, Self>) {
        match event {
            TreeViewEvent::Selected(index) => self.run_on_row(SELECT_PREVIEWED_CHANGE, index, context),
            TreeViewEvent::Toggled(index) => self.run_on_row(TOGGLE_PREVIEWED_CHANGE, index, context),
            TreeViewEvent::CheckClicked(index) => self.run_on_row(TICK_PREVIEWED_CHANGE, index, context),
            TreeViewEvent::Activated(_)
            | TreeViewEvent::ButtonPressed { .. }
            | TreeViewEvent::ContextMenuRequested { .. }
            | TreeViewEvent::HeadingClicked(_)
            | TreeViewEvent::SelectionChanged { .. } => {}
        }
    }

    /// Runs `command` on the row that shows at `index`, after the current update.
    fn run_on_row(&self, command: CommandId, index: usize, context: &mut Context<'_, Self>) {
        if let Some(number) = self.changes.read(context).rows().number_at(index) {
            let arguments = CommandArguments::default().with("row", number.to_string());
            context.defer(move |app| run(command, &arguments, app));
        }
    }

    /// Gives the keyboard to the editor with the code when that is another one than before, which had it (QUICKACT-011).
    fn keep_keyboard_in_code(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let now = self.focus_of_code(context);
        if now == self.code_focus {
            return;
        }
        let had_keyboard = self.code_focus.as_ref().is_some_and(|before| before.is_focused(window));
        if let Some(focus) = now.as_ref().filter(|_| had_keyboard) {
            window.focus(focus, context);
        }
        self.code_focus = now;
    }

    /// Returns the focus of the code.
    fn focus_of_code(&self, app: &App) -> Option<FocusHandle> {
        Some(self.changes.read(app).code_editor()?.focus_handle(app))
    }

    /// Does what the key of `event` says to the dialog. It sees the keys before the tree and the code do, which keep all the others.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let buttons = [(&self.apply_focus, APPLY_PREVIEWED_CHANGES), (&self.cancel_focus, CANCEL_PREVIEWED_CHANGES)];
        let pressed = buttons.iter().find(|(focus, _)| focus.is_focused(window)).map(|(_, command)| *command);
        let key = event.keystroke.key.as_str();
        match DialogKey::of(event) {
            Some(DialogKey::GiveUp) => run_later(CANCEL_PREVIEWED_CHANGES, context),
            Some(DialogKey::Confirm) => run_later(pressed.unwrap_or(APPLY_PREVIEWED_CHANGES), context),
            Some(DialogKey::Press) => match pressed {
                Some(command) => run_later(command, context),
                None => match self.selected.filter(|_| self.tree_focus.is_focused(window) && self.changes.read(context).rows().ticked().is_some()) {
                    Some(index) => self.run_on_row(TICK_PREVIEWED_CHANGE, index, context),
                    None => return,
                },
            },
            Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)) => {
                let last = [self.apply_focus.clone(), self.cancel_focus.clone()];
                let controls: Vec<FocusHandle> = [self.tree_focus.clone()].into_iter().chain(self.focus_of_code(context)).chain(last).collect();
                move_focus(&controls, direction == DialogKey::NextControl, window, context);
            }
            None if self.tree_focus.is_focused(window) => {
                if !self.tree.update(context, |tree, tree_context| tree.key_down(event, tree_context)) {
                    return;
                }
            }
            None if pressed.is_some() && !event.keystroke.modifiers.modified() && ["left", "right"].contains(&key) => {
                move_focus(&buttons.map(|(focus, _)| focus.clone()), key == "right", window, context);
            }
            // A key that is held down since before the dialog opened is none of its keys.
            None if ["enter", "escape"].contains(&key) => {}
            None => return,
        }
        context.stop_propagation();
        context.notify();
    }

    /// Runs the command of `action`, whose keys were pressed, when it is one for the code and that has the focus. Every other key goes on to
    /// [`Self::press_key`].
    fn run_key_in_code(&self, action: &RunCommandAction, window: &Window, context: &mut Context<'_, Self>) {
        let id = action.command.as_str();
        let is_for_code = COMMANDS_OF_CODE.contains(&id) || KEYS_OF_CODE.iter().any(|start| id.starts_with(start));
        if is_for_code && self.focus_of_code(context).is_some_and(|focus| focus.is_focused(window)) {
            run_later(action.command, context);
        } else {
            context.propagate();
        }
    }

    /// Returns `content` in a frame that shows whether it has the focus.
    fn framed(content: AnyElement, has_focus: bool, theme: &Theme) -> Div {
        let border = if has_focus { theme.colors.focus_outline } else { theme.colors.dialog_list_border };
        div().min_h_0().w_full().border_1().border_color(to_color(border)).bg(to_color(theme.colors.editor_surface)).child(content)
    }

    /// Returns the buttons, in one row at the right.
    fn render_buttons(&self, metrics: &ThemeMetrics) -> Div {
        let button = |label: &'static str, command: CommandId, role: DialogButtonRole, focus: &FocusHandle| {
            DialogButton::new(label.into(), command, CommandArguments::default(), role, focus.clone())
                .with_size(metrics.previewed_changes_button_width, metrics.previewed_changes_button_height)
                .pressed_by(move |_, app| run(command, &CommandArguments::default(), app))
        };
        div()
            .flex_none()
            .flex()
            .justify_end()
            .gap(to_pixels(metrics.previewed_changes_button_gap))
            .child(button("Apply", APPLY_PREVIEWED_CHANGES, DialogButtonRole::Default, &self.apply_focus))
            .child(button("Cancel", CANCEL_PREVIEWED_CHANGES, DialogButtonRole::Plain, &self.cancel_focus))
    }
}

impl Render for PreviewedChangesDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let has_code_focus = self.focus_of_code(context).is_some_and(|focus| focus.is_focused(window));
        self.changes.update(context, |changes, _| changes.set_code_keyboard(has_code_focus));
        let changes = self.changes.read(context);
        let (title, heading, editor) = (changes.title(), changes.heading(), changes.code_editor().cloned());
        let label = |name: &'static str| div().debug_selector(move || name.to_owned()).flex_none().w_full().truncate();
        let warning = changes.warning().map(|text| {
            let mark = div().flex_none().mr(to_pixels(metrics.rename_box_mark_gap)).child(icon_of_size("warning", metrics.rename_box_mark_size, window));
            label("previewed-changes-warning").flex().items_center().child(mark).child(text)
        });
        let tree = Self::framed(self.tree.clone().into_any_element(), self.tree_focus.is_focused(window), &theme)
            .debug_selector(|| "previewed-changes-tree".to_owned())
            .track_focus(&self.tree_focus)
            .flex_none()
            .h(to_pixels(metrics.previewed_changes_tree_height));
        let shown_code = div().size_full().children(editor).into_any_element();
        let code = Self::framed(shown_code, has_code_focus, &theme).debug_selector(|| "previewed-changes-code".to_owned()).flex_1();
        let inset = to_pixels(metrics.previewed_changes_inset);
        let body = div()
            .flex()
            .flex_col()
            .gap(inset / 2.0)
            .px(inset)
            .pt(inset / 2.0)
            .pb(inset)
            .child(label("previewed-changes-heading").child(heading))
            .children(warning)
            .child(tree)
            .child(label("previewed-changes-label").child("Preview Code Changes:"))
            .child(code)
            .child(self.render_buttons(metrics).pt(inset / 2.0));
        let grip = corner_grip(false, to_color(theme.colors.grip_dots));
        dialog_frame(title.into(), &give_up(), body, window, context)
            .child(div().absolute().right_0().bottom_0().size(to_pixels(metrics.options_grip_size)).child(grip))
            .on_action(context.listener(|this, action: &RunCommandAction, action_window, action_context| {
                this.run_key_in_code(action, action_window, action_context);
            }))
            .capture_key_down(context.listener(Self::press_key))
    }
}

/// Returns what closing the window does.
fn give_up() -> DialogGiveUp {
    Rc::new(|app| run(CANCEL_PREVIEWED_CHANGES, &CommandArguments::default(), app))
}

/// Runs `command` after the current update.
fn run_later(command: CommandId, context: &mut Context<'_, PreviewedChangesDialog>) {
    context.defer(move |app| run(command, &CommandArguments::default(), app));
}

/// Runs `command` with `arguments`. The status bar says why when it does nothing.
fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "the dialog for previewed changes");
    if let CommandOutcome::Failed { message } = outcome {
        report(app, message);
    }
}
