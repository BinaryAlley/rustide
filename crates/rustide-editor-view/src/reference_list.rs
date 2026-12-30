//! The list of references that a reference hint opens (REFHINT-050 to REFHINT-062): its commands, what the editor does for it, and its state.

use std::{mem, rc::Rc, sync::Arc};

use gpui::{App, AppContext as _, Context, Entity, Point, Window, point, px};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_editor::{EditorModel, ReferenceHint};
use rustide_text::{ByteOffset, LineIndex};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, CommandHandler, FileAccess, PopupKeyboard, RegistrationError, StatePart, StateRegistry};
use rustide_workspace::SourcePosition;
use serde_json::{Value, json};

use crate::{
    EditorView,
    completion_commands::PATH_PARAMETER,
    editor_commands::{KEY_CONTEXT, document_editor, target_editor},
    editor_geometry::to_float,
    left_reference_lists::LeftReferenceList,
    listed_declaration::{ListedDeclaration, offset_of_place, place_of_offset},
    reference_hint_button::{hint_font, hint_width},
    reference_list_box::{HintPlace, ReferenceListBox},
    symbol_results::SymbolResults,
    symbol_results_state::ToldResults,
    symbol_results_windows::{SymbolResultsWindows, not_available, show_window},
};

/// Opens the list of the references of a declaration (REFHINT-058, REFHINT-061).
pub(crate) const SHOW_REFERENCES: CommandId = CommandId::new("editor.show-references");
/// Moves the open list into a tool window (REFHINT-052).
pub(crate) const MOVE_TO_WINDOW: CommandId = CommandId::new("reference-list.move-to-window");
/// Closes the open list (REFHINT-056).
pub(crate) const CLOSE: CommandId = CommandId::new("reference-list.close");

/// The key of [`SHOW_REFERENCES`] (REFHINT-058).
pub(crate) const SHOW_REFERENCES_KEY: &str = "Alt+3";

/// The state of the open list (REFHINT-062).
const LIST_STATE: &str = "reference-list";

/// The input of [`SHOW_REFERENCES`].
const SHOW_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "line",
        description: "The line of a declaration with a reference hint, counted from 1, as referenceHints in the state of the document lists it; the declaration that the caret is in when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// Registers the commands of the list.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_reference_list(app: &mut App) -> Result<(), CommandError> {
    let show = Command::new(SHOW_REFERENCES, "Show References");
    let show = show.with_shortcut(SHOW_REFERENCES_KEY).with_shortcut_context(KEY_CONTEXT).with_parameters(SHOW_PARAMETERS);
    let run_show: CommandHandler = Rc::new(show_references);
    CommandDispatcher::register(app, show, Some(run_show))?;
    let run_move: CommandHandler = Rc::new(|_, run_app| move_to_window(run_app));
    CommandDispatcher::register(app, Command::new(MOVE_TO_WINDOW, "Show References in a Window").with_icon("undock-to-window"), Some(run_move))?;
    let run_close: CommandHandler = Rc::new(|_, run_app| {
        open_list(run_app)?;
        close_reference_list(run_app);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CLOSE, "Close List of References"), Some(run_close))?;
    for id in [MOVE_TO_WINDOW, CLOSE] {
        CommandDispatcher::set_enablement(app, id, Rc::new(|enabled_app| open_list(enabled_app).is_ok()));
    }
    Ok(())
}

/// Registers the state of the list.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when it is registered already.
pub(crate) fn register_reference_list_state(app: &mut App) -> Result<(), RegistrationError> {
    StateRegistry::register_long(
        app,
        LIST_STATE,
        "The list of references that a reference hint has opened over the text, or null while none is open: the path of the file and the line of the declaration, the title, whether the search still runs, whether there are more places than it told, the problem or the message in place of places, the definitions, the groups, one for each file with its path, its count and whether it is collapsed or selected, a part of all places as symbol-results.window has them, how many there are in all and the position of the first one given, and the place that was selected last. The commands symbol-results.select, open, toggle-group, collapse-all and refresh act on it while it is open. Its list is `locations`.",
        Rc::new(list_state),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}

/// Returns the open list with the editor that shows it.
fn open_list(app: &App) -> Result<(Entity<SymbolResults>, Entity<EditorView>), String> {
    let open = SymbolResultsWindows::global(app).and_then(|windows| windows.read(app).boxed());
    open.ok_or_else(|| "No list of references is open.".to_owned())
}

/// Lets the editor of the open list remember how it is now, for the next list of the same member (REFHINT-064).
fn keep_open_list(app: &mut App) {
    let Ok((results, editor)) = open_list(app) else { return };
    let shown = results.read(app);
    if let Some(listed) = shown.listed_now() {
        let left = shown.as_left();
        editor.update(app, |view, _| {
            let mut lists = mem::take(&mut view.left_reference_lists);
            let named = view.model().and_then(|model| Some((offset_of_place(&model.snapshot(), listed.place)?, model)));
            if let Some((name, model)) = named {
                lists.keep((name, model.version()), left, model);
            }
            view.left_reference_lists = lists;
        });
    }
}

/// Closes the open list, if there is one, which ends its search (REFHINT-055).
pub(crate) fn close_reference_list(app: &mut App) {
    keep_open_list(app);
    if let Ok((results, editor)) = open_list(app) {
        if let Some(windows) = SymbolResultsWindows::global(app) {
            windows.update(app, SymbolResultsWindows::close_box);
        }
        results.update(app, SymbolResults::stop_search);
        editor.update(app, |view, context| {
            view.reference_list = None;
            context.notify();
        });
    }
}

/// Runs [`SHOW_REFERENCES`]: opens the box at once and lets it fill (REFHINT-055).
///
/// # Errors
///
/// Returns why no list could open: the file is not open, there is no hint, or its number is not known.
fn show_references(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let editor = target_editor(arguments.get("path"), app)?;
    let line = match arguments.get("line") {
        Some(text) => {
            let number = text.parse::<usize>().ok().and_then(|number| number.checked_sub(1));
            Some(LineIndex::new(number.ok_or_else(|| format!("line {text} is not a line number"))?))
        }
        None => None,
    };
    let windows = SymbolResultsWindows::global(app).ok_or_else(not_available)?;
    let listed = editor.update(app, |view, context| view.declaration_to_list(line, context))?;
    close_reference_list(app);
    let left = editor.read(app).left_list_of(&listed);
    let results = windows.update(app, |shown, context| shown.open_box(&editor, context));
    if let Err(reason) = list_references_of(&results, listed, left.folded, app) {
        windows.update(app, SymbolResultsWindows::close_box);
        return Err(reason);
    }
    results.update(app, |shown, _| shown.choose_when_complete(left.chosen));
    let keyboard = PopupKeyboard::now(app);
    editor.update(app, |view, context| {
        view.reveal_listed_hint(&results, context);
        view.reference_list = Some((results, keyboard));
        context.notify();
    });
    Ok(())
}

/// Searches the uses of `listed` and shows them in `results`, with the files `folded` folded (REFHINT-055, REFHINT-060).
///
/// # Errors
///
/// Returns why no search could start: the file is not open any more, or its language has no service.
pub(crate) fn list_references_of(results: &Entity<SymbolResults>, listed: ListedDeclaration, folded: Vec<String>, app: &mut App) -> Result<(), String> {
    let path = listed.path.to_string_lossy().into_owned();
    let of_path = |reading_app: &App| document_editor(Some(&path), reading_app);
    let editor = listed.editor.upgrade().map_or_else(|| of_path(app), Ok);
    let editor = editor.map_err(|_| format!("{path} is not open, so its references cannot be searched. Open it first."))?;
    let search = editor.update(app, |view, context| {
        let position = view.model().and_then(|model| offset_of_place(&model.snapshot(), listed.place));
        view.search_references_at(position.ok_or_else(|| "The declaration is not there any more.".to_owned())?, context)
    })?;
    let listed = ListedDeclaration { editor: editor.downgrade(), ..listed };
    results.update(app, |shown, context| shown.start_list(search, listed, folded, context));
    Ok(())
}

/// Runs [`MOVE_TO_WINDOW`]: closes the box and shows its list in a window that keeps it (REFHINT-052).
///
/// # Errors
///
/// Returns that no list is open, or why no window can have it.
fn move_to_window(app: &mut App) -> Result<(), String> {
    let (boxed, _) = open_list(app)?;
    let windows = SymbolResultsWindows::global(app).ok_or_else(not_available)?;
    let shown = windows.update(app, SymbolResultsWindows::for_kept_list)?;
    // The window takes the list out of the box.
    keep_open_list(app);
    let running = boxed.read(app).listed_now().filter(|_| boxed.read(app).is_searching());
    if let Some(listed) = running {
        // The search under way tells the list in the box what it finds, so the window has one of its own.
        let folded = boxed.read(app).collapsed_ids();
        list_references_of(&shown, listed, folded, app)?;
    } else {
        shown.update(app, |kept, context| boxed.update(context, |source, source_context| kept.take_over(source, source_context)));
    }
    shown.update(app, |kept, _| kept.is_kept = true);
    close_reference_list(app);
    show_window(app, &shown, true)
}

/// Returns the state of the open list, with the places of `part`. An agent is told only of places in files that it may read (REFHINT-062).
fn list_state(app: &App, part: StatePart) -> Value {
    let Ok((set, _)) = open_list(app) else { return Value::Null };
    let results = set.read(app);
    let told = ToldResults::new(results, FileAccess::now(app));
    let Some(listed) = results.listed_now() else { return Value::Null };
    json!({
        "path": told.named(listed.path.to_string_lossy().into_owned(), app),
        "line": listed.place.line,
        "title": told.named(results.title(), app),
        "isSearching": told.is_searching(),
        "hasMore": results.has_more(),
        "problem": told.problem(app),
        "message": results.message(told.count()).map(|message| told.named(message, app)),
        "definitions": told.definitions(),
        "groups": told.groups(),
        "locations": told.locations(part),
        "locationCount": told.count(),
        "firstLocation": part.start(),
        "selectedRow": results.selected_location().and_then(|index| told.row_of_place(index)),
    })
}

impl EditorView {
    /// Returns how the list of the uses of `listed` was left when it was open here last (REFHINT-064).
    fn left_list_of(&self, listed: &ListedDeclaration) -> LeftReferenceList {
        let model = self.model();
        let name = model.and_then(|model| Some((offset_of_place(&model.snapshot(), listed.place)?, model)));
        name.and_then(|(start, model)| self.left_reference_lists.find(start, model)).cloned().unwrap_or_default()
    }

    /// Lets the hint of the declaration whose name begins at `place` say that there are `count` references, when it only knew that there are more than it said
    /// (REFHINT-055).
    pub(crate) fn complete_hint(&mut self, place: SourcePosition, count: usize, context: &mut Context<'_, Self>) {
        let Ok(model) = self.model_mut() else { return };
        if let Some((name, all)) = offset_of_place(&model.snapshot(), place).zip(u32::try_from(count).ok()) {
            model.complete_reference_count(name, all);
            context.notify();
        }
    }

    /// Closes the list that this editor has opened, because the document is not on the screen any more. It runs after the current update.
    pub(crate) fn close_own_reference_list(&self, context: &mut Context<'_, Self>) {
        if self.reference_list.is_some() {
            let this = context.entity();
            context.defer(move |app| {
                if open_list(app).is_ok_and(|(_, editor)| editor == this) {
                    close_reference_list(app);
                }
            });
        }
    }

    /// Returns the declaration whose hint is above `line`, or the innermost one with a hint that the caret is in (REFHINT-058).
    ///
    /// # Errors
    ///
    /// Returns that there is no such hint, or that its number is not known, so that there is nothing to list.
    fn declaration_to_list(&self, line: Option<LineIndex>, context: &Context<'_, Self>) -> Result<ListedDeclaration, String> {
        let model = self.model().ok_or_else(|| format!("{} is still loading.", self.file_path().display()))?;
        let hint = match line {
            Some(line) => hint_above(model, line).ok_or_else(|| format!("No reference hint is above line {}.", line.get().saturating_add(1)))?,
            None => hint_at_caret(model).ok_or_else(|| "The caret is in no declaration with a reference hint.".to_owned())?,
        };
        if hint.count.is_none() {
            return Err("It is not known yet how often this is used.".to_owned());
        }
        if !hint.has_references() {
            return Err("Nothing uses this, so there are no references to list.".to_owned());
        }
        let name = &hint.declaration.name;
        let place = place_of_offset(&model.snapshot(), name.start).ok_or_else(|| "The declaration is not there any more.".to_owned())?;
        Ok(ListedDeclaration { name: name_with_type(model, hint), path: Arc::from(self.file_path()), place, first_edit: 0, editor: context.weak_entity() })
    }

    /// Returns the hint of the declaration whose uses `results` list, unless edits took it away or it is hidden.
    fn listed_hint(&self, results: &Entity<SymbolResults>, app: &App) -> Option<&ReferenceHint> {
        let place = results.read(app).listed_now()?.place;
        let model = self.model()?;
        let start = offset_of_place(&model.snapshot(), place)?;
        shown_hints(model).find(|hint| hint.declaration.name.start == start)
    }

    /// Scrolls no further than it takes to show the hint of the declaration that `results` are about.
    fn reveal_listed_hint(&mut self, results: &Entity<SymbolResults>, app: &App) {
        let row = self.listed_hint(results, app).zip(self.model()).map(|(hint, model)| model.outlining().display_map().row_of_line(hint.line));
        if let Some((row, geometry)) = row.zip(self.geometry) {
            let top = self.offset_of_row(row);
            self.reveal_rows((top - geometry.hint_height_in_rows()).max(0.0), top + 1.0);
        }
    }

    /// Returns where in the window the hint is that the open list belongs to, or `None` before the text was drawn and when the hint is gone.
    fn listed_hint_place(&self, results: &Entity<SymbolResults>, window: &Window, app: &App) -> Option<HintPlace> {
        let hint = self.listed_hint(results, app)?;
        let (model, geometry, bounds) = (self.model()?, self.geometry?, self.text_bounds.get()?);
        let display = model.outlining().display_map();
        let left = geometry.x_of_column(to_float(model.visual_column(hint.declaration.start)), self.scroll_left);
        let top = geometry.y_of_shown_row(display, display.row_of_line(hint.line), self.scroll_top) - geometry.hint_height;
        let origin: Point<_> = bounds.origin + point(px(left), px(top));
        let width = hint_width(&hint.text(), &hint_font(&ActiveTheme::of(app), model.zoom()), window);
        Some(HintPlace { left: origin.x, middle: origin.x + width / 2.0, top: origin.y, bottom: origin.y + px(geometry.hint_height) })
    }

    /// Opens the box of the wanted list, moves it with its hint, or closes it once no list is wanted (REFHINT-053, REFHINT-059).
    pub(crate) fn sync_reference_list(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let wanted = self.reference_list.clone();
        let place = wanted.as_ref().and_then(|(results, _)| self.listed_hint_place(results, window, context));
        if let Some(popup) = self.reference_list_box.clone() {
            if wanted.as_ref().is_some_and(|(results, _)| popup.read(context).shows(results)) {
                if let Some(place) = place {
                    popup.update(context, |shown, _| shown.set_place(place));
                }
                return;
            }
            self.reference_list_box = None;
            let focus = popup.read(context).focus().clone();
            if focus.handle().is_focused(window) {
                window.defer(context, move |deferred_window, app| focus.give_back(deferred_window, app));
            }
        }
        let Some(((results, keyboard), place)) = wanted.zip(place) else { return };
        let view = context.weak_entity();
        window.defer(context, move |deferred_window, app| {
            let created = view.update(app, |editor, editor_context| {
                if editor.reference_list.as_ref().map(|(shown, _)| shown) != Some(&results) || editor.reference_list_box.is_some() {
                    return;
                }
                if keyboard == PopupKeyboard::Taken {
                    deferred_window.focus(&editor.focus_handle, editor_context);
                }
                let behavior = (keyboard, Self::press_beside_menus(editor_context));
                let popup = editor_context.new(|popup_context| ReferenceListBox::new(&results, place, behavior, deferred_window, popup_context));
                editor.reference_list_box = Some(popup);
                editor_context.notify();
            });
            if let Err(error) = created {
                tracing::debug!(%error, "an editor closed before its list of references opened");
            }
        });
    }
}

/// Returns the hints of `model` that are not hidden in a collapsed region.
fn shown_hints(model: &EditorModel) -> impl Iterator<Item = &ReferenceHint> {
    let outlining = model.outlining();
    let hints = if outlining.shows_reference_hints() { outlining.reference_hints().all() } else { &[] };
    hints.iter().filter(|hint| !outlining.display_map().is_hidden(hint.line))
}

/// Returns the hint above `line`.
fn hint_above(model: &EditorModel, line: LineIndex) -> Option<&ReferenceHint> {
    shown_hints(model).find(|hint| hint.line == line)
}

/// Returns the hint of the innermost declaration that holds the caret, or the one above its line where the types and members are not known.
fn hint_at_caret(model: &EditorModel) -> Option<&ReferenceHint> {
    let caret = model.selection().head;
    let of_name = |start: ByteOffset| shown_hints(model).find(|hint| hint.declaration.name.start == start);
    let around = model.navigation_outline().and_then(|outline| outline.type_at(caret));
    let of_member = around.and_then(|holder| holder.member_at(caret)).and_then(|member| of_name(member.name_range.start));
    of_member.or_else(|| of_name(around?.name.start)).or_else(|| hint_above(model, model.caret_line()))
}

/// Returns the name of the declaration of `hint`, with that of the type around a member in front (REFHINT-052).
fn name_with_type(model: &EditorModel, hint: &ReferenceHint) -> String {
    let name = &hint.declaration.name;
    let snapshot = model.snapshot();
    let text = snapshot.text_in(name.clone()).unwrap_or_default();
    let holder = model.navigation_outline().and_then(|outline| outline.type_at(name.start)).filter(|holder| holder.name.start != name.start);
    match holder.and_then(|known| known.full_name.rsplit('.').next()) {
        Some(holder_name) => format!("{holder_name}.{text}"),
        None => text.into_owned(),
    }
}
