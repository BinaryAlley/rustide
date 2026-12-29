//! The [`ImmediateService`] type.

use std::{collections::VecDeque, ops::Range};

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use rustide_commands::CommandOrigin;
use rustide_editor::Movement;
use rustide_editor_view::{CompletedInput as _, CurrentCall, InputCompletion, PlaceInDocument};
use rustide_user_interface::{
    AgentConnections, AgentPermissions, CommandDispatcher, DebugPhase, DebugService, DebugServiceError, DebuggedExpression, ExpressionService, HistoryStep,
    OutputPlace, OutputReading, OutputViewport, PausedCall, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, TextHistory, UndoDirection, text_between,
};

use crate::{
    input_history::InputHistory,
    input_text::{changed_part, check_line, check_text, expression_of, has_line_break, runnable_lines},
    line_kind::LineKind,
    new_lines::NewLines,
    sheet::{InputMark, Sheet},
};

/// What a step made by typing is called (UNDOREDO-030).
pub(crate) const TYPING: &str = "Typing";

/// What Paste and its step are called.
pub(crate) const PASTE_LABEL: &str = "Paste";

/// What the command is called that puts a text in the place of the last line, and its step.
pub(crate) const SET_LABEL: &str = "Set Last Line of Immediate Window";

/// What Up and its step are called.
pub(crate) const PREVIOUS_LABEL: &str = "Previous Input of Immediate Window";

/// What Down and its step are called.
pub(crate) const NEXT_LABEL: &str = "Next Input of Immediate Window";

/// What Esc and its step are called.
pub(crate) const CLEAR_LABEL: &str = "Empty Last Line of Immediate Window";

/// The Immediate window without its window: the sheet, how the user reads and changes it, and the inputs, which run one after the other in the paused program.
#[derive(Debug)]
pub(crate) struct ImmediateService {
    /// The text.
    sheet: Sheet,
    /// The caret, the selection and the scroll position.
    reading: OutputReading,
    /// How much of the text fits on the screen.
    viewport: OutputViewport,
    /// What a person has run.
    history: InputHistory,
    /// What a person has changed in the last line since it was run last or the sheet was emptied (IMMEDIATE-029).
    line_history: TextHistory,
    /// How many inputs there were since Rustide began.
    input_count: u64,
    /// What is run now.
    running: Option<RunningInputs>,
    /// The completion list of the last line.
    pub(crate) completion: InputCompletion,
    /// The debugging session.
    debugger: Entity<DebugService>,
    /// The call that the program was paused in when the session told of it last.
    call: Option<CurrentCall>,
    /// What knows where the paused program is in the open documents.
    expressions: Entity<ExpressionService>,
    /// The subscriptions to the answers and to the session.
    _subscriptions: [Subscription; 2],
}

/// The inputs of one text while they are run.
#[derive(Debug)]
struct RunningInputs {
    /// For whom they are run.
    origin: CommandOrigin,
    /// The one that is run, or that was run last.
    current: InputMark,
    /// The call that the first one runs in, where all of them run (IMMEDIATE-038).
    call: PausedCall,
    /// The number of the evaluation whose answer is awaited or made ready, or `None` while it is looked up whether the next one may be run.
    evaluation: Option<u64>,
    /// The ones behind it.
    waiting: VecDeque<WaitingInput>,
    /// Makes the answer that has come ready, or looks up whether the next input may be run.
    work: Option<Task<()>>,
}

/// An input that is still to be run.
#[derive(Debug)]
struct WaitingInput {
    /// Which one it is.
    mark: InputMark,
    /// Its text.
    text: String,
}

impl ImmediateService {
    /// Creates the service with an empty sheet. It takes the answers of the debugger from then on.
    pub(crate) fn new(context: &mut Context<'_, Self>) -> Self {
        let debugger = DebugService::global(context);
        let subscriptions = [
            context.subscribe(&debugger, |this, _, event: &DebuggedExpression, answer_context| this.take_answer(event, answer_context)),
            context.observe(&debugger, |this, _, observer_context| this.follow_session(observer_context)),
        ];
        let expressions = ExpressionService::global(context);
        Self {
            sheet: Sheet::default(),
            reading: OutputReading::default(),
            viewport: OutputViewport::default(),
            history: InputHistory::default(),
            line_history: TextHistory::default(),
            input_count: 0,
            running: None,
            completion: InputCompletion::default(),
            debugger,
            call: None,
            expressions,
            _subscriptions: subscriptions,
        }
    }

    /// Returns the text.
    pub(crate) const fn sheet(&self) -> &Sheet {
        &self.sheet
    }

    /// Returns where the caret is, what is selected and what is on the screen.
    pub(crate) const fn reading(&self) -> &OutputReading {
        &self.reading
    }

    /// Returns whether an answer is awaited or a line of the same text is still to be run (IMMEDIATE-012, IMMEDIATE-021).
    pub(crate) const fn is_evaluating(&self) -> bool {
        self.running.is_some()
    }

    /// Takes over how much of the sheet fits on the screen.
    pub(crate) fn set_viewport(&mut self, viewport: OutputViewport) {
        self.viewport = viewport;
        self.reading = self.reading.caught_up(&self.sheet, viewport);
    }

    /// Changes where the caret is, what is selected or what is on the screen. What is typed after the caret was moved is a step of its own (IMMEDIATE-029).
    pub(crate) fn change_reading(&mut self, change: impl FnOnce(&mut OutputReading, &Sheet), context: &mut Context<'_, Self>) {
        let place = |service: &Self| (service.reading.caret(&service.sheet), service.reading.selection(&service.sheet));
        let before = place(self);
        change(&mut self.reading, &self.sheet);
        if place(self) != before {
            self.line_history.end_typing();
        }
        self.follow_word(context);
        context.notify();
    }

    /// Returns where the paused program is in the text of an open document (IMMEDIATE-034).
    ///
    /// # Errors
    ///
    /// Returns why there is no such place, as a sentence: the program is not paused, or its current call has no open source.
    pub(crate) fn place_of_pause(&self, app: &App) -> Result<PlaceInDocument, String> {
        check_paused(app)?;
        PlaceInDocument::of_current_call(self.expressions.read(app), app)
    }

    /// Returns whether text is selected.
    pub(crate) fn has_selection(&self) -> bool {
        self.reading.selection(&self.sheet).is_some()
    }

    /// Returns the selected text.
    pub(crate) fn selected_text(&self) -> Option<String> {
        self.reading.selection(&self.sheet).map(|(start, end)| text_between(&self.sheet, start, end))
    }

    /// Returns which part of the last line is selected, if any of it is.
    pub(crate) fn selection_in_last_line(&self) -> Option<Range<usize>> {
        self.end_of_selection().filter(|range| !range.is_empty())
    }

    /// Returns which part of the last line a selection that ends there has. It is empty when the selection ends at the very start of the line.
    fn end_of_selection(&self) -> Option<Range<usize>> {
        let (start, end) = self.reading.selection(&self.sheet)?;
        let last = self.sheet.last_index();
        let from = if start.line == last { start.offset } else { 0 };
        (end.line == last).then_some(from..end.offset)
    }

    /// Puts `text` in the place of the last line, with the caret at its end.
    ///
    /// # Errors
    ///
    /// Returns why the line cannot have this text ([`check_line`]). It stays as it is then.
    pub(crate) fn set_last_line(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        check_line(text)?;
        self.close_completion(context);
        self.history.leave();
        self.show_last_line(text.to_owned(), text.len(), SET_LABEL, context);
        Ok(())
    }

    /// Returns what a person has changed in the last line, which Undo and Redo go through (IMMEDIATE-029).
    pub(crate) const fn line_history(&self) -> &TextHistory {
        &self.line_history
    }

    /// Takes back `count` changes of the last line, or makes them again, as many as there are, with the selection that goes with the text.
    pub(crate) fn take_line_steps(&mut self, direction: UndoDirection, count: usize, context: &mut Context<'_, Self>) {
        let mut line = self.sheet.last_line().to_owned();
        let mut selection = None;
        for _ in 0..count {
            let Some(taken) = self.line_history.take(direction) else { break };
            line = with_replaced(&line, taken.replaced, taken.inserted).0;
            selection = Some((taken.anchor, taken.head));
        }
        let Some((anchor, head)) = selection else { return };
        self.close_completion(context);
        self.sheet.set_last_line(line);
        self.place_in_last_line(anchor, head);
        context.notify();
    }

    /// Puts `text`, which was typed or pasted, at the caret, as a step called `name`. What is selected of the last line goes. With the caret on an earlier
    /// input, that input is copied to the last line, and with the caret on an answer it goes to the end of the last line (IMMEDIATE-008).
    ///
    /// # Errors
    ///
    /// Returns why the line cannot have this text ([`check_line`]). It stays as it is then.
    pub(crate) fn insert(&mut self, text: &str, name: &'static str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (line, offset) = self.with_inserted(text);
        check_line(&line)?;
        self.show_last_line(line, offset, name, context);
        Ok(())
    }

    /// Takes away what is selected of the last line, whichever end of the selection the caret is at, or without a selection as many bytes on `side` of the
    /// caret as `length_of` works out from the text there. Above the last line, and with a selection that ends at its very start, nothing happens
    /// (IMMEDIATE-008). It is a step called `name`.
    pub(crate) fn delete(&mut self, side: DeletedSide, name: &'static str, length_of: impl FnOnce(&str) -> usize, context: &mut Context<'_, Self>) {
        let caret = self.reading.caret(&self.sheet);
        let deleted = match self.end_of_selection() {
            Some(selected) if selected.is_empty() => return,
            Some(selected) => selected,
            None if caret.line != self.sheet.last_index() => return,
            None => {
                let line = self.sheet.last_line();
                let (before, after) = line.split_at_checked(caret.offset).unwrap_or((line, ""));
                match side {
                    DeletedSide::Before => caret.offset.saturating_sub(length_of(before))..caret.offset,
                    DeletedSide::After => caret.offset..caret.offset.saturating_add(length_of(after)),
                }
            }
        };
        self.remove(deleted, name, context);
        self.after_deleting(context);
    }

    /// Takes away what is selected of the last line and returns it.
    pub(crate) fn cut(&mut self, context: &mut Context<'_, Self>) -> Option<String> {
        let range = self.selection_in_last_line()?;
        let cut = self.sheet.last_line().get(range.clone()).map(str::to_owned)?;
        self.close_completion(context);
        self.remove(range, "Cut", context);
        Some(cut)
    }

    /// Puts `text` into the last line at the caret. When it has several lines with something to run, all that is then in the last line is run, one line after
    /// the other. With the caret above the last line, those go to its end: no earlier input is run again because of them (IMMEDIATE-039).
    ///
    /// # Errors
    ///
    /// Returns why the sheet cannot have this text, or that there are several lines while an answer is awaited. Nothing changes then.
    pub(crate) fn paste(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        check_text(text)?;
        self.close_completion(context);
        match runnable_lines(text).as_slice() {
            [] if has_line_break(text) => Ok(()),
            [] => self.insert(text, PASTE_LABEL, context),
            [line] => self.insert(line, PASTE_LABEL, context),
            _ => {
                self.check_nothing_awaited()?;
                let pasted = self.with_pasted(text);
                check_text(&pasted)?;
                self.run_text(&pasted, context);
                Ok(())
            }
        }
    }

    /// Runs the last line, which is empty then, also its history: Enter (IMMEDIATE-003, IMMEDIATE-029). When the program is not paused, the sheet says so
    /// (IMMEDIATE-010, IMMEDIATE-011).
    ///
    /// # Errors
    ///
    /// Returns that an answer is awaited (IMMEDIATE-012). Nothing changes then.
    pub(crate) fn run_last_line(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_nothing_awaited()?;
        let line = self.sheet.last_line().to_owned();
        self.run_text(&line, context);
        Ok(())
    }

    /// Runs `text` for whoever the command in force runs for, one input for each of its lines, and leaves the last line as it is. Returns the number of the
    /// first input (IMMEDIATE-022).
    ///
    /// # Errors
    ///
    /// Returns why nothing is run. The sheet and the history are as before then, and the debugger was asked nothing.
    pub(crate) fn evaluate(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<u64, String> {
        check_text(text)?;
        let lines = runnable_lines(text);
        let first = lines.first().ok_or_else(|| "The text has nothing to run.".to_owned())?;
        self.check_nothing_awaited()?;
        let origin = CommandDispatcher::origin(context);
        let begun = ask_first(origin, first, context)?;
        Ok(self.begin(lines, origin, Ok(begun), context))
    }

    /// Gives up the evaluation whose answer is awaited and the lines behind it, and says so in the sheet (IMMEDIATE-012). Without one nothing happens.
    pub(crate) fn cancel(&mut self, context: &mut Context<'_, Self>) {
        let Some(running) = self.running.take() else { return };
        if running.evaluation.is_none() {
            self.drop_waiting(running.waiting, "The evaluation was given up.", context);
            return;
        }
        if running.work.is_none() {
            DebugService::global(context).update(context, DebugService::cancel_evaluation);
        }
        let sentence = if running.waiting.is_empty() { "The evaluation was given up." } else { "The evaluation was given up, and what follows was not run." };
        self.write(sentence, LineKind::Message, running.current, context);
    }

    /// Brings the input before into the last line: Up (IMMEDIATE-006).
    pub(crate) fn show_previous_input(&mut self, context: &mut Context<'_, Self>) {
        if let Some(input) = self.history.previous(self.sheet.last_line()) {
            let end = input.len();
            self.close_completion(context);
            self.show_last_line(input, end, PREVIOUS_LABEL, context);
        }
    }

    /// Brings the input after into the last line: Down.
    pub(crate) fn show_next_input(&mut self, context: &mut Context<'_, Self>) {
        if let Some(input) = self.history.next() {
            let end = input.len();
            self.close_completion(context);
            self.show_last_line(input, end, NEXT_LABEL, context);
        }
    }

    /// Empties the last line.
    pub(crate) fn clear_last_line(&mut self, context: &mut Context<'_, Self>) {
        self.close_completion(context);
        self.history.leave();
        self.show_last_line(String::new(), 0, CLEAR_LABEL, context);
    }

    /// Takes everything above the last line away. The history of the inputs stays, and the caret with what is selected of the last line stays where it is there
    /// (IMMEDIATE-009). What was changed in the last line cannot be taken back any more (IMMEDIATE-029).
    pub(crate) fn clear(&mut self, context: &mut Context<'_, Self>) {
        let (anchor, head) = self.selection_ends();
        self.sheet.clear();
        self.line_history.clear();
        self.reading = self.reading.caught_up(&self.sheet, self.viewport);
        self.place_in_last_line(anchor, head);
        context.notify();
    }

    /// Returns where in the last line the selection starts and where the caret is. A caret above it counts as at the end of the selection that is nearest to
    /// it, or, without one that reaches into the last line, as at the end of the line.
    fn selection_ends(&self) -> (usize, usize) {
        let (caret, selected) = (self.reading.caret(&self.sheet), self.selection_in_last_line());
        let end = self.sheet.last_line().len();
        let is_in_last_line = caret.line == self.sheet.last_index();
        let head = if is_in_last_line { caret.offset } else { selected.as_ref().map_or(end, |range| range.start) };
        let anchor = selected.map_or(head, |range| if range.start == head { range.end } else { range.start });
        (anchor, head)
    }

    /// Puts the caret before the byte `head` of the last line, in view, with the text between there and `anchor` selected.
    fn place_in_last_line(&mut self, anchor: usize, head: usize) {
        let end = self.sheet.last_line().len();
        if (anchor, head) == (end, end) {
            // The caret goes with the end from now on, so that it stays in view when an answer comes.
            self.reading.move_caret(Movement::DocumentEnd, false, &self.sheet);
            return;
        }
        let place = |offset| OutputPlace { line: self.sheet.last_index(), offset };
        self.reading.place_caret(place(anchor), false, &self.sheet);
        self.reading.place_caret(place(head), true, &self.sheet);
        self.reading.reveal(place(head), &self.sheet);
    }

    /// Takes what the session tells: the list goes with the call that its names are of (IMMEDIATE-034).
    fn follow_session(&mut self, context: &mut Context<'_, Self>) {
        let call = CurrentCall::of(self.debugger.read(context));
        if self.call != call {
            self.call = call;
            self.close_completion(context);
        }
    }

    /// Checks that a new input can be run.
    ///
    /// # Errors
    ///
    /// Returns that the answer to the one before is awaited.
    fn check_nothing_awaited(&self) -> Result<(), String> {
        if self.is_evaluating() { Err("The answer to the input before is still awaited. Esc gives it up.".to_owned()) } else { Ok(()) }
    }

    /// Returns what the last line is with `text` at the caret, and where the caret is then.
    fn with_inserted(&self, text: &str) -> (String, usize) {
        let caret = self.reading.caret(&self.sheet);
        let earlier = self.sheet.line(caret.line).filter(|line| line.kind == LineKind::Input);
        match (self.replaced_in_last_line(), earlier) {
            (Some(replaced), _) => with_replaced(self.sheet.last_line(), replaced, text),
            (None, Some(copied)) => with_replaced(&copied.text, caret.offset..caret.offset, text),
            (None, None) => with_replaced(self.sheet.last_line(), self.end_of_last_line(), text),
        }
    }

    /// Returns what the last line is with `text`, which has several lines, at the caret, or at its end while the caret is above it (IMMEDIATE-039).
    fn with_pasted(&self, text: &str) -> String {
        let replaced = self.replaced_in_last_line().unwrap_or_else(|| self.end_of_last_line());
        with_replaced(self.sheet.last_line(), replaced, text).0
    }

    /// Returns which part of the last line typing replaces: that of a selection that ends there, whichever end the caret is at, or else the place of the
    /// caret. It is `None` when neither is in the last line (IMMEDIATE-008).
    fn replaced_in_last_line(&self) -> Option<Range<usize>> {
        let last = self.sheet.last_index();
        let caret = self.reading.caret(&self.sheet);
        let at_caret = (caret.line == last).then_some(caret.offset..caret.offset);
        self.end_of_selection().or(at_caret)
    }

    /// Returns the empty part at the end of the last line.
    fn end_of_last_line(&self) -> Range<usize> {
        let end = self.sheet.last_line().len();
        end..end
    }

    /// Takes the bytes `range` of the last line away and puts the caret there, as a step called `name`.
    fn remove(&mut self, range: Range<usize>, name: &'static str, context: &mut Context<'_, Self>) {
        let (left, start) = with_replaced(self.sheet.last_line(), range, "");
        self.show_last_line(left, start, name, context);
    }

    /// Puts `text` in the place of the last line and the caret before its byte `offset`, in view. When that changes the line it is a step called `name`
    /// (IMMEDIATE-029).
    pub(crate) fn show_last_line(&mut self, text: String, offset: usize, name: &'static str, context: &mut Context<'_, Self>) {
        let line = self.sheet.last_line();
        if let Some((replaced, inserted)) = changed_part(line, &text, offset) {
            let (anchor, head) = self.selection_ends();
            let removed = line.get(replaced.clone()).unwrap_or_default().to_owned();
            let step = HistoryStep { name, start: replaced.start, removed, inserted: inserted.to_owned(), anchor, head };
            if name == TYPING {
                self.line_history.record_typing(step);
            } else {
                self.line_history.record(step);
            }
        }
        self.sheet.set_last_line(text);
        self.place_in_last_line(offset, offset);
        context.notify();
    }

    /// Runs the lines of `text`, which a person typed, and empties the last line with its history.
    fn run_text(&mut self, text: &str, context: &mut Context<'_, Self>) {
        self.clear_last_line(context);
        self.line_history.clear();
        let lines = runnable_lines(text);
        let Some(first) = lines.first() else { return };
        let origin = CommandDispatcher::origin(context);
        let begun = ask_first(origin, first, context);
        self.begin(lines, origin, begun, context);
    }

    /// Begins to run `lines`, of which the first one is evaluated already or was refused as `begun` says, and returns its number.
    fn begin(&mut self, lines: Vec<String>, origin: CommandOrigin, begun: Result<(PausedCall, u64), String>, context: &mut Context<'_, Self>) -> u64 {
        let is_from_agent = matches!(origin, CommandOrigin::Agent(_));
        let first = self.input_count.saturating_add(1);
        if !is_from_agent {
            for line in &lines {
                self.history.record(line);
            }
        }
        let mut number = self.input_count;
        let numbered = lines.into_iter().map(|text| {
            number = number.saturating_add(1);
            WaitingInput { mark: InputMark { number, is_from_agent }, text }
        });
        let waiting: VecDeque<WaitingInput> = numbered.collect();
        self.input_count = number;
        match begun {
            Ok((call, evaluation)) => {
                let current = InputMark { number: first, is_from_agent };
                self.take_turn(RunningInputs { origin, current, call, evaluation: None, waiting, work: None }, evaluation, context);
            }
            Err(reason) => self.drop_waiting(waiting, &reason, context),
        }
        first
    }

    /// Writes the next input of `running`, which is evaluated already, with the number `evaluation`.
    fn take_turn(&mut self, mut running: RunningInputs, evaluation: u64, context: &mut Context<'_, Self>) {
        let Some(input) = running.waiting.pop_front() else { return };
        self.write(&input.text, LineKind::Input, input.mark, context);
        running.current = input.mark;
        running.evaluation = Some(evaluation);
        self.running = Some(running);
    }

    /// Writes the first input of `waiting` and below it that it was not run, nor what follows, for the reason that the sentence `reason` tells.
    fn drop_waiting(&mut self, mut waiting: VecDeque<WaitingInput>, reason: &str, context: &mut Context<'_, Self>) {
        let Some(input) = waiting.pop_front() else { return };
        self.write(&input.text, LineKind::Input, input.mark, context);
        let dropped = if waiting.is_empty() { "This was not run." } else { "This and what follows was not run." };
        self.write(&format!("{dropped} {reason}"), LineKind::Message, input.mark, context);
    }

    /// Takes what came of the evaluation that is awaited, and makes the lines of it ready away from the UI thread, because it can be very long.
    fn take_answer(&mut self, event: &DebuggedExpression, context: &mut Context<'_, Self>) {
        let Some(running) = self.running.as_mut().filter(|running| running.evaluation == Some(event.number)) else { return };
        let (answer, input) = (event.answer.clone(), running.current);
        let prepared = context.background_spawn(async move { NewLines::of_answer(&answer, input) });
        running.work = Some(context.spawn(async move |this, task_context| {
            let new = prepared.await;
            if let Err(error) = this.update(task_context, |service, service_context| service.finish_answer(new, service_context)) {
                tracing::debug!(%error, "the sheet went before an answer was written");
            }
        }));
    }

    /// Writes the lines `new` of the answer to the current input, and goes on with the next one.
    fn finish_answer(&mut self, new: NewLines, context: &mut Context<'_, Self>) {
        let Some(mut running) = self.running.take() else { return };
        running.finish_work();
        running.evaluation = None;
        self.write_with(|sheet| sheet.append(new), context);
        if running.waiting.is_empty() {
            return;
        }
        if !running.current.is_from_agent {
            self.run_next(running, context);
            return;
        }
        // What an agent sent is checked again before each line, also against what another Rustide has written into the settings file (IMMEDIATE-025).
        if let Err(reason) = check_agent(running.origin, context) {
            self.drop_waiting(running.waiting, &reason, context);
            return;
        }
        let followed = AgentPermissions::follow_settings_file(context);
        running.work = Some(context.spawn(async move |this, task_context| {
            followed.await;
            if let Err(error) = this.update(task_context, Self::run_checked) {
                tracing::debug!(%error, "the sheet went before its next input was run");
            }
        }));
        self.running = Some(running);
    }

    /// Runs the next input of an agent once the settings file was looked at, if the agent still may.
    fn run_checked(&mut self, context: &mut Context<'_, Self>) {
        let Some(mut running) = self.running.take_if(|running| running.evaluation.is_none()) else { return };
        running.finish_work();
        match check_agent(running.origin, context) {
            Ok(()) => self.run_next(running, context),
            Err(reason) => self.drop_waiting(running.waiting, &reason, context),
        }
    }

    /// Has the next input of `running` evaluated.
    fn run_next(&mut self, running: RunningInputs, context: &mut Context<'_, Self>) {
        let Some(input) = running.waiting.front() else { return };
        match ask(running.origin, running.call, &input.text, context) {
            Ok(evaluation) => self.take_turn(running, evaluation, context),
            Err(reason) => self.drop_waiting(running.waiting, &reason, context),
        }
    }

    /// Writes `text` above the last line, which stays in view when it was.
    fn write(&mut self, text: &str, kind: LineKind, input: InputMark, context: &mut Context<'_, Self>) {
        self.write_with(|sheet| sheet.write(text, kind, input), context);
    }

    /// Writes with `write` above the last line, which stays in view when it was.
    fn write_with(&mut self, write: impl FnOnce(&mut Sheet), context: &mut Context<'_, Self>) {
        let was_in_view = self.reading.visible_lines(&self.sheet).contains(&self.sheet.last_index());
        write(&mut self.sheet);
        if was_in_view && !self.reading.is_following() {
            let caret = self.reading.caret(&self.sheet);
            let last = OutputPlace { line: self.sheet.last_index(), offset: 0 };
            self.reading.reveal(if caret.line == last.line { caret } else { last }, &self.sheet);
        }
        context.notify();
    }
}

impl RunningInputs {
    /// Lets go of the work, which the work itself calls when it is done.
    fn finish_work(&mut self) {
        if let Some(task) = self.work.take() {
            task.detach();
        }
    }
}

/// On which side of the caret something is deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeletedSide {
    /// Before it: Backspace.
    Before,
    /// Behind it: Delete.
    After,
}

/// Returns `line` with `text` in the place of its bytes `replaced`, and where `text` ends there.
fn with_replaced(line: &str, replaced: Range<usize>, text: &str) -> (String, usize) {
    let (before, after) = (line.get(..replaced.start).unwrap_or_default(), line.get(replaced.end..).unwrap_or_default());
    (format!("{before}{text}{after}"), before.len().saturating_add(text.len()))
}

/// Has the input `line`, the first of a text, evaluated for `origin` in the current call of the paused program, and returns that call and the number of the
/// evaluation.
///
/// # Errors
///
/// Returns why not, as [`ask`] does.
fn ask_first(origin: CommandOrigin, line: &str, app: &mut App) -> Result<(PausedCall, u64), String> {
    check_paused(app)?;
    let call = DebugService::global(app).read(app).current_call().map_err(|error| refusal(&error))?;
    ask(origin, call, line, app).map(|evaluation| (call, evaluation))
}

/// Has the input `line` evaluated in `call` for `origin`, and returns the number of the evaluation.
///
/// # Errors
///
/// Returns why not, as a sentence. It has the word for the state of the session when that is the reason (DEBUGRUN-075).
fn ask(origin: CommandOrigin, call: PausedCall, line: &str, app: &mut App) -> Result<u64, String> {
    check_paused(app)?;
    let expression = expression_of(line).to_owned();
    let debugger = DebugService::global(app);
    let evaluate = |origin_app: &mut App| debugger.update(origin_app, |service, context| service.evaluate_in(call, expression, context));
    CommandDispatcher::run_for(app, origin, evaluate).map_err(|error| refusal(&error))
}

/// Returns the sentence that says that the debugger does not evaluate a line because of `error`.
fn refusal(error: &DebugServiceError) -> String {
    format!("The debugger cannot run it now: {error}.")
}

/// Checks that the program is paused.
///
/// # Errors
///
/// Returns that it is not, as a sentence with the word for the state of the session (DEBUGRUN-075).
fn check_paused(app: &App) -> Result<(), String> {
    let phase = DebugService::phase(app);
    match phase {
        DebugPhase::Paused => Ok(()),
        DebugPhase::Stopped => Err("It needs a paused program, and nothing is debugged: the debugging session is stopped.".to_owned()),
        DebugPhase::Starting | DebugPhase::Running => Err(format!("The program has to be paused: the debugging session is {}.", phase.name())),
    }
}

/// Checks that a further line of the agent `origin` may be run (IMMEDIATE-025).
///
/// # Errors
///
/// Returns why not, as a sentence that names a permission that is missing.
fn check_agent(origin: CommandOrigin, app: &App) -> Result<(), String> {
    if AgentConnections::has_ended(app, origin) {
        return Err("The connection of the agent has ended.".to_owned());
    }
    if !AgentPermissions::is_mcp_on(app) {
        return Err("MCP was switched off.".to_owned());
    }
    match [RUN_PROGRAMS, READ_PROGRAM_OUTPUT].iter().find(|permission| !AgentPermissions::is_on(app, permission)) {
        Some(permission) => Err(format!("The permission {} was switched off.", permission.name)),
        None => Ok(()),
    }
}
