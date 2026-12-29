//! The [`SnapshotPart`] type.

use std::fmt;

/// A part of the data of a snapshot, as errors name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnapshotPart {
    /// The addresses of the objects.
    Addresses,
    /// The types of the objects.
    Types,
    /// The sizes of the objects.
    Sizes,
    /// The list of the sizes that need more than 32 bits.
    LargeSizes,
    /// The bytes of all objects together.
    Bytes,
    /// The references, forwards or backwards, or other numbers in groups.
    References,
    /// The roots.
    Roots,
    /// The tree of dominators.
    Dominators,
    /// The retained sizes.
    RetainedSizes,
    /// The distances of the objects from the roots.
    RootDistances,
    /// What has survived the collections between two snapshots.
    Survivors,
    /// The bytes of the objects with their values.
    Contents,
    /// The places of the fields in the objects of each type.
    Layouts,
}

impl fmt::Display for SnapshotPart {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Addresses => "addresses",
            Self::Types => "types",
            Self::Sizes => "sizes",
            Self::LargeSizes => "large sizes",
            Self::Bytes => "bytes of all objects",
            Self::References => "references",
            Self::Roots => "roots",
            Self::Dominators => "dominators",
            Self::RetainedSizes => "retained sizes",
            Self::RootDistances => "distances from the roots",
            Self::Survivors => "survivors of the collections",
            Self::Contents => "bytes of the contents",
            Self::Layouts => "layouts of the types",
        })
    }
}
