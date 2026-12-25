//! The [`UntoldOperations`] type.

use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use crate::work_tree_before::WorkTreeBefore;

/// The operations that can have changed files of the working folder and of whose files the language host was not told yet (DIAG-016). It is told once the
/// repository has been read again after the operation.
#[derive(Debug, Default)]
pub(crate) struct UntoldOperations {
    /// The operations, by their numbers.
    operations: BTreeMap<u64, UntoldOperation>,
}

/// An operation of whose files the language host was not told yet.
#[derive(Debug, Clone)]
pub(crate) struct UntoldOperation {
    /// Its number.
    pub(crate) number: u64,
    /// The working folder right before it.
    pub(crate) before: Arc<WorkTreeBefore>,
    /// The files that the language host was told of since the operation was started. It can have read them in between, so it has to hear of them once more
    /// even when they are again as they were before.
    pub(crate) told_since: Vec<Arc<[PathBuf]>>,
    /// Whether it has ended.
    has_ended: bool,
}

impl UntoldOperations {
    /// Notes that the operation `number` is started, with the working folder as it is `before` it.
    pub(crate) fn start(&mut self, number: u64, before: WorkTreeBefore) {
        self.operations.insert(number, UntoldOperation { number, before: Arc::new(before), told_since: Vec::new(), has_ended: false });
    }

    /// Notes that the operation `number` has ended.
    pub(crate) fn end(&mut self, number: u64) {
        if let Some(operation) = self.operations.get_mut(&number) {
            operation.has_ended = true;
        }
    }

    /// Returns the operations that have ended.
    pub(crate) fn ended(&self) -> Vec<UntoldOperation> {
        self.operations.values().filter(|operation| operation.has_ended).cloned().collect()
    }

    /// Takes the operations `numbers` out, of whose files `paths` the language host was told, and returns them.
    pub(crate) fn take_told(&mut self, numbers: &[u64], paths: &Arc<[PathBuf]>) -> Vec<UntoldOperation> {
        let told = numbers.iter().filter_map(|number| self.operations.remove(number)).collect();
        if !paths.is_empty() {
            for operation in self.operations.values_mut() {
                operation.told_since.push(Arc::clone(paths));
            }
        }
        told
    }

    /// Takes the operations out that have ended and of whose files nobody has to be told, because no solution is open, and returns them.
    pub(crate) fn take_ended(&mut self) -> Vec<UntoldOperation> {
        let numbers: Vec<u64> = self.ended().iter().map(|operation| operation.number).collect();
        self.take_told(&numbers, &Arc::from([]))
    }
}

#[cfg(test)]
#[path = "../tests/unit/untold_operations.rs"]
mod tests;
