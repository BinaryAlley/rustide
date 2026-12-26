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
    ComparisonDocument, EarlierText, EditorView, comparison_document::side_name, comparison_modes::ComparisonMode, earlier_text::EarlierSide,
    editor_navigation::NavigationReport, editor_view::PlaceToShow,
};

/// What the upper line says of versions that are the same as a whole.
const SAME: &str = "The versions are the same.";

/// What it says of others.
const DIFFERENT: &str = "The versions differ.";

/// What it says when that is not known.
pub(crate) const NOT_COMPARED: &str = "Not compared";

/// What it says until that is known.
pub(crate) const COMPARING: &str = "Comparing...";

/// What tells one state of the file at the right from another: its path, what it holds when it is a text, and whether it could not be opened.
type FileState = (PathBuf, Option<FileFingerprint>, bool);

/// What was found out in the background about the versions of a comparison as a whole.
#[derive(Debug, Default)]
pub(crate) struct WholeVersions {
    /// The state of the file for which that was asked last.
    asked_for: Option<FileState>,
    /// What finds it out.
    looking: Option<Task<()>>,
    /// Whether the file is the same as the version at the left, unless that is not known.
    is_same: Option<bool>,
    /// The size of the file in bytes, when it has no text.
    file_size: Option<u64>,
    /// When the file was changed last, when it has no text.
    file_date: Option<SystemTime>,
    /// What reads the version at the left again.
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
        matches!(self.earlier, EarlierSide::Text { .. } | EarlierSide::Missing)
    }

    /// Returns why a text cannot be read, when one cannot (COMPARE-063).
    pub fn failure(&self, app: &App) -> Option<SharedString> {
        self.failure_of(ComparedSide::Left, app).or_else(|| self.failure_of(ComparedSide::Right, app))
    }

    /// Returns why the text on `side` cannot be read, when it cannot.
    pub(crate) fn failure_of(&self, side: ComparedSide, app: &App) -> Option<SharedString> {
        match (side, &self.earlier) {
            (ComparedSide::Left, EarlierSide::Unreadable { reason, .. }) => Some(reason.clone()),
            (ComparedSide::Left, EarlierSide::Text { .. } | EarlierSide::Missing | EarlierSide::NotShown(_)) => None,
            (ComparedSide::Right, _) => {
                let document = self.document().read(app);
                document.load_error().filter(|_| !document.is_not_showable()).map(|reason| reason.to_owned().into())
            }
        }
    }

    /// Returns what is told of the version on `side` in place of its text, when it is there without one (COMPARE-062).
    pub(crate) fn without_text(&self, side: ComparedSide, app: &App) -> Option<WithoutText> {
        match (side, &self.earlier) {
            (ComparedSide::Left, EarlierSide::NotShown(version)) => {
                Some(WithoutText { reason: version.reason.clone(), size: version.size, date: version.date })
            }
            (ComparedSide::Left, EarlierSide::Text { .. } | EarlierSide::Missing | EarlierSide::Unreadable { .. }) => None,
            (ComparedSide::Right, _) => {
                let document = self.document().read(app);
                let reason = document.load_error().filter(|_| document.is_not_showable())?;
                Some(WithoutText { reason: reason.to_owned().into(), size: self.whole.file_size, date: self.whole.file_date })
            }
        }
    }

    /// Returns what the upper line says in place of the number of differences when a side has no text to show: whether the versions differ as a whole, or
    /// that this is not known.
    pub(crate) fn whole_text(&self, app: &App) -> Option<SharedString> {
        if self.failure(app).is_some() {
            return Some(NOT_COMPARED.into());
        }
        let document = self.document().read(app);
        let text = match &self.earlier {
            EarlierSide::NotShown(_) if !self.has_document() || document.is_dirty() => DIFFERENT,
            EarlierSide::NotShown(_) if self.whole.looking.is_some() || self.whole.asked_for.is_none() => COMPARING,
            EarlierSide::NotShown(_) => match self.whole.is_same {
                Some(true) => SAME,
                Some(false) => DIFFERENT,
                None => NOT_COMPARED,
            },
            // The same bytes would be a text on both sides.
            EarlierSide::Text { .. } | EarlierSide::Missing => {
                document.load_error()?;
                DIFFERENT
            }
            EarlierSide::Unreadable { .. } => return None,
        };
        Some(text.into())
    }

    /// Returns the mode in which the sides are drawn: beside each other when one has no text, since there is nothing to join then.
    pub(crate) fn drawn_mode(&self, app: &App) -> ComparisonMode {
        if self.mode == ComparisonMode::Inline && self.whole_text(app).is_some() { ComparisonMode::SideBySide } else { self.mode }
    }

    /// Finds out in the background what is told of the versions as a whole, when a side has no text and the file at the right is not the one for which that
    /// was asked last.
    pub(crate) fn look_at_whole_versions(&mut self, context: &mut Context<'_, Self>) {
        let document = self.document().read(context);
        let is_failed = document.load_error().is_some();
        if !self.has_document() || (document.model().is_none() && !is_failed) {
            return;
        }
        let state = (document.file_path().to_path_buf(), document.disk_fingerprint(), is_failed);
        if self.whole.asked_for.as_ref() == Some(&state) {
            return;
        }
        let is_without_text = is_failed && document.is_not_showable();
        let check = match &self.earlier {
            EarlierSide::NotShown(version) if is_without_text || !is_failed => Some(version.check.clone()),
            EarlierSide::NotShown(_) | EarlierSide::Text { .. } | EarlierSide::Missing | EarlierSide::Unreadable { .. } => None,
        };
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
        let reading = match &self.earlier {
            EarlierSide::Unreadable { reading, .. } => Some(reading.clone()),
            EarlierSide::Text { .. } | EarlierSide::Missing | EarlierSide::NotShown(_) => None,
        };
        let is_right_unread = self.failure_of(ComparedSide::Right, context).is_some();
        if reading.is_none() && !is_right_unread {
            return Err("The texts of this comparison were read already.".to_owned());
        }
        if is_right_unread {
            self.document().update(context, EditorView::load);
        }
        if let Some(reading) = reading {
            let (access, path) = (FileAccess::now(context), self.earlier_path.clone());
            // For an agent it is looked up anew where the path leads, since a link can lead elsewhere by now (COMPARE-105).
            let read = context.background_spawn(async move { access.check_on_disk(&path).map(|()| reading.read()) });
            self.whole.reading = Some(context.spawn(async move |view, task_context| {
                let found = read.await;
                let taken = view.update(task_context, |this, update_context| {
                    this.whole.reading = None;
                    match found {
                        Ok(earlier_text) => this.take_earlier_text(earlier_text, update_context),
                        Err(refusal) => tracing::debug!(refusal, "an earlier version was not read again"),
                    }
                    update_context.notify();
                });
                if let Err(error) = taken {
                    tracing::debug!(%error, "a comparison closed before its earlier version was read again");
                }
            }));
        }
        context.notify();
        Ok(())
    }

    /// Shows `earlier_text` at the left, unless that has the same text already. What is in view stays (COMPARE-051).
    pub(crate) fn take_earlier_text(&mut self, earlier_text: EarlierText, context: &mut Context<'_, Self>) {
        let (earlier, text) = earlier_text.into_side();
        self.earlier = earlier;
        self.whole = WholeVersions::default();
        self.look_at_whole_versions(context);
        context.notify();
        let left = self.editor(ComparedSide::Left).clone();
        let known = left.read(context).model().map(|model| (model.snapshot(), model.snapshot().position_of(model.selection().head)));
        if known.as_ref().zip(text.as_ref().ok()).is_some_and(|((shown, _), file)| shown.has_text(&file.text)) {
            return;
        }
        self.compared = None;
        self.is_left_text_new = text.is_ok();
        self.shows_first_difference = known.is_none();
        if text.is_err() {
            if let Some((_, is_stopped)) = self.comparing.take() {
                is_stopped.store(true, Ordering::Relaxed);
            }
            self.placed_beside = None;
            self.editor(ComparedSide::Right).clone().update(context, EditorView::leave_other_text);
        }
        left.update(context, |view, editor_context| {
            view.finish_load(text, editor_context);
            if let Some((_, caret)) = known {
                view.go_to_place(caret..caret, PlaceToShow::Caret, NavigationReport::Nothing, editor_context);
            }
        });
        self.compare(context);
    }
}
