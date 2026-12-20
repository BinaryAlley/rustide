//! Integration tests for [`TwoVersions::choose`]: the user has picked one of two versions, and the other one is never deleted for good (FILECMD-043).

use std::{
    fs, io,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
};

use rustide_platform::{ChoiceOutcome, SaveRecovery, SavedVersion, TwoVersions, UnfinishedSave, fixtures::SaveStep, is_temporary_file, write_whole_file};
use tempfile::TempDir;

use crate::unfinished_saves::{Place, finish, holds_only, long_name, versions_in};

/// What the save that was cut off would have written.
const SAVED: &str = "the new text";

/// What something else has written into the file since.
const PRESENT: &str = "somebody else's text";

/// Each version with its text and that of the other one.
const CHOICES: [(SavedVersion, &str, &str); 2] = [(SavedVersion::New, SAVED, PRESENT), (SavedVersion::Current, PRESENT, SAVED)];

/// A file of which there are two versions.
struct Undecided {
    /// The folder that stands for the solution's.
    folder: TempDir,
    /// The file.
    path: PathBuf,
    /// The save that was cut off.
    save: UnfinishedSave,
    /// The two versions, as the user sees them.
    versions: TwoVersions,
}

impl Undecided {
    /// Makes two versions of the file `name`, whose temporary file is in `place`.
    ///
    /// # Errors
    ///
    /// Returns why that did not work, such as that nobody would be asked.
    fn new(name: &str, place: Place) -> io::Result<Self> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join(name);
        fs::write(&path, "old")?;
        let save = place.cut_off(folder.path(), &path, SAVED.as_bytes(), SaveStep::MarkedComplete)?;
        fs::write(&path, PRESENT)?;
        let versions = versions_in(finish(&save)).ok_or_else(|| io::Error::other("the user is not asked"))?;
        Ok(Self { folder, path, save, versions })
    }

    /// Returns the path of `name` beside the file.
    fn beside(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Returns the text of the file.
    fn text(&self) -> Option<String> {
        fs::read_to_string(&self.path).ok()
    }

    /// Returns what comes of every save that is found now for the file.
    fn recoveries(&self, place: Place) -> Vec<Result<SaveRecovery, String>> {
        let in_place = place.saves(self.folder.path(), &self.path).unwrap_or_default();
        in_place.iter().chain(&UnfinishedSave::of_file(&self.path).unwrap_or_default()).map(finish).collect()
    }
}

/// Deletes the file at `path`, as if it went to a recycle bin.
fn discard(path: &Path) -> io::Result<()> {
    fs::remove_file(path)
}

/// Covers FILECMD-043: the version that the user picks is the file. Only then the other one is handed over, beside the file and with a name that a person
/// understands, so at that moment both are on the disk, and the recycle bin brings it back to where it is found.
#[test]
fn choose_when_both_versions_are_as_shown_should_keep_one_and_hand_over_the_other() {
    for ((chosen, text, other), place) in CHOICES.iter().flat_map(|choice| Place::ALL.map(|place| (*choice, place))) {
        // Arrange
        let case = format!("{chosen:?}, {place:?}");
        let undecided = Undecided::new("Shelf.cs", place).expect("there are two versions");
        let mut handed_over = Vec::new();

        // Act
        let outcome = undecided.versions.choose(chosen, |path| {
            handed_over.push((path.to_path_buf(), fs::read_to_string(path).ok(), undecided.text()));
            discard(path)
        });

        // Assert
        assert!(matches!(outcome, Ok(ChoiceOutcome::Discarded)), "{case}: {outcome:?}");
        assert_eq!(handed_over, [(undecided.beside("Shelf (not chosen).cs"), Some(other.to_owned()), Some(text.to_owned()))], "{case}");
        assert_eq!(undecided.text().as_deref(), Some(text), "{case}");
        assert!(holds_only(undecided.folder.path(), "Shelf.cs"), "{case}");
        assert_eq!(finish(&undecided.save), Ok(SaveRecovery::Gone), "{case}");
    }
}

/// Covers FILECMD-043: the name ends as the file's does, and nothing that has it already is overwritten.
#[test]
fn choose_when_the_other_version_is_named_should_replace_nothing() {
    let cases: [(&str, &[&str], &str); 7] = [
        ("Shelf.cs", &["Shelf (not chosen).cs"], "Shelf (not chosen 2).cs"),
        ("Shelf.cs", &["Shelf (not chosen).cs", "Shelf (not chosen 2).cs", "Shelf (not chosen 3).cs"], "Shelf (not chosen 4).cs"),
        ("Shelf.cs", &["Shelf (not chosen 2).cs"], "Shelf (not chosen).cs"),
        ("Makefile", &[], "Makefile (not chosen)"),
        (".gitignore", &[], ".gitignore (not chosen)"),
        ("Shelf.Designer.cs", &[], "Shelf.Designer (not chosen).cs"),
        ("M\u{f6}bel 100%.txt", &[], "M\u{f6}bel 100% (not chosen).txt"),
    ];
    for (name, taken, expected) in cases {
        for (chosen, _, _) in CHOICES {
            // Arrange
            let undecided = Undecided::new(name, Place::SavesFolder).expect("there are two versions");
            for other in taken {
                fs::write(undecided.beside(other), "from before").expect("the file can be written");
            }
            let mut handed_over = None;

            // Act
            let outcome = undecided.versions.choose(chosen, |path| {
                handed_over = Some(path.to_path_buf());
                discard(path)
            });

            // Assert
            assert!(matches!(outcome, Ok(ChoiceOutcome::Discarded)), "{name}, {chosen:?}: {outcome:?}");
            assert_eq!(handed_over, Some(undecided.beside(expected)), "{name}, {chosen:?}");
            for other in taken {
                assert_eq!(fs::read_to_string(undecided.beside(other)).ok().as_deref(), Some("from before"), "{name}, {chosen:?}: {other}");
            }
        }
    }
}

/// Covers FILECMD-043: a name so long that nothing fits behind it is shortened, and still says what the file is.
#[test]
fn choose_when_the_name_is_as_long_as_it_may_be_should_shorten_it() {
    for (chosen, text, other) in CHOICES {
        // Arrange
        let undecided = Undecided::new(&long_name(), Place::SavesFolder).expect("there are two versions");
        let mut handed_over = None;

        // Act
        let outcome = undecided.versions.choose(chosen, |path| {
            handed_over = path.file_name().map(|name| (name.to_string_lossy().into_owned(), fs::read_to_string(path).ok()));
            discard(path)
        });

        // Assert
        assert!(matches!(outcome, Ok(ChoiceOutcome::Discarded)), "{chosen:?}: {outcome:?}");
        let (name, content) = handed_over.expect("the other version is handed over");
        assert!(name.starts_with("nnn") && name.ends_with(" (not chosen).txt") && name.len() <= 255, "{chosen:?}: {name}");
        assert_eq!((content.as_deref(), undecided.text().as_deref()), (Some(other), Some(text)), "{chosen:?}");
    }
}

/// Covers FILECMD-043: what cannot go to the recycle bin is kept with a temporary name, which the pane "Files" can tell. Nobody is asked about it again, and no
/// later save takes it for its own.
#[test]
fn choose_when_the_other_version_cannot_be_discarded_should_keep_it_hidden_and_not_ask_again() {
    for ((chosen, text, other), place) in CHOICES.iter().flat_map(|choice| Place::ALL.map(|place| (*choice, place))) {
        // Arrange
        let case = format!("{chosen:?}, {place:?}");
        let undecided = Undecided::new("Shelf.cs", place).expect("there are two versions");

        // Act
        let outcome = undecided.versions.choose(chosen, |_| Err(io::Error::other("there is no recycle bin")));

        // Assert
        let Ok(ChoiceOutcome::Kept { path }) = &outcome else { panic!("{case}: {outcome:?}") };
        assert_eq!(undecided.text().as_deref(), Some(text), "{case}");
        assert_eq!(fs::read_to_string(path).ok().as_deref(), Some(other), "{case}");
        assert!(is_temporary_file(path), "{case}: {}", path.display());
        assert!(!undecided.beside("Shelf (not chosen).cs").exists(), "{case}");
        assert_eq!(undecided.recoveries(place), [], "{case}: it would be asked about again");

        // A later save that is cut off is found, and it is the only one.
        let later = place.cut_off(undecided.folder.path(), &undecided.path, b"later", SaveStep::MarkedComplete).expect("the save is found");
        assert_eq!(finish(&later), Ok(SaveRecovery::Finished), "{case}");
        write_whole_file(&undecided.path, b"latest").expect("the file can be saved");
        assert_eq!((undecided.text().as_deref(), fs::read_to_string(path).ok().as_deref()), (Some("latest"), Some(other)), "{case}");
    }
}

/// Covers FILECMD-043: Rustide ends in the moment in which the other version has its readable name. It stays there, the chosen one is the file, and nobody is
/// asked again.
#[test]
fn choose_when_it_is_cut_off_should_leave_both_versions() {
    for ((chosen, text, other), place) in CHOICES.iter().flat_map(|choice| Place::ALL.map(|place| (*choice, place))) {
        // Arrange
        let case = format!("{chosen:?}, {place:?}");
        let undecided = Undecided::new("Shelf.cs", place).expect("there are two versions");

        // Act
        let end = catch_unwind(AssertUnwindSafe(|| undecided.versions.choose(chosen, |_| panic!("Rustide ends here"))));

        // Assert
        assert!(end.is_err(), "{case}");
        let decided = undecided.recoveries(place).iter().all(|recovery| matches!(recovery, Ok(SaveRecovery::Finished | SaveRecovery::Gone)));
        assert!(decided, "{case}: it would be asked about again");
        assert_eq!(undecided.text().as_deref(), Some(text), "{case}");
        assert_eq!(fs::read_to_string(undecided.beside("Shelf (not chosen).cs")).ok().as_deref(), Some(other), "{case}");
    }
}

/// Covers FILECMD-043: a version that the user has not seen is never given up, so a choice between others than the ones on the disk does nothing, and says so.
#[test]
fn choose_when_a_version_has_changed_since_should_change_nothing() {
    type Change = fn(&Path, &Path) -> io::Result<()>;
    let changes: [(&str, Change); 4] = [
        ("the file", |path, _| fs::write(path, "yet another text")),
        ("the file was deleted", |path, _| fs::remove_file(path)),
        ("the new text", |_, temporary| fs::write(temporary, "THE NEW TEXT")),
        ("the new text was deleted", |_, temporary| fs::remove_file(temporary)),
    ];
    for (case, change) in changes {
        for (chosen, place) in [SavedVersion::New, SavedVersion::Current].iter().flat_map(|chosen| Place::ALL.map(|place| (*chosen, place))) {
            // Arrange
            let undecided = Undecided::new("Shelf.cs", place).expect("there are two versions");
            let temporary = undecided.save.temporary_path();
            change(&undecided.path, temporary).expect("the version can be changed");
            let before = (undecided.text(), fs::read(temporary).ok());
            let mut is_handed_over = false;

            // Act
            let result = undecided.versions.choose(chosen, |path| {
                is_handed_over = true;
                discard(path)
            });

            // Assert
            assert!(matches!(result, Ok(ChoiceOutcome::Outdated)), "{case}, {chosen:?}, {place:?}: {result:?}");
            assert!(!is_handed_over, "{case}, {chosen:?}, {place:?}");
            assert_eq!((undecided.text(), fs::read(temporary).ok()), before, "{case}, {chosen:?}, {place:?}");
        }
    }
}
