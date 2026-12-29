//! The value at the pointer: which variable a place in a text stands for, and the box that shows it, for as long as the pause lasts (VARIABLES-100 to
//! VARIABLES-107).

use std::{
    mem,
    rc::{Rc, Weak},
    sync::Arc,
    time::Duration,
};

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, AsyncApp, Context, Entity, FutureExt as _, Subscription, Task};
use rustide_editor::NamedValue;
use rustide_text::{Bias, ByteOffset};
use rustide_user_interface::{
    PointedText, PointedValue, PointedValues, RegistrationError, Setting, SettingsRegistry, TextSurfaceHandle, ValueEnding, ValueRequester,
    register_pointed_values,
};

use crate::{
    named_variable::{NamedVariable, find_named},
    node_numbers::NodeId,
    value_box::ValueBox,
    variable_rows::{RowSource, VariableRows},
    variables_list::VariablesList,
    variables_service::{ShownFrame, VariablesService},
    variables_view::VariablesView,
};

/// Whether the box stays when the pointer goes elsewhere while a row in it is open (OPTDEBUG-032).
pub(crate) const KEEP_EXPANDED_OPEN: Setting<bool> = Setting {
    name: "debug.keep-expanded-values-open",
    default: false,
    description: "Whether the box with the value at the pointer stays while a row in it is open, until the user clicks outside of it.",
};

/// What the box says when a command asked for a place without a name.
const NO_NAME: &str = "There is no name here that has a value in the current call of the paused program.";

/// What the box says while the members on the way to the value are fetched.
const LOADING: &str = "Loading...";

/// How long the pointer waits for a value that is being fetched before the box opens without it (VARIABLES-103).
const PATIENCE: Duration = Duration::from_millis(300);

/// The members that the pointer waits for before there is a box.
#[derive(Debug)]
pub(crate) struct WishedMembers {
    /// The variable or member that has them.
    owner: NodeId,
    /// What is gone as soon as the pointer has gone on, or the box has opened.
    asker: Weak<()>,
}

/// How it goes on with a request for a value.
enum ValueStep {
    /// This is the answer.
    Done(Option<PointedValue>),
    /// It is being fetched. The channel closes when something has changed.
    Wait(Receiver<()>),
}

/// What the box shows.
#[derive(Debug)]
pub(crate) struct PointedVariable {
    /// Who asked for it.
    requester: ValueRequester,
    /// The expression; `None` when there is no name where a command asked for one.
    named: Option<NamedValue>,
    /// What it says in the text.
    label: String,
    /// Tells the editor that there is no value, or that it is out of date when it is dropped.
    ending: Sender<ValueEnding>,
    /// Hears of the editor letting go of the box.
    _release: Subscription,
}

/// What was found in the text for a request.
struct FoundName {
    /// The expression.
    named: NamedValue,
    /// The frame for which it was looked for.
    frame: ShownFrame,
}

/// Makes `service` the feature that has the values at the pointer.
///
/// # Errors
///
/// Returns [`RegistrationError::PointedValuesTaken`] when another feature is.
pub(crate) fn register_values(app: &mut App, service: &Entity<VariablesService>) -> Result<(), RegistrationError> {
    let (present, found) = (service.clone(), service.clone());
    let values = PointedValues {
        is_there: Rc::new(move |presence_app| present.read(presence_app).is_in_pause()),
        find: Rc::new(move |text, find_app| find(&found, text, find_app)),
    };
    register_pointed_values(app, values)
}

/// Returns the task that finds the value of the place `text`, once the variables of the pause are there.
fn find(service: &Entity<VariablesService>, text: PointedText, app: &App) -> Task<Option<PointedValue>> {
    // Whether an agent may have the text is checked here, while its command runs.
    let entry = service.read(app).documents.read(app).find(&text.path);
    let Some(surface) = entry.and_then(|document| document.text_surface(app).ok().flatten()) else { return Task::ready(None) };
    let asked = service.clone();
    app.spawn(async move |task_context| {
        while let Some(change) = asked.update(task_context, |this, _| this.change_to_wait_for()) {
            // Nothing is ever sent: the channel closes with the change.
            change.recv().await.unwrap_or_default();
        }
        let found = find_name(&asked, &text, &surface, task_context).await;
        wait_for_value(&asked, &text, found, task_context).await
    })
}

/// Returns the value `found` of the place `text`, once its members are fetched or the pointer has waited for them long enough.
async fn wait_for_value(service: &Entity<VariablesService>, text: &PointedText, found: Option<FoundName>, task_context: &mut AsyncApp) -> Option<PointedValue> {
    let executor = task_context.background_executor().clone();
    // It is gone with this future, which the editor drops when the pointer goes on.
    let asker = Rc::new(());
    let mut patience_ends = None;
    let mut is_late = false;
    loop {
        match service.update(task_context, |this, context| this.next_step(text, found.as_ref(), (&asker, is_late), context)) {
            ValueStep::Done(value) => return value,
            ValueStep::Wait(change) => {
                let now = executor.now();
                let end = *patience_ends.get_or_insert(now + PATIENCE);
                is_late = change.recv().with_timeout(end.saturating_duration_since(now), &executor).await.is_err();
            }
        }
    }
}

/// Returns what the place `text`, whose document has `surface`, names in the current frame of `service`.
async fn find_name(service: &Entity<VariablesService>, text: &PointedText, surface: &TextSurfaceHandle, task_context: &mut AsyncApp) -> Option<FoundName> {
    let (frame, statement) = task_context.update(|app| service.read(app).frame_in(text, surface, app))?;
    let (provider, snapshot, position) = (Arc::clone(&text.provider), text.snapshot.clone(), text.position);
    let finding = task_context.background_executor().spawn(async move { provider.named_value(&snapshot, position, statement) });
    Some(FoundName { named: finding.await?, frame })
}

impl VariablesService {
    /// Returns whether the program is paused, so that names have values.
    const fn is_in_pause(&self) -> bool {
        self.is_paused || self.awaits_frames
    }

    /// Returns what closes when something has changed, while the variables of the pause are still coming.
    fn change_to_wait_for(&mut self) -> Option<Receiver<()>> {
        let is_coming = self.awaits_frames || (self.is_paused && !self.shown.has_answer());
        is_coming.then(|| self.next_change())
    }

    /// Returns what closes when something has changed.
    fn next_change(&mut self) -> Receiver<()> {
        let (sender, receiver) = async_channel::bounded(1);
        // Those who have gone on wait for nothing.
        self.waiting.retain(|waiting| !waiting.is_closed());
        self.waiting.push(sender);
        receiver
    }

    /// Returns the current frame and where its statement is in `text`, whose document has `surface`; `None` when the frame is in another file, or when the
    /// text has changed since it was asked with.
    fn frame_in(&self, text: &PointedText, surface: &TextSurfaceHandle, app: &App) -> Option<(ShownFrame, ByteOffset)> {
        let frame = self.frame.as_ref().filter(|_| self.is_paused)?;
        let documents = self.documents.read(app);
        let is_same_file = documents.find(frame.path.as_ref()?)?.path() == documents.find(&text.path)?.path();
        let (offset, version) = self.statement_place.filter(|_| is_same_file)?;
        let is_same_text = surface.text_snapshot(app)?.version() == text.snapshot.version();
        let statement = surface.map_offset(offset, version, Bias::Right, app).filter(|_| is_same_text)?;
        Some((frame.clone(), statement))
    }

    /// Returns how it goes on with the request for `found` at the place `text`. For the pointer the members on the way are fetched first, for as long as
    /// `asker` is there, and there is a box when the value has come or `is_late` says that the pointer has waited long enough. For a command there always is
    /// one while the program is paused (VARIABLES-103).
    fn next_step(&mut self, text: &PointedText, found: Option<&FoundName>, (asker, is_late): (&Rc<()>, bool), context: &mut Context<'_, Self>) -> ValueStep {
        let is_current = |name: &&FoundName| self.is_paused && self.frame.as_ref() == Some(&name.frame);
        let named = found.filter(is_current).map(|name| name.named.clone());
        if text.requester == ValueRequester::Command {
            return ValueStep::Done(self.is_paused.then(|| self.show_value(text, named, context)));
        }
        match named.as_ref().map(|name| find_named(&self.shown, name)) {
            Some(NamedVariable::InsideOf(owner)) if !is_late => {
                self.wished = Some(WishedMembers { owner, asker: Rc::downgrade(asker) });
                // While something else is fetched, its answer looks for what is to be fetched next.
                if !self.shown.is_fetching() {
                    self.rebuild(context);
                }
                ValueStep::Wait(self.next_change())
            }
            Some(NamedVariable::Found(_) | NamedVariable::InsideOf(_)) => ValueStep::Done(Some(self.show_value(text, named, context))),
            Some(NamedVariable::Nothing(_)) | None => ValueStep::Done(None),
        }
    }

    /// Returns the value of which the pointer waits for the members, unless it has gone on or they were asked for already.
    pub(crate) fn wished_members(&self) -> Option<NodeId> {
        let owner = self.wished.as_ref().filter(|wished| wished.asker.strong_count() > 0)?.owner;
        self.shown.list(Some(owner)).is_none_or(|list| list.needs_more(1)).then_some(owner)
    }

    /// Opens the box for `named` at the place `text`, in place of the one before, and returns it for the editor.
    fn show_value(&mut self, text: &PointedText, named: Option<NamedValue>, context: &mut Context<'_, Self>) -> PointedValue {
        let whole = named.as_ref().map_or(text.position..text.position, |name| name.range.clone());
        let label = text.snapshot.text_in(whole.clone()).unwrap_or_default().into_owned();
        // The box is about the last name only, so that the pointer can go on to one before it (VARIABLES-100).
        let last_length = named.as_ref().and_then(|name| name.names.last()).map_or(0, String::len);
        let last_start = ByteOffset::new(whole.end.get().saturating_sub(last_length));
        let range = last_start.min(text.position).max(whole.start)..whole.end;
        let service = context.entity();
        let view = context.new(|view_context| ValueBox::new(&service, view_context));
        let release = context.observe_release(&view, |this, released, release_context| {
            // Another box can have taken its place.
            if this.pointed_view == Some(released.id()) {
                this.close_value();
                release_context.notify();
            }
        });
        let (ending, ended) = async_channel::bounded::<ValueEnding>(1);
        self.close_value();
        self.pointed_view = Some(view.entity_id());
        self.pointed = Some(PointedVariable { requester: text.requester, named, label, ending, _release: release });
        self.rebuild(context);
        let (sized, kept) = (view.clone(), service.downgrade());
        PointedValue {
            range,
            view: view.into(),
            size: Rc::new(move |room, window, app| sized.update(app, |shown, size_context| shown.size(room, window, size_context))),
            stays_open: Rc::new(move |app| {
                SettingsRegistry::get(app, &KEEP_EXPANDED_OPEN) && kept.upgrade().is_some_and(|this| this.read(app).has_open_value())
            }),
            until: context.background_executor().spawn(async move { ended.recv().await.unwrap_or(ValueEnding::OutOfDate) }),
        }
    }

    /// Returns whether the box is there.
    pub(crate) const fn has_value_box(&self) -> bool {
        self.pointed.is_some()
    }

    /// Returns whether a row in the box is open.
    fn has_open_value(&self) -> bool {
        !self.view(VariablesList::Value).expanded.is_empty()
    }

    /// Takes the box away, of which the editor hears.
    pub(crate) fn close_value(&mut self) {
        self.pointed = None;
        self.pointed_view = None;
        self.boxed = VariablesView::default();
    }

    /// Makes the rows of the box anew, and returns the values of which members have to be fetched for it.
    pub(crate) fn rebuild_value(&mut self) -> Vec<NodeId> {
        if !self.is_paused && self.pointed.is_some() {
            self.close_value();
        }
        let Some(pointed) = &self.pointed else { return Vec::new() };
        if !self.shown.has_answer() {
            self.boxed.rows = self.boxed.rows.dimmed();
            return Vec::new();
        }
        let found = pointed.named.as_ref().map_or_else(|| NamedVariable::Nothing(NO_NAME.to_owned()), |named| find_named(&self.shown, named));
        let (rows, missing, message) = match found {
            NamedVariable::Found(id) => {
                let source = RowSource {
                    shown: &self.shown,
                    previous: &self.previous,
                    compared: self.compared.as_deref(),
                    is_paused: self.is_paused,
                    expanded: &self.boxed.expanded,
                    set_expressions: &self.value_editing.set_expressions,
                    names: None,
                    is_hexadecimal: self.is_hexadecimal(),
                };
                let (rows, missing) = VariableRows::of_value(source, id, &pointed.label);
                (rows, missing, None)
            }
            NamedVariable::InsideOf(id) => (VariableRows::default(), vec![id], Some(LOADING.to_owned())),
            NamedVariable::Nothing(_) if pointed.requester == ValueRequester::Pointer => {
                // Nobody listens when the editor has let go of the box meanwhile.
                pointed.ending.try_send(ValueEnding::NoValue).unwrap_or_default();
                self.close_value();
                return Vec::new();
            }
            NamedVariable::Nothing(reason) => (VariableRows::default(), Vec::new(), Some(reason)),
        };
        self.boxed.rows = rows;
        self.boxed.message = message;
        missing
    }

    /// Wakes those who wait for a change.
    pub(crate) fn wake_waiting(&mut self) {
        drop(mem::take(&mut self.waiting));
    }
}
