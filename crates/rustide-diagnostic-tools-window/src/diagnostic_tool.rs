//! The [`DiagnosticTool`] type: what can be measured while a program runs, and whether the user wants it (DIAGTOOLS-006, DIAGTOOLS-013, DIAGTOOLS-136).

use gpui::App;
use rustide_user_interface::{Setting, SettingsRegistry};

/// Whether anything is collected at all.
pub(crate) const ENABLED_SETTING: Setting<bool> = Setting {
    name: "debug.diagnostic-tools",
    default: true,
    description: "Whether Diagnostic Tools collects the memory, the use of the processor and the events of a debugged program, from the next session on.",
};

/// Whether the use of the processor is measured.
pub(crate) const CPU_USAGE_SETTING: Setting<bool> = Setting {
    name: "debug.diagnostic-tools-cpu-usage",
    default: true,
    description: "Whether Diagnostic Tools measures how much of the processor a debugged program uses, from the next session on.",
};

/// Whether the memory is measured.
pub(crate) const MEMORY_USAGE_SETTING: Setting<bool> = Setting {
    name: "debug.diagnostic-tools-memory-usage",
    default: true,
    description: "Whether Diagnostic Tools measures the memory and the garbage collections of a debugged program, from the next session on.",
};

/// Something that is measured while a program is debugged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DiagnosticTool {
    /// The share of all processors together that the program uses.
    CpuUsage,
    /// The memory of the program, with its garbage collections.
    MemoryUsage,
}

impl DiagnosticTool {
    /// Returns the setting that says whether the user wants it.
    pub(crate) const fn setting(self) -> Setting<bool> {
        match self {
            Self::CpuUsage => CPU_USAGE_SETTING,
            Self::MemoryUsage => MEMORY_USAGE_SETTING,
        }
    }

    /// Returns whether the user wants it, which counts from the next session on.
    pub(crate) fn is_chosen(self, app: &App) -> bool {
        SettingsRegistry::get(app, &self.setting())
    }
}
