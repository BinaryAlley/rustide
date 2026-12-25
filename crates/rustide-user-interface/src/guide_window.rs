//! The [`GuideWindow`] type.

use gpui::{
    AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds, Context, DisplayId, Entity, IntoElement, ParentElement as _, Pixels, Point, Render, Styled as _,
    Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div,
};
use rustide_platform::NativeWindow;

use crate::{
    ActiveTheme,
    dock_overlay::{ShownGuides, render_dock_overlay},
    program_window_options,
    screen_places::rectangle_on_screen,
};

/// The window of the dock guides while a floating window is dragged (DOCK-055). It lies over the panes of the main window and over the dragged window, which
/// would cover guides that the main window draws. Where it draws nothing, everything below shows through. It never gets the keys.
///
/// It has a copy of what it draws, so that the dock area belongs to the main window alone.
#[derive(Debug)]
pub(crate) struct GuideWindow {
    /// What is drawn, if anything.
    shown: Option<ShownGuides>,
    /// Whether the window is there.
    state: GuideWindowState,
}

/// Whether the window of the guides is there.
#[derive(Debug, Clone, Copy)]
enum GuideWindowState {
    /// It is being opened. Nothing is drawn, because it is not at its place yet.
    Opening,
    /// It is over the panes.
    Open {
        /// The window.
        window: AnyWindowHandle,
        /// The window as the system knows it, if it does.
        native: Option<NativeWindow>,
    },
    /// The drag is over.
    Closed,
}

/// Where the main window is.
#[derive(Debug, Clone, Copy)]
struct MainWindowPlace {
    /// Its top left corner on the desktop, as gpui counts.
    corner: Point<Pixels>,
    /// Its monitor.
    display: Option<DisplayId>,
    /// Its scale factor.
    scale_factor: f32,
    /// The window as the system knows it, if it does.
    native: Option<NativeWindow>,
}

impl GuideWindow {
    /// Opens the window over `area` of the window `main`. It is there a little later, and draws what [`Self::show`] was told last.
    pub(crate) fn open(area: Bounds<Pixels>, main: AnyWindowHandle, app: &mut App) -> Entity<Self> {
        let guides = app.new(|_| Self { shown: None, state: GuideWindowState::Opening });
        let opened = guides.clone();
        app.spawn(async move |task_app| opened_over(opened, area, main, task_app).await).detach();
        guides
    }

    /// Draws `shown`, or nothing.
    pub(crate) fn show(&mut self, shown: Option<ShownGuides>, context: &mut Context<'_, Self>) {
        if self.shown != shown {
            self.shown = shown;
            context.notify();
        }
    }

    /// Returns the window as the system knows it, once it is there.
    pub(crate) const fn native(&self) -> Option<NativeWindow> {
        match self.state {
            GuideWindowState::Open { native, .. } => native,
            GuideWindowState::Opening | GuideWindowState::Closed => None,
        }
    }

    /// Closes the window, also when it is still being opened.
    pub(crate) fn close(&mut self, context: &mut Context<'_, Self>) {
        self.shown = None;
        if let GuideWindowState::Open { window, .. } = self.state {
            remove(window, context);
        }
        self.state = GuideWindowState::Closed;
    }

    /// Takes note that `window` is there and at its place, and returns whether it is still needed.
    fn opened(&mut self, window: AnyWindowHandle, native: Option<NativeWindow>, context: &mut Context<'_, Self>) -> bool {
        if !matches!(self.state, GuideWindowState::Opening) {
            return false;
        }
        self.state = GuideWindowState::Open { window, native };
        context.notify();
        true
    }
}

/// Opens the window of `guides` over `area` of the window `main`, and closes it again when nobody needs it any more by then.
async fn opened_over(guides: Entity<GuideWindow>, area: Bounds<Pixels>, main: AnyWindowHandle, app: &mut AsyncApp) {
    let place = main.update(app, |_, window, main_app| MainWindowPlace {
        corner: window.bounds().origin,
        display: window.display(main_app).map(|display| display.id()),
        scale_factor: window.scale_factor(),
        native: NativeWindow::of(window),
    });
    let Ok(place) = place else { return };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(place.corner + area.origin, area.size))),
        titlebar: None,
        focus: false,
        // Shown by `show_over` at its place, where it can be.
        show: place.native.is_none(),
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: place.display,
        window_background: WindowBackgroundAppearance::Transparent,
        ..app.update(|options_app| program_window_options(options_app))
    };
    let content = guides.clone();
    let window: AnyWindowHandle = match app.update(|open_app| open_app.open_window(options, move |_, _| content)).await {
        Ok(window) => window.into(),
        Err(error) => {
            tracing::warn!(%error, "the window of the dock guides could not be opened");
            return;
        }
    };
    let native = window.update(app, |_, opened, _| NativeWindow::of(opened)).ok().flatten();
    if let Some(native) = native {
        // The window is told of each change at once, so nothing may be borrowed here.
        show_over(native, area, place);
    }
    let is_needed = app.update(|task| guides.update(task, |this, context| this.opened(window, native, context)));
    // No window outlives the main one (EXITING-002).
    if !is_needed || main.update(app, |_, _, _| ()).is_err() {
        app.update(|task| remove(window, task));
    }
}

/// Shows the window `guides` exactly over `area` of the main window at `place`. gpui has placed it already, but with a frame of the system around it, which
/// would be seen also when there are no guides.
fn show_over(guides: NativeWindow, area: Bounds<Pixels>, place: MainWindowPlace) {
    let Some(main) = place.native else { return };
    let shown = main.content_origin().and_then(|origin| {
        let on_screen = rectangle_on_screen(area, origin, place.scale_factor);
        guides.remove_frame()?;
        guides.place_content(on_screen.left().into(), on_screen.top().into(), on_screen.size.width.into(), on_screen.size.height.into())?;
        guides.show_inactive()
    });
    if let Err(error) = shown {
        tracing::debug!(%error, "the window of the dock guides could not be shown over the panes");
    }
}

/// Closes `window`, if it is still there.
fn remove(window: AnyWindowHandle, app: &mut App) {
    if window.update(app, |_, closing, _| closing.remove_window()).is_err() {
        tracing::debug!("the window of the dock guides was closed already");
    }
}

impl Render for GuideWindow {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let is_placed = matches!(self.state, GuideWindowState::Open { .. });
        let overlay = self.shown.as_ref().filter(|_| is_placed).map(|shown| render_dock_overlay(shown, &ActiveTheme::of(context)));
        div().relative().size_full().children(overlay)
    }
}
