//! Peek Definition (specs/editor/peek-definition.md): the commands, the request, the definitions peeked at so far, the strip with their dots, the setting
//! and the state. It is built on the embedded editor of the text editor (PEEK-018).

use std::{borrow::Cow, path::PathBuf, rc::Rc};

use gpui::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use rustide_commands::{
    AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOrigin, CommandParameter, MenuCommandRow, MenuItem, ParameterKind,
};
use rustide_editor::EditorModel;
use rustide_language::{LanguageServiceError, SymbolLocation, SymbolLocations, SymbolRelation};
use rustide_text::{ByteOffset, LineIndex, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, AgentConnections, CommandDispatcher, FileAccess, SAVE_RESULT_NOTE, Setting, SettingsRegistry, StatusMessage, TooltipView, copy_to_clipboard,
    main_document_well, menu_rows_state, open_at_place, open_document, save_document, text_width, to_color,
};
use rustide_workspace::SourcePosition;
use serde_json::{Value, json};

use crate::{
    AGENT_OPERATION_NOTE, ComparisonDocument, EditorView, EmbeddedResize,
    comparison_access::after_look,
    completion_commands::PATH_PARAMETERS,
    editor_commands::{KEY_CONTEXT, document_editor, target_editor},
    editor_view::report,
    embedded_editor::{EmbeddedEditor, EmbeddedStrip},
    embedded_tab::{EmbeddedTabButton, embedded_strip_row, embedded_tab},
    peek_difference::promote_comparison,
    selection_count::with_selection_count,
    split_editor::{EditorSplit, SplitPane},
};

/// Peek Definition (PEEK-001).
pub(crate) const PEEK_DEFINITION: CommandId = CommandId::new("edit.peek-definition");
/// Shows the definition peeked at before the current one (PEEK-010).
const PEEK_PREVIOUS: CommandId = CommandId::new("editor.peek-previous");
/// Shows the definition peeked at after the current one (PEEK-010).
const PEEK_NEXT: CommandId = CommandId::new("editor.peek-next");
/// Shows the definition with a number: a click on its dot (PEEK-010).
const PEEK_SHOW: CommandId = CommandId::new("editor.peek-show");
/// Opens the file of the current definition as a document (PEEK-011).
const PEEK_PROMOTE: CommandId = CommandId::new("editor.peek-promote");
/// Makes the peek view higher or lower, as dragging its bottom or its top edge does (PEEK-027).
const PEEK_SET_HEIGHT: CommandId = CommandId::new("editor.peek-set-height");
/// Closes the peek view (PEEK-012).
const PEEK_CLOSE: CommandId = CommandId::new("editor.peek-close");
/// Moves the keyboard between the peek view and the document (PEEK-013).
const PEEK_SWITCH_FOCUS: CommandId = CommandId::new("editor.peek-switch-focus");

/// Saves the document that has the file of the current definition open (PEEK-028).
const PEEK_SAVE: CommandId = CommandId::new("editor.peek-save");
/// Copies the path of the file of the current definition (PEEK-028).
const PEEK_COPY_FULL_PATH: CommandId = CommandId::new("editor.peek-copy-full-path");
/// Opens the folder of the file of the current definition; it does nothing yet (PEEK-028).
const PEEK_OPEN_CONTAINING_FOLDER: CommandId = CommandId::new("editor.peek-open-containing-folder");

/// Where Esc closes the peek view, and Ctrl+S saves the file that it shows: in the text of the editor inside it, whose key context has the editor's word and
/// that of embedded editors (PEEK-012).
const CLOSE_KEY_CONTEXT: &str = "Editor && EmbeddedEditor";

/// Where Esc closes a peek view of any kind: that, and a comparison whose text cannot be shown.
const VIEW_KEY_CONTEXT: &str = "(Editor && EmbeddedEditor) || PeekedComparison";

/// Where the key of [`PEEK_PROMOTE`] is bound: in every text, and in such a comparison.
const PROMOTE_KEY_CONTEXT: &str = "Editor || PeekedComparison";

/// What the command that saves the file of the peek view is called while there is no such file.
const SAVE_LABEL: &str = "Save Peeked File";

/// The input of `editor.peek-show`.
const SHOW_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "index",
    description: "The number of a definition among the entries that the state peekDefinition lists, counted from 1.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of `editor.peek-set-height`.
const HEIGHT_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "rows",
    description: "How high the peek view gets: a whole number of rows of the document, as rows in the state peekDefinition. Beyond what is possible, the nearest height is taken.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// Whether the click that goes to a definition peeks at it instead (PEEK-014).
pub(crate) const OPEN_DEFINITION_IN_PEEK_VIEW: Setting<bool> = Setting {
    name: "editor.open-definition-in-peek-view",
    default: false,
    description: "Whether clicking a name while holding the modifier key shows its definition in a peek view between the lines, in place of going there.",
};

/// What the status bar says when the language service finds no definition and names no symbol (PEEK-003).
const NO_DEFINITION: &str = "No definition found in source.";

/// What a command answers that needs a peek view when the active document has none.
const NO_PEEK_VIEW: &str = "No peek view is open in the active document.";

/// The definitions peeked at from a document, one after the other, and which of them its peek view shows (PEEK-010).
pub(crate) struct PeekSession {
    /// The definitions, in the order in which they were peeked at.
    entries: Vec<PeekEntry>,
    /// Which one is shown, counted from 0.
    current: usize,
    /// How high the view is with its strip, in pixels, which the user can change (PEEK-027).
    height: f32,
}

/// A definition that was peeked at.
struct PeekEntry {
    /// The name of the symbol, as the language service gave it.
    symbol: String,
    /// Where the definition is.
    location: SymbolLocation,
    /// The editor that shows it, which keeps its caret and scroll position while another entry is shown.
    editor: Entity<EditorView>,
}

/// What Peek Definition asked the language service about.
#[derive(Debug, Clone, Copy)]
struct PeekQuestion {
    /// The version of the text that the question is about.
    version: TextVersion,
    /// The line of the place that was asked about, which the view opens below.
    line: LineIndex,
    /// The pane of a split editor that had the focus; `None` in an editor of one pane.
    pane: Option<SplitPane>,
    /// Who asked.
    origin: CommandOrigin,
}

/// What the strip above the peek view shows (PEEK-009, PEEK-010).
struct PeekStrip {
    /// The tooltip of the dot of each entry.
    dots: Vec<SharedString>,
    /// Which entry is shown, counted from 0.
    current: usize,
    /// The file name on the tab.
    file: SharedString,
    /// The full path, which is the tab's tooltip.
    path: SharedString,
}

/// Registers the commands, their shortcuts and the setting of Peek Definition (PEEK-001, PEEK-014).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when a command or the setting is already registered.
pub(crate) fn register_peek_definition(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &OPEN_DEFINITION_IN_PEEK_VIEW).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })?;
    let peek = Command::new(PEEK_DEFINITION, "Peek Definition")
        .with_shortcut("Alt+F12")
        .with_shortcut_context(KEY_CONTEXT)
        .with_parameters(PATH_PARAMETERS)
        .with_icon("peek-definition");
    CommandDispatcher::set_enablement(
        app,
        PEEK_DEFINITION,
        Rc::new(|enabled_app| target_editor(None, enabled_app).is_ok_and(|editor| editor.read(enabled_app).model().is_some())),
    );
    let run_peek = Rc::new(|arguments: &CommandArguments, run_app: &mut App| {
        let editor = target_editor(arguments.get("path"), run_app)?;
        let access = FileAccess::now(run_app);
        run_app.update_entity(&editor, |view, context| view.start_peek(access, context))
    });
    CommandDispatcher::register(app, peek, Some(run_peek))?;
    register_on_view(
        app,
        Command::new(PEEK_PREVIOUS, "Previous Peeked Definition").with_shortcut("Ctrl+Alt+-").with_shortcut_context(KEY_CONTEXT),
        |view| view.peek.as_ref().is_some_and(|session| session.current > 0),
        |view, _, context| view.show_peek_entry_beside(false, context),
    )?;
    register_on_view(
        app,
        Command::new(PEEK_NEXT, "Next Peeked Definition").with_shortcut("Ctrl+Alt+=").with_shortcut_context(KEY_CONTEXT),
        |view| view.peek.as_ref().is_some_and(|session| session.current.saturating_add(1) < session.entries.len()),
        |view, _, context| view.show_peek_entry_beside(true, context),
    )?;
    register_on_view(
        app,
        Command::new(PEEK_SHOW, "Show Peeked Definition").with_parameters(SHOW_PARAMETERS),
        |view| view.peek.is_some(),
        |view, arguments, context| {
            let text = arguments.get("index").ok_or_else(|| "The argument index is missing.".to_owned())?;
            let number: usize = text.parse().map_err(|_| format!("The index must be a whole number from 1 on, not {text}."))?;
            view.show_peek_entry(number.wrapping_sub(1), context)
        },
    )?;
    register_promote(app)?;
    register_tab_menu(app)?;
    register_set_height(app)?;
    register_on_view(
        app,
        Command::new(PEEK_CLOSE, "Close Peek View").with_shortcut("Esc").with_shortcut_context(VIEW_KEY_CONTEXT),
        EditorView::has_peek_view,
        |view, _, context| view.close_peek(context),
    )?;
    // Shift+Esc closes a tool window elsewhere; in the editor it belongs to the peek view while there is one.
    register_on_view(
        app,
        Command::new(PEEK_SWITCH_FOCUS, "Switch Between Peek View and Document").with_shortcut("Shift+Esc").with_preferred_context(KEY_CONTEXT),
        EditorView::has_peek_view,
        |view, _, context| {
            view.set_keyboard_inside(!view.has_keyboard_inside(), context);
            Ok(())
        },
    )
}

/// Registers the command that promotes the peek view (PEEK-011). The file opens while the command runs, and not later, so that it opens on behalf of
/// whoever runs the command; the view closes only when the file did open.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the command is already registered.
fn register_promote(app: &mut App) -> Result<(), CommandError> {
    let promote = after_look(
        comparison_in_view,
        |_, _| Ok(()),
        |_, run_app| {
            let host = peek_host(run_app)?;
            if let Some(comparison) = host.read(run_app).peeked_comparison() {
                return promote_comparison(&host, &comparison, run_app);
            }
            let (path, place) = host.read(run_app).promoted_place(run_app)?;
            let documents = main_document_well(run_app).ok_or_else(|| "No document well is open.".to_owned())?;
            open_at_place(&documents, &path, Some(place..place), run_app)?;
            run_app.update_entity(&host, EditorView::close_promoted)
        },
    );
    enable_with_view(app, PEEK_PROMOTE, EditorView::has_peek_view);
    CommandDispatcher::register_maybe_starting(
        app,
        Command::new(PEEK_PROMOTE, "Promote Peek View to Document")
            .with_shortcut("Ctrl+Alt+Home")
            .with_shortcut_context(PROMOTE_KEY_CONTEXT)
            .with_icon("keep-tab-open")
            .with_result_note(AGENT_OPERATION_NOTE),
        promote,
    )
}

/// Registers the commands of the menu of the file's tab that nothing else has (PEEK-028).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands is already registered.
fn register_tab_menu(app: &mut App) -> Result<(), CommandError> {
    CommandDispatcher::set_label(
        app,
        PEEK_SAVE,
        Rc::new(|label_app| peeked_file(label_app).map_or_else(|_| SAVE_LABEL.into(), |location| format!("Save {}", file_name(&location)).into())),
    );
    CommandDispatcher::set_enablement(
        app,
        PEEK_SAVE,
        Rc::new(|enabled_app| peeked_file(enabled_app).is_ok_and(|location| open_document(enabled_app, &location.path).is_some())),
    );
    let save = Rc::new(|_: &CommandArguments, run_app: &mut App| {
        let location = peeked_file(run_app)?;
        save_document(&location.path, run_app)
    });
    let save_command = Command::new(PEEK_SAVE, SAVE_LABEL)
        .with_shortcut("Ctrl+S")
        .with_shortcut_context(CLOSE_KEY_CONTEXT)
        .with_icon("save")
        .with_result_note(SAVE_RESULT_NOTE);
    CommandDispatcher::register_maybe_starting(app, save_command, save)?;
    enable_with_view(app, PEEK_COPY_FULL_PATH, |view| view.peek.is_some());
    let copy = Rc::new(|_: &CommandArguments, run_app: &mut App| {
        let text = peeked_file(run_app)?.path.display().to_string();
        copy_to_clipboard(ClipboardItem::new_string(text.clone()), run_app);
        StatusMessage::set(run_app, format!("Copied {text}"));
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(PEEK_COPY_FULL_PATH, "Copy Full Path").with_icon("copy"), Some(copy))?;
    CommandDispatcher::register_placeholder(app, Command::new(PEEK_OPEN_CONTAINING_FOLDER, "Open Containing Folder").with_agent_access(AgentAccess::UNDECIDED))
}

/// Returns the rows of the menu of the file's tab (PEEK-028).
fn peek_tab_menu() -> Vec<MenuItem> {
    let keep_open = MenuCommandRow { label: Some("Keep Tab Open"), ..MenuCommandRow::new(PEEK_PROMOTE) };
    vec![MenuItem::Command(PEEK_SAVE), MenuItem::Command(PEEK_COPY_FULL_PATH), MenuItem::Command(PEEK_OPEN_CONTAINING_FOLDER), MenuItem::CommandRow(keep_open)]
}

/// Registers the command that sets the height of the peek view, which a drag of an edge runs too (PEEK-027).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the command is already registered.
fn register_set_height(app: &mut App) -> Result<(), CommandError> {
    register_checked_on_view(
        app,
        Command::new(PEEK_SET_HEIGHT, "Set Height of Peek View").with_parameters(HEIGHT_PARAMETERS),
        EditorView::has_peek_view,
        |arguments| wanted_rows(arguments.get("rows")).map(drop),
        |view, arguments, context| view.set_peek_rows(arguments.get("rows"), context),
    )
}

/// Returns the number that `rows` gives as the height of the peek view.
///
/// # Errors
///
/// Returns that it is missing or no whole number.
fn wanted_rows(rows: Option<&str>) -> Result<usize, String> {
    let text = rows.ok_or_else(|| "The argument rows is missing.".to_owned())?;
    text.parse().map_err(|_| format!("The height must be a whole number of rows, such as 20, not \"{text}\"."))
}

/// Registers `command` as [`register_checked_on_view`] does, for a command whose arguments are not looked at before it runs.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the command is already registered.
fn register_on_view(
    app: &mut App,
    command: Command,
    is_enabled: fn(&EditorView) -> bool,
    run: fn(&mut EditorView, &CommandArguments, &mut Context<'_, EditorView>) -> Result<(), String>,
) -> Result<(), CommandError> {
    register_checked_on_view(app, command, is_enabled, |_| Ok(()), run)
}

/// Registers `command`, which runs `run` on the editor of the active document while that has a peek view for which `is_enabled` holds. For an agent that
/// uses the comparison in it, `check` says at once what is wrong with the arguments ([`after_look`]).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the command is already registered.
fn register_checked_on_view(
    app: &mut App,
    command: Command,
    is_enabled: fn(&EditorView) -> bool,
    check: fn(&CommandArguments) -> Result<(), String>,
    run: fn(&mut EditorView, &CommandArguments, &mut Context<'_, EditorView>) -> Result<(), String>,
) -> Result<(), CommandError> {
    enable_with_view(app, command.id, is_enabled);
    let handler = after_look(
        comparison_in_view,
        move |arguments, _| check(arguments),
        move |arguments, run_app| {
            let host = peek_host(run_app)?;
            run_app.update_entity(&host, |view, context| {
                if !view.has_peek_view() {
                    return Err(NO_PEEK_VIEW.to_owned());
                }
                run(view, arguments, context)
            })
        },
    );
    CommandDispatcher::register_maybe_starting(app, command.with_result_note(AGENT_OPERATION_NOTE), handler)
}

/// Makes the command `id` enabled while the active document has a peek view and `is_enabled` holds. Whoever may not read the comparison in it is told so before
/// anything else is looked at (COMPARE-105).
fn enable_with_view(app: &mut App, id: CommandId, is_enabled: fn(&EditorView) -> bool) {
    let check = |checked_app: &App| {
        let comparison = comparison_in_view(checked_app);
        comparison.map_or(Ok(()), |shown| shown.read(checked_app).check_open_to_asker(checked_app))
    };
    CommandDispatcher::set_run_check(app, id, Rc::new(check));
    let is_ready = move |enabled_app: &App| check(enabled_app).is_ok() && peek_host(enabled_app).is_ok_and(|host| is_enabled(host.read(enabled_app)));
    CommandDispatcher::set_enablement(app, id, Rc::new(is_ready));
}

/// Returns the comparison in the peek view that the commands act on, if one is in it.
fn comparison_in_view(app: &App) -> Option<Entity<ComparisonDocument>> {
    peek_host(app).ok()?.read(app).peeked_comparison()
}

/// Returns the editor whose peek view the commands act on, or why there is none: that of the active document, or the side of the comparison between its lines
/// that has the keyboard and a peek view of its own.
fn peek_host(app: &App) -> Result<Entity<EditorView>, String> {
    let document = document_editor(None, app)?;
    let side = document.read(app).comparison_with_keyboard().map(|comparison| {
        let shown = comparison.read(app);
        shown.editor(shown.keyboard_side()).clone()
    });
    Ok(side.filter(|editor| editor.read(app).has_peek_view()).unwrap_or(document))
}

/// Returns the place of the definition that the peek view of the active document shows.
///
/// # Errors
///
/// Returns that there is no such view.
fn peeked_file(app: &App) -> Result<SymbolLocation, String> {
    let host = peek_host(app)?;
    let session = host.read(app).peek.as_ref().ok_or_else(|| NO_PEEK_VIEW.to_owned())?;
    session.entries.get(session.current).map(|entry| entry.location.clone()).ok_or_else(|| NO_PEEK_VIEW.to_owned())
}

/// Opens the menu of the file's tab where `event` pressed it (PEEK-028).
fn open_tab_menu(event: &MouseDownEvent, window: &mut Window, app: &mut App) {
    let Ok(host) = peek_host(app) else { return };
    app.update_entity(&host, |_, context| EditorView::defer_open_context_menu(|_| peek_tab_menu(), event.position, window, context));
}

impl EditorView {
    /// Returns whether a definition or a comparison is shown between the lines.
    pub(crate) fn has_peek_view(&self) -> bool {
        self.peek.is_some() || self.peeked_comparison().is_some()
    }

    /// Asks the language service for the definition of the symbol at the caret, to peek at it. The file of the definition is read with `access`.
    ///
    /// # Errors
    ///
    /// Returns why no request could start: the file is not open, or its language has no service.
    pub(crate) fn start_peek(&mut self, access: FileAccess, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.model_mut()?;
        let position = self.model().map_or_default(|model| model.selection().head);
        self.start_peek_at(position, access, context)
    }

    /// Asks the language service for the definition of the symbol at `position`, to peek at it, replacing the requests that this editor has under way: the
    /// one of Peek Definition and the one of Go To Definition, Go To Base or Go To Implementation (PEEK-003, GODEF-005). What other editors ask stays.
    ///
    /// # Errors
    ///
    /// Returns why no request could start: the file is not open, or its language has no service.
    pub(crate) fn start_peek_at(&mut self, position: ByteOffset, access: FileAccess, context: &mut Context<'_, Self>) -> Result<(), String> {
        let snapshot = self.model().map(EditorModel::snapshot).ok_or_else(|| format!("{} is still loading.", self.file_path().display()))?;
        let version = snapshot.version();
        let request = match self.language_document() {
            Some(document) => document.find_symbol_locations(&snapshot, position, SymbolRelation::Definition),
            None => return Err(format!("No language service finds symbols in {}.", self.file_path().display())),
        };
        let asked = PeekQuestion {
            version,
            line: snapshot.line_of(position),
            pane: self.split().map(EditorSplit::focused),
            origin: CommandDispatcher::origin(context),
        };
        let task = context.spawn(async move |view, task_context| {
            let answer = request.await;
            let resolved = view.update(task_context, |this, update_context| {
                this.peek_definition_task = None;
                this.finish_peek(asked, answer, access, update_context);
            });
            if let Err(error) = resolved {
                tracing::debug!(%error, "an editor closed before the definition to peek at arrived");
            }
        });
        self.symbol_navigation_task = None;
        self.peek_definition_task = Some(task);
        Ok(())
    }

    /// Takes `answer` to what was `asked`. An answer for another text is dropped, and so is one for an AI agent whose connection has ended (PEEK-003). The
    /// first place is shown in the peek view, or the status bar says why nothing is (PEEK-015, PEEK-019).
    fn finish_peek(&mut self, asked: PeekQuestion, answer: Result<SymbolLocations, LanguageServiceError>, access: FileAccess, context: &mut Context<'_, Self>) {
        if self.model().is_none_or(|model| model.version() != asked.version) || AgentConnections::has_ended(context, asked.origin) {
            return;
        }
        match answer {
            Ok(SymbolLocations { symbol, locations }) => match locations.into_iter().next() {
                Some(location) => {
                    // An editor inside a peek view adds to the definitions of the document it is in. Later, because that document reads the editors
                    // embedded in it, and this one is being changed right now.
                    let inside_of = self.embedding.host();
                    let host = inside_of.clone().unwrap_or_else(|| context.entity());
                    let from_document = inside_of.is_none().then_some(asked);
                    context.defer(move |app| {
                        host.update(app, |view, host_context| view.add_peek_entry(symbol, location, from_document, access, host_context));
                    });
                }
                None if symbol.is_empty() => self.report_symbol_answer(NO_DEFINITION.to_owned(), context),
                None => {
                    let message = format!("The definition of '{symbol}' is not in source. Peeking at definitions from metadata is not supported yet.");
                    self.report_symbol_answer(message, context);
                }
            },
            Err(LanguageServiceError::Outdated) => {}
            Err(error) => self.report_symbol_answer(format!("Peek Definition failed: {error}"), context),
        }
    }

    /// Shows the definition of `symbol` at `location` in the peek view. With `from_document`, the definition was peeked at from this document's own text:
    /// the view opens below the line that was asked about, with this definition alone, in the pane that asked (PEEK-023). Without it, the definition was
    /// peeked at from inside the view: it becomes the entry after the current one, and those that stood there are dropped (PEEK-002, PEEK-010).
    fn add_peek_entry(
        &mut self,
        symbol: String,
        location: SymbolLocation,
        from_document: Option<PeekQuestion>,
        access: FileAccess,
        context: &mut Context<'_, Self>,
    ) {
        let place = SourcePosition { line: location.start_line, column: Some(location.start_column) };
        let kept = if from_document.is_none() { self.peek.take().zip(self.embedded_place()) } else { None };
        let Some(line) = from_document.map(|asked| asked.line).or_else(|| kept.as_ref().map(|(_, (line, _))| *line)) else { return };
        let editor = self.open_embedded(location.path.clone(), place, access, context);
        let entry = PeekEntry { symbol, location, editor };
        let session = match kept {
            Some((mut session, _)) => {
                session.entries.truncate(session.current.saturating_add(1));
                session.entries.push(entry);
                session.current = session.entries.len().saturating_sub(1);
                session
            }
            None => PeekSession { entries: vec![entry], current: 0, height: ActiveTheme::of(context).metrics.peek_view_height.get() },
        };
        self.peek = Some(session);
        match from_document.map(|asked| asked.pane) {
            // The pane that asked gets the focus back, and the view with it.
            Some(Some(pane)) => self.focus_pane(pane, context),
            // The editor was one pane then: the view opens in the pane that has the focus now.
            Some(None) => {}
            // A definition that was peeked at from inside stays in the pane of the view (PEEK-020).
            None => self.focus_embedded_pane(context),
        }
        if let Err(message) = self.show_current_peek(line, context) {
            self.peek = None;
            report(context, message);
        }
    }

    /// Embeds the editor of the current entry below `line`, under the strip that shows the entries as they are now.
    ///
    /// # Errors
    ///
    /// Returns why nothing is shown: there is no entry, or the text of this document is not open.
    fn show_current_peek(&mut self, line: LineIndex, context: &mut Context<'_, Self>) -> Result<(), String> {
        let theme = ActiveTheme::of(context);
        let session = self.peek.as_ref().ok_or_else(|| NO_PEEK_VIEW.to_owned())?;
        let entry = session.entries.get(session.current).ok_or_else(|| NO_PEEK_VIEW.to_owned())?;
        let shown = Rc::new(PeekStrip {
            dots: session.entries.iter().map(|each| format!("{} ({})", file_name(&each.location), each.location.path.display()).into()).collect(),
            current: session.current,
            file: file_name(&entry.location).into(),
            path: entry.location.path.display().to_string().into(),
        });
        let strip = EmbeddedStrip {
            height: theme.metrics.peek_strip_height.get(),
            render: Rc::new(move |window: &mut Window, app: &mut App| render_strip(&shown, window, app)),
        };
        let embedded = EmbeddedEditor { editor: entry.editor.clone(), line, height: session.height, strip: Some(strip) };
        self.embed(embedded, context)?;
        self.set_embedded_resize(resize_by_command());
        Ok(())
    }

    /// Makes the peek view as many rows high as `rows` says, or as near to that as its limits let it (PEEK-027).
    ///
    /// # Errors
    ///
    /// Returns why nothing changes: `rows` is missing or no whole number, or the text of this document is not open.
    fn set_peek_rows(&mut self, rows: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.set_embedded_rows(wanted_rows(rows)?, context)?;
        if let Some((session, height)) = self.peek.as_mut().zip(self.embedding.height()) {
            session.height = height;
        }
        Ok(())
    }

    /// Shows the entry numbered `index`, counted from 0, in the peek view (PEEK-010).
    ///
    /// # Errors
    ///
    /// Returns why nothing changes: no peek view is open, or it has no such entry.
    fn show_peek_entry(&mut self, index: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        let count = self.peek.as_ref().map_or(0, |session| session.entries.len());
        let (line, _) = self.embedded_place().ok_or_else(|| NO_PEEK_VIEW.to_owned())?;
        let session = self.peek.as_mut().filter(|_| index < count).ok_or_else(|| format!("The peek view has {count} definitions, counted from 1."))?;
        session.current = index;
        // The view stays in its pane, which gets the focus as the view gets the keyboard (PEEK-022).
        self.focus_embedded_pane(context);
        self.show_current_peek(line, context)
    }

    /// Shows the entry after the current one, or before it (PEEK-010).
    ///
    /// # Errors
    ///
    /// Returns why nothing changes: no peek view is open, or the current entry is the last one on that side.
    fn show_peek_entry_beside(&mut self, is_next: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        let current = self.peek.as_ref().map_or(0, |session| session.current);
        let index = if is_next { current.checked_add(1) } else { current.checked_sub(1) };
        let index = index.ok_or_else(|| "The peek view shows the first definition that was peeked at.".to_owned())?;
        self.show_peek_entry(index, context).map_err(|_| "The peek view shows the last definition that was peeked at.".to_owned())
    }

    /// Returns the file of the entry that the peek view shows, with the place of the caret of the editor inside, for the document that the file is opened
    /// as (PEEK-011).
    ///
    /// # Errors
    ///
    /// Returns that no peek view is open.
    fn promoted_place(&self, app: &App) -> Result<(PathBuf, SourcePosition), String> {
        let session = self.peek.as_ref().ok_or_else(|| NO_PEEK_VIEW.to_owned())?;
        let entry = session.entries.get(session.current).ok_or_else(|| NO_PEEK_VIEW.to_owned())?;
        let of_name = SourcePosition { line: entry.location.start_line, column: Some(entry.location.start_column) };
        Ok((entry.location.path.clone(), entry.editor.read(app).caret_place().unwrap_or(of_name)))
    }

    /// Closes the peek view whose file was opened as a document. The keyboard stays with that document (PEEK-011).
    ///
    /// # Errors
    ///
    /// Returns that no peek view is open.
    fn close_promoted(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.set_keyboard_inside(false, context);
        self.close_peek(context)
    }

    /// Closes the peek view with all its entries, whose requests end with their editors (PEEK-012).
    ///
    /// # Errors
    ///
    /// Returns that no peek view is open.
    fn close_peek(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.peek.take().is_some() {
            self.remove_embedded(context);
        } else if self.peeked_comparison().is_some() {
            self.close_peeked_comparison(context);
        } else {
            return Err(NO_PEEK_VIEW.to_owned());
        }
        Ok(())
    }

    /// Forgets the peek view, whose room something else took (PEEK-018).
    pub(crate) fn forget_peek(&mut self) {
        self.peek = None;
    }

    /// Returns where the caret is, as a line counted from 1 and a column in UTF-16 code units counted from 1.
    fn caret_place(&self) -> Option<SourcePosition> {
        let model = self.model()?;
        let (snapshot, head) = (model.snapshot(), model.selection().head);
        let line = snapshot.line_of(head);
        let column = snapshot.utf16_of(head).saturating_sub(snapshot.utf16_of(snapshot.line_start(line)?));
        let number = |index: usize| u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX);
        Some(SourcePosition { line: number(line.get()), column: Some(number(column)) })
    }

    /// Returns whether the click that goes to a definition peeks at it instead, as the setting says (PEEK-014).
    pub(crate) fn peeks_on_click(app: &App) -> bool {
        SettingsRegistry::get(app, &OPEN_DEFINITION_IN_PEEK_VIEW)
    }

    /// Returns `state` with the peek view of the document added: the definitions (PEEK-016), and the comparison (COMPARE-101).
    pub(crate) fn with_peek_view(&self, mut state: Value, app: &App) -> Value {
        if let Some(fields) = state.as_object_mut() {
            fields.insert("peekDifference".to_owned(), self.peeked_comparison_state(app).unwrap_or(Value::Null));
            fields.insert("peekDefinition".to_owned(), self.peek_state(app).unwrap_or(Value::Null));
        }
        state
    }

    /// Returns what automation shows about the peek view, or `None` without one.
    fn peek_state(&self, app: &App) -> Option<Value> {
        let session = self.peek.as_ref()?;
        let (line, rows) = self.embedded_place()?;
        let entries: Vec<Value> = session
            .entries
            .iter()
            .map(|entry| {
                json!({
                    "path": entry.location.path.display().to_string(),
                    "file": file_name(&entry.location),
                    "symbol": entry.symbol,
                    "line": entry.location.start_line,
                    "column": entry.location.start_column,
                    "endLine": entry.location.end_line,
                    "endColumn": entry.location.end_column,
                })
            })
            .collect();
        Some(json!({
            "line": line.get().saturating_add(1),
            "rows": rows,
            "hasKeyboard": self.has_keyboard_inside(),
            "pane": self.embedded_pane().map(SplitPane::name),
            "current": session.current.saturating_add(1),
            "entries": entries,
            "tabMenu": menu_rows_state(&peek_tab_menu(), app),
            "editor": session.entries.get(session.current).map(|entry| entry.editor.read(app).inside_state(app)),
        }))
    }

    /// Returns what automation shows about this editor as the one inside a peek view: what is to see there, as a document's state does. A file that the one
    /// who peeked may not read was never read, and the state says why (PEEK-016). Of a file in a closed folder at which a person peeks, an agent is told only
    /// the path and that the rest is withheld (MCPOPTIONS-054).
    fn inside_state(&self, app: &App) -> Value {
        let path = self.file_path().display().to_string();
        if self.model().is_some()
            && let Err(withheld) = FileAccess::now(app).check_text(self.file_path(), self.path_destination())
        {
            return json!({ "path": path, "withheld": withheld });
        }
        let Some(model) = self.model() else {
            return match self.load_error() {
                Some(error) => json!({ "path": path, "status": "failed", "error": error }),
                None => json!({ "path": path, "status": "loading" }),
            };
        };
        let (snapshot, display) = (model.snapshot(), model.outlining().display_map());
        let visible: Vec<Cow<'_, str>> = self.lines_in_sight(model).into_iter().filter_map(|line| snapshot.line_text(line)).collect();
        let number = |line: LineIndex| line.get().saturating_add(1);
        let state = json!({
            "path": path,
            "status": "ready",
            "textFrom": if self.follows_document() { "document" } else { "file" },
            "isReadOnly": true,
            "version": model.version().get(),
            "zoomPercent": model.zoom().get(),
            "lineSpacing": self.line_spacing_state(),
            "indentation": model.settings().indentation.short_name(),
            "caret": { "line": number(model.caret_line()), "character": model.caret_character_column().saturating_add(1) },
            "selection": { "anchor": model.selection().anchor.get(), "head": model.selection().head.get() },
            "stickyLines": self.sticky_lines_state(),
            "firstVisibleLine": number(display.line_of_row(self.first_uncovered_row())),
            "matchingBrackets": self.matching_brackets_state(),
            "definitionLines": self.marked_block_lines().map(|(first, last)| json!([number(first), number(last)])),
            "visibleText": visible.join("\n"),
        });
        self.with_coding_conventions(self.with_invisible_characters(with_selection_count(state, Some(model))))
    }
}

/// Returns the file name of the place `location`.
fn file_name(location: &SymbolLocation) -> String {
    location.path.file_name().map_or_else(|| location.path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

/// Returns what a drag of an edge of a peek view calls: it runs the command that sets the height.
pub(crate) fn resize_by_command() -> EmbeddedResize {
    Rc::new(|rows, app| run_in_strip(PEEK_SET_HEIGHT, &CommandArguments::default().with("rows", rows.to_string()), app))
}

/// Returns the buttons on the tab of every peek view, which promote and close it (PEEK-009).
pub(crate) fn peek_tab_buttons() -> [EmbeddedTabButton; 2] {
    let button = |name, icon, tooltip, command| {
        EmbeddedTabButton::new(name, icon, tooltip, move |click_app| run_in_strip(command, &CommandArguments::default(), click_app))
    };
    [button("peek-promote", "promote-to-document", "Promote to Document", PEEK_PROMOTE), button("peek-close", "close", "Close", PEEK_CLOSE)]
}

/// Runs the command `command` of a control in the strip, or of an edge.
pub(crate) fn run_in_strip(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "a control of the peek view was used");
}

/// Draws the strip above the peek view: the dots of the definitions peeked at so far, from two on, and at the right end the tab of the file with the buttons
/// that promote and close (PEEK-009, PEEK-010).
fn render_strip(shown: &PeekStrip, window: &mut Window, app: &mut App) -> AnyElement {
    let theme = ActiveTheme::of(app);
    let metrics = &theme.metrics;
    let tab_width = 2.0 * (metrics.peek_tab_text_inset.get() + metrics.embedded_editor_frame.get())
        + f32::from(text_width(window, &theme, &shown.file))
        + 2.0 * (metrics.peek_tab_button_gap.get() + metrics.icon_size.get());
    let dots = (shown.dots.len() > 1).then(|| render_dots(shown, tab_width, &theme));
    embedded_strip_row(&theme).children(dots).child(render_file_tab(shown, window, app)).into_any_element()
}

/// Draws the tab of the file in the strip: its name, the button that promotes and the button that closes (PEEK-009).
fn render_file_tab(shown: &PeekStrip, window: &Window, app: &App) -> AnyElement {
    embedded_tab("peek-file-tab", shown.file.clone(), peek_tab_buttons(), window, app)
        .tooltip(TooltipView::builder(shown.path.clone()))
        .on_mouse_down(MouseButton::Right, open_tab_menu)
        .into_any_element()
}

/// Draws the row of dots in the strip, one for each definition peeked at, with the current one filled (PEEK-010). The row ends at its measured place left
/// of the right edge, or a dot's width before the tab when the tab, which is `tab_width` wide, reaches further.
fn render_dots(shown: &PeekStrip, tab_width: f32, theme: &Theme) -> AnyElement {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let dot_size = metrics.peek_dot_size.get();
    let dot = |index: usize, tooltip: &SharedString| {
        let number = index.saturating_add(1);
        let shape = div().id(("peek-dot", index)).debug_selector(move || format!("peek-dot-{number}")).flex_none().size(px(dot_size)).rounded_full();
        let shape = if index == shown.current {
            shape.bg(to_color(colors.peek_current_dot))
        } else {
            shape.border(px(metrics.peek_dot_ring.get())).border_color(to_color(colors.peek_dot))
        };
        shape.tooltip(TooltipView::builder(tooltip.clone())).on_click(move |_, _, click_app| {
            run_in_strip(PEEK_SHOW, &CommandArguments::default().with("index", number.to_string()), click_app);
        })
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(metrics.peek_dot_gap.get()))
        .mr(px((metrics.peek_dots_right.get() - tab_width).max(dot_size)))
        .children(shown.dots.iter().enumerate().map(|(index, tooltip)| dot(index, tooltip)))
        .into_any_element()
}
