//! What a comparison shows and does when it cannot compare the lines of its versions, because one of them has no text to show or cannot be read (COMPARE-062,
//! COMPARE-063).

use std::{
    fs, mem,
    path::PathBuf,
    sync::atomic::Ordering,
    time::{SystemTime, UNIX_EPOCH},
};

use gpui::{AnyElement, App, AppContext as _, Context, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString, Styled as _, Task, div};
use rustide_text::ComparedSide;
use rustide_theme::Theme;
use rustide_user_interface::{DocumentView as _, FileAccess, group_digits, local_time_text, to_pixels};
use rustide_workspace::FileFingerprint;
use serde_json::{Value, json};

use crate::{
    ComparisonDocument, EarlierText, EditorView, SameVersionCheck, VersionReading, VersionWithoutText, comparison_document::side_name,
    comparison_modes::ComparisonMode, earlier_text::EarlierSide, editor_navigation::NavigationReport, editor_view::PlaceToShow,
};

/// What the upper line says of versions that are the same as a whole.
const SAME: &str = "The versions are the same.";

/// What it says of others.
const DIFFERENT: &str = "The versions differ.";

/// What it says when that is not known.
pub(crate) const NOT_COMPARED: &str = "Not compared";

/// What it says until that is known.
pub(crate) const COMPARING: &str = "Comparing...";

/// What tells one state of the file at the right from another: its path, what it holds when it is a text, and which reading it was that led to no text.
type FileState = (PathBuf, Option<FileFingerprint>, Option<u64>);

/// What was found out in the background about the versions of a comparison as a whole.
#[derive(Debug, Default)]
pub(crate) struct WholeVersions {
    /// The state of the file for which that was asked last.
    asked_for: Option<FileState>,
    /// What finds it out.
    looking: Option<Task<()>>,
    /// Whether what is at the right is the same as the version at the left, unless that is not known.
    is_same: Option<bool>,
    /// The size of the file in bytes, when it has no text.
    file_size: Option<u64>,
    /// When the file was changed last, when it has no text.
    file_date: Option<SystemTime>,
    /// What reads the versions again that could not be read.
    reading: Option<Task<()>>,
}

/// What is told of a side in place of its text.
#[derive(Debug)]
pub(crate) struct WithoutText {
    /// Why its text is not shown.
    reason: SharedString,
    /// The size in bytes, unless that is not known.
    size: Option<u64>,
    /// When the version was made, unless that is not known.
    date: Option<SystemTime>,
}

impl WholeVersions {
    /// Returns whether something is still being found out.
    pub(crate) const fn is_busy(&self) -> bool {
        self.looking.is_some() || self.reading.is_some()
    }
}

impl WithoutText {
    /// Returns it for the state (COMPARE-101).
    pub(crate) fn state(&self) -> Value {
        let seconds = self.date.and_then(|date| date.duration_since(UNIX_EPOCH).ok()).map(|since| since.as_secs());
        json!({ "reason": self.reason.as_ref(), "size": self.size, "date": seconds })
    }

    /// Returns what stands in the place of the text on `side`.
    pub(crate) fn render(self, side: ComparedSide, theme: &Theme) -> AnyElement {
        let selector = format!("comparison-without-text-{}", side_name(side));
        let length = self.size.map(|bytes| format!("Size: {} bytes", group_digits(&bytes.to_string())));
        let date = self.date.and_then(local_time_text).map(|date| format!("Date: {date}"));
        let lines = [Some(self.reason), length.map(SharedString::from), date.map(SharedString::from)];
        let shape = div().debug_selector(move || selector).size_full().flex().flex_col().items_start().p(to_pixels(theme.metrics.comparison_names_inset));
        shape.children(lines.into_iter().flatten().map(|line| div().max_w_full().child(line))).into_any_element()
    }
}

impl ComparisonDocument {
    /// Returns whether the version at the left has a text to show, be it that of a file that did not exist. Whoever hands in versions asks it before one
    /// without a text takes the place of the one that is shown.
    pub const fn shows_earlier_text(&self) -> bool {
        self.earlier.shows_text()
    }

    /// Returns why a text cannot be read, when one cannot (COMPARE-063).
    pub fn failure(&self, app: &App) -> Option<SharedString> {
        self.failure_of(ComparedSide::Left, app).or_else(|| self.failure_of(ComparedSide::Right, app))
    }

    /// Returns why the text on `side` cannot be read, when it cannot.
    pub(crate) fn failure_of(&self, side: ComparedSide, app: &App) -> Option<SharedString> {
        if let Some(version) = self.version(side) {
            return version.unreadable().map(|(reason, _)| reason.clone());
        }
        let document = self.document().read(app);
        document.load_error().filter(|_| !document.is_not_showable()).map(|reason| reason.to_owned().into())
    }

    /// Returns what is kept of the version on `side`, or `None` when that is the document.
    pub(crate) const fn version(&self, side: ComparedSide) -> Option<&EarlierSide> {
        match side {
            ComparedSide::Left => Some(&self.earlier),
            ComparedSide::Right => self.later.as_ref(),
        }
    }

    /// Returns what is told of the version on `side` in place of its text, when it is there without one (COMPARE-062).
    pub(crate) fn without_text(&self, side: ComparedSide, app: &App) -> Option<WithoutText> {
        if let Some(version) = self.version(side) {
            return version.not_shown().map(|told| WithoutText { reason: told.reason.clone(), size: told.size, date: told.date });
        }
        let document = self.document().read(app);
        let reason = document.load_error().and_then(|_| document.reason_of_no_text())?;
        Some(WithoutText { reason: VersionWithoutText::reason_of_no_text(reason).into(), size: self.whole.file_size, date: self.whole.file_date })
    }

    /// Returns what the upper line says in place of the number of differences when a side has no text to show: whether the versions differ as a whole, or
    /// that this is not known.
    pub(crate) fn whole_text(&self, app: &App) -> Option<SharedString> {
        if self.failure(app).is_some() {
            return Some(NOT_COMPARED.into());
        }
        let is_left_told = self.earlier.not_shown().is_some();
        if !is_left_told && self.without_text(ComparedSide::Right, app).is_none() {
            return None;
        }
        let is_different = match &self.later {
            Some(later) => self.earlier.is_missing() || later.is_missing(),
            // The same bytes as in the document would be a text on both sides.
            None => !is_left_told || self.document().read(app).is_dirty(),
        };
        let text = match self.whole.is_same {
            _ if is_different => DIFFERENT,
            _ if self.whole.looking.is_some() || self.whole.asked_for.is_none() => COMPARING,
            Some(true) => SAME,
            Some(false) => DIFFERENT,
            None => NOT_COMPARED,
        };
        Some(text.into())
    }

    /// Returns what finds out whether both versions are the same, when one of them has no text to show and both are there. `is_right_there` says whether the
    /// document is, when that is at the right.
    fn whole_check(&self, is_right_there: bool) -> Option<SameVersionCheck> {
        let is_there = |version: &EarlierSide| !version.is_missing() && version.unreadable().is_none();
        if !is_there(&self.earlier) || !self.later.as_ref().map_or(is_right_there, is_there) {
            return None;
        }
        let told = self.earlier.not_shown().or_else(|| self.later.as_ref().and_then(EarlierSide::not_shown));
        told.map(|version| version.check.clone())
    }

    /// Returns the mode in which the sides are drawn: beside each other when one has no text, since there is nothing to join then.
    pub(crate) fn drawn_mode(&self, app: &App) -> ComparisonMode {
        if self.mode == ComparisonMode::Inline && self.whole_text(app).is_some() { ComparisonMode::SideBySide } else { self.mode }
    }

    /// Finds out in the background what is told of the versions as a whole, when a side has no text and the file at the right is not the one for which that
    /// was asked last.
    pub(crate) fn look_at_whole_versions(&mut self, context: &mut Context<'_, Self>) {
        let document = self.document().read(context);
        let failed_reading = document.failed_reading();
        let is_failed = failed_reading.is_some();
        if document.model().is_none() && !is_failed {
            return;
        }
        let state = (document.file_path().to_path_buf(), document.disk_fingerprint(), failed_reading);
        if self.whole.asked_for.as_ref() == Some(&state) {
            return;
        }
        // What the file on the disk is does not matter for a version at the right.
        let is_without_text = self.has_document() && is_failed && document.is_not_showable();
        let check = self.whole_check(is_without_text || !is_failed);
        let file = state.0.clone();
        self.whole = WholeVersions { asked_for: Some(state), reading: self.whole.reading.take(), ..WholeVersions::default() };
        if check.is_none() && !is_without_text {
            return;
        }
        let looking = context.background_spawn(async move {
            let metadata = is_without_text.then(|| fs::metadata(&file)).and_then(Result::ok);
            let is_same = check.and_then(|check| check.is_same(&file));
            (is_same, metadata.as_ref().map(fs::Metadata::len), metadata.and_then(|found| found.modified().ok()))
        });
        self.whole.looking = Some(context.spawn(async move |view, task_context| {
            let (is_same, file_size, file_date) = looking.await;
            let taken = view.update(task_context, |this, update_context| {
                this.whole = WholeVersions { looking: None, is_same, file_size, file_date, ..mem::take(&mut this.whole) };
                update_context.notify();
            });
            if let Err(error) = taken {
                tracing::debug!(%error, "a comparison closed before its versions were compared as a whole");
            }
        }));
    }

    /// Reads each text again that could not be read.
    ///
    /// # Errors
    ///
    /// Returns that all were read, because reading the file again would give up what was changed in it since.
    pub(crate) fn read_again(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let sides = [ComparedSide::Left, ComparedSide::Right].into_iter().zip(self.paths(context));
        let reading_on = |side: ComparedSide| self.version(side).and_then(EarlierSide::unreadable).map(|(_, reading)| reading.clone());
        let readings: Vec<(ComparedSide, PathBuf, VersionReading)> =
            sides.filter_map(|(side, path)| reading_on(side).map(|reading| (side, path, reading))).collect();
        let is_document_unread = self.later.is_none() && self.failure_of(ComparedSide::Right, context).is_some();
        if readings.is_empty() && !is_document_unread {
            return Err("The texts of this comparison were read already.".to_owned());
        }
        if is_document_unread {
            self.document().update(context, EditorView::load);
        }
        if !readings.is_empty() {
            let access = FileAccess::now(context);
            // For an agent it is looked up anew where a path leads, since a link can lead elsewhere by now (COMPARE-105).
            let read = context.background_spawn(async move {
                let read_one = |(side, path, reading): (ComparedSide, PathBuf, VersionReading)| (side, access.check_on_disk(&path).map(|()| reading.read()));
                readings.into_iter().map(read_one).collect::<Vec<_>>()
            });
            self.whole.reading = Some(context.spawn(async move |view, task_context| {
                let found = read.await;
                let taken = view.update(task_context, |this, update_context| {
                    this.whole.reading = None;
                    for (side, version) in found {
                        match version {
                            Ok(text) => this.take_text(side, text, update_context),
                            Err(refusal) => tracing::debug!(refusal, "a version was not read again"),
                        }
                    }
                    update_context.notify();
                });
                if let Err(error) = taken {
                    tracing::debug!(%error, "a comparison closed before its versions were read again");
                }
            }));
        }
        context.notify();
        Ok(())
    }

    /// Shows `version` on `side`, which is no document, unless that has the same text already. What is in view stays (COMPARE-051).
    pub(crate) fn take_text(&mut self, side: ComparedSide, version: EarlierText, context: &mut Context<'_, Self>) {
        let (kept, text) = version.into_side();
        match side {
            ComparedSide::Left => self.earlier = kept,
            ComparedSide::Right => self.later = Some(kept),
        }
        self.whole = WholeVersions::default();
        self.look_at_whole_versions(context);
        context.notify();
        let editor = self.editor(side).clone();
        let known = editor.read(context).model().map(|model| (model.snapshot(), model.snapshot().position_of(model.selection().head)));
        if known.as_ref().zip(text.as_ref().ok()).is_some_and(|((shown, _), file)| shown.is_same_text(&file.snapshot)) {
            return;
        }
        self.compared = None;
        self.is_left_text_new = if side == ComparedSide::Left { text.is_ok() } else { self.is_left_text_new };
        self.shows_first_difference = known.is_none();
        if text.is_err() {
            if let Some((_, is_stopped)) = self.comparing.take() {
                is_stopped.store(true, Ordering::Relaxed);
            }
            self.placed_beside = None;
            self.editor(side.other()).clone().update(context, EditorView::leave_other_text);
        }
        editor.update(context, |view, editor_context| {
            view.finish_load(text, editor_context);
            if let Some((_, caret)) = known {
                view.go_to_place(caret..caret, PlaceToShow::Caret, NavigationReport::Nothing, editor_context);
            }
        });
        self.compare(context);
    }
}
