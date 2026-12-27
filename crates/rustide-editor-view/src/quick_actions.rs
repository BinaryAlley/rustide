//! The quick actions at the caret (specs/editor/quick-actions.md): when the language service is asked for them, and when they go.

use std::{ops::Range, rc::Rc, time::Duration};

use gpui::{App, Context, Subscription, Task};
use rustide_language::{LanguageServiceError, PendingQuickActions, QuickActionKind, QuickActionList};
use rustide_text::{ByteOffset, LineIndex, TextVersion};
use rustide_user_interface::{DocumentVisibility, LanguageHostStops, LanguageKnowledge};
use serde_json::{Value, json};

use crate::EditorView;

/// How long the caret must rest before the actions are asked for (QUICKACT-003).
const REST_TIME: Duration = Duration::from_millis(250);

/// The quick actions of an editor and the request for them.
#[derive(Debug, Default)]
pub(crate) struct QuickActions {
    /// What was asked for last, or is about to be.
    asked: Option<AskedActions>,
    /// Waits for the caret to rest and then for the answer. Dropping it cancels the request.
    task: Option<Task<()>>,
    /// What was offered last on the caret's line, which decides the glyph.
    offered: Option<OfferedActions>,
    /// Whether the pointer is on the glyph.
    pub(crate) is_glyph_pointed: bool,
    /// How often the language host had stopped when this last looked.
    seen_stops: u64,
}

/// What actions are asked for with.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AskedActions {
    /// What is selected, empty for a caret.
    selection: Range<ByteOffset>,
    /// The version of the text.
    version: TextVersion,
    /// What the language services know, by the number of changes.
    knowledge: u64,
    /// The run of the language service.
    service_run: u64,
}

impl AskedActions {
    /// Returns whether both are for the same selection in the same text.
    fn is_same_place(&self, other: &Self) -> bool {
        self.selection == other.selection && self.version == other.version
    }
}

/// Actions that the language service has offered, at least one.
#[derive(Debug, Clone)]
struct OfferedActions {
    /// The place they are for.
    asked: AskedActions,
    /// The line of the caret then.
    line: LineIndex,
    /// The actions.
    list: Rc<QuickActionList>,
}

/// Which glyph stands for what is offered (QUICKACT-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuickActionGlyph {
    /// There is a fix for an error.
    Error,
    /// There is a fix for something less.
    Fix,
    /// There are only refactorings.
    Refactoring,
}

impl QuickActionGlyph {
    /// Returns the glyph of a list whose most important action is of `kind`.
    const fn of(kind: QuickActionKind) -> Self {
        match kind {
            QuickActionKind::Error => Self::Error,
            QuickActionKind::Warning | QuickActionKind::Suggestion => Self::Fix,
            QuickActionKind::Refactoring => Self::Refactoring,
        }
    }

    /// Returns its name for automation.
    const fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Fix => "fix",
            Self::Refactoring => "refactoring",
        }
    }

    /// Returns the name of its icon.
    pub(crate) const fn icon(self) -> &'static str {
        match self {
            Self::Error => "quick-actions-error",
            Self::Fix => "quick-actions",
            Self::Refactoring => "quick-actions-refactoring",
        }
    }
}

impl EditorView {
    /// Lets go of the actions when the language host stops, while the returned subscription is kept (QUICKACT-026).
    pub(crate) fn follow_host_stops(context: &mut Context<'_, Self>) -> Subscription {
        context.observe_global::<LanguageHostStops>(Self::follow_quick_actions)
    }

    /// Asks for the actions at the caret once it has rested there, and takes the glyph away when it is not for this line or text any more (QUICKACT-003). Costs
    /// next to nothing when nothing has changed.
    pub(crate) fn follow_quick_actions(&mut self, context: &mut Context<'_, Self>) {
        self.forget_actions_of_stopped_host(context);
        if self.visibility() != DocumentVisibility::Shown {
            return;
        }
        let Some((asked, line)) = self.place_of_actions(context) else {
            self.forget_quick_actions(context);
            return;
        };
        if self.quick_actions.offered.as_ref().is_some_and(|offered| offered.asked.version != asked.version || offered.line != line) {
            self.quick_actions.offered = None;
            context.notify();
        }
        if self.quick_actions.asked.as_ref() != Some(&asked) {
            self.ask_for_actions(asked, REST_TIME, context);
        }
    }

    /// Drops everything that is known and asked for.
    pub(crate) fn forget_quick_actions(&mut self, context: &mut Context<'_, Self>) {
        self.quick_actions.asked = None;
        self.quick_actions.task = None;
        if self.quick_actions.offered.take().is_some() {
            context.notify();
        }
    }

    /// Drops what the language host offered before it stopped. It is not asked again until the caret moves or something else is known, so that a host that
    /// stops over this very request is not started again and again (QUICKACT-026).
    fn forget_actions_of_stopped_host(&mut self, context: &mut Context<'_, Self>) {
        let stops = LanguageHostStops::count(context);
        if self.quick_actions.seen_stops != stops {
            self.quick_actions.seen_stops = stops;
            self.quick_actions.task = None;
            self.quick_actions.offered = None;
            context.notify();
        }
    }

    /// Returns the place to ask for, with the line of the main caret, or `None` when no action can be offered or applied here: the language has none, or the
    /// text cannot be changed.
    fn place_of_actions(&mut self, app: &App) -> Option<(AskedActions, LineIndex)> {
        if !self.has_quick_actions() || self.check_access(app).is_err() {
            return None;
        }
        let model = self.model()?;
        let (version, selection, line) = (model.version(), model.selection().range(), model.caret_line());
        Some((AskedActions { selection, version, knowledge: LanguageKnowledge::change_count(app), service_run: self.service_run() }, line))
    }

    /// Asks for the actions of `asked` after `delay`, in place of any earlier request.
    fn ask_for_actions(&mut self, asked: AskedActions, delay: Duration, context: &mut Context<'_, Self>) {
        let resting = context.background_executor().timer(delay);
        let place = asked.clone();
        let task = context.spawn(async move |view, task_context| {
            resting.await;
            let Ok(Some(request)) = view.update(task_context, |this, _| this.request_actions(&asked)) else { return };
            let answer = request.await;
            if let Err(error) = view.update(task_context, |this, update_context| this.finish_actions(asked, answer, update_context)) {
                tracing::debug!(%error, "an editor closed before its quick actions were known");
            }
        });
        self.quick_actions.asked = Some(place);
        self.quick_actions.task = Some(task);
    }

    /// Sends the request for `asked`, or returns `None` when the text is another one now.
    fn request_actions(&mut self, asked: &AskedActions) -> Option<PendingQuickActions> {
        let snapshot = self.model()?.snapshot();
        if snapshot.version() != asked.version {
            return None;
        }
        Some(self.language_document()?.find_quick_actions(&snapshot, asked.selection.clone()))
    }

    /// Takes the answer to the request for `asked`, and shows the glyph for it.
    fn finish_actions(&mut self, asked: AskedActions, answer: Result<QuickActionList, LanguageServiceError>, context: &mut Context<'_, Self>) {
        self.quick_actions.task = None;
        let line = self.model().filter(|model| model.version() == asked.version).map(rustide_editor::EditorModel::caret_line);
        let list = answer.inspect_err(|error| tracing::debug!(%error, "the quick actions at the caret were not found")).ok();
        self.quick_actions.offered =
            line.zip(list).filter(|(_, list)| !list.actions.is_empty()).map(|(line, list)| OfferedActions { asked, line, list: Rc::new(list) });
        context.notify();
    }

    /// Returns the line of the glyph and which it is, or `None` when there is none.
    pub(crate) fn quick_action_glyph(&self) -> Option<(LineIndex, QuickActionGlyph)> {
        let offered = self.quick_actions.offered.as_ref()?;
        Some((offered.line, QuickActionGlyph::of(offered.list.most_important_kind()?)))
    }

    /// Returns what is offered at the caret, for automation, or `null` when nothing is (QUICKACT-018).
    pub(crate) fn quick_actions_state(&self) -> Value {
        let Some((line, glyph)) = self.quick_action_glyph() else { return Value::Null };
        json!({ "line": line.get().saturating_add(1), "glyph": glyph.name() })
    }
}
