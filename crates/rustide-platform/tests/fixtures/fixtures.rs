//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

#[cfg(windows)]
mod hidden_console;
mod local_server;
#[cfg(windows)]
mod pipe_rights;
mod recycle_bin;
mod whole_file;

#[cfg(windows)]
pub use hidden_console::HiddenConsole;
pub use local_server::LocalServer;
#[cfg(windows)]
pub use pipe_rights::pipe_rights;
pub use recycle_bin::{recycle_bin_in, recycle_bin_that_only_says_so};
#[cfg(target_os = "linux")]
pub use recycle_bin::recycle_bin_on_drives;
pub use whole_file::{HeldSave, SaveStep, start_whole_file, start_whole_file_through};
