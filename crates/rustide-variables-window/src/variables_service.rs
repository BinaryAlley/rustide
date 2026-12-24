//! The [`VariablesService`] type.

use std::{
    collections::HashSet,
    mem,
    path::{Path, PathBuf},
};

use gpui::{App, ClipboardItem, Context, Entity, Subscription, Task};
use rustide_debug_adapter::{CallFrameId, DebuggedVariable, VariableScope, VariableSetId};
use rustide_user_interface::{DebugPhase, DebugService, DebuggedVariables, DocumentWell, SelectionChange, Setting, SettingsRegistry, drop_in_background};
use rustide_workspace::{PausedFrames, SourcePosition};

use crate::{
    member_list::{MemberList, PART},
    node_numbers::{NodeId, NodeNumbers},
    pause_variables::PauseVariables,
    statement_names::names_of_statements,
    variable_column::VariableColumn,
    variable_row::{VariableRow, VariableRowKey},
    variable_rows::{RowSource, VariableRows},
    variables_view::VariablesView,
    variables_window_kind::VariablesWindowKind,
};

/// Whether whole numbers are shown in hexadecimal (VARIABLES-066).
pub(crate) const HEXADECIMAL: Setting<bool> = Setting {
    name: "debug.hexadecimal-display",
    default: false,
    description: "Whether the windows with variables, such as Locals and Autos, show whole numbers in hexadecimal.",
};

/// The name of the variable that stands for the exception that the program is paused at, which Autos always lists.
const EXCEPTION: &str = "$exception";

/// What Autos says while it does not know the statement.
const NO_STATEMENT: &str = "The variables of the statement are listed when its file is open as code that Rustide can read.";

/// The frame whose variables are shown, as the debugger told it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ShownFrame {
    /// The number of the pause.
    pause: u64,
    /// The debugger's name for the frame.
    id: CallFrameId,
    /// The method.
    method: String,
    /// The file, when the debugger knows it.
    path: Option<PathBuf>,
    /// Where the statement begins that the frame is at.
    statement: SourcePosition,
}

/// How the frame that is shown came after the one before it, which decides whether their variables are the same ones (VARIABLES-063).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum FrameChange {
    /// The program paused again in the same method.
    #[default]
    NextPause,
    /// The user chose another call of the same method in the same pause, so no value has changed.
    OtherCall,
    /// The frame is in another method. All rows are closed as soon as its variables are there.
    OtherMethod,
}

/// The names of the variables that Autos lists.
#[derive(Debug, Default)]
enum StatementNames {
    /// They are being looked for.
    #[default]
    Searching,
    /// The text with the statement is not there.
    Unknown,
    /// They are known.
    Known(HashSet<String>),
}

/// Members that the debugger was asked for and has not answered yet.
#[derive(Debug)]
struct AskedMembers {
    /// The set that holds them.
    set: VariableSetId,
    /// How many of the first ones are left out.
    first: u32,
    /// The value that they are inside of; `None` for the variables of the frame.
    owner: Option<NodeId>,
}

/// The variables of the current frame of the paused program with what each window shows of them. It follows the debugging session, asks the debugger for the
/// variables at each pause and for members when a row is opened, and never waits for an answer (VARIABLES-060 to VARIABLES-064).
#[derive(Debug)]
pub(crate) struct VariablesService {
    /// The debugging session.
    debug: Entity<DebugService>,
    /// The open documents, which have the text for Autos.
    documents: Entity<DocumentWell>,
    /// The frame that is shown, or was before the program ran on.
    frame: Option<ShownFrame>,
    /// Whether the program is still in the pause of that frame.
    is_paused: bool,
    /// Whether the program is paused and the debugger has not listed the calls yet.
    awaits_frames: bool,
    /// How that frame came after the one before it.
    change: FrameChange,
    /// The numbers of the variables.
    numbers: NodeNumbers,
    /// The variables of the frame.
    shown: PauseVariables,
    /// The variables of the pause before.
    previous: PauseVariables,
    /// What the debugger is asked for.
    asked: Vec<AskedMembers>,
    /// Why there are no frames.
    refusal: Option<String>,
    /// What Autos lists.
    names: StatementNames,
    /// Looks for the names of the statement.
    search: Option<Task<()>>,
    /// What Locals shows.
    locals: VariablesView,
    /// What Autos shows.
    autos: VariablesView,
    /// The window that was used last.
    last_used: VariablesWindowKind,
    /// Whether whole numbers are shown in hexadecimal.
    is_hexadecimal: bool,
    /// The subscriptions to the session, its answers, the documents and the settings.
    _subscriptions: [Subscription; 4],
}

impl VariablesService {
    /// Creates the service, which finds the text of statements in `documents`.
    pub(crate) fn new(documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let debug = DebugService::global(context);
        let subscriptions = [
            context.observe(&debug, |this, _, observer_context| this.follow_session(observer_context)),
            context.subscribe(&debug, |this, _, answer: &DebuggedVariables, answer_context| this.take_answer(answer.clone(), answer_context)),
            context.observe(documents, |this, _, observer_context| {
                // While the names are known, a change of an open text costs nothing here.
                if matches!(this.names, StatementNames::Unknown) {
                    this.find_names(observer_context);
                }
            }),
            context.observe_global::<SettingsRegistry>(|this, observer_context| {
                let is_hexadecimal = SettingsRegistry::get(observer_context, &HEXADECIMAL);
                if mem::replace(&mut this.is_hexadecimal, is_hexadecimal) != is_hexadecimal {
                    this.rebuild(observer_context);
                }
            }),
        ];
        Self {
            debug,
            documents: documents.clone(),
            frame: None,
            is_paused: false,
            awaits_frames: false,
            change: FrameChange::default(),
            numbers: NodeNumbers::default(),
            shown: PauseVariables::default(),
            previous: PauseVariables::default(),
            asked: Vec::new(),
            refusal: None,
            names: StatementNames::default(),
            search: None,
            locals: VariablesView::default(),
            autos: VariablesView::default(),
            last_used: VariablesWindowKind::Locals,
            is_hexadecimal: SettingsRegistry::get(context, &HEXADECIMAL),
            _subscriptions: subscriptions,
        }
    }

    /// Returns what the window `kind` shows.
    pub(crate) const fn view(&self, kind: VariablesWindowKind) -> &VariablesView {
        match kind {
            VariablesWindowKind::Locals => &self.locals,
            VariablesWindowKind::Autos => &self.autos,
        }
    }

    /// Returns what the window `kind` shows, to change it.
    const fn view_mut(&mut self, kind: VariablesWindowKind) -> &mut VariablesView {
        match kind {
            VariablesWindowKind::Locals => &mut self.locals,
            VariablesWindowKind::Autos => &mut self.autos,
        }
    }

    /// Returns the window that a person or a command used last.
    pub(crate) const fn last_used(&self) -> VariablesWindowKind {
        self.last_used
    }

    /// Notes that `kind` is the window that is used now.
    pub(crate) const fn use_window(&mut self, kind: VariablesWindowKind) {
        self.last_used = kind;
    }

    /// Returns whether whole numbers are shown in hexadecimal.
    pub(crate) const fn is_hexadecimal(&self) -> bool {
        self.is_hexadecimal
    }

    /// Returns whether something is asked for whose answer changes the rows.
    pub(crate) fn is_fetching(&self) -> bool {
        self.awaits_frames || (self.is_paused && (!self.shown.has_answer() || self.shown.is_fetching()))
    }

    /// Selects the row that a command calls `text` in the window `kind`, in the way `change` says.
    ///
    /// # Errors
    ///
    /// Returns that there is no such row.
    pub(crate) fn select(&mut self, kind: VariablesWindowKind, text: &str, change: SelectionChange, context: &mut Context<'_, Self>) -> Result<(), String> {
        let view = self.view_mut(kind);
        let key = view.row_called(text)?.key;
        let released = view.selection.select(&view.rows, key, change);
        self.after_selecting(kind, released, context);
        Ok(())
    }

    /// Selects all rows of the window `kind`.
    pub(crate) fn select_all(&mut self, kind: VariablesWindowKind, context: &mut Context<'_, Self>) {
        let view = self.view_mut(kind);
        let released = view.selection.select_all(&view.rows);
        self.after_selecting(kind, released, context);
    }

    /// Opens or closes the row that a command calls `text` in the window `kind`. The row that stands for further members fetches the next part of them
    /// (VARIABLES-061).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: there is no such row, nothing is inside, or what is inside cannot be fetched because the program is not paused.
    pub(crate) fn toggle(&mut self, kind: VariablesWindowKind, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let VariableRow { key, is_expanded, .. } = *self.view(kind).row_called(text)?;
        let id = match (key, is_expanded) {
            (VariableRowKey::Variable(id), Some(_)) | (VariableRowKey::More(id), _) => id,
            (VariableRowKey::Variable(_) | VariableRowKey::Note(_), _) => return Err("This row has nothing inside.".to_owned()),
        };
        let is_known = self.shown.list(Some(id)).is_some_and(|list| list.is_listed);
        let needs_debugger = matches!(key, VariableRowKey::More(_)) || (is_expanded == Some(false) && !is_known);
        if needs_debugger && !self.is_paused {
            return Err("What is inside can be fetched only while the program is paused.".to_owned());
        }
        self.shown.forget_failure(id);
        let expanded = &mut self.view_mut(kind).expanded;
        match key {
            VariableRowKey::More(_) => {
                let parts = expanded.entry(id).or_insert(1);
                *parts = parts.saturating_add(1);
            }
            VariableRowKey::Variable(_) | VariableRowKey::Note(_) => {
                if expanded.remove(&id).is_none() {
                    expanded.insert(id, 1);
                }
            }
        }
        self.last_used = kind;
        self.rebuild(context);
        Ok(())
    }

    /// Closes the row that the selected one of the window `kind` is inside of, and selects it (VARIABLES-067).
    ///
    /// # Errors
    ///
    /// Returns that no row is selected, or that the selected one is inside of none.
    pub(crate) fn collapse_parent(&mut self, kind: VariablesWindowKind, context: &mut Context<'_, Self>) -> Result<(), String> {
        let view = self.view_mut(kind);
        let selected = view.selection.current_selected(&view.rows).ok_or("No variable is selected.")?;
        let parent = view.rows.parent_of(selected).map(|row| row.key).ok_or("The selected row is inside of no other.")?;
        if let VariableRowKey::Variable(id) = parent {
            view.expanded.remove(&id);
        }
        let released = view.selection.select(&view.rows, parent, SelectionChange::Only);
        self.after_selecting(kind, released, context);
        self.rebuild(context);
        Ok(())
    }

    /// Puts the selected rows of the window `kind` on the clipboard, with what they say in `columns` (VARIABLES-067).
    ///
    /// # Errors
    ///
    /// Returns that no variable is selected.
    pub(crate) fn copy(&self, kind: VariablesWindowKind, columns: &[VariableColumn], app: &App) -> Result<(), String> {
        app.write_to_clipboard(ClipboardItem::new_string(self.view(kind).selected_text(columns)?));
        Ok(())
    }

    /// Frees what a selection let go of, and shows the window `kind` as it is now.
    fn after_selecting(&mut self, kind: VariablesWindowKind, released: Option<VariableRows>, context: &mut Context<'_, Self>) {
        drop_in_background(released, context);
        self.last_used = kind;
        context.notify();
    }
}

impl VariablesService {
    /// Takes what the session tells: asks for the variables when there is another current frame, dims the rows when the program runs on, and forgets everything
    /// with the session (VARIABLES-007).
    fn follow_session(&mut self, context: &mut Context<'_, Self>) {
        if DebugService::phase(context) == DebugPhase::Stopped {
            if self.frame.is_some() || self.refusal.is_some() {
                self.forget_everything(context);
            }
            return;
        }
        let debug = self.debug.read(context);
        let paused = debug.paused_frames();
        let awaits_frames = matches!(paused, Some((_, PausedFrames::Unknown)));
        let Some((pause, frames)) = paused.filter(|_| !awaits_frames) else {
            let was_awaiting = mem::replace(&mut self.awaits_frames, awaits_frames);
            if mem::take(&mut self.is_paused) || self.refusal.is_some() || was_awaiting != awaits_frames {
                self.refusal = None;
                self.asked.clear();
                self.rebuild(context);
            }
            return;
        };
        let current = debug.current_frame().map(|frame| ShownFrame {
            pause,
            id: frame.id,
            method: frame.name.clone(),
            path: frame.source.as_ref().map(|source| PathBuf::from(&source.path)),
            statement: SourcePosition { line: frame.line, column: (frame.column > 0).then_some(frame.column) },
        });
        let refusal = match frames {
            PausedFrames::Refused { reason } => Some(reason.clone()),
            PausedFrames::Unknown | PausedFrames::Listed { .. } => None,
        };
        self.awaits_frames = false;
        if let Some(frame) = current {
            if !self.is_paused || self.frame.as_ref() != Some(&frame) {
                self.show_frame(frame, context);
            }
        } else if refusal.is_some() && self.refusal != refusal {
            self.refusal = refusal;
            self.rebuild(context);
        }
    }

    /// Forgets the variables, the open rows and what is selected.
    fn forget_everything(&mut self, context: &mut Context<'_, Self>) {
        self.frame = None;
        self.is_paused = false;
        self.awaits_frames = false;
        self.refusal = None;
        self.asked.clear();
        self.search = None;
        self.shown = PauseVariables::default();
        self.names = StatementNames::default();
        self.begin_method(context);
        for kind in VariablesWindowKind::ALL {
            let view = self.view_mut(kind);
            view.rows = VariableRows::default();
            view.message = None;
        }
        context.notify();
    }

    /// Closes all rows and forgets the variables before, because what comes now is of another method (VARIABLES-063).
    fn begin_method(&mut self, context: &mut Context<'_, Self>) {
        self.change = FrameChange::default();
        self.previous = PauseVariables::default();
        self.numbers.forget();
        for kind in VariablesWindowKind::ALL {
            let view = self.view_mut(kind);
            view.expanded.clear();
            let released = view.selection.clear();
            drop_in_background(released, context);
        }
    }

    /// Asks for the variables of `frame`, which is the current one now. The rows before stay, dimmed, until these are there (VARIABLES-062).
    fn show_frame(&mut self, frame: ShownFrame, context: &mut Context<'_, Self>) {
        let is_same_method = self.frame.as_ref().is_some_and(|before| before.method == frame.method && before.path == frame.path);
        let is_same_pause = self.frame.as_ref().is_some_and(|before| before.pause == frame.pause);
        let before = mem::take(&mut self.shown);
        // When the frame before was never listed, the rows are still those of the one before that, and so is what has changed since.
        let was_listed = before.has_answer();
        if was_listed {
            self.previous = before;
        }
        self.change = match self.change {
            _ if !is_same_method => FrameChange::OtherMethod,
            FrameChange::OtherMethod => FrameChange::OtherMethod,
            FrameChange::NextPause | FrameChange::OtherCall if is_same_pause => FrameChange::OtherCall,
            FrameChange::NextPause | FrameChange::OtherCall if was_listed => FrameChange::NextPause,
            FrameChange::NextPause | FrameChange::OtherCall => self.change,
        };
        let id = frame.id;
        self.frame = Some(frame);
        self.is_paused = true;
        self.refusal = None;
        self.asked.clear();
        self.shown.ask(None);
        self.find_names(context);
        if let Err(error) = self.debug.update(context, |debug, debug_context| debug.list_scopes(id, debug_context)) {
            tracing::debug!(%error, "the program ran on before its variables were asked for");
        }
        self.rebuild(context);
    }

    /// Takes what the debugger answered, unless it is for what is not shown any more (AGENTS.md rule 25).
    fn take_answer(&mut self, answer: DebuggedVariables, context: &mut Context<'_, Self>) {
        if !self.is_paused {
            return;
        }
        match answer {
            DebuggedVariables::Scopes { frame_id, scopes } => {
                // A call that is chosen, left and chosen again is asked for twice.
                if self.frame.as_ref().is_some_and(|frame| frame.id == frame_id) && !self.shown.has_answer() && self.asked.is_empty() {
                    self.take_scopes(scopes, context);
                }
            }
            DebuggedVariables::Members { set, first, variables } => {
                if let Some(position) = self.asked.iter().position(|asked| asked.set == set && asked.first == first) {
                    let AskedMembers { owner, .. } = self.asked.remove(position);
                    self.take_members(owner, variables, context);
                }
            }
        }
    }

    /// Asks for the variables of the first of `scopes`, which is that of the frame's variables.
    fn take_scopes(&mut self, scopes: Result<Vec<VariableScope>, String>, context: &mut Context<'_, Self>) {
        match scopes.map(|listed| listed.first().and_then(|scope| scope.variables)) {
            Ok(Some(set)) => self.ask(None, set, 0, context),
            Ok(None) => self.take_members(None, Ok(Vec::new()), context),
            Err(reason) => self.take_members(None, Err(reason), context),
        }
    }

    /// Asks the debugger for the next members of `owner`, which are in `set`, after the first `first`.
    fn ask(&mut self, owner: Option<NodeId>, set: VariableSetId, first: u32, context: &mut Context<'_, Self>) {
        self.shown.ask(owner);
        self.asked.push(AskedMembers { set, first, owner });
        let count = if owner.is_some() { PART } else { 0 };
        if let Err(error) = self.debug.update(context, |debug, debug_context| debug.list_variables(set, first, count, debug_context)) {
            tracing::debug!(%error, "the program ran on before its variables were asked for");
        }
    }

    /// Takes the members of `owner` or why there are none, and shows them.
    fn take_members(&mut self, owner: Option<NodeId>, variables: Result<Vec<DebuggedVariable>, String>, context: &mut Context<'_, Self>) {
        if owner.is_none() && self.change == FrameChange::OtherMethod {
            self.begin_method(context);
        }
        match variables {
            Ok(listed) => self.shown.add(owner, listed, &mut self.numbers),
            Err(reason) => self.shown.fail(owner, reason),
        }
        self.rebuild(context);
    }

    /// Makes the rows of both windows anew, and asks for the members that open rows still need.
    fn rebuild(&mut self, context: &mut Context<'_, Self>) {
        let mut missing = Vec::new();
        for kind in VariablesWindowKind::ALL {
            missing.extend(self.rebuild_view(kind));
        }
        for id in missing {
            let set = self.shown.node(id).and_then(|variable| variable.members);
            let list = self.shown.list(Some(id));
            // Both windows can have the same row open.
            if let Some(set) = set.filter(|_| list.is_none_or(|known| !known.is_asked)) {
                let first = list.map_or(0, MemberList::fetched);
                self.ask(Some(id), set, first, context);
            }
        }
        context.notify();
    }

    /// Makes the rows of the window `kind` anew, and returns the open values of which members have to be fetched.
    fn rebuild_view(&mut self, kind: VariablesWindowKind) -> Vec<NodeId> {
        let names = match (kind, &self.names) {
            (VariablesWindowKind::Locals, _) => None,
            (VariablesWindowKind::Autos, StatementNames::Known(names)) => Some(names),
            (VariablesWindowKind::Autos, StatementNames::Unknown) => {
                self.autos.rows = VariableRows::default();
                self.autos.message = self.refusal.clone().or_else(|| self.frame.as_ref().map(|_| NO_STATEMENT.to_owned()));
                return Vec::new();
            }
            (VariablesWindowKind::Autos, StatementNames::Searching) => {
                self.autos.rows = self.autos.rows.dimmed();
                self.autos.message.clone_from(&self.refusal);
                return Vec::new();
            }
        };
        let failure = self.refusal.clone().or_else(|| self.shown.list(None).and_then(|list| list.failure.clone()));
        let source = RowSource {
            shown: &self.shown,
            previous: &self.previous,
            is_comparable: self.change == FrameChange::NextPause,
            is_paused: self.is_paused,
            expanded: &self.view(kind).expanded,
            names,
            is_hexadecimal: self.is_hexadecimal,
        };
        let (rows, missing) = if failure.is_some() {
            (VariableRows::default(), Vec::new())
        } else if self.shown.has_answer() {
            VariableRows::of(source)
        } else {
            (self.view(kind).rows.dimmed(), Vec::new())
        };
        let view = self.view_mut(kind);
        view.rows = rows;
        view.message = failure;
        missing
    }

    /// Looks in the background for the names in the statement that the frame is at, in the text of the open document (VARIABLES-064).
    fn find_names(&mut self, context: &mut Context<'_, Self>) {
        self.search = None;
        let was_unknown = matches!(self.names, StatementNames::Unknown);
        let position = self.frame.as_ref().filter(|_| self.is_paused).and_then(|frame| Some((frame.path.clone()?, frame.statement)));
        let searched = position.filter(|(_, statement)| statement.line > 0).and_then(|(path, statement)| self.search_in(&path, statement, context));
        self.names = if searched.is_some() { StatementNames::Searching } else { StatementNames::Unknown };
        self.search = searched;
        // Typing in another document comes here too, and changes nothing then.
        if self.search.is_some() || !was_unknown {
            self.rebuild(context);
        }
    }

    /// Returns the task that looks for the names of the statement at `statement` of the file at `path`, or `None` when no open document has its text.
    fn search_in(&self, path: &Path, statement: SourcePosition, context: &mut Context<'_, Self>) -> Option<Task<()>> {
        let entry = self.documents.read(context).find(path).filter(|entry| !entry.is_loading(context))?;
        let surface = entry.text_surface(context).ok().flatten()?;
        let provider = surface.structure_provider(context).filter(|provider| provider.knows_pause_places())?;
        let text = surface.text_snapshot(context)?;
        let finding = context.background_executor().spawn(async move {
            let offset = statement.offset_in(&text)?;
            let mut names = names_of_statements(&text, &provider.pause_places(&text)?, offset);
            names.insert(EXCEPTION.to_owned());
            Some(names)
        });
        Some(context.spawn(async move |service, task_context| {
            let found = finding.await;
            let taking = service.update(task_context, |this, update_context| {
                this.names = found.map_or(StatementNames::Unknown, StatementNames::Known);
                this.rebuild(update_context);
            });
            if taking.is_err() {
                tracing::debug!("the names of a statement were found after Rustide had let go of its variables");
            }
        }))
    }
}
