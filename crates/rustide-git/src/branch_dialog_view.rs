//! The windows of the New Branch and Rename Branch dialogs (GITBRANCH-040, GITBRANCH-050, GITBASE-064).

use std::{
    fmt::{self, Formatter},
    ops::Range,
    rc::Rc,
};

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, ElementId, Entity, FocusHandle, Focusable as _, FontWeight, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement as _, Render, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Subscription, UniformListScrollHandle, WeakEntity, Window, div, prelude::FluentBuilder as _, px, size, transparent_black, uniform_list,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, DialogError, DialogGiveUp, DialogKey, KeptScrollBar, ListScrollBar, ModalDialog, TextField,
    TextFieldEvent, dialog_drop_down_box, dialog_frame, dialog_text_box, dialog_text_field_style, icon_of_size, move_focus, outlined_check_box, to_color,
    to_pixels,
};

use crate::{
    BranchList, GitService, RepositorySnapshot,
    branch_dialog_form::{BranchBaseList, BranchDialogForm, BranchDialogKind},
    branch_picker_state::BranchTab,
    changes_commands::NEW_BRANCH,
    git_commands::{
        CANCEL_BRANCH_DIALOG, RENAME_BRANCH, SELECT_BRANCH_DIALOG_TAB, SET_BRANCH_DIALOG_BASE, SET_BRANCH_DIALOG_FILTER, SET_BRANCH_DIALOG_NAME,
        TOGGLE_BRANCH_DIALOG_BASE_LIST, TOGGLE_BRANCH_DIALOG_CHECKOUT, TOGGLE_BRANCH_DIALOG_TRACK,
    },
};

/// The title of the dialog to create a branch (GITBRANCH-040).
const NEW_TITLE: &str = "Create a new branch";

/// The title of the dialog to rename a branch (GITBRANCH-050).
const RENAME_TITLE: &str = "Rename Branch";

/// The height of the filter box, the tabs and the line above the rows of the "Based on:" list.
const BASE_LIST_HEADER: f32 = 54.0;

/// One branch of the "Based on:" list.
#[derive(Debug, Clone)]
struct BaseRow {
    /// The branch's name as the picker shows it.
    name: String,
    /// Its whole name, by which it is chosen (GITBRANCH-073).
    whole_name: String,
    /// Whether it is the current branch.
    is_current: bool,
}

/// What one drawing of the branch dialog reads from the service.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the state of the dialog is a set of independent check boxes and enablements that automation reads as booleans"
)]
struct DialogSummary {
    /// Which dialog it is.
    kind: BranchDialogKind,
    /// The text of the name box.
    name: String,
    /// The base branch of the New Branch dialog.
    base: String,
    /// The open "Based on:" list.
    base_list: BranchBaseList,
    /// Whether "Checkout branch" is ticked.
    is_checkout_checked: bool,
    /// Whether "Track remote branch" is shown.
    is_track_visible: bool,
    /// Whether "Track remote branch" is ticked.
    is_track_checked: bool,
    /// The line below the name box, if any (GITBRANCH-041, GITBRANCH-042).
    message: Option<String>,
    /// Whether Create or Rename can be pressed.
    can_confirm: bool,
    /// The note of the Rename dialog about the branch on the server (GITBRANCH-050).
    note: Option<String>,
    /// The rows of the "Based on:" list, filtered by its tab and filter.
    base_rows: Vec<BaseRow>,
    /// Whether there is any branch on a server.
    has_remote: bool,
}

/// The view of the open branch dialog. It draws the form in [`GitService`] and changes it only through commands.
pub(crate) struct BranchDialogView {
    /// The Git service with the form. The view does not keep a closed service.
    service: WeakEntity<GitService>,
    /// The name box.
    name_field: Entity<TextField>,
    /// The filter box of the "Based on:" list.
    base_filter_field: Entity<TextField>,
    /// The focus of the name box.
    name_focus: FocusHandle,
    /// The focus of the "Based on:" drop-down.
    base_focus: FocusHandle,
    /// The focus of the filter box of the "Based on:" list.
    base_filter_focus: FocusHandle,
    /// How far the list "Based on:" is scrolled.
    base_scroll: UniformListScrollHandle,
    /// The focus of the tabs of the "Based on:" list.
    tabs_focus: [FocusHandle; 2],
    /// The focus of "Checkout branch".
    checkout_focus: FocusHandle,
    /// The focus of "Track remote branch".
    track_focus: FocusHandle,
    /// The focus of the default button.
    confirm_focus: FocusHandle,
    /// The focus of Cancel.
    cancel_focus: FocusHandle,
    /// The subscriptions to the boxes, the service and the theme.
    _subscriptions: Vec<Subscription>,
}

impl fmt::Debug for BranchDialogView {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("BranchDialogView").finish_non_exhaustive()
    }
}

impl BranchDialogView {
    /// Opens the window of the dialog for the form that `service` gets (GITBRANCH-040, GITBRANCH-050).
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005). The service gets no form then.
    pub(crate) fn open(service: &Entity<GitService>, is_new: bool, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let theme = ActiveTheme::of(app);
        let (title, width, height) = if is_new {
            (NEW_TITLE, theme.metrics.git_branch_create_dialog_width, theme.metrics.git_branch_create_dialog_height)
        } else {
            (RENAME_TITLE, theme.metrics.git_branch_rename_dialog_width, theme.metrics.git_branch_rename_dialog_height)
        };
        let service = service.clone();
        ModalDialog::open(
            app,
            title.into(),
            give_up(service.downgrade()),
            move |_, _| size(to_pixels(width), to_pixels(height)),
            move |window, context| Self::new(&service, window, context),
        )
    }

    /// Creates the content, with the focus in the name box.
    fn new(service: &Entity<GitService>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let (name, base_filter) = {
            let git = service.read(context);
            git.branch_dialog.as_ref().map_or((String::new(), String::new()), |form| (form.name.clone(), form.base_list.filter.clone()))
        };
        let name_field = context.new(|field_context| TextField::new(&name, style, field_context).keeping_focus());
        let base_filter_field = context.new(|field_context| TextField::new(&base_filter, style, field_context).keeping_focus());
        let name_focus = name_field.read(context).focus_handle(context);
        let base_filter_focus = base_filter_field.read(context).focus_handle(context);
        window.focus(&name_focus, context);
        let subscriptions = vec![
            context.subscribe(&name_field, |this, _, event: &TextFieldEvent, context| match event {
                TextFieldEvent::Changed => this.take_typed_name(context),
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
            context.subscribe(&base_filter_field, |this, _, event: &TextFieldEvent, context| match event {
                TextFieldEvent::Changed => this.take_typed_base_filter(context),
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
            context.observe(service, |this, _, context| this.follow_form(context)),
            context.observe_release(service, |_, closed_service, context| {
                if let Some(form) = closed_service.branch_dialog.take() {
                    form.close(context);
                }
            }),
            context.observe_global::<ActiveTheme>(|_, context| context.notify()),
        ];
        Self {
            service: service.downgrade(),
            name_field,
            base_filter_field,
            name_focus,
            base_focus: context.focus_handle(),
            base_filter_focus,
            base_scroll: UniformListScrollHandle::new(),
            tabs_focus: [context.focus_handle(), context.focus_handle()],
            checkout_focus: context.focus_handle(),
            track_focus: context.focus_handle(),
            confirm_focus: context.focus_handle(),
            cancel_focus: context.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// Returns what the form holds now, or `None` once it is closed.
    fn summary(&self, app: &App) -> Option<DialogSummary> {
        let service = self.service.upgrade()?;
        let git = service.read(app);
        let form = git.branch_dialog.as_ref()?;
        let snapshot = git.state().snapshot();
        let listing = git.branches.listing();
        let base_rows = listing.map_or_else(Vec::new, |listing| base_rows(listing, snapshot, &form.base_list));
        Some(DialogSummary {
            kind: form.kind.clone(),
            name: form.name.clone(),
            base: form.shown_base().to_owned(),
            base_list: form.base_list.clone(),
            is_checkout_checked: form.is_checkout_checked,
            is_track_visible: form.is_track_visible(),
            is_track_checked: form.is_track_checked(),
            message: snapshot.and_then(|ready| form.message(listing, ready)),
            can_confirm: snapshot.is_some_and(|ready| form.is_confirm_enabled(listing, ready)),
            note: form.note(),
            base_rows,
            has_remote: listing.is_some_and(BranchList::has_remote_branches),
        })
    }

    /// Returns the arguments that pressing Create runs `git.new-branch` with (GITBRANCH-042). The base is named whole, so that it is the one that was chosen
    /// (GITBRANCH-073).
    fn creation_arguments(&self, app: &App) -> CommandArguments {
        let arguments = |form: &BranchDialogForm| form.creation_arguments().with("based-on", form.whole_base());
        self.service.upgrade().and_then(|service| service.read(app).branch_dialog.as_ref().map(arguments)).unwrap_or_default()
    }

    /// Returns the arguments that pressing Rename runs `git.rename-branch` with (GITBRANCH-050).
    fn rename_arguments(&self, app: &App) -> CommandArguments {
        self.service.upgrade().and_then(|service| service.read(app).branch_dialog.as_ref().map(BranchDialogForm::rename_arguments)).unwrap_or_default()
    }

    /// Puts what was typed in the name box into the form, which turns spaces into hyphens (GITBRANCH-041).
    fn take_typed_name(&self, context: &mut Context<'_, Self>) {
        let text = self.name_field.read(context).text().to_owned();
        if self.summary(context).is_some_and(|summary| summary.name != text) {
            let arguments = CommandArguments::default().with("name", text);
            run(&self.service, SET_BRANCH_DIALOG_NAME, &arguments, context);
        }
    }

    /// Puts what was typed in the filter box of the "Based on:" list into the form (GITBRANCH-040).
    fn take_typed_base_filter(&self, context: &mut Context<'_, Self>) {
        let text = self.base_filter_field.read(context).text().to_owned();
        if self.summary(context).is_some_and(|summary| summary.base_list.filter != text) {
            let arguments = CommandArguments::default().with("text", text);
            run(&self.service, SET_BRANCH_DIALOG_FILTER, &arguments, context);
        }
    }

    /// Shows the form in the boxes when a command changed it.
    fn follow_form(&self, context: &mut Context<'_, Self>) {
        context.notify();
        let Some(summary) = self.summary(context) else { return };
        self.name_field.update(context, |field, field_context| {
            if field.text() != summary.name.as_str() {
                field.set_text(&summary.name, field_context);
            }
        });
        self.base_filter_field.update(context, |field, field_context| {
            if field.text() != summary.base_list.filter.as_str() {
                field.set_text(&summary.base_list.filter, field_context);
            }
        });
    }

    /// Runs the command of Create or Rename with the arguments of the form as it is now (GITBRANCH-042, GITBRANCH-050).
    fn confirm(&self, is_new: bool, context: &mut Context<'_, Self>) {
        if is_new {
            let arguments = self.creation_arguments(context);
            run(&self.service, NEW_BRANCH, &arguments, context);
        } else {
            let arguments = self.rename_arguments(context);
            run(&self.service, RENAME_BRANCH, &arguments, context);
        }
    }

    /// Does what the key of `event` says to the dialog (QUESTION-025). It sees the keys before the boxes do, which keeps all the others.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(summary) = self.summary(context) else { return };
        let is_new = matches!(summary.kind, BranchDialogKind::New);
        match DialogKey::of(event) {
            Some(DialogKey::Confirm) => {
                if self.cancel_focus.is_focused(window) {
                    run(&self.service, CANCEL_BRANCH_DIALOG, &CommandArguments::default(), context);
                } else if !self.base_filter_focus.is_focused(window) && summary.can_confirm {
                    self.confirm(is_new, context);
                }
            }
            Some(DialogKey::Press) => {
                if self.checkout_focus.is_focused(window) && is_new {
                    run(&self.service, TOGGLE_BRANCH_DIALOG_CHECKOUT, &CommandArguments::default(), context);
                } else if self.track_focus.is_focused(window) && summary.is_track_visible {
                    run(&self.service, TOGGLE_BRANCH_DIALOG_TRACK, &CommandArguments::default(), context);
                } else if self.base_focus.is_focused(window) && is_new {
                    run(&self.service, TOGGLE_BRANCH_DIALOG_BASE_LIST, &CommandArguments::default(), context);
                } else if self.tabs_focus[0].is_focused(window) && is_new && summary.base_list.is_open {
                    let arguments = CommandArguments::default().with("tab", BranchTab::Locals.name());
                    run(&self.service, SELECT_BRANCH_DIALOG_TAB, &arguments, context);
                } else if self.tabs_focus[1].is_focused(window) && is_new && summary.base_list.is_open {
                    let arguments = CommandArguments::default().with("tab", BranchTab::Remotes.name());
                    run(&self.service, SELECT_BRANCH_DIALOG_TAB, &arguments, context);
                } else if self.cancel_focus.is_focused(window) {
                    run(&self.service, CANCEL_BRANCH_DIALOG, &CommandArguments::default(), context);
                } else if self.confirm_focus.is_focused(window) && summary.can_confirm {
                    self.confirm(is_new, context);
                }
            }
            Some(DialogKey::GiveUp) => run(&self.service, CANCEL_BRANCH_DIALOG, &CommandArguments::default(), context),
            Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)) => {
                let mut controls = vec![self.name_focus.clone()];
                if is_new {
                    controls.push(self.base_focus.clone());
                    if summary.base_list.is_open {
                        controls.push(self.base_filter_focus.clone());
                        controls.extend(self.tabs_focus.iter().cloned());
                    }
                    controls.push(self.checkout_focus.clone());
                    if summary.is_track_visible {
                        controls.push(self.track_focus.clone());
                    }
                }
                controls.push(self.confirm_focus.clone());
                controls.push(self.cancel_focus.clone());
                move_focus(&controls, direction == DialogKey::NextControl, window, context);
            }
            None => return,
        }
        context.stop_propagation();
        context.notify();
    }
}

impl Render for BranchDialogView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let Some(summary) = self.summary(context) else {
            return div().size_full();
        };
        let title = match summary.kind {
            BranchDialogKind::New => NEW_TITLE,
            BranchDialogKind::Rename { .. } => RENAME_TITLE,
        };
        let body = match &summary.kind {
            BranchDialogKind::New => self.render_new(&summary, &theme, window, context),
            BranchDialogKind::Rename { .. } => self.render_rename(&summary, &theme, window, context),
        };
        dialog_frame(title.into(), &give_up(self.service.clone()), body, window, context).capture_key_down(context.listener(Self::press_key))
    }
}

impl BranchDialogView {
    /// Returns the body of the New Branch dialog (GITBRANCH-040).
    #[expect(clippy::too_many_lines, reason = "the dialog's body is one layout of its controls, which reads best in order")]
    fn render_new(&self, summary: &DialogSummary, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let gap = to_pixels(metrics.git_branch_dialog_gap);
        let line_height = to_pixels(metrics.git_branch_dialog_line_height);
        let content_inset = to_pixels(metrics.dialog_content_inset);
        let message = summary.message.clone().map(|text| {
            div().debug_selector(|| "git-branch-message".to_owned()).flex_none().h(line_height).text_color(to_color(colors.wrong_field)).truncate().child(text)
        });
        let mut name_widget = dialog_text_box(&self.name_field, "Enter a branch name (Required)".into(), window, context);
        if summary.message.is_some() {
            name_widget = name_widget.border_color(to_color(colors.wrong_field));
        }
        let name_box = div().debug_selector(|| "git-branch-name-box".to_owned()).flex_none().mb(gap).child(name_widget);
        let base_box = div()
            .id("git-branch-base-box")
            .debug_selector(|| "git-branch-base-box".to_owned())
            .relative()
            .flex_none()
            .mt(gap)
            .track_focus(&self.base_focus)
            .on_click(context.listener(|_: &mut Self, _: &ClickEvent, _: &mut Window, context: &mut Context<'_, Self>| {
                let outcome = CommandDispatcher::run(TOGGLE_BRANCH_DIALOG_BASE_LIST, &CommandArguments::default(), context);
                tracing::debug!(?outcome, "Based on clicked");
            }))
            .child(dialog_drop_down_box(SharedString::from(summary.base.clone()), true, window, context));
        let base_list = summary.base_list.is_open.then(|| self.render_base_list(summary, theme, context));
        let based_on = div()
            .debug_selector(|| "git-branch-based-on".to_owned())
            .flex_none()
            .mb(gap)
            .flex()
            .flex_col()
            .child(div().flex_none().h(line_height).child("Based on:"))
            .child(div().relative().flex_none().child(base_box).children(base_list));
        let checkout_row = check_row(
            "git-branch-checkout",
            "Checkout branch",
            summary.is_checkout_checked,
            &self.checkout_focus,
            theme,
            context,
            TOGGLE_BRANCH_DIALOG_CHECKOUT,
        );
        let track_row = summary.is_track_visible.then(|| {
            check_row("git-branch-track", "Track remote branch", summary.is_track_checked, &self.track_focus, theme, context, TOGGLE_BRANCH_DIALOG_TRACK)
        });
        let can_confirm = summary.can_confirm;
        let confirm_arguments = self.creation_arguments(context);
        let create = DialogButton::new("Create".into(), NEW_BRANCH, confirm_arguments, DialogButtonRole::Default, self.confirm_focus.clone())
            .with_selector("git-branch-create")
            .enabled_when(can_confirm);
        let cancel = DialogButton::new("Cancel".into(), CANCEL_BRANCH_DIALOG, CommandArguments::default(), DialogButtonRole::Plain, self.cancel_focus.clone())
            .with_selector("git-branch-cancel");
        let buttons = div().flex_none().flex().justify_end().gap(to_pixels(metrics.dialog_button_gap)).child(create).child(cancel);
        div()
            .debug_selector(|| "git-branch-dialog".to_owned())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .h_full()
            .px(content_inset)
            .pt(to_pixels(metrics.git_branch_dialog_top_inset))
            .pb(to_pixels(metrics.git_branch_dialog_bottom_inset))
            .text_color(to_color(colors.text_primary))
            .child(div().flex_none().h(line_height).mb(gap).child("Branch name:"))
            .child(name_box)
            .children(message)
            .child(based_on)
            .child(div().flex_none().mb(to_pixels(metrics.git_branch_dialog_check_box_gap_y)).child(checkout_row))
            .children(track_row.map(|row| div().flex_none().mb(to_pixels(metrics.git_branch_dialog_check_box_gap_y)).child(row)))
            .child(buttons)
    }

    /// Returns the "Based on:" list of the picker's branches, as wide as the field (GITBRANCH-040).
    #[expect(clippy::too_many_lines, reason = "the drop-down's filter box, tabs and rows are one layout, which reads best in order")]
    fn render_base_list(&self, summary: &DialogSummary, theme: &Theme, context: &mut Context<'_, Self>) -> AnyElement {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let row_height = f32::from(to_pixels(metrics.git_branch_picker_row_height));
        let max_height = f32::from(to_pixels(metrics.git_branch_dialog_base_list_max_height));
        let min_height = f32::from(to_pixels(metrics.git_branch_dialog_base_list_min_height));
        let rows = Rc::new(summary.base_rows.clone());
        let is_empty = rows.is_empty();
        let rows_for_list = Rc::clone(&rows);
        let row_count = f32::from(u16::try_from(rows.len()).unwrap_or(u16::MAX));
        let wanted = BASE_LIST_HEADER + row_count * row_height;
        let panel_height = wanted.clamp(min_height, max_height);
        let list_height = (panel_height - BASE_LIST_HEADER).max(row_height);
        let is_scrolled = row_count * row_height > list_height + 0.5;
        let list = uniform_list(
            "git-branch-base-list-rows",
            rows.len(),
            context.processor(move |_, range: Range<usize>, list_window, list_context| {
                let list_theme = ActiveTheme::of(list_context);
                let list_colors = list_theme.colors.clone();
                let mut elements = Vec::with_capacity(range.len());
                for index in range {
                    let Some(row) = rows_for_list.get(index) else { continue };
                    elements.push(render_base_row(index, row, &list_theme, &list_colors, list_window, list_context));
                }
                elements
            }),
        )
        .track_scroll(&self.base_scroll)
        .pr(px(if is_scrolled { ListScrollBar::WIDTH } else { 0.0 }))
        .h(px(list_height));
        let scroll = self.base_scroll.0.borrow().base_handle.clone();
        let bar = is_scrolled.then(|| KeptScrollBar::new("git-branch-base-scroll-bar", &scroll, px(row_height)));
        let filter_focus = self.base_filter_focus.clone();
        let filter_box = div()
            .id("git-branch-base-filter-box")
            .relative()
            .flex_none()
            .h(to_pixels(metrics.git_branch_picker_filter_height))
            .bg(to_color(colors.git_box_fill))
            .border_1()
            .border_color(to_color(colors.git_box_border))
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |_: &mut Self, _: &MouseDownEvent, click_window: &mut Window, context: &mut Context<'_, Self>| {
                    click_window.focus(&filter_focus, context);
                }),
            )
            .when(summary.base_list.filter.is_empty(), |area| {
                area.child(
                    div()
                        .debug_selector(|| "git-branch-base-filter-placeholder".to_owned())
                        .absolute()
                        .left(to_pixels(metrics.git_branch_picker_filter_text_inset))
                        .top_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .text_color(to_color(colors.git_box_placeholder))
                        .child("Filter branches"),
                )
            })
            .child(
                div()
                    .size_full()
                    .px(to_pixels(metrics.git_branch_picker_filter_text_inset))
                    .text_color(to_color(colors.git_box_text))
                    .child(self.base_filter_field.clone()),
            );
        let local_tab = base_tab(BranchTab::Locals, summary.base_list.tab, &self.tabs_focus[0], theme, context);
        let remote_tab = base_tab(BranchTab::Remotes, summary.base_list.tab, &self.tabs_focus[1], theme, context);
        let empty = is_empty.then(|| {
            let text =
                if summary.base_list.tab == BranchTab::Remotes && !summary.has_remote { "This repository has no server." } else { "No branch has this name." };
            div()
                .debug_selector(|| "git-branch-base-empty".to_owned())
                .h(px(list_height))
                .flex()
                .items_center()
                .pl(to_pixels(metrics.git_branch_picker_empty_inset))
                .text_color(to_color(colors.text_dim))
                .child(text)
        });
        let top = f32::from(to_pixels(metrics.dialog_text_box_height)) + 2.0;
        let listed: Option<AnyElement> = if is_empty {
            empty.map(IntoElement::into_any_element)
        } else {
            Some(div().relative().h(px(list_height)).child(list).children(bar).into_any_element())
        };
        div()
            .debug_selector(|| "git-branch-base-list".to_owned())
            .absolute()
            .top(px(top))
            .left_0()
            .right_0()
            .flex()
            .flex_col()
            .bg(to_color(colors.dialog_fill))
            .border_1()
            .border_color(to_color(colors.dialog_list_border))
            .child(filter_box)
            .child(div().flex_none().flex().flex_row().h(px(31.0)).items_center().pl(px(15.0)).gap(px(12.0)).child(local_tab).child(remote_tab))
            .child(div().flex_none().w_full().h(px(1.0)).bg(to_color(colors.git_branch_picker_list_line)))
            .children(listed)
            .into_any_element()
    }

    /// Returns the body of the Rename Branch dialog (GITBRANCH-050).
    fn render_rename(&self, summary: &DialogSummary, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let gap = to_pixels(metrics.git_branch_dialog_gap);
        let line_height = to_pixels(metrics.git_branch_dialog_line_height);
        let content_inset = to_pixels(metrics.dialog_content_inset);
        let is_failure = summary.message.is_some();
        let info_text = summary.message.clone().or_else(|| summary.note.clone());
        let info = info_text.map(|text| {
            div()
                .debug_selector(|| "git-branch-message".to_owned())
                .flex_none()
                .h(line_height)
                .text_color(to_color(if is_failure { colors.wrong_field } else { colors.text_dim }))
                .truncate()
                .child(text)
        });
        let branch = self
            .service
            .upgrade()
            .and_then(|service| service.read(context).branch_dialog.as_ref().and_then(|form| form.renamed_branch().map(str::to_owned)))
            .unwrap_or_default();
        let name_row = div().flex_none().flex().flex_row().items_center().gap(gap).mb(gap).child(div().flex_none().child("Name:")).child(
            div().debug_selector(|| "git-branch-name-box".to_owned()).flex_1().min_w_0().child({
                let mut name_widget = dialog_text_box(&self.name_field, SharedString::from(branch), window, context);
                if summary.message.is_some() {
                    name_widget = name_widget.border_color(to_color(colors.wrong_field));
                }
                name_widget
            }),
        );
        let can_confirm = summary.can_confirm;
        let rename_arguments = self.rename_arguments(context);
        let rename = DialogButton::new("Rename".into(), RENAME_BRANCH, rename_arguments, DialogButtonRole::Default, self.confirm_focus.clone())
            .with_selector("git-branch-rename")
            .enabled_when(can_confirm);
        let cancel = DialogButton::new("Cancel".into(), CANCEL_BRANCH_DIALOG, CommandArguments::default(), DialogButtonRole::Plain, self.cancel_focus.clone())
            .with_selector("git-branch-cancel");
        let buttons = div().flex_none().flex().justify_end().gap(to_pixels(metrics.dialog_button_gap)).child(rename).child(cancel);
        div()
            .debug_selector(|| "git-branch-dialog".to_owned())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .h_full()
            .px(content_inset)
            .pt(to_pixels(metrics.git_branch_dialog_top_inset))
            .pb(to_pixels(metrics.git_branch_dialog_bottom_inset))
            .text_color(to_color(colors.text_primary))
            .child(name_row)
            .children(info)
            .child(buttons)
    }
}

/// Returns the rows of the "Based on:" list of `listing` with `base_list`, filtered by its tab and filter (GITBRANCH-040).
fn base_rows(listing: &BranchList, snapshot: Option<&RepositorySnapshot>, base_list: &BranchBaseList) -> Vec<BaseRow> {
    let is_remote = base_list.tab == BranchTab::Remotes;
    let current = snapshot.and_then(|ready| ready.branch.as_deref());
    listing
        .branches
        .iter()
        .filter(|branch| branch.is_remote == is_remote && branch.matches_filter(&base_list.filter))
        .map(|branch| BaseRow {
            name: branch.name.clone(),
            whole_name: branch.ref_name(),
            is_current: !branch.is_remote && current == Some(branch.name.as_str()),
        })
        .collect()
}

/// Draws one row of the "Based on:" list (GITBRANCH-040).
fn render_base_row(
    index: usize,
    row: &BaseRow,
    theme: &Theme,
    colors: &rustide_theme::ThemeColors,
    window: &Window,
    context: &mut Context<'_, BranchDialogView>,
) -> AnyElement {
    let metrics = &theme.metrics;
    let name = row.name.clone();
    let arguments = CommandArguments::default().with("branch", row.whole_name.clone());
    let glyph = icon_of_size("branch", metrics.icon_size, window);
    div()
        .id(ElementId::NamedInteger("git-branch-base-row".into(), u64::try_from(index).unwrap_or(u64::MAX)))
        .debug_selector(move || format!("git-branch-base-row-{index}"))
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .h(to_pixels(metrics.git_branch_picker_row_height))
        .pl(to_pixels(metrics.git_branch_picker_row_glyph_left))
        .gap(to_pixels(metrics.git_branch_picker_row_glyph_gap))
        .bg(transparent_black())
        .hover(move |style| style.bg(to_color(colors.git_branch_picker_row_fill)))
        .child(glyph)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(to_color(colors.git_branch_picker_branch_text))
                .when(row.is_current, |text| text.font_weight(FontWeight::BOLD))
                .child(name),
        )
        .on_click(context.listener(move |_: &mut BranchDialogView, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, BranchDialogView>| {
            let outcome = CommandDispatcher::run(SET_BRANCH_DIALOG_BASE, &arguments, click_context);
            tracing::debug!(?outcome, "base branch chosen");
        }))
        .into_any_element()
}

/// Returns one tab of the "Based on:" list (GITBRANCH-040).
fn base_tab(tab: BranchTab, shown: BranchTab, focus: &FocusHandle, theme: &Theme, context: &Context<'_, BranchDialogView>) -> Stateful<Div> {
    let colors = &theme.colors;
    let metrics = &theme.metrics;
    let name = match tab {
        BranchTab::Locals => "Locals",
        BranchTab::Remotes => "Remotes",
    };
    let selector = match tab {
        BranchTab::Locals => "git-branch-base-tab-locals",
        BranchTab::Remotes => "git-branch-base-tab-remotes",
    };
    let arguments = CommandArguments::default().with("tab", tab.name());
    let is_selected = tab == shown;
    let underline = is_selected.then(|| {
        div()
            .absolute()
            .left(px(-1.0))
            .right(px(-1.0))
            .bottom_0()
            .h(to_pixels(metrics.git_branch_picker_tab_line_height))
            .bg(to_color(colors.git_branch_picker_tab_line))
    });
    div()
        .id(selector)
        .debug_selector(move || selector.to_owned())
        .relative()
        .h_full()
        .flex()
        .items_center()
        .track_focus(focus)
        .font_weight(FontWeight::BOLD)
        .text_color(to_color(colors.git_branch_picker_tab_text))
        .hover(move |style| style.text_color(to_color(colors.git_branch_picker_tab_hover_text)))
        .on_click(context.listener(move |_: &mut BranchDialogView, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, BranchDialogView>| {
            let outcome = CommandDispatcher::run(SELECT_BRANCH_DIALOG_TAB, &arguments, click_context);
            tracing::debug!(?outcome, "base list tab chosen");
        }))
        .child(div().relative().child(name).children(underline))
}

/// Returns the row of a check box with `label`, named `selector` (GITBRANCH-040).
#[expect(clippy::too_many_arguments, reason = "one row needs its selector, label, state, focus, theme, context and command")]
fn check_row(
    selector: &'static str,
    label: &'static str,
    is_checked: bool,
    focus: &FocusHandle,
    theme: &Theme,
    context: &Context<'_, BranchDialogView>,
    command: CommandId,
) -> Stateful<Div> {
    let metrics = &theme.metrics;
    let colors = &theme.colors;
    let focus_for_down = focus.clone();
    div()
        .id(selector)
        .debug_selector(move || selector.to_owned())
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(to_pixels(metrics.git_branch_dialog_check_box_gap))
        .h(to_pixels(metrics.git_branch_dialog_line_height))
        .track_focus(focus)
        .on_mouse_down(
            MouseButton::Left,
            context.listener(
                move |_: &mut BranchDialogView, _: &MouseDownEvent, down_window: &mut Window, down_context: &mut Context<'_, BranchDialogView>| {
                    down_window.focus(&focus_for_down, down_context);
                },
            ),
        )
        .on_click(context.listener(move |_: &mut BranchDialogView, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, BranchDialogView>| {
            let outcome = CommandDispatcher::run(command, &CommandArguments::default(), click_context);
            tracing::debug!(?outcome, "branch dialog check box clicked");
        }))
        .child(outlined_check_box(
            is_checked,
            selector,
            (metrics.dialog_radio_size, metrics.dialog_radio_size),
            colors.dialog_check_box_outline,
            colors.dialog_check_box_mark,
        ))
        .child(label)
}

/// Returns what closing the window of the dialog does: Cancel (GITBRANCH-040, GITBRANCH-050).
fn give_up(service: WeakEntity<GitService>) -> DialogGiveUp {
    Rc::new(move |app| run(&service, CANCEL_BRANCH_DIALOG, &CommandArguments::default(), app))
}

/// Runs `command` for the dialog of `service`, as a button of the dialog does, with `arguments`.
fn run(service: &WeakEntity<GitService>, command: CommandId, arguments: &CommandArguments, app: &mut App) {
    if service.upgrade().is_none() {
        return;
    }
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "branch dialog command");
}
