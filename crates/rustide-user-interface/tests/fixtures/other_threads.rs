//! The function [`expect_other_threads`].

use gpui::TestAppContext;

/// Tells the scheduler of `context` that other threads wake its tasks, as those of a fake debugger, language host, test host or container engine and of an
/// MCP session do with every message. A test calls this once, before the first of them can wake one.
///
/// Otherwise gpui takes each such wake for a mistake of the test and looks up the names of a whole stack trace, while the test and the thread that answers
/// stand still. Right after a build that lasts many seconds, longer than Rustide waits for an answer of the debugger (DEBUGRUN-026). gpui stops doing so
/// once parking has been allowed; it is forbidden again at once, so that a test that waits for what nothing can finish still fails instead of hanging.
pub fn expect_other_threads(context: &TestAppContext) {
    context.executor().allow_parking();
    context.executor().forbid_parking();
}
