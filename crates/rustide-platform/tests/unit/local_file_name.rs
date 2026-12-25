//! Unit tests for [`can_be_local_file`], [`has_ordinary_file_name`] and [`is_device_name`]. They look at names only; no path is opened.

use std::path::Path;

use crate::local_file_name::{can_be_local_file, has_ordinary_file_name, is_device_name};

/// Covers FILEOP-075 and DEBUGRUN-081: the names that Windows keeps for devices, in any letter case and with any extension, and nothing that only begins like
/// one.
#[test]
fn is_device_name_when_called_should_know_the_names_that_windows_keeps() {
    let kept = ["CON", "con", "Prn.cs", "AUX", "NUL", "NUL.tar.gz", "nul .cs", "COM1", "lpt9.cs", "COM¹", "CONIN$", "conout$"];
    let free = ["", "Console.cs", "COM", "COM10", "Null.cs", "My.CON", "Icon.cs"];

    for (name, expected) in kept.map(|name| (name, true)).into_iter().chain(free.map(|name| (name, false))) {
        // Act
        let is_device = is_device_name(name);

        // Assert
        assert_eq!(is_device, expected, "{name}");
    }
}

/// Covers DEBUGRUN-081: only an absolute path on this computer that names no device can be that of an ordinary file.
#[cfg(windows)]
#[test]
fn can_be_local_file_when_called_should_take_ordinary_paths_of_this_computer_only() {
    let ordinary = [r"C:\Shop\Cart.cs", "C:/Shop/Cart.cs", r"\\?\C:\Shop\Cart.cs", r"C:\Shop\.\Cart.cs", r"C:\Shop\Console.cs"];
    let others = [
        "",
        "Cart.cs",
        r"\Shop\Cart.cs",
        "C:Cart.cs",
        r"\\server\share\Cart.cs",
        "//server/share/Cart.cs",
        r"\/server\share/Cart.cs",
        r"\\?\UNC\server\share\Cart.cs",
        r"\\?\unc\server\share\Cart.cs",
        r"\\.\UNC\server\share\Cart.cs",
        r"\??\UNC\server\share\Cart.cs",
        r"\??\C:\Shop\Cart.cs",
        r"\\.\C:\Shop\Cart.cs",
        r"\\.\pipe\name",
        "file:///C:/Shop/Cart.cs",
        r"C:\Shop\NUL",
        r"C:\Shop\con.cs",
        r"C:\aux\Cart.cs",
        r"C:\Shop\Cart.cs:hidden",
    ];

    for (path, expected) in ordinary.map(|path| (path, true)).into_iter().chain(others.map(|path| (path, false))) {
        // Act
        let can_be = can_be_local_file(Path::new(path));

        // Assert
        assert_eq!(can_be, expected, "{path}");
    }
}

/// Covers DEBUGRUN-081: elsewhere than on Windows no name is kept for a device, and a path that begins as that of a server does is not taken either.
#[cfg(not(windows))]
#[test]
fn can_be_local_file_when_called_should_take_absolute_paths_only() {
    let cases =
        [("/shop/Cart.cs", true), ("/shop/aux.cs", true), ("", false), ("Cart.cs", false), ("//server/share/Cart.cs", false), ("file:///shop/Cart.cs", false)];

    for (path, expected) in cases {
        // Act
        let can_be = can_be_local_file(Path::new(path));

        // Assert
        assert_eq!(can_be, expected, "{path}");
    }
}

/// Covers FILECMD-052: only Windows keeps names for devices and parts of files. What stands before the last name does not count, nor where the path is.
#[test]
fn has_ordinary_file_name_when_called_should_refuse_devices_and_parts_of_files_on_windows_only() {
    let everywhere = [("shop/new.txt", true), ("//server/share/new.txt", true), ("shop/Console.cs", true), ("", false), ("/", false), ("shop/..", false)];
    let kept_by_windows = ["shop/NUL", "shop/nul.txt", "shop/com1", "shop/new.txt:hidden", "shop/new.txt::$DATA"].map(|path| (path, !cfg!(windows)));

    for (path, expected) in everywhere.into_iter().chain(kept_by_windows) {
        // Act
        let is_ordinary = has_ordinary_file_name(Path::new(path));

        // Assert
        assert_eq!(is_ordinary, expected, "{path}");
    }
}

/// Covers TESTEXP-027: a path that is longer than any system takes is not looked at any further.
#[test]
fn can_be_local_file_when_the_path_is_longer_than_any_system_takes_should_refuse_it() {
    let root = if cfg!(windows) { r"C:\" } else { "/" };
    for (length, expected) in [(1_000, true), (200_000, false)] {
        // Act
        let can_be = can_be_local_file(Path::new(&format!("{root}{}", "a".repeat(length))));

        // Assert
        assert_eq!(can_be, expected, "{length} characters");
    }
}
