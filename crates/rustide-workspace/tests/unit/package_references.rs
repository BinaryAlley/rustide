//! Unit tests for [`PackageReferences`].

use std::{path::Path, slice};

use rustide_host_protocol::{PackageChange, PackageIdentity};

use crate::{PackageReferences, PackageReferencesError};

/// The project file of these tests.
const PROJECT: &str = if cfg!(windows) { r"C:\Shop\Shop.csproj" } else { "/shop/Shop.csproj" };

/// A project file with two references in the order of their names.
const WITH_REFERENCES: &str = r#"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <TargetFramework>net10.0</TargetFramework>
  </PropertyGroup>

  <ItemGroup>
    <PackageReference Include="Alpha" Version="1.0.0" />
    <PackageReference Include="Gamma" Version="3.0.0" />
  </ItemGroup>

</Project>
"#;

/// The same project file without references.
const WITHOUT_REFERENCES: &str = r#"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <TargetFramework>net10.0</TargetFramework>
  </PropertyGroup>

</Project>
"#;

/// Returns the package `name` in `version`.
fn package(name: &str, version: &str) -> PackageIdentity {
    PackageIdentity { name: name.to_owned(), version: version.to_owned() }
}

/// Returns the change that installs `name` in `version`.
fn install(name: &str, version: &str) -> PackageChange {
    PackageChange::Install { package: package(name, version) }
}

/// Returns the change that updates `name` to `version`.
fn update(name: &str, version: &str) -> PackageChange {
    PackageChange::Update { package: package(name, version) }
}

/// Returns the change that uninstalls `name`.
fn uninstall(name: &str) -> PackageChange {
    PackageChange::Uninstall { package_name: name.to_owned() }
}

/// Returns `text`, which is that of a project file, after `changes`.
fn changed(text: &str, changes: &[PackageChange]) -> Result<String, PackageReferencesError> {
    PackageReferences::parse(Path::new(PROJECT), text)?.with_changes(changes)
}

/// Returns a project whose only group is `group`.
fn project_with(group: &str) -> String {
    format!("<Project>\n  {group}\n</Project>\n")
}

/// Covers NUGET-054.
#[test]
fn with_changes_when_the_references_are_in_order_should_put_a_new_one_between_them() {
    // Act
    let result = changed(WITH_REFERENCES, &[install("Beta", "2.0.0-rc.1")]).expect("the package can be installed");

    // Assert
    let gamma = "    <PackageReference Include=\"Gamma\"";
    let expected = WITH_REFERENCES.replace(gamma, &format!("    <PackageReference Include=\"Beta\" Version=\"2.0.0-rc.1\" />\n{gamma}"));
    assert_eq!(result, expected);
}

/// Covers NUGET-054.
#[test]
fn with_changes_when_the_references_are_in_no_order_should_put_a_new_one_last() {
    // Arrange
    let text = WITH_REFERENCES.replace("Alpha", "Omega");

    // Act
    let result = changed(&text, &[install("Beta", "2.0.0")]).expect("the package can be installed");

    // Assert
    let expected = text.replace("  </ItemGroup>", "    <PackageReference Include=\"Beta\" Version=\"2.0.0\" />\n  </ItemGroup>");
    assert_eq!(result, expected);
}

/// Covers NUGET-054.
#[test]
fn with_changes_when_the_file_has_no_references_should_add_a_group_of_its_own() {
    // Act
    let result = changed(WITHOUT_REFERENCES, &[install("Alpha", "1.0.0")]).expect("the package can be installed");

    // Assert
    let group = "  <ItemGroup>\n    <PackageReference Include=\"Alpha\" Version=\"1.0.0\" />\n  </ItemGroup>\n\n</Project>";
    assert_eq!(result, WITHOUT_REFERENCES.replace("</Project>", group));
}

/// Covers NUGET-054: a reference that always counts does not go into a group with a condition.
#[test]
fn with_changes_when_the_only_group_has_a_condition_should_add_a_group_of_its_own() {
    // Arrange
    let text = project_with(r#"<ItemGroup Condition="'$(OS)' == 'Unix'"><PackageReference Include="Alpha" Version="1.0.0" /></ItemGroup>"#);

    // Act
    let result = changed(&text, &[install("Beta", "2.0.0")]).expect("the package can be installed");

    // Assert
    assert_eq!(result.matches("<ItemGroup").count(), 2);
    assert!(result.find("</ItemGroup>") < result.find("Beta"), "unexpected place: {result}");
}

/// Covers NUGET-054, for a project that has nothing in it.
#[test]
fn with_changes_when_the_project_is_empty_should_give_a_valid_project_file() {
    for text in ["<Project />", "<Project></Project>", "<Project>\n</Project>\n"] {
        // Act
        let result = changed(text, &[install("Alpha", "1.0.0")]).expect("the package can be installed");

        // Assert
        let removed = changed(&result, &[uninstall("Alpha")]).expect("the new reference is a simple case");
        assert!(result.contains("Include=\"Alpha\""), "no reference: {result}");
        assert!(!removed.contains("ItemGroup"), "a group is left: {removed}");
    }
}

/// Covers NUGET-054: line endings, the mark at the beginning and the indentation stay.
#[test]
fn with_changes_when_the_file_has_a_mark_tabs_and_its_own_line_endings_should_keep_them() {
    // Arrange
    let text = format!("\u{FEFF}{}", WITH_REFERENCES.replace("  ", "\t").replace('\n', "\r\n"));

    // Act
    let installed = changed(&text, &[install("Beta", "2.0.0")]).expect("the package can be installed");
    let restored = changed(&installed, &[uninstall("Beta")]).expect("the package can be uninstalled");

    // Assert
    assert!(installed.contains("\r\n\t\t<PackageReference Include=\"Beta\" Version=\"2.0.0\" />\r\n"), "unexpected line: {installed:?}");
    assert_eq!(restored, text);
}

/// Covers NUGET-054: only the version changes, however it is written.
#[test]
fn with_changes_when_a_package_is_updated_should_change_its_version_alone() {
    let ways = [
        "<PackageReference Include=\"Alpha\" Version='1.0.0' PrivateAssets=\"all\" />",
        "<PackageReference Version=\"1.0.0\" Include=\"alpha\"><PrivateAssets>all</PrivateAssets></PackageReference>",
        "<PackageReference Include=\"Alpha\"><Version> 1.0.0 </Version></PackageReference>",
    ];
    for way in ways {
        // Arrange
        let text = project_with(&format!("<ItemGroup>{way}</ItemGroup>"));

        // Act
        let result = changed(&text, &[update("Alpha", "1.2.0")]);

        // Assert
        assert_eq!(result, Ok(text.replace("1.0.0", "1.2.0")));
    }
}

/// Covers NUGET-054: all packages of a change are in the one new text.
#[test]
fn with_changes_when_several_packages_are_updated_should_change_each_of_them() {
    // Act
    let result = changed(WITH_REFERENCES, &[update("Alpha", "1.2.0"), update("Gamma", "3.1.0")]);

    // Assert
    assert_eq!(result, Ok(WITH_REFERENCES.replace("1.0.0", "1.2.0").replace("3.0.0", "3.1.0")));
}

/// Covers NUGET-054.
#[test]
fn with_changes_when_the_last_reference_goes_should_take_its_group_out() {
    // Act
    let one_left = changed(WITH_REFERENCES, &[uninstall("Gamma")]).expect("the package can be uninstalled");
    let none_left = changed(&one_left, &[uninstall("ALPHA")]);

    // Assert
    assert!(one_left.contains("Alpha") && !one_left.contains("Gamma"), "unexpected references: {one_left}");
    assert_eq!(none_left, Ok(WITHOUT_REFERENCES.to_owned()));
}

/// A comment in the group is somebody's text, so the group stays.
#[test]
fn with_changes_when_the_group_holds_a_comment_should_keep_the_group() {
    // Arrange
    let text = project_with("<ItemGroup>\n    <!-- for the shop -->\n    <PackageReference Include=\"Alpha\" Version=\"1.0.0\" />\n  </ItemGroup>");

    // Act
    let result = changed(&text, &[uninstall("Alpha")]);

    // Assert
    assert_eq!(result, Ok(project_with("<ItemGroup>\n    <!-- for the shop -->\n  </ItemGroup>")));
}

/// Covers NUGET-057: a condition on the reference, on its group or around it.
#[test]
fn with_changes_when_the_reference_has_a_condition_should_refuse_to_update_and_to_uninstall() {
    let reference = r#"<PackageReference Include="Alpha" Version="1.0.0" />"#;
    let texts = [
        project_with(&format!("<ItemGroup>{}</ItemGroup>", reference.replace(" />", " Condition=\"'$(OS)' == 'Unix'\" />"))),
        project_with(&format!("<ItemGroup Condition=\"'$(OS)' == 'Unix'\">{reference}</ItemGroup>")),
        project_with(&format!("<Choose><When Condition=\"'$(OS)' == 'Unix'\"><ItemGroup>{reference}</ItemGroup></When></Choose>")),
        project_with(&format!("<Target Name=\"Later\"><ItemGroup>{reference}</ItemGroup></Target>")),
    ];
    for text in texts {
        for change in [update("Alpha", "1.2.0"), uninstall("Alpha")] {
            // Act
            let result = changed(&text, &[change]);

            // Assert
            assert!(matches!(&result, Err(PackageReferencesError::Conditional { package, .. }) if package == "Alpha"), "unexpected result: {result:?}");
        }
    }
}

/// Covers NUGET-057: a version that is a property, `VersionOverride`, an `Update` entry, and a package that is referenced twice.
#[test]
fn with_changes_when_the_reference_is_no_simple_case_should_refuse_to_update_and_to_uninstall() {
    let simple = r#"<PackageReference Include="Alpha" Version="1.0.0" />"#;
    let groups = [
        r#"<PackageReference Include="Alpha" Version="$(AlphaVersion)" />"#.to_owned(),
        r#"<PackageReference Include="Alpha" VersionOverride="1.0.0" />"#.to_owned(),
        r#"<PackageReference Include="Alpha" Version="1.0.0"><VersionOverride>1.0.0</VersionOverride></PackageReference>"#.to_owned(),
        r#"<PackageReference Update="Alpha" Version="1.0.0" />"#.to_owned(),
        r#"<PackageReference Include="Alpha;Beta" Version="1.0.0" />"#.to_owned(),
        r#"<PackageReference Include="Alpha" />"#.to_owned(),
        format!("{simple}{simple}"),
        format!("{simple}{}", simple.replace("Include=\"Alpha\"", "Update=\"alpha\"")),
    ];
    for group in groups {
        for change in [update("Alpha", "1.2.0"), uninstall("Alpha")] {
            // Act
            let result = changed(&project_with(&format!("<ItemGroup>{group}</ItemGroup>")), &[change]);

            // Assert
            assert!(matches!(result, Err(PackageReferencesError::NotSimple { .. })), "unexpected result for {group}: {result:?}");
        }
    }
}

/// Covers NUGET-057: a range and a floating version are not updated, but uninstalled.
#[test]
fn with_changes_when_the_version_is_a_range_should_only_uninstall() {
    for version in ["[1.0,2.0)", "1.*", "[1.0.0]"] {
        // Arrange
        let text = WITH_REFERENCES.replace("1.0.0", version);

        // Act
        let updated = changed(&text, &[update("Alpha", "1.2.0")]);
        let uninstalled = changed(&text, &[uninstall("Alpha")]);

        // Assert
        assert!(matches!(updated, Err(PackageReferencesError::VersionRange { .. })), "unexpected result for {version}: {updated:?}");
        assert!(uninstalled.is_ok_and(|without| !without.contains("Alpha")));
    }
}

/// Covers NUGET-057: the reference is in an imported file.
#[test]
fn with_changes_when_the_file_does_not_name_the_package_should_refuse() {
    // Act
    let result = changed(WITH_REFERENCES, &[uninstall("Beta")]);

    // Assert
    let error = result.expect_err("the file does not name the package");
    assert_eq!(error, PackageReferencesError::NotNamed { path: PROJECT.into(), package: "Beta".to_owned() });
    assert!(error.to_string().contains("Beta") && error.to_string().contains("Shop.csproj"), "unexpected text: {error}");
}

/// A second entry for a package would make two versions of it.
#[test]
fn with_changes_when_the_package_to_install_is_named_should_refuse() {
    // Act
    let result = changed(WITH_REFERENCES, &[install("ALPHA", "1.0.0")]);

    // Assert
    assert!(matches!(result, Err(PackageReferencesError::AlreadyNamed { .. })), "unexpected result: {result:?}");
}

/// What a source has said goes into a file that MSBuild runs, so nothing but names and versions gets there.
#[test]
fn with_changes_when_the_name_or_the_version_is_hostile_should_refuse() {
    let changes = [
        install("Beta\" /><Exec Command=\"x", "1.0.0"),
        install("$(Beta)", "1.0.0"),
        install("", "1.0.0"),
        install("Beta", "1.0.0\" Condition=\"x"),
        install("Beta", "[1.0,2.0)"),
        install("Beta", "1.*"),
        update("Alpha", "$(Version)"),
        update("Alpha", ""),
    ];
    for change in changes {
        // Act
        let result = changed(WITH_REFERENCES, slice::from_ref(&change));

        // Assert
        assert!(matches!(result, Err(PackageReferencesError::Unwritable { .. })), "unexpected result for {change:?}: {result:?}");
    }
}

/// Covers NUGET-053: a file that cannot be read as a project is not changed.
#[test]
fn parse_when_the_text_is_no_project_should_return_what_is_wrong() {
    for text in ["", "not xml", "<Other />", "<Project><ItemGroup></Project>", "<Project>"] {
        // Act
        let result = PackageReferences::parse(Path::new(PROJECT), text);

        // Assert
        assert!(matches!(result, Err(PackageReferencesError::NotAProject { .. })), "unexpected result for {text:?}: {result:?}");
    }
}
