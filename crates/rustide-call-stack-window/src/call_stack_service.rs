//! The [`CallStackService`] type: what the window shows, without a window (DEBUGRUN-050 to DEBUGRUN-056, DEBUGRUN-112 to DEBUGRUN-117).

use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use rustide_platform::{PathDestination, can_be_local_file};
use rustide_user_interface::{
    BreakpointService, DebugService, DebugServiceError, FileAccess, ListRows as _, ListSelection, SelectionChange, Setting, SettingsRegistry,
};
use serde_json::{Map, Value, json};

use crate::{
    call::Call,
    call_rows::{CallRow, CallRowKey, CallRows},
    call_stack::CallStack,
};

/// Whether each frame of external code has a row of its own.
pub(crate) const EXTERNAL_CODE: Setting<bool> = Setting {
    name: "debug.show-external-code",
    default: false,
    description: "Whether the window Call Stack lists the frames whose source the debugger does not know, instead of one row for each run of them.",
};

/// The frames of the paused program, the rows for them and the one that is selected. Which frame is the current one belongs to the [`DebugService`].
#[derive(Debug)]
pub(crate) struct CallStackService {
    /// The debugging session.
    debug: Entity<DebugService>,
    /// The frames as the session had them last.
    stack: CallStack,
    /// Whether each frame of external code has a row.
    shows_external_code: bool,
    /// The rows.
    rows: CallRows,
    /// The selected row.
    selection: ListSelection<CallRows>,
    /// Where the paths of the frames lead, as far as that has been found out.
    destinations: HashMap<PathBuf, PathDestination>,
    /// Finds out where paths lead.
    following: Option<Task<()>>,
    /// The subscriptions to the session, the breakpoints and the settings.
    _subscriptions: Vec<Subscription>,
}

impl CallStackService {
    /// Creates the service. The breakpoints are followed when their service is registered already.
    pub(crate) fn new(context: &mut Context<'_, Self>) -> Self {
        let debug = DebugService::global(context);
        let mut subscriptions = vec![
            context.observe(&debug, |this, _, observer_context| this.refresh(observer_context)),
            context.observe_global::<SettingsRegistry>(|this, observer_context| {
                let shows_external_code = SettingsRegistry::get(observer_context, &EXTERNAL_CODE);
                if this.shows_external_code != shows_external_code {
                    this.shows_external_code = shows_external_code;
                    this.rebuild(observer_context);
                }
            }),
        ];
        if let Some(breakpoints) = BreakpointService::main(context) {
            subscriptions.push(context.observe(&breakpoints, |this, _, observer_context| this.refresh(observer_context)));
        }
        Self {
            debug,
            stack: CallStack::default(),
            shows_external_code: SettingsRegistry::get(context, &EXTERNAL_CODE),
            rows: CallRows::default(),
            selection: ListSelection::default(),
            destinations: HashMap::new(),
            following: None,
            _subscriptions: subscriptions,
        }
    }

    /// Returns the rows.
    pub(crate) const fn rows(&self) -> &CallRows {
        &self.rows
    }

    /// Returns which row is selected.
    pub(crate) const fn selection(&self) -> &ListSelection<CallRows> {
        &self.selection
    }

    /// Returns the text in place of rows: why the debugger did not list the frames.
    pub(crate) fn message(&self) -> Option<&str> {
        self.stack.refusal.as_deref()
    }

    /// Returns whether each frame of external code has a row.
    pub(crate) const fn shows_external_code(&self) -> bool {
        self.shows_external_code
    }

    /// Takes the frames, the current one and the breakpoints as they are now. At most 1,000 frames are read, once for each change (DEBUGRUN-056).
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let stack = CallStack::of(self.debug.read(context), context);
        if stack == self.stack {
            return;
        }
        self.stack = stack;
        self.follow_paths(context);
        self.rebuild(context);
    }

    /// Makes the rows anew. The row of the frame that was selected stays selected within a pause (DEBUGRUN-114).
    fn rebuild(&mut self, context: &mut Context<'_, Self>) {
        let selected = self.selection.current_selected(&self.rows);
        let earlier_pause = self.rows.key_at(0).map(CallRowKey::pause);
        self.rows = CallRows::of(&self.stack, self.shows_external_code);
        if earlier_pause != self.stack.pause {
            drop(self.selection.clear());
        } else if let Some(key) = selected.and_then(CallRowKey::frame_index).and_then(|index| self.rows.key_of_frame(index)) {
            drop(self.selection.select(&self.rows, key, SelectionChange::Only));
        }
        context.notify();
    }

    /// Finds out in the background where the paths of the frames lead that are new, for what an agent may be told (DEBUGRUN-117). A path is a word of another
    /// program, so nothing is asked about one that is not that of an ordinary file on this computer (DEBUGRUN-081).
    fn follow_paths(&mut self, context: &mut Context<'_, Self>) {
        // While the program runs there is nothing to tell, and the next pause is often in the same files.
        if self.stack.calls.is_empty() {
            return;
        }
        let paths = self.stack.calls.iter().filter_map(|call| call.source.as_ref()).map(|source| Path::new(&source.path));
        let wanted: BTreeSet<&Path> = paths.filter(|path| can_be_local_file(path)).collect();
        self.destinations.retain(|path, _| wanted.contains(path.as_path()));
        let unknown: Vec<PathBuf> = wanted.into_iter().filter(|path| !self.destinations.contains_key(*path)).map(Path::to_path_buf).collect();
        if unknown.is_empty() {
            return;
        }
        let finding = context.background_spawn(async move {
            let follow = |path: PathBuf| {
                let destination = PathDestination::of(&path);
                (path, destination)
            };
            unknown.into_iter().map(follow).collect::<Vec<_>>()
        });
        self.following = Some(context.spawn(async move |service, task_context| {
            let found = finding.await;
            if service.update(task_context, |this, _| this.destinations.extend(found)).is_err() {
                tracing::debug!("the paths of the frames were followed after Rustide had let go of them");
            }
        }));
    }

    /// Returns whether the one with `access` may be told of `call`.
    fn may_tell(&self, call: &Call, access: &FileAccess) -> bool {
        let Some(source) = &call.source else { return true };
        let path = Path::new(&source.path);
        access.is_unrestricted() || self.destinations.get(path).is_some_and(|known| access.check(path, Some(known)).is_ok())
    }

    /// Returns whether the one with `access` may be told of every frame, so that how many are not listed can be told too.
    fn may_tell_all(&self, access: &FileAccess) -> bool {
        access.is_unrestricted() || self.stack.calls.iter().all(|call| self.may_tell(call, access))
    }

    /// Returns the index of the frame that `number` names, counted from one, for whoever a command runs for right now.
    ///
    /// # Errors
    ///
    /// Returns that there is no such frame, in the same words when an agent may not be told of it (DEBUGRUN-117).
    fn frame_index(&self, number: &str, app: &App) -> Result<usize, String> {
        if self.stack.pause.is_none() {
            return Err("There are no frames, because no program is paused in the debugger.".to_owned());
        }
        let access = FileAccess::now(app);
        let index = number.parse::<usize>().ok().and_then(|counted| counted.checked_sub(1));
        let listed = index.filter(|place| self.stack.calls.get(*place).is_some_and(|call| self.may_tell(call, &access)));
        listed.ok_or_else(|| format!("The Call Stack has no frame \"{number}\"."))
    }

    /// Makes the frame `number` the current one (DEBUGRUN-112).
    ///
    /// # Errors
    ///
    /// Returns, as a sentence for the user, that there is no such frame or that the debugger knows no source of it (DEBUGRUN-113).
    pub(crate) fn set_current(&self, number: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let index = self.frame_index(number, context)?;
        self.debug.update(context, |debug, debug_context| debug.choose_frame(index, debug_context)).map_err(|error| match error {
            DebugServiceError::FrameWithoutSource => "This is external code: the debugger knows no source of it that could be shown.".to_owned(),
            other => format!("The current frame did not change: {other}."),
        })
    }

    /// Selects the row that shows the frame `number`, and no other.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence for the user, that there is no such frame.
    pub(crate) fn select(&mut self, number: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let index = self.frame_index(number, context)?;
        if let Some(key) = self.rows.key_of_frame(index) {
            drop(self.selection.select(&self.rows, key, SelectionChange::Only));
            context.notify();
        }
        Ok(())
    }

    /// Returns the frames as state, for whoever reads it (DEBUGRUN-116, DEBUGRUN-117).
    pub(crate) fn state(&self, app: &App) -> Value {
        let mut state = Map::new();
        if let Some(reason) = &self.stack.refusal {
            state.insert("reason".to_owned(), json!(reason));
        } else if self.stack.pause.is_some() {
            let access = FileAccess::now(app);
            let told = self.stack.calls.iter().enumerate().filter(|(_, call)| self.may_tell(call, &access));
            state.insert("frames".to_owned(), told.map(|(index, call)| call.state(index)).collect());
            if self.stack.not_listed_count > 0 && self.may_tell_all(&access) {
                state.insert("notListedCount".to_owned(), json!(self.stack.not_listed_count));
            }
        }
        Value::Object(state)
    }

    /// Returns the rows at `positions` as state, for whoever reads it (DEBUGRUN-116, DEBUGRUN-117).
    pub(crate) fn rows_state(&self, positions: impl Iterator<Item = usize>, app: &App) -> Value {
        let access = FileAccess::now(app);
        let is_told = |row: &&CallRow| match row.key.frame_index() {
            Some(index) => self.stack.calls.get(index).is_some_and(|call| self.may_tell(call, &access)),
            None => self.may_tell_all(&access),
        };
        positions.filter_map(|position| self.rows.row(position)).filter(is_told).map(|row| self.row_state(row)).collect()
    }

    /// Returns `row` as state.
    fn row_state(&self, row: &CallRow) -> Value {
        let mut state = Map::new();
        state.extend(row.key.frame_index().map(|index| ("frame".to_owned(), json!(index.saturating_add(1)))));
        state.insert("mark".to_owned(), json!(row.mark.map_or("", |mark| mark.meaning())));
        state.insert("name".to_owned(), json!(row.name));
        state.insert("language".to_owned(), json!(row.language));
        state.insert("isDimmed".to_owned(), json!(row.is_faded));
        state.insert("isSelected".to_owned(), json!(self.selection.contains(row.key)));
        Value::Object(state)
    }
}
