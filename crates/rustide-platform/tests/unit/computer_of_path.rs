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

/// Covers FINDFILES-018 and DEBUGRUN-081: a server is recognized in every spelling, with mixed slashes and with small letters, also from a solution that is on
/// a server and spelled in the same way.
#[test]
fn is_on_another_computer_when_a_server_is_spelled_in_another_way_should_recognize_it() {
    let local = r"C:\Shop";
    let cases = [
        (r"\/server\share/Cart.cs", local),
        (r"/\server/share\Cart.cs", local),
        (r"\\?\unc\server\share\Cart.cs", local),
        (r"\\.\unc\server\share\Cart.cs", local),
        ("//./UNC/server/share/Cart.cs", local),
        (r"\??\unc\server\share\Cart.cs", local),
        ("/??/UNC/server/share/Cart.cs", local),
        ("//?/UNC/server/share/Cart.cs", local),
        ("//?/UNC/server2/share/Cart.cs", "//?/UNC/server/share"),
        (r"\\.\UNC\server2\share\Cart.cs", r"\\.\UNC\server\share"),
    ];

    for (path, home) in cases {
        // Act
        let is_elsewhere = is_on_another_computer(Path::new(path), Path::new(home));

        // Assert
        assert_eq!(is_elsewhere, cfg!(windows), "{path} from {home}");
    }
}
