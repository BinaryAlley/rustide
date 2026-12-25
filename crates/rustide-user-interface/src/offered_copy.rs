//! The [`OfferedCopy`] and [`CopyRemark`] types.

use std::time::SystemTime;

use gpui::SharedString;
use rustide_platform::PathDestination;
use rustide_workspace::{CopiedDocument, CopyCondition, CopyDiskState, LeftCopy, LeftCopyId};

use crate::asked_question::on_one_line;

/// What the list says about a copy when it has no name that can be read.
const NO_NAME: &str = "unknown";

/// A copy that a Rustide left behind which did not end normally, as the user is asked about it (RECOVER-041).
#[derive(Debug, Clone)]
pub(crate) struct OfferedCopy {
    /// Which one it is.
    pub(crate) id: LeftCopyId,
    /// What it is a copy of, or `None` when that cannot be read.
    pub(crate) document: Option<CopiedDocument>,
    /// Where the path of the file leads, which decides whether agents are told of it. It is looked up in the background.
    pub(crate) destination: Option<PathDestination>,
    /// When it was written, or `None` when that cannot be read.
    pub(crate) written_at: Option<SystemTime>,
    /// What there is to say about it.
    pub(crate) remark: CopyRemark,
    /// Whether the user has decided against it (RECOVER-043).
    pub(crate) is_declined: bool,
}

/// What the list says about a copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CopyRemark {
    /// The file is as it was, or the document never had one.
    Nothing,
    /// The file has changed since.
    Changed,
    /// The file is gone.
    Missing,
    /// The file is there and cannot be read.
    UnreadableFile,
    /// The copy is damaged.
    Damaged,
    /// The copy is from a Rustide that is newer than this one.
    Newer,
    /// The copy cannot be read at the moment.
    UnreadableCopy,
}

impl OfferedCopy {
    /// Describes `copy`, whose file is as `disk_state` says, or which has none. This asks the disk where the path leads.
    pub(crate) fn of(copy: &LeftCopy, disk_state: Option<CopyDiskState>) -> Self {
        let document = copy.document().cloned();
        let destination = document.as_ref().and_then(|copied| copied.path.as_deref()).map(PathDestination::of);
        let remark = match (copy.condition(), disk_state) {
            (CopyCondition::Damaged { .. }, _) => CopyRemark::Damaged,
            (CopyCondition::Newer, _) => CopyRemark::Newer,
            (CopyCondition::Unreadable { .. }, _) => CopyRemark::UnreadableCopy,
            (CopyCondition::Whole, Some(CopyDiskState::Changed)) => CopyRemark::Changed,
            (CopyCondition::Whole, Some(CopyDiskState::Missing)) => CopyRemark::Missing,
            (CopyCondition::Whole, Some(CopyDiskState::Unreadable { .. })) => CopyRemark::UnreadableFile,
            (CopyCondition::Whole, Some(CopyDiskState::Unchanged | CopyDiskState::SameAsCopy) | None) => CopyRemark::Nothing,
        };
        Self { id: copy.id(), document, destination, written_at: copy.written_at(), remark, is_declined: copy.declined_at().is_some() }
    }

    /// Returns whether the user can have it back.
    pub(crate) const fn can_be_recovered(&self) -> bool {
        self.document.is_some() && self.remark.can_be_recovered()
    }

    /// Returns the name of the document, without characters that disguise it (QUESTION-068).
    pub(crate) fn name(&self) -> SharedString {
        self.document.as_ref().map_or_else(|| NO_NAME.into(), |document| on_one_line(&document.name.clone().into()))
    }

    /// Returns the folder of its file, or that it was never saved.
    pub(crate) fn folder(&self) -> SharedString {
        let Some(document) = &self.document else { return "".into() };
        let folder = document.path.as_deref().map(|path| path.parent().unwrap_or(path).display().to_string());
        folder.map_or_else(|| "never saved".into(), |shown| on_one_line(&shown.into()))
    }
}

impl CopyRemark {
    /// Returns what the list says.
    pub(crate) const fn text(self) -> &'static str {
        match self {
            Self::Nothing => "",
            Self::Changed => "changed on disk since",
            Self::Missing => "no longer on disk",
            Self::UnreadableFile => "cannot be read on disk",
            Self::Damaged => "damaged",
            Self::Newer => "from a newer Rustide",
            Self::UnreadableCopy => "cannot be read",
        }
    }

    /// Returns whether a copy about which this is said is good.
    const fn can_be_recovered(self) -> bool {
        match self {
            Self::Nothing | Self::Changed | Self::Missing | Self::UnreadableFile => true,
            Self::Damaged | Self::Newer | Self::UnreadableCopy => false,
        }
    }
}
