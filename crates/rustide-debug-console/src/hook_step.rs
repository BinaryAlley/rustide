//! The [`HookStep`] type.

/// What the startup hook was doing when it could not move the program into the window (DEBUGRUN-144).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HookStep {
    /// Leaving the console that the program has.
    LeaveConsole,
    /// Joining the console of the host.
    JoinConsole,
    /// Opening the three standard streams there.
    OpenStreams,
    /// Anything else.
    Other,
}
