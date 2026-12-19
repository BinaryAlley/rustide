//! The [`SettingsStore`] type.

use std::{collections::BTreeMap, mem, time::Duration};

use async_channel::{Receiver, Sender};
use futures_channel::oneshot;
use gpui::{AppContext as _, BackgroundExecutor, Context, Subscription, Task};
use rustide_workspace::SettingsFile;
use serde_json::{Map, Value};

use crate::SettingsRegistry;

/// How long changes are collected before they are written.
const WRITE_DELAY: Duration = Duration::from_millis(500);

/// Returns whether a value differs from its setting's default, or why it is not a value of the setting.
pub(crate) type ValueCheck = Box<dyn Fn(&Value) -> Result<bool, String>>;

/// The settings behind [`SettingsRegistry`]: their values in memory, and which of them the file does not have yet.
///
/// One task on the background executor does everything with the file, in the order it is told to, so a later write never ends before an earlier one. It needs
/// nothing from the UI thread, which is busy waiting for it while Rustide exits.
pub(crate) struct SettingsStore {
    /// The registered settings, by name.
    registered: BTreeMap<&'static str, RegisteredSetting>,
    /// The value of every name the user chose one for, registered or not.
    values: Map<String, Value>,
    /// The values chosen since they were last written.
    unwritten: Map<String, Value>,
    /// What reads and writes the file, once the settings have one. It comes before `orders`, so that it is dropped first: closing the channel wakes a task
    /// that waits for it while the channel is locked, and a task that cannot run any more is dropped right there, which needs the lock too.
    file_task: Option<Task<()>>,
    /// Where writes are ordered, once the settings have a file.
    orders: Option<Sender<WriteOrder>>,
    /// What takes over the file's values, until it has.
    reading: Option<Task<()>>,
    /// What writes the changes, from the first change until everything is written.
    writing: Option<Task<()>>,
    /// Writes what was chosen so late that [`SettingsStore::finish_writing`] did not see it, while other features were still finishing.
    _quit_subscription: Subscription,
}

/// A registered setting.
struct RegisteredSetting {
    /// What the setting decides.
    description: &'static str,
    /// What its values are compared with.
    check: ValueCheck,
}

/// Values to write to the file.
struct WriteOrder {
    /// The names that changed, with their values.
    changes: Map<String, Value>,
    /// Who is told about the write.
    finished: oneshot::Sender<FinishedWrite>,
}

/// How a write ended.
struct FinishedWrite {
    /// What was to be written.
    changes: Map<String, Value>,
    /// Whether it was.
    is_written: bool,
}

impl SettingsStore {
    /// Creates a store without settings, values and a file.
    pub(crate) fn new(context: &mut Context<'_, Self>) -> Self {
        let quit_subscription = context.on_app_quit(|this, _| {
            let finished = this.order_write();
            async move {
                if let Some(finished) = finished
                    && finished.await.is_err()
                {
                    tracing::warn!("Rustide exits without having written the settings");
                }
            }
        });
        Self {
            registered: BTreeMap::new(),
            values: Map::new(),
            unwritten: Map::new(),
            file_task: None,
            orders: None,
            reading: None,
            writing: None,
            _quit_subscription: quit_subscription,
        }
    }

    /// Adds the setting `name`, or returns the name when it is taken.
    pub(crate) fn register(&mut self, name: &'static str, description: &'static str, check: ValueCheck) -> Result<(), &'static str> {
        if self.registered.contains_key(name) {
            return Err(name);
        }
        let setting = RegisteredSetting { description, check };
        if let Some(value) = self.values.get(name) {
            setting.is_chosen(name, value);
        }
        self.registered.insert(name, setting);
        Ok(())
    }

    /// Returns the name and description of every registered setting, sorted by name.
    pub(crate) fn settings(&self) -> Vec<(&'static str, &'static str)> {
        self.registered.iter().map(|(name, setting)| (*name, setting.description)).collect()
    }

    /// Returns the value chosen for `name`, which may be of the wrong type.
    pub(crate) fn value(&self, name: &str) -> Option<&Value> {
        self.values.get(name)
    }

    /// Takes `value` as the user's choice for `name`, and tells the observers when it `is_change`.
    pub(crate) fn choose(&mut self, name: &str, value: Value, is_change: bool, context: &mut Context<'_, Self>) {
        if self.values.get(name) == Some(&value) {
            return;
        }
        self.values.insert(name.to_owned(), value.clone());
        self.unwritten.insert(name.to_owned(), value);
        self.write_soon(context);
        if is_change {
            SettingsRegistry::notify(context.entity(), context);
        }
    }

    /// Takes over the values in `file`, except where the user has chosen others meanwhile, and writes every change to it.
    pub(crate) fn follow_file(&mut self, file: SettingsFile, context: &mut Context<'_, Self>) {
        let (orders, received_orders) = async_channel::unbounded();
        let (read, values) = oneshot::channel();
        self.file_task = Some(context.background_spawn(serve_file(file, read, received_orders)));
        self.orders = Some(orders);
        self.reading = Some(context.spawn(async move |store, task_context| {
            let Ok(values) = values.await else { return };
            if store.update(task_context, |this, update_context| this.take_over(values, update_context)).is_err() {
                tracing::debug!("the settings were gone before their file was read");
            }
        }));
    }

    /// Takes over `values`, which were read from the file.
    fn take_over(&mut self, values: Map<String, Value>, context: &mut Context<'_, Self>) {
        self.reading = None;
        // Nothing was written yet, so the values so far are exactly the unwritten ones.
        let chosen = mem::replace(&mut self.values, values);
        let mut is_change = false;
        for (name, setting) in &self.registered {
            if let Some(value) = self.values.get(*name).filter(|_| !chosen.contains_key(*name)) {
                is_change |= setting.is_chosen(name, value);
            }
        }
        self.values.extend(chosen);
        self.write_soon(context);
        if is_change {
            SettingsRegistry::notify(context.entity(), context);
        }
    }

    /// Writes what is unwritten after [`WRITE_DELAY`], unless that is under way. It waits for the file to be read, because a write would make the user's
    /// choices look like something the file said before.
    fn write_soon(&mut self, context: &mut Context<'_, Self>) {
        if self.orders.is_none() || self.reading.is_some() || self.writing.is_some() || self.unwritten.is_empty() {
            return;
        }
        let delay = context.background_executor().timer(WRITE_DELAY);
        self.writing = Some(context.spawn(async move |store, task_context| {
            delay.await;
            let Ok(Some(finished)) = store.update(task_context, |this, _| this.order_write()) else { return };
            let Ok(finished_write) = finished.await else { return };
            if store.update(task_context, |this, update_context| this.finish_write(&finished_write, update_context)).is_err() {
                tracing::debug!("the settings were gone before they were written");
            }
        }));
    }

    /// Orders the write of everything that is unwritten. Returns what tells how it ended, or `None` when there is nothing to write or no file.
    fn order_write(&self) -> Option<oneshot::Receiver<FinishedWrite>> {
        let orders = self.orders.as_ref().filter(|_| !self.unwritten.is_empty())?;
        let (finished, receiver) = oneshot::channel();
        if orders.try_send(WriteOrder { changes: self.unwritten.clone(), finished }).is_err() {
            tracing::warn!("nothing writes the settings any more");
        }
        Some(receiver)
    }

    /// Orders the write of everything that is unwritten, also while the file is still being read. The returned task ends when the file has it, or with the
    /// reason why it does not.
    pub(crate) fn finish_writing(&self, executor: &BackgroundExecutor) -> Task<Result<(), String>> {
        let Some(finished) = self.order_write() else { return Task::ready(Ok(())) };
        executor.spawn(async move {
            let is_written = finished.await.is_ok_and(|finished_write| finished_write.is_written);
            if is_written { Ok(()) } else { Err("the last choices could not be written to the settings file".to_owned()) }
        })
    }

    /// Goes on after a write: with what changed while it ran, if anything did. What could not be written is tried again with the next change and when Rustide
    /// exits.
    fn finish_write(&mut self, finished: &FinishedWrite, context: &mut Context<'_, Self>) {
        self.writing = None;
        let has_changed_since = self.unwritten != finished.changes;
        if finished.is_written {
            self.unwritten.retain(|name, value| finished.changes.get(name) != Some(value));
        }
        if has_changed_since {
            self.write_soon(context);
        }
    }
}

impl RegisteredSetting {
    /// Returns whether `value`, which the file has for `name`, gives the setting another value than its default. The log says when it is not a value of the
    /// setting, which counts as if it were not there.
    fn is_chosen(&self, name: &str, value: &Value) -> bool {
        (self.check)(value).unwrap_or_else(|error| {
            tracing::warn!(name, %error, "a setting has a value it cannot have, so its default holds");
            false
        })
    }
}

/// Reads `file` and sends its values to `read`, then writes each of `orders` to it until no more can come.
async fn serve_file(file: SettingsFile, read: oneshot::Sender<Map<String, Value>>, orders: Receiver<WriteOrder>) {
    let values = file.read().unwrap_or_else(|error| {
        tracing::warn!(%error, "the settings start with their defaults");
        Map::new()
    });
    if read.send(values).is_err() {
        tracing::debug!("nobody waits for the settings any more");
    }
    while let Ok(WriteOrder { changes, finished }) = orders.recv().await {
        let written = file.write(&changes);
        if let Err(error) = &written {
            tracing::warn!(%error, "the settings were not written");
        }
        if finished.send(FinishedWrite { changes, is_written: written.is_ok() }).is_err() {
            tracing::debug!("nobody waits for the settings to be written any more");
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/settings_store.rs"]
mod tests;
