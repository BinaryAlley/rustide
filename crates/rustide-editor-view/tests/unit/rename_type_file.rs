//! Unit tests for [`TypeFileCheck`].

use std::fs;

use rustide_user_interface::FileRename;
use tempfile::TempDir;

use super::TypeFileCheck;

/// Covers RENAME-037: what keeps a file from getting the name is told in this order, also when it would keep its name.
#[test]
fn run_when_something_is_in_the_way_should_say_what() {
    let cases = [
        ("Hamper.cs", false, false, None),
        ("Cart.cs", false, false, None),
        ("Cart.cs", true, false, Some("The document has never been saved.")),
        ("Taken.cs", true, true, Some("The document has never been saved.")),
        ("Taken.cs", false, true, Some("'Taken.cs' already exists.")),
        ("Hamper.cs", false, true, Some("A project names 'Cart.cs' in an entry of its own, which Rustide cannot change yet.")),
        ("Cart.cs", false, true, Some("A project names 'Cart.cs' in an entry of its own, which Rustide cannot change yet.")),
    ];
    for (new_name, is_never_saved, has_entry, expected) in cases {
        // Arrange
        let folder = TempDir::new().expect("a folder can be made");
        ["Cart.cs", "Taken.cs"].iter().try_for_each(|name| fs::write(folder.path().join(name), "")).expect("the files can be written");
        let rename = FileRename::new(folder.path().join("Cart.cs"), folder.path().join(new_name));

        // Act
        let checked = TypeFileCheck { rename, is_never_saved, session: None, has_entry: Some(has_entry) }.run();

        // Assert
        let sentence = checked.obstacle.map(|obstacle| obstacle.sentence(None).text().to_owned());
        assert_eq!(sentence.as_deref(), expected, "{new_name} {is_never_saved} {has_entry}");
    }
}

/// Covers RENAME-037: without a solution no project names the file.
#[test]
fn run_when_there_is_no_solution_should_find_no_entry() {
    // Arrange
    let folder = TempDir::new().expect("a folder can be made");
    fs::write(folder.path().join("Cart.cs"), "").expect("the file can be written");
    let rename = FileRename::new(folder.path().join("Cart.cs"), folder.path().join("Hamper.cs"));

    // Act
    let checked = TypeFileCheck { rename, is_never_saved: false, session: None, has_entry: None }.run();

    // Assert
    assert_eq!((checked.obstacle.is_none(), checked.has_entry), (true, Some(false)));
}
