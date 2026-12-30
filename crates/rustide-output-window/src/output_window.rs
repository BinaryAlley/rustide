//! The [`OutputWindow`] type and its registration (specs/build/output-window.md).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, ElementInputHandler, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Pixels, Point, Render, SharedString, Styled as _, Subscription, Task, Window, canvas, div, point, px,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_text::TextVersion;
use rustide_user_interface::{
    ActiveTheme, COPY_OUTPUT, CaretBlink, CommandDispatcher, DefaultPlace, DockingService, GO_TO_MESSAGE, GroupPlace, ListScrollBar, MenuChoice, MenuPopup,
    MenuPopupEvent, OUTPUT_KEY_CONTEXT, OutputPlace, OutputReading, OutputService, RegistrationError, SELECT_ALL_OUTPUT, SELECT_OUTPUT, SettingsRegistry,
    SurfaceCorner, SurfaceMarks, TextGeometry, TextKey, TextSurfaceFocus, TextSurfaceHandle, ToolWindowEntry, ToolWindowId, ToolWindowNavigation,
    ToolWindowText, ToolbarButtonBounds, TypingReceiver, VisibleRows, is_context_menu_key, menu_rows_state, register_tool_window, text_key, to_count,
    tool_window, tool_window_toolbar, toolbar_state,
};
use rustide_workspace::OutputSnapshot;
use serde_json::{Value, json};

use crate::{
    line_color::COLORS_LINES,
    output_surface::WaitingRange,
    output_toolbar::toolbar_items,
    searchable_text::SearchableText,
    window_commands::{context_menu, placeholder_commands, show_command},
};

/// The Output window's tool window identifier.
pub const OUTPUT_WINDOW: ToolWindowId = ToolWindowId::new("output");

/// Where the Output window's tab stands below the documents: after that of the Error List (BUILDBASE-002).
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(300));

/// The rows of the Edit menu that act on the text while the window is in use (MENUBAR-030).
const EDIT_COMMANDS: &[(CommandId, CommandId)] = &[(CommandId::new("edit.copy"), COPY_OUTPUT), (CommandId::new("edit.select-all"), SELECT_ALL_OUTPUT)];

/// The Output window: the toolbar, and the text of the chosen output. The outputs, and how the user reads each of them, belong to the [`OutputService`], so the
/// window only draws that and turns the mouse and the keys into changes of it.
#[derive(Debug)]
pub struct OutputWindow {
    /// The outputs.
    pub(crate) service: Entity<OutputService>,
    /// The focus handle of the whole window.
    pub(crate) focus_handle: FocusHandle,
    /// Where the rows and columns were drawn last.
    pub(crate) geometry: Option<TextGeometry>,
    /// Whether the pointer drags the end of the selection.
    pub(crate) is_selecting: bool,
    /// The scroll bar that scrolls through the lines.
    pub(crate) vertical_bar: ListScrollBar,
    /// The scroll bar that scrolls along them.
    pub(crate) horizontal_bar: ListScrollBar,
    /// The part of a column that the wheel has turned and that is not scrolled yet.
    pub(crate) wheel_columns: f32,
    /// How often a button of the pointer was pressed in the text.
    pub(crate) click_count: u64,
    /// The blinking of the caret.
    pub(crate) caret_blink: CaretBlink,
    /// Where a context menu was asked for by a right-click or a key. It is opened at the next render, once the press has given the window the focus.
    pub(crate) pending_context_menu: Option<Point<Pixels>>,
    /// The open context menu and the subscription to its events.
    context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// The open list of outputs and the subscription to its events.
    source_list: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where the box with the outputs was drawn last.
    source_box: ToolbarButtonBounds,
    /// Whether the lines have colors, as the setting says now.
    colors_lines: bool,
    /// The name of the chosen output.
    pub(crate) chosen: Option<&'static str>,
    /// How the user reads it now.
    pub(crate) reading: OutputReading,
    /// Whether the text had the focus when it was drawn last.
    pub(crate) has_focus: bool,
    /// The text that features search, while somebody could.
    pub(crate) searchable: Option<SearchableText>,
    /// The version of the last such text that is gone.
    pub(crate) last_version: TextVersion,
    /// Works out what that text becomes, while it does not have the lines that the output has.
    pub(crate) following: Option<Task<()>>,
    /// What features have put on the text.
    pub(crate) marks: SurfaceMarks,
    /// The upper right corner, with the box that a feature puts there.
    pub(crate) corner: SurfaceCorner,
    /// What gets the typed text, while a feature wants it. Without one nothing happens, since nobody types into an output.
    pub(crate) typing_receiver: Option<Entity<TypingReceiver>>,
    /// What gets the focus with the next drawing.
    pub(crate) wanted_focus: Option<TextSurfaceFocus>,
    /// The range to show once the text or the box was drawn.
    pub(crate) waiting_range: Option<WaitingRange>,
    /// The subscriptions to the outputs, the settings and the theme.
    _subscriptions: Vec<Subscription>,
}

impl OutputWindow {
    /// Creates the window, and registers its setting, the commands of its toolbar and context menu that the outputs themselves do not have, and what it adds to
    /// the state `output.text`. It is shown once it is registered with [`Self::register_tool_window`].
    ///
    /// # Errors
    ///
    /// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
    pub fn create(app: &mut App) -> Result<Entity<Self>, RegistrationError> {
        SettingsRegistry::register(app, &COLORS_LINES).map_err(|name| RegistrationError::DuplicateSetting { name })?;
        for command in placeholder_commands() {
            CommandDispatcher::register(app, command, None)?;
        }
        let service = OutputService::global(app);
        let window = app.new(|context| Self::new(service.clone(), context));
        let shown = window.downgrade();
        let state_reader = Rc::new(move |reader_app: &App| shown.upgrade().map_or_else(|| json!({}), |view| view.read(reader_app).state(reader_app)));
        service.update(app, |outputs, _| outputs.set_window_state(state_reader));
        Ok(window)
    }

    /// Adds `window` to the tool windows of `docking`, with View > Output, which shows it, its place in the navigation history and its part of the Edit menu.
    ///
    /// # Errors
    ///
    /// Returns a [`RegistrationError`] when it was added before.
    pub fn register_tool_window(window: &Entity<Self>, docking: &Entity<DockingService>, app: &mut App) -> Result<(), RegistrationError> {
        let entry = ToolWindowEntry::new("Output", window, app);
        let service = window.read(app).service.clone();
        let (asked, read) = (service.clone(), window.downgrade());
        let text = ToolWindowText::new(TextSurfaceHandle::new(window), move |reader_app| service.read(reader_app).chosen_name().map(SharedString::new_static))
            .with_needs(move |item, reader_app| {
                let outputs = asked.read(reader_app);
                item.map_or_else(|| outputs.chosen_name(), output_of_item).map_or_default(|name| outputs.needs_of(name))
            })
            .with_files(move |reader_app| read.upgrade()?.read(reader_app).line_files());
        let registered = tool_window(entry, PLACE).with_navigation(navigation(window)).with_edit_commands(EDIT_COMMANDS).with_text(text);
        register_tool_window(app, docking, OUTPUT_WINDOW, registered, show_command())?;
        Ok(())
    }

    /// Creates the window that shows the outputs of `service`.
    fn new(service: Entity<OutputService>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = vec![
            context.observe(&service, |this, _, observer_context| {
                this.take_over_reading(observer_context);
                this.follow_output(observer_context);
                observer_context.notify();
            }),
            context.observe_global::<ActiveTheme>(|_, observer_context| observer_context.notify()),
            context.observe_global::<SettingsRegistry>(|this, observer_context| {
                let colors_lines = SettingsRegistry::get(observer_context, &COLORS_LINES);
                if this.colors_lines != colors_lines {
                    this.colors_lines = colors_lines;
                    observer_context.notify();
                }
            }),
        ];
        let (chosen, reading) = (service.read(context).chosen_name(), service.read(context).chosen_text().1);
        Self {
            service,
            focus_handle: context.focus_handle(),
            geometry: None,
            is_selecting: false,
            vertical_bar: ListScrollBar::default(),
            horizontal_bar: ListScrollBar::horizontal(),
            wheel_columns: 0.0,
            click_count: 0,
            caret_blink: CaretBlink::default(),
            pending_context_menu: None,
            context_menu: None,
            source_list: None,
            source_box: ToolbarButtonBounds::default(),
            colors_lines: SettingsRegistry::get(context, &COLORS_LINES),
            chosen,
            reading,
            has_focus: false,
            searchable: None,
            last_version: TextVersion::default(),
            following: None,
            marks: SurfaceMarks::default(),
            corner: SurfaceCorner::default(),
            typing_receiver: None,
            wanted_focus: None,
            waiting_range: None,
            _subscriptions: subscriptions,
        }
    }

    /// Changes how the user reads the chosen output, and shows the caret at once.
    pub(crate) fn change_reading(&mut self, context: &mut Context<'_, Self>, change: impl FnOnce(&mut OutputReading, &OutputSnapshot)) {
        self.service.update(context, |service, service_context| service.change_reading(change, service_context));
        self.take_over_reading(context);
        self.caret_blink.restart(|this| &mut this.caret_blink, context);
    }

    /// Takes over which output is chosen and how the user reads it, which the window and others change.
    fn take_over_reading(&mut self, app: &App) {
        let service = self.service.read(app);
        self.chosen = service.chosen_name();
        self.reading = service.chosen_text().1;
    }

    /// Handles a key pressed in the window, but not in a control of its toolbar.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.focus_handle.is_focused(window) {
            return;
        }
        if is_context_menu_key(&event.keystroke) {
            self.change_reading(context, |reading, snapshot| reading.reveal(reading.caret(snapshot), snapshot));
            let (snapshot, reading) = self.service.read(context).chosen_text();
            self.pending_context_menu = Some(self.geometry.map_or_else(Point::default, |geometry| geometry.menu_place(&reading, &snapshot)));
            context.notify();
            context.stop_propagation();
            return;
        }
        match text_key(&event.keystroke, self.visible_rows(context)) {
            Some(TextKey::Move { movement, extends }) => self.change_reading(context, |reading, snapshot| reading.move_caret(movement, extends, snapshot)),
            Some(TextKey::Scroll(rows)) => self.change_reading(context, |reading, snapshot| reading.scroll_by(f64::from(rows), 0, snapshot)),
            Some(TextKey::Open) => {
                if CommandDispatcher::is_enabled(context, GO_TO_MESSAGE) {
                    Self::open_place(context);
                }
            }
            None => return,
        }
        context.stop_propagation();
    }

    /// Returns which rows can be seen whole.
    fn visible_rows(&self, context: &Context<'_, Self>) -> VisibleRows {
        let (snapshot, reading) = self.service.read(context).chosen_text();
        let scroll = reading.scroll(&snapshot);
        let cut_count = usize::from(scroll.hidden_part > 0.0);
        let rows = self.geometry.map_or(1.0, |geometry| geometry.viewport().rows);
        let count = to_count((rows + scroll.hidden_part).floor()).saturating_sub(cut_count).max(1);
        VisibleRows { first: scroll.line.saturating_add(cut_count), count }
    }

    /// Opens the context menu at `position` in the window (OUTPUT-031).
    fn open_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let popup = context.new(|popup_context| MenuPopup::new(context_menu(), position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.context_menu = None;
                popup_context.notify();
            }
        });
        self.context_menu = Some((popup, subscription));
    }

    /// Opens the list of outputs below its box (OUTPUT-010).
    fn open_source_list(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let service = self.service.read(context);
        let chosen_name = service.chosen_name();
        let choice = |name: &'static str| MenuChoice {
            label: name.into(),
            is_checked: Some(name) == chosen_name,
            command: SELECT_OUTPUT,
            arguments: CommandArguments::default().with("name", name),
        };
        let choices = service.listed_names().into_iter().map(choice).collect();
        let origin = self.source_box.get().map_or_else(Point::default, |bounds| point(bounds.left() + px(1.0), bounds.bottom() - px(1.0)));
        let popup = context.new(|popup_context| MenuPopup::with_choices(choices, origin, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.source_list = None;
                popup_context.notify();
            }
        });
        self.source_list = Some((popup, subscription));
        context.notify();
    }

    /// Returns what only the window knows of what a person sees (OUTPUT-062).
    fn state(&self, app: &App) -> Value {
        let items = toolbar_items(self.service.read(app).chosen_name(), &ActiveTheme::of(app).metrics, ToolbarButtonBounds::default(), |_, _| {});
        json!({
            "toolbar": toolbar_state(&items, app),
            "contextMenu": menu_rows_state(&context_menu(), app),
            "isContextMenuOpen": self.context_menu.is_some(),
        })
    }
}

impl Focusable for OutputWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for OutputWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some(position) = self.pending_context_menu.take() {
            self.open_context_menu(position, window, context);
        }
        self.has_focus = self.focus_handle.is_focused(window);
        self.caret_blink.follow_focus(self.has_focus, |this| &mut this.caret_blink, context);
        self.follow_output(context);
        self.take_wanted_focus(window, context);
        let (view, opening) = (context.entity(), context.weak_entity());
        let open_list = move |click_window: &mut Window, click_app: &mut App| {
            if let Some(opened) = opening.upgrade() {
                opened.update(click_app, |this, click_context| this.open_source_list(click_window, click_context));
            }
        };
        let items = toolbar_items(self.service.read(context).chosen_name(), &ActiveTheme::of(context).metrics, Rc::clone(&self.source_box), open_list);
        let (typing_receiver, typed_in) = (self.typing_receiver.clone(), self.focus_handle.clone());
        // What is visible depends on the size of the text area, which is known once the window is laid out.
        let text = canvas(
            move |bounds, text_window, app| {
                let mut drawn = view.update(app, |this, text_context| this.render_text(bounds, text_window, text_context));
                drawn.prepaint_as_root(bounds.origin, bounds.size.into(), text_window, app);
                drawn
            },
            move |bounds, mut drawn, text_window, app| {
                if let Some(receiver) = typing_receiver {
                    text_window.handle_input(&typed_in, ElementInputHandler::new(bounds, receiver), app);
                }
                drawn.paint(text_window, app);
            },
        );
        // The shortcuts of the window are for its text. In the box over it the same keys belong to what is typed there.
        let key_context = if self.has_focus { self.corner.key_context(OUTPUT_KEY_CONTEXT) } else { SharedString::default() };
        div()
            .id("output-window")
            .key_context(key_context.as_str())
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .child(tool_window_toolbar(items, context).debug_selector(|| "output-toolbar".to_owned()))
            .child(text.flex_1().min_h_0().w_full())
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()))
            .children(self.source_list.as_ref().map(|(popup, _)| popup.clone()))
    }
}

/// Returns how `window` takes part in the navigation history: with the line of the caret (BUILDBASE-005).
fn navigation(window: &Entity<OutputWindow>) -> ToolWindowNavigation {
    let (selected, selecting) = (window.clone(), window.clone());
    ToolWindowNavigation {
        selected_item: Rc::new(move |reader_app| {
            let service = selected.read(reader_app).service.read(reader_app);
            let (snapshot, reading) = service.chosen_text();
            let number = snapshot.number_of(reading.caret(&snapshot).line);
            service.chosen_name().filter(|_| snapshot.line_count() > 0).map(|name| format!("{}/{number}/{name}", snapshot.emptied_count()))
        }),
        select_item: Rc::new(move |item, select_app| {
            let mut parts = item.splitn(3, '/');
            let mut next_number = || parts.next().and_then(|text| text.parse().ok());
            let (Some(emptied_count), Some(number)) = (next_number(), next_number()) else { return Err(format!("{item} is not a line of an output")) };
            let service = selecting.read(select_app).service.clone();
            return_to_line(&service, parts.next().unwrap_or_default(), (emptied_count, number), select_app);
            Ok(())
        }),
    }
}

/// Returns the name of the output that `item` is in, which [`navigation`] has told.
fn output_of_item(item: &str) -> Option<&str> {
    item.splitn(3, '/').nth(2)
}

/// Shows the output `name` of `service` again with the caret on the line with a number, as it was when the output had been emptied so many times. When the
/// output or the line is gone, the window stays as it is, and so does a caret that is on the line already.
fn return_to_line(service: &Entity<OutputService>, name: &str, (emptied_count, number): (u64, u64), app: &mut App) {
    if service.read(app).chosen_name() != Some(name) {
        let outcome = CommandDispatcher::run(SELECT_OUTPUT, &CommandArguments::default().with("name", name), app);
        if outcome != CommandOutcome::Completed {
            return;
        }
    }
    let (shown, shown_reading) = service.read(app).chosen_text();
    let Some(line) = shown.index_of(number).filter(|_| shown.emptied_count() == emptied_count) else { return };
    if shown_reading.caret(&shown).line == line {
        return;
    }
    let place = OutputPlace { line, offset: 0 };
    service.update(app, |outputs, context| {
        outputs.change_reading(
            |reading, snapshot| {
                reading.place_caret(place, false, snapshot);
                reading.reveal(place, snapshot);
            },
            context,
        );
    });
}
