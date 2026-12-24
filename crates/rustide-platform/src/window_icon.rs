//! Where the system takes the icon of a window from.

/// Returns whether the windows of a program have to bring its icon with them, as those on X11 do. Elsewhere it is in the program or in the entry of the
/// application menu.
pub const fn windows_bring_an_icon() -> bool {
    cfg!(target_os = "linux")
}
