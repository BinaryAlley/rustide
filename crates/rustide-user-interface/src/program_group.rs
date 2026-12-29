//! The [`ProgramGroup`] type.

use std::mem;

use rustide_debug_adapter::PauseReason;

/// How a debugged program stands now, for what the programs of a session do together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProgramStanding {
    /// Its debugger is being started or has not let it run yet.
    Starting,
    /// It runs.
    Running {
        /// Whether the debugger has told a thread by which it can be paused.
        can_be_paused: bool,
    },
    /// It is paused.
    Paused {
        /// How often it has paused.
        pause_count: u64,
        /// Why.
        reason: PauseReason,
        /// Whether it is to run on already.
        is_resuming: bool,
    },
}

/// A debugged program as [`ProgramGroup`] is told it. One that has ended is told no more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProgramView {
    /// The number of its start.
    pub(crate) number: u64,
    /// How it stands.
    pub(crate) standing: ProgramStanding,
}

impl ProgramView {
    /// Returns whether the program is paused and is not to run on yet.
    pub(crate) const fn stands_still(&self) -> bool {
        matches!(self.standing, ProgramStanding::Paused { is_resuming: false, .. })
    }
}

/// What is to be done with the programs of a session, each named by the number of its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProgramAction {
    /// The debugger is to pause the program, because another one has stopped (DEBUGRUN-154).
    Pause(u64),
    /// The program was paused only when the user had let the session go on already, so it is to run on (DEBUGRUN-155).
    Resume(u64),
    /// The program has become the current one (DEBUGRUN-153).
    Show(u64),
    /// The place that the programs were to run to is to be forgotten, because one of them has stopped (DEBUGRUN-155).
    ForgetPlaces,
}

/// What is remembered of one program of the session.
#[derive(Debug)]
struct GroupMember {
    /// The number of its start.
    number: u64,
    /// The number of its pause that was taken into account last.
    noted_pause: u64,
    /// Whether its debugger was asked to pause it, and it has not paused since.
    is_asked: bool,
    /// Whether the debugger has refused that, so that it is not asked again until the session goes on.
    is_refused: bool,
    /// Whether it has stopped by itself while another one was shown, and waits to be shown (DEBUGRUN-156).
    is_unseen: bool,
}

/// Which programs are paused when one of a session has stopped (OPTDEBUG-001).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BreakScope {
    /// All of the session.
    AllPrograms,
    /// Only the one that has stopped.
    StoppedProgram,
}

/// How the programs that are debugged in one session stop and go on together, and which of them is the current one (DEBUGRUN-152 to DEBUGRUN-158).
///
/// It knows no debugger: whoever has the sessions tells it with [`Self::settle`] how the programs stand after everything that has happened, and does what it
/// returns. As long as the session has had one program, it wants nothing done.
#[derive(Debug)]
pub(crate) struct ProgramGroup {
    /// The programs, in the order of their start.
    members: Vec<GroupMember>,
    /// The number of the start of the current program; that of one that is gone while there is none.
    current: u64,
    /// Whether the session has had two programs or more.
    has_several: bool,
    /// Whether the session stands: a program has stopped or the user has paused all, and nobody has let it go on since.
    is_held: bool,
    /// Whether the whole session is being ended, so that nothing has to be done any more.
    is_ending: bool,
    /// Which programs are paused when one has stopped.
    break_scope: BreakScope,
    /// The number of the pause that is shown, in a session that has had several programs.
    pause_number: u64,
    /// The program whose pause was shown last, with the number that the pause has for that program.
    shown_pause: (u64, u64),
}

impl ProgramGroup {
    /// Creates a group without a program.
    pub(crate) const fn new() -> Self {
        Self {
            members: Vec::new(),
            current: 0,
            has_several: false,
            is_held: false,
            is_ending: false,
            break_scope: BreakScope::AllPrograms,
            pause_number: 0,
            shown_pause: (0, 0),
        }
    }

    /// Returns the number of the start of the current program.
    pub(crate) const fn current(&self) -> u64 {
        self.current
    }

    /// Returns whether the session has had two programs or more, so that what is told of one names it.
    pub(crate) const fn has_several(&self) -> bool {
        self.has_several
    }

    /// Returns whether the program `number` has stopped by itself and was not shown yet.
    pub(crate) fn is_unseen(&self, number: u64) -> bool {
        self.members.iter().any(|member| member.number == number && member.is_unseen)
    }

    /// Returns the number under which the present pause of the current program is told, which is the last one of `own_count` for that program itself. In a
    /// session of several programs it is another one whenever another pause is shown, whichever program it is of.
    pub(crate) const fn pause_number(&self, own_count: u64) -> u64 {
        if self.has_several { self.pause_number } else { own_count }
    }

    /// Makes all programs pause when one has stopped, or only that one, from the next stop on.
    pub(crate) const fn set_breaks_together(&mut self, breaks_together: bool) {
        self.break_scope = if breaks_together { BreakScope::AllPrograms } else { BreakScope::StoppedProgram };
    }

    /// Adds the program of the start `number`. The first one begins a session and is the current one. `current_pause_count` says how often the current program
    /// has paused.
    pub(crate) fn add(&mut self, number: u64, current_pause_count: u64) {
        if self.members.is_empty() {
            *self = Self { current: number, break_scope: self.break_scope, ..Self::new() };
        } else if !self.has_several {
            self.has_several = true;
            self.pause_number = current_pause_count;
            self.shown_pause = (self.current, current_pause_count);
        }
        self.members.push(GroupMember { number, noted_pause: 0, is_asked: false, is_refused: false, is_unseen: false });
    }

    /// Takes that the program of the start `number` is gone, and returns the number of the one that is the current one now, if that has changed: one that has
    /// stopped and was not shown yet, or else the first that is paused, or else the first (DEBUGRUN-153). `left` are the programs that are left.
    pub(crate) fn remove(&mut self, number: u64, left: &[ProgramView]) -> Option<u64> {
        self.members.retain(|member| member.number != number);
        if self.current != number {
            return None;
        }
        let unseen = self.members.iter().find(|member| member.is_unseen).map(|member| member.number);
        let paused = || left.iter().find(|view| matches!(view.standing, ProgramStanding::Paused { .. })).map(|view| view.number);
        let next = unseen.or_else(paused).or_else(|| self.members.first().map(|member| member.number))?;
        self.show(next);
        Some(next)
    }

    /// Makes the program of the start `number` the current one.
    pub(crate) fn show(&mut self, number: u64) {
        self.current = number;
        if let Some(member) = self.member(number) {
            member.is_unseen = false;
        }
    }

    /// Returns the program that has stopped by itself and was not shown yet, if there is one, and makes it the current one, in place of letting the programs go
    /// on (DEBUGRUN-156).
    pub(crate) fn show_waiting(&mut self) -> Option<u64> {
        let number = self.members.iter().find(|member| member.is_unseen)?.number;
        self.show(number);
        Some(number)
    }

    /// Takes that the user lets the programs go on.
    pub(crate) fn let_go(&mut self) {
        self.is_held = false;
        for member in &mut self.members {
            member.is_refused = false;
        }
    }

    /// Takes that the user pauses all programs, makes the first one the current one, and returns the numbers of those that the debugger is to be asked for,
    /// which are the running ones of `views` (DEBUGRUN-154). Nothing changes when none runs.
    pub(crate) fn hold_all(&mut self, views: &[ProgramView]) -> Vec<u64> {
        let is_running = |view: &&ProgramView| matches!(view.standing, ProgramStanding::Running { .. });
        let running: Vec<u64> = views.iter().filter(is_running).map(|view| view.number).collect();
        if running.is_empty() {
            return running;
        }
        self.is_held = true;
        if let Some(first) = self.members.first().map(|member| member.number) {
            self.show(first);
        }
        for member in self.members.iter_mut().filter(|member| running.contains(&member.number)) {
            member.is_asked = true;
        }
        running
    }

    /// Takes that the debugger of the program `number` has refused something. When it was asked to pause the program, the program runs on.
    pub(crate) fn take_refusal(&mut self, number: u64) {
        if let Some(member) = self.member(number)
            && mem::take(&mut member.is_asked)
        {
            member.is_refused = true;
        }
    }

    /// Takes that the whole session is being ended: from now on nothing is to be done with the programs that are still there.
    pub(crate) const fn end(&mut self) {
        self.is_ending = true;
    }

    /// Takes how the programs stand after something has happened, and returns what is to be done, in order.
    pub(crate) fn settle(&mut self, views: &[ProgramView]) -> Vec<ProgramAction> {
        let mut actions = Vec::new();
        if !self.has_several || self.is_ending {
            return actions;
        }
        for view in views {
            self.take_pause(*view, views, &mut actions);
        }
        // The debugger has refused to let the current program go on, so the session stands as before.
        if !self.is_held && actions.is_empty() && self.does_current_stand(views) {
            self.is_held = true;
        }
        if self.is_held && self.break_scope == BreakScope::AllPrograms {
            for view in views.iter().filter(|view| view.standing == ProgramStanding::Running { can_be_paused: true }) {
                if let Some(member) = self.member(view.number)
                    && !member.is_asked
                    && !member.is_refused
                {
                    member.is_asked = true;
                    actions.push(ProgramAction::Pause(view.number));
                }
            }
        }
        actions
    }

    /// Takes which pause is shown now, and counts it when it is another one than before.
    pub(crate) fn note_shown_pause(&mut self, views: &[ProgramView]) {
        let current = views.iter().find(|view| view.number == self.current);
        if let Some(ProgramView { number, standing: ProgramStanding::Paused { pause_count, .. } }) = current
            && self.shown_pause != (*number, *pause_count)
        {
            self.shown_pause = (*number, *pause_count);
            self.pause_number = self.pause_number.saturating_add(1);
        }
    }
}

impl ProgramGroup {
    /// Returns what is remembered of the program `number`.
    fn member(&mut self, number: u64) -> Option<&mut GroupMember> {
        self.members.iter_mut().find(|member| member.number == number)
    }

    /// Returns whether the current program is paused and is not to run on.
    fn does_current_stand(&self, views: &[ProgramView]) -> bool {
        views.iter().any(|view| view.number == self.current && view.stands_still())
    }

    /// Takes the pause of `view`, unless it is known: one that the session has asked for changes nothing, or is over when the user has let the session go on by
    /// now; at one of the program itself the session stops there, unless it shows another one (DEBUGRUN-154 to DEBUGRUN-156).
    fn take_pause(&mut self, view: ProgramView, views: &[ProgramView], actions: &mut Vec<ProgramAction>) {
        let ProgramStanding::Paused { pause_count, reason, .. } = view.standing else { return };
        let is_another_shown = self.is_held && self.current != view.number && self.does_current_stand(views);
        let is_held = self.is_held;
        let Some(member) = self.member(view.number).filter(|member| member.noted_pause != pause_count) else { return };
        member.noted_pause = pause_count;
        let was_asked = mem::take(&mut member.is_asked) | mem::take(&mut member.is_refused);
        // The end of a step that another stop has interrupted is none for the user.
        if was_asked && matches!(reason, PauseReason::Requested | PauseReason::Step) {
            if !is_held {
                actions.push(ProgramAction::Resume(view.number));
            }
            return;
        }
        if is_another_shown {
            member.is_unseen = true;
            return;
        }
        if self.current != view.number {
            self.show(view.number);
            actions.push(ProgramAction::Show(view.number));
        }
        self.is_held = true;
        if !is_held {
            actions.push(ProgramAction::ForgetPlaces);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/program_group.rs"]
mod tests;
