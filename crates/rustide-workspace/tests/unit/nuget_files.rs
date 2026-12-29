//! Unit tests for [`NugetFiles`].

use rustide_text::EncodingDetection;

use crate::{ConfiguredMapping, MoveDirection, NugetChange, NugetFile, NugetFiles, NugetFilesError};

/// The file of the user, with an odd layout, a comment and an account.
const USER: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n",
    "<configuration>\r\n",
    "    <!-- mine -->\r\n",
    "    <packageSources>\r\n",
    "        <add key=\"nuget.org\"   value=\"https://api.nuget.org/v3/index.json\" protocolVersion=\"3\" />\r\n",
    "        <add key=\"My Feed\" value=\"https://packages.invalid/v3\" />\r\n",
    "        <add key=\"Local\" value=\"D:\\Packages\" />\r\n",
    "    </packageSources>\r\n",
    "    <packageSourceCredentials>\r\n",
    "        <My_x0020_Feed>\r\n",
    "            <add key=\"Username\" value=\"ann\" />\r\n",
    "            <add key=\"ClearTextPassword\" value=\"word-secret\" />\r\n",
    "        </My_x0020_Feed>\r\n",
    "    </packageSourceCredentials>\r\n",
    "</configuration>\r\n",
);

/// A file for the whole computer.
const COMPUTER: &str = r#"<configuration><packageSources><add key="Company" value="https://company.invalid/v3" /></packageSources></configuration>"#;

/// Returns the files with `texts`, the one with the highest priority first, and that of the computer behind them.
fn files(texts: &[&str]) -> NugetFiles {
    let own = texts.iter().enumerate().map(|(number, text)| NugetFile {
        path: format!("D:/{number}/nuget.config").into(),
        is_machine_wide: false,
        text: (*text).to_owned(),
    });
    let computer = NugetFile { path: "D:/all/Company.Config".into(), is_machine_wide: true, text: COMPUTER.to_owned() };
    NugetFiles::new(own.chain([computer]).collect()).expect("the files are valid")
}

/// Returns the names of the sources, each with whether it is on.
fn names(files: &NugetFiles) -> Vec<(String, bool)> {
    files.sources().into_iter().map(|source| (source.name, source.is_enabled)).collect()
}

/// Returns the text of the file `number`.
fn text(files: &NugetFiles, number: usize) -> &str {
    &files.files().get(number).expect("the file is there").text
}

/// Returns the change that adds the source `name` at `address`.
fn add(name: &str, address: &str) -> NugetChange {
    NugetChange::Add { name: name.to_owned(), address: address.to_owned() }
}

/// Returns the change that gives `name` the name `new_name` and the address `address`.
fn change(name: &str, new_name: &str, address: Option<&str>) -> NugetChange {
    NugetChange::Change { name: name.to_owned(), new_name: new_name.to_owned(), address: address.map(str::to_owned) }
}

/// Returns the change that switches `name`.
fn switch(name: &str, is_enabled: bool) -> NugetChange {
    NugetChange::Switch { name: name.to_owned(), is_enabled }
}

/// Covers OPTNUGET-013: what several files say together, with `clear`, an entry said twice and one switched off elsewhere.
#[test]
fn sources_when_several_files_count_should_join_them_as_nuget_does() {
    let closer = r#"<configuration><packageSources><add key="LOCAL" value="E:\Other" /></packageSources><disabledPackageSources><add key="my feed" value="true" /></disabledPackageSources></configuration>"#;
    let clearing = r#"<configuration><packageSources><clear /><add key="Only" value="E:\Only" /></packageSources></configuration>"#;
    let cases: [(&str, &[(&str, bool)]); 2] =
        [(closer, &[("Company", true), ("nuget.org", true), ("My Feed", false), ("LOCAL", true)]), (clearing, &[("Only", true)])];
    for (closest, expected) in cases {
        // Act
        let sources = names(&files(&[closest, USER]));

        // Assert
        let expected: Vec<(String, bool)> = expected.iter().map(|(name, is_enabled)| ((*name).to_owned(), *is_enabled)).collect();
        assert_eq!(sources, expected, "file: {closest}");
    }
}

/// Covers OPTNUGET-013 and OPTNUGET-014: one line is added to the file of the user, and nothing else changes.
#[test]
fn with_change_when_a_source_is_added_should_add_one_line_only() {
    // Arrange
    let before = files(&["<configuration />", USER]);

    // Act
    let after = before.with_change(&add("  A & B ", "https://new.invalid/v3?a=1&b=2")).expect("the source is new");

    // Assert
    let line = "        <add key=\"A &amp; B\" value=\"https://new.invalid/v3?a=1&amp;b=2\" />\r\n";
    assert_eq!(text(&after, 1), USER.replace("    </packageSources>\r\n", &format!("{line}    </packageSources>\r\n")));
    let written: Vec<&str> = after.changes_since(&before).map(|(_, earlier)| earlier).collect();
    assert_eq!(written, [USER]);
}

/// Covers OPTNUGET-013: a file that clears the sources of the others gets a new one, because it would not count in another.
#[test]
fn with_change_when_a_closer_file_clears_the_sources_should_add_there() {
    // Arrange
    let clearing = r#"<configuration><packageSources><clear /></packageSources></configuration>"#;
    let before = files(&[clearing, USER]);

    // Act
    let after = before.with_change(&add("New", r"D:\New")).expect("the source is new");

    // Assert
    assert_eq!((names(&after), text(&after, 1)), (vec![("New".to_owned(), true)], USER));
}

/// Covers OPTNUGET-013: a section that is missing is made, also in a file that has no content yet.
#[test]
fn with_change_when_the_section_is_missing_should_create_it() {
    for empty in ["<configuration />", "<configuration></configuration>", "<configuration>\n</configuration>\n"] {
        // Act
        let after = files(&[empty]).with_change(&add("New", r"D:\New"));

        // Assert
        assert_eq!(names(&after.expect("the source is new")), [("Company".to_owned(), true), ("New".to_owned(), true)], "file: {empty}");
    }
}

/// Covers OPTNUGET-014, OPTNUGET-015 and OPTNUGET-020: what cannot be done says why, and nothing changes.
#[test]
fn with_change_when_it_cannot_be_made_should_say_why() {
    let kept = || NugetFilesError::AccountKept { file: "nuget.config".to_owned() };
    let without_source = USER.replace("        <add key=\"My Feed\" value=\"https://packages.invalid/v3\" />\r\n", "");
    let cases = [
        (USER, add("", r"D:\New"), NugetFilesError::NoName),
        (USER, add("two\nlines", r"D:\New"), NugetFilesError::NoName),
        (USER, add("LOCAL", r"D:\New"), NugetFilesError::KnownName),
        (USER, add("New", "Packages"), NugetFilesError::NoAddress),
        (USER, change("Local", "nuget.org", None), NugetFilesError::KnownName),
        (USER, change("Company", "Other", None), NugetFilesError::MachineWide),
        (USER, change("Unknown", "Other", None), NugetFilesError::UnknownSource),
        (USER, change("My Feed", "My Feed", Some("https://other.invalid/v3")), kept()),
        (&without_source, add("my feed", "https://other.invalid/v3"), kept()),
        (&without_source, change("Local", "My Feed", None), kept()),
        (USER, NugetChange::Remove { name: "Company".to_owned() }, NugetFilesError::MachineWide),
        (USER, NugetChange::Move { name: "nuget.org".to_owned(), direction: MoveDirection::Up }, NugetFilesError::NoPlace),
        (USER, NugetChange::Move { name: "Local".to_owned(), direction: MoveDirection::Down }, NugetFilesError::NoPlace),
        (USER, NugetChange::Map { pattern: "a*b".to_owned(), sources: vec!["Local".to_owned()] }, NugetFilesError::NoPattern),
        (USER, NugetChange::Map { pattern: "A.*".to_owned(), sources: Vec::new() }, NugetFilesError::NoSourceChosen),
        (USER, NugetChange::Unmap { pattern: "A.*".to_owned() }, NugetFilesError::UnknownPattern),
    ];
    for (user, wanted, expected) in cases {
        // Act
        let result = files(&[user]).with_change(&wanted);

        // Assert
        assert_eq!(result, Err(expected), "change: {wanted:?}");
    }
}

/// Covers OPTNUGET-015: the account, the switch and the mapping go along with a new name, and the account stays as it is.
#[test]
fn with_change_when_a_source_is_renamed_should_rename_it_everywhere() {
    // Arrange
    let before = files(&[USER])
        .with_change(&switch("My Feed", false))
        .and_then(|files| files.with_change(&NugetChange::Map { pattern: "A.*".to_owned(), sources: vec!["My Feed".to_owned()] }))
        .expect("the source is there");

    // Act
    let after = before.with_change(&change("my feed", "New/Name", None)).expect("the name is new");

    // Assert
    let expected = text(&before, 0).replace("My Feed", "New/Name").replace("My_x0020_Feed", "New_x002F_Name");
    assert_eq!(text(&after, 0), expected);
    assert_eq!(after.mappings(), [ConfiguredMapping { pattern: "A.*".to_owned(), sources: vec!["New/Name".to_owned()] }]);
}

/// Covers OPTNUGET-020: an address is shown without its account, and written with it when the server stays.
#[test]
fn with_change_when_the_address_holds_an_account_should_keep_it() {
    // Arrange
    let user = USER.replace("https://packages.invalid/v3", "https://eve:hidden@packages.invalid/v3");
    let before = files(&[&user]);

    // Act
    let after = before.with_change(&change("My Feed", "My Feed", Some("https://packages.invalid/v4"))).expect("the server is the same");
    let elsewhere = files(&[&user.replace("My_x0020_Feed", "Other")]).with_change(&change("My Feed", "My Feed", Some("https://other.invalid")));

    // Assert
    assert_eq!(text(&after, 0), user.replace("@packages.invalid/v3", "@packages.invalid/v4"));
    assert!(after.sources().iter().all(|source| !source.shown_address().contains("hidden")));
    assert_eq!(elsewhere, Err(NugetFilesError::AccountKept { file: "nuget.config".to_owned() }));
}

/// Covers OPTNUGET-016: a source goes from every file, and its account stays.
#[test]
fn with_change_when_a_source_is_removed_should_keep_its_account() {
    // Act
    let after = files(&[USER, USER]).with_change(&NugetChange::Remove { name: "MY FEED".to_owned() }).expect("the source is there");

    // Assert
    let expected = USER.replace("        <add key=\"My Feed\" value=\"https://packages.invalid/v3\" />\r\n", "");
    assert_eq!((text(&after, 0), text(&after, 1)), (expected.as_str(), expected.as_str()));
}

/// Covers OPTNUGET-017: a source of the whole computer is switched in the file of the user, and switching back leaves no entry.
#[test]
fn with_change_when_a_source_is_switched_should_write_to_the_file_of_the_user() {
    for name in ["Company", "Local"] {
        // Act
        let off = files(&[USER]).with_change(&switch(name, false)).expect("the source is there");
        let on = off.with_change(&switch(name, true)).expect("the source is there");

        // Assert
        let is_on = |files: &NugetFiles| files.sources().into_iter().find(|source| source.name == name).map(|source| source.is_enabled);
        assert_eq!((is_on(&off), is_on(&on)), (Some(false), Some(true)), "source: {name}");
        assert!(text(&off, 0).contains(&format!(r#"<add key="{name}" value="true" />"#)), "source: {name}");
        assert_eq!(text(&off, 1), COMPUTER, "source: {name}");
        assert!(!text(&on, 0).contains(&format!(r#"<add key="{name}" value="true" />"#)), "source: {name}");
    }
}

/// Covers OPTNUGET-018: two lines change places with everything that is in them.
#[test]
fn with_change_when_a_source_moves_should_swap_it_with_its_neighbor() {
    // Arrange
    let before = files(&[USER]);
    let moved = |name: &str, direction| NugetChange::Move { name: name.to_owned(), direction };

    // Act
    let up = before.with_change(&moved("My Feed", MoveDirection::Up)).expect("there is a place");
    let back = up.with_change(&moved("My Feed", MoveDirection::Down)).expect("there is a place");

    // Assert
    let order: Vec<String> = names(&up).into_iter().map(|(name, _)| name).collect();
    assert_eq!(order, ["Company", "My Feed", "nuget.org", "Local"]);
    assert_eq!(text(&back, 0), USER);
}

/// Covers OPTNUGET-018: the order of the files decides, so a source does not move past one of another file.
#[test]
fn with_change_when_the_neighbor_is_in_another_file_should_refuse() {
    // Arrange
    let closer = r#"<configuration><packageSources><add key="Close" value="E:\Close" /></packageSources></configuration>"#;

    // Act
    let result = files(&[closer, USER]).with_change(&NugetChange::Move { name: "Close".to_owned(), direction: MoveDirection::Up });

    // Assert
    assert_eq!(result, Err(NugetFilesError::OtherFile));
}

/// Covers OPTNUGET-031 and OPTNUGET-032: patterns are added once per source, and a source without one leaves the mapping.
#[test]
fn with_change_when_patterns_are_mapped_and_taken_out_should_follow() {
    // Arrange
    let map =
        |pattern: &str, sources: &[&str]| NugetChange::Map { pattern: pattern.to_owned(), sources: sources.iter().map(|name| (*name).to_owned()).collect() };
    let unmap = |pattern: &str| NugetChange::Unmap { pattern: pattern.to_owned() };

    // Act
    let mapped = [map("*", &["nuget.org"]), map("Own.*", &["Local", "nuget.org"]), map("own.*", &["Local"])]
        .iter()
        .try_fold(files(&[USER]), |files, wanted| files.with_change(wanted))
        .expect("the sources are there");
    let reduced = mapped.with_change(&unmap("OWN.*")).expect("the pattern is there");

    // Assert
    let mapping =
        |pattern: &str, sources: &[&str]| ConfiguredMapping { pattern: pattern.to_owned(), sources: sources.iter().map(|name| (*name).to_owned()).collect() };
    assert_eq!(mapped.mappings(), [mapping("*", &["nuget.org"]), mapping("Own.*", &["nuget.org", "Local"])]);
    assert_eq!(reduced.mappings(), [mapping("*", &["nuget.org"])]);
    assert!(!text(&reduced, 0).contains(r#"<packageSource key="Local">"#));
}

/// Covers OPTNUGET-019 and OPTNUGET-020: a file that is no configuration is refused, by its name and without anything of what it says.
#[test]
fn new_when_a_file_is_broken_should_name_only_the_file() {
    for broken in ["", "no xml word-secret", "<configuration><packageSources word-secret</configuration>", "<project>word-secret</project>", "<configuration>"]
    {
        // Arrange
        let file = NugetFile { path: "D:/ann/nuget.config".into(), is_machine_wide: false, text: broken.to_owned() };

        // Act
        let result = NugetFiles::new(vec![file]);

        // Assert
        let error = result.expect_err("the file is broken");
        assert_eq!(error, NugetFilesError::Broken { file: "nuget.config".to_owned() }, "file: {broken}");
        assert!(!error.to_string().contains("ann") && !error.to_string().contains("word-secret"), "file: {broken}");
    }
}

/// Covers OPTNUGET-019.
#[test]
fn read_when_a_file_is_missing_should_name_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");

    // Act
    let result = NugetFiles::read(vec![(folder.path().join("nuget.config"), false)], EncodingDetection::default());

    // Assert
    assert!(matches!(result, Err(NugetFilesError::Unreadable { file, .. }) if file == "nuget.config"));
}

/// Covers OPTNUGET-020: nothing that is logged with `Debug` holds an address or a password.
#[test]
fn debug_when_files_hold_a_password_should_not_tell_it() {
    // Arrange
    let files = files(&[USER]);

    // Act
    let logged = format!("{files:?} {:?} {:?}", files.sources(), add("New", "https://eve:word-secret@new.invalid"));

    // Assert
    assert!(!logged.contains("word-secret") && !logged.contains("invalid"), "unexpected: {logged}");
}
