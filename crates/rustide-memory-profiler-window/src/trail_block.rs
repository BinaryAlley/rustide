//! The [`TrailBlock`] and [`Subject`] types.

use std::{collections::BTreeMap, mem};

use gpui::App;
use rustide_heap_snapshot::{ObjectNumber, TypeNumber, TypeTotal};
use rustide_user_interface::group_digits;
use rustide_workspace::{HeapSet, MemorySnapshotId};

use crate::{
    profiler_view::ProfilerView, shown_examples::ShownExamples, shown_object::ShownObject, shown_overview::ShownOverview, shown_table::ShownTable,
    table_kind::TableKind,
};

/// What a document looks at.
#[derive(Debug, Clone)]
pub(crate) enum Subject {
    /// The running programs, before there is a session.
    Programs,
    /// Two snapshots, the older one first.
    Comparison([MemorySnapshotId; 2]),
    /// Objects of a snapshot. The set of all of them is the snapshot itself.
    Set {
        /// The snapshot.
        snapshot: MemorySnapshotId,
        /// The objects.
        set: HeapSet,
        /// Their type, when they are those of a type.
        kind: Option<TypeNumber>,
    },
    /// One object of a snapshot.
    Object {
        /// The snapshot.
        snapshot: MemorySnapshotId,
        /// The object.
        object: ObjectNumber,
    },
}

/// A block of the trail: a subject with how the user came to it and all that is shown of it, as the user left it (MEMPROF-060).
#[derive(Debug)]
pub(crate) struct TrailBlock {
    /// What it is about.
    pub(crate) subject: Subject,
    /// How the user came to it, or nothing for what has a name of its own, which can change.
    pub(crate) text: String,
    /// How many objects it has, and how large they are.
    pub(crate) total: Option<TypeTotal>,
    /// The view that was shown last.
    pub(crate) view: ProfilerView,
    /// The tables that were opened.
    pub(crate) tables: BTreeMap<TableKind, ShownTable>,
    /// What holds the object, when it is one.
    pub(crate) object: Option<ShownObject>,
    /// The first view of a snapshot.
    pub(crate) overview: Option<ShownOverview>,
    /// Two paths of the selected group of similar objects.
    pub(crate) examples: Option<ShownExamples>,
}

impl Subject {
    /// Returns the snapshot that it is in, when that is one.
    pub(crate) const fn snapshot(&self) -> Option<MemorySnapshotId> {
        match self {
            Self::Programs | Self::Comparison(_) => None,
            Self::Set { snapshot, .. } | Self::Object { snapshot, .. } => Some(*snapshot),
        }
    }

    /// Returns whether it is a whole snapshot.
    pub(crate) const fn is_snapshot(&self) -> bool {
        matches!(self, Self::Set { set, .. } if set.is_all())
    }

    /// Returns the views that are built for it, in the order of their buttons (MEMPROF-064, MEMPROF-065, MEMPROF-080).
    pub(crate) const fn views(&self) -> &'static [ProfilerView] {
        match self {
            Self::Programs => &[ProfilerView::Table(TableKind::Programs)],
            Self::Comparison(_) => &[ProfilerView::Table(TableKind::Comparison)],
            Self::Set { set, .. } if set.is_all() => &[
                ProfilerView::Overview,
                ProfilerView::Table(TableKind::Types),
                ProfilerView::Table(TableKind::Dominators),
                ProfilerView::Table(TableKind::Similar),
                ProfilerView::Table(TableKind::Objects),
                ProfilerView::Table(TableKind::Generations),
            ],
            // A list with the only type would say nothing.
            Self::Set { kind: Some(_), .. } => &[
                ProfilerView::Table(TableKind::Dominators),
                ProfilerView::Table(TableKind::Similar),
                ProfilerView::Table(TableKind::Objects),
                ProfilerView::Table(TableKind::Generations),
            ],
            Self::Set { kind: None, .. } => &[
                ProfilerView::Table(TableKind::Types),
                ProfilerView::Table(TableKind::Dominators),
                ProfilerView::Table(TableKind::Similar),
                ProfilerView::Table(TableKind::Objects),
                ProfilerView::Table(TableKind::Generations),
            ],
            Self::Object { .. } => &[
                ProfilerView::WhatHoldsIt,
                ProfilerView::Table(TableKind::RefersTo),
                ProfilerView::Table(TableKind::ReferredToBy),
                ProfilerView::Table(TableKind::PathSteps),
                ProfilerView::Table(TableKind::MergedPaths),
            ],
        }
    }
}

impl TrailBlock {
    /// Creates the block of `subject`, to which the user came as `text` says, with nothing worked out.
    pub(crate) const fn new(subject: Subject, text: String, total: Option<TypeTotal>, view: ProfilerView) -> Self {
        Self { subject, text, total, view, tables: BTreeMap::new(), object: None, overview: None, examples: None }
    }

    /// Returns the line with the number of its objects and their size; for one object that is what it retains.
    pub(crate) fn size_text(&self) -> Option<String> {
        if let Some(object) = &self.object {
            let retained = object.heap().retained_size_of(object.object())?;
            return Some(format!("{} bytes retained", group_digits(&retained.to_string())));
        }
        let total = self.total?;
        let objects = if total.object_count == 1 { "object" } else { "objects" };
        Some(format!("{} {objects}, {} bytes", group_digits(&total.object_count.to_string()), group_digits(&total.bytes.to_string())))
    }

    /// Lets go of all rows and ends the work on it while the block is not in the trail.
    pub(crate) fn forget_rows(&mut self, app: &mut App) {
        for table in self.tables.values_mut() {
            table.forget_rows(app);
        }
        if let Some(object) = &mut self.object {
            object.rest();
        }
        if let Some(overview) = &mut self.overview {
            overview.rest();
        }
        self.examples = None;
    }

    /// Lets go of all tables off the UI thread.
    pub(crate) fn release(mut self, app: &mut App) {
        for table in mem::take(&mut self.tables).into_values() {
            table.release(app);
        }
    }
}
