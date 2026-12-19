//! Unit tests for [`ChosenFolders`].

use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use crate::chosen_folders::ChosenFolders;

/// Returns a whole path that ends with `name`.
fn whole(name: &str) -> String {
    let root = if cfg!(windows) { r"C:\" } else { "/" };
    format!("{root}{name}")
}

/// Covers FINDFILES-081: spaces around paths and empty pieces do not count, a path with a ";" stands in double quotes, and each folder is there once. The text
/// stays as it was written.
#[test]
fn new_when_paths_are_written_in_several_ways_should_find_them() {
    // Arrange
    let [one, two, odd] = ["One", "Two", "One;Two "].map(whole);
    let paths = |names: &[&String]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
    let cases = [
        (one.clone(), paths(&[&one])),
        (format!(" {one} ;; {two};"), paths(&[&one, &two])),
        (format!("{one};{two};{one}{MAIN_SEPARATOR}"), paths(&[&one, &two])),
        (format!("\"{odd}\";{two}"), paths(&[&odd, &two])),
        (format!("{two}; \"{odd}\" ; \"\""), paths(&[&two, &odd])),
    ];

    for (text, expected) in cases {
        // Act
        let folders = ChosenFolders::new(&text);

        // Assert
        assert_eq!(folders.as_ref().map(ChosenFolders::paths), Ok(expected), "{text}");
        assert_eq!(folders.map(|chosen| chosen.text().to_owned()), Ok(text));
    }
}

/// Covers FINDFILES-081: what has no whole path, or quotes that make no sense, is refused in a sentence.
#[test]
fn new_when_the_text_names_no_folders_should_refuse() {
    let one = whole("One");
    for text in ["", " ; ", "One", "\"\"", "entire-solution", &format!("{one};One"), &format!("\"{one}"), &format!("\"{one}\" {one}")] {
        // Act
        let refused = ChosenFolders::new(text);

        // Assert
        assert!(refused.as_ref().is_err_and(|message| message.ends_with('.')), "{text}: {refused:?}");
    }
}

/// Covers FINDFILES-081: a folder of the dialog stands behind the others, in quotes where it has to, and one that is there already changes nothing.
#[test]
fn with_when_a_folder_is_added_should_put_it_behind_the_others_once() {
    // Arrange
    let [one, two, odd] = ["One", "Two", "One;Two"].map(whole);
    let first = ChosenFolders::of_folder(Path::new(&one)).expect("the path is whole");

    // Act
    let texts = [&one, &two, &odd].map(|folder| first.with(Path::new(folder)).map(|folders| folders.text().to_owned()));
    let behind_a_separator = ChosenFolders::new(&format!("{one}; ")).and_then(|folders| folders.with(Path::new(&two)));

    // Assert
    assert_eq!(texts, [Ok(one.clone()), Ok(format!("{one};{two}")), Ok(format!("{one};\"{odd}\""))]);
    assert_eq!(behind_a_separator.map(|folders| folders.text().to_owned()), Ok(format!("{one};{two}")));
    assert_eq!(ChosenFolders::of_folder(Path::new(&odd)).map(|folders| folders.paths()), Ok(vec![PathBuf::from(&odd)]));
}

/// Covers FINDFILES-081: a name with both the separator and a quote cannot be told from others, so it is refused instead of searched as something else.
#[test]
fn of_folder_when_the_name_has_a_separator_and_a_quote_should_refuse() {
    // Act
    let refused = ChosenFolders::of_folder(Path::new(&whole("One;\"Two\"")));

    // Assert
    assert!(refused.is_err(), "{refused:?}");
}
