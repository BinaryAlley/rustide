//! The [`VariablesService`] type.

use std::{
    collections::{HashSet, VecDeque},
    mem,
    path::{Path, PathBuf},
    sync::Arc,
};

use async_channel::Sender;
use gpui::{App, ClipboardItem, Context, Entity, EntityId, Subscription, Task};
use rustide_debug_adapter::{CallFrameId, DebuggedVariable, VariableScope, VariableSetId};
use rustide_editor_view::{CurrentCall, PausePlaces, PlaceInDocument};
use rustide_text::{ByteOffset, TextVersion};
use rustide_user_interface::{
    DebugPhase, DebugService, DebuggedVariables, DocumentWell, EarlierTexts, SelectionChange, Setting, SettingsRegistry, drop_in_background,
};
use rustide_workspace::{PausedFrames, SourcePosition};

use crate::{
    expression_box::ExpressionBox,
    member_list::{MemberList, MemberOwner, PART},
    node_numbers::{MethodNumbers, NodeId, NodeNumbers},
    pause_variables::PauseVariables,
    pointed_variable::{PointedVariable, WishedMembers},
    quick_watch::QuickWatch,
    statement_names::names_of_statements,
    value_editing::ValueEditing,
    variable_column::VariableColumn,
    variable_row::{VariableRow, VariableRowKey},
    variable_rows::{RowSource, VariableRows},
    variables_list::VariablesList,
    variables_view::VariablesView,
    variables_window_kind::VariablesWindowKind,
    watch::Watch,
    watch_holder::WatchHolder,
    watch_lists::{WatchLists, WatchPlace},
    watch_number::PerWatch,
};

/// Whether whole numbers are shown in hexadecimal (VARIABLES-066).
pub(crate) const HEXADECIMAL: Setting<bool> = Setting {
    name: "debug.hexadecimal-display",
    default: false,
    description: "Whether the windows with variables, such as Locals and Autos, show whole numbers in hexadecimal.",
};

/// The name of the variable that stands for the exception that the program is paused at, which Autos always lists.
const EXCEPTION: &str = "$exception";

/// The most variables of a frame that are kept (VARIABLES-061).
const MAXIMUM_VARIABLE_COUNT: u32 = 10_000;

/// The most groups of variables of a frame that are asked for (VARIABLES-061).
const MAXIMUM_GROUP_COUNT: usize = 100;

/// What Autos says while it does not know the statement.
const NO_STATEMENT: &str = "The variables of the statement are listed when its file is open as code that Rustide can read.";

/// Why a row cannot be opened while the program runs.
const ONLY_WHILE_PAUSED: &str = "What is inside can be fetched only while the program is paused.";

/// Why a row below a dimmed watch cannot be opened (VARIABLES-128).
const OF_AN_EARLIER_MOMENT: &str = "This value is of an earlier moment. Evaluate the expression again to look inside.";

/// The frame whose variables are shown, as the debugger told it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownFrame {
    /// The number of the pause.
    pub(crate) pause: u64,
    /// The debugger's name for the frame.
    id: CallFrameId,
    /// The method.
    method: String,
    /// The file, when the debugger knows it.
    pub(crate) path: Option<PathBuf>,
    /// Where the statement begins that the frame is at.
    statement: SourcePosition,
    /// Whether it is the newest call of its thread, which is the current one of a pause until the user chooses another.
    pub(crate) is_newest: bool,
}

impl ShownFrame {
    /// Returns whether both frames are in the same method of the same file.
    pub(crate) fn is_in_method_of(&self, other: &Self) -> bool {
        self.method == other.method && self.path == other.path
    }
}

/// The last newest call of a pause whose variables were listed. Those of the next pause are compared with them (VARIABLES-063).
#[derive(Debug)]
struct NewestCall {
    /// The call.
    frame: ShownFrame,
    /// Its variables.
    variables: Arc<PauseVariables>,
    /// Their numbers, once another method is shown; until then they are among the present ones.
    numbers: Option<MethodNumbers>,
}

/// How the frame that is shown came after the one before it, which decides whether their variables are the same ones (VARIABLES-063).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum FrameChange {
    /// Both are in the same method.
    #[default]
    SameMethod,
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
    owner: Option<MemberOwner>,
}

/// The variables of the frame while the debugger is asked for one group of them after the other. They are shown once all have come.
#[derive(Debug, Default)]
struct FrameVariables {
    /// The groups that are still to be asked for.
    groups: VecDeque<VariableSetId>,
    /// The variables of the groups before: up to one more than are kept, which shows that there are more.
    listed: Vec<DebuggedVariable>,
    /// Whether there are groups that are not asked for.
    has_more_groups: bool,
}

impl FrameVariables {
    /// Creates what is still to be asked for of the groups `scopes`: each group once, and no more than [`MAXIMUM_GROUP_COUNT`].
    fn of(scopes: Vec<VariableScope>) -> Self {
        let mut known = HashSet::new();
        let sets = scopes.into_iter().filter_map(|scope| scope.variables).filter(|set| known.insert(*set));
        let mut groups: VecDeque<VariableSetId> = sets.take(MAXIMUM_GROUP_COUNT.saturating_add(1)).collect();
        let has_more_groups = groups.len() > MAXIMUM_GROUP_COUNT;
        groups.truncate(MAXIMUM_GROUP_COUNT);
        Self { groups, listed: Vec::new(), has_more_groups }
    }

    /// Returns how many variables can still be listed, with the one that shows that there are more.
    fn room(&self) -> u32 {
        MAXIMUM_VARIABLE_COUNT.saturating_add(1).saturating_sub(u32::try_from(self.listed.len()).unwrap_or(u32::MAX))
    }

    /// Returns the next group to ask for, unless there are too many variables already.
    fn next_group(&mut self) -> Option<VariableSetId> {
        if self.room() == 0 { None } else { self.groups.pop_front() }
    }

    /// Adds `variables`, the answer about a group, as far as there is room.
    fn add(&mut self, variables: Vec<DebuggedVariable>) {
        self.listed.extend(variables.into_iter().take(usize::try_from(self.room()).unwrap_or(usize::MAX)));
    }

    /// Returns the variables that are kept, and whether there are more.
    fn finish(mut self) -> (Vec<DebuggedVariable>, bool) {
        let has_more = self.has_more_groups || self.room() == 0;
        self.listed.truncate(usize::try_from(MAXIMUM_VARIABLE_COUNT).unwrap_or(usize::MAX));
        (self.listed, has_more)
    }
}

/// The variables of the current frame of the paused program with what each window shows of them. It follows the debugging session, asks the debugger for the
/// variables at each pause and for members when a row is opened, and never waits for an answer (VARIABLES-060 to VARIABLES-064).
#[derive(Debug)]
pub(crate) struct VariablesService {
    /// The debugging session.
    pub(crate) debug: Entity<DebugService>,
    /// The open documents, which have the text for Autos.
    pub(crate) documents: Entity<DocumentWell>,
    /// The frame that is shown, or was before the program ran on.
    pub(crate) frame: Option<ShownFrame>,
    /// Whether the program is still in the pause of that frame.
    pub(crate) is_paused: bool,
    /// Whether the program is paused and the debugger has not listed the calls yet.
    pub(crate) awaits_frames: bool,
    /// How that frame came after the one before it.
    change: FrameChange,
    /// The numbers of the variables.
    numbers: NodeNumbers,
    /// The variables of the frame.
    pub(crate) shown: PauseVariables,
    /// The variables that were shown before.
    pub(crate) previous: Arc<PauseVariables>,
    /// The newest call that was listed last before the frame that is shown.
    newest: Option<NewestCall>,
    /// The variables with which those of the frame are compared; `None` when nothing counts as changed.
    pub(crate) compared: Option<Arc<PauseVariables>>,
    /// What the debugger is asked for: variables of the frame, and members of them and of the watches.
    asked: Vec<AskedMembers>,
    /// The variables of the frame until all of them have come.
    coming: FrameVariables,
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
    /// What Watch 1 to Watch 4 and the dialog Quick Watch show.
    pub(crate) watch_views: PerWatch<VariablesView>,
    /// The expressions of these with their values.
    pub(crate) watches: WatchLists,
    /// The dialog Quick Watch, while it is open.
    pub(crate) quick_watch: Option<QuickWatch>,
    /// The expressions that were evaluated there in this session.
    pub(crate) earlier_expressions: EarlierTexts,
    /// The value that a user changes, and those that were changed.
    pub(crate) value_editing: ValueEditing,
    /// What the box with the value at the pointer shows.
    pub(crate) boxed: VariablesView,
    /// The value that the box is for, while it is there.
    pub(crate) pointed: Option<PointedVariable>,
    /// The members that the pointer waits for before there is a box.
    pub(crate) wished: Option<WishedMembers>,
    /// The view of that box.
    pub(crate) pointed_view: Option<EntityId>,
    /// Where the statement of the frame was in the open text when that was seen first in the pause, with the version of the text.
    pub(crate) statement_place: Option<(ByteOffset, TextVersion)>,
    /// Where the paused program is in the open documents, for the completion lists of expressions.
    places: PausePlaces,
    /// Those who wait for a change, which they see by the end of their channel.
    pub(crate) waiting: Vec<Sender<()>>,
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
            context.observe(&debug, |this, session, observer_context| {
                this.places.follow(session.read(observer_context), observer_context);
                this.follow_session(observer_context);
            }),
            context.subscribe(&debug, |this, _, answer: &DebuggedVariables, answer_context| this.take_answer(answer.clone(), answer_context)),
            context.observe(documents, |this, _, observer_context| {
                this.places.follow(this.debug.read(observer_context), observer_context);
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
            previous: Arc::default(),
            newest: None,
            compared: None,
            asked: Vec::new(),
            coming: FrameVariables::default(),
            refusal: None,
            names: StatementNames::default(),
            search: None,
            locals: VariablesView::default(),
            autos: VariablesView::default(),
            watch_views: PerWatch::default(),
            watches: WatchLists::default(),
            quick_watch: None,
            earlier_expressions: EarlierTexts::new(),
            value_editing: ValueEditing::default(),
            boxed: VariablesView::default(),
            pointed: None,
            wished: None,
            pointed_view: None,
            statement_place: None,
            places: PausePlaces::default(),
            waiting: Vec::new(),
            last_used: VariablesWindowKind::Locals,
            is_hexadecimal: SettingsRegistry::get(context, &HEXADECIMAL),
            _subscriptions: subscriptions,
        }
    }

    /// Returns what `list` shows.
    pub(crate) fn view(&self, list: impl Into<VariablesList>) -> &VariablesView {
        match list.into() {
            VariablesList::Window(VariablesWindowKind::Locals) => &self.locals,
            VariablesList::Window(VariablesWindowKind::Autos) => &self.autos,
            VariablesList::Window(VariablesWindowKind::Watch(number)) => self.watch_views.of(number),
            VariablesList::Window(VariablesWindowKind::QuickWatch) => self.watch_views.of(WatchHolder::QuickWatch),
            VariablesList::Value => &self.boxed,
        }
    }

    /// Returns what `list` shows, to change it.
    pub(crate) fn view_mut(&mut self, list: impl Into<VariablesList>) -> &mut VariablesView {
        match list.into() {
            VariablesList::Window(VariablesWindowKind::Locals) => &mut self.locals,
            VariablesList::Window(VariablesWindowKind::Autos) => &mut self.autos,
            VariablesList::Window(VariablesWindowKind::Watch(number)) => self.watch_views.of_mut(number),
            VariablesList::Window(VariablesWindowKind::QuickWatch) => self.watch_views.of_mut(WatchHolder::QuickWatch),
            VariablesList::Value => &mut self.boxed,
        }
    }

    /// Returns where the paused program is in the text of an open document (IMMEDIATE-034, VARIABLES-137).
    ///
    /// # Errors
    ///
    /// Returns why there is no such place, as a sentence: the program is not paused, or its current call has no open source.
    pub(crate) fn place_of_pause(&self, app: &App) -> Result<PlaceInDocument, String> {
        let debugger = self.debug.read(app);
        if CurrentCall::of(debugger).is_none() {
            return Err("The program is not paused, so it is not known which names there are.".to_owned());
        }
        self.places.of_current_call(debugger, app)
    }

    /// Returns the open box of an expression in the window `kind`: that of a name, or the one of the dialog.
    pub(crate) fn expression_box(&self, kind: VariablesWindowKind) -> Option<&Entity<ExpressionBox>> {
        match kind {
            VariablesWindowKind::QuickWatch => self.quick_watch.as_ref().map(|open| &open.expression),
            VariablesWindowKind::Locals | VariablesWindowKind::Autos | VariablesWindowKind::Watch(_) => self.text_box(kind)?.expression.as_ref(),
        }
    }

    /// Returns the box of an expression that has a completion list or awaits one. There is one at most, since the list goes with the keyboard.
    pub(crate) fn box_with_list(&self, app: &App) -> Option<Entity<ExpressionBox>> {
        VariablesWindowKind::ALL.into_iter().filter_map(|kind| self.expression_box(kind)).find(|open| open.read(app).has_list()).cloned()
    }

    /// Returns the window that a person or a command used last.
    pub(crate) const fn last_used(&self) -> VariablesWindowKind {
        self.last_used
    }

    /// Notes that `kind` is the window that is used now.
    pub(crate) const fn use_window(&mut self, kind: VariablesWindowKind) {
        self.last_used = kind;
        if let VariablesWindowKind::Watch(number) = kind {
            self.watches.last_used = number;
        }
    }

    /// Returns whether whole numbers are shown in hexadecimal.
    pub(crate) const fn is_hexadecimal(&self) -> bool {
        self.is_hexadecimal
    }

    /// Returns whether something is asked for whose answer changes the rows of the window `kind`.
    pub(crate) fn is_window_fetching(&self, kind: VariablesWindowKind) -> bool {
        kind.holder().map_or_else(|| self.is_fetching(), |holder| self.is_watch_fetching(holder))
    }

    /// Returns whether something is asked for whose answer changes the variables of the frame.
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
        self.select_key(kind, key, change, context);
        Ok(())
    }

    /// Selects the row `key` in the window `kind`, in the way `change` says.
    pub(crate) fn select_key(&mut self, kind: VariablesWindowKind, key: VariableRowKey, change: SelectionChange, context: &mut Context<'_, Self>) {
        let view = self.view_mut(kind);
        let released = view.selection.select(&view.rows, key, change);
        self.after_selecting(kind, released, context);
    }

    /// Selects the empty row of the window `kind` when it has no other and nothing is selected, because the window has the focus now (VARIABLES-080).
    pub(crate) fn select_empty_row(&mut self, kind: VariablesWindowKind, context: &mut Context<'_, Self>) {
        let view = self.view(kind);
        if view.rows.has_empty_row() && view.rows.filled_count() == 0 && view.selection.current(&view.rows).is_none() {
            self.select_key(kind, VariableRowKey::Empty, SelectionChange::Only, context);
        }
    }

    /// Selects all rows of the window `kind` but the empty one.
    pub(crate) fn select_all(&mut self, kind: VariablesWindowKind, context: &mut Context<'_, Self>) {
        let view = self.view_mut(kind);
        let released = view.selection.select_all(&view.rows.without_empty_row());
        self.after_selecting(kind, released, context);
    }

    /// Opens or closes the row that a command calls `text` in `list`. The row that stands for further members fetches the next part of them
    /// (VARIABLES-061).
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: there is no such row, nothing is inside, the row is of the pause before, what is inside cannot be fetched because the
    /// program is not paused, or the next part is being fetched already.
    pub(crate) fn toggle(&mut self, list: impl Into<VariablesList>, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let list = list.into();
        let VariableRow { key, is_expanded, is_dimmed, .. } = *self.view(list).row_called(text)?;
        let id = match (key, is_expanded) {
            (VariableRowKey::Variable(id), Some(_)) | (VariableRowKey::More(id), _) => id,
            (VariableRowKey::Variable(_) | VariableRowKey::Note(_) | VariableRowKey::FrameNote | VariableRowKey::Empty, _) => {
                return Err("This row has nothing inside.".to_owned());
            }
        };
        let watch = self.watch_with(list, key);
        self.check_can_change(watch, is_dimmed)?;
        let members = self.variables_with(watch).list(Some(id));
        let is_known = members.is_some_and(|known| known.is_listed);
        let needs_debugger = matches!(key, VariableRowKey::More(_)) || (is_expanded == Some(false) && !is_known);
        if needs_debugger && !self.is_paused {
            return Err(ONLY_WHILE_PAUSED.to_owned());
        }
        if needs_debugger && watch.is_some_and(|place| self.is_out_of_date(place)) {
            return Err(OF_AN_EARLIER_MOMENT.to_owned());
        }
        let given = members.map_or(0, |known| known.parts);
        if matches!(key, VariableRowKey::More(_)) && self.view(list).expanded.get(&id).is_some_and(|wanted| *wanted > given) {
            return Err("The next members are being fetched already.".to_owned());
        }
        // Closing the row in one window asks for nothing, also when it is open in the other one (VARIABLES-062).
        if is_expanded == Some(false) {
            self.variables_with_mut(watch).forget_failure(id);
        }
        let expanded = &mut self.view_mut(list).expanded;
        match key {
            VariableRowKey::More(_) => {
                let parts = expanded.entry(id).or_insert(1);
                // The other window can have opened the row further already.
                *parts = given.max(*parts).saturating_add(1);
            }
            VariableRowKey::Variable(_) | VariableRowKey::Note(_) | VariableRowKey::FrameNote | VariableRowKey::Empty => {
                if expanded.remove(&id).is_none() {
                    expanded.insert(id, 1);
                }
            }
        }
        if let VariablesList::Window(kind) = list {
            self.use_window(kind);
        }
        self.rebuild(context);
        Ok(())
    }

    /// Returns the watch that the row `key` of `list` belongs to, if it does to one.
    fn watch_with(&self, list: VariablesList, key: VariableRowKey) -> Option<WatchPlace> {
        let VariablesList::Window(kind) = list else { return None };
        let holder = kind.holder()?;
        let VariableRowKey::Variable(id) = self.view(list).rows.root_of(key)?.key else { return None };
        Some(WatchPlace { holder, id })
    }

    /// Returns whether the value of the watch at `place` is of an earlier moment.
    fn is_out_of_date(&self, place: WatchPlace) -> bool {
        self.watches.watch(place).is_some_and(|watch| !watch.is_current())
    }

    /// Returns the variables that have the members of a value: those of `watch`, or those of the frame.
    fn variables_with(&self, watch: Option<WatchPlace>) -> &PauseVariables {
        watch.and_then(|place| self.watches.watch(place)).map_or(&self.shown, Watch::variables)
    }

    /// Returns the variables that take what is fetched of the members of a value: those of `watch`, or those of the frame.
    fn variables_with_mut(&mut self, watch: Option<WatchPlace>) -> &mut PauseVariables {
        watch.and_then(|place| self.watches.watch_mut(place)).map_or(&mut self.shown, |found| &mut found.shown)
    }

    /// Checks whether a row, which `is_dimmed` or not, can be opened and closed. A row of the pause before cannot while the variables of the present one are
    /// awaited: the change would show only once they have come, or never (VARIABLES-062). A row below `watch` can when the value of the watch is an old one, of
    /// which nothing is awaited (VARIABLES-128).
    ///
    /// # Errors
    ///
    /// Returns why not.
    fn check_can_change(&self, watch: Option<WatchPlace>, is_dimmed: bool) -> Result<(), String> {
        if self.is_paused && is_dimmed && !watch.is_some_and(|place| self.is_out_of_date(place)) {
            return Err("This row is of the pause before. The variables of this one are still being fetched.".to_owned());
        }
        if watch.is_none() && !self.is_paused && !self.shown.has_answer() {
            return Err(ONLY_WHILE_PAUSED.to_owned());
        }
        Ok(())
    }

    /// Closes the row that the selected one of the window `kind` is inside of, and selects it (VARIABLES-067).
    ///
    /// # Errors
    ///
    /// Returns that no row is selected, that the selected one is inside of none, or that the rows are of the pause before.
    pub(crate) fn collapse_parent(&mut self, kind: VariablesWindowKind, context: &mut Context<'_, Self>) -> Result<(), String> {
        let shown = self.view(kind);
        let selected = shown.selection.current_selected(&shown.rows).ok_or("No variable is selected.")?;
        let (parent, is_dimmed) = shown.rows.parent_of(selected).map(|row| (row.key, row.is_dimmed)).ok_or("The selected row is inside of no other.")?;
        self.check_can_change(self.watch_with(kind.into(), parent), is_dimmed)?;
        let view = self.view_mut(kind);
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
        self.use_window(kind);
        context.notify();
    }
}

impl VariablesService {
    /// Takes what the session tells: asks for the variables when there is another current frame, dims the rows when the program runs on, and forgets everything
    /// with the session (VARIABLES-007).
    fn follow_session(&mut self, context: &mut Context<'_, Self>) {
        self.follow_phase(context);
        let phase = DebugService::phase(context);
        if phase != DebugPhase::Paused {
            self.close_quick_watch(context);
        }
        if phase == DebugPhase::Stopped {
            self.earlier_expressions = EarlierTexts::new();
            if self.frame.is_some() || self.refusal.is_some() || self.awaits_frames {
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
                self.forget_asked(context);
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
            is_newest: debug.current_frame_index() == Some(0),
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
        self.leave_value_editing(context);
        self.value_editing.set_expressions.clear();
        self.frame = None;
        self.is_paused = false;
        self.awaits_frames = false;
        self.refusal = None;
        self.forget_asked(context);
        self.search = None;
        self.shown = PauseVariables::default();
        self.names = StatementNames::default();
        self.newest = None;
        self.compared = None;
        self.begin_method(context);
        for view in [&mut self.locals, &mut self.autos] {
            view.rows = VariableRows::default();
            view.message = None;
        }
        self.forget_watch_values();
        self.close_value();
        self.wake_waiting();
        context.notify();
    }

    /// Cancels and forgets what the debugger was asked for (DEBUGRUN-027), and forgets the variables that wait for the rest of their frame.
    fn forget_asked(&mut self, context: &mut Context<'_, Self>) {
        self.debug.update(context, |debug, _| debug.cancel_variables());
        self.asked.clear();
        self.coming = FrameVariables::default();
    }

    /// Closes all rows and forgets the variables before, because what comes now is of another method (VARIABLES-063). When it is the method of the newest call
    /// that is kept, its variables have the numbers again that they had there.
    fn begin_method(&mut self, context: &mut Context<'_, Self>) {
        self.change = FrameChange::default();
        self.previous = Arc::default();
        let left = self.numbers.forget();
        if let Some(newest) = &mut self.newest {
            // The first numbers that are forgotten after the call was left are its own.
            let known = newest.numbers.take().unwrap_or(left);
            if self.frame.as_ref().is_some_and(|frame| frame.is_in_method_of(&newest.frame)) {
                self.numbers.restore(known);
            } else {
                newest.numbers = Some(known);
            }
        }
        for view in [&mut self.locals, &mut self.autos] {
            view.expanded.clear();
            let released = view.selection.clear();
            drop_in_background(released, context);
        }
    }

    /// Keeps the variables of the frame that is shown, because another one takes its place. When they were never listed, the rows are still those of the frame
    /// before it, and so is what later ones are compared with, unless that was in another method.
    fn leave_frame(&mut self) {
        let left = mem::take(&mut self.shown);
        let was_listed = left.has_answer();
        if was_listed {
            self.previous = Arc::new(left);
        }
        let Some(frame) = self.frame.as_ref().filter(|frame| frame.is_newest) else { return };
        if was_listed {
            self.newest = Some(NewestCall { frame: frame.clone(), variables: Arc::clone(&self.previous), numbers: None });
        } else if self.newest.as_ref().is_some_and(|newest| !newest.frame.is_in_method_of(frame)) {
            self.newest = None;
        }
    }

    /// Asks for the variables of `frame`, which is the current one now. The rows before stay, dimmed, until these are there (VARIABLES-062).
    fn show_frame(&mut self, frame: ShownFrame, context: &mut Context<'_, Self>) {
        self.begin_watch_frame(&frame, context);
        self.leave_value_editing(context);
        self.value_editing.set_expressions.clear();
        self.leave_frame();
        if !self.frame.as_ref().is_some_and(|before| before.is_in_method_of(&frame)) {
            self.change = FrameChange::OtherMethod;
        }
        // Choosing a call changes no value.
        let is_first_of_pause = frame.is_newest && self.frame.as_ref().is_none_or(|before| before.pause != frame.pause);
        let newest = self.newest.as_ref().filter(|newest| is_first_of_pause && newest.frame.is_in_method_of(&frame));
        self.compared = newest.map(|newest| Arc::clone(&newest.variables));
        self.close_value();
        self.wished = None;
        self.statement_place = None;
        self.frame = Some(frame);
        self.is_paused = true;
        self.refusal = None;
        self.forget_asked(context);
        self.find_names(context);
        self.ask_for_frame(context);
        self.evaluate_next(context);
        self.rebuild(context);
    }

    /// Asks the debugger for the groups of the variables of the frame.
    fn ask_for_frame(&mut self, context: &mut Context<'_, Self>) {
        let Some(id) = self.frame.as_ref().map(|frame| frame.id) else { return };
        self.shown.ask(None);
        if let Err(error) = self.debug.update(context, |debug, debug_context| debug.list_scopes(id, debug_context)) {
            tracing::debug!(%error, "the program ran on before its variables were asked for");
        }
    }

    /// Asks again for what is still missing, because the debugger has let go of what it was asked for and the program is still in the same pause
    /// (DEBUGRUN-027).
    fn ask_again(&mut self, context: &mut Context<'_, Self>) {
        self.forget_asked(context);
        self.shown.forget_asked();
        self.watches.all_mut().for_each(|watch| watch.shown.forget_asked());
        if !self.shown.has_answer() {
            self.ask_for_frame(context);
        }
        self.rebuild(context);
    }

    /// Asks for the variables of the frame again, because an expression can have changed them (IMMEDIATE-013). The rows stay as they are, dimmed, until the new
    /// ones are there, and the open ones stay open (VARIABLES-062). What counts as changed is still what differs from the pause before (VARIABLES-063).
    fn read_again(&mut self, context: &mut Context<'_, Self>) {
        self.begin_watch_change(context);
        if self.shown.has_answer() {
            self.leave_frame();
        } else {
            self.shown.forget_asked();
        }
        self.close_value();
        self.wished = None;
        self.forget_asked(context);
        self.ask_for_frame(context);
        self.evaluate_next(context);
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
                    match owner {
                        Some(MemberOwner { id, watch: None }) => self.take_members(id, variables, context),
                        Some(MemberOwner { id, watch: Some(place) }) => self.take_watch_members((place, id), set, variables, context),
                        None => self.take_group(variables, context),
                    }
                }
            }
            DebuggedVariables::Cancelled => self.ask_again(context),
            DebuggedVariables::Outdated => self.read_again(context),
        }
    }

    /// Asks for the variables of the groups `scopes`, one group after the other, or takes why there are none.
    fn take_scopes(&mut self, scopes: Result<Vec<VariableScope>, String>, context: &mut Context<'_, Self>) {
        match scopes {
            Ok(listed) => {
                self.coming = FrameVariables::of(listed);
                self.ask_next_group(context);
            }
            Err(reason) => self.take_frame(Err(reason), context),
        }
    }

    /// Takes the variables of the group that was asked for, or why there are none.
    fn take_group(&mut self, variables: Result<Vec<DebuggedVariable>, String>, context: &mut Context<'_, Self>) {
        match variables {
            Ok(listed) => {
                self.coming.add(listed);
                self.ask_next_group(context);
            }
            Err(reason) => self.take_frame(Err(reason), context),
        }
    }

    /// Asks for the variables of the next group, or takes those of the frame when that was the last one or there are too many.
    fn ask_next_group(&mut self, context: &mut Context<'_, Self>) {
        if let Some(set) = self.coming.next_group() {
            self.ask(None, set, (0, self.coming.room()), context);
        } else {
            let all = mem::take(&mut self.coming).finish();
            self.take_frame(Ok(all), context);
        }
    }

    /// Asks the debugger for members of `owner`, which are in `set`: after the first `first`, at most `count`.
    fn ask(&mut self, owner: Option<MemberOwner>, set: VariableSetId, (first, count): (u32, u32), context: &mut Context<'_, Self>) {
        self.variables_with_mut(owner.and_then(|value| value.watch)).ask(owner.map(|value| value.id));
        self.asked.push(AskedMembers { set, first, owner });
        if let Err(error) = self.debug.update(context, |debug, debug_context| debug.list_variables(set, first, count, debug_context)) {
            tracing::debug!(%error, "the program ran on before its variables were asked for");
        }
    }

    /// Takes the variables of the frame with whether it has more, or why there are none, and shows them.
    fn take_frame(&mut self, variables: Result<(Vec<DebuggedVariable>, bool), String>, context: &mut Context<'_, Self>) {
        if self.change == FrameChange::OtherMethod {
            self.begin_method(context);
        }
        match variables {
            Ok((listed, has_more)) => self.shown.add_frame(listed, has_more, &mut self.numbers),
            Err(reason) => self.shown.fail(None, reason),
        }
        self.rebuild(context);
    }

    /// Takes the next part of the members of `owner` or why there are none, and shows them.
    fn take_members(&mut self, owner: NodeId, members: Result<Vec<DebuggedVariable>, String>, context: &mut Context<'_, Self>) {
        match members {
            Ok(listed) => self.shown.add_members(owner, listed, &mut self.numbers),
            Err(reason) => self.shown.fail(Some(owner), reason),
        }
        self.rebuild(context);
    }

    /// Makes the rows of the box and of all windows anew, and asks for the members that an open row or the pointer still needs, unless an answer is awaited:
    /// one row comes after the other, so that no more than one request holds up what the user does next (DEBUGRUN-027). Each answer comes here again.
    pub(crate) fn rebuild(&mut self, context: &mut Context<'_, Self>) {
        let of_frame = |id| MemberOwner { id, watch: None };
        let mut missing: Vec<MemberOwner> = self.rebuild_value().into_iter().map(of_frame).collect();
        for kind in VariablesWindowKind::ALL {
            missing.extend(self.rebuild_view(kind));
        }
        self.close_lost_boxes(context);
        missing.extend(self.wished_members().map(of_frame));
        self.ask_for_missing(missing, context);
        self.wake_waiting();
        context.notify();
    }

    /// Asks the debugger for members of the first of the values `missing`, unless an answer is awaited. The variables of the frame come before all members.
    pub(crate) fn ask_for_missing(&mut self, missing: Vec<MemberOwner>, context: &mut Context<'_, Self>) {
        if !self.asked.is_empty() || !self.shown.has_answer() {
            return;
        }
        let next = missing.into_iter().find_map(|owner| {
            let variables = self.variables_with(owner.watch);
            let set = variables.node(owner.id)?.members?;
            Some((owner, set, variables.list(Some(owner.id)).map_or(0, MemberList::fetched)))
        });
        if let Some((owner, set, first)) = next {
            self.ask(Some(owner), set, (first, PART), context);
        }
    }

    /// Makes the rows of the window `kind` anew, and returns the open values of which members have to be fetched.
    fn rebuild_view(&mut self, kind: VariablesWindowKind) -> Vec<MemberOwner> {
        let failure = self.refusal.clone().or_else(|| self.shown.list(None).and_then(|list| list.failure.clone()));
        let names = match (kind, &self.names) {
            (VariablesWindowKind::Watch(number), _) => return self.rebuild_watches(number.into()),
            (VariablesWindowKind::QuickWatch, _) => return self.rebuild_watches(WatchHolder::QuickWatch),
            (VariablesWindowKind::Locals, _) => None,
            (VariablesWindowKind::Autos, StatementNames::Known(names)) => Some(names),
            (VariablesWindowKind::Autos, StatementNames::Unknown) => {
                self.autos.rows = VariableRows::default();
                self.autos.message = failure.or_else(|| self.frame.as_ref().map(|_| NO_STATEMENT.to_owned()));
                return Vec::new();
            }
            (VariablesWindowKind::Autos, StatementNames::Searching) => {
                self.autos.rows = self.autos.rows.dimmed();
                self.autos.message = failure;
                return Vec::new();
            }
        };
        let source = RowSource {
            shown: &self.shown,
            previous: &self.previous,
            compared: self.compared.as_deref(),
            is_paused: self.is_paused,
            expanded: &self.view(kind).expanded,
            set_expressions: &self.value_editing.set_expressions,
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
        missing.into_iter().map(|id| MemberOwner { id, watch: None }).collect()
    }

    /// Looks in the background for the names in the statement that the frame is at, in the text of the open document (VARIABLES-064).
    fn find_names(&mut self, context: &mut Context<'_, Self>) {
        self.search = None;
        let was_unknown = matches!(self.names, StatementNames::Unknown);
        let position = self.frame.as_ref().filter(|_| self.is_paused).and_then(|frame| Some((frame.path.clone()?, frame.statement)));
        let position = position.filter(|(_, statement)| statement.line > 0);
        if self.statement_place.is_none() {
            self.statement_place = position.as_ref().and_then(|(path, statement)| self.place_in_text(path, *statement, context));
        }
        let searched = position.and_then(|(path, statement)| self.search_in(&path, statement, context));
        self.names = if searched.is_some() { StatementNames::Searching } else { StatementNames::Unknown };
        self.search = searched;
        // Typing in another document comes here too, and changes nothing then.
        if self.search.is_some() || !was_unknown {
            self.rebuild(context);
        }
    }

    /// Returns where the statement at `statement` of the file at `path` is in its open text, with the version of the text.
    fn place_in_text(&self, path: &Path, statement: SourcePosition, app: &App) -> Option<(ByteOffset, TextVersion)> {
        let entry = self.documents.read(app).find(path).filter(|entry| !entry.is_loading(app))?;
        let text = entry.text_surface(app).ok().flatten()?.text_snapshot(app)?;
        Some((statement.offset_in(&text)?, text.version()))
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

#[cfg(test)]
#[path = "../tests/unit/variables_service.rs"]
mod tests;
