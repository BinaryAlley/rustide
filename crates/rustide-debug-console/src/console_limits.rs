//! The version of the messages, and how much of them Rustide takes (DEBUGRUN-147, DEBUGRUN-148).

/// The version of the messages, which the greeting and the welcome name.
pub const CONSOLE_PROTOCOL_VERSION: u32 = 1;

/// The longest greeting, in bytes without its line feed.
pub const MAXIMUM_GREETING_LENGTH: usize = 1_024;

/// The longest message after the greeting, in bytes without its line feed.
pub const MAXIMUM_MESSAGE_LENGTH: usize = 2 * 1_024 * 1_024;

/// How many lines of a screen are kept, the last ones.
pub const MAXIMUM_SCREEN_LINES: usize = 300;

/// How many characters of a line of a screen are kept, the first ones.
pub const MAXIMUM_SCREEN_LINE_LENGTH: usize = 1_000;
