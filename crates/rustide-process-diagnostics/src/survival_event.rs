//! The [`SurvivalEvent`] type.

use crate::{SurvivalError, SurvivedCollection};

/// Something that a [`SurvivalWatch`](crate::SurvivalWatch) tells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SurvivalEvent {
    /// The runtime tells of every collection that begins from now on.
    Listening,
    /// A collection was told completely.
    Collected(SurvivedCollection),
    /// Nothing more follows, because of this. What was told before is right.
    Ended(SurvivalError),
}
