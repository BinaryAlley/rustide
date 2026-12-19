//! Unit tests for the forms of paths that name a device, which no well-behaved project uses.

use std::path::Path;

use super::is_on_another_computer;

/// Covers FINDFILES-018: what could lead to a server counts as leading to one.
#[test]
fn is_on_another_computer_when_the_path_names_a_device_should_assume_another_computer() {
    let cases = [
        (r"\\.\UNC\server\share\Cart.cs", true),
        (r"\\.\pipe\name", true),
        (r"\\?\GLOBALROOT\Device\Mup\server\share\Cart.cs", true),
        (r"\??\UNC\server\share\Cart.cs", true),
        (r"\\server", true),
        (r"\Shop\Cart.cs", false),
        ("", false),
    ];

    for (path, expected) in cases {
        // Act
        let is_elsewhere = is_on_another_computer(Path::new(path), Path::new(r"C:\Shop"));

        // Assert
        assert_eq!(is_elsewhere, cfg!(windows) && expected, "{path}");
    }
}
