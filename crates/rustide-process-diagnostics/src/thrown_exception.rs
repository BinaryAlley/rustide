//! The [`ThrownException`] type.

use std::time::Duration;

/// An exception that the program has thrown, whether or not it handles it. Its texts are what the program says, so they can hold what is private.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThrownException {
    /// The session time at which it was thrown.
    pub time: Duration,
    /// The number that the operating system gives to the thread that has thrown it.
    pub thread_id: u64,
    /// The full name of its type, such as `System.FormatException`; of a very long one only the beginning.
    pub type_name: String,
    /// Its message; of a very long one only the beginning.
    pub message: String,
}
