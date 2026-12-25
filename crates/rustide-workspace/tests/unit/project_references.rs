//! Unit tests for [`ProjectReferences`].

use std::path::{Path, PathBuf};

use crate::{ProjectReferences, ProjectReferencesError};

/// The folder of the solution that the paths of these tests are in.
const SOLUTION: &str = if cfg!(windows) { r"C:\Water" } else { "/water" };

/// A project file as a new project has it, with one reference in a group of its own.
const WITH_ONE_REFERENCE: &str = r#"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <OutputType>Exe</OutputType>
  </PropertyGroup>

  <ItemGroup>
    <ProjectReference Include="..\River.Core\River.Core.csproj" />
  </ItemGroup>

</Project>
"#;

/// The same project file before it had a reference.
const WITHOUT_REFERENCES: &str = r#"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <OutputType>Exe</OutputType>
  </PropertyGroup>

</Project>
"#;

/// Returns the path of the project file of the project `name` in the solution.
fn project(name: &str) -> PathBuf {
    Path::new(SOLUTION).join(name).join(format!("{name}.csproj"))
}

/// Returns `text`, which is the project file of `River.Gate`, after `added` were added and `removed` were removed.
fn changed(text: &str, added: &[&str], removed: &[&str]) -> Result<String, ProjectReferencesError> {
    let paths = |names: &[&str]| names.iter().map(|name| project(name)).collect::<Vec<PathBuf>>();
    ProjectReferences::parse(&project("River.Gate"), text)?.with_change(&paths(added), &paths(removed))
}

/// Returns whether `text`, which is the project file of `River.Gate`, names the project `name`.
fn names(text: &str, name: &str) -> bool {
    ProjectReferences::parse(&project("River.Gate"), text).expect("the project text is valid").names(&project(name))
}

/// Covers REFS-007.
#[test]
fn with_change_when_the_file_has_no_references_should_add_one_group_at_the_end_sorted_by_path() {
    // Act
    let result = changed(WITHOUT_REFERENCES, &["River.Maps", "River.Core"], &[]).expect("the references can be added");

    // Assert
    let expected = r#"<Project Sdk="Microsoft.NET.Sdk">

  <PropertyGroup>
    <OutputType>Exe</OutputType>
  </PropertyGroup>

  <ItemGroup>
    <ProjectReference Include="..\River.Core\River.Core.csproj" />
    <ProjectReference Include="..\River.Maps\River.Maps.csproj" />
  </ItemGroup>

</Project>
"#;
    assert_eq!(result, expected);
}

/// Covers REFS-007: new entries join the group that has project references already.
#[test]
fn with_change_when_a_group_has_references_should_add_to_that_group() {
    // Act
    let result = changed(WITH_ONE_REFERENCE, &["River.Maps"], &[]).expect("the reference can be added");

    // Assert
    let first = "    <ProjectReference Include=\"..\\River.Core\\River.Core.csproj\" />\n";
    let second = "    <ProjectReference Include=\"..\\River.Maps\\River.Maps.csproj\" />\n";
    assert_eq!(result, WITH_ONE_REFERENCE.replace(first, &format!("{first}{second}")));
}

/// Covers REFS-007 and FILEOP-090: what does not concern the reference stays byte for byte.
#[test]
fn with_change_when_the_file_has_its_own_style_should_copy_it_and_keep_everything_else() {
    let tabs = "<Project>\r\n\t<!-- ours -->\r\n\t<ItemGroup  Label='x' >\r\n\t\t<ProjectReference  Include='..\\A\\A.csproj'/> <!-- why -->\r\n\t</ItemGroup>\r\n</Project>";
    let added_to_tabs = "\r\n\t\t<ProjectReference Include=\"..\\River.Core\\River.Core.csproj\" />";
    let in_one_line = r#"<Project><ItemGroup><ProjectReference Include="..\A\A.csproj" /></ItemGroup></Project>"#;
    let with_slashes = "<Project>\n  <ItemGroup>\n    <ProjectReference Include=\"../A/A.csproj\" />\n  </ItemGroup>\n</Project>\n";
    let last_in_line = "<Project>\n  <ItemGroup>\n    <ProjectReference Include=\"..\\A\\A.csproj\" /></ItemGroup>\n</Project>\n";
    let cases = [
        ("tabs, CRLF and a comment", tabs, tabs.replace("<!-- why -->", &format!("<!-- why -->{added_to_tabs}"))),
        ("one line", in_one_line, in_one_line.replace("</ItemGroup>", "<ProjectReference Include=\"..\\River.Core\\River.Core.csproj\" /></ItemGroup>")),
        ("slashes", with_slashes, with_slashes.replace("A.csproj\" />", "A.csproj\" />\n    <ProjectReference Include=\"../River.Core/River.Core.csproj\" />")),
        (
            "the group closes in the line of the last entry",
            last_in_line,
            last_in_line.replace("A.csproj\" />", "A.csproj\" />\n    <ProjectReference Include=\"..\\River.Core\\River.Core.csproj\" />"),
        ),
    ];
    for (case, text, expected) in cases {
        // Act
        let result = changed(text, &["River.Core"], &[]);

        // Assert
        assert_eq!(result.as_deref(), Ok(expected.as_str()), "case: {case}");
    }
}

/// Covers REFS-007 and FILEOP-090: a new group looks like its neighbors.
#[test]
fn with_change_when_a_group_is_new_should_copy_the_layout_of_its_neighbors() {
    let entry = "<ProjectReference Include=\"..\\River.Core\\River.Core.csproj\" />";
    let cases = [
        ("an empty element", "<Project Sdk=\"X\" />\n", format!("<Project Sdk=\"X\">\n  <ItemGroup>\n    {entry}\n  </ItemGroup>\n</Project>\n")),
        ("nothing inside", "<Project></Project>", format!("<Project>\n  <ItemGroup>\n    {entry}\n  </ItemGroup>\n</Project>").replace('\n', system_break())),
        ("a line break inside", "<Project>\r\n</Project>", format!("<Project>\r\n  <ItemGroup>\r\n    {entry}\r\n  </ItemGroup>\r\n</Project>")),
        ("one line", "<Project><PropertyGroup /></Project>", format!("<Project><PropertyGroup /><ItemGroup>{entry}</ItemGroup></Project>")),
        (
            "four spaces and no blank lines",
            "<Project>\n    <PropertyGroup>\n        <A>1</A>\n    </PropertyGroup>\n</Project>\n",
            format!("<Project>\n    <PropertyGroup>\n        <A>1</A>\n    </PropertyGroup>\n    <ItemGroup>\n        {entry}\n    </ItemGroup>\n</Project>\n"),
        ),
        (
            "a comment at the end",
            "<Project>\n\t<PropertyGroup />\n\t<!-- end -->\n</Project>\n",
            format!("<Project>\n\t<PropertyGroup />\n\t<!-- end -->\n\t<ItemGroup>\n\t\t{entry}\n\t</ItemGroup>\n</Project>\n"),
        ),
    ];
    for (case, text, expected) in cases {
        // Act
        let result = changed(text, &["River.Core"], &[]);

        // Assert
        assert_eq!(result.as_deref(), Ok(expected.as_str()), "case: {case}");
    }
}

/// Covers REFS-012: neither a condition nor a target gets a new entry.
#[test]
fn with_change_when_references_stand_under_a_condition_or_in_a_target_should_add_a_group_of_its_own() {
    let bodies = [
        r#"  <ItemGroup Condition="'$(A)' == '1'">
    <ProjectReference Include="..\A\A.csproj" />
  </ItemGroup>"#,
        r#"  <Choose>
    <When Condition="'$(A)' == '1'">
      <ItemGroup>
        <ProjectReference Include="..\A\A.csproj" />
      </ItemGroup>
    </When>
  </Choose>"#,
        r#"  <Target Name="T">
    <ItemGroup>
      <ProjectReference Include="..\A\A.csproj" />
    </ItemGroup>
  </Target>"#,
    ];
    for body in bodies {
        // Act
        let result = changed(&format!("<Project>\n{body}\n</Project>\n"), &["River.Core"], &[]).expect("the reference can be added");

        // Assert
        let group = "  <ItemGroup>\n    <ProjectReference Include=\"..\\River.Core\\River.Core.csproj\" />\n  </ItemGroup>";
        assert_eq!(result, format!("<Project>\n{body}\n{group}\n</Project>\n"));
    }
}

/// Covers REFS-012 and FILEOP-090: the file stays the same when there is nothing to change.
#[test]
fn with_change_when_the_project_is_named_already_should_change_nothing() {
    let texts = [
        r#"<Project><ItemGroup><ProjectReference Include="..\River.Core\River.Core.csproj" /></ItemGroup></Project>"#,
        r#"<Project><ItemGroup><ProjectReference Include="../River.Core/./River.Core.csproj" /></ItemGroup></Project>"#,
        r#"<Project><ItemGroup><projectreference Include=" ..\X\..\River.Core\River%2ECore.csproj " /></ItemGroup></Project>"#,
        r#"<Project><ItemGroup Condition="'$(A)' == ''"><ProjectReference Include="..\River.Core\River.Core.csproj" /></ItemGroup></Project>"#,
        r#"<Project><ItemGroup><ProjectReference Include="..\A\A.csproj;..\River.Core\River.Core.csproj" /></ItemGroup></Project>"#,
    ];
    for text in texts {
        // Act
        let result = changed(text, &["River.Core"], &[]);

        // Assert
        assert_eq!(result.as_deref(), Ok(text));
        assert!(names(text, "River.Core"), "text: {text}");
    }
    assert_eq!(changed(WITH_ONE_REFERENCE, &[], &[]).as_deref(), Ok(WITH_ONE_REFERENCE));
}

/// Covers REFS-012: the letter case matters exactly where it does on the disk.
#[test]
fn names_when_the_letter_case_differs_should_follow_the_system() {
    // Arrange
    let text = r#"<Project><ItemGroup><ProjectReference Include="..\RIVER.CORE\river.core.csproj" /></ItemGroup></Project>"#;

    // Act
    let result = names(text, "River.Core");

    // Assert
    assert_eq!(result, rustide_platform::DISKS_USUALLY_IGNORE_CASE);
}

/// Covers REFS-012: what is no entry for a reference does not count.
#[test]
fn names_when_the_path_stands_elsewhere_should_return_false() {
    let texts = [
        r#"<Project><!-- <ItemGroup><ProjectReference Include="..\River.Core\River.Core.csproj" /></ItemGroup> --></Project>"#,
        r#"<Project><ItemGroup><ProjectReference Remove="..\River.Core\River.Core.csproj" /></ItemGroup></Project>"#,
        r#"<Project><ItemGroup><ProjectReference Update="..\River.Core\River.Core.csproj" /></ItemGroup></Project>"#,
        r#"<Project><ItemGroup><None Include="..\River.Core\River.Core.csproj" /></ItemGroup></Project>"#,
        r#"<Project><Target Name="T"><ItemGroup><ProjectReference Include="..\River.Core\River.Core.csproj" /></ItemGroup></Target></Project>"#,
        r#"<Project><PropertyGroup><X><![CDATA[<ProjectReference Include="..\River.Core\River.Core.csproj" />]]></X></PropertyGroup></Project>"#,
    ];
    for text in texts {
        // Act
        let result = names(text, "River.Core");

        // Assert
        assert!(!result, "text: {text}");
    }
}

/// Covers REFS-020 and FILEOP-091: the empty group goes too, with its blank line.
#[test]
fn with_change_when_the_last_reference_is_removed_should_remove_its_group() {
    // Act
    let result = changed(WITH_ONE_REFERENCE, &[], &["River.Core"]);

    // Assert
    assert_eq!(result.as_deref(), Ok(WITHOUT_REFERENCES));
}

/// Covers REFS-012 and FILEOP-090.
#[test]
fn with_change_when_a_reference_is_removed_should_take_out_its_entries_and_nothing_else() {
    let cases = [
        (
            "one of two",
            "<Project>\n  <ItemGroup>\n    <ProjectReference Include=\"..\\A\\A.csproj\" />\n    <ProjectReference Include=\"..\\River.Core\\River.Core.csproj\" />\n  </ItemGroup>\n</Project>\n",
            "<Project>\n  <ItemGroup>\n    <ProjectReference Include=\"..\\A\\A.csproj\" />\n  </ItemGroup>\n</Project>\n",
        ),
        (
            "with settings of its own, among other items",
            "<Project>\r\n\t<ItemGroup>\r\n\t\t<None Include=\"a\" />\r\n\t\t<ProjectReference Include='../River.Core/River.Core.csproj'>\r\n\t\t\t<PrivateAssets>all</PrivateAssets>\r\n\t\t</ProjectReference>\r\n\t</ItemGroup>\r\n</Project>",
            "<Project>\r\n\t<ItemGroup>\r\n\t\t<None Include=\"a\" />\r\n\t</ItemGroup>\r\n</Project>",
        ),
        (
            "twice, once under a condition",
            "<Project>\n  <ItemGroup>\n    <ProjectReference Include=\"..\\River.Core\\River.Core.csproj\" />\n    <X Include=\"x\" />\n  </ItemGroup>\n  <ItemGroup Condition=\"'$(A)' == '1'\">\n    <ProjectReference Include=\"..\\River.Core\\River.Core.csproj\" />\n  </ItemGroup>\n</Project>\n",
            "<Project>\n  <ItemGroup>\n    <X Include=\"x\" />\n  </ItemGroup>\n</Project>\n",
        ),
        (
            "one of several in one entry",
            "<Project><ItemGroup><ProjectReference Include=\"..\\A\\A.csproj; ..\\River.Core\\River.Core.csproj ;..\\R&amp;D\\B.csproj\" /></ItemGroup></Project>",
            "<Project><ItemGroup><ProjectReference Include=\"..\\A\\A.csproj;..\\R&amp;D\\B.csproj\" /></ItemGroup></Project>",
        ),
        (
            "a group that holds a comment stays",
            "<Project>\n  <ItemGroup>\n    <!-- ours -->\n    <ProjectReference Include=\"..\\River.Core\\River.Core.csproj\" />\n  </ItemGroup>\n</Project>\n",
            "<Project>\n  <ItemGroup>\n    <!-- ours -->\n  </ItemGroup>\n</Project>\n",
        ),
        ("one line", "<Project><ItemGroup><ProjectReference Include=\"..\\River.Core\\River.Core.csproj\" /></ItemGroup></Project>", "<Project></Project>"),
    ];
    for (case, text, expected) in cases {
        // Act
        let result = changed(text, &[], &["River.Core"]);

        // Assert
        assert_eq!(result.as_deref(), Ok(expected), "case: {case}");
    }
}

/// Covers REFS-006: both changes happen in one step, and the group stays for the new entry.
#[test]
fn with_change_when_one_is_added_and_the_only_other_removed_should_keep_the_group() {
    // Act
    let result = changed(WITH_ONE_REFERENCE, &["River.Maps"], &["River.Core"]);

    // Assert
    assert_eq!(result, Ok(WITH_ONE_REFERENCE.replace("River.Core", "River.Maps")));
}

/// Covers REFS-012 and REFS-021: what the file does not name cannot be taken out of it.
#[test]
fn with_change_when_the_file_does_not_name_the_project_should_say_so_and_change_nothing() {
    let by_property = r#"<Project><ItemGroup><ProjectReference Include="$(Root)\River.Core\River.Core.csproj" /></ItemGroup></Project>"#;
    let by_pattern = r#"<Project><ItemGroup><ProjectReference Include="..\River.*\*.csproj" /></ItemGroup></Project>"#;
    for (text, words) in [(WITHOUT_REFERENCES, "imports"), (by_property, "by hand"), (by_pattern, "by hand")] {
        // Act
        let error = changed(text, &["River.Maps"], &["River.Core"]).expect_err("nothing here names the project");

        // Assert
        let message = error.to_string();
        assert!(message.contains("River.Core") && message.contains("River.Gate.csproj") && message.contains(words), "message: {message}");
    }
}

/// Covers REFS-007: characters that mean something to MSBuild or XML are written so that they mean themselves.
#[test]
fn with_change_when_a_path_has_special_characters_should_write_what_is_read_back() {
    for name in ["R&D", "50%25", "a;b", "$(x)", "@(x)", "it's"] {
        // Act
        let text = changed(WITHOUT_REFERENCES, &[name], &[]).expect("the reference can be added");

        // Assert
        assert!(names(&text, name), "name: {name}, text: {text}");
        assert_eq!(changed(&text, &[], &[name]).as_deref(), Ok(WITHOUT_REFERENCES), "name: {name}");
    }
}

/// Covers REFS-012: there is no relative path to another drive.
#[cfg(windows)]
#[test]
fn with_change_when_the_project_is_on_another_drive_should_write_its_full_path() {
    // Arrange
    let references = ProjectReferences::parse(&project("River.Gate"), WITHOUT_REFERENCES).expect("the project text is valid");
    let elsewhere = PathBuf::from(r"E:\Lakes\Lakes.csproj");

    // Act
    let text = references.with_change(&[elsewhere], &[]).expect("the reference can be added");

    // Assert
    assert!(text.contains(r#"Include="E:\Lakes\Lakes.csproj""#), "text: {text}");
}

/// Covers REFS-007.
#[test]
fn with_change_when_the_project_is_in_a_folder_below_should_write_no_way_up() {
    // Arrange
    let references = ProjectReferences::parse(&project("River.Gate"), WITHOUT_REFERENCES).expect("the project text is valid");
    let below = Path::new(SOLUTION).join("River.Gate").join("Parts").join("Parts.csproj");

    // Act
    let text = references.with_change(&[below], &[]).expect("the reference can be added");

    // Assert
    assert!(text.contains(r#"Include="Parts\Parts.csproj""#), "text: {text}");
}

#[test]
fn parse_when_the_text_is_no_project_should_say_which_file_is_wrong() {
    for text in ["", "no project", "<Project><ItemGroup></Project>", "<Project>", "<Solution />", "<Project /><Project />"] {
        // Act
        let result = ProjectReferences::parse(&project("River.Gate"), text);

        // Assert
        let error = result.expect_err("the text is no project file");
        assert!(error.to_string().starts_with("River.Gate.csproj cannot be read as a project file"), "text: {text}, error: {error}");
    }
}

/// Returns the line break that a file without one gets.
fn system_break() -> &'static str {
    rustide_text::LineEnding::of_system().as_str()
}

/// Covers REFS-007: a byte order mark that was left at the beginning of the text moves nothing.
#[test]
fn with_change_when_the_text_begins_with_a_byte_order_mark_should_change_it_as_without_one() {
    // Arrange
    let folder = Path::new("water");
    let text = "<Project>\n  <ItemGroup>\n    <ProjectReference Include=\"../b/b.csproj\" />\n  </ItemGroup>\n</Project>\n";
    let changed = |before: &str| {
        let references = ProjectReferences::parse(&folder.join("a").join("a.csproj"), before)?;
        references.with_change(&[folder.join("c").join("c.csproj")], &[folder.join("b").join("b.csproj")])
    };

    // Act
    let (without_mark, with_mark) = (changed(text), changed(&format!("\u{feff}{text}")));

    // Assert
    assert!(without_mark.as_ref().is_ok_and(|written| written.contains("c.csproj")), "{without_mark:?}");
    assert_eq!(with_mark.ok(), without_mark.ok().map(|written| format!("\u{feff}{written}")));
}
