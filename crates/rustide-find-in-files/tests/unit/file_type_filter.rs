//! Unit tests for [`FileTypeFilter`].

use std::path::{Path, PathBuf};

use crate::{file_type_filter::FileTypeFilter, file_types::FileTypes, path_key::PathKey};

/// Returns the key of the path with the names `names`.
fn key(names: &[&str]) -> PathKey {
    PathKey::new(&names.iter().collect::<PathBuf>())
}

/// Returns the filter for `types` in the folder `Work/Shop`.
fn filter(types: &str) -> FileTypeFilter {
    FileTypeFilter::new(&FileTypes::new(types), Some(key(&["Work", "Shop"])))
}

/// Covers FINDFILES-070: the last `*` gives way until the rest fits, and `?` is exactly one character, whatever its size is.
#[test]
fn is_searched_when_a_name_is_compared_should_try_every_length_of_a_star() {
    let cases = [
        ("*ab", "aab", true),
        ("*ab", "abac", false),
        ("a*b*c", "a.b.b.c", true),
        ("a*b*c", "a.c.b", false),
        ("**", "anything", true),
        ("a*", "a", true),
        ("?", "\u{e4}", true),
        ("?", "ab", false),
        ("a?", "a", false),
        ("! ;!;;", "a", true),
        ("! *.cs", "a.cs", false),
    ];
    for (types, name, expected) in cases {
        // Act
        let is_searched = filter(types).is_searched(&key(&["Work", "Shop", name]));

        // Assert
        assert_eq!(is_searched, expected, "{types}, {name}");
    }
}

/// Covers FINDFILES-070: nobody looks into a folder of which a pattern leaves out everything, and any other is looked into.
#[test]
fn leaves_out_folder_when_a_pattern_ends_with_a_star_should_tell_whether_it_takes_everything() {
    let cases = [
        (r"!*\bin\*", &["bin"][..], true),
        (r"!*\bin\*", &["App", "bin"], true),
        (r"!*\bin\*", &["App", "bin", "Debug"], true),
        (r"!*\bin\*", &["App"], false),
        (r"!*\bin\*", &["binary"], false),
        (r"!*\bin\*.cs", &["bin"], false),
        (r"*\bin\*", &["bin"], false),
        ("!bin*", &["bin"], false),
        (r"!*\.*\*", &[".git"], true),
        (r"!*\.*\*", &["a.b"], false),
    ];
    for (types, folders, expected) in cases {
        // Arrange
        let names: Vec<&str> = ["Work", "Shop"].into_iter().chain(folders.iter().copied()).collect();

        // Act
        let is_left_out = filter(types).leaves_out_folder(&key(&names));

        // Assert
        assert_eq!(is_left_out, expected, "{types}, {folders:?}");
    }
}

/// Covers FINDFILES-018 and FINDFILES-070: without a folder that is searched, and outside of it, only the name counts.
#[test]
fn is_searched_when_the_file_is_outside_the_folder_should_compare_only_the_name() {
    // Arrange
    let file = key(&["Elsewhere", "bin", "a.cs"]);

    for base in [None, Some(key(&["Work", "Shop"]))] {
        for (types, expected) in [(r"!*\bin\*", true), (r"*\bin\*", false), ("a.*", true), ("!a.*", false)] {
            // Act
            let is_searched = FileTypeFilter::new(&FileTypes::new(types), base.clone()).is_searched(&file);

            // Assert
            assert_eq!(is_searched, expected, "{types}");
        }
    }
}

/// Covers FINDFILES-070: a pattern with a drive or a computer in front is compared with the whole path.
#[cfg(windows)]
#[test]
fn is_searched_when_a_pattern_names_the_whole_path_should_compare_that() {
    let cases = [
        (r"c:\work\*", r"C:\Work\Shop\a.cs", true),
        ("C:/WORK/*", r"\\?\C:\Work\Shop\a.cs", true),
        (r"d:\work\*", r"C:\Work\Shop\a.cs", false),
        (r"\\server\share\*", r"\\Server\Share\a.cs", true),
        (r"\\other\share\*", r"\\Server\Share\a.cs", false),
    ];
    for (types, path, expected) in cases {
        // Act
        let is_searched = filter(types).is_searched(&PathKey::new(Path::new(path)));

        // Assert
        assert_eq!(is_searched, expected, "{types}, {path}");
    }
}

/// Covers FINDFILES-070: a pattern that begins with `\\` is compared with the whole path of a file on another computer, not with the part below the searched
/// folder. Nothing is asked of that computer.
#[cfg(windows)]
#[test]
fn is_searched_when_a_pattern_begins_with_two_backslashes_should_compare_the_whole_path() {
    let (path, folder) = (Path::new(r"\\server\share\Shop\App\Models\Item.cs"), Path::new(r"\\server\share\Shop"));
    let cases = [
        (r"\\server\share\*", true),
        (r"\\SERVER\share\*\item.cs", true),
        ("//server/share/*.cs", true),
        (r"\\server\other\*", false),
        (r"\\App\Models\*", false),
        (r"*\App\Models\*", true),
        (r"*\server\*", false),
        (r"*\Item.cs;!\\server\share\*\Models\*", false),
        (r"*\Item.cs;!\\App\*", true),
    ];

    for (patterns, expected) in cases {
        // Act
        let is_searched = FileTypeFilter::new(&FileTypes::new(patterns), Some(PathKey::new(folder))).is_searched(&PathKey::new(path));

        // Assert
        assert_eq!(is_searched, expected, "{patterns}");
    }
}

/// Covers FINDFILES-070: `*.*` is how many write "every file", so it lets files without an extension through too, and with "!" it leaves them out.
#[test]
fn is_searched_when_the_pattern_means_every_file_should_count_files_without_an_extension() {
    let cases = [
        ("*.*", "LICENSE", true),
        ("*.*", "a.cs", true),
        (r"*\docs\*.*", "LICENSE", false),
        (r"!*\Shop\*.*;*", "LICENSE", true),
        ("!*.*", "LICENSE", false),
        ("a*.*", "apple", false),
    ];
    for (types, name, expected) in cases {
        // Act
        let is_searched = filter(types).is_searched(&key(&["Work", "Shop", name]));

        // Assert
        assert_eq!(is_searched, expected, "{types}, {name}");
    }
}
