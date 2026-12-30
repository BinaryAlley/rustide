//! Fixtures for this crate's types, for this crate's tests and, through the `fixtures` feature, other crates' tests.

mod agent_settings;
mod column_drags;
mod fake_change_mark_provider;
mod fake_expression_reader;
mod fake_file_clipboard;
mod other_threads;

pub use agent_settings::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp, with_mcp_on};
pub use column_drags::{drag_column_line, drag_heading_before};
pub use fake_change_mark_provider::FakeChangeMarkProvider;
pub use fake_expression_reader::FakeExpressionReader;
pub use fake_file_clipboard::FakeFileClipboard;
pub use other_threads::expect_other_threads;
