//! Tests that every window of Rustide is opened with the options that name the program to the desktop. An open window of gpui's tests does not say which
//! options it was opened with, so they read the sources.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// The one source file that may start from gpui's own options.
const SHARED_FILE: &str = "program_window_options.rs";

/// Adds the Rust source files under `folder` to `files`.
fn add_sources(folder: &Path, files: &mut Vec<PathBuf>) -> anyhow::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            add_sources(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    Ok(())
}

/// Returns the production sources of all crates and apps: the path and the content of each, without its spaces and line breaks.
fn production_sources() -> anyhow::Result<Vec<(PathBuf, String)>> {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for group in ["apps", "crates"] {
        for member in fs::read_dir(repository.join(group))? {
            let sources = member?.path().join("src");
            if sources.is_dir() {
                add_sources(&sources, &mut files)?;
            }
        }
    }
    files.into_iter().map(|file| Ok((file.clone(), fs::read_to_string(file)?.split_whitespace().collect()))).collect()
}

/// Covers MAINWIN-050: the main window, the dialogs and the floating windows, and each window that is added later.
#[test]
fn program_window_options_when_any_window_is_opened_should_be_what_its_options_start_from() {
    // Arrange
    let sources = production_sources().expect("the sources can be read");

    // Act
    let sharing: Vec<&PathBuf> =
        sources.iter().filter(|(file, content)| !file.ends_with(SHARED_FILE) && content.contains("program_window_options(")).map(|(file, _)| file).collect();
    let on_their_own: Vec<&PathBuf> = sources
        .iter()
        .filter(|(file, content)| {
            let starts = content.matches("WindowOptions{").count();
            !file.ends_with(SHARED_FILE) && (content.contains("WindowOptions::default()") || starts > content.matches("program_window_options(").count())
        })
        .map(|(file, _)| file)
        .collect();

    // Assert
    assert!(on_their_own.is_empty(), "these open windows that do not name the program: {on_their_own:?}");
    assert!(sharing.len() >= 3, "the main window, the dialogs and the floating windows name the program, but only these do: {sharing:?}");
}
