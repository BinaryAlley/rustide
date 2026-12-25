//! The [`CallMark`] type: what stands at the left of a row (DEBUGRUN-051).

/// The mark of a row. An arrow takes the place of a dot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CallMark {
    /// The newest frame, where the program is.
    Newest,
    /// The current frame, when that is another one.
    Current,
    /// A breakpoint is at the call.
    Breakpoint,
    /// A breakpoint that is switched off is at the call.
    DisabledBreakpoint,
}

impl CallMark {
    /// Returns the name of its icon.
    pub(crate) const fn icon(self) -> &'static str {
        match self {
            Self::Newest => "next-statement",
            Self::Current => "current-call",
            Self::Breakpoint => "breakpoint",
            Self::DisabledBreakpoint => "breakpoint-disabled",
        }
    }

    /// Returns what the state says of it.
    pub(crate) const fn meaning(self) -> &'static str {
        match self {
            Self::Newest => "newest frame",
            Self::Current => "current frame",
            Self::Breakpoint => "breakpoint",
            Self::DisabledBreakpoint => "disabled breakpoint",
        }
    }
}
