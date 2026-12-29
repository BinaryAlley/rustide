//! The open rename of an editor: the name that is typed into the box, what the language service says about it, and what gives it up (specs/editor/rename.md,
//! RENAME-004 to RENAME-019 and RENAME-035). `rename_options` has its check boxes, `rename_box_view` draws it and `rename_box_state` tells it to automation.

use std::{mem, ops::Range, sync::Arc, time::Duration};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, FocusHandle, Focusable as _, Subscription, Task, Window};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin};
use rustide_editor::place_at_hand;
use rustide_language::{RenameChanges, RenameTarget, RenamedSymbol};
use rustide_text::{ByteOffset, TextSnapshot};
use rustide_user_interface::{
    CommandDispatcher, DocumentVisibility, LanguageHostStops, LanguageKnowledge, PopupFocus, StatusMessage, TextByReader, TextField, TextFieldEvent,
    dialog_text_field_style,
};

use crate::{
    EditorView,
    quick_actions::WaitingCommand,
    rename::{MAXIMUM_NAME_LENGTH, NOT_A_VALID_NAME, bare_name, check_solution},
    rename_application::{AnsweredChanges, AtConflicts, WantedRename, apply_changes, ask_for_symbol, request_changes, usable_changes},
    rename_box_commands::{APPLY_RENAME, CANCEL_RENAME},
    rename_box_state::ListedFile,
    rename_change_preview::{RenamePurpose, open_rename_preview},
    rename_options::RenameOptions,
    rename_preview::{ConflictsByFile, FilesToRename, OpenRenamePreview, RenameLook, RenamePreview, by_file, drawn_part},
    rename_type_file::TypeFileOption,
};

/// How long the keys must rest before the language service is asked about the new name (RENAME-028).
const REST_TIME: Duration = Duration::from_millis(250);

/// What is said where no word is at the caret (RENAME-003).
pub(crate) const NO_NAME: &str = "There is no name to rename here.";

/// What is said when the rename is given up because the language host has stopped (RENAME-033).
const HOST_STOPPED: &str = "Nothing was renamed: the language host has stopped.";

/// What is said while the files are being changed.
pub(crate) const BEING_MADE: &str = "The rename is being made already.";

/// What an agent is told that wants a preview while one is being prepared.
const PREVIEW_ON_ITS_WAY: &str = "The preview is being prepared already.";

/// What is said about Shift+Enter with an empty name or the old one (RENAME-038).
const NOTHING_TO_PREVIEW: &str = "There is no new name to preview.";

/// The most bytes of a word that is looked at: those of a name with as many code units as one may have.
const MAXIMUM_WORD_LENGTH: usize = 3 * MAXIMUM_NAME_LENGTH;

/// What the language service has said about the edits for the name in the box.
#[derive(Debug)]
enum BoxChanges {
    /// Nothing, and it is not asked.
    Unknown,
    /// It is asked once the keys have rested. Dropping the task takes that back.
    Waiting(Task<()>),
    /// It is asked.
    Asked {
        /// Waits for the answer. Dropping it cancels the request.
        _task: Task<()>,
    },
    /// The name cannot be one.
    Invalid,
    /// These edits rename the symbol.
    Known(Arc<AnsweredChanges>),
}

/// Enter or Shift+Enter in the box, until everything is known that it needs.
#[derive(Debug)]
struct ConfirmedRename {
    /// The command that waits.
    command: WaitingCommand,
    /// Who pressed it.
    origin: CommandOrigin,
    /// What the rename is worked out for.
    purpose: RenamePurpose,
}

/// What is drawn of an open rename besides the name.
#[derive(Debug)]
struct DrawnRename {
    /// The places. They stay while they are asked for again, so that the texts do not flicker.
    files: Arc<FilesToRename>,
    /// The places in conflict with the name.
    conflicts: Arc<ConflictsByFile>,
}

/// What is told about the name in the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NameVerdict {
    /// Nothing speaks against it as far as is known. It can be empty or the old one, which rename nothing.
    Fine,
    /// It cannot be a name (RENAME-013).
    Invalid,
    /// It collides with another symbol (RENAME-016).
    Taken,
}

/// Who works with the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BoxUse {
    /// An agent opened it, and no person has gone into it.
    Agent,
    /// A person has asked for it, and its field gets the keyboard with the next drawing.
    WantsKeyboard,
    /// A person works with it.
    Person,
}

/// What the answers depend on besides the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Surroundings {
    /// The number of edits of other documents.
    edits_elsewhere: u64,
    /// What the language services know, by the number of changes.
    knowledge: u64,
}

/// An open rename.
#[derive(Debug)]
pub(crate) struct RenameBox {
    /// The text that it is for.
    pub(crate) snapshot: TextSnapshot,
    /// The word at the caret, below which the box lies.
    pub(crate) word: Range<ByteOffset>,
    /// What is renamed, and what else is included.
    pub(crate) options: RenameOptions,
    /// The present name, without the sign before a keyword.
    pub(crate) old_name: String,
    /// The field with the new name.
    pub(crate) field: Entity<TextField>,
    /// What is in the field, without white space around it and without the sign before a keyword (RENAME-013, RENAME-014).
    pub(crate) new_name: String,
    /// Every place that will change, once that is known.
    pub(crate) places: Option<RenamedSymbol>,
    /// The lines of these places, once an agent wanted to read them.
    pub(crate) listed: Option<Arc<[ListedFile]>>,
    /// Whether another name was typed, however often it was changed back (RENAME-012).
    is_typed: bool,
    /// What an open rename draws at these places, in all editors.
    drawn: Option<DrawnRename>,
    /// What is known about the new name.
    changes: BoxChanges,
    /// Asks for the places. Dropping it cancels the request.
    places_task: Option<Task<()>>,
    /// The command that opened the box, until the places are known.
    opening: Option<WaitingCommand>,
    /// Enter or Shift+Enter, until everything is known that it needs.
    confirmed: Option<ConfirmedRename>,
    /// Who works with it.
    used_by: BoxUse,
    /// What the answers were asked for with.
    surroundings: Surroundings,
    /// How often the language host had stopped when the box opened.
    seen_stops: u64,
    /// Follows what is typed.
    _subscription: Subscription,
}

impl RenameBox {
    /// Returns what is told about the name in the field.
    pub(crate) fn verdict(&self) -> NameVerdict {
        match &self.changes {
            BoxChanges::Invalid => NameVerdict::Invalid,
            _ if !self.new_name.is_empty() && !can_be_name(&self.new_name) => NameVerdict::Invalid,
            BoxChanges::Known(changes) if !changes.conflicts.is_empty() => NameVerdict::Taken,
            BoxChanges::Unknown | BoxChanges::Waiting(_) | BoxChanges::Asked { .. } | BoxChanges::Known(_) => NameVerdict::Fine,
        }
    }

    /// Returns the edits for the name in the field and what is in their way, once they are known.
    pub(crate) fn known_changes(&self) -> Option<&AnsweredChanges> {
        if let BoxChanges::Known(changes) = &self.changes { Some(changes) } else { None }
    }

    /// Returns what the editors draw of it, once the places are known.
    pub(crate) fn preview(&self) -> Option<RenamePreview> {
        let drawn = self.drawn.as_ref()?;
        let look = match self.verdict() {
            NameVerdict::Invalid => RenameLook::Invalid,
            NameVerdict::Fine | NameVerdict::Taken if self.is_typed => RenameLook::Typing,
            NameVerdict::Fine | NameVerdict::Taken => RenameLook::Untouched,
        };
        let name = (self.new_name != self.old_name).then(|| drawn_part(&self.new_name));
        Some(RenamePreview { files: Arc::clone(&drawn.files), name, look, conflicts: Arc::clone(&drawn.conflicts) })
    }

    /// Has the places drawn that are in conflict with the name, and no others while none are known (RENAME-016).
    fn draw_conflicts(&mut self) {
        let conflicts = self.known_changes().map_or_default(|known| Arc::new(by_file(&known.conflicts)));
        if let Some(drawn) = self.drawn.as_mut() {
            drawn.conflicts = conflicts;
        }
    }

    /// Forgets what was known about the new name.
    fn forget_changes(&mut self) {
        self.changes = BoxChanges::Unknown;
        self.draw_conflicts();
    }

    /// Returns the focus of everything in the box, also of what is not shown.
    fn all_focus(&self, app: &App) -> Vec<FocusHandle> {
        [self.field.focus_handle(app)].into_iter().chain(self.options.all_focus().cloned()).collect()
    }

    /// Returns whether a person works with it, so that keys in the text act on it too (RENAME-018).
    pub(crate) fn is_in_use(&self) -> bool {
        self.used_by != BoxUse::Agent
    }

    /// Returns whether the name in the field renames nothing, because it is empty or the old one (RENAME-015, RENAME-019).
    fn renames_nothing(&self) -> bool {
        self.new_name.is_empty() || self.new_name == self.old_name
    }

    /// Returns the rename to the name in the field, for `origin`.
    pub(crate) fn wanted(&self, origin: CommandOrigin) -> WantedRename {
        let at_conflicts = if matches!(origin, CommandOrigin::Agent(_)) { AtConflicts::Stop } else { AtConflicts::GoOn };
        WantedRename {
            snapshot: self.snapshot.clone(),
            target: self.options.target(),
            new_name: self.new_name.clone(),
            type_file: self.type_file().wish(),
            origin,
            at_conflicts,
        }
    }

    /// Returns the check box about the file of a type.
    pub(crate) const fn type_file(&self) -> &TypeFileOption {
        &self.options.type_file
    }

    /// Returns the check box about the file of a type, to change it.
    pub(crate) const fn type_file_mut(&mut self) -> &mut TypeFileOption {
        &mut self.options.type_file
    }

    /// Returns the commands that wait for something.
    fn into_commands(self) -> impl Iterator<Item = WaitingCommand> {
        self.opening.into_iter().chain(self.confirmed.map(|confirmed| confirmed.command))
    }
}

/// Returns whether `name` may be a name, as far as its characters tell (RENAME-035). The language has the last word.
pub(crate) fn can_be_name(name: &str) -> bool {
    let is_no_sign = |character: char| !character.is_whitespace() && (!character.is_ascii() || character.is_ascii_alphanumeric() || character == '_');
    !name.starts_with(|first: char| first.is_ascii_digit()) && name.chars().all(is_no_sign) && name.encode_utf16().count() <= MAXIMUM_NAME_LENGTH
}

/// Runs the command `id` with `arguments` once whoever is at work now has finished.
pub(crate) fn run_later(id: CommandId, arguments: CommandArguments, app: &mut App) {
    app.defer(move |later| {
        // The dispatcher tells why a command failed.
        CommandDispatcher::run(id, &arguments, later);
    });
}

impl EditorView {
    /// Opens the box for the name at the caret, in place of a rename that is under way in the window, and asks for the places (RENAME-004). The
    /// file of a type is renamed with it if `is_file_wanted` and it can be. Returns the number of the operation that an agent reads the end of, if any: it ends
    /// when the places are known.
    ///
    /// # Errors
    ///
    /// Returns why no box opens.
    pub(crate) fn open_rename_box(&mut self, target: RenameTarget, is_file_wanted: bool, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        if self.visibility() != DocumentVisibility::Shown {
            return Err("The document is not on the screen.".to_owned());
        }
        let (snapshot, word) = self.word_to_rename(target.position).ok_or_else(|| NO_NAME.to_owned())?;
        let old_name = snapshot.text_in(word.clone()).map_err(|error| error.to_string())?.into_owned();
        self.take_over_rename(context)?;
        self.close_completion(context);
        self.close_information(context);
        self.close_parameter_info(context);
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| {
            let mut field = TextField::new(&old_name, style, field_context).keeping_focus().for_user_only();
            field.select_all(field_context);
            field
        });
        let subscription = context.subscribe(&field, |this, _, event: &TextFieldEvent, event_context| match event {
            TextFieldEvent::Submitted(_) => run_later(APPLY_RENAME, CommandArguments::default(), event_context),
            TextFieldEvent::Cancelled => run_later(CANCEL_RENAME, CommandArguments::default(), event_context),
            TextFieldEvent::Changed => this.rename_typed(event_context),
        });
        let mut opening = WaitingCommand::start(context);
        opening.mark_seen();
        let operation = opening.operation();
        self.rename_box = Some(RenameBox {
            snapshot,
            word,
            options: RenameOptions::new(target, is_file_wanted, context),
            new_name: old_name.clone(),
            old_name,
            field,
            places: None,
            listed: None,
            is_typed: false,
            drawn: None,
            changes: BoxChanges::Unknown,
            places_task: None,
            opening: Some(opening),
            confirmed: None,
            used_by: if operation.is_some() { BoxUse::Agent } else { BoxUse::WantsKeyboard },
            surroundings: self.surroundings_of_rename(context),
            seen_stops: LanguageHostStops::count(context),
            _subscription: subscription,
        });
        if !self.is_renamed_word_in_view() {
            self.reveal_caret();
        }
        self.ask_for_rename_places(context);
        context.notify();
        Ok(operation)
    }

    /// Returns the text and where the word at `position` is in it, if one is there that can be a name.
    fn word_to_rename(&self, position: ByteOffset) -> Option<(TextSnapshot, Range<ByteOffset>)> {
        let snapshot = self.model()?.snapshot();
        // Directly before a name can be before its sign.
        let has_sign = snapshot.character_after(position) == Some('@');
        let place = snapshot.position_of(if has_sign { ByteOffset::new(position.get().saturating_add(1)) } else { position });
        let word = place_at_hand(&snapshot, (place, place), MAXIMUM_WORD_LENGTH)?;
        let begins_with_digit = snapshot.character_after(word.start).is_some_and(|first| first.is_ascii_digit());
        (!begins_with_digit).then_some((snapshot, word))
    }

    /// Returns what the answers about a rename depend on now.
    fn surroundings_of_rename(&self, app: &App) -> Surroundings {
        Surroundings { edits_elsewhere: self.edits_elsewhere(app), knowledge: LanguageKnowledge::change_count(app) }
    }

    /// Asks which places will change, in place of an earlier request.
    fn ask_for_rename_places(&mut self, context: &mut Context<'_, Self>) {
        let Some(open) = self.rename_box.as_mut() else { return };
        let wanted = open.wanted(CommandOrigin::User);
        open.places = None;
        open.listed = None;
        open.places_task = Some(context.spawn(async move |view, task_context| {
            let answer = ask_for_symbol(&view, &wanted, task_context).await;
            let taken = view.update(task_context, |this, update_context| this.rename_places_arrived(answer, update_context));
            if let Err(error) = taken {
                tracing::debug!(%error, "an editor closed before the places of its rename were known");
            }
        }));
    }

    /// Takes the places over, or closes the box when there are none (RENAME-003).
    fn rename_places_arrived(&mut self, answer: Result<RenamedSymbol, TextByReader>, context: &mut Context<'_, Self>) {
        let symbol = match answer {
            Ok(symbol) => symbol,
            Err(message) => {
                self.fail_rename_box(&message, context);
                return;
            }
        };
        let path = self.file_path().to_path_buf();
        let Some(open) = self.rename_box.as_mut() else { return };
        open.places_task = None;
        let name = bare_name(&symbol.name);
        if open.new_name == open.old_name && open.old_name != name {
            // The name of an attribute can be written shorter than it is.
            name.clone_into(&mut open.new_name);
            open.field.update(context, |field, field_context| {
                field.set_text(name, field_context);
                field.select_all(field_context);
            });
        }
        name.clone_into(&mut open.old_name);
        open.drawn = Some(DrawnRename { files: Arc::new(FilesToRename::new(&symbol, &path, &open.snapshot)), conflicts: Arc::default() });
        open.options.note_overloads(symbol.overloads);
        open.type_file_mut().note_kind(symbol.type_file);
        open.places = Some(symbol);
        // The edits can have come first.
        open.draw_conflicts();
        if let Some(opening) = open.opening.take() {
            opening.end(Ok(()), context);
        }
        self.check_type_file(context);
        self.show_rename(context);
        self.go_on_with_rename(context);
        context.notify();
    }

    /// Follows the name in the field (RENAME-035): what was known about the one before is dropped with an Enter that waits, and the language service is asked
    /// once the keys rest.
    fn rename_typed(&mut self, context: &mut Context<'_, Self>) {
        // While the files are being changed the name stays. What was typed meanwhile counts if that fails.
        if self.is_rename_changing() {
            return;
        }
        let Some(open) = self.rename_box.as_mut() else { return };
        let name = bare_name(open.field.read(context).text()).to_owned();
        if name == open.new_name {
            return;
        }
        open.new_name = name;
        open.is_typed = true;
        open.forget_changes();
        let confirmed = open.confirmed.take().map(|confirmed| confirmed.command);
        for command in confirmed.into_iter().chain(self.take_running_rename()) {
            command.give_up("Another name was typed.", context);
        }
        self.check_type_file(context);
        self.ask_for_rename_changes(REST_TIME, context);
        context.notify();
    }

    /// Has every editor draw the name in the field at the places, once these are known (RENAME-011).
    fn show_rename(&self, context: &mut Context<'_, Self>) {
        let preview = self.rename_box.as_ref().and_then(RenameBox::preview);
        OpenRenamePreview::show(preview, context);
    }

    /// Asks after `delay` for the edits that write the name in the field, in place of an earlier request, unless that name renames nothing. The conflicts that
    /// are drawn stay.
    fn ask_for_rename_changes(&mut self, delay: Duration, context: &mut Context<'_, Self>) {
        let Some(open) = self.rename_box.as_mut() else { return };
        open.changes = BoxChanges::Unknown;
        let asked = (!open.renames_nothing() && can_be_name(&open.new_name)).then(|| open.wanted(CommandOrigin::User));
        self.show_rename(context);
        let Some(wanted) = asked else { return };
        let task = context.spawn(async move |view, task_context| {
            if !delay.is_zero() {
                task_context.background_executor().timer(delay).await;
                let noted = view.update(task_context, |this, _| this.note_rename_changes_asked());
                if noted.is_err() {
                    return;
                }
            }
            let answer = request_changes(&view, &wanted, task_context).await;
            let taken = view.update(task_context, |this, update_context| this.rename_changes_arrived(answer, update_context));
            if let Err(error) = taken {
                tracing::debug!(%error, "an editor closed before the edits of its rename were known");
            }
        });
        if let Some(asking) = self.rename_box.as_mut() {
            asking.changes = if delay.is_zero() { BoxChanges::Asked { _task: task } } else { BoxChanges::Waiting(task) };
        }
    }

    /// Notes that the request for the edits is sent now.
    fn note_rename_changes_asked(&mut self) {
        let Some(open) = self.rename_box.as_mut() else { return };
        // Only a task that waits calls this.
        if let BoxChanges::Waiting(task) = mem::replace(&mut open.changes, BoxChanges::Unknown) {
            open.changes = BoxChanges::Asked { _task: task };
        }
    }

    /// Takes over what the language service says about the name in the field. A failure is told only when Enter waits for the answer; it is asked again then.
    fn rename_changes_arrived(&mut self, answer: Result<RenameChanges, TextByReader>, context: &mut Context<'_, Self>) {
        let answer = answer.map_err(|reason| self.rename_reason(reason));
        let Some(open) = self.rename_box.as_mut() else { return };
        let known = match answer {
            Ok(RenameChanges::InvalidName) => Ok(BoxChanges::Invalid),
            other => other.and_then(usable_changes).map(|changes| BoxChanges::Known(Arc::new(changes))),
        };
        match known {
            Ok(changes) => open.changes = changes,
            Err(message) => {
                open.changes = BoxChanges::Unknown;
                if let Some(confirmed) = open.confirmed.take() {
                    confirmed.command.end(Err(message), context);
                }
            }
        }
        open.draw_conflicts();
        self.show_rename(context);
        self.go_on_with_rename(context);
        context.notify();
    }

    /// Makes the rename that Enter waits for once everything is known (RENAME-004), or asks for what is not.
    pub(crate) fn go_on_with_rename(&mut self, context: &mut Context<'_, Self>) {
        let Some(open) = self.rename_box.as_mut().filter(|open| open.confirmed.is_some()) else { return };
        match &open.changes {
            BoxChanges::Unknown | BoxChanges::Waiting(_) => {
                self.ask_for_rename_changes(Duration::ZERO, context);
                return;
            }
            BoxChanges::Asked { .. } => return,
            BoxChanges::Invalid => {
                if let Some(confirmed) = open.confirmed.take() {
                    confirmed.command.end(Err(TextByReader::new(NOT_A_VALID_NAME)), context);
                }
                return;
            }
            BoxChanges::Known(_) => {}
        }
        let Some(symbol) = open.places.clone().filter(|_| !open.type_file().is_being_checked()) else { return };
        let Some(ConfirmedRename { command, origin, purpose }) = open.confirmed.take() else { return };
        let wanted = open.wanted(origin);
        match purpose {
            RenamePurpose::Apply => {
                let BoxChanges::Known(changes) = mem::replace(&mut open.changes, BoxChanges::Unknown) else { return };
                let work =
                    async move |view, task_context: &mut AsyncApp| apply_changes(&view, &wanted, &symbol, Arc::unwrap_or_clone(changes), task_context).await;
                self.run_rename(command, purpose, work, context);
            }
            RenamePurpose::Preview => {
                // The box goes on with them when the dialog has closed.
                let BoxChanges::Known(changes) = &open.changes else { return };
                let changes = Arc::clone(changes);
                let work = async move |view, task_context: &mut AsyncApp| open_rename_preview(&view, wanted, symbol, changes, task_context).await;
                self.run_rename(command, purpose, work, context);
            }
        }
    }

    /// Does what Enter does in the box (RENAME-013, RENAME-015, RENAME-016 and RENAME-019), or Shift+Enter (RENAME-020), as `purpose` says. Enter takes the
    /// place of a preview that is not open yet. Returns the number of the operation that an agent reads the end of, if any.
    ///
    /// # Errors
    ///
    /// Returns why nothing is renamed or shown: the name is not valid, there is none to preview, or, for an agent, the same is on its way already.
    pub(crate) fn confirm_open_rename(&mut self, purpose: RenamePurpose, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        self.check_access(context)?;
        if purpose == RenamePurpose::Apply {
            self.give_up_rename_preview("The rename was confirmed.", context);
        }
        let running = self.rename_purpose();
        let Some(open) = self.rename_box.as_mut() else { return Err(NONE_OPEN.to_owned()) };
        let origin = CommandDispatcher::origin(context);
        if let Some(earlier) = running.or_else(|| open.confirmed.as_ref().map(|confirmed| confirmed.purpose)) {
            let message = match earlier {
                RenamePurpose::Apply => BEING_MADE,
                RenamePurpose::Preview => PREVIEW_ON_ITS_WAY,
            };
            return if matches!(origin, CommandOrigin::Agent(_)) { Err(message.to_owned()) } else { Ok(None) };
        }
        if open.renames_nothing() && purpose == RenamePurpose::Preview {
            return Err(NOTHING_TO_PREVIEW.to_owned());
        }
        if open.renames_nothing() {
            self.give_up_rename("The rename was closed without a new name.", context);
            context.notify();
            return Ok(None);
        }
        if open.verdict() == NameVerdict::Invalid {
            return Err(NOT_A_VALID_NAME.to_owned());
        }
        let command = WaitingCommand::start(context);
        let operation = command.operation();
        open.confirmed = Some(ConfirmedRename { command, origin, purpose });
        self.go_on_with_rename(context);
        context.notify();
        Ok(operation)
    }

    /// Gives up a preview that is not open yet, which an agent reads as the end of its operation with `reason`. The box stays.
    pub(crate) fn give_up_rename_preview(&mut self, reason: &str, app: &mut App) {
        let waiting = self.rename_box.as_mut().and_then(|open| open.confirmed.take_if(|confirmed| confirmed.purpose == RenamePurpose::Preview));
        let running = if self.rename_purpose() == Some(RenamePurpose::Preview) { self.take_running_rename() } else { None };
        for command in waiting.map(|confirmed| confirmed.command).into_iter().chain(running) {
            command.give_up(reason, app);
        }
    }

    /// Types `name` into the box in place of what is there.
    ///
    /// # Errors
    ///
    /// Returns why not: the document is closed to the agent that wants it, the name is too long, or the rename is being made.
    pub(crate) fn set_new_name(&mut self, name: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_access(context)?;
        if self.is_rename_changing() {
            return Err(BEING_MADE.to_owned());
        }
        if name.encode_utf16().count() > MAXIMUM_NAME_LENGTH {
            return Err(NOT_A_VALID_NAME.to_owned());
        }
        let Some(open) = self.rename_box.as_ref() else { return Err(NONE_OPEN.to_owned()) };
        open.field.clone().update(context, |field, field_context| field.replace_text(name, "Set New Name", field_context));
        self.rename_typed(context);
        Ok(())
    }

    /// Does what Esc does in the box.
    ///
    /// # Errors
    ///
    /// Returns that the document is closed to the agent that wants it.
    pub(crate) fn cancel_open_rename(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_access(context)?;
        self.give_up_rename("It was cancelled.", context);
        context.notify();
        Ok(())
    }

    /// Goes on after the files were changed, which closes the box, or were not, which leaves it with the new name and asks again (RENAME-032).
    pub(crate) fn rename_ended(&mut self, is_done: bool, context: &mut Context<'_, Self>) {
        if self.rename_box.is_none() {
            return;
        }
        if is_done {
            self.close_rename_box("The rename has been made.", context);
        } else {
            self.follow_rename_box(context);
            self.rename_typed(context);
            self.ask_again_about_rename(context);
        }
        context.notify();
    }

    /// Asks for the places and the edits again.
    fn ask_again_about_rename(&mut self, context: &mut Context<'_, Self>) {
        let surroundings = self.surroundings_of_rename(context);
        let Some(open) = self.rename_box.as_mut() else { return };
        open.surroundings = surroundings;
        open.forget_changes();
        self.ask_with_changed_options(context);
    }

    /// Asks for the places at once and for the edits soon, while what is drawn stays (RENAME-036). No check box makes a name valid that is not.
    pub(crate) fn ask_with_changed_options(&mut self, context: &mut Context<'_, Self>) {
        let Some(open) = self.rename_box.as_ref() else { return };
        let delay = if open.confirmed.is_some() { Duration::ZERO } else { REST_TIME };
        let is_invalid = matches!(open.changes, BoxChanges::Invalid);
        self.ask_for_rename_places(context);
        if !is_invalid {
            self.ask_for_rename_changes(delay, context);
        }
        context.notify();
    }

    /// Gives the open rename up when its text is another one, the language host has stopped or the solution is being loaded, and asks again when something else
    /// is known (RENAME-004, RENAME-018, RENAME-033, RENAME-035). Costs next to nothing without one.
    pub(crate) fn follow_rename_box(&mut self, context: &mut Context<'_, Self>) {
        let Some(open) = self.rename_box.as_ref() else { return };
        // The change itself brings another text, and looks after files that are edited meanwhile.
        if self.is_rename_changing() {
            return;
        }
        let version = self.model().map(|model| model.snapshot().version());
        if version != Some(open.snapshot.version()) {
            self.give_up_rename("The text has changed.", context);
            context.notify();
        } else if open.seen_stops != LanguageHostStops::count(context) {
            self.fail_rename_box(&TextByReader::new(HOST_STOPPED), context);
        } else if let Err(message) = check_solution(context) {
            self.fail_rename_box(&TextByReader::new(message), context);
        } else if open.surroundings != self.surroundings_of_rename(context) {
            self.ask_again_about_rename(context);
        }
    }

    /// Closes the box because the rename cannot go on, and says why in the status bar and to whoever waits for it.
    fn fail_rename_box(&mut self, message: &TextByReader, context: &mut Context<'_, Self>) {
        let message = self.rename_reason(message.clone());
        let running = self.take_running_rename();
        let waiting: Vec<WaitingCommand> = self.take_rename_box(context).into_iter().flat_map(RenameBox::into_commands).chain(running).collect();
        StatusMessage::set_by_reader(context, message.clone());
        for command in waiting {
            command.end(Err(message.clone()), context);
        }
        context.notify();
    }

    /// Closes the box, if it is open, and tells an agent that waits for it `reason`.
    pub(crate) fn close_rename_box(&mut self, reason: &str, app: &mut App) {
        for command in self.take_rename_box(app).into_iter().flat_map(RenameBox::into_commands) {
            command.give_up(reason, app);
        }
    }

    /// Takes the box away with what is drawn of the rename, and notes its controls, whose keyboard goes back to the text with the next drawing.
    fn take_rename_box(&mut self, app: &mut App) -> Option<RenameBox> {
        let open = self.rename_box.take()?;
        OpenRenamePreview::show(None, app);
        self.left_rename_controls = open.all_focus(app);
        Some(open)
    }

    /// Gives the keyboard to the field of a box that a person has just opened, or whose check box with the keyboard is not there any more, and back to the text
    /// when the box has closed. This runs while the editor is drawn.
    pub(crate) fn follow_rename_focus(&mut self, window: &Window, context: &mut Context<'_, Self>) {
        let focused = window.focused(context);
        let left = mem::take(&mut self.left_rename_controls);
        if focused.as_ref().is_some_and(|handle| left.contains(handle)) {
            give_focus(self.focus_handle.clone(), window, context);
        }
        let Some(open) = self.rename_box.as_mut() else { return };
        let field = open.field.focus_handle(context);
        // The menu that the command was chosen from gives the keyboard back when it has closed.
        let is_in_popup = focused.as_ref().is_some_and(|handle| PopupFocus::is_popup(handle, context));
        if focused.as_ref().is_some_and(|handle| *handle == field || open.options.control_with(handle).is_some()) {
            open.used_by = BoxUse::Person;
        } else if focused.as_ref().is_some_and(|handle| open.options.all_focus().any(|hidden| hidden == handle)) {
            give_focus(field, window, context);
        } else if open.used_by == BoxUse::WantsKeyboard && !is_in_popup {
            open.used_by = BoxUse::Person;
            give_focus(field, window, context);
        }
    }

    /// Returns whether a person works with an open rename of this editor.
    pub(crate) fn is_rename_in_use(&self) -> bool {
        self.rename_box.as_ref().is_some_and(RenameBox::is_in_use)
    }
}

/// What is said without an open rename.
pub(crate) const NONE_OPEN: &str = "No rename is open.";

/// Gives `handle` the keyboard once what is being drawn now is there.
fn give_focus(handle: FocusHandle, window: &Window, app: &mut App) {
    window.defer(app, move |later_window, later| later_window.focus(&handle, later));
}

#[cfg(test)]
#[path = "../tests/unit/rename_box.rs"]
mod tests;
