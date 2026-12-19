//! The [`OutputService`] type.

use std::{collections::BTreeMap, rc::Rc, time::Duration};

use gpui::{App, AppContext as _, Context, Entity, Global, Task};
use rustide_workspace::{FilePlace, OutputLimits, OutputLine, OutputSnapshot, OutputText};
use serde_json::{Value, json};

use crate::{DocumentEdits, DocumentEditsEvent, StatePart, StateRegistry, drop_in_background, error_list_service::severity_name};

/// How long changes of an output are collected before the next time they are taken over: about a frame (OUTPUT-041).
const TAKE_OVER_INTERVAL: Duration = Duration::from_millis(16);

/// The most characters of a line that the state holds (OUTPUT-060).
const MAXIMUM_LINE_LENGTH: usize = 10_000;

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
/// - Closing the solution empties every output and takes it off the list. The feature keeps its [`OutputText`] and can write again.
///
/// The user interface thread does the same little work however much is written: at most once a frame it looks at how many lines there are.
#[derive(Debug, Default)]
pub struct OutputService {
    /// The outputs, by name.
    outputs: BTreeMap<&'static str, RegisteredOutput>,
    /// The name of the chosen output.
    chosen: Option<&'static str>,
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
}

impl OutputService {
    /// Registers the output `name` and returns the text to write to.
    ///
    /// # Errors
    ///
    /// Returns the name when an output with it is already registered.
    pub fn register(app: &mut App, name: &'static str) -> Result<OutputText, &'static str> {
        Self::service(app).update(app, |this, context| this.add(name, context))
    }

    /// Lists and chooses the output `name`, as a feature does when it starts work that writes there (BUILD-050). Returns whether there is such an output.
    pub fn choose(app: &mut App, name: &str) -> bool {
        Self::service(app).update(app, |this, context| this.show(name, context))
    }

    /// Empties every output and takes it off the list, as closing the solution does (OUTPUT-013).
    pub(crate) fn clear(app: &mut App) {
        let Some(service) = app.try_global::<MainOutput>().map(|main| main.0.clone()) else { return };
        service.update(app, |this, context| {
            this.chosen = None;
            for output in this.outputs.values_mut() {
                output.is_listed = false;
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
        Self::service(app).update(app, |this, context| {
            if this.outputs.get(name).is_some_and(|output| output.is_listed) && this.show(name, context) {
                return Ok(());
            }
            Err(format!("There is no output named \"{name}\"."))
        })
    }

    /// Returns the place that the message in line `index` of the chosen output names, as it is now, or `None` when that line names none.
    pub(crate) fn place_at(app: &App, index: usize) -> Option<FilePlace> {
        let service = app.try_global::<MainOutput>()?.0.read(app);
        let text = &service.outputs.get(service.chosen?)?.text;
        let place = text.snapshot().line(index)?.message?.place.clone()?;
        let position = text.current_position(&place);
        Some(FilePlace { line: position.line, column: position.column, ..place })
    }

    /// Registers the long state `output.text` (OUTPUT-060).
    ///
    /// # Errors
    ///
    /// Returns the identifier when the state is already registered.
    pub(crate) fn register_state(app: &mut App) -> Result<(), &'static str> {
        let service = Self::service(app);
        StateRegistry::register_long(
            app,
            "output.text",
            "The text of the Output window: the names of the outputs that were written to, the one that is chosen, and its lines from firstLine on out of lineCount, each with its text, whether that was cut because it is very long, the number of its project, and for a message its severity and the place it names. When older lines were removed, removedLineCount says how many, and so does the first line.",
            Rc::new(move |reader_app, part| service.read(reader_app).state(part)),
        )
    }

    /// Returns the service of `app`, which has none until it is needed.
    fn service(app: &mut App) -> Entity<Self> {
        if let Some(main) = app.try_global::<MainOutput>() {
            return main.0.clone();
        }
        let service = app.new(|_| Self::default());
        app.set_global(MainOutput(service.clone()));
        DocumentEdits::follow(app, Rc::new(|event, follower_app| Self::follow_edits(follower_app, event)));
        service
    }

    /// Makes the places that messages name follow an edit of their document, or forget its edits when it was closed without saving.
    fn follow_edits(app: &App, event: DocumentEditsEvent<'_>) {
        for output in Self::outputs(app) {
            match event {
                DocumentEditsEvent::Edited { path, edit, .. } => output.map_through_edit(path, edit.replaced.clone(), edit.new_end),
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

    /// Adds the output `name` and follows what is written to it.
    fn add(&mut self, name: &'static str, context: &mut Context<'_, Self>) -> Result<OutputText, &'static str> {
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
        self.outputs.insert(name, RegisteredOutput { _following: following, text: text.clone(), is_listed: false });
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

    /// Returns the outputs and the lines of `part` of the chosen one. The work for it depends on the number of those lines only (LONGSTATE-030).
    fn state(&self, part: StatePart) -> Value {
        let names: Vec<&str> = self.outputs.iter().filter(|(_, output)| output.is_listed).map(|(name, _)| *name).collect();
        let chosen = self.chosen.and_then(|name| self.outputs.get(name));
        let snapshot = chosen.map_or_else(OutputSnapshot::default, |output| output.text.snapshot());
        let lines: Vec<Value> = (part.start()..snapshot.line_count()).take(part.count()).filter_map(|index| snapshot.line(index)).map(line_state).collect();
        json!({
            "outputs": names,
            "selected": self.chosen,
            "lines": lines,
            "firstLine": part.start(),
            "lineCount": snapshot.line_count(),
            "removedLineCount": snapshot.removed_line_count(),
        })
    }
}

/// Returns what automation shows of `line`.
fn line_state(line: OutputLine<'_>) -> Value {
    let cut = line.text.char_indices().nth(MAXIMUM_LINE_LENGTH).map(|(position, _)| position);
    let message = line.message.map(|message| {
        let place = message.place.as_ref();
        json!({
            "severity": severity_name(message.severity),
            "file": place.map(|known| known.path.display().to_string()),
            "line": place.map(|known| known.line),
            "column": place.and_then(|known| known.column),
        })
    });
    json!({
        "text": cut.and_then(|end| line.text.get(..end)).unwrap_or(line.text),
        "isCut": cut.is_some(),
        "project": line.project_number,
        "message": message,
    })
}
