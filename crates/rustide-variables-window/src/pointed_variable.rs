//! The value at the pointer: which variable a place in a text stands for, and the box that shows it, for as long as the pause lasts (VARIABLES-100 to
//! VARIABLES-107).

use std::{mem, rc::Rc, sync::Arc};

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Subscription, Task};
use rustide_editor::NamedValue;
use rustide_text::{Bias, ByteOffset};
use rustide_user_interface::{
    PointedText, PointedValue, PointedValues, RegistrationError, Setting, SettingsRegistry, TextSurfaceHandle, ValueRequester, register_pointed_values,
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

/// What the box shows.
#[derive(Debug)]
pub(crate) struct PointedVariable {
    /// The expression; `None` when there is no name where a command asked for one.
    named: Option<NamedValue>,
    /// What it says in the text.
    label: String,
    /// Tells the editor that the value is out of date when it is dropped.
    _ending: Sender<()>,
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
        asked.update(task_context, |this, context| this.show_value(&text, found, context))
    })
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
        is_coming.then(|| {
            let (sender, receiver) = async_channel::bounded(1);
            self.waiting.push(sender);
            receiver
        })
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

    /// Opens the box for `found` at the place `text`, in place of the one before, and returns it for the editor. For the pointer there is one only when the
    /// value is there already; for a command there always is while the program is paused (VARIABLES-103).
    fn show_value(&mut self, text: &PointedText, found: Option<FoundName>, context: &mut Context<'_, Self>) -> Option<PointedValue> {
        let is_current = |name: &FoundName| self.is_paused && self.frame.as_ref() == Some(&name.frame);
        let named = found.filter(is_current).map(|name| name.named);
        let has_value = named.as_ref().is_some_and(|name| matches!(find_named(&self.shown, name), NamedVariable::Found(_)));
        let is_wanted = match text.requester {
            ValueRequester::Pointer => has_value,
            ValueRequester::Command => self.is_paused,
        };
        if !is_wanted {
            return None;
        }
        let range = named.as_ref().map_or(text.position..text.position, |name| name.range.clone());
        let label = text.snapshot.text_in(range.clone()).unwrap_or_default().into_owned();
        let service = context.entity();
        let view = context.new(|view_context| ValueBox::new(&service, view_context));
        let release = context.observe_release(&view, |this, released, release_context| {
            // Another box can have taken its place.
            if this.pointed_view == Some(released.id()) {
                this.close_value();
                release_context.notify();
            }
        });
        let (ending, ended) = async_channel::bounded::<()>(1);
        self.close_value();
        self.pointed_view = Some(view.entity_id());
        self.pointed = Some(PointedVariable { named, label, _ending: ending, _release: release });
        self.rebuild(context);
        let (sized, kept) = (view.clone(), service.downgrade());
        Some(PointedValue {
            range,
            view: view.into(),
            size: Rc::new(move |room, window, app| sized.update(app, |shown, size_context| shown.size(room, window, size_context))),
            stays_open: Rc::new(move |app| {
                SettingsRegistry::get(app, &KEEP_EXPANDED_OPEN) && kept.upgrade().is_some_and(|this| this.read(app).has_open_value())
            }),
            until: context.background_executor().spawn(async move { ended.recv().await.unwrap_or_default() }),
        })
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
                    names: None,
                    is_hexadecimal: self.is_hexadecimal(),
                };
                let (rows, missing) = VariableRows::of_value(source, id, &pointed.label);
                (rows, missing, None)
            }
            NamedVariable::InsideOf(id) => (VariableRows::default(), vec![id], Some(LOADING.to_owned())),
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
