//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod heap_graph;
mod object_contents;

#[cfg(test)]
pub(crate) use heap_graph::small_heap_graphs;
pub use heap_graph::{AnalyzedHeap, HeapGraph, HeapGraphFixture, HeapGraphOverrides};
pub use object_contents::{ContentsFixture, ContentsOfHeap, ContentsOverrides, NODE_TYPE, TEXT_TYPE, layouts, text_bytes};
