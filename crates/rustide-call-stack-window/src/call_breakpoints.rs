//! The [`CallBreakpoints`] type: the breakpoints in the files of a call stack, by the lines that they have in the running program (DEBUGRUN-051).

use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

use gpui::App;
use rustide_platform::is_same_path;
use rustide_user_interface::{BreakpointService, ListedBreakpoint};
use rustide_workspace::BreakpointBinding;

/// The breakpoints in some files.
#[derive(Debug, Default)]
pub(crate) struct CallBreakpoints {
    /// For each file, by its path as the debugger writes it, the lines with a breakpoint, and whether one there is switched on.
    lines: HashMap<String, HashMap<u32, bool>>,
}

impl CallBreakpoints {
    /// Returns those in the files at `paths`. Files are told apart by their names first, so that many files with many breakpoints take no longer than both.
    pub(crate) fn in_files(paths: &HashSet<&str>, app: &App) -> Self {
        let Some(service) = BreakpointService::main(app).map(|main| main.read(app)).filter(|service| !service.all().is_empty()) else {
            return Self::default();
        };
        let mut by_name: HashMap<String, Vec<&ListedBreakpoint>> = HashMap::new();
        for listed in service.all() {
            by_name.entry(name_key(&listed.breakpoint.path)).or_default().push(listed);
        }
        let mut lines: HashMap<String, HashMap<u32, bool>> = HashMap::new();
        for path in paths {
            let of_same_name = by_name.get(&name_key(Path::new(path))).into_iter().flatten();
            for listed in of_same_name.filter(|listed| is_same_path(&listed.breakpoint.path, Path::new(path))) {
                if let Some(line) = line_of(listed, service, app) {
                    *lines.entry((*path).to_owned()).or_default().entry(line).or_default() |= listed.breakpoint.is_enabled;
                }
            }
        }
        Self { lines }
    }

    /// Returns whether a breakpoint in the line `line` of the file at `path` is switched on, or `None` when there is none.
    pub(crate) fn at(&self, path: &str, line: u32) -> Option<bool> {
        self.lines.get(path)?.get(&line).copied()
    }
}

/// Returns what is the same for the names of all paths that lead to the file at `path`.
fn name_key(path: &Path) -> String {
    path.file_name().map_or_default(|name| name.to_string_lossy().to_lowercase())
}

/// Returns the line of `listed` in the running program: that of the debugger, or the one where it was set while the debugger has said nothing of it, as of one
/// that is switched off. One that belongs to no code has none.
fn line_of(listed: &ListedBreakpoint, service: &BreakpointService, app: &App) -> Option<u32> {
    match service.binding(listed.id, app) {
        Some(BreakpointBinding::Bound { line }) => Some(line),
        Some(BreakpointBinding::NotBound { .. }) => None,
        Some(BreakpointBinding::Unknown) | None => Some(listed.breakpoint.statement.start.line),
    }
}
