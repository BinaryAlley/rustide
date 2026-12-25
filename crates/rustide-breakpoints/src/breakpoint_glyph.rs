//! The [`BreakpointGlyph`] type: the glyph that a breakpoint has in the margin and in the Breakpoints window (BREAKPOINT-101).

use gpui::App;
use rustide_user_interface::{BreakpointService, ListedBreakpoint};
use rustide_workspace::{BreakpointBinding, BreakpointSettings};

/// Whether a breakpoint can do anything, as its glyph tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GlyphState {
    /// It is on.
    Enabled,
    /// It is off.
    Disabled,
    /// It is on, and no code of the debugged program belongs to it.
    NotBound,
}

/// The sign on the shape of a glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GlyphSign {
    /// None.
    Plain,
    /// It has a condition.
    Conditional,
    /// It waits for another breakpoint.
    Dependent,
    /// It is switched off once hit.
    Temporary,
}

/// The glyph of a breakpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BreakpointGlyph {
    /// Whether it writes a message, which makes the dot a diamond.
    has_message: bool,
    /// The sign on it.
    sign: GlyphSign,
    /// Whether it can do anything.
    state: GlyphState,
}

impl GlyphState {
    /// Every state.
    const ALL: [Self; 3] = [Self::Enabled, Self::Disabled, Self::NotBound];

    /// Returns the state of `listed`, a breakpoint of `service`.
    pub(crate) fn of(service: &BreakpointService, listed: &ListedBreakpoint, app: &App) -> Self {
        if !listed.breakpoint.is_enabled {
            return Self::Disabled;
        }
        match service.binding_of(listed, app) {
            Some(BreakpointBinding::NotBound { .. }) => Self::NotBound,
            Some(BreakpointBinding::Unknown | BreakpointBinding::Bound { .. }) | None => Self::Enabled,
        }
    }
}

impl BreakpointGlyph {
    /// Returns the glyph of a breakpoint with `settings` that is in `state`. One that is not bound has the warning mark in place of any sign.
    pub(crate) const fn of(settings: &BreakpointSettings, state: GlyphState) -> Self {
        let sign = if matches!(state, GlyphState::NotBound) {
            GlyphSign::Plain
        } else if settings.expression.is_some() || settings.hit_condition.is_some() {
            GlyphSign::Conditional
        } else if settings.waits_for.is_some() {
            GlyphSign::Dependent
        } else if settings.is_disabled_once_hit {
            GlyphSign::Temporary
        } else {
            GlyphSign::Plain
        };
        Self { has_message: settings.action.is_some(), sign, state }
    }

    /// Returns every glyph.
    pub(crate) fn all() -> impl Iterator<Item = Self> {
        let signs = [GlyphSign::Plain, GlyphSign::Conditional, GlyphSign::Dependent, GlyphSign::Temporary];
        let of_shape = move |has_message| {
            let of_state = move |state| signs.into_iter().map(move |sign| Self { has_message, sign, state });
            GlyphState::ALL.into_iter().flat_map(of_state)
        };
        [false, true].into_iter().flat_map(of_shape).filter(|glyph| glyph.state != GlyphState::NotBound || glyph.sign == GlyphSign::Plain)
    }

    /// Returns the name of its icon.
    pub(crate) const fn icon(self) -> &'static str {
        match (self.has_message, self.sign, self.state) {
            (false, _, GlyphState::NotBound) => "breakpoint-not-bound",
            (true, _, GlyphState::NotBound) => "tracepoint-not-bound",
            (false, GlyphSign::Plain, GlyphState::Enabled) => "breakpoint",
            (false, GlyphSign::Plain, GlyphState::Disabled) => "breakpoint-disabled",
            (false, GlyphSign::Conditional, GlyphState::Enabled) => "breakpoint-conditional",
            (false, GlyphSign::Conditional, GlyphState::Disabled) => "breakpoint-conditional-disabled",
            (false, GlyphSign::Dependent, GlyphState::Enabled) => "breakpoint-dependent",
            (false, GlyphSign::Dependent, GlyphState::Disabled) => "breakpoint-dependent-disabled",
            (false, GlyphSign::Temporary, GlyphState::Enabled) => "breakpoint-temporary",
            (false, GlyphSign::Temporary, GlyphState::Disabled) => "breakpoint-temporary-disabled",
            (true, GlyphSign::Plain, GlyphState::Enabled) => "tracepoint",
            (true, GlyphSign::Plain, GlyphState::Disabled) => "tracepoint-disabled",
            (true, GlyphSign::Conditional, GlyphState::Enabled) => "tracepoint-conditional",
            (true, GlyphSign::Conditional, GlyphState::Disabled) => "tracepoint-conditional-disabled",
            (true, GlyphSign::Dependent, GlyphState::Enabled) => "tracepoint-dependent",
            (true, GlyphSign::Dependent, GlyphState::Disabled) => "tracepoint-dependent-disabled",
            (true, GlyphSign::Temporary, GlyphState::Enabled) => "tracepoint-temporary",
            (true, GlyphSign::Temporary, GlyphState::Disabled) => "tracepoint-temporary-disabled",
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint_glyph.rs"]
mod tests;
