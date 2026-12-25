//! The [`FileBreakpoints`] type.

use std::{collections::BTreeMap, mem, path::Path};

use rustide_debug_adapter::{AdapterBreakpointId, AdapterRequest, BreakpointLine, BreakpointStatus, SourceFile};
use rustide_platform::is_same_path;

use crate::{
    BreakpointBinding, BreakpointExpression, BreakpointId, ExpressionKind, LineBreakpoint, RunDestination, SessionBreakpoint,
    breakpoint_decision::ProgressByBreakpoint, debugger_words::in_one_line,
};

/// The breakpoints of one source file, as a session keeps them.
///
/// Several breakpoints of the user on a line are one for the debugger (BREAKPOINT-019), and the debugger is not told those that wait for another one
/// (BREAKPOINT-086).
pub(crate) struct FileBreakpoints {
    /// The file.
    source: SourceFile,
    /// The breakpoints of the user, in the order in which they were set.
    all: Vec<LineBreakpoint>,
    /// What is known of each line that has any, in the same order.
    lines: Vec<SessionBreakpoint>,
    /// The line of the file that the program is to run to, with what is known of it. It is no breakpoint of the user (DEBUGRUN-120).
    destination: Option<SessionBreakpoint>,
    /// Whether the breakpoints of the user do nothing for now, because the program runs to a place whatever is on the way (DEBUGRUN-121).
    is_muted: bool,
    /// Which telling of breakpoints of the session it was when the debugger was told these last. The debugger's answer to them carries it.
    revision: u64,
    /// What the debugger was told last.
    told: Vec<BreakpointLine>,
    /// The debugger's identifier of each breakpoint that it was told, in the same order, once it has told them.
    ids: Vec<AdapterBreakpointId>,
}

impl FileBreakpoints {
    /// Creates the breakpoints `all` of `source`, which the debugger was not told yet.
    pub(crate) fn new(source: SourceFile, all: Vec<LineBreakpoint>) -> Self {
        let mut lines: Vec<SessionBreakpoint> = Vec::new();
        for breakpoint in &all {
            if !lines.iter().any(|known| known.line == breakpoint.line) {
                lines.push(SessionBreakpoint { line: breakpoint.line, binding: BreakpointBinding::Unknown });
            }
        }
        Self { source, all, lines, destination: None, is_muted: false, revision: 0, told: Vec::new(), ids: Vec::new() }
    }

    /// Takes that the program is to run to `destination`, in this file or in another one, or to no place any more.
    pub(crate) fn follow_destination(&mut self, destination: Option<&RunDestination>) {
        self.is_muted = destination.is_some_and(|wanted| wanted.is_forced);
        let here = destination.filter(|wanted| wanted.source.path == self.source.path);
        self.destination = here.map(|wanted| SessionBreakpoint { line: wanted.line, binding: BreakpointBinding::Unknown });
    }

    /// Returns whether the file has neither a breakpoint of the user nor a line that the program is to run to.
    pub(crate) const fn is_empty(&self) -> bool {
        self.all.is_empty() && self.destination.is_none()
    }

    /// Returns whether this is the file at `path`.
    pub(crate) fn is_of(&self, path: &str) -> bool {
        self.source.path == path || is_same_path(Path::new(&self.source.path), Path::new(path))
    }

    /// Returns the file.
    pub(crate) const fn source(&self) -> &SourceFile {
        &self.source
    }

    /// Returns the breakpoints of the user.
    pub(crate) fn all(&self) -> &[LineBreakpoint] {
        &self.all
    }

    /// Returns what is known of each line that has any.
    pub(crate) fn lines(&self) -> &[SessionBreakpoint] {
        &self.lines
    }

    /// Returns which telling of breakpoints it was when the debugger was told these last.
    pub(crate) const fn revision(&self) -> u64 {
        self.revision
    }

    /// Returns whether the debugger was told something else than it has to know after what `progress` says of the breakpoints.
    pub(crate) fn has_to_be_told(&self, progress: &ProgressByBreakpoint) -> bool {
        self.told != self.lines_to_tell(progress)
    }

    /// Returns the request that tells the debugger the breakpoints, as `revision` of the session, without those that still wait after what `progress` says.
    pub(crate) fn tell(&mut self, revision: u64, progress: &ProgressByBreakpoint) -> AdapterRequest {
        self.revision = revision;
        self.told = self.lines_to_tell(progress);
        self.ids.clear();
        AdapterRequest::SetBreakpoints { source: self.source.clone(), breakpoints: self.told.clone() }
    }

    /// Takes what the debugger has answered in `statuses` to what it was told, or has said since in `early_bindings`, from which that is taken. When it does
    /// not answer for each breakpoint, none counts as bound (AGENTS.md rule 30).
    pub(crate) fn take_statuses(&mut self, statuses: Vec<BreakpointStatus>, early_bindings: &mut Vec<(AdapterBreakpointId, BreakpointBinding)>) {
        if statuses.len() != self.told.len() {
            self.mark_not_bound(&format!("The debugger answered for {} of {} breakpoints.", statuses.len(), self.told.len()));
            return;
        }
        self.ids = statuses.iter().map(|status| status.id).collect();
        for (told, status) in self.told.iter().zip(statuses) {
            let early = early_bindings.iter().position(|(id, _)| *id == status.id).map(|index| early_bindings.swap_remove(index).1);
            let binding = early.unwrap_or_else(|| binding_of(status));
            for known in self.lines.iter_mut().chain(&mut self.destination).filter(|known| known.line == told.line) {
                known.binding = binding.clone();
            }
        }
    }

    /// Takes that none of the breakpoints that the debugger was told is bound, for `reason`.
    pub(crate) fn mark_not_bound(&mut self, reason: &str) {
        self.ids.clear();
        for known in self.lines.iter_mut().chain(&mut self.destination) {
            if self.told.iter().any(|told| told.line == known.line) {
                known.binding = BreakpointBinding::NotBound { reason: reason.to_owned() };
            }
        }
    }

    /// Keeps `binding` as what the debugger says now of the breakpoint that it knows as `id`, and returns the one before, or gives `binding` back when none
    /// of these is that one.
    pub(crate) fn rebind(&mut self, id: AdapterBreakpointId, binding: BreakpointBinding) -> Result<BreakpointBinding, BreakpointBinding> {
        let told = self.ids.iter().position(|known| *known == id).and_then(|index| self.told.get(index));
        let Some(line) = told.map(|told| told.line) else { return Err(binding) };
        let known_there = self.lines.iter_mut().chain(&mut self.destination).filter(|known| known.line == line);
        known_there.map(|known| mem::replace(&mut known.binding, binding.clone())).last().ok_or(binding)
    }

    /// Returns the breakpoints at which the program stands when it is on `line` of the file at `path`, whether or not they wait or are to be switched off.
    pub(crate) fn at(&self, path: &str, line: u32) -> impl Iterator<Item = &LineBreakpoint> {
        let is_here = self.is_of(path);
        self.all.iter().filter(move |breakpoint| is_here && self.stop_line_of(breakpoint) == Some(line))
    }

    /// Returns whether the program has come to the line that it is to run to when it is on `line` of the file at `path`.
    pub(crate) fn is_destination(&self, path: &str, line: u32) -> bool {
        self.destination.as_ref().is_some_and(|destination| stop_line(destination) == Some(line)) && self.is_of(path)
    }

    /// Returns what the debugger has said of the expression of `breakpoint`, at which it has paused the program, when it evaluates that expression itself:
    /// that it holds, or why it could not be evaluated, which is taken from `failures`.
    pub(crate) fn told_condition(&self, breakpoint: &LineBreakpoint, failures: &mut BTreeMap<AdapterBreakpointId, String>) -> Option<Result<(), String>> {
        let index = self.told.iter().position(|told| told.line == breakpoint.line && told.condition.is_some())?;
        let is_of_this = self.told.get(index)?.condition.as_deref() == breakpoint.settings.expression.as_ref().map(BreakpointExpression::text);
        let failure = self.ids.get(index).and_then(|id| failures.remove(id));
        is_of_this.then(|| failure.map_or(Ok(()), Err))
    }

    /// Returns the line on which the program pauses at `breakpoint`; `None` when the debugger has not bound it.
    fn stop_line_of(&self, breakpoint: &LineBreakpoint) -> Option<u32> {
        self.lines.iter().find(|known| known.line == breakpoint.line).and_then(stop_line)
    }

    /// Returns what the debugger has to know: each line with a breakpoint that does not wait after what `progress` says. The debugger evaluates the expression
    /// of a line itself when the line has one breakpoint only and the expression has to be true, since that is faster than pausing to ask. It evaluates none on
    /// the line that the program is to run to, because the program pauses there whether or not the expression holds. While the breakpoints do nothing, that
    /// line is all it has to know.
    fn lines_to_tell(&self, progress: &ProgressByBreakpoint) -> Vec<BreakpointLine> {
        let is_free = |id: BreakpointId| progress.get(&id).is_some_and(|awaited| awaited.has_taken_effect);
        let mut told = Vec::new();
        let destination = self.destination.as_ref().map(|destination| destination.line);
        for known in self.lines.iter().filter(|known| !self.is_muted && Some(known.line) != destination) {
            let mut armed = self.all.iter().filter(|breakpoint| breakpoint.line == known.line && breakpoint.settings.waits_for.is_none_or(is_free));
            let Some(first) = armed.next() else { continue };
            let expression = first.settings.expression.as_ref().filter(|expression| expression.kind() == ExpressionKind::IsTrue && armed.next().is_none());
            told.push(BreakpointLine { line: known.line, condition: expression.map(|expression| expression.text().to_owned()) });
        }
        told.extend(destination.map(|line| BreakpointLine { line, condition: None }));
        told
    }
}

/// Returns the line on which the program pauses at `known`; `None` when the debugger has not bound it.
const fn stop_line(known: &SessionBreakpoint) -> Option<u32> {
    match known.binding {
        BreakpointBinding::Bound { line } => Some(line),
        BreakpointBinding::Unknown => Some(known.line),
        BreakpointBinding::NotBound { .. } => None,
    }
}

/// Returns what `status` says about whether its breakpoint is bound.
pub(crate) fn binding_of(status: BreakpointStatus) -> BreakpointBinding {
    if status.is_bound {
        BreakpointBinding::Bound { line: status.line }
    } else {
        BreakpointBinding::NotBound { reason: status.message.map_or_else(|| "The debugger gave no reason.".to_owned(), |words| in_one_line(&words)) }
    }
}
