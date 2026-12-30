//! The [`FloatingDocumentWindow`] type: a document in a window of its own (DOCWELL-068).

use gpui::{
    App, AppContext as _, AsyncApp, Bounds, Context, Entity, InteractiveElement as _, IntoElement, MouseButton, NavigationDirection, ParentElement as _,
    Pixels, Render, SharedString, Styled as _, Subscription, TitlebarOptions, Window, WindowBounds, WindowKind, WindowOptions, div, px, size,
};
use rustide_commands::{CommandArguments, CommandId};

use crate::{
    ActiveTheme, CLOSE_DOCUMENT, CommandDispatcher, DocumentEntry, DocumentWell, ModalDialog, Monitor, MonitorId, NAVIGATE_BACKWARD, NAVIGATE_FORWARD,
    SettingsRegistry, SolutionService, WindowActivation,
    document_group_view::DocumentGroupView,
    document_well_settings::FLOATING_DOCUMENTS_STAY_ON_TOP,
    floating_document::{DocumentArea, FloatingDocumentId, FloatingDocumentPlace},
    focus_holder::FocusHolder,
    key_bindings::run_shortcut,
    modal_dialog::modal_blocker,
    program_window_options,
    quiet_moment::QuietMoment,
    to_color,
    window_placing::{Placing, own_place, to_bounds, to_place},
};

/// The content of the window of a floating document: a row of tabs with its tab, and the document, as in the document well. The desktop draws the title bar, as
/// that of the main window. Where the window ends up is kept with the document.
#[derive(Debug)]
pub(crate) struct FloatingDocumentWindow {
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The open solution, whose name is in the title.
    solution: Entity<SolutionService>,
    /// The document that is in this window, by the number of the window.
    id: FloatingDocumentId,
    /// The row of tabs and the document.
    view: Entity<DocumentGroupView>,
    /// What held the focus of this window last.
    focus_holder: FocusHolder,
    /// The title that the desktop has.
    title: SharedString,
    /// Where the window was when its place was last taken note of, or when it opened; `None` while Rustide itself moves it.
    last_bounds: Option<Bounds<Pixels>>,
    /// The monitor that the window is on. It is looked up only when that changes, not at every step of a move.
    monitor: Option<MonitorId>,
    /// Whether the user has moved or resized the window, so that its place is that of the document.
    is_moved: bool,
    /// The subscriptions that keep the window up to date.
    _subscriptions: Vec<Subscription>,
}

impl FloatingDocumentWindow {
    /// Creates the content of the window `id`. The document has the focus when it is the active one, or once the window comes to the front.
    pub(crate) fn new(
        documents: Entity<DocumentWell>,
        solution: Entity<SolutionService>,
        id: FloatingDocumentId,
        window: &mut Window,
        context: &mut Context<'_, Self>,
    ) -> Self {
        let area = DocumentArea::Floating(id);
        let view = context.new(|view_context| DocumentGroupView::new(documents.clone(), area, window, view_context));
        let subscriptions = vec![
            context.observe_in(&documents, window, |this, _, window, context| this.show_title(window, context)),
            context.observe_in(&solution, window, |this, _, window, context| this.show_title(window, context)),
            context.observe_window_activation(window, |this, window, context| {
                if window.is_window_active() && window.focused(context).is_none() {
                    this.focus_document(window, context);
                }
            }),
            context.on_focus_lost(window, |this, window, context| {
                if this.focus_holder.is_gone(window, context) {
                    // The window is being drawn now, and a focus that moves meanwhile is not drawn until something else is.
                    context.defer_in(window, |document_window, drawn_window, window_context| document_window.focus_document(drawn_window, window_context));
                }
            }),
            context.observe_window_bounds(window, Self::bounds_changed),
            context.observe_window_display(window, |this, window, context| {
                this.monitor = Monitor::id_of(window, context);
                if this.is_moved {
                    this.record(window, context);
                }
            }),
        ];
        WindowActivation::report(window, context);
        close_with_document(&documents, id, window, context);
        let mut shown = Self {
            documents,
            solution,
            id,
            view,
            focus_holder: FocusHolder::default(),
            title: SharedString::default(),
            last_bounds: Some(window.bounds()),
            monitor: Monitor::id_of(window, context),
            is_moved: false,
            _subscriptions: subscriptions,
        };
        shown.show_title(window, context);
        if is_active(&shown.documents, id, context) {
            shown.focus_document(window, context);
        }
        shown
    }

    /// Gives the focus of this window to its document.
    fn focus_document(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        if let Some(entry) = self.documents.read(context).shown_in(DocumentArea::Floating(self.id)) {
            let handle = entry.focus_handle().clone();
            window.focus(&handle, context);
        }
    }

    /// Gives the desktop the title, when it is another one than before.
    fn show_title(&mut self, window: &mut Window, app: &App) {
        let Some(title) = floating_title(&self.documents, &self.solution, self.id, app) else { return };
        if self.title != title {
            window.set_window_title(&title);
            self.title = title;
        }
    }

    /// Takes note that Rustide itself moves the window, which is no change of the document's place (DOCK-051).
    pub(crate) fn placed(&mut self, step: Placing, window: &Window, _context: &mut Context<'_, Self>) {
        self.last_bounds = match step {
            Placing::Begins => None,
            Placing::Ended => Some(window.bounds()),
        };
    }

    /// Keeps where the user has moved or resized the window. The desktop has already done it, so this is no command: that would open the window a second time.
    fn bounds_changed(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(bounds) = own_place(window).filter(|bounds| self.last_bounds.is_some_and(|last| last != *bounds)) else { return };
        self.last_bounds = Some(bounds);
        self.is_moved = true;
        self.record(window, context);
    }

    /// Keeps where the window is now with the document.
    fn record(&self, window: &Window, context: &mut Context<'_, Self>) {
        let Some(bounds) = own_place(window) else { return };
        let place = FloatingDocumentPlace { bounds: to_place(bounds), monitor: self.monitor.clone() };
        self.documents.update(context, |documents, well_context| documents.floating_moved(self.id, place, well_context));
    }
}

impl Render for FloatingDocumentWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.focus_holder.record(window, context);
        let theme = ActiveTheme::of(context);
        div()
            .id("floating-document-window")
            .on_action(run_shortcut)
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), |_, _, app| run_command(NAVIGATE_BACKWARD, app))
            .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), |_, _, app| run_command(NAVIGATE_FORWARD, app))
            .size_full()
            .p(px(theme.metrics.frame_margin.get()))
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .bg(to_color(theme.colors.frame_background))
            .text_color(to_color(theme.colors.text_secondary))
            .child(QuietMoment::press_watch())
            .child(self.view.clone())
            .children(modal_blocker(window, context))
    }
}

/// Runs `command`, as a button of the mouse does.
fn run_command(command: CommandId, app: &mut App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default(), app);
    tracing::debug!(%command, ?outcome, "run by the mouse in the window of a document");
}

/// Returns the document that floats in the window or the panel `id`.
pub(crate) fn floating_entry<'app>(documents: &Entity<DocumentWell>, id: FloatingDocumentId, app: &'app App) -> Option<&'app DocumentEntry> {
    documents.read(app).shown_in(DocumentArea::Floating(id))
}

/// Returns whether the document in the window or the panel `id` is the active one.
pub(crate) fn is_active(documents: &Entity<DocumentWell>, id: FloatingDocumentId, app: &App) -> bool {
    let active = documents.read(app).active().map(DocumentEntry::path);
    active.is_some() && floating_entry(documents, id, app).map(DocumentEntry::path) == active
}

/// Returns the title of the window or the panel `id`: the name of the solution, if one is open, and that of the document.
pub(crate) fn floating_title(documents: &Entity<DocumentWell>, solution: &Entity<SolutionService>, id: FloatingDocumentId, app: &App) -> Option<SharedString> {
    let name = floating_entry(documents, id, app)?.drawn_title(app);
    let session = solution.read(app).session();
    Some(session.map_or_else(|| name.clone(), |open| format!("{} - {name}", open.solution().name()).into()))
}

/// Closes the document in the window or the panel `id` as the close button of its tab does, which asks about unsaved changes (DOCWELL-073).
pub(crate) fn close_floating(documents: &Entity<DocumentWell>, id: FloatingDocumentId, app: &mut App) {
    let Some(path) = floating_entry(documents, id, app).map(|entry| entry.path().to_string_lossy().into_owned()) else { return };
    let outcome = CommandDispatcher::run(CLOSE_DOCUMENT, &CommandArguments::default().with("path", path), app);
    tracing::debug!(?outcome, "the window of a document was closed");
}

/// Makes the way to close `window`, which has the document `id`, close the document. The window itself stays until the document is gone, which the user can
/// still prevent, and while another window waits for an answer nothing closes (DOCWELL-073).
fn close_with_document(documents: &Entity<DocumentWell>, id: FloatingDocumentId, window: &Window, app: &App) {
    let documents = documents.clone();
    window.on_window_should_close(app, move |closed_window, close_app| {
        if !ModalDialog::blocks(closed_window, close_app) {
            // A task, so that the window is not removed while the request of the desktop is handled.
            let closed_documents = documents.clone();
            close_app.spawn(async move |later_app: &mut AsyncApp| later_app.update(|task_app| close_floating(&closed_documents, id, task_app))).detach();
        }
        false
    });
}

/// Returns how to open the window of a document at `place`, on the monitor of `monitors` that this is on, with the title bar of the desktop as the main window
/// has it, and with the keys when `is_in_front`. It lies above the main window only when the setting says so (DOCWELL-075).
pub(crate) fn document_window_options(place: &FloatingDocumentPlace, is_in_front: bool, monitors: &[Monitor], app: &App) -> WindowOptions {
    let metrics = ActiveTheme::of(app).metrics;
    let mut options = program_window_options(app);
    options.window_bounds = Some(WindowBounds::Windowed(to_bounds(place.bounds)));
    options.titlebar = Some(TitlebarOptions::default());
    options.focus = is_in_front;
    options.kind = if SettingsRegistry::get(app, &FLOATING_DOCUMENTS_STAY_ON_TOP) { WindowKind::Floating } else { WindowKind::Normal };
    options.window_min_size = Some(size(px(metrics.floating_panel_smallest_width.get()), px(metrics.slid_out_smallest_size.get())));
    options.display_id = Monitor::at(place.bounds, place.monitor.as_ref(), monitors).map(|monitor| monitor.display);
    options
}
