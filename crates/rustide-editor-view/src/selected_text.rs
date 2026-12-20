//! The marks of the other places of a text that is selected (specs/editor/symbol-highlights.md).

use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gpui::{App, AppContext, Context, Task};
use rustide_commands::{CommandError, CommandId};
use rustide_editor::TextMarks;
use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_text_search::{SnapshotSearch, TextPattern, TextQuery};
use rustide_user_interface::{
    GroupPlace, OptionsEntry, OptionsHeading, OptionsItem, OptionsPage, OptionsSetting, Setting, SettingsRegistry, TextMarkKind, register_options_page,
};

use crate::EditorView;

/// Whether the other places of a selected text are marked (SYMHIGH-021, OPTEDITOR-001).
pub(crate) const SHOW_SELECTION_MATCHES: Setting<bool> = Setting {
    name: "editor.show-selection-matches",
    default: true,
    description: "Whether the other places with the selected text are marked in the document and in its scroll bar.",
};

/// The page of the options window with the setting.
const GENERAL_PAGE: OptionsEntry = OptionsEntry {
    id: "text-editor.general",
    name: "General",
    parent: Some("text-editor"),
    place: Some(GroupPlace::new(100)),
    search_words: &["highlight", "selection"],
};

/// The most characters of a selected text whose other places are marked (SYMHIGH-010).
const LONGEST_TEXT: usize = 200;

/// The most places that are marked (SYMHIGH-012).
const MOST_PLACES: usize = 100_000;

/// The marks, which lie over those of the symbol and under those of a search (SYMHIGH-011, SYMHIGH-013).
static OTHER_PLACE: TextMarkKind = TextMarkKind {
    id: "editor.selected-text",
    order: 3,
    fill: |colors| colors.selected_text_match,
    border: None,
    scroll_bar: Some(|colors| colors.selected_text_match_scroll_bar),
};

/// The marks of the selected text of an editor and the search for them.
#[derive(Debug, Default)]
pub(crate) struct SelectedText {
    /// The selection that they are for, with the version of its text.
    selected: Option<(Range<ByteOffset>, TextVersion)>,
    /// How many places are marked.
    count: usize,
    /// The search under way.
    search: Option<RunningSearch>,
}

impl SelectedText {
    /// Returns how many places are marked.
    pub(crate) const fn count(&self) -> usize {
        self.count
    }
}

/// A search under way, which dropping this ends.
#[derive(Debug)]
struct RunningSearch {
    /// Tells the search in the background to stop.
    is_stopped: Arc<AtomicBool>,
    /// Takes what it finds.
    _task: Task<()>,
}

impl Drop for RunningSearch {
    fn drop(&mut self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }
}

/// Registers the setting of the marks and its page of the options window.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the setting or the page is already registered.
pub(crate) fn register_selected_text(app: &mut App) -> Result<(), CommandError> {
    let duplicate = |id| CommandError::DuplicateId { id: CommandId::new(id) };
    SettingsRegistry::register(app, &SHOW_SELECTION_MATCHES).map_err(duplicate)?;
    let setting = OptionsSetting::check_box(&SHOW_SELECTION_MATCHES, "Show selection matches").harmless_for_agents();
    let display = OptionsItem::Group { heading: Some(OptionsHeading::Text("Display")), items: vec![OptionsItem::Setting(setting)] };
    register_options_page(app, OptionsPage { entry: GENERAL_PAGE, contents: vec![display] }).map_err(|_| duplicate(GENERAL_PAGE.id))
}

impl EditorView {
    /// Looks for the other places of the selected text when the selection is another one, and takes the marks away when nothing is selected that has some. The
    /// marks before stay until the new ones are there (SYMHIGH-012).
    pub(crate) fn follow_selected_text(&mut self, context: &mut Context<'_, Self>) {
        let Some((selected, snapshot)) = self.selection_to_mark(context) else {
            self.marks.selected_text.selected = None;
            self.marks.selected_text.search = None;
            self.show_other_places(None, context);
            return;
        };
        let wanted = Some((selected.clone(), snapshot.version()));
        if self.marks.selected_text.selected == wanted {
            return;
        }
        let is_stopped = Arc::new(AtomicBool::new(false));
        let stops = Arc::clone(&is_stopped);
        let searching = context.background_spawn(async move { other_places(snapshot, &selected, &stops) });
        let task = context.spawn(async move |view, task_context| {
            let marks = searching.await;
            let shown = view.update(task_context, |this, update_context| {
                this.marks.selected_text.search = None;
                this.show_other_places(marks, update_context);
            });
            if let Err(error) = shown {
                tracing::debug!(%error, "an editor closed before the places of its selected text were found");
            }
        });
        self.marks.selected_text.selected = wanted;
        self.marks.selected_text.search = Some(RunningSearch { is_stopped, _task: task });
    }

    /// Returns the selection and its text's snapshot when its other places are to be marked (SYMHIGH-010, SYMHIGH-013).
    fn selection_to_mark(&self, app: &App) -> Option<(Range<ByteOffset>, TextSnapshot)> {
        if !SettingsRegistry::get(app, &SHOW_SELECTION_MATCHES) {
            return None;
        }
        let model = self.model().filter(|model| model.selections().is_single() && model.selected_rectangle().is_none())?;
        let (selected, snapshot) = (model.selection().range(), model.snapshot());
        let length = selected.end.get().saturating_sub(selected.start.get());
        let can_be_marked = length > 0 && length <= LONGEST_TEXT.saturating_mul(char::MAX.len_utf8());
        if !can_be_marked || snapshot.line_of(selected.start) != snapshot.line_of(selected.end) || self.marks.has_mark_over(model, &selected, OTHER_PLACE.order)
        {
            return None;
        }
        let is_wanted = {
            let text = snapshot.text_in(selected.clone()).ok()?;
            text.chars().count() <= LONGEST_TEXT && !text.trim().is_empty()
        };
        is_wanted.then_some((selected, snapshot))
    }

    /// Shows `marks` in place of those before, or takes these away.
    fn show_other_places(&mut self, marks: Option<TextMarks>, context: &mut Context<'_, Self>) {
        let count = marks.as_ref().map_or(0, TextMarks::count);
        if count == 0 && self.marks.selected_text.count == 0 {
            return;
        }
        self.marks.selected_text.count = count;
        self.marks.set(&OTHER_PLACE, marks);
        context.notify();
    }
}

/// Returns marks for every place of `snapshot` but `selected` that has the text of `selected`, in capitals or small letters, up to [`MOST_PLACES`]; `None` when
/// `is_stopped` was set meanwhile. The time this takes grows with the text, so it is done in the background.
fn other_places(snapshot: TextSnapshot, selected: &Range<ByteOffset>, is_stopped: &AtomicBool) -> Option<TextMarks> {
    let version = snapshot.version();
    let text = snapshot.text_in(selected.clone()).ok()?.into_owned();
    let query = TextQuery { text, should_match_case: false, should_match_whole_word: false, should_use_expressions: false };
    let prepared = TextPattern::new(&query).and_then(|pattern| SnapshotSearch::new(&pattern, snapshot));
    let found = match prepared {
        Ok(search) => search.matches(is_stopped)?,
        Err(message) => {
            tracing::debug!(message, "the selected text cannot be searched for");
            return None;
        }
    };
    let is_other = |place: &Range<ByteOffset>| place.end <= selected.start || selected.end <= place.start;
    let places: Vec<Range<ByteOffset>> = found.ranges.into_iter().filter(is_other).take(MOST_PLACES).collect();
    TextMarks::new(Arc::from(places), version).ok()
}
