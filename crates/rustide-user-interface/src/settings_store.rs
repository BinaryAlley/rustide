//! The [`SettingsStore`] type.

use std::{
    collections::{BTreeMap, BTreeSet},
    mem,
    path::PathBuf,
    time::Duration,
};

use async_channel::{Receiver, Sender};
use futures_channel::oneshot;
use gpui::{AppContext as _, BackgroundExecutor, Context, Subscription, Task};
use rustide_platform::{FolderDepth, FolderWatch};
use rustide_workspace::{RecoveredSave, SettingsFile};
use serde_json::{Map, Value};

use crate::{SettingsRegistry, StatusMessage, UnfinishedSaves, any_setting::AnySetting};

/// How long changes are collected before they are written.
const WRITE_DELAY: Duration = Duration::from_millis(500);

/// How often the file is looked at again when it cannot be read, such as while another program writes it, and how long after each other. Together that is one
/// second (MCPOPTIONS-046).
const FURTHER_LOOKS: (u32, Duration) = (10, Duration::from_millis(100));

/// What the status bar says when the user's choices could not be written (OPTIONS-055).
const NOT_SAVED_MESSAGE: &str = "The settings could not be saved. They are lost when Rustide closes.";

/// The settings behind [`SettingsRegistry`]: their values in memory, and which of them the file does not have yet.
///
/// One task on the background executor does everything with the file, in the order it is told to, so a later write never ends before an earlier one. It needs
/// nothing from the UI thread, which is busy waiting for it while Rustide exits.
pub(crate) struct SettingsStore {
    /// The registered settings, by name.
    registered: BTreeMap<&'static str, Box<dyn AnySetting>>,
    /// The value of every name the user chose one for, registered or not.
    values: Map<String, Value>,
    /// The values chosen since they were last written.
    unwritten: Map<String, Value>,
    /// What reads and writes the file, once the settings have one. It comes before `orders`, so that it is dropped first: closing the channel wakes a task
    /// that waits for it while the channel is locked, and a task that cannot run any more is dropped right there, which needs the lock too.
    file_task: Option<Task<()>>,
    /// Where reads and writes are ordered, once the settings have a file.
    orders: Option<Sender<FileOrder>>,
    /// The folder of the file, once the settings have one.
    folder: Option<PathBuf>,
    /// Who waits until the file was read.
    waiting_for_file: Vec<oneshot::Sender<()>>,
    /// How often the user has chosen something.
    choice_count: u64,
    /// The number of the last choice for each name.
    chosen_at: BTreeMap<String, u64>,
    /// What follows the folder of the file while somebody needs to know when another Rustide switches something off.
    watching: Option<Task<()>>,
    /// What takes over the file's values, until it has.
    reading: Option<Task<()>>,
    /// What writes the changes, from the first change until everything is written.
    writing: Option<Task<()>>,
    /// Writes what was chosen so late that [`SettingsStore::finish_writing`] did not see it, while other features were still finishing.
    _quit_subscription: Subscription,
}

/// What the task with the file is told to do.
enum FileOrder {
    /// To write something.
    Write(WriteOrder),
    /// To say what is in the file now, or nothing when it cannot be read.
    Look(oneshot::Sender<Option<Map<String, Value>>>),
}

/// What the file held when Rustide started.
struct FirstRead {
    /// The names and values in it.
    values: Map<String, Value>,
    /// What became of the saves of it that were cut off (FILECMD-042).
    saves: Vec<RecoveredSave>,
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
            folder: None,
            waiting_for_file: Vec::new(),
            choice_count: 0,
            chosen_at: BTreeMap::new(),
            watching: None,
            reading: None,
            writing: None,
            _quit_subscription: quit_subscription,
        }
    }

    /// Adds `setting`, or returns its name when that is taken.
    pub(crate) fn register(&mut self, setting: Box<dyn AnySetting>) -> Result<(), &'static str> {
        let name = setting.name();
        if self.registered.contains_key(name) {
            return Err(name);
        }
        if let Some(value) = self.values.get(name) {
            is_chosen(setting.as_ref(), value);
        }
        self.registered.insert(name, setting);
        Ok(())
    }

    /// Returns every registered setting, sorted by name.
    pub(crate) fn settings(&self) -> impl Iterator<Item = &dyn AnySetting> {
        self.registered.values().map(AsRef::as_ref)
    }

    /// Returns the value of the registered setting `name` that is in force: what the user chose, or else the default.
    pub(crate) fn value_in_force(&self, name: &str) -> Option<Value> {
        let setting = self.registered.get(name)?;
        let chosen = self.values.get(name).filter(|value| setting.differs_from_default(value).is_ok());
        Some(chosen.cloned().unwrap_or_else(|| setting.default_value()))
    }

    /// Returns the value chosen for `name`, which may be of the wrong type.
    pub(crate) fn value(&self, name: &str) -> Option<&Value> {
        self.values.get(name)
    }

    /// Takes the values in `choices` as the user's choices for the settings they are named after, all at once, and tells the observers once when one of them
    /// `is_change`.
    pub(crate) fn choose(&mut self, mut choices: Map<String, Value>, is_change: bool, context: &mut Context<'_, Self>) {
        choices.retain(|name, value| self.values.get(name) != Some(value));
        if choices.is_empty() {
            return;
        }
        self.choice_count += 1;
        self.chosen_at.extend(choices.keys().map(|name| (name.clone(), self.choice_count)));
        self.values.extend(choices.clone());
        self.unwritten.extend(choices);
        self.write_soon(context);
        if is_change {
            SettingsRegistry::notify(context.entity(), context);
        }
    }

    /// Takes over the values in `file`, except where the user has chosen others meanwhile, and writes every change to it.
    pub(crate) fn follow_file(&mut self, file: SettingsFile, context: &mut Context<'_, Self>) {
        self.folder = file.path().parent().map(PathBuf::from);
        let (orders, received_orders) = async_channel::unbounded();
        let (read, values) = oneshot::channel();
        self.file_task = Some(context.background_spawn(serve_file(file, read, received_orders, context.background_executor().clone())));
        self.orders = Some(orders);
        self.reading = Some(context.spawn(async move |store, task_context| {
            let Ok(FirstRead { values, saves }) = values.await else { return };
            let taken_over = store.update(task_context, |this, update_context| {
                for save in saves {
                    UnfinishedSaves::report_settings(update_context, save);
                }
                this.take_over(values, update_context);
            });
            if taken_over.is_err() {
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
                is_change |= is_chosen(setting.as_ref(), value);
            }
        }
        self.values.extend(chosen);
        self.write_soon(context);
        for waiting in mem::take(&mut self.waiting_for_file) {
            if waiting.send(()).is_err() {
                tracing::debug!("nobody waits for the settings file any more");
            }
        }
        if is_change {
            SettingsRegistry::notify(context.entity(), context);
        }
        // What waits for the file is drawn anew also when every value is the default.
        context.refresh_windows();
    }

    /// Returns whether the settings have a file that was not read yet.
    pub(crate) const fn is_loading(&self) -> bool {
        self.reading.is_some()
    }

    /// Returns what tells when the file was read, or `None` when nothing is to be waited for.
    pub(crate) fn wait_for_file(&mut self) -> Option<oneshot::Receiver<()>> {
        self.is_loading().then(|| {
            let (sender, receiver) = oneshot::channel();
            self.waiting_for_file.push(sender);
            receiver
        })
    }

    /// Looks into the file again, once it was read at all, and switches each on/off setting off whose name `decides` accepts, unless the file says exactly that
    /// it is on or the user has just chosen something else here (MCPOPTIONS-044). What was switched on in the file stays off here, and nothing is written. The
    /// returned task ends when the settings follow.
    pub(crate) fn switch_off_as_in_file(&mut self, decides: fn(&str) -> bool, context: &mut Context<'_, Self>) -> Task<()> {
        let Some(orders) = self.orders.clone() else { return Task::ready(()) };
        let loaded = self.wait_for_file();
        context.spawn(async move |store, task_context| {
            if let Some(loaded) = loaded
                && loaded.await.is_err()
            {
                return;
            }
            let Ok((choice_count, unwritten)) =
                store.read_with(task_context, |this, _| (this.choice_count, this.unwritten.keys().cloned().collect::<BTreeSet<String>>()))
            else {
                return;
            };
            let (sender, receiver) = oneshot::channel();
            if orders.try_send(FileOrder::Look(sender)).is_err() {
                return;
            }
            let Ok(in_file) = receiver.await else { return };
            let in_file = in_file.unwrap_or_default();
            let followed = store.update(task_context, |this, update_context| {
                let is_chosen_here = |name: &str| unwritten.contains(name) || this.chosen_at.get(name).is_some_and(|number| *number > choice_count);
                let is_off = |name: &str| decides(name) && in_file.get(name) != Some(&Value::Bool(true)) && !is_chosen_here(name);
                let gone: Vec<String> =
                    this.values.iter().filter(|(name, value)| **value == Value::Bool(true) && is_off(name)).map(|(name, _)| name.clone()).collect();
                if !gone.is_empty() {
                    this.values.extend(gone.into_iter().map(|name| (name, Value::Bool(false))));
                    SettingsRegistry::notify(update_context.entity(), update_context);
                }
            });
            if followed.is_err() {
                tracing::debug!("the settings were gone before their file was looked at again");
            }
        })
    }

    /// Follows the folder of the file, as long as `is_needed`, and does what [`Self::switch_off_as_in_file`] does whenever something in it changes.
    pub(crate) fn follow_switching_off(&mut self, is_needed: bool, decides: fn(&str) -> bool, context: &mut Context<'_, Self>) {
        if !is_needed {
            self.watching = None;
            return;
        }
        let Some(folder) = self.folder.clone().filter(|_| self.watching.is_none()) else { return };
        self.watching = Some(context.spawn(async move |store, task_context| {
            let started = task_context
                .background_spawn(async move {
                    let (mut watch, events) = FolderWatch::start()?;
                    watch.watch(&folder, FolderDepth::FolderOnly).map(|()| (watch, events))
                })
                .await;
            let (_watch, mut events) = match started {
                Ok(watch) => watch,
                Err(error) => {
                    tracing::warn!(%error, "what another Rustide switches off counts here only when an agent runs its next command");
                    return;
                }
            };
            // The first look finds what changed before the folder was followed.
            loop {
                let Ok(looked) = store.update(task_context, |this, update_context| this.switch_off_as_in_file(decides, update_context)) else { return };
                looked.await;
                if events.next().await.is_none() {
                    return;
                }
            }
        }));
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
        if orders.try_send(FileOrder::Write(WriteOrder { changes: self.unwritten.clone(), finished })).is_err() {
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
        } else {
            StatusMessage::set(context, NOT_SAVED_MESSAGE);
        }
        if has_changed_since {
            self.write_soon(context);
        }
    }
}

/// Returns whether `value`, which the file has for `setting`, gives it another value than its default. The log says when it is not a value of the setting,
/// which counts as if it were not there.
fn is_chosen(setting: &dyn AnySetting, value: &Value) -> bool {
    setting.differs_from_default(value).unwrap_or_else(|error| {
        tracing::warn!(name = setting.name(), %error, "a setting has a value it cannot have, so its default holds");
        false
    })
}

/// Returns what `file` holds. When it cannot be read or understood, it is tried again for a while, and after that there is nothing.
async fn look_patiently(file: &SettingsFile, executor: &BackgroundExecutor) -> Option<Map<String, Value>> {
    let (count, pause) = FURTHER_LOOKS;
    for _ in 0..count {
        if let Some(values) = file.peek() {
            return Some(values);
        }
        executor.timer(pause).await;
    }
    file.peek()
}

/// Finishes the saves of `file` that were cut off, reads it and sends its values to `read`, then does with it what each of `orders` says until no more can
/// come.
async fn serve_file(file: SettingsFile, read: oneshot::Sender<FirstRead>, orders: Receiver<FileOrder>, executor: BackgroundExecutor) {
    // When that is not possible, reading says the same.
    let saves = file.finish_saves().unwrap_or_default();
    let values = file.read().unwrap_or_else(|error| {
        tracing::warn!(%error, "the settings start with their defaults");
        Map::new()
    });
    if read.send(FirstRead { values, saves }).is_err() {
        tracing::debug!("nobody waits for the settings any more");
    }
    while let Ok(order) = orders.recv().await {
        let WriteOrder { changes, finished } = match order {
            FileOrder::Write(order) => order,
            FileOrder::Look(looked) => {
                if looked.send(look_patiently(&file, &executor).await).is_err() {
                    tracing::debug!("nobody waits for what is in the settings file any more");
                }
                continue;
            }
        };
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
