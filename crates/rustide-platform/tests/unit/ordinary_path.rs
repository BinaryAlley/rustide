//! Unit tests for [`ordinary_path`].

use std::path::{Path, PathBuf};

use crate::ordinary_path;

/// A path that is written plainly already stays as it is, whether it is absolute or not.
#[test]
fn ordinary_path_when_the_path_is_ordinary_should_return_it() {
    let absolute = if cfg!(windows) { r"C:\Shop\Gate" } else { "/shop/gate" };
    for path in [absolute, "Shop", ""] {
        // Act
        let ordinary = ordinary_path(Path::new(path));

        // Assert
        assert_eq!(ordinary, PathBuf::from(path), "case: {path}");
    }
}

/// The beginning that Windows gives a path which was followed to its end is taken away, for a drive and for a share. A device keeps its own.
#[cfg(windows)]
#[test]
fn ordinary_path_when_the_path_is_verbatim_should_leave_the_beginning_out() {
    let cases = [
        (r"\\?\C:\Shop\Gate", r"C:\Shop\Gate"),
        (r"\\?\UNC\server\share\Gate", r"\\server\share\Gate"),
        (r"\\server\share\Gate", r"\\server\share\Gate"),
        (r"\\.\COM1", r"\\.\COM1"),
    ];
    for (path, expected) in cases {
        // Act
        let ordinary = ordinary_path(Path::new(path));

        // Assert
        assert_eq!(ordinary.as_os_str(), PathBuf::from(expected).as_os_str(), "case: {path}");
    }
}
