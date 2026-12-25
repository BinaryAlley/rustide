//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod local_server;
mod recycle_bin;
mod whole_file;

pub use local_server::LocalServer;
pub use recycle_bin::recycle_bin_in;
#[cfg(target_os = "linux")]
pub use recycle_bin::recycle_bin_on_drives;
pub use whole_file::{HeldSave, SaveStep, start_whole_file, start_whole_file_through};
