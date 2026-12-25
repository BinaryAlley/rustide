//! The function [`drop_in_background`].

use std::thread;

/// Drops `value`, which can have some gigabytes, on a thread of its own, because giving so much memory back takes a while.
pub(crate) fn drop_in_background<Value: Send + 'static>(value: Value) {
    if let Err(error) = thread::Builder::new().name("memory release".to_owned()).spawn(move || drop(value)) {
        // The value was dropped here with the closure.
        tracing::debug!(%error, "there is no thread to release memory on");
    }
}
