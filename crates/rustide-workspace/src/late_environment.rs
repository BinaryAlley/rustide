//! The [`LateEnvironment`] type.

use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

/// Environment variables of a program that become known only while its debugger is being started: whoever starts the debugger puts them there before that is
/// done, on whatever thread, and the program gets them when it is handed over ([`DebugSession::set_late_environment`](crate::DebugSession)).
pub type LateEnvironment = Arc<OnceLock<BTreeMap<String, String>>>;
