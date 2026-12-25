//! The [`Pause`] type, with why and where the program paused, and [`Resumption`], how it went on (DIAGTOOLS-033, DIAGTOOLS-050, DIAGTOOLS-071).

use std::path::PathBuf;

use rustide_theme::{ThemeColor, ThemeColors};

/// Why a debugged program paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PauseKind {
    /// The user asked for it, with Break All.
    Requested,
    /// A step has ended.
    Step,
    /// It has come to a breakpoint.
    Breakpoint,
    /// An exception at which it pauses was thrown.
    Exception,
    /// The debugger did not say why.
    Unknown,
}

/// A place in the source code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventPlace {
    /// The whole path of the file.
    pub file: PathBuf,
    /// The line, counted from 1.
    pub line: u32,
}

/// A pause of a debugged program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pause {
    /// Why it paused.
    pub kind: PauseKind,
    /// Where it stands, when that is known.
    pub place: Option<EventPlace>,
    /// The number of the thread that it paused in, when that is known.
    pub thread: Option<u64>,
}

/// How a paused program goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Resumption {
    /// It runs on, with Continue.
    Continue,
    /// It takes a step.
    Step,
}

impl PauseKind {
    /// Returns what the window calls it.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Requested => "Break All",
            Self::Step => "Step",
            Self::Breakpoint => "Breakpoint",
            Self::Exception => "Stop at Exception",
            Self::Unknown => "Pause",
        }
    }

    /// Returns what the states call it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Requested => "breakAll",
            Self::Step => "step",
            Self::Breakpoint => "breakpoint",
            Self::Exception => "stopAtException",
            Self::Unknown => "pause",
        }
    }

    /// Returns the color of the upper edge of a bar that it ended (DIAGTOOLS-051).
    pub(crate) const fn edge_color(self, colors: &ThemeColors) -> ThemeColor {
        match self {
            Self::Requested | Self::Unknown => colors.diagnostic_break_all,
            Self::Step => colors.diagnostic_step,
            Self::Breakpoint | Self::Exception => colors.diagnostic_breakpoint,
        }
    }
}

impl EventPlace {
    /// Returns the name of the file without its folder, and the line.
    pub(crate) fn text(&self) -> String {
        let name = self.file.file_name().unwrap_or(self.file.as_os_str());
        format!("{} line {}", name.to_string_lossy(), self.line)
    }
}
