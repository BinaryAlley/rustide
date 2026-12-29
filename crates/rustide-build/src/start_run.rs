//! The [`StartRun`] type.

/// The starts that one command has asked for, a single one or those of a launch profile, while they go on.
#[derive(Debug, Default)]
pub(crate) struct StartRun {
    /// The numbers of the starts of a launch profile, until the status bar has said how they went; empty otherwise (REFS-064).
    pub(crate) of_profile: Vec<u64>,
    /// The numbers of those that are debugged together, as far as nothing was known against them before the build (DEBUGRUN-159).
    pub(crate) debugged: Vec<u64>,
    /// How often debugging had been stopped when the first of them could be started; `None` until then. Once it was stopped more often, those that wait are
    /// not started (DEBUGRUN-159).
    pub(crate) stop_count: Option<u64>,
    /// The start that could not be started and has kept the others from being debugged.
    pub(crate) failed: Option<u64>,
    /// Whether programs that were debugged already were ended because of it.
    pub(crate) has_ended_others: bool,
}
