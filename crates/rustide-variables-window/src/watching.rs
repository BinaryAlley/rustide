//! When the watches are evaluated and what comes of it: one after the other, for the present moment, and never in the way of anything else (VARIABLES-087,
//! VARIABLES-120, VARIABLES-125 to VARIABLES-129).

use std::{mem, rc::Rc, time::Duration};

use gpui::{App, AppContext as _, Context, Entity};
use rustide_commands::CommandOrigin;
use rustide_debug_adapter::{DebuggedVariable, VariableSetId};
use rustide_user_interface::{
    DockingService, EffectsRule, EvaluatedExpression, ExitWork, ExpressionEnd, ExpressionRequest, ExpressionService, PlainSyntax, ReadingsOutdated,
    RegistrationError, SolutionService, SolutionState, StatusMessage, register_exit_work,
};
use rustide_workspace::{RememberedWatches, SolutionStateFolder};

use crate::{
    member_list::MemberOwner,
    node_numbers::NodeId,
    variable_rows::{VariableRows, WatchRows},
    variables_service::{ShownFrame, VariablesService},
    variables_view::VariablesView,
    watch::{AskedWatch, MomentChange, Watch, WatchNeed},
    watch_holder::WatchHolder,
    watch_lists::{RunningWatch, WatchPlace, WatchServices, WatchedSolution},
    watch_memory::{WatchMemory, leave_room},
    watch_number::{PerWatch, WatchNumber},
};

/// How long a watch is evaluated before its row says so in place of the value from before (VARIABLES-126).
const PATIENCE: Duration = Duration::from_millis(300);

/// How long Rustide waits for the watches to be written before it ends.
const WRITING_LIMIT: Duration = Duration::from_secs(5);

/// Lets `service` evaluate the watches of the windows that `docking` shows, and keep them with the open solution.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when the work before the exit is registered already.
pub(crate) fn begin_watching(app: &mut App, service: &Entity<VariablesService>, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    service.update(app, |this, context| {
        let expressions = ExpressionService::global(context);
        let subscriptions = [
            context.subscribe(&expressions, |answered, _, answer: &EvaluatedExpression, answer_context| {
                answered.take_edit_step(answer, answer_context);
                answered.take_evaluated(answer.clone(), answer_context);
            }),
            context.subscribe(&expressions, |outdated, _, _: &ReadingsOutdated, event_context| outdated.read_watches_again(event_context)),
            context.observe(docking, |shown, _, observer_context| shown.follow_docking(observer_context)),
            context.observe_global::<SolutionState>(VariablesService::follow_solution),
        ];
        let memory = WatchMemory::new(context);
        this.watches.services = Some(WatchServices { expressions, docking: docking.clone(), memory, _subscriptions: subscriptions });
        this.follow_docking(context);
        this.follow_solution(context);
        this.show_watches(context);
    });
    let finishing = service.clone();
    let finish = Rc::new(move |finish_app: &mut App| {
        let finished = finishing.update(finish_app, |this, _| {
            this.hand_over_added();
            this.watches.services.as_ref().map(|services| services.memory.finish())
        });
        finish_app.background_spawn(async move {
            match finished {
                Some(done) => done.recv().await.map_err(|_| "the watches are not remembered any more".to_owned()),
                None => Ok(()),
            }
        })
    });
    register_exit_work(app, ExitWork { name: "Watches", limit: WRITING_LIMIT, finish })
}

impl VariablesService {
    /// Takes in which of the four windows are in view and whether the dialog is open, and evaluates the watches of what has come into view (VARIABLES-120).
    pub(crate) fn follow_docking(&mut self, context: &mut Context<'_, Self>) {
        let Some(services) = &self.watches.services else { return };
        let (docking, expressions) = (services.docking.read(context), services.expressions.clone());
        let is_shown = WatchHolder::ALL.map(|holder| match holder {
            WatchHolder::Window(number) => (holder, docking.is_shown(number.tool_window())),
            WatchHolder::QuickWatch => (holder, self.quick_watch.is_some()),
        });
        if is_shown.iter().all(|(holder, is_in_view)| self.watches.in_view.of(*holder) == is_in_view) {
            return;
        }
        for (holder, is_in_view) in is_shown {
            *self.watches.in_view.of_mut(holder) = is_in_view;
        }
        let is_any_shown = is_shown.iter().any(|(_, is_in_view)| *is_in_view);
        if is_any_shown && self.watches.need.is_none() {
            self.watches.need = Some(expressions.update(context, ExpressionService::keep_ready));
        } else if !is_any_shown {
            self.watches.need = None;
        }
        self.evaluate_next(context);
        self.show_watches(context);
    }

    /// Begins another moment for the watches, because `frame` is the current one now: dims their values and has them evaluated again (VARIABLES-125). Rows
    /// close when it is in another method (VARIABLES-128). It is called before `frame` takes the place of the one before.
    pub(crate) fn begin_watch_frame(&mut self, frame: &ShownFrame, context: &mut Context<'_, Self>) {
        let is_of_newest_call = self.frame.as_ref().is_some_and(|before| before.is_newest);
        if is_of_newest_call {
            self.watches.newest_call.clone_from(&self.frame);
        }
        if !self.frame.as_ref().is_some_and(|before| before.is_in_method_of(frame)) {
            self.watch_views.iter_mut().for_each(|view| view.expanded.clear());
        }
        let change = if self.frame.as_ref().is_none_or(|before| before.pause != frame.pause) {
            let is_compared = frame.is_newest && self.watches.newest_call.as_ref().is_some_and(|newest| newest.is_in_method_of(frame));
            MomentChange::NewPause { is_compared }
        } else {
            MomentChange::OtherCall
        };
        self.watches.changer = None;
        self.begin_watch_moment(change, is_of_newest_call, context);
    }

    /// Begins another moment for the watches, because an expression can have changed the program. The watch that did stays as it is.
    pub(crate) fn begin_watch_change(&mut self, context: &mut Context<'_, Self>) {
        let is_of_newest_call = self.frame.as_ref().is_some_and(|frame| frame.is_newest);
        self.begin_watch_moment(MomentChange::Outdated, is_of_newest_call, context);
    }

    /// Begins the next moment, and gives up what is evaluated for the last one, as far as nothing of it has run. What the user asked for goes on when it is
    /// still the same call (VARIABLES-138).
    fn begin_watch_moment(&mut self, change: MomentChange, is_of_newest_call: bool, context: &mut Context<'_, Self>) {
        self.watches.moment = self.watches.moment.saturating_add(1);
        let changer = self.watches.changer.take();
        for watch in self.watches.all_mut().filter(|watch| Some(watch.id) != changer || !watch.is_current()) {
            watch.begin_moment(change, is_of_newest_call);
        }
        let is_given_up = |running: &&RunningWatch| running.rule == EffectsRule::Skip || change != MomentChange::Outdated;
        if let Some(number) = self.watches.running.as_ref().filter(is_given_up).map(|running| running.number) {
            self.withdraw_watch(number, context);
        }
    }

    /// Gives up the evaluation `number`, as far as nothing of it has run.
    fn withdraw_watch(&self, number: u64, context: &mut Context<'_, Self>) {
        if let Some(services) = &self.watches.services {
            services.expressions.update(context, |expressions, expression_context| expressions.withdraw(number, expression_context));
        }
    }

    /// Lets go of the evaluation of the watch at `place`, whose answer nobody wants any more (VARIABLES-125).
    pub(crate) fn abandon_watch(&mut self, place: WatchPlace, context: &mut Context<'_, Self>) {
        let Some(running) = self.watches.running.as_mut().filter(|running| running.place == place) else { return };
        running.is_wanted = false;
        let number = running.number;
        self.withdraw_watch(number, context);
    }

    /// Has the next watch evaluated, unless one is or the program is not paused. Nothing waits for it.
    pub(crate) fn evaluate_next(&mut self, context: &mut Context<'_, Self>) {
        if !self.is_paused || self.watches.running.is_some() {
            return;
        }
        let Some(services) = &self.watches.services else { return };
        let Some((place, rule)) = self.watches.next() else { return };
        let Some((expression, asked_by)) = self.watches.watch(place).map(|watch| (watch.expression.clone(), watch.asked_by)) else { return };
        let Ok(call) = self.debug.read(context).current_call() else { return };
        // What the window does by itself is nobody's wish.
        let origin = if rule == EffectsRule::Run { asked_by } else { CommandOrigin::Rustide };
        let request = ExpressionRequest { expression, value: None, effects: rule, origin };
        match services.expressions.update(context, |expressions, expression_context| expressions.evaluate(call, request, expression_context)) {
            Ok(number) => {
                let patience = context.spawn(async move |service, task_context| {
                    task_context.background_executor().timer(PATIENCE).await;
                    if service.update(task_context, |this, update_context| this.show_slow_watch(number, update_context)).is_err() {
                        tracing::debug!("a watch was evaluated after Rustide had let go of the windows");
                    }
                });
                let moment = self.watches.moment;
                self.watches.running = Some(RunningWatch { number, place, moment, rule, is_wanted: true, is_slow: false, _patience: patience });
            }
            Err(error) => tracing::debug!(%error, "the program ran on before a watch was evaluated"),
        }
    }

    /// Says in the row of the watch with the evaluation `number` that it is still being evaluated.
    fn show_slow_watch(&mut self, number: u64, context: &mut Context<'_, Self>) {
        let Some(running) = self.watches.running.as_mut().filter(|running| running.number == number) else { return };
        running.is_slow = true;
        let holder = running.place.holder;
        self.show_watch_windows([holder], context);
    }

    /// Takes what came of a watch, unless it was changed or removed meanwhile, and has the next one evaluated.
    fn take_evaluated(&mut self, answer: EvaluatedExpression, context: &mut Context<'_, Self>) {
        let Some(running) = self.watches.running.take_if(|running| running.number == answer.number) else { return };
        let is_present = self.is_paused && running.moment == self.watches.moment;
        let has_changed = answer.facts.as_ref().is_some_and(|facts| facts.has_effects) && answer.end.has_run();
        // What nobody asked for is evaluated again for the present moment, which it is noted down for already.
        if running.is_wanted && (is_present || running.rule == EffectsRule::Run) {
            let looks_effectful = matches!(answer.end, ExpressionEnd::Wrong { .. }) && self.looks_effectful(running.place, context);
            if let Some(watch) = self.watches.watch_mut(running.place) {
                watch.take(answer, AskedWatch { rule: running.rule, is_present, looks_effectful });
            }
            self.watches.changer = has_changed.then_some(running.place.id);
        }
        // After a change the next moment begins at once, and it is for that one that the others are evaluated.
        if !has_changed {
            self.evaluate_next(context);
        }
        let next = self.watches.running.as_ref().map(|following| following.place.holder).filter(|holder| *holder != running.place.holder);
        self.show_watch_windows([running.place.holder].into_iter().chain(next), context);
    }

    /// Returns whether the expression of the watch at `place` looks as if it could change the program (VARIABLES-115).
    fn looks_effectful(&self, place: WatchPlace, app: &App) -> bool {
        let Some((services, watch)) = self.watches.services.as_ref().zip(self.watches.watch(place)) else { return true };
        let call = self.debug.read(app).current_call();
        call.is_ok_and(|call| services.expressions.read(app).plain_syntax(call, &watch.expression, app) == PlainSyntax::Other)
    }

    /// Has those watches evaluated again of which the language service has said nothing yet (VARIABLES-127).
    fn read_watches_again(&mut self, context: &mut Context<'_, Self>) {
        if !self.is_paused {
            return;
        }
        let running = self.watches.running.as_ref().map(|running| running.place.id);
        self.watches.all_mut().filter(|watch| Some(watch.id) != running && watch.need == WatchNeed::Nothing).for_each(Watch::read_again);
        self.evaluate_next(context);
        self.show_watches(context);
    }

    /// Forgets all values and closes all rows, because the session has ended. The expressions stay (VARIABLES-090).
    pub(crate) fn forget_watch_values(&mut self) {
        self.watches.running = None;
        self.watches.changer = None;
        self.watches.newest_call = None;
        // Dropping them is enough: no number is given twice.
        drop(self.watches.numbers.forget());
        self.watches.all_mut().for_each(Watch::forget_values);
        self.watch_views.iter_mut().for_each(|view| view.expanded.clear());
        for holder in WatchHolder::ALL {
            self.rebuild_watches(holder);
        }
    }

    /// Makes the rows of all four windows and of the dialog anew and shows them.
    pub(crate) fn show_watches(&mut self, context: &mut Context<'_, Self>) {
        self.show_watch_windows(WatchHolder::ALL, context);
    }

    /// Makes the rows of `holders` anew, asks for the members that their open rows need, and shows them.
    pub(crate) fn show_watch_windows(&mut self, holders: impl IntoIterator<Item = WatchHolder>, context: &mut Context<'_, Self>) {
        let missing = holders.into_iter().flat_map(|holder| self.rebuild_watches(holder)).collect();
        self.close_lost_boxes(context);
        self.ask_for_missing(missing, context);
        context.notify();
    }

    /// Makes the rows of `holder` anew, and returns the open values of which members have to be fetched.
    pub(crate) fn rebuild_watches(&mut self, holder: WatchHolder) -> Vec<MemberOwner> {
        let is_shown_running = |watch: &Watch| {
            let running = self.watches.running.as_ref().filter(|running| running.place.id == watch.id && running.is_wanted);
            self.is_paused && running.is_some_and(|running| running.is_slow || !watch.has_result())
        };
        let source = WatchRows {
            watches: self.watches.lists.of(holder),
            is_evaluating: &is_shown_running,
            is_paused: self.is_paused,
            // The dialog has a box above its list instead of an empty row.
            is_locked: self.watches.is_locked || holder == WatchHolder::QuickWatch,
            expanded: &self.watch_views.of(holder).expanded,
            set_expressions: &self.value_editing.set_expressions,
            is_hexadecimal: self.is_hexadecimal(),
        };
        let (rows, missing) = VariableRows::of_watches(&source);
        self.watch_views.of_mut(holder).rows = rows;
        missing.into_iter().map(|(root, id)| MemberOwner { id, watch: Some(WatchPlace { holder, id: root }) }).collect()
    }

    /// Takes the next part of the members in `set` of the value `owner` below the watch at `place`, unless the watch has another value by now.
    pub(crate) fn take_watch_members(
        &mut self,
        (place, owner): (WatchPlace, NodeId),
        set: VariableSetId,
        members: Result<Vec<DebuggedVariable>, String>,
        context: &mut Context<'_, Self>,
    ) {
        let numbers = &mut self.watches.numbers;
        let found = self.watches.lists.of_mut(place.holder).iter_mut().find(|watch| watch.id == place.id);
        let is_awaited = |watch: &&mut Watch| {
            let is_same_set = watch.shown.node(owner).is_some_and(|value| value.members == Some(set));
            is_same_set && watch.shown.list(Some(owner)).is_some_and(|list| list.is_asked)
        };
        if let Some(watch) = found.filter(is_awaited) {
            match members {
                Ok(listed) => watch.shown.add_members(owner, listed, numbers),
                Err(reason) => watch.shown.fail(Some(owner), reason),
            }
        }
        // Another list can have waited for this answer.
        self.rebuild(context);
    }

    /// Keeps the watches with the open solution (VARIABLES-129).
    pub(crate) fn remember_watches(&self) {
        let Some((solution, services)) = self.watches.solution.as_ref().zip(self.watches.services.as_ref()) else { return };
        if solution.reading.is_none() {
            services.memory.write(solution.folder.clone(), self.watches.to_remember());
        }
    }

    /// Has what was added while the stored watches are still being read kept with them, because nobody will take these any more (VARIABLES-129).
    fn hand_over_added(&mut self) {
        let has_some = self.watches.lists.of_windows().any(|list| !list.is_empty());
        let added = self.watches.to_remember();
        let Some((solution, services)) = self.watches.solution.as_mut().zip(self.watches.services.as_ref()) else { return };
        if has_some && solution.reading.is_some() && !mem::replace(&mut solution.is_handed_over, true) {
            services.memory.add(solution.folder.clone(), added);
        }
    }

    /// Takes in which solution is open. The watches of the one before go, and those of this one are read (VARIABLES-129).
    fn follow_solution(&mut self, context: &mut Context<'_, Self>) {
        let folder = SolutionState::folder(context);
        let known = self.watches.solution.as_ref().map(|solution| solution.folder.path());
        if folder.as_ref().map(SolutionStateFolder::path) == known {
            return;
        }
        self.close_quick_watch(context);
        if let Some(place) = self.watches.running.as_ref().map(|running| running.place) {
            self.abandon_watch(place, context);
        }
        self.hand_over_added();
        self.watches.lists = PerWatch::default();
        self.watch_views = PerWatch::<VariablesView>::default();
        self.watches.solution = folder.zip(self.watches.services.as_ref()).map(|(folder, services)| {
            let stored = services.memory.read(folder.clone());
            let reading = context.spawn(async move |service, task_context| {
                // The channel closes without a word only when Rustide ends.
                let Ok(watches) = stored.recv().await else { return };
                if service.update(task_context, |this, update_context| this.take_stored(watches, update_context)).is_err() {
                    tracing::debug!("the watches of a solution were read after Rustide had let go of the windows");
                }
            });
            WatchedSolution { folder, reading: Some(reading), is_handed_over: false, telling: None }
        });
        self.show_watches(context);
    }

    /// Says `message` in the status bar, but not before the solution is loaded: the end of the load says that Rustide is ready, and the message would be gone.
    fn tell_after_load(&mut self, message: String, context: &mut Context<'_, Self>) {
        let loading = SolutionService::main(context).filter(|service| service.read(context).is_loading());
        let Some((loading, watched)) = loading.zip(self.watches.solution.as_mut()) else {
            StatusMessage::set(context, message);
            return;
        };
        watched.telling = Some(context.observe(&loading, move |this, known, loaded_context| {
            if known.read(loaded_context).is_loading() {
                return;
            }
            if let Some(solution) = &mut this.watches.solution {
                solution.telling = None;
            }
            StatusMessage::set(loaded_context, message.clone());
        }));
    }

    /// Takes the watches that were kept with the solution, before those that were added meanwhile, and says how many have no room beside these (VARIABLES-139).
    fn take_stored(&mut self, stored: RememberedWatches, context: &mut Context<'_, Self>) {
        let reading = self.watches.solution.as_mut().and_then(|solution| solution.reading.take());
        let has_more = self.watches.lists.of_windows().any(|list| !list.is_empty());
        let mut left_out = 0_usize;
        for (window, mut expressions) in WatchNumber::ALL.into_iter().zip(stored.windows) {
            left_out = left_out.saturating_add(leave_room(&mut expressions, self.watches.lists.of(window).len()));
            let mut list: Vec<Watch> = expressions.into_iter().map(|expression| self.watches.create(expression, WatchNeed::Look)).collect();
            list.append(self.watches.lists.of_mut(window));
            *self.watches.lists.of_mut(window) = list;
        }
        if has_more {
            self.remember_watches();
        }
        if left_out > 0 {
            let words = if left_out == 1 { "1 watch that was".to_owned() } else { format!("{left_out} watches that were") };
            self.tell_after_load(format!("{words} kept with the solution had no room any more: a window has at most 1,000."), context);
        }
        self.evaluate_next(context);
        self.show_watches(context);
        // It is what runs this, so it goes last.
        if let Some(task) = reading {
            task.detach();
        }
    }

    /// Returns whether something is asked for whose answer changes the rows of `holder`.
    pub(crate) fn is_watch_fetching(&self, holder: WatchHolder) -> bool {
        self.awaits_frames || (self.is_paused && self.watches.is_fetching(holder))
    }
}
