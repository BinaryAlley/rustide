//! Integration tests for [`program_window_options`] and [`ProgramIcon`]: what every window of Rustide tells the desktop about the program it belongs to.

use std::{fs, path::Path};

use gpui::{TestAppContext, WindowOptions};
use image::{Rgba, RgbaImage};
use rustide_user_interface::{ProgramIcon, program_window_options};

/// The icon's file, in the assets folder.
const ICON_FILE: &str = "icons/application/rustide-256.png";

/// Returns an image of another color in each corner, half transparent in one, so that no swapped color, side or transparency goes unseen.
fn drawn_icon() -> RgbaImage {
    RgbaImage::from_fn(256, 256, |x, y| match (x < 128, y < 128) {
        (true, true) => Rgba([200, 30, 10, 255]),
        (false, true) => Rgba([20, 180, 40, 255]),
        (true, false) => Rgba([5, 60, 220, 128]),
        (false, false) => Rgba([0, 0, 0, 0]),
    })
}

/// Writes `content` as the icon's file of the assets folder `assets`.
fn write_icon(assets: &Path, content: &[u8]) -> anyhow::Result<()> {
    let file = assets.join(ICON_FILE);
    fs::create_dir_all(file.parent().unwrap_or(assets))?;
    Ok(fs::write(file, content)?)
}

/// Returns `image` as the content of a PNG file.
fn encoded(image: &RgbaImage, folder: &Path) -> anyhow::Result<Vec<u8>> {
    let file = folder.join("encoded.png");
    image.save(&file)?;
    Ok(fs::read(file)?)
}

/// Covers MAINWIN-050: the desktop finds the entry of the application menu, and its icon, by this name.
#[gpui::test]
fn program_window_options_when_there_is_no_icon_should_name_the_program_and_change_nothing_else(context: &mut TestAppContext) {
    // Act
    let options = context.update(|app| program_window_options(app));

    // Assert
    assert_eq!(options.app_id.as_deref(), Some("rustide"));
    let others = WindowOptions { app_id: None, ..options };
    assert_eq!(format!("{others:?}"), format!("{:?}", WindowOptions::default()));
}

/// Covers MAINWIN-050: on X11 the windows bring the icon with them, each the same one.
#[gpui::test]
fn program_window_options_when_the_icon_was_read_should_bring_it_with_every_window(context: &mut TestAppContext) {
    // Arrange
    let assets = tempfile::tempdir().expect("a temporary folder can be made");
    let whole = encoded(&drawn_icon(), assets.path()).expect("the icon can be encoded");
    write_icon(assets.path(), &whole).expect("the icon can be written");

    // Act
    context.update(|app| app.set_global(ProgramIcon::read(assets.path())));
    drop(assets);
    let windows = [(); 2].map(|()| context.update(|app| program_window_options(app)));

    // Assert
    for options in windows {
        assert_eq!(options.app_id.as_deref(), Some("rustide"));
        let icon = options.icon.expect("the window has an icon");
        assert!(*icon == drawn_icon(), "the icon has other pixels than its file, or another size: {:?}", icon.dimensions());
    }
}

/// Covers MAINWIN-050 for an icon that cannot be read: the program is named all the same.
#[gpui::test]
fn read_when_the_file_is_missing_or_damaged_should_have_no_icon_and_still_name_the_program(context: &mut TestAppContext) {
    let assets = tempfile::tempdir().expect("a temporary folder can be made");
    let whole = encoded(&drawn_icon(), assets.path()).expect("the icon can be encoded");
    let cut_off = whole.get(..whole.len() / 2).expect("the content has a first half");
    for (name, damaged) in [("missing", None), ("empty", Some(&[][..])), ("text", Some(&b"not an image"[..])), ("cut off", Some(cut_off))] {
        // Arrange
        if let Some(bytes) = damaged {
            write_icon(assets.path(), bytes).expect("the file can be written");
        }

        // Act
        let icon = ProgramIcon::read(assets.path());

        // Assert
        assert!(icon.0.is_none(), "{name}");
        context.update(|app| app.set_global(icon));
        let options = context.update(|app| program_window_options(app));
        assert_eq!(options.app_id.as_deref(), Some("rustide"), "{name}");
        assert!(options.icon.is_none(), "{name}");
    }
}
