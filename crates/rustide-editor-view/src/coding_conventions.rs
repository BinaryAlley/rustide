//! The coding conventions of a project that an editor follows (specs/editor/coding-conventions.md): [`FollowedConventions`], and what the editor does with
//! them.
//!
//! They are read in the background, with the file and each time that one of their files can have changed. What the file showed by itself is kept beside them,
//! so that it counts again when they are gone.

use gpui::{App, AppContext as _, Context, EntityId, Subscription, Task};
use rustide_editor::{EditorModel, EditorSettings, Indentation, PreparedChange, TextToChange};
use rustide_text::{Bias, ByteOffset, CodingConventions, IndentStyle, LineEnding, TextEncoding, TextTidying};
use rustide_user_interface::{CommandDispatcher, ConventionFileChanges, DocumentVisibility, WindowActivation};
use rustide_workspace::ConventionFiles;
use serde_json::{Map, Value, json};

use crate::{EditorView, ReadyText, editor_changes::FEATURE_STEP, editor_view::WrittenAs, followed_settings::EditorSwitch};

/// How many bytes a text may have to be tidied while everything waits. A longer one is worked out in the background (CONVENTION-044).
const SHORT_TEXT: usize = 64 * 1024;

/// How often tidying a long text starts again because it was edited meanwhile. Then it is saved as it is, since saving must come to an end.
const MOST_ATTEMPTS: usize = 10;

/// What the step is called that saving makes (CONVENTION-043).
const TIDYING_STEP: &str = "Apply Coding Conventions";

/// The conventions of a document, and what counts where they say nothing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FollowedConventions {
    /// What the convention files say; nothing while the option is off.
    found: CodingConventions,
    /// What the file is written like by itself.
    own: WrittenAs,
    /// Whether the file was empty when it was opened and has not been saved since, so that a convention decides about its encoding (CONVENTION-050).
    is_blank: bool,
}

impl Default for FollowedConventions {
    fn default() -> Self {
        let own = (TextEncoding::Utf8, LineEnding::of_system());
        Self { found: CodingConventions::default(), own, is_blank: false }
    }
}

impl FollowedConventions {
    /// Returns what counts for `text`, which was just read, with the conventions `found`, or those known so far when they were not read with it.
    pub(crate) fn of_text(&self, text: &ReadyText, found: Option<CodingConventions>) -> Self {
        Self {
            found: found.unwrap_or(self.found),
            own: (text.encoding, text.line_ending.unwrap_or_else(LineEnding::of_system)),
            is_blank: text.snapshot.is_empty() && matches!(text.encoding, TextEncoding::Utf8 | TextEncoding::CodePage(_)),
        }
    }

    /// Returns what the file is written like by itself.
    pub(crate) const fn own(&self) -> WrittenAs {
        self.own
    }
}

impl EditorView {
    /// Lets the file be written like `written_as` from now on, where no convention says otherwise. Its text is that of a file that has an encoding.
    pub(crate) fn set_written_as(&mut self, written_as: WrittenAs) {
        self.conventions.own = written_as;
        self.conventions.is_blank = false;
        self.apply_conventions();
    }

    /// Gives the open text what the conventions say, and where they say nothing what the settings say and the file has by itself (CONVENTION-030 to
    /// CONVENTION-033, CONVENTION-050, EDITOR-143).
    pub(crate) fn apply_conventions(&mut self) {
        let FollowedConventions { found, own, is_blank } = self.conventions;
        // The format of a file says how it is read again, whatever the system has (ENCODING-021).
        let detection = self.detection.unwrap_or_default().for_file(self.file_path(), &[]);
        let own_indentation = self.own_indentation.filter(|_| self.followed_settings.is_on(EditorSwitch::AdaptiveFormatting));
        let defaults = EditorSettings::default();
        let Ok(model) = self.model_mut() else { return };
        let used_indentation = match found.indent_style() {
            Some(IndentStyle::Space) => Indentation::Spaces,
            Some(IndentStyle::Tab) => Indentation::Tabs,
            None => own_indentation.unwrap_or(Indentation::Spaces),
        };
        let layout = model.settings().column_layout();
        model.set_indentation(found.tab_size().unwrap_or(defaults.tab_size), found.indent_size().unwrap_or(defaults.indent_size), used_indentation);
        model.set_line_ending(found.line_ending().unwrap_or(own.1));
        if model.settings().column_layout() != layout {
            // What measures the lines by the old columns is of no use any more.
            self.measuring_task = None;
        }
        // An encoding that opening the file again would not find would damage its text then (CONVENTION-051).
        let wanted = found.encoding().filter(|encoding| is_blank && detection.finds(*encoding));
        self.set_encoding(wanted.unwrap_or(own.0));
    }

    /// Follows the convention files while the returned subscription is kept: reads them again when one has changed (CONVENTION-060).
    pub(crate) fn follow_convention_files(context: &mut Context<'_, Self>) -> Subscription {
        ConventionFileChanges::observe(context, Self::read_conventions)
    }

    /// Reads the convention files again when a window becomes active, while the document is on screen and the returned subscription is kept (CONVENTION-060).
    pub(crate) fn follow_window_activation(context: &mut Context<'_, Self>) -> Subscription {
        WindowActivation::observe(context, |this, activation_context| {
            if this.visibility() == DocumentVisibility::Shown {
                this.read_conventions(activation_context);
            }
        })
    }

    /// Returns whether the option is on (CONVENTION-001).
    pub(crate) const fn follows_conventions(&self) -> bool {
        self.followed_settings.is_on(EditorSwitch::FollowProjectCodingConventions)
    }

    /// Returns whether convention files count for the text: the option is on, and it is that of a file in a folder (CONVENTION-010).
    pub(crate) fn has_conventions(&self) -> bool {
        self.follows_conventions() && self.new_name.is_none() && self.file_path().is_absolute()
    }

    /// Reads the convention files, or forgets what they said when the option is off (CONVENTION-002).
    pub(crate) fn follow_conventions_option(&mut self, context: &mut Context<'_, Self>) {
        if self.follows_conventions() {
            self.read_conventions(context);
        } else {
            self.conventions_task = None;
            self.take_conventions(CodingConventions::default(), context);
        }
    }

    /// Reads the convention files of the open document in the background while the option is on, and follows them then. Until that everything goes on with
    /// those known last (CONVENTION-061).
    pub(crate) fn read_conventions(&mut self, context: &mut Context<'_, Self>) {
        if !self.has_conventions() || self.model().is_none() {
            return;
        }
        let path = self.file_path().to_path_buf();
        self.conventions_task = Some(context.spawn(async move |view, task_context| {
            let found = task_context.background_spawn(async move { ConventionFiles::conventions_of(&path) }).await;
            if let Err(error) = view.update(task_context, |this, update_context| this.take_conventions(found, update_context)) {
                tracing::debug!(%error, "an editor closed before its coding conventions were read");
            }
        }));
    }

    /// Follows the conventions `found` from now on. The text stays as it is (CONVENTION-033).
    fn take_conventions(&mut self, found: CodingConventions, context: &mut Context<'_, Self>) {
        if self.conventions.found == found {
            return;
        }
        self.conventions.found = found;
        self.apply_conventions();
        self.measure_lines(context);
        context.notify();
    }

    /// Takes note that the file was written in `encoding`, which it keeps from then on (CONVENTION-050), and says so when it is a convention file
    /// (CONVENTION-060).
    pub(crate) fn note_written(&mut self, encoding: TextEncoding, context: &mut Context<'_, Self>) {
        if self.conventions.is_blank {
            self.conventions.own.0 = encoding;
            self.conventions.is_blank = false;
            self.apply_conventions();
        }
        if ConventionFiles::is_one(self.file_path()) {
            ConventionFileChanges::report(context);
        }
    }

    /// Changes the text as the conventions want it to be saved, as one step (CONVENTION-040 to CONVENTION-043). Returns the task that ends when a long text was
    /// changed or why that failed, or `None` when there is nothing to wait for (CONVENTION-044).
    pub(crate) fn tidy_before_saving(&mut self, context: &mut Context<'_, Self>) -> Option<Task<Result<(), String>>> {
        let asking = context.entity_id();
        let (base, tidying, ends) = self.text_to_tidy(asking, context)?;
        if base.snapshot().length().get() <= SHORT_TEXT {
            let put = tidied(base, tidying, &ends).and_then(|change| change.map_or(Ok(()), |tidy| self.put_tidying(tidy, context)));
            return put.err().map(|reason| Task::ready(Err(reason)));
        }
        let origin = CommandDispatcher::origin(context);
        Some(context.spawn(async move |view, task_context| {
            for _ in 0..MOST_ATTEMPTS {
                let Ok(Some((taken, wanted, stands))) = view.read_with(task_context, |this, app| this.text_to_tidy(asking, app)) else { return Ok(()) };
                let kept = stands.clone();
                let Some(change) = task_context.background_spawn(async move { tidied(taken, wanted, &kept) }).await? else { return Ok(()) };
                // This is later than the command, so it says on whose behalf it is.
                let put = task_context.update(|app| {
                    CommandDispatcher::run_for(app, origin, |origin_app| {
                        view.update(origin_app, |this, update_context| {
                            let is_current = this.model().is_some_and(|model| model.takes(&change)) && this.ends_to_keep(asking, update_context) == stands;
                            is_current.then(|| this.put_tidying(change, update_context))
                        })
                    })
                });
                if let Some(outcome) = put.unwrap_or(Some(Ok(()))) {
                    return outcome;
                }
            }
            tracing::info!("a text was edited again and again while it was to be saved, so its coding conventions were not applied");
            Ok(())
        }))
    }

    /// Returns the text with what the conventions want done to it and the places that stay as they are ([`Self::ends_to_keep`]), or `None` when nothing is done
    /// to it: they want nothing, it has no edits to save, or a new name is being typed for a symbol in it, which any other change of the text would give up
    /// (RENAME-018). `asking` is this editor.
    fn text_to_tidy(&self, asking: EntityId, app: &App) -> Option<(TextToChange, TextTidying, Vec<ByteOffset>)> {
        let model = self.model().filter(|model| model.is_modified())?;
        if self.embedding.is_inside() || self.rename_box.is_some() || self.rename.is_some() || self.draws_other_name() {
            return None;
        }
        let tidying = self.conventions.found.tidying(model.line_ending())?;
        Some((model.text_to_change(), tidying, self.ends_to_keep(asking, app)))
    }

    /// Returns where selections begin and end, before which nothing goes: those of this editor, which is `asking`, and those of the comparisons on the screen
    /// in which its text is changed too (CONVENTION-042).
    fn ends_to_keep(&self, asking: EntityId, app: &App) -> Vec<ByteOffset> {
        let Some(model) = self.model() else { return Vec::new() };
        let mut ends = selection_ends(model);
        for editor in Self::shown_second_views_of(asking, app) {
            let Some(second) = editor.read(app).model() else { continue };
            ends.extend(selection_ends(second).into_iter().filter_map(|end| model.map_offset(end, second.version(), Bias::Right).ok()));
        }
        ends
    }

    /// Puts `change` in place, which tidies the text.
    fn put_tidying(&mut self, change: PreparedChange, context: &mut Context<'_, Self>) -> Result<(), String> {
        let top_line = self.top_line();
        let model = self.model_to_change(context)?;
        let version = model.version();
        let made = model.put_tidying(change, FEATURE_STEP).map_err(|error| error.to_string())?;
        self.follow_step(made, TIDYING_STEP.into(), (version, top_line), context);
        Ok(())
    }

    /// Returns `state` with the conventions and the widths that are used added (CONVENTION-080).
    pub(crate) fn with_coding_conventions(&self, mut state: Value) -> Value {
        if let (Some(fields), Some(model)) = (state.as_object_mut(), self.model()) {
            fields.insert("tabSize".to_owned(), json!(model.settings().tab_size));
            fields.insert("indentSize".to_owned(), json!(model.settings().indent_size));
            let conventions = || self.conventions.found.pairs().into_iter().map(|(name, value)| (state_name(name), state_value(value))).collect::<Map<_, _>>();
            fields.insert("codingConventions".to_owned(), if self.follows_conventions() { Value::Object(conventions()) } else { Value::Null });
        }
        state
    }
}

/// Returns where the selections of `model` begin and end.
fn selection_ends(model: &EditorModel) -> Vec<ByteOffset> {
    model.selections().all().flat_map(|selection| [selection.anchor, selection.head]).collect()
}

/// Works out the change that `tidying` makes of `base` while the selections end at `ends`, or returns `None` when there is nothing to change.
fn tidied(base: TextToChange, tidying: TextTidying, ends: &[ByteOffset]) -> Result<Option<PreparedChange>, String> {
    let edits = tidying.edits(base.snapshot(), ends);
    if edits.is_empty() { Ok(None) } else { base.change(edits).map(Some).map_err(|error| error.to_string()) }
}

/// Returns what the state calls the pair `name` of a convention file, such as `indentStyle` for `indent_style`.
fn state_name(name: &str) -> String {
    let mut words = name.split('_');
    let first = words.next().unwrap_or_default().to_owned();
    words.fold(first, |all, word| {
        let mut characters = word.chars();
        all.chars().chain(characters.next().map(|character| character.to_ascii_uppercase())).chain(characters).collect()
    })
}

/// Returns `value` of a convention file as the state has it: a number, whether something is so, or a text.
fn state_value(value: String) -> Value {
    serde_json::from_str(&value).unwrap_or(Value::String(value))
}
