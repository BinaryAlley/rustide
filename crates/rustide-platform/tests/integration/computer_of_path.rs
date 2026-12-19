//! Integration tests for [`rustide_platform::is_on_another_computer`]. They compare names only; no path is opened.

use std::path::Path;

use rustide_platform::is_on_another_computer;

/// Covers FINDFILES-018. Only Windows has paths that name a computer.
#[test]
fn is_on_another_computer_when_called_should_compare_the_computers_that_the_paths_name() {
    // Arrange
    let local = r"C:\Shop";
    let cases = [
        ("the same drive", r"C:\Shop\App\Cart.cs", local, false),
        ("another drive", r"D:\Shared\Cart.cs", local, false),
        ("a relative path", r"App\Cart.cs", local, false),
        ("a long path of this computer", r"\\?\C:\Shop\App\Cart.cs", local, false),
        ("a server", r"\\server\share\Cart.cs", local, true),
        ("a server with the other slashes", "//server/share/Cart.cs", local, true),
        ("a long path of a server", r"\\?\UNC\server\share\Cart.cs", local, true),
        ("a server given by its address", r"\\127.0.0.1\share\Cart.cs", local, true),
        ("the server of the solution", r"\\server\share\Shop\Cart.cs", r"\\server\share\Shop", false),
        ("another share of that server", r"\\SERVER\other\Cart.cs", r"\\server\share\Shop", false),
        ("that server as a long path", r"\\?\UNC\server\share\Cart.cs", r"\\server\share\Shop", false),
        ("another server", r"\\server2\share\Cart.cs", r"\\server\share\Shop", true),
        ("a drive of this computer, from a server", r"C:\Shared\Cart.cs", r"\\server\share\Shop", false),
    ];

    for (case, path, home, expected) in cases {
        // Act
        let is_elsewhere = is_on_another_computer(Path::new(path), Path::new(home));

        // Assert
        assert_eq!(is_elsewhere, cfg!(windows) && expected, "{case}: {path} from {home}");
    }
}
