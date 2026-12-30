//! The [`CommitDetailsPane`] type: the right part of the details of a commit, in the Git Repository window and in a tab (GITHISTORY-050, GITHISTORY-051).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, Entity, EventEmitter, FontWeight, Image, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Point, Render, ScrollHandle, Stateful, StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, canvas,
    div, px,
};
use rustide_commands::{CommandArguments, CommandId, MenuItem};
use rustide_platform::is_same_path;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, ListScrollBar, SettingsRegistry, TextField, TextFieldEvent, ToolbarButtonBounds, dialog_text_field_style, icon, to_color,
    to_pixels,
};

use crate::{
    CommitPerson, DOWNLOAD_AUTHOR_IMAGES, GitService, HistoryCommit,
    author_pictures::AuthorPictureCommit,
    changes_model::{shown_in_lines, shown_on_one_line},
    commit_details_files::CommitDetailsFiles,
    history_commands::{
        AMEND_COMMIT_MESSAGE, CANCEL_EDIT_COMMIT_MESSAGE, EDIT_COMMIT_MESSAGE, RESET_BRANCH, REVERT_COMMIT, details_changes_menu, details_more_menu,
        reset_submenu,
    },
    history_questions::is_commit_id_or_prefix,
    history_window::{render_person_line, run_command_later},
};

/// The label of the Reset link (GITHISTORY-050).
const RESET_LINK_LABEL: &str = "Reset ▾";

/// What is said when something would change another repository than the one that the commit belongs to (GITBASE-104).
pub(crate) const OTHER_REPOSITORY_SHOWN: &str =
    "Nothing was done, because the active tab shows this commit of another repository than the one that is open now. Open that repository first.";

/// The right part of the details of a commit: what the commit is, what can be done with it, and the files that it changes. The Git Repository window and the
/// tab with the details of a commit each have one, and open its menus.
pub(crate) struct CommitDetailsPane {
    /// The Git feature.
    service: WeakEntity<GitService>,
    /// The commit with the top folder of the repository that it belongs to, whichever one is shown later, unless no details are shown.
    shown: Option<(HistoryCommit, PathBuf)>,
    /// The files that the commit changes.
    files: Entity<CommitDetailsFiles>,
    /// What the repository said of the commit when it was shown last.
    known: KnownOfCommit,
    /// The box in which the message is edited, while it is (GITHISTORY-051).
    editing: Option<MessageBox>,
    /// The text of the message that is or was edited.
    edited_message: String,
    /// The scroll position of the message.
    message_scroll: ScrollHandle,
    /// The scroll bar of the message.
    message_scroll_bar: ListScrollBar,
    /// Follow the files, the repository and the settings.
    _subscriptions: [Subscription; 3],
}

/// What changes of a commit while its repository goes on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct KnownOfCommit {
    /// Whether it is the newest commit of the current branch, whose message can be edited.
    is_newest: bool,
    /// The tags that point at it.
    tags: Vec<String>,
}

/// The box in which a message is edited.
struct MessageBox {
    /// The box.
    field: Entity<TextField>,
    /// Follows what is typed.
    _typing: Subscription,
}

/// The menus that the buttons of the right part open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommitDetailsMenu {
    /// That of the "Reset" link.
    Reset,
    /// That of the "..." button beside it.
    More,
    /// That of the "..." button of the Changes section.
    Changes,
}

/// Asks whoever shows the right part to open a menu at a place of the window.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CommitDetailsMenuRequested(pub(crate) CommitDetailsMenu, pub(crate) Point<Pixels>);

impl CommitDetailsPane {
    /// Creates it without a commit, over `files`.
    pub(crate) fn new(service: &Entity<GitService>, files: Entity<CommitDetailsFiles>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = [
            context.observe(&files, |_, _, files_context| files_context.notify()),
            context.observe(service, |this, _, service_context| this.follow_service(service_context)),
            context.observe_global::<SettingsRegistry>(|this, settings_context| {
                this.request_pictures(settings_context);
                settings_context.notify();
            }),
        ];
        Self {
            service: service.downgrade(),
            shown: None,
            files,
            known: KnownOfCommit::default(),
            editing: None,
            edited_message: String::new(),
            message_scroll: ScrollHandle::new(),
            message_scroll_bar: ListScrollBar::default(),
            _subscriptions: subscriptions,
        }
    }

    /// Returns the commit whose details are shown.
    pub(crate) fn commit(&self) -> Option<&HistoryCommit> {
        self.shown.as_ref().map(|(commit, _)| commit)
    }

    /// Returns the top folder of the repository of the commit.
    pub(crate) fn top_folder(&self) -> Option<&Path> {
        self.shown.as_ref().map(|(_, top_folder)| top_folder.as_path())
    }

    /// Returns whether `text` is the id of the commit or its first digits, also when it goes on as a revision that begins there.
    pub(crate) fn names_commit(&self, text: &str) -> bool {
        let id = text.split(['~', '^', '@', ':']).next().unwrap_or_default();
        self.commit().is_some_and(|commit| is_commit_id_or_prefix(&commit.id, id))
    }

    /// Shows `commit` of the repository at `top_folder`. When it is another one than before, its message is no longer edited.
    pub(crate) fn show(&mut self, commit: HistoryCommit, top_folder: PathBuf, context: &mut Context<'_, Self>) {
        let is_same = self.shown.as_ref().is_some_and(|(before, folder)| before.id == commit.id && is_same_path(folder, &top_folder));
        self.shown = Some((commit, top_folder));
        if !is_same {
            self.editing = None;
            self.message_scroll.set_offset(gpui::point(px(0.0), px(0.0)));
        }
        self.known = self.known_now(context).unwrap_or_default();
        self.request_pictures(context);
        context.notify();
    }

    /// Shows no commit any more.
    pub(crate) fn clear(&mut self, context: &mut Context<'_, Self>) {
        self.shown = None;
        self.editing = None;
        context.notify();
    }

    /// Starts editing the message of the commit, which has to be the newest one of the repository that is shown (GITHISTORY-051).
    ///
    /// # Errors
    ///
    /// Returns why the message cannot be edited.
    pub(crate) fn edit_message(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.is_repository_shown(context) {
            return Err(OTHER_REPOSITORY_SHOWN.to_owned());
        }
        let commit = self.commit().filter(|_| self.can_amend(context));
        let message = commit.map(|commit| commit.message.clone()).ok_or("Only the message of the newest commit of the branch can be edited here.")?;
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| TextField::with_several_lines(&message, style, field_context));
        let typing = context.subscribe(&field, |this, typed, event: &TextFieldEvent, update_context| {
            if matches!(event, TextFieldEvent::Changed) {
                typed.read(update_context).text().clone_into(&mut this.edited_message);
                update_context.notify();
            }
        });
        self.edited_message = message;
        self.editing = Some(MessageBox { field, _typing: typing });
        context.notify();
        Ok(())
    }

    /// Leaves the editing of the message without amending it (GITHISTORY-051).
    pub(crate) fn cancel_edit(&mut self, context: &mut Context<'_, Self>) {
        self.editing = None;
        context.notify();
    }

    /// Returns the rows of `menu` for the commit (GITHISTORY-050).
    pub(crate) fn menu_rows(&self, menu: CommitDetailsMenu, app: &App) -> Vec<MenuItem> {
        let Some(commit) = self.commit() else { return Vec::new() };
        match menu {
            CommitDetailsMenu::Reset => match reset_submenu(&commit.id, self.can_reset(app)) {
                MenuItem::Submenu { items, .. } => items,
                MenuItem::Command(_) | MenuItem::CommandRow(_) | MenuItem::DisabledCommand(_) | MenuItem::EmptySubmenu { .. } | MenuItem::Separator => {
                    Vec::new()
                }
            },
            CommitDetailsMenu::More => details_more_menu(&commit.id, self.known.is_newest, self.is_repository_shown(app)),
            CommitDetailsMenu::Changes => details_changes_menu(),
        }
    }

    /// Returns `state`, an object that tells the details, with what the right part shows and what can be done in it (GITHISTORY-050).
    pub(crate) fn with_state(&self, mut state: serde_json::Value, app: &App) -> serde_json::Value {
        let told = [
            ("tags", serde_json::json!(self.known.tags)),
            ("canRevert", serde_json::json!(self.can_revert(app))),
            ("canReset", serde_json::json!(self.can_reset(app))),
            ("canAmend", serde_json::json!(self.can_amend(app))),
            ("isEditingMessage", serde_json::json!(self.editing.is_some())),
            ("editedMessage", serde_json::json!(self.edited_message)),
        ];
        if let Some(object) = state.as_object_mut() {
            object.extend(told.map(|(name, value)| (name.to_owned(), value)));
        }
        state
    }

    /// Returns whether the repository of the commit is the one that is shown, which is the only one that commands change (GITBASE-104).
    fn is_repository_shown(&self, app: &App) -> bool {
        self.service.upgrade().zip(self.top_folder()).is_some_and(|(service, top_folder)| service.read(app).shows_repository(top_folder))
    }

    /// Returns whether the commit can be reverted now.
    fn can_revert(&self, app: &App) -> bool {
        self.commit().is_some_and(|commit| !commit.is_merge()) && self.is_repository_shown(app) && CommandDispatcher::is_implemented(app, REVERT_COMMIT)
    }

    /// Returns whether the branch can be reset to the commit now.
    fn can_reset(&self, app: &App) -> bool {
        self.is_repository_shown(app) && CommandDispatcher::is_implemented(app, RESET_BRANCH)
    }

    /// Returns whether the message of the commit can be amended now (GITHISTORY-051).
    fn can_amend(&self, app: &App) -> bool {
        self.known_now(app).is_some_and(|known| known.is_newest)
    }

    /// Returns what the repository of the commit says of it, while it is shown.
    fn known_now(&self, app: &App) -> Option<KnownOfCommit> {
        let (commit, _) = self.shown.as_ref().filter(|_| self.is_repository_shown(app))?;
        let service = self.service.upgrade()?;
        let snapshot = service.read(app).state().snapshot()?;
        let tags = snapshot.tags.iter().filter(|tag| tag.commit == commit.id).map(|tag| tag.name.clone()).collect();
        Some(KnownOfCommit { is_newest: snapshot.commit.as_deref() == Some(commit.id.as_str()), tags })
    }

    /// Follows the repository. A message that can no longer be amended, because there is a newer commit, is no longer edited.
    fn follow_service(&mut self, context: &mut Context<'_, Self>) {
        if self.shown.is_none() {
            return;
        }
        if let Some(known) = self.known_now(context) {
            if !known.is_newest {
                self.editing = None;
            }
            self.known = known;
        }
        context.notify();
    }

    /// Asks for the pictures of the author and the committer (GITHISTORY-035).
    fn request_pictures(&self, context: &mut Context<'_, Self>) {
        let Some(commit) = self.commit().filter(|_| self.is_repository_shown(context)) else { return };
        let wanted = AuthorPictureCommit { id: commit.id.clone(), author_email: commit.author.email.clone(), committer_email: commit.committer.email.clone() };
        let asked = self.service.update(context, |git, git_context| git.request_author_pictures(&[wanted], git_context));
        tracing::trace!(is_there = asked.is_ok(), "the pictures of a commit's people were asked for");
    }

    /// Returns the picture of `person`, when downloading them is on and it has arrived (GITHISTORY-035).
    fn picture(&self, person: &CommitPerson, app: &App) -> Option<Arc<Image>> {
        let service = self.service.upgrade().filter(|_| SettingsRegistry::get(app, &DOWNLOAD_AUTHOR_IMAGES))?;
        service.read(app).author_picture(&person.email)
    }

    /// Runs `command`, which changes the repository of the commit, once the event at hand is over, unless another one is shown by then (GITBASE-104).
    fn change_later(command: CommandId, arguments: CommandArguments, context: &mut Context<'_, Self>) {
        let pane = context.weak_entity();
        context.defer(move |app| {
            if pane.upgrade().is_some_and(|shown| shown.read(app).is_repository_shown(app)) {
                let outcome = CommandDispatcher::run(command, &arguments, app);
                tracing::debug!(%command, ?outcome, "a command of the details of a commit");
            }
        });
    }

    /// Lets `button` open `menu` below itself.
    fn opening(button: Stateful<Div>, menu: CommitDetailsMenu, context: &Context<'_, Self>) -> Stateful<Div> {
        let bounds = ToolbarButtonBounds::default();
        let drawn_bounds = Rc::clone(&bounds);
        let measure = canvas(move |drawn, _, _| drawn_bounds.set(Some(drawn)), |_, (), _, _| {});
        button.relative().child(measure.absolute().top_0().left_0().size_full()).on_click(context.listener(move |_, _: &ClickEvent, _, click_context| {
            let origin = bounds.get().map_or_else(|| gpui::point(px(0.0), px(0.0)), |drawn| gpui::point(drawn.left(), drawn.bottom()));
            click_context.emit(CommitDetailsMenuRequested(menu, origin));
        }))
    }

    /// Draws the line with the id, the links and the "..." button.
    fn render_id_line(&self, commit: &HistoryCommit, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> AnyElement {
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let is_usable = !commit.is_merge() && self.is_repository_shown(context);
        let mut revert = render_link("git-details-revert", "Revert", LinkUse::of(REVERT_COMMIT, is_usable, context), theme);
        if self.can_revert(context) {
            let arguments = CommandArguments::default().with("commit", commit.id.clone());
            revert = revert.on_click(context.listener(move |_, _: &ClickEvent, _, click_context| {
                Self::change_later(REVERT_COMMIT, arguments.clone(), click_context);
            }));
        }
        let reset_use = LinkUse::of(RESET_BRANCH, self.is_repository_shown(context), context);
        let mut reset = render_link("git-details-reset", RESET_LINK_LABEL, reset_use, theme);
        if self.can_reset(context) {
            reset = Self::opening(reset, CommitDetailsMenu::Reset, context);
        }
        let more = div().id("git-details-more").debug_selector(|| "git-details-more".to_owned()).flex_none().child(icon("additional-operations", window));
        let id = div().debug_selector(|| "git-details-id".to_owned()).text_color(to_color(colors.git_history_message_text)).child(commit.short_id());
        let line = div().flex().flex_row().items_center().gap(to_pixels(metrics.git_history_gap_large));
        let line = line.child(render_label("ID:", theme)).child(id).child(div().ml_auto().child(revert)).child(reset);
        line.child(Self::opening(more, CommitDetailsMenu::More, context)).into_any_element()
    }

    /// Draws the line with the tags, when the commit has some.
    fn render_tags(&self, theme: &Theme) -> Option<AnyElement> {
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        if self.known.tags.is_empty() {
            return None;
        }
        let line = div().flex().flex_row().items_center().gap(to_pixels(metrics.git_history_gap_small)).child(render_label("Tag:", theme));
        let labels = self.known.tags.iter().map(|tag| {
            let selector = format!("git-details-tag-{tag}");
            let label = div().debug_selector(move || selector).px(to_pixels(metrics.git_history_gap_small));
            let label = label.rounded(px(metrics.git_history_label_radius.get())).bg(to_color(colors.git_label_muted_fill));
            label.text_color(to_color(colors.git_label_text)).child(shown_on_one_line(tag))
        });
        Some(line.children(labels).into_any_element())
    }

    /// Draws the line above the message, with the link that edits it when the commit is the newest one (GITHISTORY-051).
    fn render_message_heading(&self, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let line = div().flex().flex_row().items_center().gap(to_pixels(theme.metrics.git_history_gap_small)).child(render_label("Message:", theme));
        if !self.known.is_newest {
            return line.into_any_element();
        }
        let can_amend = self.can_amend(context);
        let mut edit = render_link("git-details-edit-message", "Edit", LinkUse::of(EDIT_COMMIT_MESSAGE, can_amend, context), theme).ml_auto();
        if can_amend {
            edit = edit.on_click(context.listener(|_, _: &ClickEvent, _, click_context| {
                Self::change_later(EDIT_COMMIT_MESSAGE, CommandArguments::default(), click_context);
            }));
        }
        line.child(edit).into_any_element()
    }

    /// Draws the box with the message, which scrolls when it is taller than the box, or the one that edits it.
    fn render_message(&self, commit: &HistoryCommit, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let message_box = div().debug_selector(|| "git-details-message".to_owned()).w_full().border_1().border_color(to_color(colors.git_box_border));
        let message_box = message_box.bg(to_color(colors.git_box_fill)).text_color(to_color(colors.git_box_text));
        if let Some(editing) = &self.editing {
            let message_box = message_box.min_h(to_pixels(metrics.git_history_message_edit_min_height)).p(to_pixels(metrics.git_history_gap_small));
            return message_box.child(editing.field.clone()).into_any_element();
        }
        let is_scrolling = self.message_scroll_bar.is_needed(&self.message_scroll);
        let scroll_bar = is_scrolling.then(|| {
            let selector = "git-details-message-scroll-bar";
            self.message_scroll_bar.render(&self.message_scroll, selector, |view: &mut Self| &mut view.message_scroll_bar, theme, context)
        });
        let bar_width = if is_scrolling { ListScrollBar::WIDTH } else { 0.0 };
        let text = div()
            .id("git-details-message-text")
            .debug_selector(|| "git-details-message-text".to_owned())
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.message_scroll)
            .whitespace_normal()
            .p(to_pixels(metrics.git_history_gap_small))
            .pr(to_pixels(metrics.git_history_gap_small) + px(bar_width))
            .child(shown_in_lines(&commit.message));
        message_box
            .relative()
            .min_h(to_pixels(metrics.git_history_message_min_height))
            .max_h(to_pixels(metrics.git_history_message_max_height))
            .flex()
            .flex_col()
            .child(text)
            .child(self.message_scroll_bar.keep_in_step(&self.message_scroll, is_scrolling, context))
            .children(scroll_bar)
            .into_any_element()
    }

    /// Draws the buttons below the message while it is edited (GITHISTORY-051).
    fn render_edit_buttons(&self, commit: &HistoryCommit, theme: &Theme, context: &Context<'_, Self>) -> Option<AnyElement> {
        self.editing.as_ref()?;
        let can_amend = self.can_amend(context);
        let mut amend = render_button("git-details-amend", "Amend", can_amend, theme);
        if can_amend {
            let arguments = CommandArguments::default().with("commit", commit.id.clone()).with("message", self.edited_message.clone());
            amend = amend.on_click(context.listener(move |_, _: &ClickEvent, _, click_context| {
                Self::change_later(AMEND_COMMIT_MESSAGE, arguments.clone(), click_context);
            }));
        }
        let cancel = render_button("git-details-cancel-edit", "Cancel", true, theme).on_click(context.listener(|_, _: &ClickEvent, _, click_context| {
            run_command_later(click_context, CANCEL_EDIT_COMMIT_MESSAGE, CommandArguments::default());
        }));
        let row = div().flex().flex_row().justify_end().gap(to_pixels(theme.metrics.git_history_gap_medium));
        Some(row.child(amend).child(cancel).into_any_element())
    }

    /// Draws the line of the author, and that of the committer when it is another person or date.
    fn render_people(&self, commit: &HistoryCommit, theme: &Theme, app: &App) -> Vec<AnyElement> {
        let author = render_person_line(&commit.author, "Author", &commit.author_date, self.picture(&commit.author, app).as_ref(), theme);
        let author = div().debug_selector(|| "git-details-author".to_owned()).child(author).into_any_element();
        let committer = commit.has_other_committer().then(|| {
            let picture = self.picture(&commit.committer, app);
            render_person_line(&commit.committer, "Committer", &commit.committer_date, picture.as_ref(), theme)
        });
        [Some(author), committer].into_iter().flatten().collect()
    }

    /// Draws the heading of the changed files with its "..." button, and their tree, or what is to be said in its place.
    fn render_changes(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> [AnyElement; 2] {
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let files = self.files.read(context);
        let title = div().id("git-details-changes-title").debug_selector(|| "git-details-changes-title".to_owned()).flex_1();
        let title = title.child(files.heading()).font_weight(FontWeight::BOLD);
        let more = div().id("git-details-changes-more").debug_selector(|| "git-details-changes-more".to_owned()).flex_none();
        let more = Self::opening(more.child(icon("additional-operations", window)), CommitDetailsMenu::Changes, context);
        let sentence = if files.is_reading() {
            Some("Reading the files of the commit...")
        } else if files.files().is_empty() {
            Some("This commit changes no files.")
        } else {
            None
        };
        let tree = div().debug_selector(|| "git-details-changes-tree".to_owned()).relative().flex_1();
        let tree = tree.min_h(to_pixels(metrics.git_history_message_edit_min_height)).border_1().border_color(to_color(colors.git_box_border));
        let tree = match (files.render_problem(theme), sentence) {
            (Some(problem), _) => tree.child(problem),
            (None, Some(told)) => tree.p(to_pixels(metrics.git_history_gap_medium)).text_color(to_color(colors.text_secondary)).child(told),
            (None, None) => tree.child(CommitDetailsFiles::render_tree(&self.files, context)),
        };
        [div().flex().flex_row().items_center().child(title).child(more).into_any_element(), tree.into_any_element()]
    }
}

impl EventEmitter<CommitDetailsMenuRequested> for CommitDetailsPane {}

impl Render for CommitDetailsPane {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let right = div()
            .debug_selector(|| "git-details-right".to_owned())
            .flex_none()
            .w(to_pixels(metrics.git_history_details_width))
            .h_full()
            .border_l_1()
            .border_color(to_color(colors.git_box_border))
            .p(to_pixels(metrics.git_history_details_inset))
            .flex()
            .flex_col()
            .gap(to_pixels(metrics.git_history_gap_medium))
            .text_color(to_color(colors.text_primary));
        let Some(commit) = self.commit() else { return right };
        right
            .child(self.render_id_line(commit, &theme, window, context))
            .children(self.render_tags(&theme))
            .child(self.render_message_heading(&theme, context))
            .child(self.render_message(commit, &theme, context))
            .children(self.render_edit_buttons(commit, &theme, context))
            .children(self.render_people(commit, &theme, context))
            .children(self.render_changes(&theme, window, context))
    }
}

/// How a link can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinkUse {
    /// It does what it says.
    Enabled,
    /// It cannot be used now.
    Disabled,
    /// What it says is not there yet (NOTDONE-006).
    NotImplemented,
}

impl LinkUse {
    /// Returns how the link that runs `command` can be used, when the state of the commit lets it be used or not.
    fn of(command: CommandId, is_usable: bool, app: &App) -> Self {
        match (is_usable, CommandDispatcher::is_implemented(app, command)) {
            (false, _) => Self::Disabled,
            (true, false) => Self::NotImplemented,
            (true, true) => Self::Enabled,
        }
    }
}

/// Draws the `text` before something.
fn render_label(text: &'static str, theme: &Theme) -> Div {
    div().flex_none().text_color(to_color(theme.colors.text_primary)).child(text)
}

/// Draws a link that says `label` and has `selector`. Only one that can be used shows the hand and the line under it (GITHISTORY-050).
fn render_link(selector: &'static str, label: &'static str, can_use: LinkUse, theme: &Theme) -> Stateful<Div> {
    let color = match can_use {
        LinkUse::Enabled => theme.colors.link_text,
        LinkUse::Disabled => theme.colors.link_disabled_text,
        LinkUse::NotImplemented => theme.colors.not_implemented_text,
    };
    let link = div().id(selector).debug_selector(move || selector.to_owned()).flex_none().text_color(to_color(color)).child(label);
    if can_use == LinkUse::Enabled { link.cursor_pointer().hover(gpui::Styled::underline) } else { link }
}

/// Draws a small text button of the details that says `label` and has `selector`.
pub(crate) fn render_button(selector: &'static str, label: &'static str, is_enabled: bool, theme: &Theme) -> Stateful<Div> {
    let (metrics, colors) = (&theme.metrics, &theme.colors);
    let (border, fill, text) = if is_enabled {
        (colors.git_button_border, colors.git_button_fill, colors.git_button_text)
    } else {
        (colors.git_button_disabled_border, colors.git_button_disabled_fill, colors.link_disabled_text)
    };
    let button = div().id(selector).debug_selector(move || selector.to_owned()).flex_none();
    let button = button.px(to_pixels(metrics.git_history_gap_medium)).py(to_pixels(metrics.git_history_gap_tight));
    button.border_1().border_color(to_color(border)).bg(to_color(fill)).text_color(to_color(text)).child(label)
}

#[cfg(test)]
#[path = "../tests/unit/commit_details_pane.rs"]
mod tests;
