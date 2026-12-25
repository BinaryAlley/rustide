//! The commands of the box Breakpoint Settings (BREAKPOINT-102, BREAKPOINT-104): those that open it, the one that closes it, and the one that chooses in its
//! lists. What a breakpoint does is set with the commands of `condition_commands.rs`.

use std::{path::Path, rc::Rc, time::Duration};

use gpui::{App, AppContext as _, Entity, Task};
use rustide_commands::{AgentAccess, AgentPermission, Command, CommandArguments, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use rustide_editor_view::EditorView;
use rustide_user_interface::{
    BreakpointId, BreakpointService, CommandDispatcher, CommandHandler, DocumentEntry, DocumentWell, ExitWork, FileAccess, RUN_PROGRAMS, RegistrationError,
    StatusMessage, ToolWindowInUse, open_at_place, register_exit_work,
};

use crate::{
    breakpoint_commands::{ACTIONS, CONDITIONS, SETTINGS},
    breakpoint_target::{BreakpointTarget, CHARACTER, FILE, FILE_PARAMETER, LINE_PARAMETER},
    breakpoints_view::BreakpointsView,
    breakpoints_window::BREAKPOINTS_WINDOW,
    checked_opening::{open_if_allowed, when_loaded},
    condition_row::{ConditionComparison, ConditionKind},
    settings_box::{BoxStart, SettingsBox},
    window_commands::BREAKPOINTS_KEY_CONTEXT,
};

/// Closes the box.
pub(crate) const CLOSE: CommandId = CommandId::new("debug.close-breakpoint-settings");
/// Chooses in the lists of a condition.
pub(crate) const CHOOSE: CommandId = CommandId::new("debug.choose-breakpoint-condition");
/// The kind of condition that Rustide does not have yet: one on threads and processes (BREAKPOINT-032).
pub(crate) const SET_FILTER: CommandId = CommandId::new("debug.set-breakpoint-filter");

/// The key context of the box, where its shortcut works.
pub(crate) const BOX_KEY_CONTEXT: &str = "BreakpointSettings";

/// The argument with the character of the breakpoint whose box is opened.
const CHARACTER_PARAMETER: CommandParameter = optional(
    CHARACTER,
    "The character at which the breakpoint begins, counted from one. Without it the one at the caret is meant, or else the first one of the line.",
);
/// The argument with the file whose box is meant.
const BOX_FILE_PARAMETER: CommandParameter = CommandParameter {
    name: FILE,
    description: "The path of the source file in whose document the box is open. Without it the active document is meant.",
    kind: ParameterKind::Path,
    is_required: false,
};
/// The argument with the condition that something is chosen for.
pub(crate) const ROW: CommandParameter = optional("row", "The kind that the condition has now: expression or hitCount. It has to be given.");
/// The argument with the kind that is chosen.
pub(crate) const KIND: CommandParameter =
    optional("kind", "The kind that the condition gets: expression or hitCount. Another one than before makes it a condition to edit, without a text.");
/// The argument with the comparison that is chosen.
pub(crate) const COMPARISON: CommandParameter =
    optional("comparison", "The comparison that the condition gets: isTrue or hasChanged for an expression; equal, multiple or atLeast for a hit count.");

/// The parameters of the commands that open the box.
const PLACE_PARAMETERS: &[CommandParameter] = &[FILE_PARAMETER, LINE_PARAMETER, CHARACTER_PARAMETER];
/// The parameter of [`CLOSE`].
const CLOSE_PARAMETERS: &[CommandParameter] = &[BOX_FILE_PARAMETER];
/// The parameters of [`CHOOSE`].
const CHOICE_PARAMETERS: &[CommandParameter] = &[BOX_FILE_PARAMETER, ROW, KIND, COMPARISON];

/// What an agent needs to choose in the lists: a condition is code that runs in the program (BREAKPOINT-088).
const CHOOSES: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// What an agent needs to close the box, which saves what the user has typed (BREAKPOINT-104).
const CLOSES: AgentAccess = AgentAccess::DependsOnState { explanation: "It needs the permission Run Programs while the box has a text that is not saved yet." };

/// What a command says when there is no box that it could act on.
const NO_BOX: &str = "No settings of a breakpoint are open in that document.";

/// The longest time that an exiting Rustide waits until what was typed in the boxes is in the file of the breakpoints.
const WRITING_PATIENCE: Duration = Duration::from_secs(5);

/// What the commands of the box work on.
#[derive(Debug, Clone)]
pub(crate) struct SettingsBoxes {
    /// The breakpoints.
    pub(crate) service: Entity<BreakpointService>,
    /// The documents whose editors show the boxes.
    pub(crate) documents: Entity<DocumentWell>,
    /// The rows of the Breakpoints window.
    view: Entity<BreakpointsView>,
}

/// Returns a parameter that takes any text and can be left out.
const fn optional(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// Returns the box that the document `entry` shows, with the editor that it is in.
pub(crate) fn box_in(entry: &DocumentEntry, app: &App) -> Option<(Entity<EditorView>, Entity<SettingsBox>)> {
    let editor = entry.view().clone().downcast::<EditorView>().ok()?;
    let shown = editor.read(app).embedded_box()?.view.clone().downcast::<SettingsBox>().ok()?;
    Some((editor, shown))
}

impl SettingsBoxes {
    /// Creates what the commands of the box work on: the breakpoints of `view` and the editors of `documents`.
    pub(crate) fn new(view: &Entity<BreakpointsView>, documents: &Entity<DocumentWell>, app: &App) -> Self {
        Self { service: view.read(app).service().clone(), documents: documents.clone(), view: view.clone() }
    }

    /// Opens the box of the breakpoint that `arguments` name for `start`. Without arguments [`SETTINGS`] means the selected row of the Breakpoints window while
    /// the user works there, and otherwise the breakpoint at the caret is meant.
    ///
    /// # Errors
    ///
    /// Returns why no box was opened.
    fn open_named(&self, start: BoxStart, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let is_from_window = start == BoxStart::AsItIs && arguments.is_empty() && ToolWindowInUse::current(app) == Some(BREAKPOINTS_WINDOW);
        let selected = if is_from_window { self.view.read(app).current_breakpoint(app) } else { None };
        let service = self.service.read(app);
        let selected = selected.filter(|id| service.get(*id).is_some_and(|listed| service.may_use(listed, &FileAccess::now(app))));
        let id = if let Some(id) = selected {
            id
        } else {
            let target = BreakpointTarget::of(arguments, &self.documents, app)?;
            let there = target.required_breakpoints(service)?;
            target.breakpoint_at_caret(service).or_else(|| there.first().copied()).ok_or_else(|| target.none_there())?
        };
        self.open(id, start, app)
    }

    /// Opens the box of the breakpoint `id` for `start` below its line, with its document and with the caret at its statement (BREAKPOINT-102).
    ///
    /// # Errors
    ///
    /// Returns why it was not opened, as far as that is known at once. Whatever is found out later is said in the status bar.
    pub(crate) fn open(&self, id: BreakpointId, start: BoxStart, app: &mut App) -> Result<(), String> {
        let path = self.service.read(app).get(id).map(|listed| listed.breakpoint.path.clone()).ok_or("The breakpoint is not there any more.")?;
        let this = self.clone();
        open_if_allowed(&path, app, move |open_app| this.show(id, start, open_app))
    }

    /// Shows the box of the breakpoint `id`, as [`Self::open`] says, to someone who may use its file.
    ///
    /// # Errors
    ///
    /// Returns why it is not shown. A box of another breakpoint whose text makes no sense stays open, for example.
    fn show(&self, id: BreakpointId, start: BoxStart, app: &mut App) -> Result<(), String> {
        let listed = self.service.read(app).get(id).ok_or("The breakpoint is not there any more.")?;
        let (path, place) = (listed.breakpoint.path.clone(), listed.breakpoint.statement.start);
        let open = self.documents.read(app).find(&path).and_then(|entry| box_in(entry, app));
        if let Some((_, other)) = open.filter(|(_, shown)| shown.read(app).id != id) {
            other.update(app, SettingsBox::finish)?;
        }
        open_at_place(&self.documents, &path, Some(place..place), app)?;
        let entry = self.documents.read(app).find(&path).cloned().ok_or("The document of the breakpoint did not open.")?;
        let (service, shown_in) = (self.service.clone(), entry.clone());
        when_loaded(&entry, app, move |ready_app| {
            if let Err(message) = embed(&service, id, start, &shown_in, ready_app) {
                StatusMessage::set(ready_app, message);
            }
        });
        Ok(())
    }

    /// Returns the box that `arguments` name, with its editor: that of a file or else that of the active document.
    ///
    /// # Errors
    ///
    /// Returns that there is none, or that whoever asks may not use the file. That comes first, so that it says nothing of a box (BREAKPOINT-104).
    fn named(&self, arguments: &CommandArguments, app: &App) -> Result<(Entity<EditorView>, Entity<SettingsBox>), String> {
        let documents = self.documents.read(app);
        let entry = if let Some(file) = arguments.get(FILE) {
            FileAccess::now(app).check(Path::new(file), None)?;
            documents.find(Path::new(file))
        } else {
            documents.active()
        };
        let entry = entry.ok_or(NO_BOX)?;
        entry.check_access(app)?;
        box_in(entry, app).ok_or_else(|| NO_BOX.to_owned())
    }

    /// Closes the box that `arguments` name, once what is edited in it was taken over (BREAKPOINT-098).
    ///
    /// # Errors
    ///
    /// Returns that there is none, or why it has to stay.
    fn close(&self, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let (editor, shown) = self.named(arguments, app)?;
        shown.update(app, SettingsBox::finish)?;
        editor.update(app, EditorView::remove_embedded_box);
        Ok(())
    }

    /// Takes over what is edited in every box, because Rustide ends, and returns what ends when the file of the breakpoints has it (BREAKPOINT-098).
    fn finish_all(&self, app: &mut App) -> Task<Result<(), String>> {
        let open: Vec<_> = self.documents.read(app).documents().into_iter().filter_map(|entry| box_in(entry, app)).collect();
        for (_, shown) in open {
            shown.update(app, SettingsBox::finish_for_good);
        }
        self.service.update(app, |service, context| service.finish(context))
    }

    /// Returns what an agent needs to close the box that `arguments` name.
    fn needs_to_close(&self, arguments: &CommandArguments, app: &App) -> Vec<&'static AgentPermission> {
        let has_text = self.named(arguments, app).is_ok_and(|(_, shown)| shown.read(app).has_untaken_text(app));
        if has_text { vec![&RUN_PROGRAMS] } else { Vec::new() }
    }

    /// Chooses what `arguments` say in the lists of a condition (BREAKPOINT-093).
    ///
    /// # Errors
    ///
    /// Returns why that cannot be chosen.
    fn choose(&self, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
        let (_, shown) = self.named(arguments, app)?;
        let kind = |name: &str| ConditionKind::named(name).ok_or("The kind of a condition can be expression or hitCount.");
        let row = kind(arguments.get(ROW.name).ok_or("The argument row is missing.")?)?;
        let new_kind = arguments.get(KIND.name).map(kind).transpose()?;
        let named = |name: &str| ConditionComparison::named(name).ok_or("The comparison can be isTrue, hasChanged, equal, multiple or atLeast.");
        let comparison = arguments.get(COMPARISON.name).map(named).transpose()?;
        if new_kind.is_none() && comparison.is_none() {
            return Err("Give a kind, a comparison or both.".to_owned());
        }
        shown.update(app, |open, context| open.choose(row, new_kind, comparison, context))
    }
}

/// Embeds the box of the breakpoint `id` of `service` in the editor of the document `entry`, prepared for `start`, and gives it the keyboard.
///
/// # Errors
///
/// Returns why not: the document shows no text, or the breakpoint is gone.
fn embed(service: &Entity<BreakpointService>, id: BreakpointId, start: BoxStart, entry: &DocumentEntry, app: &mut App) -> Result<(), String> {
    let editor = entry.view().clone().downcast::<EditorView>().map_err(|_| "This kind of document cannot show the settings of a breakpoint.")?;
    let known = box_in(entry, app).map(|(_, shown)| shown).filter(|shown| shown.read(app).id == id);
    let shown = known.unwrap_or_else(|| app.new(|context| SettingsBox::new(id, service, &editor, context)));
    shown.update(app, |open, context| open.start(start, context))?;
    let embedded = SettingsBox::embedded(&shown, app).ok_or("The breakpoint is not there any more.")?;
    editor.update(app, |view, context| {
        view.embed_box(embedded, context)?;
        view.set_keyboard_inside(true, context);
        Ok(())
    })
}

/// Registers the commands of the box, which act on `boxes`, and what has to be done with open boxes before Rustide ends.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_settings_box_commands(app: &mut App, boxes: &SettingsBoxes) -> Result<(), RegistrationError> {
    let settings =
        Command::new(SETTINGS, "Settings").with_shortcut("F2").with_shortcut_context(BREAKPOINTS_KEY_CONTEXT).with_preferred_context(BREAKPOINTS_KEY_CONTEXT);
    let opening = [
        (settings, BoxStart::AsItIs),
        (Command::new(CONDITIONS, "Conditions...").with_shortcut("Alt+F9, C"), BoxStart::Condition),
        (Command::new(ACTIONS, "Actions..."), BoxStart::Message),
    ];
    for (command, start) in opening {
        let opened = boxes.clone();
        let open: CommandHandler = Rc::new(move |arguments, run_app| opened.open_named(start, arguments, run_app));
        CommandDispatcher::register(app, command.with_parameters(PLACE_PARAMETERS), Some(open))?;
    }
    let closed = boxes.clone();
    let close = Command::new(CLOSE, "Close Breakpoint Settings").with_shortcut("Ctrl+Enter").with_shortcut_context(BOX_KEY_CONTEXT);
    let close = close.with_preferred_context(BOX_KEY_CONTEXT).with_parameters(CLOSE_PARAMETERS).with_agent_access(CLOSES);
    CommandDispatcher::register(app, close, Some(Rc::new(move |arguments, run_app| closed.close(arguments, run_app))))?;
    let asked = boxes.clone();
    CommandDispatcher::set_agent_needs(app, CLOSE, Rc::new(move |arguments, asked_app| Ok(asked.needs_to_close(arguments, asked_app))));
    let chosen = boxes.clone();
    let choose = Command::new(CHOOSE, "Choose Breakpoint Condition").with_parameters(CHOICE_PARAMETERS).with_agent_access(CHOOSES);
    CommandDispatcher::register(app, choose, Some(Rc::new(move |arguments, run_app| chosen.choose(arguments, run_app))))?;
    CommandDispatcher::register(app, Command::new(SET_FILTER, "Set Breakpoint Filter").with_agent_access(AgentAccess::UNDECIDED).not_implemented(), None)?;
    let finished = boxes.clone();
    let finish = Rc::new(move |finish_app: &mut App| finished.finish_all(finish_app));
    register_exit_work(app, ExitWork { name: "Breakpoint Settings", limit: WRITING_PATIENCE, finish })
}
