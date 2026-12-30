//! The inheritance margin (specs/editor/inheritance-margin.md): the icons left of the line numbers, the requests behind them, the settings that control
//! them, and the commands that open and use their list.

use std::{
    collections::{BTreeMap, HashMap},
    mem,
    ops::Range,
    path::Path,
    rc::Rc,
    time::Duration,
};

use gpui::{
    AnyElement, App, AppContext as _, Context, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div, point, px, transparent_black,
};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_editor::DisplayRow;
use rustide_language::{GlobalImports, InheritanceMarginItem, LanguageServiceError, PendingInheritanceMargin};
use rustide_text::{ByteOffset, LineIndex, TextSnapshot, TextVersion};
use rustide_theme::LogicalPixels;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DocumentVisibility, LanguageKnowledge, PopupKeyboard, Setting, SettingsRegistry, TooltipView, icon_of_size,
    open_main_at_place, to_color,
};
use rustide_workspace::SourcePosition;
use serde_json::{Value, json};

use crate::{
    EditorView,
    completion_commands::PATH_PARAMETER,
    completion_list_view::kind_name,
    editor_commands::target_editor,
    editor_geometry::InheritanceMarginPlace,
    editor_painter::EditorPaint,
    inheritance_menu::{
        InheritanceMenu, InheritanceMenuEvent, InheritanceMenuRow, groups_of_item, line_icon, line_name, line_tooltip, menu_rows, relationship_name,
    },
};

/// Whether the margin and its icons are shown (INHERIT-040).
pub(crate) const SHOW_INHERITANCE_MARGIN: Setting<bool> = Setting {
    name: "editor.show-inheritance-margin",
    default: true,
    description: "Whether a margin left of the line numbers shows an icon on each declaration that takes part in an inheritance relationship. While it is off, nothing is asked for.",
};

/// Whether the icons are drawn in the indicator margin instead of a margin of their own (INHERIT-008, INHERIT-040).
pub(crate) const COMBINE_INHERITANCE_MARGIN_WITH_INDICATOR_MARGIN: Setting<bool> = Setting {
    name: "editor.combine-inheritance-margin-with-indicator-margin",
    default: false,
    description: "Whether the icons of the inheritance margin are drawn centered in the indicator margin, which removes the margin of their own.",
};

/// Whether the global imports in scope at the top of a file are listed too (INHERIT-022, INHERIT-040).
pub(crate) const INCLUDE_GLOBAL_IMPORTS_IN_INHERITANCE_MARGIN: Setting<bool> = Setting {
    name: "editor.include-global-imports-in-inheritance-margin",
    default: true,
    description: "Whether the inheritance margin lists the global imports in scope at the top of the file, on the line of its first using directive.",
};

/// Opens the list of an inheritance margin icon (INHERIT-042).
pub(crate) const OPEN_INHERITANCE_MENU: CommandId = CommandId::new("editor.open-inheritance-menu");

/// Goes to the place of an inheritance target (INHERIT-042).
pub(crate) const CHOOSE_INHERITANCE_TARGET: CommandId = CommandId::new("editor.choose-inheritance-target");

/// How long the text must stay still after an edit before the language host is asked again for what the margin shows (INHERIT-030) and for the unnecessary
/// code (SYNTAX-087).
pub(crate) const QUIET_TIME: Duration = Duration::from_millis(200);

/// The input of [`OPEN_INHERITANCE_MENU`].
const OPEN_MENU_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "line",
        description: "The line of the icon, counted from 1, as the state inheritanceMargin lists it.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "x",
        description: "The pointer's x in the window, in logical pixels; with y it is where the list's top left corner goes. Without x and y the list opens below the icon.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "y",
        description: "The pointer's y in the window, in logical pixels; given with x.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of [`CHOOSE_INHERITANCE_TARGET`].
const CHOOSE_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "path",
        description: "The path of the file the target is declared in, as the state inheritanceMargin lists it.",
        kind: ParameterKind::Path,
        is_required: true,
    },
    CommandParameter { name: "line", description: "The line of the target's declaration, counted from 1.", kind: ParameterKind::Text, is_required: true },
    CommandParameter {
        name: "column",
        description: "The column of the target's declaration, counted from 1 in UTF-16 code units.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The settings of the inheritance margin, as they are now (INHERIT-040).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MarginSettings {
    /// Whether the margin and its icons are shown.
    show: bool,
    /// Whether the icons go into the indicator margin.
    combine: bool,
    /// Whether the global imports in scope are listed.
    include_global_imports: bool,
}

impl MarginSettings {
    /// Returns the settings as the settings registry holds them.
    fn read(app: &App) -> Self {
        Self {
            show: SettingsRegistry::get(app, &SHOW_INHERITANCE_MARGIN),
            combine: SettingsRegistry::get(app, &COMBINE_INHERITANCE_MARGIN_WITH_INDICATOR_MARGIN),
            include_global_imports: SettingsRegistry::get(app, &INCLUDE_GLOBAL_IMPORTS_IN_INHERITANCE_MARGIN),
        }
    }

    /// Returns where the icons are drawn.
    const fn place(self) -> InheritanceMarginPlace {
        if !self.show {
            InheritanceMarginPlace::Hidden
        } else if self.combine {
            InheritanceMarginPlace::Combined
        } else {
            InheritanceMarginPlace::Separate
        }
    }
}

/// One request to the language host for the items in a range, and what the answer depends on (INHERIT-030, INHERIT-031).
#[derive(Debug, Clone)]
struct MarginRequest {
    /// The version of the text asked about.
    version: TextVersion,
    /// What the language services knew when it was asked.
    knowledge: u64,
    /// The range asked about.
    range: Range<ByteOffset>,
    /// Whether global imports were asked for.
    global_imports: GlobalImports,
}

/// The list that is open, its rows and where it was asked to open (INHERIT-010, INHERIT-041).
#[derive(Debug, Clone)]
pub(crate) struct OpenInheritanceMenu {
    /// The line of the icon that opened it.
    line: LineIndex,
    /// Where the pointer was when it was opened, or `None` to open below the icon.
    origin: Option<Point<Pixels>>,
    /// The rows, in order.
    rows: Vec<InheritanceMenuRow>,
    /// Whether it gets the keyboard, which an agent leaves where it is (INHERIT-043).
    keyboard: PopupKeyboard,
    /// Which opening this is.
    generation: u64,
}

/// The inheritance margin of an editor: its icons, the request behind them and the list open from them (INHERIT-030).
#[derive(Debug)]
pub(crate) struct InheritanceMargin {
    /// The settings the state below follows.
    settings: MarginSettings,
    /// The items in view and one screenful below it, for each pane of a split editor.
    items: Vec<InheritanceMarginItem>,
    /// The version of the text that the items, the covered ranges and the pending request belong to.
    version: Option<TextVersion>,
    /// The ranges of that text the host has answered, in order and without overlaps.
    covered: Vec<Range<ByteOffset>>,
    /// The request under way; dropping it cancels it.
    pending: Option<(MarginRequest, Task<()>)>,
    /// Waits for an edited text to stay still before the margin asks for it (INHERIT-030).
    settle: Option<Task<()>>,
    /// Whether the current text may be asked about: at once on opening, after the quiet time following an edit.
    is_settled: bool,
    /// What the language services knew when last heard about.
    knowledge: Option<u64>,
    /// The version and knowledge for which the host failed, so it is not asked again until either changes or the document is shown again.
    failed_for: Option<(TextVersion, u64)>,
    /// Whether the document is being shown again, so that the next new text is asked about at once.
    resume_immediately: bool,
    /// The list open from an icon, or `None` while none is open.
    menu: Option<OpenInheritanceMenu>,
    /// The number the next opening of the list gets.
    next_menu_generation: u64,
}

impl InheritanceMargin {
    /// Creates the margin of an editor as the settings say.
    pub(crate) fn new(app: &App) -> Self {
        Self {
            settings: MarginSettings::read(app),
            items: Vec::new(),
            version: None,
            covered: Vec::new(),
            pending: None,
            settle: None,
            is_settled: true,
            knowledge: None,
            failed_for: None,
            resume_immediately: false,
            menu: None,
            next_menu_generation: 0,
        }
    }

    /// Returns where the margin draws its icons.
    pub(crate) const fn place(&self) -> InheritanceMarginPlace {
        self.settings.place()
    }

    /// Returns the list that is open, if any.
    pub(crate) const fn menu(&self) -> Option<&OpenInheritanceMenu> {
        self.menu.as_ref()
    }

    /// Returns the items of `line`, in the order they came.
    fn items_on(&self, line: LineIndex) -> Vec<&InheritanceMarginItem> {
        self.items.iter().filter(|item| item.line == line && !item.targets.is_empty()).collect()
    }

    /// Follows a change of the margin's settings (INHERIT-014, INHERIT-040). Closes the list, drops what the old settings gathered when they decide what is
    /// asked for, and returns whether the margin has to be brought up to date.
    fn change_settings(&mut self, settings: MarginSettings) -> bool {
        if self.settings == settings {
            return false;
        }
        let previous = self.settings;
        self.settings = settings;
        self.menu = None;
        if !settings.show || settings.show != previous.show || settings.include_global_imports != previous.include_global_imports {
            self.items.clear();
            self.covered.clear();
            self.version = None;
            self.pending = None;
            self.settle = None;
            self.failed_for = None;
            self.is_settled = true;
        }
        true
    }

    /// Drops the list and the request under way because the document is not on screen any more.
    fn pause(&mut self) {
        self.pending = None;
        self.menu = None;
        self.settle = None;
        self.is_settled = true;
        self.failed_for = None;
        self.resume_immediately = true;
    }

    /// Notes that the document is shown again, so that a failure is tried again and new text is asked about at once (INHERIT-032).
    fn resume(&mut self) {
        self.failed_for = None;
        self.resume_immediately = true;
    }

    /// Closes the list. Returns whether one was open.
    pub(crate) fn close_menu(&mut self) -> bool {
        self.menu.take().is_some()
    }
}

/// Registers the settings and commands of the inheritance margin (INHERIT-040, INHERIT-042).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the settings or commands is already registered.
pub(crate) fn register_inheritance_margin(app: &mut App) -> Result<(), CommandError> {
    let duplicate = |name: &'static str| CommandError::DuplicateId { id: CommandId::new(name) };
    SettingsRegistry::register(app, &SHOW_INHERITANCE_MARGIN).map_err(duplicate)?;
    SettingsRegistry::register(app, &COMBINE_INHERITANCE_MARGIN_WITH_INDICATOR_MARGIN).map_err(duplicate)?;
    SettingsRegistry::register(app, &INCLUDE_GLOBAL_IMPORTS_IN_INHERITANCE_MARGIN).map_err(duplicate)?;
    let open = Command::new(OPEN_INHERITANCE_MENU, "Open Inheritance Margin List").with_parameters(OPEN_MENU_PARAMETERS);
    CommandDispatcher::set_enablement(app, OPEN_INHERITANCE_MENU, Rc::new(|enabled_app| target_editor(None, enabled_app).is_ok()));
    CommandDispatcher::register(app, open, Some(Rc::new(run_open_menu)))?;
    let choose = Command::new(CHOOSE_INHERITANCE_TARGET, "Go to Inheritance Target").with_parameters(CHOOSE_PARAMETERS);
    CommandDispatcher::register(app, choose, Some(Rc::new(run_choose_target)))?;
    Ok(())
}

/// Runs [`OPEN_INHERITANCE_MENU`] (INHERIT-042).
fn run_open_menu(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let line = positive_number(arguments, "line")?;
    let origin = pointer_origin(arguments)?;
    let editor = target_editor(arguments.get("path"), app)?;
    editor.update(app, |view, context| view.open_inheritance_menu(LineIndex::new(line.saturating_sub(1)), origin, context))
}

/// Runs [`CHOOSE_INHERITANCE_TARGET`] (INHERIT-013, INHERIT-042).
fn run_choose_target(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let path = arguments.get("path").ok_or_else(|| "The command needs the path of the target.".to_owned())?;
    let line = u32::try_from(positive_number(arguments, "line")?).map_err(|_| "line is too large.".to_owned())?;
    let column = u32::try_from(positive_number(arguments, "column")?).map_err(|_| "column is too large.".to_owned())?;
    let place = SourcePosition { line, column: Some(column) };
    open_main_at_place(Path::new(path), Some(place..place), app)
}

/// Returns the whole number from 1 that the argument `name` names, or why it is not one.
fn positive_number(arguments: &CommandArguments, name: &str) -> Result<usize, String> {
    let value = arguments.get(name).ok_or_else(|| format!("The command needs {name}."))?;
    match value.parse::<usize>() {
        Ok(number) if number > 0 => Ok(number),
        _ => Err(format!("{name} must be a whole number from 1, not \"{value}\".")),
    }
}

/// Returns the pointer position the arguments `x` and `y` name, or `None` when neither is given.
fn pointer_origin(arguments: &CommandArguments) -> Result<Option<Point<Pixels>>, String> {
    match (arguments.get("x"), arguments.get("y")) {
        (None, None) => Ok(None),
        (Some(x), Some(y)) => Ok(Some(point(px(coordinate("x", x)?), px(coordinate("y", y)?)))),
        (Some(_), None) | (None, Some(_)) => Err("x and y must be given together.".to_owned()),
    }
}

/// Returns the coordinate from `value`, or why it is not a finite number.
fn coordinate(name: &str, value: &str) -> Result<f32, String> {
    match value.parse::<f32>() {
        Ok(number) if number.is_finite() => Ok(number),
        _ => Err(format!("{name} must be a number in logical pixels, not \"{value}\".")),
    }
}

/// Returns the first part of `needed` that `covered` does not cover, or `None` when `covered` covers it all (INHERIT-030).
fn first_uncovered(covered: &[Range<ByteOffset>], needed: &Range<ByteOffset>) -> Option<Range<ByteOffset>> {
    let mut cursor = needed.start;
    for range in covered {
        if range.end <= cursor {
            continue;
        }
        if range.start >= needed.end {
            break;
        }
        if range.start > cursor {
            return Some(cursor..range.start.min(needed.end));
        }
        cursor = cursor.max(range.end.min(needed.end));
        if cursor >= needed.end {
            return None;
        }
    }
    (cursor < needed.end).then_some(cursor..needed.end)
}

/// Adds `added` to `covered`, which stays in order and without overlaps (INHERIT-030).
fn merge_covered(covered: &mut Vec<Range<ByteOffset>>, added: Range<ByteOffset>) {
    covered.push(added);
    covered.sort_by_key(|range| range.start.get());
    let mut merged: Vec<Range<ByteOffset>> = Vec::with_capacity(covered.len());
    for range in covered.drain(..) {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    *covered = merged;
}

impl EditorView {
    /// Follows changes of the margin's settings (INHERIT-014, INHERIT-040), while the returned subscription is kept.
    pub(crate) fn follow_inheritance_settings(context: &mut Context<'_, Self>) -> Subscription {
        context.observe_global::<SettingsRegistry>(|this, settings_context| {
            let settings = MarginSettings::read(settings_context);
            if this.inheritance.change_settings(settings) {
                this.refresh_inheritance(settings_context);
                settings_context.notify();
            }
        })
    }

    /// Drops the list and the request under way because the document is not on screen any more (INHERIT-030).
    pub(crate) fn pause_inheritance(&mut self) {
        self.inheritance.pause();
    }

    /// Drops everything that is known of the text, because it is that of another file now (FILECMD-049).
    pub(crate) fn forget_inheritance(&mut self) {
        self.inheritance.pause();
        self.inheritance.version = None;
    }

    /// Notes that the document is shown again, so that a failure is tried again and new text is asked about at once (INHERIT-032).
    pub(crate) fn resume_inheritance(&mut self) {
        self.inheritance.resume();
    }

    /// Asks the language host for the inheritance icons in view and in one screenful below it, for each pane of a split editor (SPLIT-015), as the settings,
    /// text, language knowledge and visibility allow (INHERIT-030, INHERIT-032). Cancels a request that is no longer needed and never asks for covered text
    /// twice.
    pub(crate) fn refresh_inheritance(&mut self, context: &mut Context<'_, Self>) {
        if self.visibility() != DocumentVisibility::Shown || !self.inheritance.settings.show {
            return;
        }
        let Some(model) = self.model() else { return };
        let snapshot = model.snapshot();
        let version = snapshot.version();
        let mut ranges: Vec<Range<ByteOffset>> = self.scrolled_views().map(|view| view.lines(&snapshot, view.page_rows)).collect();
        ranges.retain(|range| !range.is_empty());
        let knowledge = LanguageKnowledge::change_count(context);
        self.follow_inheritance_state(version, knowledge, context);
        if !self.inheritance.is_settled || self.inheritance.failed_for == Some((version, knowledge)) || !self.has_language_document() {
            return;
        }
        let global_imports = if self.inheritance.settings.include_global_imports { GlobalImports::Included } else { GlobalImports::LeftOut };
        let pending_is_needed = self.inheritance.pending.as_ref().is_some_and(|(pending, _)| {
            pending.version == version
                && pending.knowledge == knowledge
                && pending.global_imports == global_imports
                && ranges.iter().any(|range| pending.range.start < range.end && pending.range.end > range.start)
        });
        if pending_is_needed {
            return;
        }
        self.inheritance.pending = None;
        let Some(gap) = ranges.iter().find_map(|range| first_uncovered(&self.inheritance.covered, range)) else { return };
        let request = MarginRequest { version, knowledge, range: gap, global_imports };
        let asked = request.clone();
        let task = context.spawn(async move |view, task_context| {
            let pending = view.update(task_context, |this, _| this.request_inheritance_margin(&asked.range, asked.global_imports));
            let Ok(Some(pending)) = pending else { return };
            let answer = pending.await;
            if let Err(error) = view.update(task_context, |this, update_context| this.finish_inheritance_request(answer, asked, update_context)) {
                tracing::debug!(%error, "an editor closed before its inheritance margin was answered");
            }
        });
        self.inheritance.pending = Some((request, task));
    }

    /// Follows the text at `version` and what the language services know at `knowledge`: a new text drops what the old one gathered and waits for the text
    /// to stay still, a new knowledge drops the covered ranges and asks again at once, and a new failure is forgotten (INHERIT-030).
    fn follow_inheritance_state(&mut self, version: TextVersion, knowledge: u64, context: &mut Context<'_, Self>) {
        let resume_immediately = mem::take(&mut self.inheritance.resume_immediately);
        if self.inheritance.version != Some(version) {
            let is_immediate = self.inheritance.version.is_none() || resume_immediately;
            self.inheritance.version = Some(version);
            self.inheritance.items.clear();
            self.inheritance.covered.clear();
            self.inheritance.pending = None;
            self.inheritance.menu = None;
            self.inheritance.failed_for = None;
            self.inheritance.is_settled = is_immediate;
            self.inheritance.settle = None;
            if !is_immediate {
                self.schedule_inheritance_settle(version, context);
            }
        }
        if self.inheritance.knowledge != Some(knowledge) {
            self.inheritance.knowledge = Some(knowledge);
            if self.inheritance.version == Some(version) {
                self.inheritance.failed_for = None;
                self.inheritance.pending = None;
                self.inheritance.covered.clear();
                self.inheritance.settle = None;
                self.inheritance.is_settled = true;
            }
        }
    }

    /// Waits for the text at `version` to stay still for [`QUIET_TIME`], then asks for its icons (INHERIT-030).
    fn schedule_inheritance_settle(&mut self, version: TextVersion, context: &mut Context<'_, Self>) {
        let executor = context.background_executor().clone();
        self.inheritance.settle = Some(context.spawn(async move |view, task_context| {
            executor.timer(QUIET_TIME).await;
            let applied = view.update(task_context, |this, update_context| {
                if this.inheritance.version == Some(version) {
                    this.inheritance.settle = None;
                    this.inheritance.is_settled = true;
                    this.refresh_inheritance(update_context);
                }
            });
            if let Err(error) = applied {
                tracing::debug!(%error, "an editor closed before its inheritance margin was asked for");
            }
        }));
    }

    /// Asks the language document for the items in `range`, or returns `None` when the text or the language service is gone.
    fn request_inheritance_margin(&mut self, range: &Range<ByteOffset>, global_imports: GlobalImports) -> Option<PendingInheritanceMargin> {
        let snapshot = self.model()?.snapshot();
        Some(self.language_document()?.inheritance_margin(&snapshot, range.clone(), global_imports))
    }

    /// Takes the answer to the request `asked`, drops it when it is not for the current text or settings, and otherwise puts its items in place
    /// (INHERIT-030, INHERIT-032).
    fn finish_inheritance_request(
        &mut self,
        answer: Result<Vec<InheritanceMarginItem>, LanguageServiceError>,
        asked: MarginRequest,
        context: &mut Context<'_, Self>,
    ) {
        self.inheritance.pending = None;
        let Some(model) = self.model() else { return };
        let snapshot = model.snapshot();
        let global_imports = if self.inheritance.settings.include_global_imports { GlobalImports::Included } else { GlobalImports::LeftOut };
        let is_current = snapshot.version() == asked.version
            && self.inheritance.version == Some(asked.version)
            && self.inheritance.settings.show
            && global_imports == asked.global_imports;
        if !is_current {
            return;
        }
        match answer {
            Ok(items) => {
                let items = sanitize_inheritance_items(items, &snapshot, &asked.range);
                self.inheritance.items.retain(|item| !line_begins_in(&snapshot, item.line, &asked.range));
                self.inheritance.items.extend(items);
                self.inheritance.items.sort_by_key(|item| item.line.get());
                merge_covered(&mut self.inheritance.covered, asked.range);
                self.inheritance.failed_for = None;
                context.notify();
                self.refresh_inheritance(context);
            }
            Err(error) => {
                tracing::debug!(%error, "the inheritance margin of a document could not be found");
                self.inheritance.failed_for = Some((asked.version, asked.knowledge));
            }
        }
    }

    /// Opens the list of the icon on `line`, at `origin` in the window or below the icon when it is `None` (INHERIT-010, INHERIT-042).
    pub(crate) fn open_inheritance_menu(&mut self, line: LineIndex, origin: Option<Point<Pixels>>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let number = line.get().saturating_add(1);
        let Some(model) = self.model() else { return Err(format!("{} is not open.", self.file_path().display())) };
        if !self.inheritance.settings.show {
            return Err(format!("No inheritance icon is on line {number}."));
        }
        let snapshot = model.snapshot();
        let display = model.outlining().display_map();
        if line.get() >= snapshot.line_count() || display.is_hidden(line) {
            return Err(format!("No inheritance icon is on line {number}."));
        }
        let items = self.inheritance.items_on(line);
        if items.is_empty() {
            return Err(format!("No inheritance icon is on line {number}."));
        }
        let rows = menu_rows(&items);
        self.inheritance.next_menu_generation = self.inheritance.next_menu_generation.wrapping_add(1);
        let generation = self.inheritance.next_menu_generation;
        self.inheritance.menu = Some(OpenInheritanceMenu { line, origin, rows, keyboard: PopupKeyboard::now(context), generation });
        context.notify();
        Ok(())
    }

    /// Handles a click on the icon of `line`: focuses the editor and opens the list at the pointer (INHERIT-042).
    fn click_inheritance_icon(&mut self, line: LineIndex, event: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        context.stop_propagation();
        window.focus(&self.focus_handle, context);
        // A path names the editor of a document. An editor inside of something else, such as a comparison, has the keyboard since this press, which is where
        // the command looks without a path.
        let named = CommandArguments::default();
        let named = if self.embedding.is_inside() { named } else { named.with("path", self.file_path().to_string_lossy().into_owned()) };
        let line = line.get().saturating_add(1);
        let (x, y) = (event.position.x, event.position.y);
        // The command updates this editor, which is already being updated while its mouse listener runs, so it runs right after.
        context.defer(move |app| {
            let arguments = named.with("line", line.to_string()).with("x", f32::from(x).to_string()).with("y", f32::from(y).to_string());
            let outcome = CommandDispatcher::run(OPEN_INHERITANCE_MENU, &arguments, app);
            tracing::debug!(?outcome, "an inheritance icon was clicked");
        });
    }

    /// Follows what the list tells its editor: closes the list, and goes to the chosen target (INHERIT-013).
    fn inheritance_menu_event(&mut self, event: &InheritanceMenuEvent, context: &mut Context<'_, Self>) {
        self.inheritance.close_menu();
        if let InheritanceMenuEvent::Chosen(target) = event {
            let target = target.clone();
            // The command reads and updates editors, this one included, while the list's event is still being handled.
            context.defer(move |app| {
                let arguments =
                    CommandArguments::default().with("path", target.path).with("line", target.line.to_string()).with("column", target.column.to_string());
                let outcome = CommandDispatcher::run(CHOOSE_INHERITANCE_TARGET, &arguments, app);
                tracing::debug!(?outcome, "an inheritance target was chosen");
            });
        }
        context.notify();
    }

    /// Opens or closes the list's popup as the state says, and closes it when nothing is open any more (INHERIT-010, INHERIT-014).
    pub(crate) fn sync_inheritance_menu(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(menu) = self.inheritance.menu() else {
            if let Some((popup, _)) = self.inheritance_menu.take() {
                let focus = popup.read(context).focus().clone();
                if focus.handle().is_focused(window) {
                    window.defer(context, move |deferred_window, app| focus.give_back(deferred_window, app));
                }
            }
            return;
        };
        let (generation, rows, line, keyboard) = (menu.generation, menu.rows.clone(), menu.line, menu.keyboard);
        let Some(origin) = menu.origin.or_else(|| {
            let side = ActiveTheme::of(context).metrics.editor_inheritance_margin.get() * self.model().map_or(1.0, |model| model.zoom().factor());
            self.inheritance_icon_below(line, side)
        }) else {
            return;
        };
        if let Some((popup, _)) = &self.inheritance_menu {
            if popup.read(context).generation() != generation {
                let popup = popup.clone();
                window.defer(context, move |deferred_window, app| {
                    popup.update(app, |popup, popup_context| {
                        popup.reset(generation, rows, origin, popup_context);
                        if keyboard == PopupKeyboard::Taken {
                            deferred_window.focus(popup.focus().handle(), popup_context);
                        }
                    });
                });
            }
            return;
        }
        let view = context.entity().downgrade();
        window.defer(context, move |deferred_window, app| {
            let created = view.update(app, |editor, editor_context| {
                let is_same_opening = editor.inheritance.menu().is_some_and(|opened| opened.generation == generation);
                if !is_same_opening || editor.inheritance_menu.is_some() {
                    return;
                }
                if keyboard == PopupKeyboard::Taken {
                    deferred_window.focus(&editor.focus_handle, editor_context);
                }
                let behavior = (keyboard, Self::press_beside_menus(editor_context));
                let popup = editor_context.new(|popup_context| InheritanceMenu::new(generation, rows, origin, behavior, deferred_window, popup_context));
                let subscription = editor_context.subscribe(&popup, |this: &mut Self, _, event: &InheritanceMenuEvent, event_context| {
                    this.inheritance_menu_event(event, event_context);
                });
                editor.inheritance_menu = Some((popup, subscription));
                editor_context.notify();
            });
            if let Err(error) = created {
                tracing::debug!(%error, "an editor closed before its inheritance margin list opened");
            }
        });
    }

    /// Returns where the list opens below the icon on `line`: at the icon's left edge and at its bottom (INHERIT-042).
    fn inheritance_icon_below(&self, line: LineIndex, side: f32) -> Option<Point<Pixels>> {
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let display = model.outlining().display_map();
        if line.get() >= model.snapshot().line_count() || display.is_hidden(line) {
            return None;
        }
        let row = display.row_of_line(line);
        let top = bounds.origin.y + px(self.y_of_row(&geometry, row));
        let left = bounds.origin.x + px(geometry.inheritance_icon_left(side));
        let bottom = top + px(f32::midpoint(geometry.line_height, side));
        Some(point(left, bottom))
    }

    /// Returns the icons in the text area, over the text canvas: one box for each line in view that begins a declaration with relationships, or global
    /// imports (INHERIT-002, INHERIT-006, INHERIT-007, INHERIT-008).
    pub(crate) fn render_inheritance_icons(
        &self,
        paint: &EditorPaint,
        theme: &rustide_theme::Theme,
        window: &Window,
        context: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        if !self.inheritance.settings.show || self.inheritance.items.is_empty() {
            return Vec::new();
        }
        let mut by_line: HashMap<usize, Vec<&InheritanceMarginItem>> = HashMap::new();
        for item in &self.inheritance.items {
            if !item.targets.is_empty() {
                by_line.entry(item.line.get()).or_default().push(item);
            }
        }
        let metrics = &theme.metrics;
        let colors = &theme.colors;
        let geometry = paint.geometry;
        let box_side = metrics.editor_inheritance_margin.get() * geometry.scale;
        let icon_side = metrics.icon_size.get() * geometry.scale;
        let border_width = metrics.editor_inheritance_border.get() * geometry.scale;
        let left = geometry.inheritance_icon_left(box_side);
        paint
            .frame
            .rows
            .iter()
            .filter_map(|row| {
                let line = row.number.checked_sub(1)?;
                let items = by_line.get(&line)?;
                let line_index = LineIndex::new(line);
                let icon = line_icon(items);
                let tooltip = line_tooltip(items);
                let is_open = self.inheritance.menu.as_ref().is_some_and(|menu| menu.line == line_index);
                let top = row.top + (geometry.line_height - box_side) / 2.0;
                let selector = format!("editor-inheritance-icon-{}", row.number);
                let mut element = div()
                    .id(("editor-inheritance-icon", row.number))
                    .debug_selector(move || selector)
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(box_side))
                    .h(px(box_side))
                    .flex()
                    .items_center()
                    .justify_center()
                    .border(px(border_width))
                    .border_color(transparent_black())
                    .tooltip(TooltipView::builder(tooltip))
                    .child(icon_of_size(icon, LogicalPixels::new(icon_side), window))
                    .on_mouse_down(
                        MouseButton::Left,
                        context.listener(move |this: &mut Self, event: &MouseDownEvent, event_window: &mut Window, event_context: &mut Context<'_, Self>| {
                            this.click_inheritance_icon(line_index, event, event_window, event_context);
                        }),
                    );
                if is_open {
                    element = element.bg(to_color(colors.menu_fill)).border_color(to_color(colors.menu_border));
                } else {
                    let (fill, border) = (to_color(colors.menu_fill), to_color(colors.menu_border));
                    element = element.hover(move |style| style.bg(fill).border_color(border));
                }
                Some(element.into_any_element())
            })
            .collect()
    }

    /// Returns the icons in view for automation (INHERIT-041).
    pub(crate) fn inheritance_state(&self) -> Vec<Value> {
        let Some(model) = self.model() else { return Vec::new() };
        if !self.inheritance.settings.show {
            return Vec::new();
        }
        let snapshot = model.snapshot();
        let display = model.outlining().display_map();
        let row_count = display.row_count().max(1);
        let top = self.row_at_top().get().min(row_count - 1);
        let last = top.saturating_add(self.rows_below_top()).min(row_count - 1);
        let first_line = display.line_of_row(DisplayRow::new(top));
        let last_line = display.line_of_row(DisplayRow::new(last));
        let mut by_line: BTreeMap<usize, Vec<&InheritanceMarginItem>> = BTreeMap::new();
        for item in &self.inheritance.items {
            if item.targets.is_empty() || item.line < first_line || item.line > last_line || display.is_hidden(item.line) {
                continue;
            }
            if snapshot.line_start(item.line).is_none() {
                continue;
            }
            by_line.entry(item.line.get()).or_default().push(item);
        }
        by_line
            .into_iter()
            .map(|(line, items)| {
                let groups: Vec<Value> = items
                    .iter()
                    .flat_map(|item| groups_of_item(item))
                    .map(|(relationship, title, targets)| {
                        let targets: Vec<Value> = targets
                            .into_iter()
                            .map(|target| {
                                let place = target.place.as_ref();
                                json!({
                                    "name": target.name,
                                    "kind": kind_name(target.kind),
                                    "path": place.map(|place| place.path.to_string_lossy().into_owned()),
                                    "line": place.map(|place| u32::try_from(place.line.get().saturating_add(1)).unwrap_or(u32::MAX)),
                                    "column": place.map(|place| place.column.get().saturating_add(1)),
                                    "isNavigable": place.is_some(),
                                })
                            })
                            .collect();
                        json!({ "relationship": relationship_name(relationship), "title": title, "targets": targets })
                    })
                    .collect();
                json!({
                    "line": line.saturating_add(1),
                    "icon": line_icon(&items),
                    "name": line_name(&items),
                    "groups": groups,
                })
            })
            .collect()
    }

    /// Returns the list open from an icon for automation, or `null` (INHERIT-041).
    pub(crate) fn inheritance_menu_state(&self) -> Value {
        let Some(menu) = self.inheritance.menu() else { return Value::Null };
        let rows: Vec<Value> = menu
            .rows
            .iter()
            .map(|row| {
                json!({
                    "kind": row.kind.name(),
                    "text": row.text,
                    "icon": row.icon,
                    "isEnabled": row.is_enabled(),
                })
            })
            .collect();
        json!({ "line": menu.line.get().saturating_add(1), "rows": rows })
    }
}

/// Returns the items from the host that can be shown, in `range`: those whose line exists, whose targets are not empty and whose line begins inside `range`
/// (INHERIT-031).
fn sanitize_inheritance_items(items: Vec<InheritanceMarginItem>, snapshot: &TextSnapshot, range: &Range<ByteOffset>) -> Vec<InheritanceMarginItem> {
    items
        .into_iter()
        .filter(|item| {
            !item.targets.is_empty() && item.line.get() < snapshot.line_count() && snapshot.line_start(item.line).is_some_and(|start| starts_in(start, range))
        })
        .collect()
}

/// Returns whether the offset `start` lies in `range`.
fn starts_in(start: ByteOffset, range: &Range<ByteOffset>) -> bool {
    start >= range.start && start < range.end
}

/// Returns whether `line` begins inside `range`.
fn line_begins_in(snapshot: &TextSnapshot, line: LineIndex, range: &Range<ByteOffset>) -> bool {
    snapshot.line_start(line).is_some_and(|start| starts_in(start, range))
}

#[cfg(test)]
#[path = "../tests/unit/inheritance_margin.rs"]
mod tests;
