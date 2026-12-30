//! Unit tests for [`PackageReferences`].

use std::{path::Path, slice};

use rustide_host_protocol::{PackageChange, PackageIdentity};

use crate::{ChangedPackageFiles, PackageFileNote, PackageReferences, PackageReferencesError};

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
    Ok(PackageReferences::parse(Path::new(PROJECT), text)?.with_changes(changes)?.project_text)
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

/// Covers NUGET-057: a version that is a property, `VersionOverride` without central versions, an `Update` entry, and a package that is referenced twice.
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

/// Covers NUGET-057: one plain version takes the place of a range or a floating version, and that is told.
#[test]
fn with_changes_when_the_version_is_a_range_should_replace_it_by_one_version() {
    for version in ["[1.0,2.0)", "1.*", "[1.0.0]"] {
        // Arrange
        let text = WITH_REFERENCES.replace("1.0.0", version);
        let references = PackageReferences::parse(Path::new(PROJECT), &text).expect("the text is that of a project");

        // Act
        let result = references.with_changes(&[update("Alpha", "1.2.0")]);

        // Assert
        let note = PackageFileNote::RangeReplaced { package: "Alpha".to_owned(), range: version.to_owned(), version: "1.2.0".to_owned() };
        assert_eq!(result, Ok(ChangedPackageFiles { project_text: WITH_REFERENCES.replace("1.0.0", "1.2.0"), central_text: None, notes: vec![note] }));
    }
}

/// Covers NUGET-057: a range does not stand against uninstalling.
#[test]
fn with_changes_when_a_package_with_a_range_goes_should_take_its_reference_out() {
    // Act
    let result = changed(&WITH_REFERENCES.replace("1.0.0", "[1.0,2.0)"), &[uninstall("Alpha")]);

    // Assert
    assert!(result.is_ok_and(|without| !without.contains("Alpha")));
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

/// The central file of these tests.
const CENTRAL: &str = if cfg!(windows) { r"C:\Shop\Directory.Packages.props" } else { "/shop/Directory.Packages.props" };

/// A central file with the versions of two packages.
const CENTRAL_VERSIONS: &str = r#"<Project>
  <PropertyGroup>
    <ManagePackageVersionsCentrally>true</ManagePackageVersionsCentrally>
  </PropertyGroup>
  <ItemGroup>
    <PackageVersion Include="Alpha" Version="1.0.0" />
    <PackageVersion Include="Gamma" Version="3.0.0" />
  </ItemGroup>
</Project>
"#;

/// Returns the project of [`WITH_REFERENCES`] without versions.
fn central_project() -> String {
    WITH_REFERENCES.replace(" Version=\"1.0.0\"", "").replace(" Version=\"3.0.0\"", "")
}

/// Returns `project` and `central` after `changes`.
fn changed_centrally(project: &str, central: &str, changes: &[PackageChange]) -> Result<ChangedPackageFiles, PackageReferencesError> {
    PackageReferences::parse(Path::new(PROJECT), project)?.with_central_versions(Path::new(CENTRAL), central)?.with_changes(changes)
}

/// Covers NUGET-057: an update changes the central file alone.
#[test]
fn with_changes_when_the_version_is_central_should_update_it_there() {
    // Act
    let result = changed_centrally(&central_project(), CENTRAL_VERSIONS, &[update("alpha", "1.2.0")]);

    // Assert
    let note = PackageFileNote::CentralVersionChanged { package: "alpha".to_owned(), former: Some("1.0.0".to_owned()), version: "1.2.0".to_owned() };
    let central_text = Some(CENTRAL_VERSIONS.replace("1.0.0", "1.2.0"));
    assert_eq!(result, Ok(ChangedPackageFiles { project_text: central_project(), central_text, notes: vec![note] }));
}

/// Covers NUGET-057: a range in the central file is replaced like one in a project.
#[test]
fn with_changes_when_the_central_version_is_a_range_should_replace_it_and_tell_both() {
    // Act
    let result = changed_centrally(&central_project(), &CENTRAL_VERSIONS.replace("1.0.0", "1.*"), &[update("Alpha", "1.2.0")]);

    // Assert
    let result = result.expect("a range is a simple case");
    assert_eq!(result.central_text, Some(CENTRAL_VERSIONS.replace("1.0.0", "1.2.0")));
    assert!(matches!(result.notes.as_slice(), [PackageFileNote::RangeReplaced { .. }, PackageFileNote::CentralVersionChanged { .. }]), "{:?}", result.notes);
}

/// Covers NUGET-054 and NUGET-057: a new package gets its version there and a reference without one here, each in the order of the names.
#[test]
fn with_changes_when_the_central_file_does_not_name_a_new_package_should_add_it_to_both_files() {
    // Act
    let result = changed_centrally(&central_project(), CENTRAL_VERSIONS, &[install("Beta", "2.0.0")]).expect("the package can be installed");

    // Assert
    let gamma = "    <PackageReference Include=\"Gamma\"";
    assert_eq!(result.project_text, central_project().replace(gamma, &format!("    <PackageReference Include=\"Beta\" />\n{gamma}")));
    let central_gamma = "    <PackageVersion Include=\"Gamma\"";
    let expected = CENTRAL_VERSIONS.replace(central_gamma, &format!("    <PackageVersion Include=\"Beta\" Version=\"2.0.0\" />\n{central_gamma}"));
    assert_eq!(result.central_text, Some(expected));
    assert_eq!(result.notes, [PackageFileNote::CentralVersionChanged { package: "Beta".to_owned(), former: None, version: "2.0.0".to_owned() }]);
}

/// Covers NUGET-057: a version that is in the central file already stays, whichever was chosen.
#[test]
fn with_changes_when_the_central_file_names_a_new_package_should_add_the_reference_alone() {
    // Act
    let result = changed_centrally(WITHOUT_REFERENCES, CENTRAL_VERSIONS, &[install("Alpha", "2.0.0")]).expect("the package can be installed");

    // Assert
    assert!(result.project_text.contains("<PackageReference Include=\"Alpha\" />"), "unexpected reference: {}", result.project_text);
    assert_eq!(result.central_text, None);
    let note = PackageFileNote::CentralVersionKept { package: "Alpha".to_owned(), version: "1.0.0".to_owned(), chosen: "2.0.0".to_owned() };
    assert_eq!(result.notes, [note]);
}

/// Covers NUGET-057: the central version stays when a project does not need it any more.
#[test]
fn with_changes_when_a_package_with_a_central_version_goes_should_leave_the_central_file() {
    // Act
    let result = changed_centrally(&central_project(), CENTRAL_VERSIONS, &[uninstall("Gamma")]).expect("the package can be uninstalled");

    // Assert
    assert!(!result.project_text.contains("Gamma"), "the reference is left: {}", result.project_text);
    assert_eq!((result.central_text, result.notes), (None, Vec::new()));
}

/// Covers NUGET-057: a version of its own is changed in the project, however it is written, and nothing central.
#[test]
fn with_changes_when_the_project_overrides_the_version_should_change_it_in_the_project() {
    let ways = [
        "<PackageReference Include=\"Alpha\" VersionOverride=\"1.1.0\" />",
        "<PackageReference Include=\"Alpha\"><VersionOverride>1.1.0</VersionOverride></PackageReference>",
    ];
    for way in ways {
        // Arrange
        let project = project_with(&format!("<ItemGroup>{way}</ItemGroup>"));

        // Act
        let result = changed_centrally(&project, CENTRAL_VERSIONS, &[update("Alpha", "1.2.0")]);

        // Assert
        assert_eq!(result, Ok(ChangedPackageFiles { project_text: project.replace("1.1.0", "1.2.0"), central_text: None, notes: Vec::new() }));
    }
}

/// Covers NUGET-057: what is no simple case in the central file or the project is refused, and the message names the file.
#[test]
fn with_changes_when_the_central_entry_is_no_simple_case_should_refuse_and_name_the_file() {
    let entry = "<PackageVersion Include=\"Alpha\" Version=\"1.0.0\" />";
    let central_cases = [
        ("a property", CENTRAL_VERSIONS.replace("1.0.0", "$(AlphaVersion)")),
        ("a condition", CENTRAL_VERSIONS.replace(entry, &entry.replace(" />", " Condition=\"'$(OS)' == 'Unix'\" />"))),
        ("two entries", CENTRAL_VERSIONS.replace(entry, &format!("{entry}{entry}"))),
        ("no version", CENTRAL_VERSIONS.replace(entry, "<PackageVersion Include=\"Alpha\" />")),
    ];
    for (case, central) in central_cases {
        for (project, change) in [(central_project(), update("Alpha", "1.2.0")), (WITHOUT_REFERENCES.to_owned(), install("Alpha", "1.2.0"))] {
            // Act
            let result = changed_centrally(&project, &central, &[change]);

            // Assert
            let error = result.expect_err(case);
            assert!(error.to_string().contains("Directory.Packages.props"), "{case}: unexpected text: {error}");
        }
    }
}

/// Covers NUGET-057: a central version that an imported file has, and a reference with a version that central versions forbid.
#[test]
fn with_changes_when_the_version_is_somewhere_else_should_refuse() {
    // Act
    let imported = changed_centrally(&central_project().replace("Alpha", "Omega"), CENTRAL_VERSIONS, &[update("Omega", "1.2.0")]);
    let both = changed_centrally(WITH_REFERENCES, CENTRAL_VERSIONS, &[update("Alpha", "1.2.0")]);

    // Assert
    assert_eq!(imported, Err(PackageReferencesError::NotNamed { path: CENTRAL.into(), package: "Omega".to_owned() }));
    assert_eq!(both, Err(PackageReferencesError::NotSimple { path: PROJECT.into(), package: "Alpha".to_owned() }));
}

/// What a source has said goes into neither of the files but as a name and a version.
#[test]
fn with_changes_when_the_versions_are_central_and_the_package_is_hostile_should_refuse() {
    for change in [install("Beta\" /><Exec Command=\"x", "1.0.0"), install("Beta", "$(X)"), update("Alpha", "1.0.0\" Condition=\"x"), install("Alpha", "1.*")] {
        // Act
        let result = changed_centrally(WITHOUT_REFERENCES, CENTRAL_VERSIONS, slice::from_ref(&change));

        // Assert
        assert!(result.is_err(), "unexpected result for {change:?}: {result:?}");
    }
}

/// Covers NUGET-057: a central file that cannot be read is named.
#[test]
fn with_central_versions_when_the_text_is_no_project_should_name_the_file() {
    // Arrange
    let references = PackageReferences::parse(Path::new(PROJECT), WITH_REFERENCES).expect("the text is that of a project");

    // Act
    let result = references.with_central_versions(Path::new(CENTRAL), "not xml");

    // Assert
    assert!(matches!(&result, Err(PackageReferencesError::NotAProject { path, .. }) if path == Path::new(CENTRAL)), "unexpected result: {result:?}");
}

/// Covers NUGET-022 and NUGET-057: what counts as one version.
#[test]
fn is_plain_version_when_called_should_tell_one_version_from_a_range() {
    let cases = [("1.0.0", true), ("2.0.0-rc.1+build", true), ("[1.0.0]", false), ("[1.0,2.0)", false), ("1.*", false), ("$(Version)", false), ("", false)];
    for (version, expected) in cases {
        // Act
        let is_plain = PackageReferences::is_plain_version(version);

        // Assert
        assert_eq!(is_plain, expected, "{version}");
    }
}
