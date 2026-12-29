//! Behavior tests for the rows of Package: the files that go into it, and its license (PROJPROP-042).

use std::fs;

use rustide_commands::{CommandOrigin, CommandOutcome};
use serde_json::{Value, json};

use crate::properties_shell::{GATE, PropertiesShell};

/// Sets a property.
const SET: &str = "project-properties.set";

/// Puts a file of `byte_count` bytes at `path`, from the folder of River.Gate on.
#[expect(clippy::expect_used, reason = "a file that cannot be written must fail the test that needs it")]
fn write_file(shell: &PropertiesShell, path: &str, byte_count: usize) {
    let full = shell.project("River.Gate").with_file_name(path);
    fs::create_dir_all(full.parent().expect("the file is in a folder")).expect("the folder can be made");
    fs::write(full, vec![b'a'; byte_count]).expect("the file can be written");
}

/// Covers PROJPROP-042: the category has the observed sections, and only the first row of the license while there is none.
#[test]
fn open_when_a_project_has_no_license_should_show_the_list_alone() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    let shown = shell.properties();

    // Assert
    assert!(["package-id", "package-icon", "package-license", "symbol-package"].iter().all(|id| shown.iter().any(|own| own == id)), "{shown:?}");
    assert!(!shown.iter().any(|id| id == "license-expression" || id == "license-file"), "{shown:?}");
    assert_eq!(shell.property("package-license", "/values/0/label"), "None");
}

/// Covers PROJPROP-042: a file of the project is named and goes into the package, and one step takes both back.
#[test]
fn set_when_the_icon_is_a_file_of_the_project_should_pack_it_too() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    write_file(&shell, "images/river.png", 10);
    let full = shell.project("River.Gate").with_file_name("images").join("river.png");

    // Act
    shell.change(SET, &[("property", "package-icon"), ("value", &full.to_string_lossy())]);
    let (text, value) = (shell.gate(), shell.property("package-icon", "/values/0/written"));
    shell.run("edit.undo", &[]);
    shell.wait_until_written();

    // Assert
    let named = value.as_str().unwrap_or_default().replace('\\', "/");
    assert_eq!(named, "images/river.png");
    assert!(text.contains("<PackageIcon>images") && text.contains("river.png\" Pack=\"true\""), "{text}");
    assert_eq!(shell.gate(), GATE);
}

/// Covers PROJPROP-042: what cannot go into the package is told, and nothing is written.
#[test]
fn set_when_the_file_cannot_be_packed_should_say_why_and_write_nothing() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    write_file(&shell, "large.png", 1_048_577);
    write_file(&shell, "river.gif", 1);
    write_file(&shell, "folder.png/inner.txt", 1);
    fs::write(shell.files.solution_folder().join("outside.png"), "a").expect("the file can be written");
    let outside = shell.files.solution_folder().join("outside.png").to_string_lossy().into_owned();
    let cases = ["missing.png", "large.png", "river.gif", "folder.png", "../outside.png", "a;b.png", &outside];

    for value in cases {
        // Act
        shell.change(SET, &[("property", "package-icon"), ("value", value)]);

        // Assert
        assert_eq!(shell.gate(), GATE, "case: {value}");
        assert_eq!(shell.page("/problem/property"), "package-icon", "case: {value}");
        assert_eq!(shell.page("/changes/0/state"), "failed", "case: {value}");
    }
}

/// Covers PROJPROP-042: a way to name the license shows its row at once, and the file changes with the license.
#[test]
fn set_when_a_license_is_chosen_should_wait_for_its_name() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    let outcome = shell.change(SET, &[("property", "package-license"), ("value", "expression")]);
    let unwritten = (shell.gate(), shell.properties().iter().any(|id| id == "license-expression"));
    shell.change(SET, &[("property", "license-expression"), ("value", "MIT OR Apache-2.0")]);

    // Assert
    assert_eq!((outcome, unwritten), (CommandOutcome::Completed, (GATE.to_owned(), true)));
    assert!(shell.gate().contains("<PackageLicenseExpression>MIT OR Apache-2.0</PackageLicenseExpression>"), "{}", shell.gate());
    assert_eq!(shell.property("package-license", "/values/0/written"), "expression");
    assert_eq!(shell.property("package-license", "/note"), Value::Null);
}

/// Covers PROJPROP-042: a package has one license, so another way takes the place of the one before, and "None" takes all out.
#[test]
fn set_when_another_license_is_named_should_replace_the_one_before() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    write_file(&shell, "LICENSE.txt", 5);
    shell.change(SET, &[("property", "package-license"), ("value", "expression")]);
    shell.change(SET, &[("property", "license-expression"), ("value", "MIT")]);

    // Act
    shell.change(SET, &[("property", "package-license"), ("value", "file")]);
    let waiting = shell.gate();
    shell.change(SET, &[("property", "license-file"), ("value", "LICENSE.txt")]);
    let replaced = shell.gate();
    shell.change(SET, &[("property", "package-license"), ("value", "none")]);

    // Assert
    assert!(waiting.contains("<PackageLicenseExpression>MIT"), "the license stays until there is another: {waiting}");
    assert!(replaced.contains("<PackageLicenseFile>LICENSE.txt</PackageLicenseFile>") && replaced.contains("<None Include=\"LICENSE.txt\""), "{replaced}");
    assert!(!replaced.contains("PackageLicenseExpression"), "{replaced}");
    assert_eq!(shell.gate(), GATE);
}

/// Covers PROJPROP-042: an address as the license is told, since NuGet takes it no more.
#[test]
fn open_when_the_license_is_an_address_should_say_that_it_is_out_of_date() {
    // Arrange
    let text = GATE.replace("  </PropertyGroup>", "    <PackageLicenseUrl>https://example.com/license</PackageLicenseUrl>\r\n  </PropertyGroup>");
    let shell = PropertiesShell::with_page(&text).expect("the page opens");

    // Act
    let note = shell.property("package-license", "/note");
    shell.change("project-properties.reset", &[("property", "package-license")]);

    // Assert
    assert!(note.as_str().is_some_and(|sentence| sentence.contains("PackageLicenseUrl")), "{note}");
    assert_eq!(shell.gate(), GATE);
}

/// Covers PROJPROP-042 and PROJPROP-050: an agent sets the rows of a package as a person does.
#[test]
fn set_when_an_agent_sets_a_row_of_the_package_should_write_it() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    let outcome = shell.run_as(CommandOrigin::Agent(None), &[], (SET, &[("property", "PackageTags"), ("value", "river;water")]));
    shell.wait_until_written();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(shell.property("package-tags", "/values/0/written"), json!("river;water"));
}
