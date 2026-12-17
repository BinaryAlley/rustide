//! Unit tests for [`AssetFolderSource`].

use std::fs;

use gpui::AssetSource as _;

use crate::AssetFolderSource;

/// Returns a source over a temporary folder holding `icons/16/close.png`, and the folder.
fn source_with_icon() -> (AssetFolderSource, tempfile::TempDir) {
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let icon_folder = folder.path().join("icons").join("16");
    fs::create_dir_all(&icon_folder).expect("the icon folder can be created");
    fs::write(icon_folder.join("close.png"), b"png bytes").expect("the icon can be written");
    (AssetFolderSource::new(folder.path().to_path_buf()), folder)
}

#[test]
fn load_when_asset_exists_should_return_its_bytes() {
    // Arrange
    let (source, _folder) = source_with_icon();

    // Act
    let result = source.load("icons/16/close.png");

    // Assert
    let bytes = result.expect("reading the asset succeeds");
    assert_eq!(bytes.as_deref(), Some(&b"png bytes"[..]));
}

#[test]
fn load_when_asset_is_missing_or_outside_the_root_should_return_none() {
    // Arrange
    let (source, _folder) = source_with_icon();
    let cases = ["icons/16/missing.png", "../outside.png", "icons/../../outside.png", "/absolute.png"];

    for path in cases {
        // Act
        let result = source.load(path);

        // Assert
        assert!(result.as_ref().is_ok_and(Option::is_none), "case: {path}");
    }
}

#[test]
fn load_when_path_is_a_folder_should_return_an_error() {
    // Arrange
    let (source, _folder) = source_with_icon();

    // Act
    let result = source.load("icons");

    // Assert
    let error = result.expect_err("a folder is not an asset");
    assert!(error.to_string().contains("icons"), "unexpected error: {error}");
}

#[test]
fn list_when_folder_exists_should_return_its_entries_with_their_paths() {
    // Arrange
    let (source, _folder) = source_with_icon();

    // Act
    let top = source.list("").expect("the root can be listed");
    let nested = source.list("icons/16").expect("the folder can be listed");

    // Assert
    assert_eq!(top, ["icons"]);
    assert_eq!(nested, ["icons/16/close.png"]);
}

#[test]
fn list_when_folder_is_missing_or_outside_the_root_should_fail_or_return_nothing() {
    // Arrange
    let (source, _folder) = source_with_icon();

    // Act
    let missing = source.list("missing");
    let outside = source.list("..");

    // Assert
    let error = missing.expect_err("a missing folder cannot be listed");
    assert!(error.to_string().contains("missing"), "unexpected error: {error}");
    assert_eq!(outside.expect("a path outside the root lists nothing"), Vec::<gpui::SharedString>::new());
}
