//! The [`ModalDialog`] type: the window of a dialog, which all other windows of Rustide wait for (QUESTION-027, QUESTION-032, QUESTION-035).

use std::{fmt, mem, rc::Rc};

use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Bounds, Context, DisplayId, Global, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Point, Render, SharedString, Size, Styled as _, Window, WindowBounds, WindowDecorations, WindowKind, WindowOptions, anchored, deferred, div, point, px,
    size,
};
use rustide_platform::{NarrowTopBorder, NativeWindow};

use crate::{
    CommandDispatcher, DialogError, DialogPlace, WindowActivation, floating_drag::narrowed_top_border, options_window::OptionsWindow, program_window_options,
};

/// Above everything that a window draws, its menus and lists included.
const BLOCKER_PRIORITY: usize = usize::MAX;

/// What a dialog does when the user gives up, with Esc or its close button.
pub type DialogGiveUp = Rc<dyn Fn(&mut App)>;

/// Opens the window of the dialog with this number over this window.
type DialogOpener = Box<dyn FnOnce(u64, AnyWindowHandle, &mut App)>;

/// An open dialog, which every other window of Rustide waits for: they take no clicks and keys, while everything behind it goes on. This is the one way to open
/// a dialog; a question has its own on top of it, [`crate::QuestionService`], and needs nothing from here.
///
/// # What a feature gives
///
/// - The title, and what happens when the user gives up. That closes the dialog, by a command like every other change (AGENTS.md rule 22).
/// - The size, worked out in the window that the dialog opens over, so that texts can be measured. The user can change it when the dialog is opened with
///   [`ModalDialog::open_resizable`]. One that is opened with [`ModalDialog::open_beside_work`] can be anywhere, so that it opens where the user left it: the
///   view asks [`ModalDialog::place_of`] when its window was moved, and the feature keeps the answer.
/// - The view. Its [`Render`] returns [`crate::dialog_frame`] with the content inside. The buttons are [`crate::DialogButton`]s; a key listener on the frame
///   asks [`crate::DialogKey::of`] what a key means, and [`crate::move_focus`] goes around the controls.
///
/// # What a feature may rely on
///
/// - [`ModalDialog::open`] returns at once, before the window is there. The dialog can be closed from that moment on.
/// - The dialog opens centered over the dialog that is open already, or else over the window the user works in, and never larger than the screen. Dialogs can
///   open over dialogs; only the last one takes clicks and keys.
/// - A press on another window brings the dialog to the front. For a dialog opened with [`ModalDialog::open_beside_work`] it is giving up instead
///   (GOTOALL-017).
/// - The window closes only through [`ModalDialog::close`], or with all others when Rustide exits. Giving up only calls the feature's function, also when the
///   window could not be opened, or every window that it could open over has closed before.
/// - A key that is held down is none of the keys that close a dialog, so the key that opened it cannot close it (QUESTION-026). A control that is clicked has
///   no focus itself, but an element around it has, because gpui clicks the focused element when a key is released.
/// - While the options window is open, no command of an agent gets a dialog, since it would cover that window and take the keys that the user types
///   (OPTIONS-005). [`ModalDialog::open`] then returns [`DialogError::OptionsWindowOpen`] and has changed nothing. Whose command it is, is what
///   [`CommandDispatcher::origin`] says when the dialog is asked for.
///
/// # What a feature must do
///
/// - Keep what the dialog is about as state, since there is no dialog without a main window, and agents need the state too. Its view only draws that.
/// - Keep the returned value and close the dialog once the state says that it is over, the dialogs above it first.
/// - Let the command that asked for the dialog fail with the error, and keep no state of a dialog that was refused. A feature that sets this state before it
///   asks for the dialog, or asks for it later than the command runs, asks [`ModalDialog::check_can_open`] in the command, before it changes anything.
///
/// ```
/// use std::rc::Rc;
///
/// use gpui::{App, Context, IntoElement, ParentElement as _, Render, Window, div, px, size};
/// use rustide_user_interface::{DialogError, DialogGiveUp, ModalDialog, dialog_frame};
///
/// struct AboutDialog {
///     give_up: DialogGiveUp,
/// }
///
/// impl Render for AboutDialog {
///     fn render(
///         &mut self,
///         window: &mut Window,
///         context: &mut Context<'_, Self>,
///     ) -> impl IntoElement {
///         dialog_frame("About".into(), &self.give_up, div().child("Rustide"), window, context)
///     }
/// }
///
/// /// Opens the dialog. The caller keeps it, and closes it once its state says so; its command fails with the error.
/// fn open_about(give_up: DialogGiveUp, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
///     let shown = Rc::clone(&give_up);
///     ModalDialog::open(
///         app,
///         "About".into(),
///         give_up,
///         |_, _| size(px(336.0), px(120.0)),
///         move |_, _| AboutDialog { give_up: shown },
///     )
/// }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalDialog {
    /// Its number among the dialogs opened so far.
    number: u64,
}

impl ModalDialog {
    /// Checks that whoever runs the command that is running may open a dialog now (OPTIONS-005). [`ModalDialog::open`] checks this itself; a feature asks
    /// when it has to know before it asks for the dialog.
    ///
    /// # Errors
    ///
    /// Returns [`DialogError::OptionsWindowOpen`] when an agent runs the command while the options window is open.
    pub fn check_can_open(app: &App) -> Result<(), DialogError> {
        OptionsWindow::check_may_open_dialog(CommandDispatcher::origin(app), app).map_err(|_| DialogError::OptionsWindowOpen)
    }

    /// Opens a dialog titled `title` with the view that `build` creates, as large as `measure` says. `give_up` is called when the user closes the window, and
    /// when it cannot be opened. Returns `None`, and calls nothing, when there is no main window.
    ///
    /// # Errors
    ///
    /// Returns what [`ModalDialog::check_can_open`] returns. Nothing has changed then, and nothing is called.
    pub fn open<V: Render>(
        app: &mut App,
        title: SharedString,
        give_up: DialogGiveUp,
        measure: impl FnOnce(&Window, &App) -> Size<Pixels> + 'static,
        build: impl FnOnce(&mut Window, &mut Context<'_, V>) -> V + 'static,
    ) -> Result<Option<Self>, DialogError> {
        let place = move |window: &Window, over_app: &App| DialogPlace::in_middle(measure(window, over_app));
        Self::open_window(app, DialogWindow { title, give_up, smallest: None, closes_outside: false, place, build })
    }

    /// Opens a dialog like [`ModalDialog::open`], with edges and corners that the user can drag, down to the size `smallest` or that of a smaller screen.
    ///
    /// # Errors
    ///
    /// Returns what [`ModalDialog::check_can_open`] returns. Nothing has changed then, and nothing is called.
    pub fn open_resizable<V: Render>(
        app: &mut App,
        title: SharedString,
        give_up: DialogGiveUp,
        smallest: Size<Pixels>,
        measure: impl FnOnce(&Window, &App) -> Size<Pixels> + 'static,
        build: impl FnOnce(&mut Window, &mut Context<'_, V>) -> V + 'static,
    ) -> Result<Option<Self>, DialogError> {
        let place = move |window: &Window, over_app: &App| DialogPlace::in_middle(measure(window, over_app));
        Self::open_window(app, DialogWindow { title, give_up, smallest: Some(smallest), closes_outside: false, place, build })
    }

    /// Opens a dialog like [`ModalDialog::open_resizable`] for something that the user does in between: it opens at the `place` where they left it, and gives
    /// up at a press on another window (GOTOALL-002, GOTOALL-017). A place that is on no screen any more is moved onto one.
    ///
    /// # Errors
    ///
    /// Returns what [`ModalDialog::check_can_open`] returns. Nothing has changed then, and nothing is called.
    pub fn open_beside_work<V: Render>(
        app: &mut App,
        title: SharedString,
        give_up: DialogGiveUp,
        smallest: Size<Pixels>,
        place: DialogPlace,
        build: impl FnOnce(&mut Window, &mut Context<'_, V>) -> V + 'static,
    ) -> Result<Option<Self>, DialogError> {
        Self::open_window(app, DialogWindow { title, give_up, smallest: Some(smallest), closes_outside: true, place: move |_: &Window, _: &App| place, build })
    }

    /// Returns where the dialog in `window` is now, or `None` before it has settled there and when `window` is that of no dialog.
    pub fn place_of(window: &Window, app: &mut App) -> Option<DialogPlace> {
        let handle = window.window_handle();
        let over = app.try_global::<OpenDialogs>()?.stack.iter().find_map(|dialog| match dialog.stage {
            DialogStage::Open { window: opened, over, .. } if opened == handle => Some(over),
            DialogStage::Open { .. } | DialogStage::Waiting { .. } | DialogStage::Opening { .. } => None,
        })?;
        let middle = over.update(app, |_, over_window, _| over_window.bounds().center()).ok()?;
        Some(DialogPlace { size: window.viewport_size(), offset: window.bounds().center() - middle })
    }

    /// Brings the dialog to the front, once its window is open.
    pub fn bring_to_front(self, app: &mut App) {
        let dialogs = app.default_global::<OpenDialogs>();
        let window = dialogs.stack.iter().find(|dialog| dialog.number == self.number).and_then(OpenDialog::window);
        activate(window, app);
    }

    /// Brings the dialog to the front that everything else waits for, if there is one.
    pub(crate) fn bring_last_to_front(app: &mut App) {
        let window = app.default_global::<OpenDialogs>().stack.last().and_then(OpenDialog::window);
        activate(window, app);
    }

    /// Does what a press on a window means that waits for a dialog.
    fn press_outside(app: &mut App) {
        let give_up = app.default_global::<OpenDialogs>().stack.last().and_then(|dialog| dialog.press_outside.clone());
        match give_up {
            Some(give_up) => give_up(app),
            None => Self::bring_last_to_front(app),
        }
    }

    /// Opens the window of `dialog` once its turn has come. Returns `None` when there is no main window. Every dialog opens here, so this is where one is
    /// refused (OPTIONS-005).
    fn open_window<V: Render>(
        app: &mut App,
        dialog: DialogWindow<impl FnOnce(&Window, &App) -> DialogPlace + 'static, impl FnOnce(&mut Window, &mut Context<'_, V>) -> V + 'static>,
    ) -> Result<Option<Self>, DialogError> {
        Self::check_can_open(app)?;
        let give_up = Rc::clone(&dialog.give_up);
        let press_outside = dialog.closes_outside.then(|| Rc::clone(&give_up));
        let open: DialogOpener = Box::new(move |number, over, opener_app| dialog.open(number, over, opener_app));
        let (windows, active) = (app.windows(), app.active_window());
        let dialogs = app.default_global::<OpenDialogs>();
        if !dialogs.main.is_some_and(|main| windows.contains(&main)) {
            return Ok(None);
        }
        dialogs.last_number += 1;
        let number = dialogs.last_number;
        let asked_in = dialogs.closed_over.or(active);
        dialogs.stack.push(OpenDialog { number, asked_in, press_outside, stage: DialogStage::Waiting { open, give_up } });
        app.refresh_windows();
        // The window that asks may be handling the click that led here, and can only be measured after that.
        app.defer(OpenDialogs::open_next);
        Ok(Some(Self { number }))
    }

    /// Closes the dialog, also while its window is still being opened. gpui then brings the window that it opened over to the front, with the keyboard
    /// focus where it was (QUESTION-027). When the dialog is closed already, nothing happens.
    pub fn close(self, app: &mut App) {
        let dialogs = app.default_global::<OpenDialogs>();
        let Some(index) = dialogs.stack.iter().position(|dialog| dialog.number == self.number) else { return };
        let stage = dialogs.stack.remove(index).stage;
        if let DialogStage::Opening { over } | DialogStage::Open { over, .. } = stage {
            // A dialog that follows this one at once opens over the same window, not over the one that is just closing.
            dialogs.closed_over = Some(over);
            app.defer(|later_app| later_app.default_global::<OpenDialogs>().closed_over = None);
        }
        if let DialogStage::Open { window, .. } = stage {
            remove_window(window, app);
        }
        app.refresh_windows();
    }

    /// Makes `window` the one that dialogs open over when none of Rustide's windows is active.
    pub(crate) fn set_main_window(app: &mut App, window: AnyWindowHandle) {
        app.default_global::<OpenDialogs>().main = Some(window);
    }

    /// Returns the main window, once there is one.
    pub(crate) fn main_window(app: &App) -> Option<AnyWindowHandle> {
        app.try_global::<OpenDialogs>().and_then(|dialogs| dialogs.main)
    }

    /// Returns whether a dialog is open, also while its window is still being opened.
    pub(crate) fn is_any_open(app: &App) -> bool {
        app.try_global::<OpenDialogs>().is_some_and(|dialogs| !dialogs.stack.is_empty())
    }

    /// Returns whether `window` takes no clicks and keys now, because a dialog in another window is open.
    pub(crate) fn blocks(window: &Window, app: &App) -> bool {
        let last = app.try_global::<OpenDialogs>().and_then(|dialogs| dialogs.stack.last());
        last.is_some_and(|dialog| dialog.window() != Some(window.window_handle()))
    }
}

/// Every open dialog. All windows are drawn again when one opens or closes, since which of them take clicks depends on it.
#[derive(Debug, Default)]
struct OpenDialogs {
    /// The main window.
    main: Option<AnyWindowHandle>,
    /// The dialogs, each over the ones before it.
    stack: Vec<OpenDialog>,
    /// The number of the last dialog.
    last_number: u64,
    /// Whether a window is being opened. The next one waits for it, because the operating system makes the window that is active then its parent.
    is_opening: bool,
    /// The window that a dialog which has just closed was over.
    closed_over: Option<AnyWindowHandle>,
}

impl Global for OpenDialogs {}

impl OpenDialogs {
    /// Opens the window of the first dialog that waits for one, unless another one is being opened. When no window is left that it could open over, its feature
    /// gives up, and the next one has its turn.
    fn open_next(app: &mut App) {
        let windows = app.windows();
        let dialogs = app.default_global::<Self>();
        if dialogs.is_opening {
            return;
        }
        let Some(index) = dialogs.stack.iter().position(|dialog| matches!(dialog.stage, DialogStage::Waiting { .. })) else { return };
        let below = dialogs.stack.iter().take(index).next_back().and_then(OpenDialog::window);
        let over =
            [below, dialogs.stack.get(index).and_then(|dialog| dialog.asked_in), dialogs.main].into_iter().flatten().find(|window| windows.contains(window));
        let Some(over) = over else {
            if let DialogStage::Waiting { give_up, .. } = dialogs.stack.remove(index).stage {
                give_up(app);
            }
            Self::open_next(app);
            return;
        };
        let Some(dialog) = dialogs.stack.get_mut(index) else { return };
        let number = dialog.number;
        if let DialogStage::Waiting { open, .. } = mem::replace(&mut dialog.stage, DialogStage::Opening { over }) {
            dialogs.is_opening = true;
            open(number, over, app);
        }
    }

    /// Records that the dialog `number` has got `window` over the window `over`, or none when it could not be opened, and opens the next one. A dialog that was
    /// closed meanwhile closes at once. Returns whether the dialog was still wanted.
    fn finish_opening(number: u64, window: Option<AnyWindowHandle>, over: AnyWindowHandle, app: &mut App) -> bool {
        let top_border = window.and_then(|opened| dialog_top_border(opened, app));
        let dialogs = app.default_global::<Self>();
        dialogs.is_opening = false;
        let index = dialogs.stack.iter().position(|dialog| dialog.number == number);
        match (index.and_then(|index| dialogs.stack.get_mut(index)), window) {
            (Some(dialog), Some(window)) => dialog.stage = DialogStage::Open { window, over, _top_border: top_border },
            (None, Some(window)) => remove_window(window, app),
            (Some(_), None) => dialogs.stack.retain(|dialog| dialog.number != number),
            (None, None) => {}
        }
        app.refresh_windows();
        Self::open_next(app);
        index.is_some()
    }
}

/// A dialog that has been opened and not been closed.
struct OpenDialog {
    /// Its number.
    number: u64,
    /// The window the user worked in when the dialog was asked for.
    asked_in: Option<AnyWindowHandle>,
    /// What a press on another window does, when it is not only bringing the dialog to the front.
    press_outside: Option<DialogGiveUp>,
    /// How far its window is.
    stage: DialogStage,
}

impl fmt::Debug for OpenDialog {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("OpenDialog").field("number", &self.number).field("stage", &self.stage).finish_non_exhaustive()
    }
}

impl OpenDialog {
    /// Returns its window, once that is open.
    const fn window(&self) -> Option<AnyWindowHandle> {
        match self.stage {
            DialogStage::Open { window, .. } => Some(window),
            DialogStage::Waiting { .. } | DialogStage::Opening { .. } => None,
        }
    }
}

/// How far the window of a dialog is.
enum DialogStage {
    /// Another dialog's window is being opened first.
    Waiting {
        /// Opens the window.
        open: DialogOpener,
        /// What happens when there is nothing to open it over.
        give_up: DialogGiveUp,
    },
    /// The window is being opened.
    Opening {
        /// The window it opens over.
        over: AnyWindowHandle,
    },
    /// The window is open.
    Open {
        /// The window.
        window: AnyWindowHandle,
        /// The window it opened over.
        over: AnyWindowHandle,
        /// What leaves the title bar of a dialog that the user can resize to moving it (DOCK-078).
        _top_border: Option<NarrowTopBorder>,
    },
}

impl fmt::Debug for DialogStage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Waiting { .. } => formatter.write_str("Waiting"),
            Self::Opening { over } => formatter.debug_struct("Opening").field("over", over).finish(),
            Self::Open { window, over, .. } => formatter.debug_struct("Open").field("window", window).field("over", over).finish(),
        }
    }
}

/// What the window of a dialog needs.
struct DialogWindow<M, B> {
    /// The title.
    title: SharedString,
    /// What happens when the user closes the window.
    give_up: DialogGiveUp,
    /// The smallest size that the user can give the window; `None` when its size is fixed.
    smallest: Option<Size<Pixels>>,
    /// Whether a press on another window is giving up.
    closes_outside: bool,
    /// Works out the size and the place.
    place: M,
    /// Creates the view.
    build: B,
}

impl<M: FnOnce(&Window, &App) -> DialogPlace, B> DialogWindow<M, B> {
    /// Opens the window of the dialog `number` over the window `over`, in its middle or where its place says. It has no title bar of the operating system; the
    /// view draws its own.
    fn open<V: Render>(self, number: u64, over: AnyWindowHandle, app: &mut App)
    where
        B: FnOnce(&mut Window, &mut Context<'_, V>) -> V + 'static,
    {
        let Self { title, give_up, smallest, place, build, .. } = self;
        let placed = over.update(app, |_, window, over_app| {
            let wanted = place(window, over_app);
            // The operating system makes the active window the dialog's parent.
            window.activate_window();
            let (bounds, screen, display_id) = bounds_over(wanted, window, over_app);
            (bounds, bounds.center() - window.bounds().center(), smallest.map(|least| screen.map_or(least, |largest| least.min(&largest))), display_id)
        });
        let Ok((bounds, offset, window_min_size, display_id)) = placed else {
            tracing::debug!("the window that asked closed before its dialog opened");
            finish_without_window(number, over, &give_up, app);
            return;
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            kind: WindowKind::Dialog,
            is_resizable: window_min_size.is_some(),
            window_min_size,
            is_minimizable: false,
            display_id,
            window_decorations: Some(WindowDecorations::Client),
            ..program_window_options(app)
        };
        let close_request = Rc::clone(&give_up);
        let opening = app.open_window(options, move |window, dialog_app| {
            window.set_window_title(&title);
            window.on_window_should_close(dialog_app, move |_, close_app| {
                // The feature closes the window, as after every other button. Giving up runs as a task, after the operating system's close request is handled,
                // so the window is not removed while it handles it.
                let give_up_later = Rc::clone(&close_request);
                close_app.spawn(async move |later_app| later_app.update(|task_app| give_up_later(task_app))).detach();
                false
            });
            dialog_app.new(|context| build_reporting(build, window, context))
        });
        app.spawn(async move |task_app| {
            let opened = opening.await;
            let placement = opened
                .as_ref()
                .ok()
                .and_then(|handle| task_app.update(|placing_app| native_placement((*handle).into(), over, (bounds.size, offset), placing_app)));
            // Windows tells the window that it has changed while this runs, so nothing of the app is borrowed meanwhile.
            if let Some(native) = placement {
                native.take_effect();
            }
            task_app.update(|opened_app| match opened {
                Ok(handle) if !opened_app.windows().contains(&over) => {
                    tracing::debug!("the window that asked closed while its dialog opened");
                    remove_window(handle.into(), opened_app);
                    finish_without_window(number, over, &give_up, opened_app);
                }
                Ok(handle) => {
                    OpenDialogs::finish_opening(number, Some(handle.into()), over, opened_app);
                }
                Err(error) => {
                    tracing::warn!(%error, "a dialog could not be opened");
                    finish_without_window(number, over, &give_up, opened_app);
                }
            });
        })
        .detach();
    }
}

/// Where the content of a dialog goes, for the operating system, in physical pixels.
struct NativePlacement {
    /// The dialog's window.
    dialog: NativeWindow,
    /// The window that asked.
    asking: NativeWindow,
    /// How far from the middle of that window the dialog goes.
    shift: (i32, i32),
    /// How large its content is.
    content: (i32, i32),
}

impl NativePlacement {
    /// Puts the dialog there.
    fn take_effect(self) {
        if let Err(error) = self.dialog.center_content_over(self.asking, self.shift, self.content.0, self.content.1) {
            tracing::debug!(%error, "a dialog stays where it opened");
        }
    }
}

/// Returns the bounds of a dialog that is to be as `wanted` says, seen from `window`, with the size and the identifier of the screen that it is on.
fn bounds_over(wanted: DialogPlace, window: &Window, app: &App) -> (Bounds<Pixels>, Option<Size<Pixels>>, Option<DisplayId>) {
    let middle = window.bounds().center() + wanted.offset;
    let display = app.displays().into_iter().find(|display| display.bounds().contains(&middle)).or_else(|| window.display(app));
    let screen = display.as_ref().map(|on| on.visible_bounds());
    let centered = Bounds::centered_at(middle, screen.map_or(wanted.size, |visible| wanted.size.min(&visible.size)));
    // In the middle of its window it is where the user looks. Elsewhere it could be out of sight, when the windows or the screens are others by now.
    let bounds = screen.filter(|_| wanted.offset != point(px(0.0), px(0.0))).map_or(centered, |visible| moved_into(centered, visible));
    (bounds, screen.map(|visible| visible.size), display.map(|on| on.id()))
}

/// Returns `bounds` moved no further than it takes to be inside `screen`, with its upper left corner first.
fn moved_into(bounds: Bounds<Pixels>, screen: Bounds<Pixels>) -> Bounds<Pixels> {
    let last = screen.bottom_right() - point(bounds.size.width, bounds.size.height);
    let origin = point(bounds.origin.x.min(last.x).max(screen.origin.x), bounds.origin.y.min(last.y).max(screen.origin.y));
    Bounds { origin, ..bounds }
}

/// Records that the dialog `number` has no window, and gives up for the user, who cannot see it.
fn finish_without_window(number: u64, over: AnyWindowHandle, give_up: &DialogGiveUp, app: &mut App) {
    if OpenDialogs::finish_opening(number, None, over, app) {
        give_up(app);
    }
}

/// Creates the view of a dialog with `build`, and reports from then on when its `window` becomes active.
fn build_reporting<V: Render>(build: impl FnOnce(&mut Window, &mut Context<'_, V>) -> V, window: &mut Window, context: &mut Context<'_, V>) -> V {
    WindowActivation::report(window, context);
    build(window, context)
}

/// Leaves the title bar of the dialog in `window` to moving it, when the user can resize the dialog (DOCK-078).
fn dialog_top_border(window: AnyWindowHandle, app: &mut App) -> Option<NarrowTopBorder> {
    let native = window.update(app, |_, dialog_window, _| NativeWindow::of(dialog_window).filter(|_| dialog_window.is_resizable())).ok()??;
    narrowed_top_border(native, app)
}

/// Closes `window`, or does it later when it is handling the click or key that led here.
fn remove_window(window: AnyWindowHandle, app: &mut App) {
    if window.update(app, |_, closing_window, _| closing_window.remove_window()).is_ok() {
        return;
    }
    app.defer(move |later_app| {
        if window.update(later_app, |_, closing_window, _| closing_window.remove_window()).is_err() {
            tracing::debug!("a dialog's window was closed already");
        }
    });
}

/// Brings `window` to the front, if there is one. It stays where it is while it handles what led here, such as a key, because it is in front then.
fn activate(window: Option<AnyWindowHandle>, app: &mut App) {
    if let Some(window) = window
        && window.update(app, |_, dialog_window, _| dialog_window.activate_window()).is_err()
    {
        tracing::debug!("the dialog closed, or is handling this itself, when it was to come to the front");
    }
}

/// Returns where the content of `dialog` goes over the window `over` that asked, when the dialog's window did not open with the size `expected`. Windows draws
/// an invisible frame around a window without a title bar of its own, which the pinned gpui counts as part of the content while it opens the window.
fn native_placement(
    dialog: AnyWindowHandle,
    over: AnyWindowHandle,
    (expected, offset): (Size<Pixels>, Point<Pixels>),
    app: &mut App,
) -> Option<NativePlacement> {
    let asking = over.update(app, |_, window, _| NativeWindow::of(window)).ok()??;
    dialog
        .update(app, |_, window, _| {
            let content = expected.to_device_pixels(window.scale_factor());
            let shift = size(offset.x, offset.y).to_device_pixels(window.scale_factor());
            (window.viewport_size() != expected).then(|| {
                NativeWindow::of(window).map(|native| NativePlacement {
                    dialog: native,
                    asking,
                    shift: (shift.width.into(), shift.height.into()),
                    content: (content.width.into(), content.height.into()),
                })
            })?
        })
        .ok()?
}

/// Returns what keeps the mouse away from everything in `window` while another window has the dialog, for the root element of every window, dialogs included.
/// A press brings the dialog to the front, or closes one that is opened with [`ModalDialog::open_beside_work`]. Releases and moves get through, so a drag that
/// was under way ends as usual. Keys are stopped for all windows at once, by the main window.
pub(crate) fn modal_blocker(window: &Window, app: &App) -> Option<AnyElement> {
    if !ModalDialog::blocks(window, app) {
        return None;
    }
    let viewport = window.viewport_size();
    let blocker = div().id("modal-blocker").w(viewport.width).h(viewport.height).occlude().capture_any_mouse_down(|_, _, press_app| {
        press_app.stop_propagation();
        ModalDialog::press_outside(press_app);
    });
    Some(deferred(anchored().position(point(px(0.0), px(0.0))).child(blocker)).with_priority(BLOCKER_PRIORITY).into_any_element())
}

#[cfg(test)]
#[path = "../tests/unit/modal_dialog.rs"]
mod tests;
