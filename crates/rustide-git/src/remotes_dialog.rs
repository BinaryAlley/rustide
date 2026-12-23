//! The dialog that lists, adds, changes and removes the repository's remotes (GITREMOTE-060).

use std::{path::PathBuf, rc::Rc};

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, ParentElement as _, Pixels, Render, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Subscription,
    WeakEntity, Window, div, px, size, transparent_black,
};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DialogError, DialogGiveUp, DialogKey, ModalDialog, TextField, dialog_frame, dialog_text_box, dialog_text_field_style,
    move_focus, to_color, to_pixels,
};
use serde_json::{Value, json};

use crate::{
    GitService, Remote,
    changes_commands::{ADD_REMOTE, EDIT_REMOTE, OPEN_IN_FILE_MANAGER, REMOVE_REMOTE},
    git_service::handler,
};

/// Closes the dialog for the remotes (GITREMOTE-060).
pub(crate) const CLOSE_REMOTES_DIALOG: CommandId = CommandId::new("git.close-remotes-dialog");

/// The title of the dialog (GITREMOTE-060).
const TITLE: &str = "Manage Remotes";

/// What the dialog shows of the open dialog for the remotes (GITREMOTE-060).
#[derive(Debug, Default)]
pub(crate) struct RemotesState {
    /// The dialog, while it is open.
    pub(crate) dialog: Option<RemotesDialogState>,
}

/// The open dialog for the remotes (GITREMOTE-060).
#[derive(Debug)]
pub(crate) struct RemotesDialogState {
    /// The window of the dialog.
    window: Option<ModalDialog>,
}

impl RemotesDialogState {
    /// Closes the window of the dialog.
    pub(crate) fn close(self, context: &mut App) {
        if let Some(window) = self.window {
            window.close(context);
        }
    }
}

/// Registers the commands of the dialog for the remotes (GITREMOTE-060). The commands that add, change and remove a remote are registered with the
/// operations of Git.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is registered already.
pub(crate) fn register_remotes_commands(service: &Entity<GitService>, app: &mut App) -> Result<(), CommandError> {
    let close = Command::new(CLOSE_REMOTES_DIALOG, "Close Manage Remotes Dialog").with_agent_access(AgentAccess::Harmless);
    CommandDispatcher::register(
        app,
        close,
        Some(handler(service, |this, _, context| {
            this.hide_remotes_dialog(context);
            Ok(())
        })),
    )
}

impl GitService {
    /// Returns the state `git.remotes` (GITREMOTE-071): the remotes without secrets, which one Fetch and Push use, and whether the dialog is open.
    pub(crate) fn remotes_state(&self) -> Value {
        let snapshot = self.state.snapshot();
        let remotes: Vec<Value> = snapshot.map_or_else(Vec::new, |snapshot| {
            snapshot
                .remotes
                .iter()
                .map(|remote| {
                    let redacted = Remote::new(&remote.name, &remote.fetch_address, Some(&remote.push_address));
                    json!({
                        "name": redacted.name,
                        "fetchAddress": redacted.fetch_address,
                        "pushAddress": redacted.push_address,
                    })
                })
                .collect()
        });
        json!({
            "remotes": remotes,
            "fetchRemote": snapshot.and_then(|snapshot| snapshot.chosen_fetch_remote()).map(|remote| remote.name.clone()),
            "pushRemote": snapshot.and_then(|snapshot| snapshot.chosen_push_remote()).map(|remote| remote.name.clone()),
            "isDialogOpen": self.remotes.dialog.is_some(),
            "dialog": self.remotes.dialog.is_some().then(|| json!({ "isOpen": true })),
        })
    }

    /// Shows the dialog for the repository's remotes, opening it when it is closed and bringing the open one to the front (GITREMOTE-060).
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005). Nothing has changed then.
    pub(crate) fn show_remotes_dialog(&mut self, context: &mut Context<'_, Self>) -> Result<(), DialogError> {
        if let Some(dialog) = &self.remotes.dialog {
            if let Some(window) = dialog.window {
                window.bring_to_front(context);
            }
            context.notify();
            return Ok(());
        }
        let window = RemotesDialog::open(&context.entity(), context)?;
        self.remotes.dialog = Some(RemotesDialogState { window });
        context.notify();
        Ok(())
    }

    /// Closes the window of the dialog for the remotes, keeping its state for [`Self::hide_remotes_dialog`].
    pub(crate) fn close_remotes_dialog(&mut self, context: &mut Context<'_, Self>) {
        if let Some(dialog) = self.remotes.dialog.take() {
            dialog.close(context);
        }
    }

    /// Closes the dialog for the remotes, as its button, Esc and its close button do (GITREMOTE-060).
    fn hide_remotes_dialog(&mut self, context: &mut Context<'_, Self>) {
        self.close_remotes_dialog(context);
        context.notify();
    }
}

/// What the dialog does in its lower part (GITREMOTE-060).
#[derive(Debug, Clone, PartialEq, Eq)]
enum DialogMode {
    /// It lists the remotes.
    List,
    /// It asks for a new remote.
    Add,
    /// It asks for the name and addresses of the remote `original`.
    Edit {
        /// The remote's name before the change.
        original: String,
        /// The address for fetching before the change.
        fetch_address: String,
        /// The address for pushing before the change.
        push_address: String,
    },
}

/// The content of the dialog's window. It draws the remotes of the service and changes them only with the commands that agents use too.
#[derive(Debug)]
struct RemotesDialog {
    /// The Git service whose remotes it shows. The dialog does not keep a closed service.
    service: WeakEntity<GitService>,
    /// What it shows in its lower part.
    mode: DialogMode,
    /// The remote whose row is selected, if any.
    selected: Option<String>,
    /// The box for the remote's name.
    name_field: Entity<TextField>,
    /// The box for the address to fetch from.
    address_field: Entity<TextField>,
    /// The box for the address to push to.
    push_field: Entity<TextField>,
    /// The problem with what was typed, if there is one.
    problem: Option<String>,
    /// The focus of the button that saves a remote.
    save_focus: FocusHandle,
    /// The focus of the button that cancels the form.
    cancel_focus: FocusHandle,
    /// The subscriptions to the boxes, the service and the theme.
    _subscriptions: Vec<Subscription>,
}

impl RemotesDialog {
    /// Opens the window for the remotes of `service`.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005).
    fn open(service: &Entity<GitService>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let service = service.clone();
        ModalDialog::open(
            app,
            TITLE.into(),
            give_up(service.downgrade()),
            |_, measuring_app| dialog_size(&ActiveTheme::of(measuring_app)),
            move |window, context| Self::new(&service, window, context),
        )
    }

    /// Creates the content of the dialog.
    fn new(service: &Entity<GitService>, _window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let name_field = context.new(|field_context| TextField::new("", style, field_context));
        let address_field = context.new(|field_context| TextField::new("", style, field_context));
        let push_field = context.new(|field_context| TextField::new("", style, field_context));
        let subscriptions = vec![
            context.observe(service, |this, _, context| {
                this.sync_selection(context);
                context.notify();
            }),
            context.observe_global::<ActiveTheme>(|_, context| context.notify()),
        ];
        Self {
            service: service.downgrade(),
            mode: DialogMode::List,
            selected: None,
            name_field,
            address_field,
            push_field,
            problem: None,
            save_focus: context.focus_handle(),
            cancel_focus: context.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// Returns the remotes of the service, without secrets, or none when the dialog is closed.
    fn remotes(&self, app: &App) -> Vec<Remote> {
        self.service.upgrade().and_then(|service| service.read(app).state().snapshot().map(|snapshot| snapshot.remotes.clone())).unwrap_or_default()
    }

    /// Keeps the selected remote only while it is still there.
    fn sync_selection(&mut self, app: &App) {
        let Some(selected) = self.selected.clone() else { return };
        if !self.remotes(app).iter().any(|remote| remote.name == selected) {
            self.selected = None;
        }
    }

    /// Shows the form to add a remote, with the focus in the name box.
    fn start_add(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        self.mode = DialogMode::Add;
        self.problem = None;
        self.name_field.update(context, |field, field_context| field.set_text("", field_context));
        self.address_field.update(context, |field, field_context| field.set_text("", field_context));
        self.push_field.update(context, |field, field_context| field.set_text("", field_context));
        window.focus(&self.name_field.focus_handle(context), context);
        context.notify();
    }

    /// Shows the form to change the selected remote, filled in with its name and addresses.
    fn start_edit(&mut self, remote: Remote, window: &mut Window, context: &mut Context<'_, Self>) {
        self.name_field.update(context, |field, field_context| field.set_text(&remote.name, field_context));
        self.address_field.update(context, |field, field_context| field.set_text(&remote.fetch_address, field_context));
        self.push_field.update(context, |field, field_context| field.set_text(&remote.push_address, field_context));
        self.mode = DialogMode::Edit { original: remote.name, fetch_address: remote.fetch_address, push_address: remote.push_address };
        self.problem = None;
        window.focus(&self.name_field.focus_handle(context), context);
        context.notify();
    }

    /// Returns whether the form can be saved: the name and the address are not empty.
    fn can_save(&self, context: &App) -> bool {
        let name = self.name_field.read(context).text().trim();
        let address = self.address_field.read(context).text().trim();
        !name.is_empty() && !address.is_empty()
    }

    /// Saves the form with the command of Git (GITREMOTE-060). When it starts, the dialog goes back to its list.
    fn save(&mut self, context: &mut Context<'_, Self>) {
        let name = self.name_field.read(context).text().trim().to_owned();
        let address = self.address_field.read(context).text().trim().to_owned();
        let push = self.push_field.read(context).text().trim().to_owned();
        let should_omit_push = match &self.mode {
            DialogMode::Edit { fetch_address, push_address, .. } => push == *push_address && push_address == fetch_address,
            DialogMode::Add | DialogMode::List => false,
        };
        if name.is_empty() {
            self.problem = Some("Type a name for the remote.".to_owned());
            context.notify();
            return;
        }
        if address.is_empty() {
            self.problem = Some("Type the address of the remote.".to_owned());
            context.notify();
            return;
        }
        let mut arguments = CommandArguments::default().with("remote", name.as_str()).with("address", address.as_str());
        if !push.is_empty() && !should_omit_push {
            arguments = arguments.with("push-address", push.as_str());
        }
        let (command, arguments) = match &self.mode {
            DialogMode::Add => (ADD_REMOTE, arguments),
            DialogMode::Edit { original, .. } => (EDIT_REMOTE, arguments.with("name", name.as_str()).with("remote", original.as_str())),
            DialogMode::List => return,
        };
        let outcome = CommandDispatcher::run(command, &arguments, context);
        match outcome {
            CommandOutcome::Started { .. } | CommandOutcome::Completed | CommandOutcome::Asked { .. } => {
                self.mode = DialogMode::List;
                self.problem = None;
                self.selected = None;
                context.notify();
            }
            CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => {
                self.problem = Some(message);
                context.notify();
            }
            CommandOutcome::Unknown => {}
        }
    }

    /// Removes the selected remote after its question (GITREMOTE-060).
    fn remove_selected(&mut self, context: &mut Context<'_, Self>) {
        let Some(selected) = self.selected.clone() else { return };
        let arguments = CommandArguments::default().with("remote", selected.as_str());
        let outcome = CommandDispatcher::run(REMOVE_REMOTE, &arguments, context);
        tracing::debug!(?outcome, "remove remote asked");
    }

    /// Does what the key of `event` says to the dialog.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let key = event.keystroke.key.as_str();
        if event.keystroke.modifiers.modified() {
            return;
        }
        if key == "escape" {
            if self.mode == DialogMode::List {
                let _outcome = CommandDispatcher::run(CLOSE_REMOTES_DIALOG, &CommandArguments::default(), context);
            } else {
                self.mode = DialogMode::List;
                self.problem = None;
                context.notify();
            }
            context.stop_propagation();
            return;
        }
        if self.mode != DialogMode::List {
            match DialogKey::of(event) {
                Some(DialogKey::Confirm) => self.save(context),
                Some(DialogKey::NextControl | DialogKey::PreviousControl) => {
                    let controls = [
                        self.name_field.focus_handle(context),
                        self.address_field.focus_handle(context),
                        self.push_field.focus_handle(context),
                        self.save_focus.clone(),
                        self.cancel_focus.clone(),
                    ];
                    move_focus(&controls, matches!(DialogKey::of(event), Some(DialogKey::NextControl)), window, context);
                }
                _ => return,
            }
            context.stop_propagation();
            context.notify();
        }
    }

    /// Returns the row of the remote `remote` in the list.
    fn render_remote_row(remote: &Remote, is_selected: bool, theme: &Theme, context: &Context<'_, Self>) -> Stateful<Div> {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let fill = if is_selected { to_color(colors.highlight_fill) } else { transparent_black() };
        let border = if is_selected { to_color(colors.highlight_border) } else { transparent_black() };
        let name = remote.name.clone();
        let row_name = remote.name.clone();
        let selector = format!("remotes-row-{}", remote.name);
        div()
            .id(selector.clone())
            .debug_selector(move || selector)
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(to_pixels(metrics.dialog_text_box_height))
            .px(to_pixels(metrics.dialog_list_text_inset))
            .bg(fill)
            .border_1()
            .border_color(border)
            .child(div().flex_1().min_w_0().truncate().child(SharedString::from(name)))
            .child(div().flex_1().min_w_0().truncate().child(SharedString::from(remote.fetch_address.clone())))
            .child(div().flex_1().min_w_0().truncate().child(SharedString::from(remote.push_address.clone())))
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |this: &mut Self, _: &MouseDownEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                    this.selected = Some(row_name.clone());
                    context.notify();
                }),
            )
    }

    /// Returns the list of the remotes, with its heading row.
    fn render_list(&self, remotes: &[Remote], theme: &Theme, context: &Context<'_, Self>) -> Div {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let heading = div()
            .flex()
            .flex_row()
            .w_full()
            .h(to_pixels(metrics.dialog_text_box_height))
            .px(to_pixels(metrics.dialog_list_text_inset))
            .bg(to_color(colors.dialog_title_bar_fill))
            .text_color(to_color(colors.column_heading_text))
            .child(div().flex_1().min_w_0().child("Name"))
            .child(div().flex_1().min_w_0().child("Fetch"))
            .child(div().flex_1().min_w_0().child("Push"));
        let rows: Vec<AnyElement> = if remotes.is_empty() {
            vec![
                div()
                    .px(to_pixels(metrics.dialog_list_text_inset))
                    .py(to_pixels(metrics.dialog_list_gap))
                    .child("This repository has no remotes.")
                    .into_any_element(),
            ]
        } else {
            remotes
                .iter()
                .map(|remote| {
                    let is_selected = self.selected.as_deref() == Some(remote.name.as_str());
                    Self::render_remote_row(remote, is_selected, theme, context).into_any_element()
                })
                .collect()
        };
        div()
            .debug_selector(|| "remotes-list".to_owned())
            .flex()
            .flex_col()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(to_color(colors.dialog_fill))
            .border_1()
            .border_color(to_color(colors.dialog_text_box_border))
            .child(heading)
            .children(rows)
    }

    /// Returns the label and box of one field of the form.
    fn render_field(label: &'static str, field: &Entity<TextField>, selector: &'static str, theme: &Theme, window: &Window, app: &App) -> Div {
        let metrics = &theme.metrics;
        div()
            .debug_selector(move || format!("{selector}-field"))
            .flex_none()
            .mb(to_pixels(metrics.dialog_list_gap))
            .child(div().mb(to_pixels(metrics.dialog_list_gap)).child(label))
            .child(div().debug_selector(move || selector.to_owned()).child(dialog_text_box(field, "".into(), window, app)))
    }

    /// Returns the form to add or change a remote.
    fn render_form(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let can_save = self.can_save(context);
        let save_label = match self.mode {
            DialogMode::Add => "Add",
            DialogMode::Edit { .. } | DialogMode::List => "Save",
        };
        let save_focus = self.save_focus.clone();
        let cancel_focus = self.cancel_focus.clone();
        let save = local_button(save_label, "remotes-save-button", can_save, true, &save_focus, theme)
            .on_click(context.listener(|this: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| this.save(context)));
        let cancel = local_button("Cancel", "remotes-cancel-button", true, false, &cancel_focus, theme).on_click(context.listener(
            |this: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                this.mode = DialogMode::List;
                this.problem = None;
                context.notify();
            },
        ));
        let mut form = div()
            .flex()
            .flex_col()
            .w_full()
            .flex_1()
            .min_h_0()
            .child(Self::render_field("Name", &self.name_field, "remote-name-box", theme, window, context))
            .child(Self::render_field("Fetch address", &self.address_field, "remote-fetch-box", theme, window, context))
            .child(Self::render_field("Push address", &self.push_field, "remote-push-box", theme, window, context));
        if let Some(problem) = &self.problem {
            form = form.child(div().text_color(to_color(theme.colors.text_primary)).child(SharedString::from(problem.clone())));
        }
        form.child(
            div().flex_none().flex().justify_end().gap(to_pixels(metrics.dialog_button_gap)).pt(to_pixels(metrics.dialog_button_top)).child(save).child(cancel),
        )
    }

    /// Returns the buttons under the list: Add, Remove and Edit.
    fn render_list_buttons(&self, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let focus = self.save_focus.clone();
        let add = local_button("Add", "remotes-add-button", true, false, &focus, theme).on_click(
            context
                .listener(|this: &mut Self, _: &ClickEvent, click_window: &mut Window, context: &mut Context<'_, Self>| this.start_add(click_window, context)),
        );
        let has_selection = self.selected.is_some();
        let selected_remote = self.remotes(context).into_iter().find(|remote| Some(&remote.name) == self.selected.as_ref());
        let mut remove = local_button("Remove", "remotes-remove-button", has_selection, false, &focus, theme);
        let mut edit = local_button("Edit", "remotes-edit-button", has_selection, false, &focus, theme);
        if has_selection {
            remove = remove
                .on_click(context.listener(|this: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| this.remove_selected(context)));
        }
        if let Some(remote) = selected_remote {
            edit = edit.on_click(context.listener(move |this: &mut Self, _: &ClickEvent, click_window: &mut Window, context: &mut Context<'_, Self>| {
                this.start_edit(remote.clone(), click_window, context);
            }));
        }
        div()
            .flex_none()
            .flex()
            .justify_start()
            .gap(to_pixels(metrics.dialog_button_gap))
            .pt(to_pixels(metrics.dialog_button_top))
            .pb(to_pixels(metrics.dialog_button_bottom))
            .child(add)
            .child(remove)
            .child(edit)
    }

    /// Returns the line above the list: the repository's name and its path as a link (GITREMOTE-060).
    fn render_repository_line(&self, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let (name, path) = self
            .service
            .upgrade()
            .and_then(|service| {
                let service = service.read(context);
                let snapshot = service.state().snapshot()?;
                Some((snapshot.name().into_owned(), snapshot.top_folder.clone()))
            })
            .unwrap_or_else(|| (String::new(), PathBuf::new()));
        let link = div()
            .id("remotes-repository-path")
            .debug_selector(|| "remotes-repository-path".to_owned())
            .text_color(to_color(colors.link_text))
            .underline()
            .child(path.display().to_string())
            .on_click(context.listener(|_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                let outcome = CommandDispatcher::run(OPEN_IN_FILE_MANAGER, &CommandArguments::default(), context);
                tracing::debug!(?outcome, "remotes repository path clicked");
            }));
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(to_pixels(metrics.dialog_list_gap))
            .mb(to_pixels(metrics.dialog_list_gap))
            .child(div().text_color(to_color(colors.text_primary)).child(name))
            .child(link)
    }
}

impl Render for RemotesDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let remotes = self.remotes(context);
        let body_content = match &self.mode {
            DialogMode::List => self.render_list(&remotes, &theme, context).into_any_element(),
            DialogMode::Add | DialogMode::Edit { .. } => self.render_form(&theme, window, context).into_any_element(),
        };
        let buttons = match self.mode {
            DialogMode::List => self.render_list_buttons(&theme, context),
            DialogMode::Add | DialogMode::Edit { .. } => div(),
        };
        let body = div()
            .flex()
            .flex_col()
            .size_full()
            .px(to_pixels(metrics.dialog_content_inset))
            .pt(to_pixels(metrics.dialog_question_top))
            .child(self.render_repository_line(&theme, context))
            .child(body_content)
            .child(buttons);
        dialog_frame(TITLE.into(), &give_up(self.service.clone()), body, window, context).capture_key_down(context.listener(Self::press_key))
    }
}

/// Returns a button drawn like a dialog button, with `label`, which handles its own click: `is_default` draws the outline of the default button and
/// `is_enabled` its colors.
fn local_button(label: &'static str, selector: &'static str, is_enabled: bool, is_default: bool, focus: &FocusHandle, theme: &Theme) -> Stateful<Div> {
    let metrics = &theme.metrics;
    let colors = &theme.colors;
    let (fill, border, text) = if !is_enabled {
        (colors.dialog_disabled_button_fill, colors.dialog_disabled_button_border, colors.dialog_disabled_button_text)
    } else if is_default {
        (colors.dialog_default_button_fill, colors.dialog_default_button_border, colors.text_primary)
    } else {
        (colors.dialog_button_fill, colors.dialog_text_box_border, colors.text_primary)
    };
    div()
        .id(selector)
        .debug_selector(move || selector.to_owned())
        .track_focus(focus)
        .h(to_pixels(metrics.dialog_button_height))
        .px(to_pixels(metrics.dialog_button_padding))
        .flex()
        .items_center()
        .justify_center()
        .bg(to_color(fill))
        .border_1()
        .border_color(to_color(border))
        .text_color(to_color(text))
        .child(label)
}

/// Returns what closing the window of the dialog does: close the dialog (GITREMOTE-060).
fn give_up(service: WeakEntity<GitService>) -> DialogGiveUp {
    Rc::new(move |app| {
        if service.upgrade().is_none() {
            return;
        }
        let outcome = CommandDispatcher::run(CLOSE_REMOTES_DIALOG, &CommandArguments::default(), app);
        tracing::debug!(?outcome, "the dialog for the remotes was closed");
    })
}

/// Returns how large the dialog is (GITREMOTE-060).
fn dialog_size(theme: &Theme) -> gpui::Size<Pixels> {
    let metrics = &theme.metrics;
    let gap = metrics.dialog_list_gap;
    let parts = [
        metrics.dialog_title_bar_height,
        metrics.dialog_question_top,
        metrics.dialog_question_line_height,
        gap,
        metrics.question_list_height,
        metrics.dialog_button_top,
        metrics.dialog_button_height,
        metrics.dialog_button_bottom,
        metrics.dialog_question_line_height,
        gap,
        metrics.dialog_text_box_height,
        gap,
        metrics.dialog_question_line_height,
        gap,
        metrics.dialog_text_box_height,
    ];
    size(to_pixels(metrics.new_item_dialog_width), parts.into_iter().fold(px(0.0), |height, part| height + to_pixels(part)))
}
