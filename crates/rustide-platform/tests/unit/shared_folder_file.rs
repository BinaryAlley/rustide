//! Unit tests for [`can_be_file_in_shared_folder`]. They look at names only, of computers that cannot exist; no path is opened.

use std::path::Path;

use crate::shared_folder_file::can_be_file_in_shared_folder;

/// Covers TESTEXP-027 and DEBUGRUN-081: a file below the folder on the other computer is taken in every spelling of a server, and nothing else is: no other
/// folder of that computer, no other computer, no device, no pipe and no name that Windows keeps.
#[cfg(windows)]
#[test]
fn can_be_file_in_shared_folder_when_the_folder_is_on_another_computer_should_take_the_files_below_it_only() {
    let folder = Path::new(r"\\server.invalid\work\Shop");
    let inside = [
        r"\\server.invalid\work\Shop\Cart.cs",
        r"\\SERVER.invalid\Work\shop\Tests\Cart.cs",
        "//server.invalid/work/Shop/Cart.cs",
        r"\\?\UNC\server.invalid\work\Shop\Cart.cs",
        r"\\server.invalid\work\Shop\.\Tests\..\Cart.cs",
        r"\\server.invalid\work\Other\..\Shop\Cart.cs",
    ];
    let outside = [
        "",
        "Cart.cs",
        r"C:\work\Shop\Cart.cs",
        r"\\server.invalid\work\Shop",
        r"\\server.invalid\work\Shop\Tests\..",
        r"\\server.invalid\work\Shopping\Cart.cs",
        r"\\server.invalid\work\Shop\..\Other\Cart.cs",
        r"\\server.invalid\work\Shop\.. \Other\Cart.cs",
        r"\\?\UNC\server.invalid\work\Shop\a/../../Other\Cart.cs",
        r"\\server.invalid\other\Shop\Cart.cs",
        r"\\other.invalid\work\Shop\Cart.cs",
        r"\\.\UNC\server.invalid\work\Shop\Cart.cs",
        "//?/UNC/server.invalid/work/Shop/Cart.cs",
        r"\??\UNC\server.invalid\work\Shop\Cart.cs",
        r"\\server.invalid\pipe\Shop\Cart.cs",
        r"\\.\pipe\Shop",
        r"\\server.invalid\work\Shop\NUL.cs",
        r"\\server.invalid\work\Shop\COM1\Cart.cs",
        r"\\server.invalid\work\Shop\NUL\..\Cart.cs",
        r"\\server.invalid\work\Shop\Cart.cs:hidden",
    ];

    for (path, expected) in inside.map(|path| (path, true)).into_iter().chain(outside.map(|path| (path, false))) {
        // Act
        let can_be = can_be_file_in_shared_folder(Path::new(path), folder);

        // Assert
        assert_eq!(can_be, expected, "{path}");
    }
}

/// Covers TESTEXP-027 and DEBUGRUN-081: a folder on this computer, and what is no shared folder at all, lets no path in, not even one below it.
#[test]
fn can_be_file_in_shared_folder_when_the_folder_is_no_shared_one_should_take_nothing() {
    let cases = [
        (r"C:\Shop\Cart.cs", r"C:\Shop"),
        (r"\\server.invalid\work\Cart.cs", r"C:\Shop"),
        (r"\\server.invalid\pipe\Shop\Cart.cs", r"\\server.invalid\pipe\Shop"),
        (r"\\.\pipe\Shop\Cart.cs", r"\\.\pipe\Shop"),
        ("/shop/Cart.cs", "/shop"),
        ("//server.invalid/work/Cart.cs", "/"),
        ("Cart.cs", ""),
    ];

    for (path, folder) in cases {
        // Act
        let can_be = can_be_file_in_shared_folder(Path::new(path), Path::new(folder));

        // Assert
        assert!(!can_be, "{path} in {folder}");
    }
}
