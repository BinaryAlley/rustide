//! Hostile-input tests for [`can_be_local_file`] and [`can_be_file_in_shared_folder`]: paths that another program names to lead somewhere else than their
//! names seem to say (TESTEXP-027, DEBUGRUN-081). They look at names only, of computers that cannot exist; no path is opened. Only Windows has such paths.

use std::path::{Path, PathBuf};

use rustide_platform::{can_be_file_in_shared_folder, can_be_local_file, is_on_another_computer, plain_path};

/// Returns those of `paths` that are taken for ordinary files of this computer.
fn taken_for_local<'path>(paths: &[&'path str]) -> Vec<&'path str> {
    paths.iter().filter(|path| can_be_local_file(Path::new(path))).copied().collect()
}

/// Covers TESTEXP-027 and DEBUGRUN-081: in a path that begins with `\\?\` only `\` parts the names, so a name can hold slashes. Written plainly, as every path
/// is before it is opened, such a name takes the place of everything before it.
#[test]
fn can_be_local_file_when_a_name_holds_a_path_with_slashes_should_refuse_it() {
    // Arrange
    let paths = [
        r"\\?\C:\//server.invalid/share/Cart.cs",
        r"\\?\C:\Shop\//server.invalid/share/Cart.cs",
        r"\\?\C:\Shop\//server.invalid/share\Cart.cs",
        r"\\?\C:\//server.invalid@SSL/DavWWWRoot/Cart.cs",
        r"\\?\C:\//./pipe/rustide-no-such-pipe",
        r"\\?\C:\//?/UNC/server.invalid/share/Cart.cs",
        r"\\?\C:\Shop\/\Cart.cs",
    ];

    // Act
    let taken: Vec<(&str, Option<PathBuf>)> = taken_for_local(&paths).into_iter().map(|path| (path, plain_path(Path::new(path)))).collect();

    // Assert
    assert_eq!(taken, Vec::new(), "these are taken for files of this computer, and this is what is opened");
}

/// Covers TESTEXP-027 and DEBUGRUN-081: a name that reads like a path of its own is refused in its other forms too: with one slash, with a drive, and with `..`
/// around it or in it, on this computer and in the shared folder of the solution.
#[test]
fn can_be_local_file_when_a_name_reads_like_another_path_should_refuse_it_in_every_form() {
    // Arrange
    let names = [
        "/other/Cart.cs",
        r"/other\Cart.cs",
        r"..\//other.invalid/share/Cart.cs",
        r"//other.invalid/share\..\Cart.cs",
        r"missing\..\/other/Cart.cs",
        "a/../../../Cart.cs",
        "a/Cart.cs",
        "Cart.cs/",
        "D:/Cart.cs",
        r"D:\Cart.cs",
        "D:Cart.cs",
        r"D:\..\Cart.cs",
        "?/UNC/other.invalid/share/Cart.cs",
    ];
    let folder = Path::new(r"\\server.invalid\work\Kiosk");

    // Act
    let local = names.map(|name| format!(r"\\?\C:\Shop\{name}")).into_iter().filter(|path| can_be_local_file(Path::new(path)));
    let shared = names.map(|name| format!(r"\\?\UNC\server.invalid\work\Kiosk\{name}")).into_iter();
    let taken: Vec<String> = local.chain(shared.filter(|path| can_be_file_in_shared_folder(Path::new(path), folder))).collect();

    // Assert
    assert_eq!(taken, Vec::<String>::new());
}

/// Covers TESTEXP-027 and DEBUGRUN-081: no other spelling of a server, a device, a pipe or a stream is taken for a file of this computer.
#[test]
fn can_be_local_file_when_a_foreign_place_is_spelled_in_an_unusual_way_should_refuse_it() {
    // Arrange
    let paths = [
        r"\\server.invalid@SSL\DavWWWRoot\Cart.cs",
        r"\\server.invalid@SSL@8443\share\Cart.cs",
        r"\\server.invalid@80\share\Cart.cs",
        r"/\server.invalid/share\Cart.cs",
        r"\\\server.invalid\share\Cart.cs",
        r"\\server.invalid\\share\Cart.cs",
        "///server.invalid/share/Cart.cs",
        r"\\server.invalid",
        r"\\?/UNC/server.invalid/share/Cart.cs",
        r"\\?/C:/Shop/Cart.cs",
        r"/\?\C:\Shop\Cart.cs",
        r"\\?\\UNC\server.invalid\share\Cart.cs",
        r"\\?\UnC\server.invalid\share\Cart.cs",
        r"\\?\UNC/server.invalid/share/Cart.cs",
        r"\\.\C:\..\UNC\server.invalid\share\Cart.cs",
        r"\\.\GLOBALROOT\Device\Mup\server.invalid\share\Cart.cs",
        r"\\?\GlobalRoot\Device\Mup\server.invalid\share\Cart.cs",
        r"\\?\Global\UNC\server.invalid\share\Cart.cs",
        r"\\?\Volume{00000000-0000-0000-0000-000000000000}\Cart.cs",
        r"\\?\pipe\rustide-no-such-pipe",
        r"\\?\C:Cart.cs",
        r"\??\GLOBALROOT\Device\Mup\server.invalid\share\Cart.cs",
        r"\??/UNC/server.invalid/share/Cart.cs",
        r"\\localhost\pipe\rustide-no-such-pipe",
        r"C:\Shop\NUL.",
        r"C:\Shop\NUL ",
        r"C:\Shop\NUL . .cs",
        r"C:\Shop\nul.tar.gz",
        r"C:\Shop\COM¹.cs",
        r"C:\Shop\lpt³",
        r"C:\Shop\conin$",
        r"C:\Shop\Cart.cs::$DATA",
        r"C:\Shop:hidden\Cart.cs",
        r"C:\NUL\..\Cart.cs",
        "\u{ff3c}\u{ff3c}server.invalid\\share\\Cart.cs",
    ];

    // Act
    let taken = taken_for_local(&paths);

    // Assert
    assert_eq!(taken, Vec::<&str>::new(), "these are taken for files of this computer");
}

/// Covers TESTEXP-027 and DEBUGRUN-081: an ordinary path stays one of this computer when it is written plainly, however far `..` leads up, also when it is as
/// long as Windows takes one.
#[test]
fn can_be_local_file_when_an_ordinary_path_is_written_plainly_should_still_hold() {
    // Arrange
    let long_path = format!(r"C:\Shop\{}Cart.cs", r"a\..\".repeat(5_000));
    let paths = [
        r"C:\..\..\server.invalid\share\Cart.cs",
        r"C:\\server.invalid\share\Cart.cs",
        "C://server.invalid/share/Cart.cs",
        r"\\?\C:\..\UNC\server.invalid\share\Cart.cs",
        r"C:\Shop\Cart.cs. . ",
        r"C:\UNC\server.invalid\Cart.cs",
        long_path.as_str(),
    ];

    for path in paths {
        // Act
        let can_be = can_be_local_file(Path::new(path));

        // Assert
        let plain = plain_path(Path::new(path)).expect("Windows writes every path plainly by its text");
        assert!(can_be, "{path}");
        assert!(plain.is_absolute() && !is_on_another_computer(&plain, Path::new("")), "{path} is {}", plain.display());
    }
}

/// Covers TESTEXP-027: whatever is said to be below a shared folder and is not is refused: another computer, another shared folder, a pipe, or a name with
/// letters that only look or sound like those of the folder.
#[test]
fn can_be_file_in_shared_folder_when_the_path_only_seems_to_be_inside_should_refuse_it() {
    // Arrange
    let folder = Path::new(r"\\server.invalid\work\Kiosk");
    let paths = [
        r"\\server.invalid@SSL\work\Kiosk\Cart.cs",
        r"\\server.invalid@SSL\DavWWWRoot\work\Kiosk\Cart.cs",
        r"\\server.invalid.\work\Kiosk\Cart.cs",
        r"\\server.invalid\work\Kiosk\..\..\..\..\other.invalid\work\Kiosk\Cart.cs",
        r"\\server.invalid\work\..\pipe\Kiosk\Cart.cs",
        r"\\server.invalid\pipe\..\work\Kiosk\Cart.cs",
        r"\\server.invalid\\work\Kiosk\..\Cart.cs",
        r"\\server.invalid\work\Kiosk\...\Cart.cs",
        r"\\server.invalid\work\Kiosk\. .\Cart.cs",
        r"\\server.invalid\work\Kiosk\NUL .txt",
        r"\\server.invalid\work\Kiosk\//other.invalid\share",
        r"\\?\UNC\server.invalid\work\Kiosk\//other.invalid/share/Cart.cs",
        r"\\?\UNC\server.invalid\work\Kiosk\..\Other\Cart.cs",
        r"\\?\UNC\server.invalid/work\Kiosk\Cart.cs",
        r"\\?\GLOBALROOT\Device\Mup\server.invalid\work\Kiosk\Cart.cs",
        "\\\\server.invalid\\work\\\u{212a}iosk\\Cart.cs",
        "\\\\server.\u{131}nvalid\\work\\Kiosk\\Cart.cs",
        "\\\\server.invalid\\wor\u{212a}\\Kiosk\\Cart.cs",
    ];

    // Act
    let taken: Vec<&str> = paths.into_iter().filter(|path| can_be_file_in_shared_folder(Path::new(path), folder)).collect();

    // Assert
    // The slashes of an ordinary path part names, so this one is a file far below the folder.
    assert_eq!(taken, [r"\\server.invalid\work\Kiosk\//other.invalid\share"]);
}

/// Covers TESTEXP-027: in whatever form the folder of the solution is written, the files below it are taken, and written plainly they are still on the computer
/// of the folder; files beside it are not taken.
#[test]
fn can_be_file_in_shared_folder_when_the_folder_is_written_in_another_form_should_take_the_files_below_it_only() {
    // Arrange
    let inside = r"\\server.invalid\work\Shop\Tests\..\Cart.cs";
    let beside = r"\\server.invalid\work\Shop\..\Other\Cart.cs";
    let folders = [r"\\server.invalid\work\Shop\", "//SERVER.invalid/work/shop", r"\\?\UNC\server.invalid\work\Shop", r"\\server.invalid\work\Other\..\Shop\."];

    for folder in folders {
        // Act
        let answers = [inside, beside].map(|path| can_be_file_in_shared_folder(Path::new(path), Path::new(folder)));

        // Assert
        let plain = plain_path(Path::new(inside)).expect("Windows writes every path plainly by its text");
        assert_eq!(answers, [true, false], "{folder}");
        assert!(!is_on_another_computer(&plain, Path::new(folder)), "{folder}: {}", plain.display());
    }
}
