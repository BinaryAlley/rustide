//! The box about the symbol under the pointer or at the caret (specs/editor/symbol-information.md): when the language service is asked for it, and when it
//! goes. It also tells what is wrong there, which [`crate::diagnostics_in_box`] adds. While a program is paused the box shows the value of the name instead
//! when it has one ([`crate::pointed_value`]).

use std::{
    cell::Cell,
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    App, AsyncApp, Bounds, Context, DispatchPhase, Entity, Hitbox, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, Pixels, Point, Subscription,
    Task, WeakEntity, Window, px,
};
use rustide_commands::{Command, CommandError, CommandId};
use rustide_editor::{ZoomLevel, offset_at_visual_column, visual_column};
use rustide_language::{InformationSection, InformationSectionKind, LanguageServiceError, PendingInformation, SymbolInformation};
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_user_interface::{
    CommandDispatcher, DocumentVisibility, GroupPlace, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, PointedText, PointedValue,
    PointedValues, Setting, SettingsRegistry, ValueEnding, ValueRequester, register_options_page,
};
use serde_json::{Value, json};

use crate::{
    EditorView,
    completion_commands::PATH_PARAMETERS,
    completion_list_view::kind_name,
    editor_commands::{KEY_CONTEXT, target_editor},
    editor_geometry::to_float,
    navigation_bar::SHOW_NAVIGATION_BAR,
    pointed_value::find_value,
    symbol_highlights::{is_in_name, name_around},
    symbol_information_box::section_name,
};

/// Whether the box opens for the pointer (SYMINFO-030, OPTEDITOR-007).
const SHOW_ON_HOVER: Setting<bool> = Setting {
    name: "editor.show-symbol-information-on-hover",
    default: true,
    description: "Whether a box tells what a name means when the pointer rests on it. While it is off, nothing is asked for.",
};

/// Whether the box has the remarks of the documentation (SYMINFO-031, OPTCSHARP-004).
pub(crate) const SHOW_REMARKS: Setting<bool> = Setting {
    name: "editor.show-remarks-in-symbol-information",
    default: true,
    description: "Whether the box that tells what a name means has the remarks of its documentation too.",
};

/// The page of the options window with the setting for the pointer.
const GENERAL_PAGE: OptionsEntry = OptionsEntry {
    id: "text-editor.all-languages.general",
    name: "General",
    parent: Some("text-editor.all-languages"),
    place: Some(GroupPlace::new(100)),
    search_words: &["hover", "information"],
};

/// The key context that the text has beside its own while the box is open. Its keys come before all others of the text, so that Escape closes only the box.
pub(crate) const OPEN_INFORMATION_KEY_CONTEXT: &str = "SymbolInformation";

/// How long the pointer must rest before the box opens (SYMINFO-001).
const REST_TIME: Duration = Duration::from_millis(100);

/// The box about a symbol of an editor and the request for it.
#[derive(Debug, Default)]
pub(crate) struct InformationBox {
    /// What the box is about, or is to be about once there is an answer. It stays after an answer that tells nothing, so that the pointer does not ask again
    /// before it has left the name.
    asked: Option<AskedInformation>,
    /// What the box shows of the language service's answer.
    shown: Option<SymbolInformation>,
    /// The diagnostics that the box shows behind that, or alone (DIAG-030, DIAG-031).
    pub(crate) diagnostics: Option<SymbolInformation>,
    /// The ids among them that are links, since their help can be opened (DIAG-064).
    pub(crate) linked_ids: Vec<String>,
    /// Whether diagnostics that are found at the place asked about open the box: the pointer has rested there, and the name has no value (DIAG-031).
    pub(crate) waits_for_diagnostics: bool,
    /// The value that the box shows in place of all that (VARIABLES-100).
    pub(crate) value: Option<PointedValue>,
    /// Waits for the pointer to rest and then for the answer. Dropping it cancels the request.
    task: Option<Task<()>>,
    /// Where the box was drawn last.
    pub(crate) bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Whether the window was the active one when it was drawn last.
    was_window_active: bool,
}

impl InformationBox {
    /// Returns whether something is shown.
    pub(crate) const fn is_open(&self) -> bool {
        self.shown.is_some() || self.diagnostics.is_some() || self.value.is_some()
    }
}

/// What information is asked for with.
#[derive(Debug, Clone)]
struct AskedInformation {
    /// The place asked about.
    position: ByteOffset,
    /// The name there, as far as the text tells. The answer may be about more.
    name: Range<ByteOffset>,
    /// What asked.
    origin: Origin,
    /// What was on the screen.
    view: ShownView,
}

/// What asked for information.
#[derive(Debug, Clone, Copy)]
enum Origin {
    /// The pointer, which is at `place` since `since`.
    Pointer {
        /// Where the pointer was last, in the window.
        place: Point<Pixels>,
        /// When it came there.
        since: Instant,
    },
    /// The command, for the caret.
    Command,
    /// The command for the value of the name at the caret (VARIABLES-103).
    ValueCommand,
}

/// The text on the screen. The box goes when it is another one.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ShownView {
    /// The version of the text.
    version: TextVersion,
    /// How far the view is scrolled down and right.
    scrolled: (f32, f32),
    /// The zoom.
    zoom: ZoomLevel,
}

/// Registers the commands and the settings of the box, and the page of the options window with the one for the pointer.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_symbol_information(app: &mut App) -> Result<(), CommandError> {
    let open = Command::new(CommandId::new("edit.quick-info"), "Quick Info")
        .with_parameters(PATH_PARAMETERS)
        .with_shortcut("Ctrl+K, I")
        .with_more_shortcuts(&["Ctrl+K, Ctrl+I"])
        .with_shortcut_context(KEY_CONTEXT);
    CommandDispatcher::set_enablement(app, open.id, Rc::new(|enabled_app| target_editor(None, enabled_app).is_ok()));
    let run_open = |view: &mut EditorView, context: &mut Context<'_, EditorView>| view.open_information(context);
    CommandDispatcher::register(app, open, Some(Rc::new(move |arguments, run_app| target_editor(arguments.get("path"), run_app)?.update(run_app, run_open))))?;
    let close = Command::new(CommandId::new("edit.close-quick-info"), "Close Quick Info")
        .with_parameters(PATH_PARAMETERS)
        .with_shortcut("Esc")
        .with_shortcut_context(OPEN_INFORMATION_KEY_CONTEXT);
    let run_close = |view: &mut EditorView, context: &mut Context<'_, EditorView>| {
        let was_open = view.information.is_open();
        view.close_information(context);
        if was_open { Ok(()) } else { Err("No box about a symbol is open.".to_owned()) }
    };
    CommandDispatcher::register(
        app,
        close,
        Some(Rc::new(move |arguments, run_app| target_editor(arguments.get("path"), run_app)?.update(run_app, run_close))),
    )?;
    let duplicate = |id| CommandError::DuplicateId { id: CommandId::new(id) };
    SettingsRegistry::register(app, &SHOW_ON_HOVER).map_err(duplicate)?;
    SettingsRegistry::register(app, &SHOW_REMARKS).map_err(duplicate)?;
    let setting = OptionsSetting::check_box(&SHOW_ON_HOVER, "Show Quick Info on hover").harmless_for_agents();
    let navigation_bar = OptionsSetting::check_box(&SHOW_NAVIGATION_BAR, "Navigation bar").harmless_for_agents();
    let settings = OptionsItem::Group {
        heading: Some(OptionsHeading::Text("Settings")),
        items: vec![OptionsItem::Setting(setting), OptionsItem::Setting(navigation_bar)],
    };
    register_options_page(app, OptionsPage { entry: GENERAL_PAGE, contents: vec![settings] }).map_err(|_| duplicate(GENERAL_PAGE.id))
}

/// Tells `view` until the next frame where the pointer goes, whose text is in `text`, and of every press in the window.
pub(crate) fn watch_pointer(view: &Entity<EditorView>, text: &Hitbox, window: &mut Window) {
    // The events are taken before anything in the window handles them, because what is over the text keeps them to itself.
    let (moved_view, text_hitbox) = (view.clone(), text.clone());
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, event_window, app| {
        if phase == DispatchPhase::Capture {
            let is_on_text = text_hitbox.is_hovered(event_window);
            moved_view.update(app, |editor, context| {
                editor.hover(event, is_on_text, context);
                editor.follow_pointer_for_button(event, is_on_text, context);
            });
        }
    });
    let pressed_view = view.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, _, app| {
        if phase == DispatchPhase::Capture {
            pressed_view.update(app, |editor, context| {
                let is_for_quick_actions = event.button == MouseButton::Left && editor.is_on_quick_actions_at_pointer(event.position);
                if !editor.is_in_value(event.position) && !is_for_quick_actions {
                    editor.close_information(context);
                }
                editor.point_for_button(None, context);
            });
        }
    });
    let left_view = view.clone();
    window.on_mouse_event(move |_: &MouseExitEvent, phase, _, app| {
        if phase == DispatchPhase::Capture {
            left_view.update(app, |editor, context| {
                editor.point_for_button(None, context);
                if !editor.is_information_of_command() && !editor.keeps_value_open(context) {
                    editor.close_information(context);
                }
            });
        }
    });
}

impl EditorView {
    /// Takes the box away or changes it when its settings change, while the returned subscription is kept (SYMINFO-030, SYMINFO-031).
    pub(crate) fn follow_information_settings(context: &mut Context<'_, Self>) -> Subscription {
        context.observe_global::<SettingsRegistry>(|this, settings_context| {
            this.follow_information(settings_context);
            if this.information.is_open() && this.information.value.is_none() {
                if this.information_to_show(settings_context).is_none() {
                    this.close_information(settings_context);
                }
                settings_context.notify();
            }
        })
    }

    /// Takes the box and the request for it away when they are not for what is on the screen any more (SYMINFO-002, SYMINFO-004).
    pub(crate) fn follow_information(&mut self, context: &mut Context<'_, Self>) {
        let Some(asked) = &self.information.asked else { return };
        let is_for_caret = || self.model().is_some_and(|model| is_at(self.range_of_information(asked), model.selection().head));
        let is_wanted = match asked.origin {
            Origin::Pointer { .. } => self.information.value.is_some() || Self::can_open_for_pointer(context),
            Origin::Command | Origin::ValueCommand => is_for_caret(),
        };
        if !is_wanted || !self.can_show_information() || self.shown_view() != Some(asked.view) {
            self.close_information(context);
        }
    }

    /// Takes the box away when the window stops being the active one. `is_active` says whether it is (SYMINFO-002).
    pub(crate) fn follow_window(&mut self, is_active: bool, context: &mut Context<'_, Self>) {
        if self.information.was_window_active && !is_active {
            self.close_information(context);
        }
        self.information.was_window_active = is_active;
    }

    /// Takes the box and the request for it away.
    pub(crate) fn close_information(&mut self, context: &mut Context<'_, Self>) {
        self.information.task = None;
        self.information.asked = None;
        self.information.bounds.set(None);
        let was_open = self.information.is_open();
        self.information.shown = None;
        self.information.diagnostics = None;
        self.information.linked_ids = Vec::new();
        self.information.waits_for_diagnostics = false;
        self.information.value = None;
        if was_open {
            context.notify();
        }
    }

    /// Returns the open box for automation, or `null` (SYMINFO-032).
    pub(crate) fn information_state(&self, app: &App) -> Value {
        let Some((information, sections)) = self.information_to_show(app) else { return Value::Null };
        let text_of = |section: &InformationSection| section.parts.iter().map(|part| part.text.as_str()).collect::<String>();
        let sections: Vec<Value> = sections.into_iter().map(|section| json!({ "kind": section_name(section.kind), "text": text_of(section) })).collect();
        json!({
            "start": information.range.start.get(),
            "end": information.range.end.get(),
            "kind": information.kind.map(kind_name),
            "sections": sections,
        })
    }

    /// Returns what the box shows and its sections, those of the diagnostics last and those of the remarks only while they are switched on. Without a section
    /// there is no box. Of diagnostics alone, the first part says only where they are (DIAG-031).
    pub(crate) fn information_to_show(&self, app: &App) -> Option<(&SymbolInformation, Vec<&InformationSection>)> {
        let has_remarks = SettingsRegistry::get(app, &SHOW_REMARKS);
        let is_shown = |section: &&InformationSection| has_remarks || section.kind != InformationSectionKind::Remarks;
        let parts = || self.information.shown.iter().chain(&self.information.diagnostics);
        let sections: Vec<&InformationSection> = parts().flat_map(|part| &part.sections).filter(is_shown).collect();
        parts().next().filter(|_| !sections.is_empty()).map(|first| (first, sections))
    }

    /// Returns where the name that the box is about is in the window, on the line asked about, and where the left edge of the box belongs (SYMINFO-020).
    pub(crate) fn place_of_information(&self) -> Option<(Bounds<Pixels>, Pixels)> {
        let asked = self.information.asked.as_ref()?;
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let (snapshot, range) = (model.snapshot(), self.range_of_information(asked));
        let line = snapshot.line_of(asked.position);
        let start = range.start.max(snapshot.line_start(line)?);
        let end = range.end.min(snapshot.line_end(line)?).max(start);
        let left_of = |offset| {
            let column = to_float(visual_column(&snapshot, offset, model.settings().column_layout()));
            bounds.origin.x + px(geometry.x_of_column(column, self.scroll_left))
        };
        let top = bounds.origin.y + px(self.y_of_row(&geometry, model.outlining().display_map().row_of_line(line)));
        let name = Bounds::from_corners(Point::new(left_of(start), top), Point::new(left_of(end), top + px(geometry.line_height)));
        let left = match asked.origin {
            Origin::Pointer { place, .. } => place.x,
            Origin::Command | Origin::ValueCommand => name.left(),
        };
        Some((name, left))
    }

    /// Opens the box for the name at the caret as soon as the language service has answered (SYMINFO-005).
    fn open_information(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.model_mut()?;
        if self.language_document().is_none() {
            return Err(format!("No language service describes the names in {}.", self.file_path().display()));
        }
        self.open_for_caret(Origin::Command, context)
    }

    /// Opens the box with the value of the name at the caret as soon as it is known (VARIABLES-103).
    pub(crate) fn open_value(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.model_mut()?;
        if self.structure_provider.is_none() {
            return Err(format!("Rustide does not know where names stand in {}.", self.file_path().display()));
        }
        self.open_for_caret(Origin::ValueCommand, context)
    }

    /// Asks for the name at the caret for `origin`.
    fn open_for_caret(&mut self, origin: Origin, context: &mut Context<'_, Self>) -> Result<(), String> {
        if !self.can_show_information() {
            return Err("The document is not in view, or its completion list is open.".to_owned());
        }
        self.close_information(context);
        self.reveal_caret();
        let caret = self.model().and_then(|model| {
            let (snapshot, position) = (model.snapshot(), model.selection().head);
            let name = name_around(&snapshot, position).or_else(|| text_at(&snapshot, position));
            Some((position, name.or_else(|| self.text_with_diagnostics(position, true))?))
        });
        let (Some((position, name)), Some(view)) = (caret, self.shown_view()) else { return Err("There is no name at the caret.".to_owned()) };
        self.ask_for_information(AskedInformation { position, name, origin, view }, context);
        context.notify();
        Ok(())
    }

    /// Returns the place that the box is about or is to be about, and whether the command asked for it.
    pub(crate) fn place_asked_about(&self) -> Option<(ByteOffset, bool)> {
        self.information.asked.as_ref().map(|asked| (asked.position, self.is_information_of_command()))
    }

    /// Returns whether a command asked for the box that is open or to be opened.
    fn is_information_of_command(&self) -> bool {
        self.information.asked.as_ref().is_some_and(|asked| matches!(asked.origin, Origin::Command | Origin::ValueCommand))
    }

    /// Follows the pointer: keeps the box while it is on the name, in the box or on the way between them, takes it away otherwise, and waits for the pointer to
    /// rest on another name. `is_on_text` says whether the text is under the pointer.
    fn hover(&mut self, event: &MouseMoveEvent, is_on_text: bool, context: &mut Context<'_, Self>) {
        // A press elsewhere has closed the box, so while a button is held over a value, something in the box is dragged.
        let is_dragged_in = self.information.value.is_some() && event.pressed_button.is_some();
        if self.is_information_of_command() || is_dragged_in || self.keeps_value_open(context) {
            return;
        }
        let can_open = event.pressed_button.is_none() && Self::can_open_for_pointer(context) && self.can_show_information();
        let found = if can_open && is_on_text { self.text_under(event.position) } else { None };
        let now = context.background_executor().now();
        if can_open && self.is_about(found, event.position, now) {
            return;
        }
        self.close_information(context);
        let (Some(position), Some(view)) = (found, self.shown_view()) else { return };
        if self.language_document().is_none() && !PointedValues::are_there(context) {
            return;
        }
        let name = self.model().and_then(|model| {
            let snapshot = model.snapshot();
            let is_name = snapshot.chars_after(position).next().is_some_and(is_in_name);
            let named = is_name.then(|| name_around(&snapshot, position)).flatten().or_else(|| text_at(&snapshot, position));
            named.or_else(|| self.text_with_diagnostics(position, false))
        });
        let Some(name) = name else { return };
        self.ask_for_information(AskedInformation { position, name, origin: Origin::Pointer { place: event.position, since: now }, view }, context);
    }

    /// Returns whether the box, open or to be opened, is still the one for the pointer, which is at `place` over the text at `found`, and notes since when.
    fn is_about(&mut self, found: Option<ByteOffset>, place: Point<Pixels>, now: Instant) -> bool {
        let is_open = self.information.is_open();
        let Some(asked) = &self.information.asked else { return false };
        let range = self.range_of_information(asked);
        if found.is_some_and(|offset| range.contains(&offset)) {
            if let Some(waiting) = self.information.asked.as_mut().filter(|_| !is_open) {
                waiting.origin = Origin::Pointer { place, since: now };
            }
            return true;
        }
        is_open && self.is_at_box(place)
    }

    /// Returns whether `place` is in the box or between it and the name.
    fn is_at_box(&self, place: Point<Pixels>) -> bool {
        let (Some(drawn), Some((name, _))) = (self.information.bounds.get(), self.place_of_information()) else { return false };
        let (upper, lower) = if drawn.top() >= name.bottom() { (name, drawn) } else { (drawn, name) };
        let way = Bounds::from_corners(
            Point::new(drawn.left().min(name.left()), upper.bottom()),
            Point::new(drawn.right().max(name.right()), lower.top().max(upper.bottom())),
        );
        drawn.contains(&place) || way.contains(&place)
    }

    /// Returns the offset of the character at `position` in the window, or `None` where there is no text, such as in a reference hint or on a space, unless
    /// that has the line of a diagnostic (DIAG-033).
    fn text_under(&self, position: Point<Pixels>) -> Option<ByteOffset> {
        if self.is_on_hint(position) {
            return None;
        }
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let line = self.line_at(position)?;
        let (snapshot, layout) = (model.snapshot(), model.settings().column_layout());
        let line_top = bounds.origin.y + px(self.y_of_row(&geometry, model.outlining().display_map().row_of_line(line)));
        if position.y < line_top || position.y >= line_top + px(geometry.line_height) {
            return None;
        }
        // The nearest column half a character before the pointer is the one that the pointer is in.
        let local_x = f32::from(position.x - bounds.origin.x) - geometry.character_width / 2.0;
        let column = geometry.column_at(local_x, self.scroll_left);
        let offset = offset_at_visual_column(&snapshot, line, column, layout);
        let first_column = visual_column(&snapshot, offset, layout);
        // An empty line has room for the line of a diagnostic in its first column only.
        let has_line = || (first_column == column || snapshot.line_end(line) != Some(offset)) && self.text_with_diagnostics(offset, false).is_some();
        (first_column <= column && (text_at(&snapshot, offset).is_some() || has_line())).then_some(offset)
    }

    /// Returns whether a box may be open at all: the document is in view, and its completion list is not open.
    fn can_show_information(&self) -> bool {
        self.visibility() == DocumentVisibility::Shown && !self.completion.is_open()
    }

    /// Returns whether a box can open for the pointer: the option about the symbol is on, or names have values now, which it is not about (VARIABLES-100).
    fn can_open_for_pointer(app: &App) -> bool {
        SettingsRegistry::get(app, &SHOW_ON_HOVER) || PointedValues::are_there(app)
    }

    /// Returns what is on the screen of the text.
    fn shown_view(&self) -> Option<ShownView> {
        let model = self.model()?;
        Some(ShownView { version: model.version(), scrolled: (self.scroll_top, self.scroll_left), zoom: model.zoom() })
    }

    /// Returns the name that `asked` is about: the answer's, once there is one.
    fn range_of_information(&self, asked: &AskedInformation) -> Range<ByteOffset> {
        let shown = self.information.shown.as_ref().map(|shown| &shown.range);
        shown.or_else(|| self.information.value.as_ref().map(|value| &value.range)).unwrap_or(&asked.name).clone()
    }

    /// Asks for `asked`, for the pointer once it has rested, and shows the answer: the value of the name when it has one, and else what it means.
    fn ask_for_information(&mut self, asked: AskedInformation, context: &mut Context<'_, Self>) {
        self.information.asked = Some(asked);
        self.information.task = Some(context.spawn(async move |view, task_context| {
            // A movement on the name only notes the time, so that many of them start no timers.
            loop {
                let left = view.update(task_context, |this, left_context| this.rest_left(left_context.background_executor().now()));
                match left {
                    Ok(Duration::ZERO) => break,
                    Ok(left) => task_context.background_executor().timer(left).await,
                    Err(_) => return,
                }
            }
            if Self::keep_value_shown(&view, task_context).await {
                return;
            }
            let asked_now = view.update(task_context, |this, asked_context| {
                if !this.is_symbol_wanted(asked_context) {
                    return None;
                }
                this.information.waits_for_diagnostics = true;
                this.show_diagnostics_in_box(asked_context);
                this.request_information()
            });
            let Ok(Some(request)) = asked_now else { return };
            let answer = request.await;
            let shown = view.update(task_context, |this, shown_context| this.show_information(answer, shown_context));
            if let Err(error) = shown {
                tracing::debug!(%error, "an editor closed before its symbol was described");
            }
        }));
    }

    /// Shows the value of what is asked about until it is out of date, and closes the box then. Returns whether there is one, which can turn out only while the
    /// box is open.
    async fn keep_value_shown(view: &WeakEntity<Self>, task_context: &mut AsyncApp) -> bool {
        let Ok(Some(text)) = view.update(task_context, |this, place_context| this.place_of_value(place_context)) else { return false };
        let position = text.position;
        let Some(value) = find_value(text, task_context).await else { return false };
        let shown = view.update(task_context, |this, shown_context| this.show_value(value, position, shown_context));
        let ending = if let Ok(Some(until)) = shown { until.await } else { ValueEnding::OutOfDate };
        if ending == ValueEnding::NoValue {
            return view.update(task_context, Self::withdraw_value).is_err();
        }
        if view.update(task_context, Self::close_information).is_err() {
            tracing::debug!("an editor closed before the value in it was out of date");
        }
        true
    }

    /// Returns what is asked about for its value, or `None` when only what the name means is wanted or there are no values now.
    fn place_of_value(&self, app: &App) -> Option<PointedText> {
        let asked = self.information.asked.as_ref()?;
        let requester = match asked.origin {
            Origin::Pointer { .. } => ValueRequester::Pointer,
            Origin::ValueCommand => ValueRequester::Command,
            Origin::Command => return None,
        };
        self.pointed_text(asked.position, requester, app)
    }

    /// Returns whether what the name means is to be shown now that it has no value.
    fn is_symbol_wanted(&self, app: &App) -> bool {
        self.information.asked.as_ref().is_some_and(|asked| match asked.origin {
            Origin::Pointer { .. } => SettingsRegistry::get(app, &SHOW_ON_HOVER),
            Origin::Command => true,
            Origin::ValueCommand => false,
        })
    }

    /// Returns how much longer the pointer has to rest at `now`.
    fn rest_left(&self, now: Instant) -> Duration {
        match self.information.asked.as_ref().map(|asked| asked.origin) {
            Some(Origin::Pointer { since, .. }) => REST_TIME.saturating_sub(now.saturating_duration_since(since)),
            Some(Origin::Command | Origin::ValueCommand) | None => Duration::ZERO,
        }
    }

    /// Sends the request, or returns `None` when the text is another one now.
    fn request_information(&mut self) -> Option<PendingInformation> {
        let (position, version) = self.information.asked.as_ref().map(|asked| (asked.position, asked.view.version))?;
        let snapshot = self.model()?.snapshot();
        if snapshot.version() != version {
            return None;
        }
        Some(self.language_document()?.describe_symbol(&snapshot, position))
    }

    /// Opens the box with `answer`, when it tells something about the name asked for (SYMINFO-004).
    fn show_information(&mut self, answer: Result<Option<SymbolInformation>, LanguageServiceError>, context: &mut Context<'_, Self>) {
        self.information.task = None;
        self.follow_information(context);
        let (Some(asked), Some(length)) = (&self.information.asked, self.model().map(|model| model.snapshot().length())) else { return };
        self.information.shown = match answer {
            Ok(information) => information.and_then(|found| useful(found, asked, length)),
            Err(error) => {
                tracing::debug!(%error, "a symbol was not described");
                None
            }
        };
        self.show_diagnostics_in_box(context);
        if self.information_to_show(context).is_some() {
            context.notify();
            return;
        }
        self.information.shown = None;
        if self.is_information_of_command() {
            self.information.asked = None;
        }
    }
}

/// Returns `information` without empty sections when it is about what `asked` names in a text that is `length` long and tells anything, or else `None`.
fn useful(mut information: SymbolInformation, asked: &AskedInformation, length: ByteOffset) -> Option<SymbolInformation> {
    let is_about_name = match asked.origin {
        Origin::Pointer { .. } => information.range.contains(&asked.position),
        Origin::Command | Origin::ValueCommand => is_at(information.range.clone(), asked.position),
    };
    if !is_about_name || information.range.end > length {
        tracing::warn!("a language service described another place than the one asked about");
        return None;
    }
    information.sections.retain(|section| section.parts.iter().any(|part| !part.text.is_empty()));
    (!information.sections.is_empty()).then_some(information)
}

/// Returns whether `position` is in `range` or directly behind it.
fn is_at(range: Range<ByteOffset>, position: ByteOffset) -> bool {
    range.start <= position && position <= range.end
}

/// Returns the range of the character behind `offset`, or `None` when that is a space, a line break or the end of the text.
fn text_at(snapshot: &TextSnapshot, offset: ByteOffset) -> Option<Range<ByteOffset>> {
    let character = snapshot.chars_after(offset).next().filter(|character| !character.is_whitespace())?;
    Some(offset..ByteOffset::new(offset.get().saturating_add(character.len_utf8())))
}
