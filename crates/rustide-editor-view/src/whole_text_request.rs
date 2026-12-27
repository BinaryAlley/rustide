//! The [`WholeTextRequest`] and [`WholeTextQuestion`] types: what is asked of the language service about the whole text of a document, once for each text
//! (SYNTAX-087, DIAG-010).

use std::{future::Future, pin::Pin, time::Duration};

use gpui::{AppContext as _, Context, Task};
use rustide_language::{LanguageDocument, LanguageServiceError};
use rustide_text::{TextSnapshot, TextVersion};
use rustide_user_interface::DocumentVisibility;

use crate::{EditorView, failed_requests::FailedRequests, inheritance_margin::QUIET_TIME};

/// What decides the answer about a whole text, so that something else in one of them is a reason to ask again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AskedAbout {
    /// The version of the text.
    pub(crate) version: TextVersion,
    /// What the language services know, by how often that has changed (SYNTAX-083).
    pub(crate) knowledge: u64,
    /// How often other documents were edited; 0 when the answer does not depend on them.
    pub(crate) edits_elsewhere: u64,
}

/// How far the question about the current text got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RequestProgress {
    /// Something was edited, which has to stay still for [`QUIET_TIME`] first.
    Settling,
    /// It can be asked as soon as the document is on screen and has its colors.
    Due,
    /// It was asked, or is repeated after a pause.
    Asked,
    /// It was answered.
    Answered,
}

/// The request of one kind about the whole text of a document, one at a time. What was answered is kept elsewhere.
#[derive(Debug)]
pub(crate) struct WholeTextRequest {
    /// What the rest is about; `None` until the text is open.
    about: Option<AskedAbout>,
    /// How far the question about it got.
    progress: RequestProgress,
    /// The requests about it that failed in a row.
    failed: FailedRequests,
    /// Waits for the text to stay still, or for the answer; dropping it cancels the request.
    task: Option<Task<()>>,
    /// Whether it may be asked, until its answer, although no tab shows the document (DIAG-011).
    can_ask_while_hidden: bool,
}

impl Default for WholeTextRequest {
    fn default() -> Self {
        Self { about: None, progress: RequestProgress::Due, failed: FailedRequests::default(), task: None, can_ask_while_hidden: false }
    }
}

impl WholeTextRequest {
    /// Returns whether the last answer is about `about`.
    pub(crate) fn is_answered(&self, about: AskedAbout) -> bool {
        self.progress == RequestProgress::Answered && self.about == Some(about)
    }

    /// Returns whether it waits for the text to stay still or for its answer.
    pub(crate) const fn is_under_way(&self) -> bool {
        matches!(self.progress, RequestProgress::Settling | RequestProgress::Asked)
    }

    /// Lets the question be asked once although no tab shows the document.
    pub(crate) const fn let_ask_while_hidden(&mut self) {
        self.can_ask_while_hidden = true;
    }

    /// Cancels the request under way, so that the question begins anew the next time.
    pub(crate) fn cancel(&mut self) {
        if self.is_under_way() {
            *self = Self::default();
        }
    }
}

/// The answer to a [`WholeTextQuestion`], which arrives later. Dropping it cancels the request.
pub(crate) type PendingAnswer<Answer> = Pin<Box<dyn Future<Output = Result<Answer, LanguageServiceError>> + Send>>;

/// A kind of question about the whole text of a document.
pub(crate) trait WholeTextQuestion: 'static {
    /// What the language service answers.
    type Answer: Send + 'static;

    /// Returns the request of this kind of `view`.
    fn request_of(view: &mut EditorView) -> &mut WholeTextRequest;

    /// Asks `document` about `snapshot`, its current text.
    fn ask(document: &mut dyn LanguageDocument, snapshot: &TextSnapshot) -> PendingAnswer<Self::Answer>;

    /// Lets `view` show `answer`, which is about the text at `version`, in the place of the one before.
    fn take(view: &mut EditorView, answer: Self::Answer, version: TextVersion, context: &mut Context<'_, EditorView>);
}

impl EditorView {
    /// Asks the language service a question about the current text once for each `about`: when the document is on screen, has its colors, and what was edited
    /// has stayed still for [`QUIET_TIME`] (SYNTAX-087), or when a peek view that shows the document is so (DIAG-012), or when it is the turn of a hidden
    /// document ([`WholeTextRequest::let_ask_while_hidden`]). Something newer cancels the request under way. What was answered before stays until the answer.
    /// Does nothing for a file that no language service serves.
    pub(crate) fn follow_whole_text<Question: WholeTextQuestion>(&mut self, about: AskedAbout, context: &mut Context<'_, Self>) {
        if !self.has_language_document() {
            return;
        }
        self.note_what_is_asked_about::<Question>(about, context);
        let can_ask = if self.visibility() == DocumentVisibility::Shown { self.has_colors_in_view() } else { self.can_ask_unseen::<Question>() };
        let can_ask = can_ask || self.has_waiting_followers();
        if Question::request_of(self).progress != RequestProgress::Due || !can_ask {
            return;
        }
        let service_run = self.service_run();
        let executor = context.background_executor().clone();
        let request = Question::request_of(self);
        let Some(pause) = request.failed.pause(executor.now(), service_run) else {
            request.can_ask_while_hidden = false;
            return;
        };
        request.progress = RequestProgress::Asked;
        request.task = Some(context.spawn(async move |view, task_context| {
            if !pause.is_zero() {
                executor.timer(pause).await;
            }
            let asked = view.update(task_context, |this, _| {
                // What waited to be repeated can wait until the document is shown.
                if this.visibility() != DocumentVisibility::Shown && !this.can_ask_unseen::<Question>() {
                    Question::request_of(this).progress = RequestProgress::Due;
                    return None;
                }
                let snapshot = this.model()?.snapshot();
                Some(Question::ask(this.language_document()?, &snapshot))
            });
            let Ok(Some(pending)) = asked else { return };
            // A long answer is turned into places of the text away from the thread that draws.
            let answer = task_context.background_spawn(pending).await;
            let finished = view.update(task_context, |this, update_context| this.finish_whole_text::<Question>(answer, about, update_context));
            if let Err(error) = finished {
                tracing::debug!(%error, "an editor closed before the question about its text was answered");
            }
        }));
    }

    /// Returns whether the question can be asked although the document is not on screen: a peek view shows it, or it has its turn.
    fn can_ask_unseen<Question: WholeTextQuestion>(&mut self) -> bool {
        Question::request_of(self).can_ask_while_hidden || self.has_waiting_followers()
    }

    /// Begins anew when `about` is not what was asked about last.
    fn note_what_is_asked_about<Question: WholeTextQuestion>(&mut self, about: AskedAbout, context: &Context<'_, Self>) {
        let request = Question::request_of(self);
        if request.about == Some(about) {
            return;
        }
        let is_edited = request.about.is_some_and(|before| (before.version, before.edits_elsewhere) != (about.version, about.edits_elsewhere));
        let is_settling = is_edited || request.progress == RequestProgress::Settling;
        request.about = Some(about);
        request.failed = FailedRequests::default();
        if !is_settling {
            request.progress = RequestProgress::Due;
            request.task = None;
        } else if is_edited {
            request.progress = RequestProgress::Settling;
            request.task = Some(Self::settle_after::<Question>(QUIET_TIME, context));
        }
    }

    /// Goes on with the question when nothing was edited for `quiet_time`.
    fn settle_after<Question: WholeTextQuestion>(quiet_time: Duration, context: &Context<'_, Self>) -> Task<()> {
        let executor = context.background_executor().clone();
        context.spawn(async move |view, task_context| {
            executor.timer(quiet_time).await;
            let settled = view.update(task_context, |this, update_context| {
                let request = Question::request_of(this);
                request.progress = RequestProgress::Due;
                let Some(about) = request.about else { return };
                this.follow_whole_text::<Question>(about, update_context);
            });
            if let Err(error) = settled {
                tracing::debug!(%error, "an editor closed before the question about its text was asked");
            }
        })
    }

    /// Takes `answer`, the one about `about`, in the place of the one before. A failure is repeated as [`FailedRequests`] says, and changes nothing that is
    /// shown.
    fn finish_whole_text<Question: WholeTextQuestion>(
        &mut self,
        answer: Result<Question::Answer, LanguageServiceError>,
        about: AskedAbout,
        context: &mut Context<'_, Self>,
    ) {
        let service_run = self.service_run();
        let request = Question::request_of(self);
        match answer {
            Ok(found) => {
                request.progress = RequestProgress::Answered;
                request.can_ask_while_hidden = false;
                request.failed = FailedRequests::default();
                Question::take(self, found, about.version, context);
                self.whole_text_answers = self.whole_text_answers.saturating_add(1);
                context.notify();
            }
            Err(error) => {
                tracing::debug!(%error, "a question about the text of a document was not answered");
                request.progress = RequestProgress::Due;
                if matches!(error, LanguageServiceError::Failed { .. } | LanguageServiceError::Unavailable { .. }) {
                    request.failed.add(context.background_executor().now(), service_run);
                    self.follow_whole_text::<Question>(about, context);
                }
            }
        }
    }
}
