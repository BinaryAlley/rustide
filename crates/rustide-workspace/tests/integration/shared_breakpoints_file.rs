//! Integration tests for exported breakpoints (specs/debugger/breakpoints.md, BREAKPOINT-071 to BREAKPOINT-073), with what a file from anybody can hold.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use rustide_testkit::link_folder;
use rustide_workspace::{
    Breakpoint, BreakpointExpression, BreakpointId, ExpressionKind, KeptBreakpoints, SharedBreakpoints, SharedBreakpointsFile, SharedBreakpointsFileError,
    SourcePosition, shared_breakpoints_file_name,
};
use serde_json::{Value, json};

/// The folder of a solution and a place for exported files beside it.
struct SharedFolder {
    /// Both of them.
    root: tempfile::TempDir,
}

impl SharedFolder {
    /// Creates the folders.
    fn new() -> io::Result<Self> {
        let root = tempfile::tempdir()?;
        fs::create_dir_all(root.path().join("Shop/Source"))?;
        Ok(Self { root })
    }

    /// Returns the folder of the solution.
    fn solution(&self) -> PathBuf {
        self.root.path().join("Shop")
    }

    /// Returns the exported file.
    fn file(&self) -> SharedBreakpointsFile {
        SharedBreakpointsFile::new(self.path(), self.solution())
    }

    /// Returns the path of the exported file.
    fn path(&self) -> PathBuf {
        self.root.path().join("shared.json")
    }

    /// Reads the file after `content` was written into it.
    fn read(&self, content: impl AsRef<[u8]>) -> Result<SharedBreakpoints, SharedBreakpointsFileError> {
        fs::write(self.path(), content).map_err(|error| SharedBreakpointsFileError::Unreadable { reason: error.to_string() })?;
        self.file().read()
    }

    /// Reads the file with one breakpoint in each of `files`, and returns the paths that were taken and how many were left out.
    fn read_files(&self, files: &[&str]) -> Result<(Vec<PathBuf>, usize), SharedBreakpointsFileError> {
        let entries: Vec<Value> = files.iter().map(|file| entry(file)).collect();
        let read = self.read(exported(&json!(entries)).to_string())?;
        Ok((read.kept.breakpoints.into_iter().map(|breakpoint| breakpoint.path).collect(), read.left_out))
    }
}

/// Returns a breakpoint in line 5 of the file at `path`.
fn breakpoint(path: PathBuf) -> Breakpoint {
    let at = |column| SourcePosition { line: 5, column: Some(column) };
    Breakpoint::new(path, at(9)..at(20))
}

/// Returns the entry of a breakpoint in line 5 of `file`.
fn entry(file: &str) -> Value {
    json!({ "file": file, "line": 5, "column": 9, "endLine": 5, "endColumn": 20 })
}

/// Returns what a file with `breakpoints` holds.
fn exported(breakpoints: &Value) -> Value {
    json!({ "kind": "rustide-breakpoints", "format": 1, "breakpoints": breakpoints })
}

/// Covers BREAKPOINT-071: what was exported comes back in a solution that stands elsewhere, and what is outside of its folder is left out and counted.
#[test]
fn read_when_written_for_another_folder_should_return_the_breakpoints_there() {
    // Arrange
    let (here, there) = (SharedFolder::new().expect("the folders can be created"), SharedFolder::new().expect("the folders can be created"));
    let mut kept = KeptBreakpoints::default();
    kept.groups.add("Totals").expect("the name can be used");
    let grouped = Breakpoint {
        is_enabled: false,
        labels: vec!["slow".to_owned()],
        group: Some("Totals".to_owned()),
        ..breakpoint(here.solution().join("Source").join("Cart.cs"))
    };
    kept.breakpoints = vec![grouped.clone(), breakpoint(here.root.path().join("Elsewhere.cs")), breakpoint(here.root.path().join("Shopping/Cart.cs"))];

    // Act
    let left_out = here.file().write(&kept, false);
    let text = fs::read_to_string(here.path()).expect("the file was written");
    let read = there.read(&text);

    // Assert
    assert_eq!(left_out, Ok(2));
    assert!(text.contains("\"Source/Cart.cs\"") && !text.contains("Elsewhere"), "{text}");
    let moved = Breakpoint { path: there.solution().join("Source").join("Cart.cs"), ..grouped };
    assert_eq!(read, Ok(SharedBreakpoints { kept: KeptBreakpoints { breakpoints: vec![moved], groups: kept.groups }, left_out: 0 }));
}

/// Covers BREAKPOINT-071: the file names the groups that its breakpoints are in, so not one whose only breakpoint was left out.
#[test]
fn write_when_the_only_breakpoint_of_a_group_is_left_out_should_not_name_that_group() {
    // Arrange
    let folder = SharedFolder::new().expect("the folders can be created");
    let mut kept = KeptBreakpoints::default();
    let in_group = |path: PathBuf, group: &str| Breakpoint { group: Some(group.to_owned()), ..breakpoint(path) };
    let outside = folder.root.path().join("Elsewhere.cs");
    kept.breakpoints = vec![in_group(folder.solution().join("Cart.cs"), "Totals"), in_group(outside.clone(), "Totals"), in_group(outside, "Private")];
    for name in ["Private", "Totals"] {
        kept.groups.add(name).expect("the name can be used");
    }

    // Act
    let left_out = folder.file().write(&kept, false);
    let text = fs::read_to_string(folder.path()).expect("the file was written");

    // Assert
    let written: Value = serde_json::from_str(&text).expect("the file holds JSON");
    assert_eq!((left_out, written.get("groups")), (Ok(2), Some(&json!(["Totals"]))), "{text}");
    assert!(!text.contains("Private"), "{text}");
}

/// Covers BREAKPOINT-071 and BREAKPOINT-086: settings go along,and what a breakpoint waits for is still the same one when others are left out.
#[test]
fn read_when_breakpoints_wait_and_one_was_left_out_should_have_them_wait_for_the_same() {
    // Arrange
    let folder = SharedFolder::new().expect("the folders can be created");
    let waiting_for = |name: &str, place: Option<u64>| {
        let mut waiting = breakpoint(folder.solution().join(name));
        waiting.settings.waits_for = place.map(BreakpointId::new);
        waiting
    };
    let mut first = waiting_for("First.cs", None);
    first.settings.expression = BreakpointExpression::new(ExpressionKind::HasChanged, "total".to_owned()).ok();
    let outside = breakpoint(folder.root.path().join("Elsewhere.cs"));
    let breakpoints = vec![outside, first.clone(), waiting_for("Second.cs", Some(2)), waiting_for("Third.cs", Some(1))];

    // Act
    let left_out = folder.file().write(&KeptBreakpoints { breakpoints, ..KeptBreakpoints::default() }, false);
    let read = folder.file().read().map(|read| read.kept.breakpoints);

    // Assert
    assert_eq!(left_out, Ok(1));
    assert_eq!(read, Ok(vec![first, waiting_for("Second.cs", Some(1)), waiting_for("Third.cs", None)]));
}

/// Covers BREAKPOINT-073 and BREAKPOINT-080: a setting that makes no sense is left out, and its breakpoint stays.
#[test]
fn read_when_settings_make_no_sense_should_keep_the_breakpoint_without_them() {
    let cases = [
        json!({ "expression": "total" }),
        json!({ "expression": "a\nb", "when": "isTrue" }),
        json!({ "hits": "equal", "count": 0 }),
        json!({ "hits": "often", "count": 1 }),
        json!({ "message": 5, "continue": "yes" }),
        json!({ "isDisabledOnceHit": "yes" }),
        json!({ "waitsFor": 1 }),
        json!({ "waitsFor": 99 }),
        json!({ "waitsFor": -1 }),
    ];
    for case in cases {
        // Arrange
        let folder = SharedFolder::new().expect("the folders can be created");
        let mut hostile = entry("Cart.cs");
        if let (Some(fields), Some(given)) = (hostile.as_object_mut(), case.as_object()) {
            fields.extend(given.clone());
        }

        // Act
        let read = folder.read(exported(&json!([hostile])).to_string()).map(|read| read.kept.breakpoints);

        // Assert
        assert_eq!(read, Ok(vec![breakpoint(folder.solution().join("Cart.cs"))]), "case: {case}");
    }
}

/// Covers BREAKPOINT-071 and BREAKPOINT-074: a file is replaced only when that is allowed, and nothing is written when no breakpoint can be.
#[test]
fn write_when_it_may_not_replace_a_file_should_leave_it() {
    // Arrange
    let folder = SharedFolder::new().expect("the folders can be created");
    let inside = KeptBreakpoints { breakpoints: vec![breakpoint(folder.solution().join("Cart.cs"))], ..KeptBreakpoints::default() };
    let outside = KeptBreakpoints { breakpoints: vec![breakpoint(folder.root.path().join("Cart.cs"))], ..KeptBreakpoints::default() };

    // Act
    let nothing = (folder.file().write(&outside, true), folder.file().write(&KeptBreakpoints::default(), true));
    let is_there = folder.path().exists();
    fs::write(folder.path(), "mine").expect("the file can be written");
    let refused = folder.file().write(&inside, false);
    let content = fs::read_to_string(folder.path()).expect("the file can be read");
    let replaced = folder.file().write(&inside, true);
    let unwritable = SharedBreakpointsFile::new(folder.root.path().join("missing/shared.json"), folder.solution()).write(&inside, true);

    // Assert
    assert_eq!(nothing, (Err(SharedBreakpointsFileError::Nothing), Err(SharedBreakpointsFileError::Nothing)));
    assert!(!is_there);
    assert_eq!((refused, content.as_str(), replaced), (Err(SharedBreakpointsFileError::Exists), "mine", Ok(0)));
    assert!(matches!(unwritable, Err(SharedBreakpointsFileError::Unwritable { .. })), "{unwritable:?}");
}

/// Covers BREAKPOINT-073: no spelling of a path leads out of the folder of the solution.
#[test]
fn read_when_a_file_leads_out_of_the_folder_should_leave_it_out() {
    // Arrange
    let folder = SharedFolder::new().expect("the folders can be created");
    let absolute = folder.solution().join("Cart.cs").to_string_lossy().into_owned();
    let too_long = "a/".repeat(4_000) + "Cart.cs";
    let hostile = [
        absolute.as_str(),
        "../Cart.cs",
        "Source/../../Cart.cs",
        "Source/../Cart.cs",
        "./Cart.cs",
        "Source//Cart.cs",
        "",
        "/etc/passwd",
        "//server/share/Cart.cs",
        r"\\server\share\Cart.cs",
        r"\\.\pipe\name",
        r"..\Cart.cs",
        r"Source\Cart.cs",
        "C:Cart.cs",
        "C:/Cart.cs",
        "Cart.cs:stream",
        "NUL",
        "Source/con.cs",
        ".. /Cart.cs",
        "Cart.cs.",
        "Cart\0.cs",
        "Cart\n.cs",
        too_long.as_str(),
    ];

    // Act
    let (taken, left_out) = folder.read_files(&hostile).expect("the file can be read");
    let (usual, _) = folder.read_files(&["Cart.cs", "Source/Deep/Cart file.cs"]).expect("the file can be read");

    // Assert
    assert_eq!((taken, left_out), (Vec::<PathBuf>::new(), hostile.len()));
    assert_eq!(usual, [folder.solution().join("Cart.cs"), folder.solution().join("Source").join("Deep").join("Cart file.cs")]);
}

/// Covers BREAKPOINT-073: a link in the folder of the solution does not lead out of it either.
#[test]
fn read_when_a_link_leads_out_of_the_folder_should_leave_its_files_out() {
    // Arrange
    let folder = SharedFolder::new().expect("the folders can be created");
    fs::create_dir_all(folder.root.path().join("elsewhere")).expect("the folder can be created");
    link_folder(&folder.root.path().join("elsewhere"), &folder.solution().join("linked")).expect("the link can be created");

    // Act
    let (taken, left_out) = folder.read_files(&["linked/Cart.cs", "Source/Cart.cs"]).expect("the file can be read");

    // Assert
    assert_eq!((taken, left_out), (vec![folder.solution().join("Source").join("Cart.cs")], 1));
}

/// Covers BREAKPOINT-078: for somebody who may not have code of the program run, a file is refused as a whole when any entry has an expression or a message,
/// also one that would be left out and one whose text makes no sense. Another file is taken.
#[test]
fn read_limited_when_an_entry_has_code_should_refuse_the_file_without_the_right_to_run_it() {
    // Arrange
    let folder = SharedFolder::new().expect("the folders can be created");
    let coded = [
        json!([entry("Cart.cs"), { "file": "../Cart.cs", "expression": "total" }]),
        json!([{ "message": null }]),
        json!([{ "file": "Cart.cs", "line": 5, "column": 9, "endLine": 5, "endColumn": 20, "message": "{" }]),
    ];
    let read = |entries: &Value, may_run_code| {
        fs::write(folder.path(), exported(entries).to_string()).expect("the file can be written");
        folder.file().read_limited(may_run_code, |_, _| true)
    };

    for entries in coded {
        // Act
        let (refused, taken) = (read(&entries, false), read(&entries, true));

        // Assert
        assert_eq!(refused, Err(SharedBreakpointsFileError::RunsCode), "{entries}");
        assert!(taken.is_ok(), "{entries}: {taken:?}");
    }
    assert_eq!(read(&json!([entry("Cart.cs")]), false).map(|read| read.kept.breakpoints.len()), Ok(1));
}

/// Covers BREAKPOINT-078: an entry whose file may not be used is left out and counted as one that leads out of the folder is.
#[test]
fn read_limited_when_a_file_may_not_be_used_should_leave_its_breakpoints_out() {
    // Arrange
    let folder = SharedFolder::new().expect("the folders can be created");
    let entries = json!([entry("Cart.cs"), entry("Closed/Till.cs"), entry("Closed/Till.cs"), entry("../Cart.cs")]);
    fs::write(folder.path(), exported(&entries).to_string()).expect("the file can be written");

    // Act
    let read = folder.file().read_limited(false, |path, _| !path.starts_with(folder.solution().join("Closed")));

    // Assert
    let read = read.expect("the file can be read");
    assert_eq!((read.kept.breakpoints, read.left_out), (vec![breakpoint(folder.solution().join("Cart.cs"))], 3));
}

/// Covers BREAKPOINT-073: another kind of file, another format, a broken one and one that is too large are refused as a whole.
#[test]
fn read_when_it_is_no_file_with_breakpoints_should_refuse_it() {
    // Arrange
    let folder = SharedFolder::new().expect("the folders can be created");
    let too_large = vec![b' '; 8 * 1024 * 1024 + 1];
    let nested = "[".repeat(100_000);
    let not_breakpoints: [&[u8]; 8] = [
        b"",
        b"not json",
        b"[]",
        b"{}",
        b"\xff\xfe{\0}\0",
        nested.as_bytes(),
        br#"{"kind":"other","format":1}"#,
        br#"{"kind":["rustide-breakpoints"],"format":1}"#,
    ];

    // Act
    let refused = not_breakpoints.map(|content| folder.read(content));
    let formats = ["2", "0", "-1", "\"1\"", "null"].map(|format| folder.read(format!(r#"{{"kind":"rustide-breakpoints","format":{format}}}"#)));
    let large = folder.read(too_large);
    let missing = SharedBreakpointsFile::new(folder.root.path().join("missing.json"), folder.solution()).read();
    let is_folder = SharedBreakpointsFile::new(folder.solution(), folder.solution()).read();

    // Assert
    for outcome in refused {
        assert_eq!(outcome, Err(SharedBreakpointsFileError::NotBreakpoints));
    }
    for outcome in formats {
        assert_eq!(outcome, Err(SharedBreakpointsFileError::UnknownFormat));
    }
    assert_eq!(large, Err(SharedBreakpointsFileError::TooLarge));
    for outcome in [missing, is_folder] {
        assert!(matches!(outcome, Err(SharedBreakpointsFileError::Unreadable { .. })), "{outcome:?}");
    }
}

/// Covers BREAKPOINT-073: entries that make no sense and those beyond the limits are left out, and the others are taken with the labels and the group that they
/// can have.
#[test]
fn read_when_entries_make_no_sense_should_take_the_others() {
    // Arrange
    let folder = SharedFolder::new().expect("the folders can be created");
    let mut labelled = entry("Cart.cs");
    let fields = labelled.as_object_mut().expect("an entry is an object");
    fields.insert("labels".to_owned(), json!(["slow", "SLOW", "one\ntwo", 5, "a,b", "x".repeat(101)]));
    fields.insert("group".to_owned(), json!("two\nlines"));
    let backwards = json!({ "file": "Cart.cs", "line": 5, "column": 20, "endLine": 5, "endColumn": 9 });
    let huge = json!({ "file": "Cart.cs", "line": 99_999_999_999_u64, "column": 1, "endLine": 5, "endColumn": 9 });
    let some = exported(&json!([labelled, backwards, huge, "nothing", null, { "file": 5 }]));
    let mut many = exported(&json!(vec![entry("Cart.cs"); 10_001]));
    many["groups"] = (0..1_001).map(|number| format!("group {number}")).collect();

    // Act
    let read = folder.read(format!("\u{feff}{some}")).expect("the file can be read");
    let limited = folder.read(many.to_string()).expect("the file can be read");
    let odd = folder.read(exported(&json!("all of them")).to_string()).expect("the file can be read");

    // Assert
    let expected = Breakpoint { labels: vec!["slow".to_owned()], ..breakpoint(folder.solution().join("Cart.cs")) };
    assert_eq!((read.kept.breakpoints, read.left_out), (vec![expected], 5));
    assert_eq!((limited.kept.breakpoints.len(), limited.kept.groups.count(), limited.left_out), (10_000, 1_000, 2));
    assert!(odd.kept.is_empty());
}

#[test]
fn shared_breakpoints_file_name_when_called_should_begin_with_the_name_of_the_solution() {
    // Arrange
    let solution = Path::new("folder").join("My.Shop.slnx");

    // Act
    let name = shared_breakpoints_file_name(&solution);

    // Assert
    assert_eq!(name, "My.Shop.breakpoints.json");
}
