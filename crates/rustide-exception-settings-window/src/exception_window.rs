//! The [`ExceptionWindow`] type and its registration (specs/debugger/running-and-stepping.md, DEBUGRUN-060 to DEBUGRUN-062, DEBUGRUN-125 to DEBUGRUN-128).

use std::{cell::Cell, rc::Rc};

use gpui::{AnyView, App, AppContext as _, Bounds, ClipboardItem, Context, Entity, Pixels, Point, ScrollHandle, Size, Subscription, Task, point, px, size};
use rustide_user_interface::{
    ActiveTheme, AgentPermissions, DebugService, MarkNote, NoteWindow, READ_PROGRAM_OUTPUT, RegistrationError, Setting, SettingsRegistry, StateRegistry,
};
use serde_json::{Map, Value, json};

use crate::{
    exception_choices::ExceptionChoice,
    exception_group::RUNTIME_GROUP,
    exception_settings_service::ExceptionSettingsService,
    exception_target::ExceptionTarget,
    exception_text::ExceptionText,
    exception_window_commands::{EXCEPTION_WINDOW_KEY_CONTEXT, SHOW_WINDOW, register_window_commands},
};

/// Whether the window opens by itself (OPTDEBUG-031).
const OPENS_BY_ITSELF: Setting<bool> = Setting {
    name: "debug.show-exception-window",
    default: true,
    description: "Whether a window opens at the statement when a debugged program is paused at an exception, from the next pause on. The red mark at the statement opens it too.",
};

/// The icon of the mark behind the statement.
const MARK_ICON: &str = "error";

/// The tooltip of the mark.
const MARK_TOOLTIP: &str = "An exception was thrown here. Click to see it.";

/// What the commands that need the window say while it is closed.
const NOT_OPEN: &str = "The exception window is not open.";

/// The window at the statement that threw the exception at which the program is paused. It follows the debugging session, gives each such pause its red mark and
/// is what the text editor draws at it. It works without a window of Rustide.
pub(crate) struct ExceptionWindow {
    /// The exceptions at which programs pause, for the check box of the type.
    settings: Entity<ExceptionSettingsService>,
    /// The debugging session.
    debug: Entity<DebugService>,
    /// The exception of the pause that the program is in, once its text is made.
    shown: Option<ShownException>,
    /// The number of the pause whose text is being made, with the work.
    composing: Option<(u64, Task<()>)>,
    /// The size, once somebody has changed it. It holds until Rustide ends.
    size: Option<Size<Pixels>>,
    /// Where the window was drawn last.
    pub(crate) bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// While the corner is dragged, how far right and below of the pointer it is.
    drag: Option<Point<Pixels>>,
    /// How far the text is scrolled.
    pub(crate) scroll: ScrollHandle,
    /// The subscriptions to the session and to the exceptions at which programs pause.
    _subscriptions: [Subscription; 2],
}

/// The exception of a pause, and what the window shows of it. All of it is over with the pause.
pub(crate) struct ShownException {
    /// The number of the pause.
    pause: u64,
    /// What the window says.
    pub(crate) text: Rc<ExceptionText>,
    /// Whether the debugger did not tell the exception, so that the text is the reason.
    is_untold: bool,
    /// Whether the window is open.
    is_open: bool,
    /// Whether it stays in view when its line does not.
    pub(crate) is_pinned: bool,
    /// The shown part of the text, counted from zero.
    pub(crate) part: usize,
    /// Whether the part with the settings is unfolded.
    pub(crate) are_settings_open: bool,
}

impl ExceptionWindow {
    /// Creates the window, which follows the debugging session and shows the check box of a type as `settings` have it.
    fn new(settings: &Entity<ExceptionSettingsService>, context: &mut Context<'_, Self>) -> Self {
        let debug = DebugService::global(context);
        let subscriptions = [
            context.observe(&debug, |this, _, observer_context| this.follow_session(observer_context)),
            context.observe(settings, |_, _, observer_context| observer_context.notify()),
        ];
        Self {
            settings: settings.clone(),
            debug,
            shown: None,
            composing: None,
            size: None,
            bounds: Rc::default(),
            drag: None,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    /// Returns the exception of the pause, if the program is paused at one.
    pub(crate) const fn shown(&self) -> Option<&ShownException> {
        self.shown.as_ref()
    }

    /// Returns the size that somebody gave the window.
    pub(crate) const fn size(&self) -> Option<Size<Pixels>> {
        self.size
    }

    /// Returns whether the program breaks where the type of the exception is thrown: what is chosen for it, or for all types that are not in the list when it is
    /// not there. It is `None` when the type is not known (DEBUGRUN-062).
    pub(crate) fn breaks_when_thrown(&self, app: &App) -> Option<bool> {
        let text = &self.shown.as_ref()?.text;
        text.type_name.as_ref()?;
        let settings = self.settings.read(app);
        let own = text.listed_as.clone().and_then(|name| settings.flags_of(&ExceptionTarget::Type(RUNTIME_GROUP, name)));
        own.or_else(|| settings.flags_of(&ExceptionTarget::Others(RUNTIME_GROUP))).map(|flags| flags.breaks)
    }

    /// Opens the window.
    ///
    /// # Errors
    ///
    /// Returns that the program is not paused at an exception.
    pub(crate) fn show(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.shown.as_mut().ok_or_else(not_thrown)?.is_open = true;
        self.tell_note(context);
        Ok(())
    }

    /// Closes the window. The red mark stays.
    ///
    /// # Errors
    ///
    /// Returns that it is not open.
    pub(crate) fn close(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.open()?.is_open = false;
        self.drag = None;
        self.tell_note(context);
        Ok(())
    }

    /// Pins the window if it is not pinned, and lets it go if it is.
    ///
    /// # Errors
    ///
    /// Returns that it is not open.
    pub(crate) fn toggle_pin(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let shown = self.open()?;
        shown.is_pinned = !shown.is_pinned;
        self.tell_note(context);
        Ok(())
    }

    /// Unfolds the part with the settings, or folds it.
    ///
    /// # Errors
    ///
    /// Returns that the window is not open, or that it has no such part because the type is not known.
    pub(crate) fn toggle_settings(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let shown = self.open()?;
        if shown.text.type_name.is_none() {
            return Err(type_not_told());
        }
        shown.are_settings_open = !shown.are_settings_open;
        context.notify();
        Ok(())
    }

    /// Shows the part `number` of the text, counted from one (DEBUGRUN-125).
    ///
    /// # Errors
    ///
    /// Returns that the window is not open or that the text has no such part.
    pub(crate) fn show_part(&mut self, number: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let shown = self.open()?;
        let count = shown.text.parts.len();
        let part = number.parse::<usize>().ok().filter(|wanted| (1..=count).contains(wanted));
        shown.part = part.and_then(|wanted| wanted.checked_sub(1)).ok_or_else(|| format!("The part is a number from 1 to {count}."))?;
        self.scroll.set_offset(Point::default());
        context.notify();
        Ok(())
    }

    /// Gives the window the size `width` by `height` in pixels, but not less than its smallest one.
    ///
    /// # Errors
    ///
    /// Returns that it is not open, or that these are no lengths.
    pub(crate) fn set_size(&mut self, width: &str, height: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.open()?;
        let length = |text: &str| text.parse::<f32>().ok().filter(|pixels| pixels.is_finite() && *pixels > 0.0);
        let (Some(wide), Some(tall)) = (length(width), length(height)) else {
            return Err("The width and the height are numbers of pixels above zero.".to_owned());
        };
        let metrics = &ActiveTheme::of(context).metrics;
        let (least_width, least_height) = (metrics.exception_window_minimum_width.get(), metrics.exception_window_minimum_height.get());
        self.size = Some(size(px(wide.max(least_width)), px(tall.max(least_height))));
        context.notify();
        Ok(())
    }

    /// Copies the whole text with the modules and the stack traces, or why the debugger did not tell it (DEBUGRUN-125).
    ///
    /// # Errors
    ///
    /// Returns that the program is not paused at an exception.
    pub(crate) fn copy_details(&self, app: &App) -> Result<(), String> {
        let shown = self.shown.as_ref().ok_or_else(not_thrown)?;
        app.write_to_clipboard(ClipboardItem::new_string(shown.text.details.clone()));
        Ok(())
    }

    /// Turns the check box of the type around in Exception Settings. A type that is not in the list is added to it (DEBUGRUN-062). No message names the type,
    /// because everybody can read the status bar.
    ///
    /// # Errors
    ///
    /// Returns why that cannot be done.
    pub(crate) fn toggle_break_when_thrown(&self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let text = &self.shown.as_ref().ok_or_else(not_thrown)?.text;
        if text.type_name.is_none() {
            return Err(type_not_told());
        }
        let name = text.listed_as.clone().ok_or_else(|| "This type cannot be in the list of Exception Settings.".to_owned())?;
        let is_on = self.breaks_when_thrown(context) == Some(true);
        let target = ExceptionTarget::Type(RUNTIME_GROUP, name.clone());
        self.settings.update(context, |settings, settings_context| {
            if settings.flags_of(&target).is_some() {
                settings.choose(&target, ExceptionChoice::Break, !is_on, settings_context);
                return Ok(());
            }
            if is_on {
                return Err("The program breaks at every type that is not in the list. Exception Settings can change that.".to_owned());
            }
            settings.add_type(name, settings_context)
        })
    }

    /// Begins to drag the corner, which was pressed at `position`.
    pub(crate) fn begin_drag(&mut self, position: Point<Pixels>, context: &mut Context<'_, Self>) {
        self.drag = self.bounds.get().map(|bounds| bounds.bottom_right() - position);
        context.notify();
    }

    /// Returns whether the corner is being dragged.
    pub(crate) const fn is_dragged(&self) -> bool {
        self.drag.is_some()
    }

    /// Returns the size that the window gets when the corner is dragged to `position`.
    pub(crate) fn dragged_size(&self, position: Point<Pixels>) -> Option<Size<Pixels>> {
        let corner = position + self.drag? - self.bounds.get()?.origin;
        Some(size(corner.x.max(px(1.0)), corner.y.max(px(1.0))))
    }

    /// Ends the drag of the corner.
    pub(crate) fn end_drag(&mut self, context: &mut Context<'_, Self>) {
        self.drag = None;
        context.notify();
    }

    /// Returns the state `debug.exception` for whoever reads it now (DEBUGRUN-128).
    fn state(&self, app: &App) -> Value {
        let mut state = Map::new();
        let Some(shown) = &self.shown else { return Value::Object(state) };
        state.insert("isWindowOpen".to_owned(), json!(shown.is_open));
        state.insert("isPinned".to_owned(), json!(shown.is_pinned));
        state.extend(self.size.map(|kept| ("size".to_owned(), json!({ "width": f32::from(kept.width), "height": f32::from(kept.height) }))));
        if let Err(withheld) = AgentPermissions::check_reading(app, &READ_PROGRAM_OUTPUT) {
            state.insert("withheld".to_owned(), json!(withheld));
            return Value::Object(state);
        }
        let text = &shown.text;
        state.insert("heading".to_owned(), json!(text.heading));
        state.insert("text".to_owned(), json!(text.parts.get(shown.part)));
        state.insert("part".to_owned(), json!(shown.part.saturating_add(1)));
        state.insert("partCount".to_owned(), json!(text.parts.len()));
        if shown.is_untold {
            state.insert("reason".to_owned(), json!(text.parts.first().and_then(|first| first.lines().next())));
        }
        state.extend(text.type_name.as_ref().map(|name| ("type".to_owned(), json!(name))));
        state.extend(text.module.as_ref().map(|module| ("module".to_owned(), json!(module))));
        if let Some(breaks) = self.breaks_when_thrown(app) {
            state.insert("breaksWhenThrown".to_owned(), json!(breaks));
            state.insert("areSettingsOpen".to_owned(), json!(shown.are_settings_open));
        }
        Value::Object(state)
    }

    /// Returns the exception while the window is open.
    ///
    /// # Errors
    ///
    /// Returns that it is not.
    fn open(&mut self) -> Result<&mut ShownException, String> {
        self.shown.as_mut().filter(|shown| shown.is_open).ok_or_else(|| NOT_OPEN.to_owned())
    }

    /// Takes what the session tells: makes the text of a new pause at an exception on a background thread, once the debugger has told of the exception or has
    /// refused to, and forgets it when the program runs on or the session ends.
    fn follow_session(&mut self, context: &mut Context<'_, Self>) {
        let debug = self.debug.read(context);
        let Some(((pause, _), thrown)) = debug.paused_frames().zip(debug.thrown_exception()) else {
            self.composing = None;
            self.drag = None;
            if self.shown.take().is_some() {
                context.notify();
            }
            return;
        };
        let is_taken = self.shown.as_ref().is_some_and(|shown| shown.pause == pause) || self.composing.as_ref().is_some_and(|(number, _)| *number == pause);
        if is_taken {
            return;
        }
        let is_untold = thrown.is_err();
        let making = match thrown {
            Ok(exception) => {
                let told = exception.clone();
                context.background_spawn(async move { ExceptionText::of_exception(&told) })
            }
            Err(reason) => {
                let (why, said) = (reason.to_owned(), debug.pause_text().map(ToOwned::to_owned));
                context.background_spawn(async move { ExceptionText::of_reason(&why, said.as_deref()) })
            }
        };
        let taking = context.spawn(async move |this, task_context| {
            let text = making.await;
            if this.update(task_context, |window, update_context| window.take(pause, text, is_untold, update_context)).is_err() {
                tracing::debug!("the text of an exception was made after Rustide had let go of its window");
            }
        });
        self.composing = Some((pause, taking));
    }

    /// Shows `text` as the exception of the pause `pause`, in the open window unless the setting is off.
    fn take(&mut self, pause: u64, text: ExceptionText, is_untold: bool, context: &mut Context<'_, Self>) {
        self.composing = None;
        self.shown = Some(ShownException {
            pause,
            are_settings_open: text.is_type_checked,
            text: Rc::new(text),
            is_untold,
            is_open: SettingsRegistry::get(context, &OPENS_BY_ITSELF),
            is_pinned: false,
            part: 0,
        });
        self.scroll.set_offset(point(px(0.0), px(0.0)));
        self.tell_note(context);
    }

    /// Gives the pause its red mark with the window as it is now (DEBUGRUN-060).
    fn tell_note(&self, context: &mut Context<'_, Self>) {
        let Some(shown) = &self.shown else { return };
        let view = AnyView::from(context.entity());
        let popup = shown.is_open.then(|| NoteWindow { view, is_pinned: shown.is_pinned, key_context: EXCEPTION_WINDOW_KEY_CONTEXT });
        let note = MarkNote { icon: MARK_ICON, tooltip: MARK_TOOLTIP.into(), command: SHOW_WINDOW, popup };
        self.debug.update(context, |debug, debug_context| debug.set_pause_note(Some(note), debug_context));
        context.notify();
    }
}

/// Returns why a command for an exception does nothing without one.
fn not_thrown() -> String {
    "The program is not paused at an exception.".to_owned()
}

/// Returns why nothing can be chosen for the type.
fn type_not_told() -> String {
    "The debugger did not tell the type of the exception.".to_owned()
}

/// Adds the window at an exception to `app`: its setting, its commands and the state `debug.exception`. Its check box is that of `settings`.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already.
pub(crate) fn register_exception_window(app: &mut App, settings: &Entity<ExceptionSettingsService>) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &OPENS_BY_ITSELF).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let window = app.new(|context| ExceptionWindow::new(settings, context));
    register_window_commands(app, &window)?;
    StateRegistry::register(
        app,
        "debug.exception",
        "The exception that the debugged program is paused at, and the window that shows it. No fields without such a pause. With one: whether the window is open and pinned, and its size in pixels once it was changed; the heading; the part of the text that is shown, counted from one, and how many parts there are, which exception-window.show-part goes through; the full name of the type, the module that threw it, whether the program breaks where the type is thrown, and whether the part of the window with that check box is unfolded; or the reason why the debugger did not tell the exception. What the program holds is withheld from an AI agent without the permission Read Program Output.",
        Rc::new(move |reader_app| window.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}
