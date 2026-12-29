//! Unit tests for the items of [`ProjectProperties`].

use std::path::Path;

use proptest::prelude::*;

use super::*;

/// A project file without items, with Windows line ends.
const PLAIN: &str =
    "<Project Sdk=\"Microsoft.NET.Sdk\">\r\n\r\n  <PropertyGroup>\r\n    <Nullable>enable</Nullable>\r\n  </PropertyGroup>\r\n\r\n</Project>\r\n";

/// A project file with usings of every kind.
const WITH_USINGS: &str = r#"<Project Sdk="Microsoft.NET.Sdk">
  <ItemGroup>
    <!-- Ours -->
    <Using Include="River.Water" />
    <Using Include="River.Depth" Alias="Depth"   Visible="false" />
    <Using Include="System.Math" Static="True" />
    <Using Include="River.$(Kind)" />
    <Using Remove="System.Net.Http" />
  </ItemGroup>
  <ItemGroup Condition="'$(Configuration)'=='Debug'">
    <Using Include="River.Tests"><Alias>Tests</Alias></Using>
  </ItemGroup>
</Project>
"#;

/// Returns the project file with the text `text`.
fn project(text: &str) -> ProjectProperties {
    ProjectProperties::parse(Path::new("River.Gate.csproj"), text).expect("the project text is valid")
}

/// Returns the using of `name`, with `alias` unless that is empty.
fn using(name: &str, alias: &str, is_static: bool) -> GlobalUsing {
    GlobalUsing { name: name.to_owned(), alias: (!alias.is_empty()).then(|| alias.to_owned()), is_static }
}

/// Covers PROJPROP-043: what the file says itself, and which of it the page can change.
#[test]
fn usings_when_the_file_has_several_kinds_should_return_them_in_order() {
    // Act
    let entries = project(WITH_USINGS).usings();

    // Assert
    let expected = [
        (using("River.Water", "", false), true),
        (using("River.Depth", "Depth", false), true),
        (using("System.Math", "", true), true),
        (using("River.$(Kind)", "", false), false),
        (using("River.Tests", "Tests", false), false),
    ];
    assert_eq!(entries, expected.map(|(own, is_plain)| UsingEntry { using: own, is_plain }));
}

/// Covers PROJPROP-043: a new one goes behind the last one, and nothing else changes.
#[test]
fn with_using_when_there_are_some_should_add_one_line_behind_the_last() {
    // Act
    let text = project(WITH_USINGS).with_using(&using("River.Banks", "Banks", false)).text().to_owned();

    // Assert
    let line = "    <Using Include=\"River.Banks\" Alias=\"Banks\" />\n";
    assert_eq!(text.replace(line, ""), WITH_USINGS);
    assert!(text.contains(&format!("<Using Remove=\"System.Net.Http\" />\n{line}")), "{text}");
}

/// Covers PROJPROP-043: the first one gets a group, which goes with it again.
#[test]
fn without_using_when_it_was_the_only_one_should_give_back_the_text_from_before() {
    // Arrange
    let own = using("System.Math", "", true);

    // Act
    let added = project(PLAIN).with_using(&own);
    let removed = added.without_using(&own);

    // Assert
    assert!(added.text().contains("  <ItemGroup>\r\n    <Using Include=\"System.Math\" Static=\"true\" />\r\n  </ItemGroup>\r\n"), "{}", added.text());
    assert_eq!(removed.map(|project| project.text().to_owned()).as_deref(), Some(PLAIN));
}

/// Covers PROJPROP-043: a change touches only what is changed.
#[test]
fn with_changed_using_when_a_part_changes_should_keep_the_rest() {
    let cases = [
        (using("River.Water", "", false), using("River.Rain", "", false), "\"River.Water\"", "\"River.Rain\""),
        (using("River.Water", "", false), using("River.Water", "W", true), "\"River.Water\"", "\"River.Water\" Alias=\"W\" Static=\"true\""),
        (using("River.Depth", "Depth", false), using("River.Depth", "", false), " Alias=\"Depth\"   Visible", "   Visible"),
        (using("System.Math", "", true), using("System.Math", "", false), " Static=\"True\"", ""),
    ];
    for (before, after, old_text, new_text) in cases {
        // Act
        let changed = project(WITH_USINGS).with_changed_using(&before, &after).expect("the file has it");

        // Assert
        assert_eq!(changed.text(), WITH_USINGS.replacen(old_text, new_text, 1), "case: {before:?}");
        assert!(changed.usings().iter().any(|entry| entry.using == after), "case: {before:?}");
    }
}

/// Covers PROJPROP-043: what only MSBuild can tell, or is not there, is not touched.
#[test]
fn with_changed_using_when_the_entry_is_not_plain_should_return_none() {
    for missing in [using("River.$(Kind)", "", false), using("River.Tests", "Tests", false), using("River.Water", "Other", false)] {
        // Act
        let (changed, removed) = (project(WITH_USINGS).with_changed_using(&missing, &using("A", "", false)), project(WITH_USINGS).without_using(&missing));

        // Assert
        assert_eq!((changed, removed), (None, None), "case: {missing:?}");
    }
}

/// Covers PROJPROP-042: a named file is packed where the property says it is, once, and is let go again.
#[test]
fn with_packed_file_when_a_file_is_named_should_pack_it_in_its_folder() {
    for (path, folder) in [("river.png", "\\"), ("images\\river.png", "images\\"), ("images/river.png", "images/")] {
        // Act
        let packed = project(PLAIN).with_packed_file(path);
        let again = packed.with_packed_file(path);
        let removed = packed.without_packed_file(path);

        // Assert
        let item = format!("<None Include=\"{path}\" Pack=\"true\" PackagePath=\"{folder}\" />");
        assert_eq!(packed.text().matches(&item).count(), 1, "{}", packed.text());
        assert_eq!((again.text(), removed.text()), (packed.text(), PLAIN));
    }
}

/// Covers PROJPROP-042: an entry that says more was written by somebody else and stays.
#[test]
fn without_packed_file_when_the_entry_says_more_should_keep_it() {
    // Arrange
    let item = r#"<None Include="river.png" Pack="true" PackagePath="\" Visible="false" />"#;
    let text = format!("<Project>\n  <ItemGroup>\n    {item}\n  </ItemGroup>\n</Project>\n");

    // Act
    let (packed, removed) = (project(&text).with_packed_file("river.png"), project(&text).without_packed_file("river.png"));

    // Assert
    assert_eq!((packed.text(), removed.text()), (text.as_str(), text.as_str()));
}

proptest! {
    /// Covers PROJPROP-043: whatever a using is called, it is found again and the file is as before without it.
    #[test]
    fn with_using_when_given_any_name_should_be_undone_by_without_using(name in "[A-Za-z<>,&\"'. ]{1,24}", alias in "[A-Za-z]{0,8}", is_static: bool) {
        prop_assume!(!name.trim().is_empty());

        // Arrange
        let own = using(name.trim(), &alias, is_static);

        // Act
        let removed = project(PLAIN).with_using(&own).without_using(&own);

        // Assert
        prop_assert_eq!(removed.map(|project| project.text().to_owned()), Some(PLAIN.to_owned()));
    }
}
