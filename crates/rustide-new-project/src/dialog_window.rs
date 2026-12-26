//! The [`DialogWindow`] type.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, Styled as _,
    Subscription, Window, div, size,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, DialogButton, DialogButtonRole, DialogError, DialogGiveUp, DialogKey, ModalDialog, move_focus, to_color, to_pixels, wide_dialog_frame,
};

use crate::{
    dialog_commands::{BACK, CHOOSE_OPTIONS, CLOSE_DIALOG, CREATE, NEXT, run_later},
    dialog_form::DialogPage,
    kind_page_view::KindPageView,
    new_project_dialog::NewProjectDialog,
    option_page_view::OptionPageView,
    place_page_view::PlacePageView,
};

/// The window of the dialog for new projects: its frame, the page that is shown, and the buttons below it (NEWPROJ-003).
#[derive(Debug)]
pub(crate) struct DialogWindow {
    /// The dialog.
    dialog: Entity<NewProjectDialog>,
    /// The first page.
    kinds: Entity<KindPageView>,
    /// The second page.
    place: Entity<PlacePageView>,
    /// The third page.
    options: Entity<OptionPageView>,
    /// The page that was shown when the dialog was looked at last, to give the focus to another one once it is.
    page: DialogPage,
    /// The focus of the button that goes back.
    back_focus: FocusHandle,
    /// The focus of the button that goes on.
    next_focus: FocusHandle,
    /// The subscriptions to the dialog, the theme, Alt+S and the loss of the focus.
    _subscriptions: [Subscription; 4],
}

impl DialogWindow {
    /// Opens the window of `dialog`. Without a main window there is none, and the form is the whole dialog.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005).
    pub(crate) fn open(dialog: &Entity<NewProjectDialog>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let shown = dialog.clone();
        let metrics = &ActiveTheme::of(app).metrics;
        let smallest = size(to_pixels(metrics.project_dialog_minimum_width), to_pixels(metrics.project_dialog_minimum_height));
        ModalDialog::open_resizable(
            app,
            "New Project".into(),
            give_up(),
            smallest,
            |_, measuring_app| {
                let measured = &ActiveTheme::of(measuring_app).metrics;
                size(to_pixels(measured.project_dialog_width), to_pixels(measured.project_dialog_height))
            },
            move |window, context| Self::new(shown, window, context),
        )
    }

    /// Creates the content of the window.
    fn new(dialog: Entity<NewProjectDialog>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let kinds = context.new(|page_context| KindPageView::new(dialog.clone(), window, page_context));
        let place = context.new(|page_context| PlacePageView::new(dialog.clone(), page_context));
        let options = context.new(|page_context| OptionPageView::new(dialog.clone(), page_context));
        let asked = dialog.clone();
        let subscriptions = [
            context.observe_in(&dialog, window, |this, _, dialog_window, dialog_context| this.follow_page(dialog_window, dialog_context)),
            context.observe_global::<ActiveTheme>(|_, theme_context| theme_context.notify()),
            watch_search_key(kinds.clone(), move |app| asked.read(app).is_on(DialogPage::Kind), window, context),
            context.on_focus_lost(window, |this, lost_window, lost_context| this.focus_first(lost_window, lost_context)),
        ];
        let [back_focus, next_focus] = [(); 2].map(|()| context.focus_handle());
        Self { dialog, kinds, place, options, page: DialogPage::Kind, back_focus, next_focus, _subscriptions: subscriptions }
    }

    /// Gives the focus to the page that is shown when that is another one than before.
    fn follow_page(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        context.notify();
        let Some(page) = self.dialog.read(context).form().map(|form| form.page) else { return };
        if page == self.page {
            return;
        }
        self.page = page;
        match page {
            DialogPage::Kind => {
                let list_focus = self.kinds.read(context).list_focus(context);
                window.focus(&list_focus, context);
            }
            DialogPage::Place => self.place.update(context, |place, place_context| place.begin(window, place_context)),
            DialogPage::Options => self.options.update(context, |options, options_context| options.begin(window, options_context)),
        }
    }

    /// Gives the focus to the first control of the page, since the one that had it is not drawn any more (NEWPROJ-116).
    fn focus_first(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        if let Some(first) = self.controls(context).first() {
            window.focus(first, context);
            self.scroll_to_focus(window, context);
        }
    }

    /// Scrolls the page to the control that has the focus.
    fn scroll_to_focus(&self, window: &Window, app: &App) {
        match self.page {
            // Only its lists scroll.
            DialogPage::Kind => {}
            DialogPage::Place => self.place.read(app).scroll_to_focus(window, app),
            DialogPage::Options => self.options.read(app).scroll_to_focus(window),
        }
    }

    /// Does what the key of `event` says to the control of the shown page that has the focus, and returns whether it says something to it.
    fn press_page_key(&self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) -> bool {
        match self.page {
            DialogPage::Kind => self.kinds.update(context, |page, page_context| page.press_key(event, window, page_context)),
            DialogPage::Place => self.place.update(context, |page, page_context| page.press_key(event, window, page_context)),
            DialogPage::Options => self.options.update(context, |page, page_context| page.press_key(event, window, page_context)),
        }
    }

    /// Returns the focus of each control that can be used, in the order of Tab.
    fn controls(&self, app: &App) -> Vec<FocusHandle> {
        let (page, back) = match self.page {
            DialogPage::Kind => (self.kinds.read(app).controls(app), None),
            DialogPage::Place => (self.place.read(app).controls(app), Some(self.back_focus.clone())),
            DialogPage::Options => (self.options.read(app).controls(app), Some(self.back_focus.clone())),
        };
        let next = self.dialog.read(app).can_go_on().then(|| self.next_focus.clone());
        page.into_iter().chain(back).chain(next).collect()
    }

    /// Returns the label and the command of the button that goes on. A kind without any option has no third page (NEWPROJ-035).
    fn way_on(&self, app: &App) -> (&'static str, CommandId) {
        match self.page {
            DialogPage::Kind => ("Next", NEXT),
            DialogPage::Place if !self.dialog.read(app).is_on_last_page() => ("Next", CHOOSE_OPTIONS),
            DialogPage::Place | DialogPage::Options => ("Create", CREATE),
        }
    }

    /// Goes on when that is possible.
    fn go_on(&self, app: &mut App) {
        if self.dialog.read(app).can_go_on() {
            run_later(self.way_on(app).1, CommandArguments::default(), app);
        }
    }

    /// Does what the key of `event` says to the dialog. It sees the keys before the controls do, which keep all the others.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.kinds.read(context).has_open_list() || self.place.read(context).has_open_list() || self.options.read(context).has_open_list() {
            return;
        }
        if self.dialog.read(context).is_creating() {
            // Nothing else can be done meanwhile (NEWPROJ-111).
            if DialogKey::of(event) == Some(DialogKey::GiveUp) {
                run_later(CLOSE_DIALOG, CommandArguments::default(), context);
            }
            context.stop_propagation();
            return;
        }
        let (is_at_back, is_at_next) = (self.back_focus.is_focused(window), self.next_focus.is_focused(window));
        let is_page_key = !is_at_next && !is_at_back && self.press_page_key(event, window, context);
        if !is_page_key {
            match DialogKey::of(event) {
                Some(DialogKey::GiveUp) => run_later(CLOSE_DIALOG, CommandArguments::default(), context),
                Some(DialogKey::Confirm | DialogKey::Press) if is_at_back => run_later(BACK, CommandArguments::default(), context),
                Some(DialogKey::Confirm) => self.go_on(context),
                Some(DialogKey::Press) if is_at_next => self.go_on(context),
                Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)) => {
                    move_focus(&self.controls(context), direction == DialogKey::NextControl, window, context);
                    self.scroll_to_focus(window, context);
                }
                // The list is above the button (NEWPROJ-017).
                None if is_at_next && self.page == DialogPage::Kind && ["up", "down"].contains(&event.keystroke.key.as_str()) => {
                    let list_focus = self.kinds.read(context).list_focus(context);
                    window.focus(&list_focus, context);
                }
                Some(DialogKey::Press) | None => return,
            }
        }
        context.stop_propagation();
        context.notify();
    }

    /// Returns the line that says what goes on, if something does.
    fn render_progress(&self, theme: &Theme, context: &Context<'_, Self>) -> Option<Div> {
        let dialog = self.dialog.read(context);
        let form = dialog.form()?;
        // Without any kinds the page says so in the place of the list.
        let is_listing = self.page == DialogPage::Kind && form.kinds.is_listing() && !form.kinds.rows().has_none();
        let (name, text) = match (dialog.is_creating(), is_listing) {
            (true, _) => ("project-creating", format!("Creating {}...", form.place.name())),
            (false, true) => ("project-listing", "Asking the .NET SDK for its kinds of projects...".to_owned()),
            (false, false) => return None,
        };
        Some(div().debug_selector(move || name.to_owned()).min_w_0().truncate().text_color(to_color(theme.colors.text_dim)).child(text))
    }

    /// Returns the row below the page: what goes on at the left, and the buttons at the right.
    fn render_buttons(&self, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let button = |label: &'static str, command, role, focus: &FocusHandle| {
            DialogButton::new(label.into(), command, CommandArguments::default(), role, focus.clone())
                .with_size(metrics.project_dialog_button_width, metrics.project_dialog_button_height)
        };
        let back = (self.page != DialogPage::Kind).then(|| button("Back", BACK, DialogButtonRole::Plain, &self.back_focus));
        let (label, command) = self.way_on(context);
        let next = button(label, command, DialogButtonRole::Accent, &self.next_focus).enabled_when(self.dialog.read(context).can_go_on());
        div()
            .flex_none()
            .pt(to_pixels(metrics.project_dialog_margin))
            .flex()
            .items_center()
            .gap(to_pixels(metrics.project_dialog_button_gap))
            .child(div().flex_1().min_w_0().children(self.render_progress(theme, context)))
            .children(back)
            .child(next)
    }
}

impl Render for DialogWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let margin = to_pixels(theme.metrics.project_dialog_margin);
        let page = match self.page {
            DialogPage::Kind => self.kinds.clone().into_any_element(),
            DialogPage::Place => self.place.clone().into_any_element(),
            DialogPage::Options => self.options.clone().into_any_element(),
        };
        let body = div().flex().flex_col().px(margin).pb(margin).child(div().flex_1().min_h_0().child(page)).child(self.render_buttons(&theme, context));
        wide_dialog_frame(&give_up(), body, window, context).capture_key_down(context.listener(Self::press_key))
    }
}

/// Returns the heading `text` of a page.
pub(crate) fn dialog_heading(text: &'static str, theme: &Theme) -> Div {
    div()
        .debug_selector(|| "project-dialog-heading".to_owned())
        .text_size(to_pixels(theme.fonts.dialog_heading_size))
        .line_height(to_pixels(theme.metrics.project_dialog_heading_height))
        .truncate()
        .child(text)
}

/// Gives the search box of `kinds` the focus when Alt+S is pressed in `window` (NEWPROJ-014). Shortcuts of the main window can begin with
/// the same keys and would wait for the next one, which was meant for the box, so this comes before them.
fn watch_search_key(kinds: Entity<KindPageView>, is_first_page: impl Fn(&App) -> bool + 'static, window: &Window, app: &mut App) -> Subscription {
    let dialog = window.window_handle();
    app.intercept_keystrokes(move |event, key_window, key_app| {
        let modifiers = event.keystroke.modifiers;
        if key_window.window_handle() == dialog && is_first_page(key_app) && event.keystroke.key == "s" && modifiers.alt && modifiers.number_of_modifiers() == 1
        {
            kinds.update(key_app, |page, page_context| page.focus_search(key_window, page_context));
            key_app.stop_propagation();
        }
    })
}

/// Returns what closing the window does.
fn give_up() -> DialogGiveUp {
    Rc::new(|app| run_later(CLOSE_DIALOG, CommandArguments::default(), app))
}
