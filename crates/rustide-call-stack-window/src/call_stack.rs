//! The [`CallStack`] type: what the debugger has told of the frames of a pause.

use std::collections::HashSet;

use gpui::App;
use rustide_user_interface::DebugService;
use rustide_workspace::PausedFrames;

use crate::{call::Call, call_breakpoints::CallBreakpoints};

/// The frames of the thread that paused.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CallStack {
    /// The number of the pause; `None` while the program is not paused or the debugger has not answered yet.
    pub(crate) pause: Option<u64>,
    /// The frames, the newest first.
    pub(crate) calls: Vec<Call>,
    /// How many more there are than the debugger has listed (DEBUGRUN-056).
    pub(crate) not_listed_count: u64,
    /// Why the debugger did not list them, when it refused.
    pub(crate) refusal: Option<String>,
}

impl CallStack {
    /// Returns the frames that `debug` has now, with the breakpoints of `app`.
    pub(crate) fn of(debug: &DebugService, app: &App) -> Self {
        let Some((pause, told)) = debug.paused_frames() else { return Self::default() };
        let (frames, total_count) = match told {
            PausedFrames::Unknown => return Self::default(),
            PausedFrames::Refused { reason } => return Self { pause: Some(pause), refusal: Some(reason.clone()), ..Self::default() },
            PausedFrames::Listed { frames, total_count } => (frames, *total_count),
        };
        let paths: HashSet<&str> = frames.iter().filter_map(|frame| frame.source.as_ref()).map(|source| source.path.as_str()).collect();
        let breakpoints = CallBreakpoints::in_files(&paths, app);
        let current = debug.current_frame_index();
        let calls: Vec<Call> = frames
            .iter()
            .enumerate()
            .map(|(index, frame)| {
                let call = Call::of(frame, debug.module_name(&frame.module_id));
                let breakpoint = call.source.as_ref().and_then(|source| breakpoints.at(&source.path, source.line));
                Call { breakpoint, is_current: current == Some(index), ..call }
            })
            .collect();
        let listed_count = u64::try_from(calls.len()).unwrap_or(u64::MAX);
        Self { pause: Some(pause), not_listed_count: total_count.map_or_default(|total| total.saturating_sub(listed_count)), calls, refusal: None }
    }
}
