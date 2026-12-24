//! The [`plain_breakpoints`] function.

use crate::{BreakpointId, BreakpointSettings, LineBreakpoint};

/// Returns a breakpoint without settings on each of `lines`, whose identifier has the number of the line, for tests that are about lines only.
pub fn plain_breakpoints(lines: impl IntoIterator<Item = u32>) -> Vec<LineBreakpoint> {
    let plain = |line: u32| LineBreakpoint { id: BreakpointId::new(u64::from(line)), line, settings: BreakpointSettings::default() };
    lines.into_iter().map(plain).collect()
}
