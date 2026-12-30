//! The [`OutputService`] type.

use std::{collections::BTreeMap, fmt, mem, path::Path, rc::Rc, time::Duration};

use gpui::{App, AppContext as _, ClipboardItem, Context, Entity, Global, Task};
use rustide_commands::{AgentPermission, Guarded, ReadingNeeds};
use rustide_workspace::{FilePlace, OutputLimits, OutputLine, OutputLineKind, OutputSnapshot, OutputText};
use serde_json::{Value, json};

use crate::{
    AgentPermissions, CommandDispatcher, DocumentEdits, DocumentEditsEvent, FileAccess, OutputReading, OutputViewport, StatePart, StateReader, StateRegistry,
    clipboard_history::copy_to_clipboard, drop_in_background, error_list_service::severity_name, text_between::text_between_told,
};

/// How long changes of an output are collected before the next time they are taken over: about a frame (OUTPUT-041).
const TAKE_OVER_INTERVAL: Duration = Duration::from_millis(16);

/// The most characters of a line that the state holds (OUTPUT-060).
const MAXIMUM_LINE_LENGTH: usize = 10_000;

/// The most bytes of selected text that are put together for the clipboard at once. More is put together in the background (AGENTS.md rule 24).
const MAXIMUM_IMMEDIATE_COPY: usize = 1024 * 1024;

/// The application's output service.
struct MainOutput(Entity<OutputService>);

impl Global for MainOutput {}

/// The outputs that features write to, and which of them is chosen, whether or not the Output window is open (specs/build/output-window.md).
///
/// This is the output extension point. Its contract:
///
/// - A feature registers its output once with [`OutputService::register`] and keeps the [`OutputText`] it gets. It writes there from any thread, whenever it
///   likes; nothing it writes waits for the user interface.
/// - The output is listed from the first text on, and it is chosen when no other is. Writing never chooses another output than the user did; a feature that
///   starts work the user asked for may choose its own with [`OutputService::choose`], before or after it writes.
/// - A feature whose messages name places empties its output when the work that reports them begins. Places follow the edits made from then on, also those made
///   before the message arrives (OUTPUT-052).
/// - A feature whose output can hold what is private, such as what a program writes, registers it with [`OutputService::register_sensitive`] and names the
///   permission that agents need to read it. That is all it does: while the permission is off, the state `output.text`, the commands of the Output window and
///   the searches in it give an agent neither the text nor how much there is, and say that it is withheld and what the permission is called. An agent can still
///   choose the output, and people notice nothing. The permission is registered like any other ([`AgentPermissions::register`]). A feature that registers its
///   output only when it first writes says at start-up that the permission is needed ([`AgentPermissions::need_for_reading`]), so that the user can switch it
///   on before.
/// - A feature that writes to its output about files that not every agent may use, such as the packages of a project outside of their folders, says so before
///   with [`OutputService::withhold`]. An agent without them gets nothing of that output from then on until it is emptied with its solution (NUGET-100).
/// - The line of a message about a file in a folder that is closed to agents is withheld from them in every output, by the place that the message names. So a
///   feature gives a message its place whenever it knows it (OUTPUT-063).
/// - Closing the solution empties every output and takes it off the list. The feature keeps its [`OutputText`] and can write again.
///
/// The user interface thread does the same little work however much is written: at most once a frame it looks at how many lines there are.
///
/// The service also knows how the user reads each output ([`OutputReading`]), so that the Output window shows the chosen one as it was left, and commands and
/// agents work with it whether or not the window is open.
#[derive(Default)]
pub struct OutputService {
    /// The outputs, by name.
    outputs: BTreeMap<&'static str, RegisteredOutput>,
    /// The name of the chosen output.
    chosen: Option<&'static str>,
    /// How much of an output fits in the window, once it was drawn.
    viewport: OutputViewport,
    /// What the window adds to the state `output.text`.
    window_state: Option<StateReader>,
}

/// A message that names a place, found in the chosen output.
#[derive(Debug)]
pub(crate) struct PlacedMessage {
    /// The place, as it is now.
    pub(crate) place: FilePlace,
    /// The message in one line and without its place, if its feature gave it that.
    pub(crate) summary: Option<String>,
    /// The index of its line in `snapshot`.
    line: usize,
    /// The text it was found in.
    snapshot: OutputSnapshot,
}

/// A registered output.
#[derive(Debug)]
struct RegisteredOutput {
    /// Takes over what is written. It comes before `text`, so that it is dropped first.
    _following: Task<()>,
    /// The text.
    text: OutputText,
    /// Whether it was written to, or chosen by its feature, since the last solution was closed.
    is_listed: bool,
    /// How the user reads it.
    reading: OutputReading,
    /// What an agent needs to read it, if it can hold what is private.
    permission: Option<&'static AgentPermission>,
    /// What an agent needs besides, for what was written since the last solution was closed.
    further_needs: ReadingNeeds,
}

impl RegisteredOutput {
    /// Returns what an agent needs to read it now.
    fn needs(&self) -> ReadingNeeds {
        ReadingNeeds::from(self.permission).and(&self.further_needs)
    }
}

impl OutputService {
    /// Registers the output `name` and returns the text to write to.
    ///
    /// # Errors
    ///
    /// Returns the name when an output with it is already registered.
    pub fn register(app: &mut App, name: &'static str) -> Result<OutputText, &'static str> {
        Self::global(app).update(app, |this, context| this.add(name, None, context))
    }

    /// Registers the output `name`, which can hold what is private, and returns the text to write to. An agent gets nothing of the text while `permission` is
    /// off, which counts as needed from now on (DEBUGRUN-082).
    ///
    /// # Errors
    ///
    /// Returns the name when an output with it is already registered.
    pub fn register_sensitive(app: &mut App, name: &'static str, permission: &'static AgentPermission) -> Result<OutputText, &'static str> {
        AgentPermissions::need_for_reading(app, permission);
        Self::global(app).update(app, |this, context| this.add(name, Some(permission), context))
    }

    /// Lists and chooses the output `name`, as a feature does when it starts work that writes there (BUILD-050). Returns whether there is such an output.
    pub fn choose(app: &mut App, name: &str) -> bool {
        Self::global(app).update(app, |this, context| this.show(name, context))
    }

    /// Keeps the output `name` from every agent that lacks `needs`, from now on until the solution is closed, because what is written to it from now on tells
    /// something that needs them.
    pub fn withhold(app: &mut App, name: &str, needs: ReadingNeeds) {
        Self::global(app).update(app, |this, context| {
            if let Some(output) = this.outputs.get_mut(name) {
                output.further_needs = mem::take(&mut output.further_needs).and(needs);
                context.notify();
            }
        });
    }

    /// Returns the service of `app`, which has none until it is needed.
    pub fn global(app: &mut App) -> Entity<Self> {
        if let Some(main) = app.try_global::<MainOutput>() {
            return main.0.clone();
        }
        let service = app.new(|_| Self::default());
        app.set_global(MainOutput(service.clone()));
        DocumentEdits::follow(app, Rc::new(|event, follower_app| Self::follow_edits(follower_app, event)));
        service
    }

    /// Returns the names of the outputs to choose from, in alphabetical order.
    pub fn listed_names(&self) -> Vec<&'static str> {
        self.outputs.iter().filter(|(_, output)| output.is_listed).map(|(name, _)| *name).collect()
    }

    /// Returns the name of the chosen output.
    pub const fn chosen_name(&self) -> Option<&'static str> {
        self.chosen
    }

    /// Returns what an agent needs to read the output `name`, or `None` when that is not sensitive or not there.
    pub fn permission_of(&self, name: &str) -> Option<&'static AgentPermission> {
        self.outputs.get(name)?.permission
    }

    /// Returns what an agent needs to read the output `name` as it is now, which is nothing when that is not there.
    pub fn needs_of(&self, name: &str) -> ReadingNeeds {
        self.outputs.get(name).map(RegisteredOutput::needs).unwrap_or_default()
    }

    /// Checks whether whoever asks right now may read the chosen output (DEBUGRUN-082).
    ///
    /// # Errors
    ///
    /// Returns what an agent gets in place of the text ([`AgentPermissions::check_needs`]).
    fn check_reading(&self, app: &App) -> Result<(), String> {
        let Some(output) = self.chosen.and_then(|name| self.outputs.get(name)) else { return Ok(()) };
        output.permission.map_or(Ok(()), |needed| AgentPermissions::check_reading(app, needed))?;
        AgentPermissions::check_needs(app, &output.further_needs)
    }

    /// Checks whether whoever runs a command right now may read the chosen output of `app` (DEBUGRUN-082).
    ///
    /// # Errors
    ///
    /// Returns what an agent gets in place of the text.
    pub(crate) fn check_chosen(app: &App) -> Result<(), String> {
        app.try_global::<MainOutput>().map_or(Ok(()), |main| main.0.read(app).check_reading(app))
    }

    /// Returns the lines of the chosen output, which are none without one, and how the user reads them. This is for what a person sees: what gives something
    /// of it to an agent asks for what that needs first ([`Self::needs_of`]).
    pub fn chosen_text(&self) -> (OutputSnapshot, OutputReading) {
        let chosen = self.chosen.and_then(|name| self.outputs.get(name));
        let snapshot = chosen.map_or_else(OutputSnapshot::default, |output| output.text.snapshot());
        let reading = chosen.map_or_else(OutputReading::default, |output| output.reading).caught_up(&snapshot, self.viewport);
        (snapshot, reading)
    }

    /// Changes how the user reads the chosen output with `change`, which gets its lines. Nothing happens without one.
    pub fn change_reading(&mut self, change: impl FnOnce(&mut OutputReading, &OutputSnapshot), context: &mut Context<'_, Self>) {
        let (snapshot, mut reading) = self.chosen_text();
        change(&mut reading, &snapshot);
        self.keep_reading(reading, context);
    }

    /// Takes note that `viewport` is how much of an output fits in the window. The window tells it while it is drawn and goes by it at once, so nobody is
    /// notified.
    pub const fn set_viewport(&mut self, viewport: OutputViewport) {
        self.viewport = viewport;
    }

    /// Adds the fields that `reader` returns, as an object, to the state `output.text`: what the Output window alone knows.
    pub fn set_window_state(&mut self, reader: StateReader) {
        self.window_state = Some(reader);
    }

    /// Empties every output and takes it off the list, as closing the solution does (OUTPUT-013).
    pub(crate) fn clear(app: &mut App) {
        let Some(service) = app.try_global::<MainOutput>().map(|main| main.0.clone()) else { return };
        service.update(app, |this, context| {
            this.chosen = None;
            for output in this.outputs.values_mut() {
                output.is_listed = false;
                output.further_needs = ReadingNeeds::default();
                drop_in_background(output.text.clear(), context);
            }
            context.notify();
        });
    }

    /// Chooses the output `name`, which the user picked from the list.
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: no output in the list has that name.
    pub(crate) fn select(app: &mut App, name: &str) -> Result<(), String> {
        Self::global(app).update(app, |this, context| {
            if this.outputs.get(name).is_some_and(|output| output.is_listed) && this.show(name, context) {
                return Ok(());
            }
            Err(format!("There is no output named \"{name}\"."))
        })
    }

    /// Returns `told`, which repeats or tells something of the chosen output, with what an agent needs to read that (DEBUGRUN-082).
    pub(crate) fn guarded<T>(app: &App, told: T) -> Guarded<T> {
        let service = app.try_global::<MainOutput>().map(|main| main.0.read(app));
        Guarded::new(told, service.and_then(|known| Some(known.needs_of(known.chosen?))).unwrap_or_default())
    }

    /// Returns the index of the caret's line in the chosen output, or `None` when that has no lines.
    pub(crate) fn caret_line(app: &App) -> Option<usize> {
        let (snapshot, reading) = app.try_global::<MainOutput>()?.0.read(app).chosen_text();
        (snapshot.line_count() > 0).then(|| reading.caret(&snapshot).line)
    }

    /// Returns the message in line `index` of the chosen output with the place it names, or `None` when that line names none.
    pub(crate) fn placed_message(app: &App, index: usize) -> Option<PlacedMessage> {
        let service = app.try_global::<MainOutput>()?.0.read(app);
        let text = &service.outputs.get(service.chosen?)?.text;
        let snapshot = text.snapshot();
        let line = snapshot.line(index)?;
        let (named, summary) = (line.message?.place.clone()?, line.summary.map(ToOwned::to_owned));
        let position = text.current_position(&named);
        Some(PlacedMessage { place: FilePlace { line: position.line, column: position.column, ..named }, summary, line: index, snapshot })
    }

    /// Returns whether the caret is on a line that names a place in a file. An agent that may not read the output learns only that when it goes there.
    pub(crate) fn is_caret_on_place(app: &App) -> bool {
        Self::check_chosen(app).is_err() || Self::caret_line(app).is_some_and(|line| Self::placed_message(app, line).is_some())
    }

    /// Marks `message` of the chosen output as the one whose place was opened last (OUTPUT-053).
    pub(crate) fn mark_opened(app: &mut App, message: &PlacedMessage) {
        Self::global(app).update(app, |this, context| {
            let (_, mut reading) = this.chosen_text();
            reading.open_line(message.line, &message.snapshot);
            this.keep_reading(reading, context);
        });
    }

    /// Returns whether there is an output to choose.
    pub(crate) fn has_outputs(app: &App) -> bool {
        app.try_global::<MainOutput>().is_some_and(|main| main.0.read(app).outputs.values().any(|output| output.is_listed))
    }

    /// Returns whether text is selected in the chosen output. An agent that may not read the output learns only that when it copies.
    pub(crate) fn has_selection(app: &App) -> bool {
        Self::check_chosen(app).is_err()
            || app.try_global::<MainOutput>().is_some_and(|main| {
                let (snapshot, reading) = main.0.read(app).chosen_text();
                reading.selection(&snapshot).is_some()
            })
    }

    /// Puts the selected text on the clipboard as it was written, without the terminal sequences it came with (OUTPUT-030). A very long one is there a moment
    /// later. For an agent, a sentence that says so stands in the place of each line that is withheld from it (OUTPUT-063).
    ///
    /// # Errors
    ///
    /// Returns that no text is selected, or that the output is withheld from the agent that copies.
    pub(crate) fn copy(app: &mut App) -> Result<(), String> {
        Self::check_chosen(app)?;
        let (snapshot, reading) = Self::global(app).read(app).chosen_text();
        let Some((start, end)) = reading.selection(&snapshot) else {
            let reason = Self::guarded(app, "No text is selected in the output.".to_owned());
            return Err(CommandDispatcher::reason_for(app, reason));
        };
        let mut size = 0_usize;
        let is_short = (start.line..=end.line).filter_map(|index| snapshot.line(index)).all(|line| {
            size = size.saturating_add(line.text.len()).saturating_add(1);
            size <= MAXIMUM_IMMEDIATE_COPY
        });
        let check = FileAccess::now(app).for_listed_texts(app);
        let copied = move || text_between_told(&snapshot, start, end, |index| withheld_line(&snapshot.line(index)?, &check));
        if is_short {
            copy_to_clipboard(ClipboardItem::new_string(copied()), app);
            return Ok(());
        }
        let copying = app.background_spawn(async move { copied() });
        app.spawn(async move |task_app| {
            let text = copying.await;
            task_app.update(|copied_app| copy_to_clipboard(ClipboardItem::new_string(text), copied_app));
        })
        .detach();
        Ok(())
    }

    /// Registers the long state `output.text` (OUTPUT-060).
    ///
    /// # Errors
    ///
    /// Returns the identifier when the state is already registered.
    pub(crate) fn register_state(app: &mut App) -> Result<(), &'static str> {
        let service = Self::global(app);
        StateRegistry::register_long(
            app,
            "output.text",
            "The text of the Output window: the names of the outputs that were written to, the one that is chosen, and its lines from firstLine on out of lineCount, each with its text, whether that was cut because it is very long, the number of its project, its kind with where that comes from (data, or null when nothing is known and it counts as buildText), and for a message its severity and the place it names. The text of a message about a file in a folder that is closed to AI agents is null for them, and withheld in the line says so. When older lines were removed, removedLineCount says how many, and so does the first line. Then how the user reads it: isFollowing says whether new lines scroll into view, isWrapping whether long lines go on in the next row, firstVisibleLine which line is at the top, caret where the caret is, and openedLine which line's place was opened last. Lines and characters are counted from 0. While there is an Output window, toolbar and contextMenu list its controls. When the chosen output is kept from AI agents, withheld says so and names the permission that the user can switch on; there are no lines then, and what would tell how many there are is null.",
            Rc::new(move |reader_app, part| service.read(reader_app).state(part, reader_app)),
        )
    }

    /// Keeps `reading` as how the user reads the chosen output.
    fn keep_reading(&mut self, reading: OutputReading, context: &mut Context<'_, Self>) {
        if let Some(output) = self.chosen.and_then(|name| self.outputs.get_mut(name)) {
            output.reading = reading;
            context.notify();
        }
    }

    /// Makes the places that messages name follow an edit of their document, or forget its edits when it was closed without saving.
    fn follow_edits(app: &App, event: DocumentEditsEvent<'_>) {
        for output in Self::outputs(app) {
            match event {
                DocumentEditsEvent::Edited { path, edit, .. } => output.map_through_edit(path, edit),
                // The places of messages are those of the files that the build read (OUTPUT-052).
                DocumentEditsEvent::Saved { .. } => {}
                DocumentEditsEvent::Discarded { path } => output.forget_edits(path),
            }
        }
    }

    /// Returns the texts of all outputs.
    fn outputs(app: &App) -> impl Iterator<Item = &OutputText> {
        app.try_global::<MainOutput>().into_iter().flat_map(|main| main.0.read(app).outputs.values()).map(|output| &output.text)
    }

    /// Adds the output `name`, which an agent reads only with `permission` if there is one, and follows what is written to it.
    fn add(&mut self, name: &'static str, permission: Option<&'static AgentPermission>, context: &mut Context<'_, Self>) -> Result<OutputText, &'static str> {
        if self.outputs.contains_key(name) {
            return Err(name);
        }
        let text = OutputText::new(OutputLimits::default());
        let changes = text.changes();
        let following = context.spawn(async move |service, task_context| {
            while changes.recv().await.is_ok() {
                if service.update(task_context, |this, update_context| this.take_over(name, update_context)).is_err() {
                    break;
                }
                task_context.background_executor().timer(TAKE_OVER_INTERVAL).await;
            }
        });
        let (reading, further_needs) = (OutputReading::default(), ReadingNeeds::default());
        let output = RegisteredOutput { _following: following, text: text.clone(), is_listed: false, reading, permission, further_needs };
        self.outputs.insert(name, output);
        Ok(text)
    }

    /// Lists and chooses the output `name`, and returns whether there is one.
    fn show(&mut self, name: &str, context: &mut Context<'_, Self>) -> bool {
        let Some((registered_name, output)) = self.outputs.iter_mut().find(|(registered_name, _)| **registered_name == name) else { return false };
        output.is_listed = true;
        self.chosen = Some(*registered_name);
        context.notify();
        true
    }

    /// Takes note that the output `name` changed: it is listed once it has text, and chosen when no other is (OUTPUT-010, OUTPUT-011).
    fn take_over(&mut self, name: &'static str, context: &mut Context<'_, Self>) {
        let Some(output) = self.outputs.get_mut(name) else { return };
        let is_new = !output.is_listed && output.text.snapshot().line_count() > 0;
        if is_new {
            output.is_listed = true;
            self.chosen.get_or_insert(name);
        }
        if is_new || self.chosen == Some(name) {
            context.notify();
        }
    }

    /// Returns the outputs and the lines of `part` of the chosen one, as far as whoever reads the state may read them, with what the window adds.
    fn state(&self, part: StatePart, app: &App) -> Value {
        let mut state = match self.check_reading(app) {
            Ok(()) => self.text_state(part, app),
            Err(withheld) => self.withheld_state(part, &withheld),
        };
        if let (Some(fields), Some(Value::Object(of_window))) = (state.as_object_mut(), self.window_state.as_ref().map(|reader| reader(app))) {
            fields.extend(of_window);
        }
        state
    }

    /// Returns the outputs and what an agent gets in place of the text of the chosen one, which says `withheld`: nothing in it depends on the text.
    fn withheld_state(&self, part: StatePart, withheld: &str) -> Value {
        json!({
            "outputs": self.listed_names(),
            "selected": self.chosen,
            "withheld": withheld,
            "lines": [],
            "firstLine": part.start(),
            "lineCount": null,
            "removedLineCount": null,
            "isFollowing": null,
            "isWrapping": false,
            "firstVisibleLine": null,
            "caret": null,
            "openedLine": null,
        })
    }

    /// Returns the outputs and the lines of `part` of the chosen one. The work for it depends on the number of those lines only (LONGSTATE-030).
    fn text_state(&self, part: StatePart, app: &App) -> Value {
        let (snapshot, reading) = self.chosen_text();
        let caret = reading.caret(&snapshot);
        let character = snapshot.line(caret.line).and_then(|line| line.text.get(..caret.offset)).map_or(0, |before| before.chars().count());
        let check = FileAccess::now(app).for_listed_texts(app);
        let shown = (part.start()..snapshot.line_count()).take(part.count()).filter_map(|index| snapshot.line(index));
        let lines = part.read_items(shown.map(|line| line_state(line, withheld_line(&line, &check))));
        json!({
            "outputs": self.listed_names(),
            "selected": self.chosen,
            "lines": lines,
            "firstLine": part.start(),
            "lineCount": snapshot.line_count(),
            "removedLineCount": snapshot.removed_line_count(),
            "isFollowing": reading.is_following(),
            "isWrapping": false,
            "firstVisibleLine": reading.scroll(&snapshot).line,
            "caret": { "line": caret.line, "character": character },
            "openedLine": reading.opened_line(&snapshot),
        })
    }
}

impl fmt::Debug for OutputService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("OutputService").field("outputs", &self.outputs).field("chosen", &self.chosen).finish_non_exhaustive()
    }
}

/// Returns what stands in the place of `line` for whoever `check` is for, or `None` when they may read it: the line belongs to a message about a file that
/// `check` refuses (OUTPUT-063).
fn withheld_line(line: &OutputLine<'_>, check: &impl Fn(&Path) -> Result<(), String>) -> Option<String> {
    check(&line.message?.place.as_ref()?.path).err()
}

/// Returns what automation shows of `line`, with `withheld` in the place of its text if there is that.
fn line_state(line: OutputLine<'_>, withheld: Option<String>) -> Value {
    let cut = line.text.char_indices().nth(MAXIMUM_LINE_LENGTH).map(|(position, _)| position).filter(|_| withheld.is_none());
    let message = line.message.map(|message| {
        let place = message.place.as_ref();
        json!({
            "severity": severity_name(message.severity),
            "file": place.map(|known| known.path.display().to_string()),
            "line": place.map(|known| known.line),
            "column": place.and_then(|known| known.column),
        })
    });
    let mut state = json!({
        "text": withheld.is_none().then(|| cut.and_then(|end| line.text.get(..end)).unwrap_or(line.text)),
        "isCut": cut.is_some(),
        "project": line.project_number,
        "kind": line.kind.unwrap_or(OutputLineKind::BuildText).name(),
        "kindSource": line.kind.map(|_| "data"),
        "message": message,
    });
    if let Some((fields, words)) = state.as_object_mut().zip(withheld) {
        fields.insert("withheld".to_owned(), words.into());
    }
    state
}
