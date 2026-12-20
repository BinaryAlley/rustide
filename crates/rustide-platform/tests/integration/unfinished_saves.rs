//! Integration tests for [`UnfinishedSave`]: finishing a save that was cut off (FILECMD-042), wherever its temporary file is (FILECMD-044).

use std::{
    collections::BTreeSet,
    env,
    ffi::OsStr,
    fs::{self, File},
    io::{self, BufRead as _, BufReader, Read as _, Write as _},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, SystemTime},
};

use rustide_platform::{
    SaveRecovery, SavedVersion, SavesFolder, TwoVersions, UnfinishedSave,
    fixtures::{HeldSave, SaveStep, start_whole_file, start_whole_file_through},
    is_same_path, is_temporary_file, write_whole_file, write_whole_file_through,
};
use rustide_testkit::link_folder;
use tempfile::TempDir;

/// Names the file that the test program saves when it runs as the other Rustide.
const FILE_OF_THE_OTHER: &str = "RUSTIDE_TEST_FILE_OF_THE_OTHER";

/// Says, when it is set, that the other Rustide has its temporary files in `.rt/saves` beside that file.
const USES_SAVES_FOLDER: &str = "RUSTIDE_TEST_USES_SAVES_FOLDER";

/// What the other Rustide writes when it has come as far as the test needs.
const READY: &str = "the other one is ready";

/// The steps at which the new text is complete.
const COMPLETE_STEPS: [SaveStep; 3] = [SaveStep::Written, SaveStep::MarkedComplete, SaveStep::NameMissing];

/// Where the temporary file of a save is (FILECMD-044).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// Beside the file.
    Beside,
    /// In `.rt/saves` of the folder that the test works in, which stands for the solution's.
    SavesFolder,
}

impl Place {
    /// Both places.
    pub(crate) const ALL: [Self; 2] = [Self::Beside, Self::SavesFolder];

    /// Saves `content` to the file at `path` in the solution's folder `root`, and stops after the step `until`.
    ///
    /// # Errors
    ///
    /// Returns why the save could not come that far.
    fn start(self, root: &Path, path: &Path, content: &[u8], until: SaveStep) -> io::Result<HeldSave> {
        match self {
            Self::Beside => start_whole_file(path, content, until),
            Self::SavesFolder => start_whole_file_through(&saves_of(root), path, content, until),
        }
    }

    /// Returns every unfinished save in this place, for a file at `path`.
    ///
    /// # Errors
    ///
    /// Returns why the folder cannot be read.
    pub(crate) fn saves(self, root: &Path, path: &Path) -> io::Result<Vec<UnfinishedSave>> {
        match self {
            Self::Beside => UnfinishedSave::in_folder(path.parent().unwrap_or(root)),
            Self::SavesFolder => UnfinishedSave::in_saves_folder(&saves_of(root)),
        }
    }

    /// Saves `content` to the file at `path`, is cut off after the step `until`, and returns what is found of it.
    ///
    /// # Errors
    ///
    /// Returns why that did not work, such as that the save is not found.
    pub(crate) fn cut_off(self, root: &Path, path: &Path, content: &[u8], until: SaveStep) -> io::Result<UnfinishedSave> {
        let held = self.start(root, path, content, until)?;
        let temporary_path = held.temporary_path().to_path_buf();
        drop(held);
        let found = self.saves(root, path)?.into_iter().find(|save| is_same_path(save.temporary_path(), &temporary_path));
        found.ok_or_else(|| io::Error::other("the save that was cut off is not found"))
    }

    /// Saves `content` to the file at `path` to the end.
    ///
    /// # Errors
    ///
    /// Returns why that did not work.
    fn write(self, root: &Path, path: &Path, content: &[u8]) -> io::Result<()> {
        match self {
            Self::Beside => write_whole_file(path, content),
            Self::SavesFolder => write_whole_file_through(&saves_of(root), path, content),
        }
    }
}

/// Returns the folder for the saves of the solution in the folder `root`, whether it is there or not.
fn saves_of(root: &Path) -> SavesFolder {
    SavesFolder::new(root, &root.join(".rt").join("saves"))
}

/// Returns the path of `name`, which is written with `/`, below `folder`.
fn path_below(folder: &Path, name: &str) -> PathBuf {
    name.split('/').fold(folder.to_path_buf(), |path, part| path.join(part))
}

/// A file whose save is cut off.
struct CutOff {
    /// What is special about it.
    case: &'static str,
    /// Its name, after those of the folders that it is in below the solution's, with `/` between them.
    name: String,
    /// What it held before the save, or `None` when the save creates it.
    old: Option<Vec<u8>>,
    /// What the save gives it.
    new: Vec<u8>,
}

impl CutOff {
    /// Returns the file `name`, whose text becomes `new`.
    fn new(case: &'static str, name: impl Into<String>, old: Option<&[u8]>, new: &[u8]) -> Self {
        Self { case, name: name.into(), old: old.map(<[u8]>::to_vec), new: new.to_vec() }
    }

    /// Returns the files that every save has to work for.
    fn all() -> Vec<Self> {
        let not_text: Vec<u8> = (0..=u8::MAX).rev().cycle().take(70_000).collect();
        vec![
            Self::new("a file that is there", "notes.txt", Some(b"old"), b"the new text"),
            Self::new("a new file", "notes.txt", None, b"the new text"),
            Self::new("a name of 255 characters", long_name(), Some(b"old"), b"the new text"),
            Self::new("a new file with a name of 255 characters", long_name(), None, b"the new text"),
            Self::new("a name with other characters", "Größe 100% – 日本.txt", Some(b"old"), b"the new text"),
            Self::new("a name without an ending", "Makefile", Some(b"old"), b"the new text"),
            Self::new("the name of a temporary file", ".rustide-save-0123456789abcdef.tmp", Some(b"old"), b"the new text"),
            Self::new("nearly the name of a complete one", ".rustide-save-complete-notes.txt.tmp", Some(b"old"), b"the new text"),
            Self::new("the content of a temporary file", "notes.txt", Some(b".rustide-save-complete-"), b".rustide-save-0123456789abcdef.tmp\n"),
            Self::new("an empty text", "notes.txt", Some(b"old"), b""),
            Self::new("an empty file", "notes.txt", Some(b""), b"the new text"),
            Self::new("no text", "picture.png", Some(b"\0\xFF"), &not_text),
            Self::new("deep below the solution's folder", "App/Deep/Down/notes.txt", Some(b"old"), b"the new text"),
            Self::new("a new file deep below it", "App/Deep/Down/notes.txt", None, b"the new text"),
            Self::new(
                "a path longer than a name may be",
                format!("{}/{}/{}/notes.txt", "a".repeat(100), "b".repeat(100), "c".repeat(100)),
                Some(b"old"),
                b"new",
            ),
            Self::new("folders and a name with signs that stand for others", "100%/%2F..%2F/notes%252F.txt", Some(b"old"), b"the new text"),
            Self::new("folders that only begin with dots", "..App/...Deep/..notes.txt", Some(b"old"), b"the new text"),
        ]
    }

    /// Writes the file as it was before the save into `folder`, and returns its path.
    ///
    /// # Errors
    ///
    /// Returns why it could not be written.
    fn write_old(&self, folder: &Path) -> io::Result<PathBuf> {
        let path = path_below(folder, &self.name);
        fs::create_dir_all(path.parent().unwrap_or(folder))?;
        if let Some(old) = &self.old {
            fs::write(&path, old)?;
        }
        Ok(path)
    }

    /// Returns whether the temporary file holds the whole new text after `step`.
    fn is_complete_at(&self, step: SaveStep) -> bool {
        self.new.is_empty() || COMPLETE_STEPS.contains(&step)
    }
}

/// Returns a name of 255 characters, the longest that the usual file systems allow.
pub(crate) fn long_name() -> String {
    format!("{}.txt", "n".repeat(251))
}

/// Tries to finish `save`, and returns what came of it, with an error as its text.
pub(crate) fn finish(save: &UnfinishedSave) -> Result<SaveRecovery, String> {
    save.finish().map_err(|error| error.to_string())
}

/// Returns the paths of everything below `folder`, relative to it, without the folder for saves itself, which stays (FILECMD-044).
///
/// # Errors
///
/// Returns why a folder cannot be read.
fn entries_below(folder: &Path) -> io::Result<BTreeSet<PathBuf>> {
    let mut entries = BTreeSet::new();
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(next) = waiting.pop() {
        for entry in fs::read_dir(next)? {
            let found = entry?;
            if found.file_type()?.is_dir() {
                waiting.push(found.path());
            }
            entries.extend(found.path().strip_prefix(folder).map(Path::to_path_buf));
        }
    }
    entries.remove(Path::new(".rt"));
    entries.remove(&Path::new(".rt").join("saves"));
    Ok(entries)
}

/// Returns whether the file `name` is all that is in `folder` and in its folder for saves.
pub(crate) fn holds_only(folder: &Path, name: &str) -> bool {
    entries_below(folder).is_ok_and(|entries| entries == BTreeSet::from([PathBuf::from(name)]))
}

/// Returns a folder and the path of the file `notes.txt` in it, which holds `old`.
///
/// # Errors
///
/// Returns why they could not be made.
fn folder_with_notes(old: &[u8]) -> io::Result<(TempDir, PathBuf)> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("notes.txt");
    fs::write(&path, old)?;
    Ok((folder, path))
}

/// Returns the two versions in `recovery`, when the user has to decide.
pub(crate) fn versions_in(recovery: Result<SaveRecovery, String>) -> Option<TwoVersions> {
    if let Ok(SaveRecovery::Changed(versions)) = recovery { Some(versions) } else { None }
}

/// Covers FILECMD-042: after a crash at any moment a complete new text becomes the file, without a question and with nothing left beside it. A text that is not
/// complete does not, and is not deleted.
#[test]
fn finish_when_a_save_was_cut_off_should_put_the_text_in_place_if_it_is_complete() {
    for (file, place) in CutOff::all().iter().flat_map(|file| Place::ALL.map(|place| (file, place))) {
        for step in SaveStep::ALL {
            // Arrange
            let case = format!("{}, {place:?}, {step:?}", file.case);
            let folder = tempfile::tempdir().expect("a temporary folder can be created");
            let path = file.write_old(folder.path()).expect("the file can be written");
            let mut expected = entries_below(folder.path()).expect("the folder can be read");
            expected.extend(path.strip_prefix(folder.path()).map(Path::to_path_buf));
            let save = place.cut_off(folder.path(), &path, &file.new, step).unwrap_or_else(|error| panic!("{case}: {error}"));
            let before = fs::read(&path).ok();
            let entries_before = entries_below(folder.path()).expect("the folder can be read");

            // Act
            let recovery = finish(&save);

            // Assert
            assert!(is_same_path(save.target(), &path), "{case}: {save:?}");
            assert_eq!(before, if step == SaveStep::NameMissing { None } else { file.old.clone() }, "{case}");
            let found = place.saves(folder.path(), &path).map(|saves| saves.len()).ok();
            let again = finish(&save);
            if file.is_complete_at(step) {
                assert_eq!(recovery, Ok(SaveRecovery::Finished), "{case}");
                assert!(fs::read(&path).is_ok_and(|content| content == file.new), "{case}: the file holds something else than the new text");
                assert_eq!(entries_below(folder.path()).ok(), Some(expected), "{case}");
                assert_eq!((found, again), (Some(0), Ok(SaveRecovery::Gone)), "{case}");
            } else {
                assert_eq!(recovery, Ok(SaveRecovery::Incomplete), "{case}");
                assert_eq!(fs::read(&path).ok(), before, "{case}");
                assert_eq!(entries_below(folder.path()).ok(), Some(entries_before), "{case}");
                assert_eq!((found, again), (Some(1), Ok(SaveRecovery::Incomplete)), "{case}");
            }
        }
    }
}

/// Covers FILECMD-042: the name says that the text is complete only once that was checked.
#[test]
fn is_marked_complete_when_a_save_was_cut_off_should_tell_whether_it_was_checked() {
    for (file, place) in CutOff::all().iter().flat_map(|file| Place::ALL.map(|place| (file, place))) {
        for step in SaveStep::ALL {
            // Arrange
            let folder = tempfile::tempdir().expect("a temporary folder can be created");
            let path = file.write_old(folder.path()).expect("the file can be written");
            let save = place.cut_off(folder.path(), &path, &file.new, step).expect("the save is found");

            // Act
            let is_marked = save.is_marked_complete();

            // Assert
            assert_eq!(is_marked, matches!(step, SaveStep::MarkedComplete | SaveStep::NameMissing), "{}, {place:?}, {step:?}", file.case);
        }
    }
}

/// Covers FILECMD-042: after a power failure the disk can hold something else than what was written, also under a name that says that it is complete. The text
/// is compared with its length and its checksum, so a damaged one never becomes the file.
#[test]
fn finish_when_the_new_text_was_damaged_should_leave_everything_as_it_is() {
    let damages: [(&str, &[u8]); 5] = [
        ("its end is missing", b"the new te"),
        ("it is longer", b"the new text."),
        ("one byte is another", b"the new tExt"),
        ("only zeros", &[0; 12]),
        ("nothing", b""),
    ];
    for (case, damaged) in damages {
        for (step, place) in COMPLETE_STEPS.iter().flat_map(|step| Place::ALL.map(|place| (*step, place))) {
            // Arrange
            let (folder, path) = folder_with_notes(b"old").expect("the file can be written");
            let save = place.cut_off(folder.path(), &path, b"the new text", step).expect("the save is found");
            fs::write(save.temporary_path(), damaged).expect("the temporary file can be written");
            let before = fs::read(&path).ok();

            // Act
            let recovery = finish(&save);

            // Assert
            assert_eq!(recovery, Ok(SaveRecovery::Incomplete), "{case}, {step:?}, {place:?}");
            assert_eq!(fs::read(&path).ok(), before, "{case}, {step:?}, {place:?}");
            assert_eq!(fs::read(save.temporary_path()).ok().as_deref(), Some(damaged), "{case}, {step:?}, {place:?}");
            assert_eq!(place.saves(folder.path(), &path).map(|saves| saves.len()).ok(), Some(1), "{case}, {step:?}, {place:?}");
        }
    }
}

/// Covers FILECMD-042 and FILECMD-043: when somebody else has changed the file since, both versions stay as they are, however often it is tried, and the user
/// gets to see them both.
#[test]
fn finish_when_the_file_was_changed_since_should_keep_both_versions() {
    /// What the case is called, what the file held before the save, and what it holds now.
    type Case = (&'static str, Option<&'static [u8]>, &'static [u8]);
    let cases: [Case; 4] = [
        ("another text", Some(b"old"), b"somebody else's text"),
        ("another text of the same length", Some(b"old"), b"odd"),
        ("emptied", Some(b"old"), b""),
        ("a file where none was", None, b"somebody else's text"),
    ];
    for (case, old, current) in cases {
        for (step, place) in COMPLETE_STEPS.iter().flat_map(|step| Place::ALL.map(|place| (*step, place))) {
            // Arrange
            let folder = tempfile::tempdir().expect("a temporary folder can be created");
            let path = CutOff::new(case, "notes.txt", old, b"").write_old(folder.path()).expect("the file can be written");
            let save = place.cut_off(folder.path(), &path, b"the new text", step).expect("the save is found");
            fs::write(&path, current).expect("the file can be written");

            // Act
            let recoveries = [finish(&save), finish(&save)];

            // Assert
            for recovery in recoveries {
                let versions = versions_in(recovery).unwrap_or_else(|| panic!("{case}, {step:?}, {place:?}: the user is not asked"));
                assert!(is_same_path(versions.target(), &path), "{case}, {step:?}, {place:?}: {versions:?}");
                assert_eq!(versions.version(SavedVersion::Current).content(), current, "{case}, {step:?}, {place:?}");
                assert_eq!(versions.version(SavedVersion::New).content(), b"the new text", "{case}, {step:?}, {place:?}");
                let modified = fs::metadata(&path).and_then(|metadata| metadata.modified()).ok();
                assert_eq!(Some(versions.version(SavedVersion::Current).modified()), modified, "{case}, {step:?}, {place:?}");
            }
            assert_eq!(fs::read(&path).ok().as_deref(), Some(current), "{case}, {step:?}, {place:?}");
            assert_eq!(fs::read(save.temporary_path()).ok().as_deref(), Some(b"the new text".as_slice()), "{case}, {step:?}, {place:?}");
        }
    }
}

/// Covers FILECMD-042: what matters is the text of the file, not its time, which Git and others change without changing the text. A file that was deleted since
/// is restored, and one that already holds the new text is finished.
#[test]
fn finish_when_there_is_nothing_to_decide_should_not_ask() {
    type Change = fn(&Path) -> io::Result<()>;
    let changes: [(&str, Change); 4] = [
        ("only its time is another", |path| File::options().write(true).open(path)?.set_modified(SystemTime::UNIX_EPOCH)),
        ("written again", |path| fs::write(path, "old")),
        ("deleted", |path| fs::remove_file(path)),
        ("it holds the new text", |path| fs::write(path, "the new text")),
    ];
    for (case, change) in changes {
        for (step, place) in [SaveStep::Written, SaveStep::MarkedComplete].iter().flat_map(|step| Place::ALL.map(|place| (*step, place))) {
            // Arrange
            let (folder, path) = folder_with_notes(b"old").expect("the file can be written");
            let save = place.cut_off(folder.path(), &path, b"the new text", step).expect("the save is found");
            change(&path).expect("the file can be changed");

            // Act
            let recovery = finish(&save);

            // Assert
            assert_eq!(recovery, Ok(SaveRecovery::Finished), "{case}, {step:?}, {place:?}");
            assert_eq!(fs::read(&path).ok().as_deref(), Some(b"the new text".as_slice()), "{case}, {step:?}, {place:?}");
            assert!(holds_only(folder.path(), "notes.txt"), "{case}, {step:?}, {place:?}");
        }
    }
}

/// Covers FILECMD-038 and FILECMD-042: a file that was protected against writing since is not written, and the new text waits for the next try.
#[test]
fn finish_when_the_file_is_protected_should_fail_and_keep_the_new_text() {
    for place in Place::ALL {
        // Arrange
        let (folder, path) = folder_with_notes(b"old").expect("the file can be written");
        let save = place.cut_off(folder.path(), &path, b"the new text", SaveStep::MarkedComplete).expect("the save is found");
        let usual = fs::metadata(&path).expect("the file is there").permissions();
        let mut protected = usual.clone();
        protected.set_readonly(true);
        fs::set_permissions(&path, protected).expect("the file can be protected against writing");

        // Act
        let refused = finish(&save);
        let recovered = save.recover();

        // Assert
        let after_refusal = (fs::read(&path).ok(), fs::read(save.temporary_path()).ok());
        fs::set_permissions(&path, usual).expect("the protection can be taken away");
        let reason = refused.expect_err("a protected file is not written");
        assert_eq!(recovered, SaveRecovery::Failed { reason }, "{place:?}");
        assert_eq!(after_refusal, (Some(b"old".to_vec()), Some(b"the new text".to_vec())));
        assert_eq!(finish(&save), Ok(SaveRecovery::Finished));
        assert_eq!(fs::read(&path).ok().as_deref(), Some(b"the new text".as_slice()));
    }
}

/// Covers FILECMD-042: a save that is running looks the same on the disk and is not disturbed, whoever looks.
#[test]
fn finish_when_the_save_is_still_running_should_leave_it_alone() {
    for (file, place) in CutOff::all().iter().flat_map(|file| Place::ALL.map(|place| (file, place))) {
        for step in SaveStep::ALL {
            // Arrange
            let case = format!("{}, {place:?}, {step:?}", file.case);
            let folder = tempfile::tempdir().expect("a temporary folder can be created");
            let path = file.write_old(folder.path()).expect("the file can be written");
            let held = place.start(folder.path(), &path, &file.new, step).expect("the save starts");
            let found = place.saves(folder.path(), &path).expect("the folder can be read");
            let before = (fs::read(&path).ok(), entries_below(folder.path()).ok());

            // Act
            let recoveries: Vec<_> = found.iter().map(finish).collect();

            // Assert
            assert_eq!(recoveries, [Ok(SaveRecovery::StillRunning)], "{case}");
            assert_eq!((fs::read(&path).ok(), entries_below(folder.path()).ok()), before, "{case}");
            drop(held);
            let expected = if file.is_complete_at(step) { SaveRecovery::Finished } else { SaveRecovery::Incomplete };
            assert_eq!(found.iter().map(finish).collect::<Vec<_>>(), [Ok(expected)], "{case}");
        }
    }
}

/// Another process of this test program, which saves a file as another Rustide would. It is ended with this value.
struct OtherRustide {
    /// The process.
    process: Child,
    /// What it writes.
    output: BufReader<ChildStdout>,
}

impl OtherRustide {
    /// Starts the test `test` of this program in a process of its own, which saves the file at `path` with its temporary files in `place`.
    ///
    /// # Errors
    ///
    /// Returns why the process could not be started.
    fn start(test: &str, path: &Path, place: Place) -> io::Result<Self> {
        let mut command = Command::new(env::current_exe()?);
        command.args(["--exact", &format!("unfinished_saves::{test}"), "--nocapture"]).env(FILE_OF_THE_OTHER, path);
        if place == Place::SavesFolder {
            command.env(USES_SAVES_FOLDER, "yes");
        }
        let mut process = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let output = process.stdout.take().ok_or_else(|| io::Error::other("the process has no output"))?;
        Ok(Self { process, output: BufReader::new(output) })
    }

    /// Waits until the process has written [`READY`] `count` times.
    ///
    /// # Errors
    ///
    /// Returns an error when it has ended before that.
    fn wait_until_ready(&mut self, count: usize) -> io::Result<()> {
        let mut line = String::new();
        let mut seen = 0;
        while seen < count {
            line.clear();
            if self.output.read_line(&mut line)? == 0 {
                return Err(io::Error::other("the other process has ended"));
            }
            seen += usize::from(line.contains(READY));
        }
        Ok(())
    }

    /// Ends the process at once, as a crash does, and waits until it is gone.
    ///
    /// # Errors
    ///
    /// Returns why it could not be ended.
    fn crash(&mut self) -> io::Result<()> {
        self.process.kill()?;
        self.process.wait().map(drop)
    }
}

impl Drop for OtherRustide {
    fn drop(&mut self) {
        // After a crash this does nothing more.
        drop(self.crash());
    }
}

/// Returns the file that this process saves when it runs as the other Rustide, its folder, and where the temporary files are.
fn work_of_the_other() -> Option<(PathBuf, PathBuf, Place)> {
    let path = env::var_os(FILE_OF_THE_OTHER).map(PathBuf::from)?;
    let place = if env::var_os(USES_SAVES_FOLDER).is_some() { Place::SavesFolder } else { Place::Beside };
    Some((path.parent()?.to_path_buf(), path, place))
}

/// Tells the test that started this process that it has come so far.
///
/// # Errors
///
/// Returns an error when nobody reads that any more.
fn tell_ready() -> io::Result<()> {
    let mut output = io::stdout().lock();
    writeln!(output, "{READY}")?;
    output.flush()
}

/// Covers FILECMD-042: a save of another Rustide is left alone while that runs. When it has crashed the save is finished.
#[test]
fn finish_when_another_process_is_saving_should_wait_for_its_end() {
    if let Some((root, path, place)) = work_of_the_other() {
        let _held = place.start(&root, &path, b"the new text", SaveStep::NameMissing).expect("the save starts");
        tell_ready().expect("the test listens");
        // This lasts until the test ends this process, or is gone itself.
        let _length = io::stdin().read_to_end(&mut Vec::new()).expect("the test keeps the input open");
        return;
    }
    for place in Place::ALL {
        // Arrange
        let (folder, path) = folder_with_notes(b"old").expect("the file can be written");
        let mut other = OtherRustide::start("finish_when_another_process_is_saving_should_wait_for_its_end", &path, place).expect("the program starts");
        other.wait_until_ready(1).expect("the other process saves");
        let saves = place.saves(folder.path(), &path).expect("the folder can be read");

        // Act
        let while_it_runs: Vec<_> = saves.iter().map(finish).collect();

        // Assert
        assert_eq!(while_it_runs, [Ok(SaveRecovery::StillRunning)], "{place:?}");
        assert!(!path.exists(), "{place:?}: the save was disturbed");
        other.crash().expect("the process can be ended");
        assert_eq!(saves.iter().map(finish).collect::<Vec<_>>(), [Ok(SaveRecovery::Finished)], "{place:?}");
        assert_eq!(fs::read(&path).ok().as_deref(), Some(b"the new text".as_slice()), "{place:?}");
    }
}

/// Covers FILECMD-038 and FILECMD-042 with real saves: wherever another process is killed while it saves over and over, the file is there after the recovery,
/// as a whole, and no complete text is left beside it.
#[test]
fn finish_when_a_process_was_killed_while_saving_should_leave_one_whole_text() {
    let texts = [vec![b'a'; 300_000], vec![b'b'; 500_000]];
    if let Some((root, path, place)) = work_of_the_other() {
        for text in texts.iter().cycle() {
            place.write(&root, &path, text).expect("the file can be saved");
            tell_ready().expect("the test listens");
        }
    }
    for (save_count, place) in (1..=5).flat_map(|count| Place::ALL.map(|place| (count, place))) {
        // Arrange
        let case = format!("after {save_count} saves, {place:?}");
        let (folder, path) = folder_with_notes(&texts[0]).expect("the file can be written");
        fs::create_dir_all(saves_of(folder.path()).path()).expect("the folder can be created");
        let mut other =
            OtherRustide::start("finish_when_a_process_was_killed_while_saving_should_leave_one_whole_text", &path, place).expect("the program starts");
        other.wait_until_ready(save_count).expect("the other process saves");
        other.crash().expect("the process can be ended");
        let saves = place.saves(folder.path(), &path).expect("the folder can be read");

        // Act
        let recoveries: Vec<_> = saves.iter().map(finish).collect();

        // Assert
        let is_expected = match recoveries.as_slice() {
            [] | [Ok(SaveRecovery::Finished)] => holds_only(folder.path(), "notes.txt"),
            [Ok(SaveRecovery::Incomplete)] => true,
            _ => false,
        };
        assert!(is_expected, "{case}: {recoveries:?}, {:?}", entries_below(folder.path()));
        let text = fs::read(&path).unwrap_or_else(|error| panic!("{case}: {error}"));
        assert!(texts.contains(&text), "{case}: {} bytes", text.len());
    }
}

/// Covers FILECMD-042: after several crashes the newest save is finished first. An older one with another text is for the user to decide, and one with the same
/// text is finished as well.
#[test]
fn saves_when_a_file_has_several_should_begin_with_the_newest() {
    let cases = [(b"an older text".as_slice(), true), (b"the new text", false)];
    for ((earlier_text, is_asked), place) in cases.iter().flat_map(|case| Place::ALL.map(|place| (*case, place))) {
        // Arrange
        let (folder, path) = folder_with_notes(b"old").expect("the file can be written");
        let earlier = place.cut_off(folder.path(), &path, earlier_text, SaveStep::MarkedComplete).expect("the save is found");
        let later = place.cut_off(folder.path(), &path, b"the new text", SaveStep::Written).expect("the save is found");
        let an_hour_ago = SystemTime::now().checked_sub(Duration::from_secs(3_600)).expect("the clock is right");
        let earlier_file = File::options().write(true).open(earlier.temporary_path()).expect("the temporary file is there");
        earlier_file.set_modified(an_hour_ago).expect("its time can be set");
        drop(earlier_file);

        // Act
        let saves = place.saves(folder.path(), &path).expect("the folder can be read");

        // Assert
        let order: Vec<&Path> = saves.iter().map(UnfinishedSave::temporary_path).collect();
        assert_eq!(order, [later.temporary_path(), earlier.temporary_path()]);
        assert_eq!(finish(&later), Ok(SaveRecovery::Finished));
        let earlier_recovery = finish(&earlier);
        if is_asked {
            let versions = versions_in(earlier_recovery).expect("the user is asked");
            assert_eq!(versions.version(SavedVersion::New).content(), earlier_text);
            assert!(earlier.temporary_path().exists(), "the older text was discarded");
        } else {
            assert_eq!(earlier_recovery, Ok(SaveRecovery::Finished));
        }
        assert_eq!(fs::read(&path).ok().as_deref(), Some(b"the new text".as_slice()));
    }
}

/// Covers FILECMD-042: a save of the same file that goes on as usual after the crash does not discard the text that was cut off.
#[test]
fn write_whole_file_when_there_is_an_unfinished_save_should_not_discard_it() {
    for (step, place) in COMPLETE_STEPS.iter().flat_map(|step| Place::ALL.map(|place| (*step, place))) {
        // Arrange
        let (folder, path) = folder_with_notes(b"old").expect("the file can be written");
        let save = place.cut_off(folder.path(), &path, b"the new text", step).expect("the save is found");

        // Act
        let written = place.write(folder.path(), &path, b"a later text");

        // Assert
        assert!(written.is_ok(), "{step:?}, {place:?}: {written:?}");
        let versions = versions_in(finish(&save)).unwrap_or_else(|| panic!("{step:?}, {place:?}: the user is not asked"));
        assert_eq!(versions.version(SavedVersion::Current).content(), b"a later text", "{step:?}, {place:?}");
        assert_eq!(versions.version(SavedVersion::New).content(), b"the new text", "{step:?}, {place:?}");
    }
}

/// Covers FILECMD-042: the folder itself is looked through and none below it, and what is no unfinished save is not taken for one.
#[test]
fn in_folder_when_there_are_other_files_should_return_only_unfinished_saves_of_that_folder() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let below = folder.path().join("below");
    fs::create_dir_all(&below).expect("the folder can be created");
    let others =
        [".rustide-save-0123456789abcdef.tmp", ".rustide-save-.tmp", ".rustide-save-complete-.tmp", ".rustide-save-complete-notes.txt.tmp", "notes.tmp"];
    for name in others {
        fs::write(folder.path().join(name), "text").expect("the file can be written");
    }
    fs::create_dir_all(folder.path().join(".rustide-save-empty.tmp")).expect("the folder can be created");
    let there = Place::Beside.cut_off(&below, &below.join("notes.txt"), b"the new text", SaveStep::Written).expect("the save is found");
    let names_before = entries_below(folder.path()).expect("the folder can be read");
    let here = Place::Beside.cut_off(folder.path(), &folder.path().join("notes.txt"), b"the new text", SaveStep::Written).expect("the save is found");

    // Act
    let saves = UnfinishedSave::in_folder(folder.path()).expect("the folder can be read");

    // Assert
    let found: Vec<&Path> = saves.iter().map(UnfinishedSave::temporary_path).collect();
    assert_eq!(found, [here.temporary_path()]);
    assert!(there.temporary_path().exists());
    assert_eq!(finish(&here), Ok(SaveRecovery::Finished));
    let names_after = entries_below(folder.path()).expect("the folder can be read");
    assert_eq!(names_after.difference(&names_before).collect::<Vec<_>>(), [Path::new("notes.txt")]);
    assert!(names_before.is_subset(&names_after), "{names_after:?}");
}

#[test]
fn in_folder_when_the_folder_is_missing_should_fail() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");

    // Act
    let saves = UnfinishedSave::in_folder(&folder.path().join("missing"));

    // Assert
    assert!(saves.is_err(), "{saves:?}");
}

/// Covers FILECMD-042: the name of a temporary file tells exactly which file it belongs to.
#[test]
fn of_file_when_other_files_have_unfinished_saves_should_return_only_its_own() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let long = long_name();
    let names = ["notes.txt", "my-notes.txt", "new-notes.txt", "complete-notes.txt", "notes.txt.tmp", "notes", long.as_str()];
    for name in names {
        drop(start_whole_file(&folder.path().join(name), name.as_bytes(), SaveStep::MarkedComplete).unwrap_or_else(|error| panic!("{name}: {error}")));
    }

    for name in names {
        // Act
        let saves = UnfinishedSave::of_file(&folder.path().join(name)).expect("the folder can be read");

        // Assert
        let targets: Vec<Option<&OsStr>> = saves.iter().map(|save| save.target().file_name()).collect();
        assert_eq!(targets, [Some(OsStr::new(name))]);
    }
}

#[test]
fn of_file_when_there_is_nothing_to_finish_should_return_nothing() {
    // Arrange
    let (folder, path) = folder_with_notes(b"old").expect("the file can be written");
    let cases = [("no save", path), ("no file", folder.path().join("missing.txt")), ("no folder", folder.path().join("missing").join("notes.txt"))];

    for (case, asked) in cases {
        // Act
        let saves = UnfinishedSave::of_file(&asked);

        // Assert
        assert_eq!(saves.map(|found| found.len()).map_err(|error| error.to_string()), Ok(0), "{case}");
    }
}

/// Covers FILECMD-038 and FILECMD-042: the save of a file behind a link is finished where the link leads, and the link stays one.
#[cfg(unix)]
#[test]
fn of_file_when_the_path_is_a_link_should_find_the_save_where_it_leads() {
    use std::os::unix::fs::symlink;

    for step in COMPLETE_STEPS {
        // Arrange
        let (folder, path) = folder_with_notes(b"old").expect("the file can be written");
        let elsewhere = tempfile::tempdir().expect("a temporary folder can be created");
        let (second, first) = (elsewhere.path().join("second.txt"), elsewhere.path().join("first.txt"));
        symlink(&path, &second).expect("a link can be made");
        symlink(&second, &first).expect("a link can be made");
        drop(start_whole_file(&first, b"the new text", step).expect("the save starts"));

        // Act
        let saves = UnfinishedSave::of_file(&first).expect("the folder can be read");

        // Assert
        let targets: Vec<bool> = saves.iter().map(|save| is_same_path(save.target(), &path)).collect();
        assert_eq!(targets, [true], "{step:?}: {saves:?}");
        assert_eq!(saves.iter().map(finish).collect::<Vec<_>>(), [Ok(SaveRecovery::Finished)], "{step:?}");
        assert_eq!(fs::read(&first).ok().as_deref(), Some(b"the new text".as_slice()), "{step:?}");
        assert!([&first, &second].iter().all(|link| fs::symlink_metadata(link).is_ok_and(|metadata| metadata.is_symlink())), "{step:?}");
        assert!(holds_only(folder.path(), "notes.txt"), "{step:?}");
    }
}

/// Covers FILECMD-038 and FILECMD-042: the file that a save is finished for keeps its permission bits.
#[cfg(unix)]
#[test]
fn finish_when_the_file_is_a_script_should_leave_it_one() {
    use std::os::unix::fs::PermissionsExt as _;

    for (step, place) in COMPLETE_STEPS.iter().flat_map(|step| Place::ALL.map(|place| (*step, place))) {
        // Arrange
        let (folder, path) = folder_with_notes(b"old").expect("the file can be written");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o754)).expect("the bits can be set");
        let save = place.cut_off(folder.path(), &path, b"the new text", step).expect("the save is found");

        // Act
        let recovery = finish(&save);

        // Assert
        assert_eq!(recovery, Ok(SaveRecovery::Finished), "{step:?}, {place:?}");
        assert_eq!(fs::metadata(&path).map(|metadata| metadata.permissions().mode() & 0o777).ok(), Some(0o754), "{step:?}, {place:?}");
    }
}

/// Covers FILECMD-042: what a save leaves beside the file is recognized by its path alone at every step, so that no list of files shows it. The file is not.
#[test]
fn is_temporary_file_when_a_save_is_on_its_way_should_recognize_what_it_made() {
    for (name, place) in ["notes.txt".to_owned(), long_name()].iter().flat_map(|name| Place::ALL.map(|place| (name, place))) {
        for step in SaveStep::ALL {
            // Arrange
            let folder = tempfile::tempdir().expect("a temporary folder can be created");
            let path = folder.path().join(name);
            let held = place.start(folder.path(), &path, b"the new text", step).expect("the save starts");
            let entries = entries_below(folder.path()).expect("the folder can be read");

            // Act
            let is_temporary = is_temporary_file(held.temporary_path());

            // Assert
            assert!(is_temporary, "{step:?}: {held:?}");
            assert!(!entries.is_empty() && entries.iter().all(|entry| is_temporary_file(&folder.path().join(entry))), "{step:?}: {entries:?}");
            assert!(!is_temporary_file(&path), "{step:?}: {name}");
        }
    }
}

/// Returns the folder of a solution with the folder for its saves, and a folder `Outside` beside it, both in a temporary folder.
///
/// # Errors
///
/// Returns why they could not be made.
fn solution_beside_another_folder() -> io::Result<(TempDir, PathBuf, PathBuf)> {
    let folder = tempfile::tempdir()?;
    let (root, outside) = (folder.path().join("Shop"), folder.path().join("Outside"));
    fs::create_dir_all(saves_of(&root).path())?;
    fs::create_dir_all(&outside)?;
    Ok((folder, root, outside))
}

/// Covers FILECMD-044: while a save runs nothing is to be seen beside the file, and nothing is left when it has ended.
#[test]
fn write_whole_file_through_when_called_should_never_have_anything_beside_the_file() {
    for file in CutOff::all() {
        for step in SaveStep::ALL {
            // Arrange
            let case = format!("{}, {step:?}", file.case);
            let folder = tempfile::tempdir().expect("a temporary folder can be created");
            let path = file.write_old(folder.path()).expect("the file can be written");
            let saves = saves_of(folder.path());
            let mut expected = entries_below(folder.path()).expect("the folder can be read");
            let held = start_whole_file_through(&saves, &path, &file.new, step).unwrap_or_else(|error| panic!("{case}: {error}"));
            let while_it_runs = entries_below(folder.path()).expect("the folder can be read");
            let is_in_saves = held.temporary_path().starts_with(saves.path());
            drop(held);
            fs::remove_dir_all(saves.path()).and_then(|()| fs::create_dir_all(saves.path())).expect("the folder can be emptied");

            // Act
            let written = write_whole_file_through(&saves, &path, &file.new);

            // Assert
            let beside: Vec<_> = while_it_runs.difference(&expected).filter(|entry| !entry.starts_with(".rt")).collect();
            assert!(is_in_saves && beside.is_empty(), "{case}: {beside:?}");
            assert!(written.is_ok(), "{case}: {written:?}");
            assert!(fs::read(&path).is_ok_and(|content| content == file.new), "{case}");
            expected.extend(path.strip_prefix(folder.path()).map(Path::to_path_buf));
            assert_eq!(entries_below(folder.path()).ok(), Some(expected), "{case}");
        }
    }
}

/// Covers FILECMD-044: what counts is the real place of the file. One that is reached through a link is saved where it is.
#[test]
fn start_when_a_link_leads_to_the_file_should_go_by_its_real_place() {
    // Arrange
    let (folder, root, outside) = solution_beside_another_folder().expect("the folders can be made");
    let inside = root.join("App");
    fs::create_dir_all(&inside).expect("the folder can be created");
    link_folder(&outside, &root.join("out")).expect("a link can be made");
    link_folder(&inside, &folder.path().join("in")).expect("a link can be made");
    let cases = [
        ("a link in the solution that leads out", root.join("out").join("notes.txt"), false),
        ("a link elsewhere that leads into the solution", folder.path().join("in").join("notes.txt"), true),
        ("a path with .. that stays in", root.join("App").join("..").join("notes.txt"), true),
        ("a path with .. that leads out", root.join("..").join("Outside").join("other.txt"), false),
        ("a folder whose name begins with that of the solution", folder.path().join("Shop2").join("notes.txt"), false),
    ];
    fs::create_dir_all(folder.path().join("Shop2")).expect("the folder can be created");

    for (case, path, is_in_saves) in cases {
        // Act
        let held = start_whole_file_through(&saves_of(&root), &path, b"the new text", SaveStep::Written).unwrap_or_else(|error| panic!("{case}: {error}"));

        // Assert
        assert_eq!(held.temporary_path().starts_with(saves_of(&root).path()), is_in_saves, "{case}: {held:?}");
        drop(held);
        let written = write_whole_file_through(&saves_of(&root), &path, b"the new text");
        assert!(written.is_ok(), "{case}: {written:?}");
        assert_eq!(fs::read(&path).ok().as_deref(), Some(b"the new text".as_slice()), "{case}");
    }
}

/// Covers FILECMD-044 and SOLSTATE-009: without a folder that can be used the file is saved all the same, and nothing is made or changed in its place.
#[test]
fn write_whole_file_through_when_the_folder_cannot_be_used_should_save_all_the_same() {
    type Prepare = fn(&Path, &Path) -> io::Result<()>;
    let cases: [(&str, Prepare); 5] = [
        ("no .rt", |root, _| fs::remove_dir_all(root.join(".rt"))),
        ("no saves in it", |root, _| fs::remove_dir(root.join(".rt").join("saves"))),
        ("a file with the name of the folder", |root, _| {
            fs::remove_dir(root.join(".rt").join("saves")).and_then(|()| fs::write(root.join(".rt").join("saves"), "a file"))
        }),
        (".rt is a link", |root, outside| {
            fs::remove_dir_all(root.join(".rt"))?;
            fs::create_dir_all(outside.join("saves"))?;
            link_folder(outside, &root.join(".rt"))
        }),
        ("the folder is a link", |root, outside| {
            fs::remove_dir(root.join(".rt").join("saves"))?;
            link_folder(outside, &root.join(".rt").join("saves"))
        }),
    ];
    for (case, prepare) in cases {
        // Arrange
        let (folder, root, outside) = solution_beside_another_folder().expect("the folders can be made");
        prepare(&root, &outside).unwrap_or_else(|error| panic!("{case}: {error}"));
        let path = root.join("notes.txt");
        fs::write(&path, "old").expect("the file can be written");
        let before = entries_below(folder.path()).expect("the folder can be read");

        // Act
        let written = write_whole_file_through(&saves_of(&root), &path, b"the new text");

        // Assert
        assert!(written.is_ok(), "{case}: {written:?}");
        assert_eq!(fs::read(&path).ok().as_deref(), Some(b"the new text".as_slice()), "{case}");
        assert_eq!(entries_below(folder.path()).ok(), Some(before), "{case}");
        let saves = UnfinishedSave::in_saves_folder(&saves_of(&root)).map(|found| found.len());
        assert!(case.starts_with("a file") || saves.as_ref().is_ok_and(|count| *count == 0), "{case}: {saves:?}");
    }
}

/// Covers FILECMD-044 and SOLSTATE-009: where `.rt` or the folder in it is a link, the temporary file is beside the file, at every step.
#[test]
fn start_when_the_folder_is_behind_a_link_should_have_the_temporary_file_beside_the_file() {
    for linked in [".rt", ".rt/saves"] {
        for step in SaveStep::ALL {
            // Arrange
            let (_folder, root, outside) = solution_beside_another_folder().expect("the folders can be made");
            let link = path_below(&root, linked);
            fs::remove_dir_all(&link).expect("the folder can be deleted");
            fs::create_dir_all(outside.join("saves")).expect("the folder can be created");
            link_folder(&outside, &link).expect("a link can be made");
            let path = root.join("notes.txt");

            // Act
            let held = start_whole_file_through(&saves_of(&root), &path, b"the new text", step).expect("the save starts");

            // Assert
            assert!(is_same_path(held.temporary_path().parent().unwrap_or(&root), &root), "{linked}, {step:?}: {held:?}");
            assert_eq!(entries_below(&outside).ok(), Some(BTreeSet::from([PathBuf::from("saves")])), "{linked}, {step:?}");
        }
    }
}

/// Covers FILECMD-044: a solution can come with `.rt` as a link to a folder where somebody else's saves are. They are not touched.
#[test]
fn in_saves_folder_when_it_is_behind_a_link_should_find_nothing() {
    for linked in [".rt", ".rt/saves"] {
        // Arrange
        let (_folder, root, outside) = solution_beside_another_folder().expect("the folders can be made");
        let save = Place::SavesFolder.cut_off(&outside, &outside.join("notes.txt"), b"the new text", SaveStep::MarkedComplete).expect("the save is found");
        let link = path_below(&root, linked);
        fs::remove_dir_all(&link).expect("the folder can be deleted");
        link_folder(&path_below(&outside, linked), &link).expect("a link can be made");

        // Act
        let saves = UnfinishedSave::in_saves_folder(&saves_of(&root));

        // Assert
        assert_eq!(saves.map(|found| found.len()).map_err(|error| error.to_string()), Ok(0), "{linked}");
        assert!(save.temporary_path().exists() && !root.join("notes.txt").exists(), "{linked}");
    }
}

/// Covers FILECMD-044: everything in the folder belongs to it, whatever file of the solution it is for, and what is no unfinished save is left alone.
#[test]
fn in_saves_folder_when_there_are_several_saves_should_return_them_all_and_nothing_else() {
    // Arrange
    let (_folder, root, _outside) = solution_beside_another_folder().expect("the folders can be made");
    let names = ["Shop.slnx", "App/App.csproj", "App/notes.txt", "Other/notes.txt"];
    for name in names {
        fs::create_dir_all(path_below(&root, name).parent().unwrap_or(&root)).expect("the folder can be created");
        drop(Place::SavesFolder.start(&root, &path_below(&root, name), name.as_bytes(), SaveStep::MarkedComplete).expect("the save starts"));
    }
    let others = ["notes.txt", ".rustide-save-0123456789abcdef.tmp", ".rustide-save-complete-.tmp"].map(|name| saves_of(&root).path().join(name));
    for other in &others {
        fs::write(other, "text").expect("the file can be written");
    }

    // Act
    let saves = UnfinishedSave::in_saves_folder(&saves_of(&root)).expect("the folder can be read");

    // Assert
    assert_eq!(saves.len(), names.len(), "{saves:?}");
    for save in &saves {
        assert_eq!(finish(save), Ok(SaveRecovery::Finished), "{save:?}");
    }
    for name in names {
        assert_eq!(fs::read_to_string(path_below(&root, name)).ok().as_deref(), Some(name));
    }
    assert!(others.iter().all(|other| other.exists()));
}

/// Renames the temporary file of a complete save for `notes.txt` in the folder `root`, so that it says it belongs to `named`, as somebody could forge one.
/// The save would replace a file with the text `old`, or create one when that is `None`.
///
/// # Errors
///
/// Returns why that did not work.
fn forge(place: Place, root: &Path, named: &str, old: Option<&str>) -> io::Result<PathBuf> {
    let path = root.join("notes.txt");
    if let Some(text) = old {
        fs::write(&path, text)?;
    }
    let held = place.start(root, &path, b"the new text", SaveStep::MarkedComplete)?;
    let temporary = held.temporary_path().to_path_buf();
    drop(held);
    if old.is_some() {
        fs::remove_file(path)?;
    }
    let name = temporary.file_name().and_then(OsStr::to_str).and_then(|name| name.strip_suffix("notes.txt.tmp"));
    let start = name.ok_or_else(|| io::Error::other("the name of the temporary file does not end as it should"))?;
    let forged = temporary.with_file_name(format!("{start}{}.tmp", named.replace('%', "%25").replace('/', "%2F")));
    fs::rename(temporary, &forged)?;
    Ok(forged)
}

/// The files in the solution's folder that a forged save could aim at, below folders with names that are closed.
const CLOSED_FILES: [&str; 10] = [
    ".git/config",
    ".git/hooks/post-checkout",
    ".rt/Shop.slnx/documents.json",
    ".rt/x.txt",
    "worktree/.git",
    "nested/.git/config",
    "nested/.rt/x.txt",
    "nested/other/notes.txt",
    "App/notes.txt",
    "Shop.slnx",
];

/// Makes the folders of a solution and one beside it anew, with a link between them, and with files that hold `old` unless that is `None`.
///
/// # Errors
///
/// Returns why they could not be made.
fn lay_out(root: &Path, outside: &Path, old: Option<&str>) -> io::Result<()> {
    for folder in [root, outside] {
        fs::remove_dir_all(folder)?;
    }
    fs::create_dir_all(saves_of(root).path())?;
    fs::create_dir_all(outside.join("deep"))?;
    let files = CLOSED_FILES.iter().map(|name| path_below(root, name)).chain(["x.txt", "deep/x.txt"].map(|name| path_below(outside, name)));
    for path in files {
        fs::create_dir_all(path.parent().unwrap_or(root))?;
        if let Some(text) = old {
            fs::write(path, text)?;
        }
    }
    link_folder(outside, &root.join("out"))?;
    link_folder(outside, &root.join("App").join("out"))
}

/// Returns everything below `folders` with the content of the files.
fn everything_in(folders: [&Path; 2]) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let paths = folders.into_iter().flat_map(|folder| entries_below(folder).unwrap_or_default().into_iter().map(|entry| folder.join(entry)));
    paths.map(|path| (path.clone(), fs::read(path).ok())).collect()
}

/// Covers FILECMD-044: a solution from somebody else can bring saves that name files elsewhere, or files that make Git run a program. None of them is ever
/// finished, whether such a file is there or not, and none is deleted.
#[test]
fn finish_when_the_place_is_forged_should_refuse_and_change_nothing() {
    let (_folder, root, outside) = solution_beside_another_folder().expect("the folders can be made");
    let absolute = outside.join("x.txt").to_string_lossy().replace('\\', "/");
    let without_drive = absolute.split_once(':').map_or(absolute.as_str(), |(_, rest)| rest);
    let mut named = vec![
        "../Outside/x.txt",
        "../x.txt",
        "App/../x.txt",
        "App/../../Outside/x.txt",
        "./../Outside/x.txt",
        "out/x.txt",
        "App/out/deep/x.txt",
        "/x.txt",
        without_drive,
        ".git/config",
        ".git/hooks/post-checkout",
        ".GIT/config",
        ".git",
        "worktree/.git",
        "nested/.git",
        "nested/.git/config",
        ".rt/Shop.slnx/documents.json",
        ".rt/x.txt",
        ".rt/saves/x.txt",
        ".RT/x.txt",
        ".rt",
        "nested/.rt/x.txt",
        "",
        ".",
        "..",
        "/",
        "App",
    ];
    if cfg!(windows) {
        named.extend([absolute.as_str(), "C:x.txt", ".git./config", ".git /config", ".rt./x.txt", "App/notes.txt:stream", ".git::$INDEX_ALLOCATION/config"]);
        lay_out(&root, &outside, Some("old")).expect("the folders can be made");
        // Not every drive makes short names.
        if root.join("GIT~1").join("config").exists() {
            named.push("GIT~1/config");
        }
    }
    for (name, old) in named.iter().flat_map(|name| [None, Some("old")].map(|old| (*name, old))) {
        // Arrange
        let case = format!("{name:?}, in place of {old:?}");
        lay_out(&root, &outside, old).unwrap_or_else(|error| panic!("{case}: {error}"));
        let forged = match forge(Place::SavesFolder, &root, name, old) {
            Ok(forged) => forged,
            // Windows has no files with such a name, so nobody can bring one.
            Err(_) if cfg!(windows) && name.contains(':') => continue,
            Err(error) => panic!("{case}: {error}"),
        };
        let before = everything_in([&root, &outside]);
        let saves = UnfinishedSave::in_saves_folder(&saves_of(&root)).expect("the folder can be read");

        // Act
        let refusals: Vec<_> = saves.iter().map(|save| (finish(save).is_err(), matches!(save.recover(), SaveRecovery::Failed { .. }))).collect();

        // Assert
        assert_eq!(refusals, [(true, true)], "{case}");
        assert_eq!(everything_in([&root, &outside]), before, "{case}");
        assert!(forged.exists(), "{case}");
    }
}

/// Covers FILECMD-044: the name of a temporary file beside its file can be forged as well. It names one file in the same folder, and never `.git` or `.rt`.
#[test]
fn finish_when_the_name_beside_the_file_is_forged_should_refuse_and_change_nothing() {
    for (name, old) in [".git", ".GIT", ".rt", "../x.txt", "App/notes.txt", ".."].iter().flat_map(|name| [None, Some("old")].map(|old| (*name, old))) {
        // Arrange
        let case = format!("{name:?}, in place of {old:?}");
        let (_folder, root, outside) = solution_beside_another_folder().expect("the folders can be made");
        lay_out(&root, &outside, old).unwrap_or_else(|error| panic!("{case}: {error}"));
        // This folder is a worktree: its `.git` is a file.
        let folder = root.join("worktree");
        let forged = forge(Place::Beside, &folder, name, old).unwrap_or_else(|error| panic!("{case}: {error}"));
        let before = everything_in([&root, &outside]);
        let saves = UnfinishedSave::in_folder(&folder).expect("the folder can be read");

        // Act
        let refusals: Vec<_> = saves.iter().map(|save| (finish(save).is_err(), matches!(save.recover(), SaveRecovery::Failed { .. }))).collect();

        // Assert
        assert_eq!(refusals, [(true, true)], "{case}");
        assert_eq!(everything_in([&root, &outside]), before, "{case}");
        assert!(forged.exists(), "{case}");
    }
}

/// Covers FILECMD-044: names that only resemble those two are ordinary, so nothing of the user stays unsaved because of them.
#[test]
fn finish_when_a_name_only_resembles_a_closed_one_should_finish_the_save() {
    let names = [".github/x.yml", ".gitignore", ".gitattributes", "x.git", "x.git/config", "git/config", ".rtf", ".rt2/x.txt", "rt/x.txt", "..git/x.txt"];
    for (name, place) in names.iter().flat_map(|name| Place::ALL.map(|place| (*name, place))) {
        // Arrange
        let (_folder, root, _outside) = solution_beside_another_folder().expect("the folders can be made");
        let path = path_below(&root, name);
        fs::create_dir_all(path.parent().unwrap_or(&root)).expect("the folder can be created");
        fs::write(&path, "old").expect("the file can be written");
        let save = place.cut_off(&root, &path, b"the new text", SaveStep::MarkedComplete).expect("the save is found");

        // Act
        let recovery = finish(&save);

        // Assert
        assert_eq!(recovery, Ok(SaveRecovery::Finished), "{name}, {place:?}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("the new text"), "{name}, {place:?}");
    }
}

/// Covers FILECMD-044: the user can edit a file in `.git` or `.rt` and save it. Its save is never finished later, so it is not in the folder for saves.
#[test]
fn start_when_the_file_is_in_a_closed_folder_should_have_the_temporary_file_beside_it() {
    for name in [".git/config", "nested/.git/config", "worktree/.git", ".rt/x.txt"] {
        // Arrange
        let (_folder, root, outside) = solution_beside_another_folder().expect("the folders can be made");
        lay_out(&root, &outside, Some("old")).unwrap_or_else(|error| panic!("{name}: {error}"));
        let path = path_below(&root, name);
        let held = start_whole_file_through(&saves_of(&root), &path, b"the new text", SaveStep::Written).unwrap_or_else(|error| panic!("{name}: {error}"));

        // Act
        let written = write_whole_file_through(&saves_of(&root), &path, b"the new text");

        // Assert
        assert!(!held.temporary_path().starts_with(saves_of(&root).path()), "{name}: {held:?}");
        assert!(written.is_ok(), "{name}: {written:?}");
        assert_eq!(fs::read_to_string(&path).ok().as_deref(), Some("the new text"), "{name}");
    }
}

/// Covers FILECMD-044: the folder of the file can be replaced by a link that leads elsewhere after the save was cut off.
#[test]
fn finish_when_the_folder_became_a_link_to_elsewhere_should_refuse() {
    for step in COMPLETE_STEPS {
        // Arrange
        let (_folder, root, outside) = solution_beside_another_folder().expect("the folders can be made");
        let path = root.join("App").join("notes.txt");
        fs::create_dir_all(root.join("App")).and_then(|()| fs::write(&path, "old")).expect("the file can be written");
        let save = Place::SavesFolder.cut_off(&root, &path, b"the new text", step).expect("the save is found");
        fs::remove_dir_all(root.join("App")).expect("the folder can be deleted");
        fs::write(outside.join("notes.txt"), "old").expect("the file can be written");
        link_folder(&outside, &root.join("App")).expect("a link can be made");

        // Act
        let refused = finish(&save);

        // Assert
        assert!(refused.is_err(), "{step:?}: {refused:?}");
        assert_eq!(fs::read_to_string(outside.join("notes.txt")).ok().as_deref(), Some("old"), "{step:?}");
        assert!(save.temporary_path().exists(), "{step:?}");
    }
}

/// Covers FILECMD-044: a file that is a link itself counts where it leads, so a save cannot write a file elsewhere through it.
#[cfg(unix)]
#[test]
fn finish_when_the_place_is_a_link_to_a_file_elsewhere_should_refuse() {
    use std::os::unix::fs::symlink;

    for step in [SaveStep::Written, SaveStep::MarkedComplete] {
        // Arrange
        let (_folder, root, outside) = solution_beside_another_folder().expect("the folders can be made");
        let path = root.join("notes.txt");
        fs::write(&path, "old").expect("the file can be written");
        let save = Place::SavesFolder.cut_off(&root, &path, b"the new text", step).expect("the save is found");
        fs::write(outside.join("notes.txt"), "old").expect("the file can be written");
        fs::remove_file(&path).and_then(|()| symlink(outside.join("notes.txt"), &path)).expect("a link can be made");

        // Act
        let refused = finish(&save);

        // Assert
        assert!(refused.is_err(), "{step:?}: {refused:?}");
        assert_eq!(fs::read_to_string(outside.join("notes.txt")).ok().as_deref(), Some("old"), "{step:?}");
        assert!(save.temporary_path().exists(), "{step:?}");
    }
}

/// Covers FILECMD-044: a new file gets the rights that its own folder gives to new files, and not those of the folder for saves.
#[test]
fn write_whole_file_through_when_the_file_is_new_should_give_it_the_rights_of_its_own_folder() {
    // Arrange
    let (_folder, root, _outside) = solution_beside_another_folder().expect("the folders can be made");
    let (open, closed) = (root.join("App"), saves_of(&root).path().to_path_buf());
    fs::create_dir_all(&open).expect("the folder can be created");
    give_new_files_rights(&open, &closed).expect("the rights can be set");
    let made_in_place = open.join("made in place.txt");
    fs::write(&made_in_place, "text").expect("the file can be written");
    let saved = open.join("saved.txt");

    // Act
    let written = write_whole_file_through(&saves_of(&root), &saved, b"the new text");

    // Assert
    assert!(written.is_ok(), "{written:?}");
    let expected = rights_of(&made_in_place).expect("the rights can be read");
    assert_eq!(rights_of(&saved).ok(), Some(expected));
}

/// Has new files in `open` get one more right than usual, and those in `closed` another one.
///
/// # Errors
///
/// Returns why that did not work.
#[cfg(windows)]
fn give_new_files_rights(open: &Path, closed: &Path) -> io::Result<()> {
    // These are the numbers of the groups "Everyone" and "Guests", whose names depend on the language of the system.
    for (folder, grant) in [(open, "*S-1-1-0:(OI)(CI)(R)"), (closed, "*S-1-5-32-546:(OI)(CI)(R)")] {
        let output = Command::new("icacls").arg(folder).args(["/grant", grant]).output()?;
        if !output.status.success() {
            return Err(io::Error::other(String::from_utf8_lossy(&output.stdout).into_owned()));
        }
    }
    Ok(())
}

/// Has new files in `open` belong to another group than those in `closed` where this user has a second one, and leaves the rest to the usual mask.
///
/// # Errors
///
/// Returns why that did not work.
#[cfg(unix)]
fn give_new_files_rights(open: &Path, closed: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    fs::set_permissions(open, fs::Permissions::from_mode(0o2755))?;
    fs::set_permissions(closed, fs::Permissions::from_mode(0o700))
}

/// Returns the access rights of the file at `path` as text, without its name.
///
/// # Errors
///
/// Returns why they cannot be read.
#[cfg(windows)]
fn rights_of(path: &Path) -> io::Result<String> {
    let output = Command::new("icacls").arg(path).output()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let lines = text.replace(&path.to_string_lossy().into_owned(), "");
    Ok(lines.lines().map(str::trim).filter(|line| line.contains(":(")).collect::<Vec<_>>().join("\n"))
}

/// Returns the permission bits, the owner and the group of the file at `path` as text.
///
/// # Errors
///
/// Returns why they cannot be read.
#[cfg(unix)]
fn rights_of(path: &Path) -> io::Result<String> {
    use std::os::unix::fs::MetadataExt as _;

    let metadata = fs::metadata(path)?;
    Ok(format!("{:o} {} {}", metadata.mode(), metadata.uid(), metadata.gid()))
}

/// Covers FILECMD-042: a file that somebody else changes while its save is being finished is not written over. The new text is large, so that there is time for
/// that while it is on its way to the disk.
#[test]
fn finish_when_the_file_is_changed_meanwhile_should_never_lose_the_change() {
    // Arrange
    let (folder, path) = folder_with_notes(b"old").expect("the file can be written");
    let new = b"new text ".repeat(4_000_000);
    let save = Place::SavesFolder.cut_off(folder.path(), &path, &new, SaveStep::MarkedComplete).expect("the save is found");
    let has_ended = AtomicBool::new(false);
    let is_being_written = || fs::read_dir(folder.path()).into_iter().flatten().flatten().any(|entry| is_temporary_file(&entry.path()));

    // Act
    let (recovery, is_written) = thread::scope(|scope| {
        let other_program = scope.spawn(|| {
            while !is_being_written() && !has_ended.load(Ordering::Acquire) {
                thread::yield_now();
            }
            // It may be refused while Rustide writes the file. Then it knows that its text is not there.
            !has_ended.load(Ordering::Acquire) && fs::write(&path, "somebody else's text").is_ok()
        });
        let recovery = finish(&save);
        has_ended.store(true, Ordering::Release);
        (recovery, other_program.join().expect("the other program ends"))
    });

    // Assert
    let text = fs::read(&path).expect("the file can be read");
    if is_written {
        let is_finished = recovery == Ok(SaveRecovery::Finished);
        assert!(text == b"somebody else's text", "the text of somebody else is lost; the save counts as finished: {is_finished}");
    } else {
        assert!(recovery == Ok(SaveRecovery::Finished) && text == new, "nobody changed the file, so the save has to be finished");
    }
}
