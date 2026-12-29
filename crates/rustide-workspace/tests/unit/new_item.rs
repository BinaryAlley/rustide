//! Unit tests for [`NewItem`].

use std::{
    fs,
    path::{Component, Path},
};

use proptest::prelude::*;
use rustide_text::{EncodingDetection, TextEncoding};

use crate::{FailureReason, FileOperationError, NewItem, NewItemNameError, TextFile, item_name_of};

/// The line break new files get on this system.
const LINE_BREAK: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// The folders and the file name of an item.
type Parts = (Vec<String>, Option<String>);

/// Returns the parts of each item that `text` names.
fn parts(text: &str) -> Result<Vec<Parts>, NewItemNameError> {
    let items = NewItem::parse_list(text, true)?;
    Ok(items.iter().map(|item| (item.folders().to_vec(), item.file_name().map(str::to_owned))).collect())
}

/// Returns the only item that `text` names.
fn item(text: &str) -> NewItem {
    NewItem::parse_list(text, true).ok().and_then(|mut items| items.pop()).expect("the test names one item")
}

/// Returns the names of everything in `folder`, sorted.
fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok).map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// Covers FILEOP-023 and FILEOP-075: any extension or none, folders with either separator, only folders, and several names; spaces at both ends are dropped.
#[test]
fn parse_list_when_names_are_good_should_return_their_folders_and_file_names() {
    // Arrange
    let one = |folders: &[&str], file: Option<&str>| (folders.iter().map(|&folder| folder.to_owned()).collect::<Vec<_>>(), file.map(str::to_owned));
    let cases = [
        ("Customer.cs", vec![one(&[], Some("Customer.cs"))]),
        ("README", vec![one(&[], Some("README"))]),
        (".gitignore", vec![one(&[], Some(".gitignore"))]),
        ("Customer.Orders.Designer.cs", vec![one(&[], Some("Customer.Orders.Designer.cs"))]),
        ("Data/Order.cs", vec![one(&["Data"], Some("Order.cs"))]),
        ("Data\\Old/Order.cs", vec![one(&["Data", "Old"], Some("Order.cs"))]),
        ("Data/", vec![one(&["Data"], None)]),
        ("Data\\Old\\", vec![one(&["Data", "Old"], None)]),
        ("Order.cs, Data/Line.cs ,Empty/", vec![one(&[], Some("Order.cs")), one(&["Data"], Some("Line.cs")), one(&["Empty"], None)]),
        ("  Order.cs  ", vec![one(&[], Some("Order.cs"))]),
        ("  Data / Order.cs  ", vec![one(&["Data"], Some("Order.cs"))]),
        ("My Order (new).cs", vec![one(&[], Some("My Order (new).cs"))]),
        ("Größe 漢🦀.cs", vec![one(&[], Some("Größe 漢🦀.cs"))]),
    ];

    for (text, expected) in cases {
        // Act
        let parsed = parts(text);

        // Assert
        assert_eq!(parsed, Ok(expected), "case: {text}");
    }
}

/// Covers FILEOP-023 and FILEOP-075: the same names are refused on every system, in a folder's name as in a file's.
#[test]
fn parse_list_when_a_name_cannot_be_used_should_say_why() {
    // Arrange
    let forbidden = |character| NewItemNameError::ForbiddenCharacter { character };
    let cases = [
        ("", NewItemNameError::Empty),
        ("   ", NewItemNameError::Empty),
        (".", NewItemNameError::Empty),
        ("./Order.cs", NewItemNameError::Empty),
        ("Data//Order.cs", NewItemNameError::Empty),
        ("..", NewItemNameError::OutsideFolder),
        ("../Order.cs", NewItemNameError::OutsideFolder),
        ("..\\Order.cs", NewItemNameError::OutsideFolder),
        ("Data/../Order.cs", NewItemNameError::OutsideFolder),
        ("Data/../../Order.cs", NewItemNameError::OutsideFolder),
        ("Data/..", NewItemNameError::OutsideFolder),
        (" .. /Order.cs", NewItemNameError::OutsideFolder),
        ("/", NewItemNameError::OutsideFolder),
        ("/Order.cs", NewItemNameError::OutsideFolder),
        ("  /Order.cs", NewItemNameError::OutsideFolder),
        ("\\Order.cs", NewItemNameError::OutsideFolder),
        ("\\\\server\\share\\Order.cs", NewItemNameError::OutsideFolder),
        ("C:/Order.cs", NewItemNameError::OutsideFolder),
        ("c:\\Order.cs", NewItemNameError::OutsideFolder),
        ("C:Order.cs", NewItemNameError::OutsideFolder),
        ("C:", NewItemNameError::OutsideFolder),
        ("Order.cs, ../Line.cs", NewItemNameError::OutsideFolder),
        ("Order.cs,,Line.cs", NewItemNameError::MissingBetweenCommas),
        ("Order.cs,  ,Line.cs", NewItemNameError::MissingBetweenCommas),
        ("1:/Order.cs", forbidden(':')),
        ("Data/C:/Order.cs", forbidden(':')),
        ("Order.cs:stream", forbidden(':')),
        ("a<b.cs", forbidden('<')),
        ("a>b.cs", forbidden('>')),
        ("a\"b.cs", forbidden('"')),
        ("a|b.cs", forbidden('|')),
        ("a?.cs", forbidden('?')),
        ("Da*ta/Order.cs", forbidden('*')),
        ("a\0b.cs", forbidden('\0')),
        ("a\u{1b}b.cs", forbidden('\u{1b}')),
        ("a\nb.cs", forbidden('\n')),
        ("Order.", NewItemNameError::TrailingDot),
        ("Order...", NewItemNameError::TrailingDot),
        ("Data./Order.cs", NewItemNameError::TrailingDot),
        ("Order.cs, a?.cs", forbidden('?')),
    ];

    for (text, expected) in cases {
        // Act
        let parsed = parts(text);

        // Assert
        assert_eq!(parsed, Err(expected), "case: {text:?}");
    }
}

/// Covers FILEOP-023: the same name twice in a list is refused, however its folders are written, and with other letter case only where the disk makes no
/// difference.
#[test]
fn parse_list_when_a_name_is_there_twice_should_say_which() {
    // Arrange
    let cases = [
        ("Customer.cs, Customer.cs", false, Some("Customer.cs")),
        ("Customer.cs, Order.cs, Customer.cs", true, Some("Customer.cs")),
        ("Data/Order.cs, Data\\Order.cs", false, Some("Order.cs")),
        ("Data/, Data\\", false, Some("Data")),
        ("Customer.cs, customer.cs", false, None),
        ("Data/Order.cs, data/Order.cs", false, None),
        ("Customer.cs, customer.cs", true, Some("customer.cs")),
        ("Größe.cs, GRÖßE.cs", true, Some("GRÖßE.cs")),
        ("Data/Order.cs, data/Order.cs", true, Some("Order.cs")),
        ("Order.cs, Data/Order.cs", true, None),
        ("Data/, Data/Order.cs", true, None),
        ("Customer.cs, Customer.json", true, None),
    ];

    for (text, ignores_letter_case, expected) in cases {
        // Act
        let parsed = NewItem::parse_list(text, ignores_letter_case);

        // Assert
        let expected = expected.map(|name| NewItemNameError::Twice { name: name.to_owned() });
        assert_eq!(parsed.err(), expected, "case: {text:?}, the disk ignores the letter case: {ignores_letter_case}");
    }
}

/// Covers FILEOP-023, FILEOP-024 and FILEOP-075: the messages as the spec words them.
#[test]
fn to_string_when_given_each_error_should_be_the_message_of_the_dialog() {
    // Arrange
    let cases = [
        (NewItemNameError::Empty, "Enter a name."),
        (NewItemNameError::OutsideFolder, "Only names and folders below this one are possible here."),
        (NewItemNameError::MissingBetweenCommas, "A name is missing between two commas."),
        (NewItemNameError::Twice { name: "Customer.cs".to_owned() }, "Customer.cs is in the list twice."),
        (NewItemNameError::ForbiddenCharacter { character: '?' }, "A name cannot contain ?."),
        (NewItemNameError::TrailingDot, "A name cannot end with a dot."),
        (NewItemNameError::Reserved, "Windows reserves this name."),
        (NewItemNameError::TooLong, "The name is too long."),
    ];

    for (error, message) in cases {
        // Act
        let text = error.to_string();

        // Assert
        assert_eq!(text, message);
    }
}

/// Covers FILEOP-075: the names that Windows keeps for devices, in any letter case, with any extension, and nothing that only begins like one.
#[test]
fn parse_list_when_a_name_is_one_of_a_device_should_refuse_it_and_no_other() {
    // Arrange
    let reserved =
        ["CON", "con", "Con.cs", "PRN", "AUX.txt", "NUL", "NUL.tar.gz", "COM1", "com9.cs", "LPT1", "lpt9.cs", "COM¹", "LPT³.cs", "CON/Order.cs", "Data/aux"];
    let usable = ["Console.cs", "CONTRIBUTING.md", "COM.cs", "COM10.cs", "LPT.cs", "Auxiliary.cs", "Null.cs", "My.CON", "_CON.cs", "Icon.cs"];

    for (text, expected) in reserved.map(|text| (text, true)).into_iter().chain(usable.map(|text| (text, false))) {
        // Act
        let parsed = parts(text);

        // Assert
        assert_eq!(parsed == Err(NewItemNameError::Reserved), expected, "case: {text}: {parsed:?}");
        assert_eq!(parsed.is_ok(), !expected, "case: {text}: {parsed:?}");
    }
}

/// Covers FILEOP-075: 255 characters, each folder and the file for itself.
#[test]
fn parse_list_when_a_name_is_long_should_refuse_it_from_256_characters_on() {
    // Arrange
    let longest = "a".repeat(255);
    let cases = [
        ("the longest file name", longest.clone(), None),
        ("the longest names of a folder and a file", format!("{longest}/{longest}"), None),
        ("a longer file name", format!("{longest}a"), Some(NewItemNameError::TooLong)),
        ("a longer folder name", format!("{longest}a/Order.cs"), Some(NewItemNameError::TooLong)),
    ];

    for (case, text, expected) in cases {
        // Act
        let parsed = parts(&text);

        // Assert
        assert_eq!(parsed.err(), expected, "case: {case}");
    }
}

/// Covers FILEOP-023 and FILEOP-026: the folders that are missing are made, the file is UTF-8 without a byte order mark and has the system's line breaks.
#[test]
fn create_when_the_names_are_free_should_make_the_folders_and_the_file() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let data = root.path().join("Data");
    fs::create_dir_all(&data).expect("the folder can be made");

    // Act
    let created = item("Data/Old/Größe.cs").create(root.path(), "// Größe\n{\n}\n").expect("nothing is in the way");

    // Assert
    let file = data.join("Old").join("Größe.cs");
    assert_eq!(created.folders, [data.join("Old")], "only what was missing was made");
    assert_eq!(created.file.as_deref(), Some(file.as_path()));
    assert_eq!(fs::read(&file).ok(), Some(format!("// Größe{LINE_BREAK}{{{LINE_BREAK}}}{LINE_BREAK}").into_bytes()));
    assert_eq!(names_in(&data.join("Old")), ["Größe.cs"], "no temporary file is left");
}

/// Covers FILEOP-023: a name that ends with a separator makes folders and no file.
#[test]
fn create_when_only_folders_are_named_should_make_them_and_no_file() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let created = item("Data/Old/").create(root.path(), "unused").expect("nothing is in the way");

    // Assert
    let data = root.path().join("Data");
    assert_eq!(created.folders, [data.clone(), data.join("Old")]);
    assert_eq!(created.file, None);
    assert!(data.join("Old").is_dir());
    assert_eq!(names_in(&data.join("Old")), Vec::<String>::new());
}

/// Covers FILEOP-003: what exists, a file or a folder, is never replaced, however late it appeared, because making the file itself fails.
#[test]
fn create_when_the_name_is_taken_should_fail_and_leave_what_is_there() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let order = root.path().join("Order.cs");
    let folder = root.path().join("Models");
    fs::write(&order, "mine").expect("the file can be written");
    fs::create_dir_all(&folder).expect("the folder can be made");
    fs::write(folder.join("Customer.cs"), "mine too").expect("the file can be written");
    let cases = [("Order.cs", order.clone()), ("Models", folder.clone()), ("Models/", folder.clone()), ("Order.cs/", order.clone())];

    for (text, taken) in cases {
        // Act
        let result = item(text).create(root.path(), "theirs");

        // Assert
        assert_eq!(result, Err(FileOperationError::AlreadyExists { path: taken }), "case: {text}");
        assert_eq!(names_in(root.path()), ["Models", "Order.cs"], "case: {text}");
        assert_eq!(fs::read_to_string(&order).ok().as_deref(), Some("mine"), "case: {text}");
        assert_eq!(names_in(&folder), ["Customer.cs"], "case: {text}");
    }
}

/// Covers FILEOP-002: the folders that were made for a file that cannot be made are taken back; those that were there stay.
#[test]
fn create_when_the_file_cannot_be_made_should_take_back_the_folders_it_made() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    fs::create_dir_all(root.path().join("Data")).expect("the folder can be made");
    // Short enough for the rules, which count characters, and too long for every file system: 255 characters of two units or four bytes each.
    let too_long = format!("Data/New/Deeper/{}", "🦀".repeat(255));

    // Act
    let result = item(&too_long).create(root.path(), "text");

    // Assert
    assert!(matches!(result, Err(FileOperationError::Failed { .. })), "{result:?}");
    assert_eq!(names_in(root.path()), ["Data"]);
    assert_eq!(names_in(&root.path().join("Data")), Vec::<String>::new());
}

/// Covers FILEOP-180 and FILEOP-182: the folder the user chose is not one of those that are made when they are missing.
#[test]
fn create_when_the_chosen_folder_is_gone_should_fail_and_not_make_it_again() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    let gone = root.path().join("Models");

    for text in ["Order.cs", "Data/Order.cs", "Data/"] {
        // Act
        let result = item(text).create(&gone, "text");

        // Assert
        assert!(matches!(&result, Err(FileOperationError::Failed { reason: FailureReason::Gone, .. })), "case: {text}: {result:?}");
        assert!(!gone.exists(), "case: {text}");
    }
}

/// Covers FILEOP-002 and FILEOP-180: a file stands where a folder is needed.
#[test]
fn create_when_a_file_stands_where_a_folder_is_needed_should_fail_and_leave_it() {
    // Arrange
    let root = tempfile::tempdir().expect("a temporary folder can be created");
    fs::write(root.path().join("Data"), "a file without an extension").expect("the file can be written");

    // Act
    let result = item("Data/Order.cs").create(root.path(), "text");

    // Assert
    assert!(result.is_err(), "{result:?}");
    assert_eq!(fs::read_to_string(root.path().join("Data")).ok().as_deref(), Some("a file without an extension"));
}

proptest! {
    /// Covers FILEOP-023 and FILEOP-212: whatever is typed, what comes out lies below the folder it is made in.
    #[test]
    fn parse_list_when_given_any_text_should_only_return_paths_below_the_folder(text in "[\\PC/\\\\.:, ]{0,48}") {
        // Arrange
        let folder = Path::new("folder");

        // Act
        let items = NewItem::parse_list(&text, true).unwrap_or_default();

        // Assert
        for item in items {
            let path = item.path_in(folder);
            let below = path.strip_prefix(folder);
            prop_assert!(below.is_ok_and(|rest| rest.components().count() > 0 && rest.components().all(|part| matches!(part, Component::Normal(_)))), "{path:?}");
            prop_assert_eq!(path.components().count(), 1 + item.folders().len() + usize::from(item.file_name().is_some()), "{:?}", path);
        }
    }
}

/// Covers FILEOP-180: the name of what could not be made and the reason are parts of the sentence that the user sees.
#[test]
fn reason_when_an_item_could_not_be_made_should_be_in_the_message_with_its_name() {
    // Arrange
    let path = Path::new("work").join("Order.cs");
    let errors = [
        FileOperationError::AlreadyExists { path: path.clone() },
        FileOperationError::Failed { path, reason: FailureReason::NoSpace, system_message: "error 112".to_owned() },
    ];

    for error in errors {
        // Act
        let (name, reason) = (error.item_name(), error.reason());

        // Assert
        let message = error.to_string();
        assert_eq!(name, "Order.cs");
        assert!(!reason.is_empty() && message.contains(&name) && message.contains(&reason), "{message}: {reason}");
        assert!(!message.contains("112"), "the system's own words go to the log only: {message}");
    }
}

/// Covers ENCODING-023: what a new file holds is read as it was written, also while UTF-8 is not detected; JSON is UTF-8 by its format and needs no signature.
#[test]
fn create_as_when_utf8_is_not_detected_should_sign_other_characters() {
    let system = TextEncoding::of_code_page(1252);
    for (name, contents, detects_utf8, expected) in [
        ("Caf\u{e9}.cs", "class Caf\u{e9};", false, TextEncoding::Utf8WithByteOrderMark),
        ("Cafe.cs", "class Cafe;", false, system),
        ("Caf\u{e9}.cs", "class Caf\u{e9};", true, TextEncoding::Utf8),
        ("Caf\u{e9}.json", "\"\u{e9}\"", false, TextEncoding::Utf8),
    ] {
        // Arrange
        let root = tempfile::tempdir().expect("a temporary folder can be created");
        let detection = EncodingDetection::new(system, detects_utf8);

        // Act
        let created = item(name).create_as(root.path(), contents, detection).expect("the file can be made");

        // Assert
        let read = created.file.and_then(|path| TextFile::read_as(&path, detection).ok()).expect("the file is text");
        assert_eq!((read.text.as_str(), read.encoding), (contents, expected), "{name}, detects UTF-8: {detects_utf8}");
    }
}

/// Covers FILEOP-073 and FILEOP-075: what is typed for one name is taken without the spaces around it, and refused with the reason that is shown.
#[test]
fn item_name_of_when_typed_should_return_the_name_or_the_reason() {
    let forbidden = |character| Err(NewItemNameError::ForbiddenCharacter { character });
    let cases = [
        ("Order.cs", Ok("Order.cs")),
        ("  My Order.cs ", Ok("My Order.cs")),
        (".gitignore", Ok(".gitignore")),
        ("", Err(NewItemNameError::Empty)),
        ("   ", Err(NewItemNameError::Empty)),
        (".", Err(NewItemNameError::Empty)),
        (" .. ", Err(NewItemNameError::Empty)),
        ("Data/Order.cs", forbidden('/')),
        ("Data\\Order.cs", forbidden('\\')),
        ("Order?.cs", forbidden('?')),
        ("Order.", Err(NewItemNameError::TrailingDot)),
        ("con.cs", Err(NewItemNameError::Reserved)),
    ];
    for (typed, expected) in cases {
        // Act
        let name = item_name_of(typed);

        // Assert
        assert_eq!(name, expected, "typed: {typed:?}");
    }
    assert_eq!(item_name_of(&"a".repeat(256)), Err(NewItemNameError::TooLong));
}
