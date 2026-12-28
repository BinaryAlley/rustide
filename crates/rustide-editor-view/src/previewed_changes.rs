//! The [`PreviewedChanges`] type: the dialog Preview Changes while it is open (QUICKACT-011). It takes what it shows as plain data, so that whatever changes
//! several files at once can use it. Its window draws it, and without a main window it is the whole dialog.

use std::{cell::Cell, collections::HashSet, mem, rc::Rc, sync::Arc};

use gpui::{App, AppContext as _, Context, Entity, Global, SharedString};
use rustide_commands::CommandOrigin;
use rustide_editor::{EditorModel, TextMarks};
use rustide_text::ComparedSide;
use rustide_user_interface::{
    AgentConnections, CommandDispatcher, DocumentView as _, DocumentVisibility, FileAccess, ModalDialog, StatePart, TextMarkKind, TextSurface as _,
};
use serde_json::{Value, json};

use crate::{
    EditorView,
    change_preview::PreviewedFile,
    change_preview_rows::ChangePreviewRows,
    compared_editor::ComparedRole,
    editor_navigation::NavigationReport,
    editor_view::{PlaceToShow, report},
    previewed_changes_dialog::{PreviewedChangesDialog, TITLE},
};

/// What a command says that needs the dialog while there is none.
const NO_DIALOG: &str = "The dialog Preview Changes is not open.";

/// What an agent is told that may not see all of the files.
const CLOSED_TO_YOU: &str = "The change is in files that you may not use, so its preview is closed to you.";

/// What an agent is told that wants the dialog while it has not let go of the one that is withheld from it.
const CANCEL_FIRST: &str = "The preview that you asked for last is closed to you. Cancel it first.";

/// A changed place in the code.
static CHANGED_PLACE: TextMarkKind = TextMarkKind {
    id: "editor.previewed-change",
    order: 1,
    fill: |colors| colors.previewed_change_fill,
    border: Some(|colors| colors.previewed_change_border),
    scroll_bar: None,
    text: None,
    margin_icon: None,
};

/// What makes the changes when Apply is pressed, on behalf of whoever does that. It returns the number of the operation that an agent reads the end of, if one
/// has started, or why nothing is changed.
pub(crate) type MakeChanges = Box<dyn FnOnce(&mut App) -> Result<Option<u64>, String>>;

/// The open dialog.
pub(crate) struct PreviewedChanges {
    /// What is said above the tree.
    heading: SharedString,
    /// The tree.
    rows: ChangePreviewRows,
    /// The number of the selected row.
    selected: usize,
    /// The editor with the code, and the index of the file that it shows.
    code: Option<(usize, Entity<EditorView>)>,
    /// Whether the code has the keyboard.
    has_code_keyboard: bool,
    /// Makes the changes.
    make: MakeChanges,
    /// The dialog's window, if it has one.
    window: Option<ModalDialog>,
}

/// The dialog, while one is open.
#[derive(Default)]
struct OpenPreview(Option<Entity<PreviewedChanges>>);

impl Global for OpenPreview {}

/// The agents that have asked for a dialog with a file that they may not use, and have not cancelled it since. Everything about the dialog is the same for
/// them whether it has opened or not and whether a person has closed it: otherwise they would learn whether the file is there and has the expected text.
#[derive(Default)]
struct WithheldPreviews(HashSet<CommandOrigin>);

impl Global for WithheldPreviews {}

impl PreviewedChanges {
    /// Checks that the dialog can open now.
    ///
    /// # Errors
    ///
    /// Returns why not: it is open already, another window does not allow it, or an agent has to let go of the one before.
    pub(crate) fn check_can_open(app: &App) -> Result<(), String> {
        if is_withheld(app) {
            return Err(CANCEL_FIRST.to_owned());
        }
        if find(app).is_some() {
            return Err("The dialog Preview Changes is open already. Close it first.".to_owned());
        }
        ModalDialog::check_can_open(app).map_err(|error| error.to_string())
    }

    /// Opens the dialog, which says `heading` above what changes in `files`, of which there has to be one, and calls `make` for Apply.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::check_can_open`] says.
    pub(crate) fn open(heading: SharedString, files: Vec<PreviewedFile>, make: MakeChanges, app: &mut App) -> Result<(), String> {
        Self::check_can_open(app)?;
        let rows = ChangePreviewRows::new(files);
        let shown = app.new(|_| Self { heading, rows, selected: 0, code: None, has_code_keyboard: false, make, window: None });
        shown.update(app, |this, context| this.select(0, context))?;
        let window = PreviewedChangesDialog::open(&shown, app).map_err(|error| error.to_string())?;
        shown.update(app, |this, _| this.window = window);
        app.set_global(OpenPreview(Some(shown)));
        Ok(())
    }

    /// Keeps from the agent on whose behalf something happens now whether the dialog that it asked for has opened, until it cancels that.
    pub(crate) fn withhold(app: &mut App) {
        let origin = CommandDispatcher::origin(app);
        let mut agents = mem::take(&mut app.default_global::<WithheldPreviews>().0);
        agents.insert(origin);
        agents.retain(|agent| !AgentConnections::has_ended(app, *agent));
        app.default_global::<WithheldPreviews>().0 = agents;
    }

    /// Closes the dialog and changes nothing.
    ///
    /// # Errors
    ///
    /// Returns that it is not open. An agent from which that is withheld is not told.
    pub(crate) fn cancel(app: &mut App) -> Result<(), String> {
        let origin = CommandDispatcher::origin(app);
        let was_withheld = app.default_global::<WithheldPreviews>().0.remove(&origin);
        Self::close(app).map(drop).or_else(|reason| if was_withheld { Ok(()) } else { Err(reason) })
    }

    /// Closes the dialog and makes the changes. Returns the number of the operation that has started, if any.
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open or closed to the agent that wants this, which leaves it as it is, or why nothing is changed.
    pub(crate) fn apply(app: &mut App) -> Result<Option<u64>, String> {
        open_for_reader(app)?;
        let make = Self::close(app)?;
        let outcome = make(app);
        // The dialog itself tells a person.
        if let (CommandOrigin::Agent(_), Err(reason)) = (CommandDispatcher::origin(app), &outcome) {
            report(app, reason.clone());
        }
        outcome
    }

    /// Selects the row `number` and shows its place.
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open or closed to the agent that wants this, or has no such row.
    pub(crate) fn select_row(number: usize, app: &mut App) -> Result<(), String> {
        open_for_reader(app)?.update(app, |this, context| this.select(number, context))
    }

    /// Folds or unfolds the row `number`. When that hides the selected row, it is selected itself.
    ///
    /// # Errors
    ///
    /// Returns that the dialog is not open or closed to the agent that wants this, or that the row has no others below it.
    pub(crate) fn toggle_row(number: usize, app: &mut App) -> Result<(), String> {
        open_for_reader(app)?.update(app, |this, context| {
            if !this.rows.toggle(number) {
                return Err("The dialog has no row with this number that can be folded.".to_owned());
            }
            context.notify();
            if this.rows.index_of(this.selected).is_none() { this.select(number, context) } else { Ok(()) }
        })
    }

    /// Returns the editor with the code while that has the keyboard, on which the commands act then that name no document.
    pub(crate) fn code_with_keyboard(app: &App) -> Option<Entity<EditorView>> {
        let open = find(app)?;
        let shown = open.read(app);
        shown.has_code_keyboard.then(|| shown.code_editor().cloned()).flatten()
    }

    /// Returns the dialog for automation, with the rows of `part`, or `null` while it is not open. An agent reads only that it is open when it may not see all
    /// of the files (QUICKACT-030), and the same when whether it is open is withheld from it.
    pub(crate) fn state(app: &App, part: StatePart) -> Value {
        let closed = || json!({ "title": TITLE, "isClosedToYou": true });
        let Some(open) = find(app) else { return if is_withheld(app) { closed() } else { Value::Null } };
        let shown = open.read(app);
        if !shown.is_told(app) {
            return closed();
        }
        let code = shown.code.as_ref().and_then(|(file, editor)| {
            let model = editor.read(app).model()?;
            let path = shown.rows.files().get(*file)?.path();
            Some(json!({ "path": path.to_string_lossy(), "text": model.snapshot().to_text(), "line": model.caret_line().get().saturating_add(1) }))
        });
        json!({
            "title": TITLE,
            "heading": shown.heading.as_ref(),
            "rows": shown.rows.state(part),
            "rowCount": shown.rows.shown_count(),
            "row": shown.selected,
            "code": code,
        })
    }

    /// Returns what is said above the tree.
    pub(crate) fn heading(&self) -> SharedString {
        self.heading.clone()
    }

    /// Returns the tree.
    pub(crate) const fn rows(&self) -> &ChangePreviewRows {
        &self.rows
    }

    /// Returns the number of the selected row.
    pub(crate) const fn selected(&self) -> usize {
        self.selected
    }

    /// Returns the editor with the code.
    pub(crate) fn code_editor(&self) -> Option<&Entity<EditorView>> {
        self.code.as_ref().map(|(_, editor)| editor)
    }

    /// Notes whether the code has the keyboard.
    pub(crate) const fn set_code_keyboard(&mut self, has_code_keyboard: bool) {
        self.has_code_keyboard = has_code_keyboard;
    }

    /// Returns whether whoever asks now may see all of the files.
    fn is_told(&self, app: &App) -> bool {
        let access = FileAccess::now(app);
        self.rows.files().iter().all(|file| file.is_told(&access))
    }

    /// Selects the row `number`, unfolds what hides it, and shows its place in the code.
    fn select(&mut self, number: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (file, place) = self.rows.target_of(number).ok_or_else(|| "The dialog has no row with this number.".to_owned())?;
        let start = place.start;
        self.rows.reveal(number);
        self.selected = number;
        if let Some(editor) = self.editor_of(file, context) {
            editor.update(context, |view, view_context| {
                let Ok(model) = view.model_mut() else { return };
                let position = model.snapshot().position_of(start);
                view.go_to_place(position..position, PlaceToShow::CaretInMiddle, NavigationReport::Nothing, view_context);
            });
        }
        context.notify();
        Ok(())
    }

    /// Returns the editor with the text of the file with the index `index`, which is a new one when the code is of another file now.
    fn editor_of(&mut self, index: usize, app: &mut App) -> Option<Entity<EditorView>> {
        if let Some((_, editor)) = self.code.as_ref().filter(|(shown, _)| *shown == index) {
            return Some(editor.clone());
        }
        let editor = open_code(self.rows.files().get(index)?, app);
        self.code = Some((index, editor.clone()));
        Some(editor)
    }

    /// Closes the dialog and returns what makes its changes.
    fn close(app: &mut App) -> Result<MakeChanges, String> {
        let open = app.default_global::<OpenPreview>().0.take().ok_or_else(|| NO_DIALOG.to_owned())?;
        let (window, make) = open.update(app, |this, _| {
            let gone: MakeChanges = Box::new(|_| Err(NO_DIALOG.to_owned()));
            (this.window.take(), mem::replace(&mut this.make, gone))
        });
        if let Some(window) = window {
            window.close(app);
        }
        Ok(make)
    }
}

/// Returns the dialog, if it is open.
fn find(app: &App) -> Option<Entity<PreviewedChanges>> {
    app.try_global::<OpenPreview>()?.0.clone()
}

/// Returns whether it is withheld from whoever asks now whether the dialog is open.
fn is_withheld(app: &App) -> bool {
    app.try_global::<WithheldPreviews>().is_some_and(|withheld| withheld.0.contains(&CommandDispatcher::origin(app)))
}

/// Returns the open dialog for whoever wants something of it now.
///
/// # Errors
///
/// Returns that it is not open, or that it is closed to the agent.
fn open_for_reader(app: &App) -> Result<Entity<PreviewedChanges>, String> {
    let open = find(app).ok_or_else(|| if is_withheld(app) { CLOSED_TO_YOU } else { NO_DIALOG }.to_owned())?;
    if open.read(app).is_told(app) { Ok(open) } else { Err(CLOSED_TO_YOU.to_owned()) }
}

/// Returns an editor with the text of `file` after its change, in which the changed places are marked.
fn open_code(file: &PreviewedFile, app: &mut App) -> Entity<EditorView> {
    let role = ComparedRole::changed_text(Rc::new(Cell::new(ComparedSide::Left)));
    let editor = EditorView::open_compared_text(file.path().to_path_buf(), file.text().clone(), role, app);
    let marks: Arc<[_]> = file.places().iter().flat_map(|place| place.marks.iter().cloned()).collect();
    editor.update(app, |view, context| {
        view.destination = Some(file.destination().clone());
        view.set_visibility(DocumentVisibility::Shown, context);
        let version = view.model().map(EditorModel::version);
        match version.map(|version| TextMarks::new(marks, version)) {
            Some(Ok(marks)) => view.set_marks(&CHANGED_PLACE, Some(marks), context),
            Some(Err(error)) => tracing::warn!(%error, "the changed places cannot be marked"),
            None => {}
        }
    });
    editor
}
