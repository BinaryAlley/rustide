//! Works out from plain arrays what fills the memory of a program and what holds it: types, dominators, retained sizes, paths to the roots and comparisons.

mod analysis_progress;
mod dominator_search;
mod dominator_tree;
mod error;
#[cfg(any(test, feature = "fixtures"))]
#[path = "../tests/fixtures/fixtures.rs"]
pub mod fixtures;
mod generation_fill;
mod heap_objects;
mod heap_roots;
mod heap_stretches;
mod holding_paths;
mod memory_room;
mod merge_sort;
mod number_groups;
mod numbers;
mod object_addresses;
mod object_bits;
mod object_column;
mod object_number;
mod object_numbering;
mod object_set;
mod object_sizes;
mod root_distances;
mod root_kind;
mod root_paths;
mod search_order;
mod snapshot_part;
mod type_comparison;
mod type_number;
mod type_total;
mod way_search;

pub use analysis_progress::AnalysisProgress;
pub use dominator_tree::{DirectDominator, DominatorTree, DominatorTreeBuffer};
pub use error::HeapSnapshotError;
pub use generation_fill::{FillSlice, GenerationFill};
pub use heap_objects::{HeapObjects, HeapObjectsBuffer, MAXIMUM_OBJECT_COUNT, MAXIMUM_TYPE_COUNT};
pub use heap_roots::{HeapRoot, HeapRoots};
pub use heap_stretches::{HeapGeneration, HeapStretch, HeapStretches};
pub use holding_paths::HoldingPaths;
pub use memory_room::{push_into, room_for};
pub use number_groups::{MAXIMUM_REFERENCE_COUNT, NumberGroups, NumberGroupsBuffer};
pub use object_addresses::ObjectAddresses;
pub use object_bits::ObjectBits;
pub use object_column::{ObjectColumn, SortDirection};
pub use object_number::ObjectNumber;
pub use object_numbering::{ArrivedReferences, ObjectNumbering, ResolvedReferences};
pub use object_set::ObjectSet;
pub use object_sizes::{MAXIMUM_TOTAL_SIZE, ObjectSizes, ObjectSizesBuffer};
pub use root_distances::RootDistances;
pub use root_kind::RootKind;
pub use root_paths::RootPaths;
pub use snapshot_part::SnapshotPart;
pub use type_comparison::TypeComparison;
pub use type_number::TypeNumber;
pub use type_total::TypeTotal;
