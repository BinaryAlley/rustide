//! The [`Watch`] type: an expression in one of the windows Watch 1 to Watch 4 with what is known of its value.

use std::{mem, sync::Arc};

use rustide_commands::CommandOrigin;
use rustide_debug_adapter::DebuggedVariable;
use rustide_host_protocol::ExpressionSymbol;
use rustide_user_interface::{EffectsRule, EvaluatedExpression, ExpressionEnd};
use rustide_workspace::ExpressionFailure;

use crate::{node_numbers::NodeId, pause_variables::PauseVariables};

/// Whether a watch has to be evaluated, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum WatchNeed {
    /// It is not evaluated by itself.
    #[default]
    Nothing,
    /// It is evaluated while its window is in view, unless that can change the program.
    Look,
    /// It is evaluated whatever that does and wherever its window is, because the user asked for it.
    Run,
}

/// How the moment that begins now came after the one before it (VARIABLES-125).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MomentChange {
    /// The program has paused again. The values are compared with those of the pause before if `is_compared` says so (VARIABLES-063).
    NewPause {
        /// Whether both pauses are in the same method.
        is_compared: bool,
    },
    /// Another call was chosen.
    OtherCall,
    /// Something was evaluated that can have changed the program.
    Outdated,
}

/// What the text in the place of a value is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResultKind {
    /// The value.
    Value,
    /// A sentence about why there is no value, which is no error.
    Message,
    /// A sentence that says that the expression is evaluated only on request (VARIABLES-116).
    Skipped,
    /// What is wrong (VARIABLES-086).
    Error,
}

/// What is with the evaluations of a watch by itself, beside its effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum WatchStanding {
    /// Nothing.
    #[default]
    Usual,
    /// The last one took too long, so that only the user has it evaluated again.
    TookTooLong,
    /// The last one had no value any more, so that what is shown is the last value there was.
    HasLastValue,
}

/// What came of evaluating a watch.
#[derive(Debug)]
struct WatchResult {
    /// The expression with its value and its type, or with a sentence in place of the value.
    shown: Arc<DebuggedVariable>,
    /// What stands in place of the value.
    kind: ResultKind,
    /// The icon for the kind of expression.
    icon: &'static str,
}

/// The button at the right of a watch's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WatchButton {
    /// The icon.
    pub(crate) icon: &'static str,
    /// Whether it can do something now, because the program is paused.
    pub(crate) is_usable: bool,
}

/// What the row of a watch shows beyond a variable's (VARIABLES-095).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WatchMark {
    /// The icon.
    pub(crate) icon: &'static str,
    /// The button that evaluates it again, when the row has it (VARIABLES-087).
    pub(crate) button: Option<WatchButton>,
    /// Whether it says what is wrong with the expression.
    pub(crate) is_error: bool,
    /// Whether what it shows is of an earlier moment.
    pub(crate) is_out_of_date: bool,
    /// Whether evaluating it can change the program, as far as that is known.
    pub(crate) has_effects: bool,
}

/// What a watch was asked with when an answer comes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AskedWatch {
    /// Whether it was evaluated whatever that does.
    pub(crate) rule: EffectsRule,
    /// Whether it is still the moment in which it was asked for.
    pub(crate) is_present: bool,
    /// Whether the syntax of the expression looks as if it could change the program, for one of which the language service does not tell it.
    pub(crate) looks_effectful: bool,
}

/// An expression in one of the windows Watch 1 to Watch 4.
#[derive(Debug)]
pub(crate) struct Watch {
    /// Its number, which no other variable, member or watch in the four windows has.
    pub(crate) id: NodeId,
    /// The expression, in one line.
    pub(crate) expression: String,
    /// What its row shows while there is no result: the expression alone.
    plain: Arc<DebuggedVariable>,
    /// What came of it last in this session.
    result: Option<WatchResult>,
    /// Whether that is of the present moment.
    is_current: bool,
    /// Whether it has to be evaluated.
    pub(crate) need: WatchNeed,
    /// Who asked for it last, which counts as long as it has to be evaluated whatever that does (MCPOPTIONS-041).
    pub(crate) asked_by: CommandOrigin,
    /// Whether it was asked for in a pause of which the debugger has not listed the calls yet, so that the moment that begins with them is the one meant.
    pub(crate) is_for_coming_calls: bool,
    /// How it is evaluated again once the language service answers (VARIABLES-127).
    retry: Option<WatchNeed>,
    /// Whether the language service has said what the expression is.
    is_read: bool,
    /// Whether evaluating it can change the program, once that is known.
    has_effects: Option<bool>,
    /// What is with its evaluations.
    standing: WatchStanding,
    /// The value with its members in the present moment.
    pub(crate) shown: PauseVariables,
    /// The value with its members that was shown before.
    previous: Arc<PauseVariables>,
    /// The one that the newest call of the present pause had last.
    newest: Option<Arc<PauseVariables>>,
    /// The one of the pause before that the present one is compared with.
    compared: Option<Arc<PauseVariables>>,
}

impl Watch {
    /// Creates the watch `id` of `expression`, which has to be evaluated as `need` says.
    pub(crate) fn new(id: NodeId, expression: String, need: WatchNeed) -> Self {
        let plain = Arc::new(sentence_of(&expression, "", ""));
        Self {
            id,
            expression,
            plain,
            result: None,
            is_current: false,
            need,
            asked_by: CommandOrigin::User,
            is_for_coming_calls: false,
            retry: None,
            is_read: false,
            has_effects: None,
            standing: WatchStanding::Usual,
            shown: PauseVariables::default(),
            previous: Arc::default(),
            newest: None,
            compared: None,
        }
    }

    /// Returns whether what is shown is of the present moment.
    pub(crate) const fn is_current(&self) -> bool {
        self.is_current
    }

    /// Returns whether anything came of it in this session.
    pub(crate) const fn has_result(&self) -> bool {
        self.result.is_some()
    }

    /// Returns what the row shows: the expression with its value and its type.
    pub(crate) fn variable(&self) -> &Arc<DebuggedVariable> {
        self.result.as_ref().map_or(&self.plain, |result| &result.shown)
    }

    /// Returns what the row shows while the watch is being evaluated (VARIABLES-126).
    pub(crate) fn evaluating(&self) -> Arc<DebuggedVariable> {
        Arc::new(DebuggedVariable { value: "Evaluating...".to_owned(), ..(**self.variable()).clone() })
    }

    /// Returns the value with its members as the row shows them.
    pub(crate) fn variables(&self) -> &PauseVariables {
        if self.is_current { &self.shown } else { &self.previous }
    }

    /// Returns the value with its members that was shown before.
    pub(crate) fn previous(&self) -> &PauseVariables {
        &self.previous
    }

    /// Returns what the value is compared with; `None` when nothing counts as changed.
    pub(crate) fn compared(&self) -> Option<&PauseVariables> {
        self.compared.as_deref().filter(|_| self.has_value())
    }

    /// Returns what the row shows beyond a variable's, while the program `is_paused` and the row says that the watch `is_evaluating`.
    pub(crate) fn mark(&self, is_paused: bool, is_evaluating: bool) -> WatchMark {
        let kind = self.result.as_ref().map(|result| result.kind);
        let waits = !self.is_current && (self.waits_for_request() || self.standing == WatchStanding::HasLastValue);
        let has_button = !is_evaluating && (waits || matches!(kind, Some(ResultKind::Error | ResultKind::Skipped)));
        WatchMark {
            icon: self.result.as_ref().map_or("completion-local", |result| result.icon),
            button: has_button.then_some(WatchButton { icon: "refresh", is_usable: is_paused }),
            is_error: kind == Some(ResultKind::Error),
            is_out_of_date: self.has_result() && !(self.is_current && is_paused),
            has_effects: self.has_effects == Some(true),
        }
    }

    /// Returns whether what is shown is a value.
    pub(crate) fn has_value(&self) -> bool {
        self.result.as_ref().is_some_and(|result| result.kind == ResultKind::Value)
    }

    /// Returns whether only the user has it evaluated again (VARIABLES-087).
    fn waits_for_request(&self) -> bool {
        self.has_result() && (self.standing == WatchStanding::TookTooLong || self.has_effects == Some(true))
    }

    /// Has it evaluated by itself, unless only the user does that.
    fn look_again(&mut self) {
        self.need = if self.waits_for_request() { WatchNeed::Nothing } else { WatchNeed::Look };
    }

    /// Makes what is shown a value of an earlier moment. `is_of_newest_call` says whether that moment was in the newest call of its pause.
    pub(crate) fn leave(&mut self, is_of_newest_call: bool) {
        if !mem::take(&mut self.is_current) {
            return;
        }
        self.previous = Arc::new(mem::take(&mut self.shown));
        if is_of_newest_call {
            self.newest = self.has_value().then(|| Arc::clone(&self.previous));
        }
    }

    /// Dims a value that evaluating again can change the program, because the list has changed (VARIABLES-087).
    pub(crate) fn leave_if_effectful(&mut self, is_of_newest_call: bool) {
        if self.has_effects == Some(true) {
            self.leave(is_of_newest_call);
        }
    }

    /// Begins another moment, which came as `change` says (VARIABLES-125).
    pub(crate) fn begin_moment(&mut self, change: MomentChange, is_of_newest_call: bool) {
        self.leave(is_of_newest_call);
        match change {
            MomentChange::NewPause { is_compared } => self.compared = self.newest.take().filter(|_| is_compared),
            MomentChange::OtherCall => self.compared = None,
            MomentChange::Outdated => {}
        }
        let is_asked_for = self.need == WatchNeed::Run || self.retry == Some(WatchNeed::Run);
        // What the user asked for belongs to the call that was the current one then. In another call and in the next pause it is evaluated as if nobody had
        // asked for it, so that nothing with effects runs where it was not meant to (VARIABLES-125, VARIABLES-138).
        let is_meant = mem::take(&mut self.is_for_coming_calls) || change == MomentChange::Outdated;
        if !(is_asked_for && is_meant) {
            self.retry = None;
            self.look_again();
        }
    }

    /// Lets the wish go that waits for the calls of a pause, because they do not come (VARIABLES-125).
    pub(crate) fn give_up_coming_calls(&mut self) {
        if mem::take(&mut self.is_for_coming_calls) {
            self.look_again();
        }
    }

    /// Has it evaluated again because the language service knows something else now, if that can make a difference (VARIABLES-127).
    pub(crate) fn read_again(&mut self) {
        if let Some(retry) = self.retry.take() {
            self.need = retry;
        } else if !self.is_read && self.need != WatchNeed::Run {
            self.look_again();
        }
    }

    /// Has it evaluated because `origin` asks for it.
    pub(crate) const fn request(&mut self, origin: CommandOrigin) {
        self.asked_by = origin;
        self.need = WatchNeed::Run;
        self.retry = None;
    }

    /// Forgets everything but the expression, because the session has ended (VARIABLES-090).
    pub(crate) fn forget_values(&mut self) {
        *self = Self::new(self.id, mem::take(&mut self.expression), WatchNeed::Look);
    }

    /// Takes `answer`, for which the watch was asked as `asked` says.
    pub(crate) fn take(&mut self, answer: EvaluatedExpression, asked: AskedWatch) {
        let EvaluatedExpression { facts, end, .. } = answer;
        self.need = WatchNeed::Nothing;
        self.retry = None;
        if matches!(end, ExpressionEnd::Withdrawn | ExpressionEnd::RanOn | ExpressionEnd::SessionEnded) {
            return self.look_again();
        }
        self.is_read = facts.is_some();
        if let Some(known) = &facts {
            self.has_effects = Some(known.has_effects);
        } else if matches!(end, ExpressionEnd::Wrong { .. }) {
            self.has_effects.get_or_insert(asked.looks_effectful);
        }
        if asked.rule == EffectsRule::Skip && self.keeps_what_it_shows(&end) {
            return;
        }
        let took_too_long = end == ExpressionEnd::Failed(ExpressionFailure::TimedOut);
        self.standing = if took_too_long { WatchStanding::TookTooLong } else { WatchStanding::Usual };
        if end == ExpressionEnd::NeedsLanguageService {
            self.retry = Some(if asked.rule == EffectsRule::Run { WatchNeed::Run } else { WatchNeed::Look });
        }
        let symbol = facts.as_ref().map(|known| known.symbol);
        let type_name = facts.and_then(|known| known.type_name);
        let result = result_of(&self.expression, end, type_name, symbol);
        self.shown = PauseVariables::default();
        if result.kind == ResultKind::Value {
            self.shown.add_value(self.id, Arc::clone(&result.shown));
        }
        self.result = Some(result);
        self.is_current = true;
        if !asked.is_present {
            self.leave(false);
            self.look_again();
        }
    }

    /// Returns whether what is shown stays, dimmed, although the evaluation that nobody asked for ended with `end`: an expression turned out to have effects,
    /// or it had a value and has none here (VARIABLES-087, VARIABLES-125).
    fn keeps_what_it_shows(&mut self, end: &ExpressionEnd) -> bool {
        let is_gone = matches!(end, ExpressionEnd::Wrong { .. } | ExpressionEnd::Failed(ExpressionFailure::NotReadable)) && self.has_value();
        let is_skipped = *end == ExpressionEnd::SkippedForEffects && self.has_result();
        if is_gone || is_skipped {
            self.standing = if is_gone { WatchStanding::HasLastValue } else { WatchStanding::Usual };
            self.leave(false);
        }
        is_gone || is_skipped
    }
}

/// Returns what the row of `expression` shows after it ended with `end`. The language service says that it is a `symbol` of the type `type_name`.
fn result_of(expression: &str, end: ExpressionEnd, type_name: Option<String>, symbol: Option<ExpressionSymbol>) -> WatchResult {
    let sentence = end.sentence().unwrap_or_default();
    let (shown, kind) = match end {
        ExpressionEnd::Value(value) => {
            let type_name = value.type_name.filter(|name| !name.is_empty()).or(type_name).unwrap_or_default();
            let (members, named_count) = (value.members, value.named_count);
            (DebuggedVariable { value: value.text, members, named_count, ..sentence_of(expression, "", &type_name) }, ResultKind::Value)
        }
        ExpressionEnd::NoValue => (sentence_of(expression, &sentence, "void"), ResultKind::Message),
        ExpressionEnd::SkippedForEffects => (sentence_of(expression, &sentence, ""), ResultKind::Skipped),
        ExpressionEnd::Wrong { message, code, .. } => (sentence_of(expression, &format!("error {code}: {message}"), ""), ResultKind::Error),
        ExpressionEnd::NotEvaluable(_) | ExpressionEnd::Failed(_) | ExpressionEnd::Forbidden { .. } => {
            (sentence_of(expression, &sentence, ""), ResultKind::Error)
        }
        ExpressionEnd::NeedsLanguageService | ExpressionEnd::OnlyRead | ExpressionEnd::Withdrawn | ExpressionEnd::RanOn | ExpressionEnd::SessionEnded => {
            (sentence_of(expression, &sentence, ""), ResultKind::Message)
        }
    };
    let icon = match kind {
        ResultKind::Error => "error",
        ResultKind::Skipped => "completion-method",
        ResultKind::Value | ResultKind::Message => icon_of(symbol),
    };
    WatchResult { shown: Arc::new(shown), kind, icon }
}

/// Returns `expression` with `text` in place of its value and `type_name` as its type.
fn sentence_of(expression: &str, text: &str, type_name: &str) -> DebuggedVariable {
    DebuggedVariable {
        name: expression.to_owned(),
        value: text.to_owned(),
        type_name: type_name.to_owned(),
        evaluate_name: expression.to_owned(),
        members: None,
        named_count: None,
    }
}

/// Returns the icon of an expression that is a `symbol` (VARIABLES-086).
const fn icon_of(symbol: Option<ExpressionSymbol>) -> &'static str {
    match symbol {
        Some(ExpressionSymbol::Property) => "wrench",
        Some(ExpressionSymbol::Field) => "completion-field",
        Some(ExpressionSymbol::Method) => "completion-method",
        Some(ExpressionSymbol::Variable | ExpressionSymbol::Type | ExpressionSymbol::Calculation) | None => "completion-local",
    }
}

#[cfg(test)]
#[path = "../tests/unit/watch.rs"]
mod tests;
