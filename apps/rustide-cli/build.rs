//! Embeds the program icon (MAINWIN-037) in the command-line app's Windows executable; the work is shared with the other app's build script.

#[path = "../../build/windows_icon_resource.rs"]
mod windows_icon_resource;

/// Embeds the program icon when building for Windows.
fn main() -> anyhow::Result<()> {
    windows_icon_resource::embed_program_icon()
}
