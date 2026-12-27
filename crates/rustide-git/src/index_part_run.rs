//! Writing lines of a comparison into Git's index (COMPARE-080, COMPARE-081, COMPARE-086).

use std::{
    fs::{self, Metadata},
    io::{Error, ErrorKind},
    path::{Path, PathBuf},
    slice, str,
};

use rustide_platform::ignores_letter_case;
use rustide_text::{TextEncoding, TextSnapshot, TextVersion};

use crate::{
    IndexPart, OperationOutcome, RepositoryPath,
    committed_file::{resolve_path, spelled_in_index},
    index_part::{PartProblem, has_same_lines},
    operation_run::{OperationRun, failed},
    repository_read::{read_bytes, read_text},
    taken_parts::TakenParts,
};

/// How Git marks an ordinary file, and one that can be run.
const FILE_MODES: [&str; 2] = ["100644", "100755"];

/// A file as Git stores it: in the index, in a commit, or as it would be stored.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StoredFile {
    /// Whether it can be run, as Git writes that.
    mode: String,
    /// The id of its content.
    object: String,
}

/// The content of a stored file as a text.
struct StoredText {
    /// The text with its line breaks.
    text: TextSnapshot,
    /// Its encoding, or `None` for a file without content, which has none.
    encoding: Option<TextEncoding>,
}

impl OperationRun {
    /// Puts the lines of `part` from the file on disk into the staged version of it, and nothing else of the file.
    pub(crate) fn stage_part(&self, part: &IndexPart) -> Result<(), OperationOutcome> {
        let part = &self.part_as_spelled(part)?;
        self.check_temporary_files(slice::from_ref(&part.path))?;
        let staged = self.staged_file(&part.path)?;
        let file = self.file_as_stored(&part.path, staged.as_ref())?;
        self.put_part(part, staged.as_ref(), file.as_ref(), "staged")
    }

    /// Puts the lines that the last commit has in the place of those of `part` into the staged version. The file on disk stays as it is.
    pub(crate) fn unstage_part(&self, part: &IndexPart) -> Result<(), OperationOutcome> {
        let part = &self.part_as_spelled(part)?;
        let staged = self.staged_file(&part.path)?;
        let committed = if self.head()?.is_some() { self.committed_file(&part.committed_path)? } else { None };
        self.put_part(part, staged.as_ref(), committed.as_ref(), "unstaged")
    }

    /// Returns `part` with its paths as Git spells them: the index, or else the last commit, or else the project, whose letter cases can be others where file
    /// names ignore them. So the index never gets a second entry for a file (COMPARE-080).
    fn part_as_spelled(&self, part: &IndexPart) -> Result<IndexPart, OperationOutcome> {
        let (program, top_folder) = (self.program(), self.top_folder());
        let name = part.path.to_shown_text();
        let in_index = spelled_in_index(program, top_folder, &part.path).map_err(|reason| failed(&format!("{name}: {}", reason.as_str())))?;
        let in_commit = |path: &RepositoryPath| ignores_letter_case().then(|| resolve_path(program, top_folder, "HEAD", path)).flatten();
        let path = in_index.or_else(|| in_commit(&part.path)).unwrap_or_else(|| part.path.clone());
        let committed_path = in_commit(&part.committed_path).unwrap_or_else(|| part.committed_path.clone());
        Ok(IndexPart { path, committed_path, ..part.clone() })
    }

    /// Writes the staged version `staged` with the lines of `part`, which are from `source`, into the index. Both texts have to be those that the comparison
    /// showed, as far as the lines need it. `done` is what a message calls it.
    fn put_part(&self, part: &IndexPart, staged: Option<&StoredFile>, source: Option<&StoredFile>, done: &str) -> Result<(), OperationOutcome> {
        let name = part.path.to_shown_text();
        let changed = || failed(&format!("{name} has changed since then. Nothing was {done}."));
        if staged.is_none() && part.seen.length().get() > 0 {
            return Err(failed(&format!("Nothing was {done}, because {name} is not in Git's index. Stage the whole file instead.")));
        }
        let from = self.stored_text(part, source)?;
        if !has_same_lines(&from.text, &part.source) {
            return Err(failed(&format!("{name} has changed since then, or Git stores it in another form. Nothing was {done}.")));
        }
        let into = self.stored_text(part, staged)?;
        let noted = self.program().taken_parts().lock().clone();
        let before = noted.as_ref().zip(staged).and_then(|(taken, file)| taken.before(self.top_folder(), part, &file.object));
        let text = before.map_or_else(|| part.text_with_lines(&into.text), |known| part.text_with_lines_after(known, &into.text));
        let text = text.map_err(|problem| match problem {
            PartProblem::Changed => changed(),
            PartProblem::Done => failed(&format!("These lines of {name} are {done} already.")),
            PartProblem::Uncertain => failed(&format!(
                "Equal lines of this difference of {name} are {done} already, so the place of these lines among them is not certain. Nothing was {done}. Take the whole difference, or else the whole file."
            )),
        })?;
        // A file that the other side does not have goes when nothing is left of it.
        let Some(mode) = staged.or(source).map(|file| file.mode.as_str()).filter(|_| source.is_some() || !text.is_empty()) else {
            self.check_unchanged(part, staged, changed)?;
            return self.change(&["update-index", "--force-remove", "-z", "--stdin"], &[part.path.as_bytes(), b"\0"].concat());
        };
        let object = match source.filter(|_| has_same_lines(&TextSnapshot::new(&text, TextVersion::default()), &from.text)) {
            // Nothing is left that differs, so it is the other version to the byte.
            Some(whole) => whole.object.clone(),
            None => {
                self.write_object(&bytes_with_lines(part, &text, &into, &from).map_err(|reason| failed(&format!("Nothing was {done} of {name}: {reason}")))?)?
            }
        };
        self.check_unchanged(part, staged, changed)?;
        // Unlike with a list of entries, Git takes nothing else out of the index for this one.
        self.change(&["update-index", "--add", "--cacheinfo", &format!("{mode},{object},{}", path_argument(&part.path)?)], &[])?;
        // Only from the text that the comparison shows, or after lines that were noted, it is known which ones are there.
        let all_before = before.map(<[_]>::to_vec).or_else(|| has_same_lines(&part.seen, &into.text).then(Vec::new));
        if let Some(moved) = all_before {
            *self.program().taken_parts().lock() = TakenParts::new(self.top_folder(), part, moved, object);
        }
        Ok(())
    }

    /// Checks right before the index is written that it still has `staged`, or returns `changed`.
    fn check_unchanged(&self, part: &IndexPart, staged: Option<&StoredFile>, changed: impl Fn() -> OperationOutcome) -> Result<(), OperationOutcome> {
        if self.staged_file(&part.path)?.as_ref() == staged { Ok(()) } else { Err(changed()) }
    }

    /// Returns what the index has at `path`, or `None` when it has nothing there. A file in conflict, and what is no ordinary file, is refused, and so is a
    /// path where the index has a folder or that is in what the index has as a file: Git would take those out for it (COMPARE-086).
    fn staged_file(&self, path: &RepositoryPath) -> Result<Option<StoredFile>, OperationOutcome> {
        let output = self.ask(&["--literal-pathspecs", "ls-files", "--stage", "-z", "--", path_argument(path)?], read_bytes)?;
        let Some((metadata, _)) = records_of(&output).find(|(_, name)| *name == path.as_bytes()) else {
            if records_of(&output).next().is_some() {
                return Err(failed(&format!("Git's index has a folder with the name {}. Unstage what is in it first.", path.to_shown_text())));
            }
            return self.check_no_file_above(path).map(|()| None);
        };
        let [mode, object, stage] = fields_of(metadata)?;
        if stage != "0" {
            return Err(failed(&format!("{} is in conflict. Solve the conflict there, then stage the whole file.", path.to_shown_text())));
        }
        ordinary_file(path, mode, object).map(Some)
    }

    /// Checks that the index has no file where `path`, which it does not have, needs a folder.
    fn check_no_file_above(&self, path: &RepositoryPath) -> Result<(), OperationOutcome> {
        let name = path_argument(path)?;
        for (end, _) in name.match_indices('/') {
            let folder = name.get(..end).unwrap_or_default();
            if self.run_question(&["rev-parse", "--verify", "--quiet", &format!(":0:{folder}")])? {
                return Err(failed(&format!("Git's index has a file with the name {folder}, where {name} needs a folder. Unstage that file first.")));
            }
        }
        Ok(())
    }

    /// Returns what the last commit has at `path`, or `None` when it has nothing there.
    fn committed_file(&self, path: &RepositoryPath) -> Result<Option<StoredFile>, OperationOutcome> {
        let output = self.ask(&["--literal-pathspecs", "ls-tree", "-z", "--full-tree", "HEAD", "--", path_argument(path)?], read_bytes)?;
        let Some((metadata, _)) = records_of(&output).find(|(_, name)| *name == path.as_bytes()) else { return Ok(None) };
        let [mode, _, object] = fields_of(metadata)?;
        ordinary_file(path, mode, object).map(Some)
    }

    /// Returns the file at `path` on disk as Git would store it now that the index has `staged` there, or `None` when there is none.
    fn file_as_stored(&self, path: &RepositoryPath, staged: Option<&StoredFile>) -> Result<Option<StoredFile>, OperationOutcome> {
        let name = path.to_shown_text();
        let place = self.path_on_disk(path).ok_or_else(|| failed(&format!("This computer has no name for the path {name}.")))?;
        let metadata = match place.symlink_metadata() {
            Ok(metadata) if metadata.is_file() => metadata,
            Ok(_) => return Err(no_ordinary_file(path)),
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(failed(&format!("{name} could not be read: {error}"))),
        };
        let object = self.object_when_staged(path, staged)?;
        Ok(Some(StoredFile { mode: mode_of(&metadata).to_owned(), object }))
    }

    /// Stages the whole file at `path` in a copy of the index, which has `staged` there, and returns the id of its content. Git converts line breaks and more
    /// on the way, and whether it does so depends on what is staged already, so nothing but staging gives the right bytes.
    fn object_when_staged(&self, path: &RepositoryPath, staged: Option<&StoredFile>) -> Result<String, OperationOutcome> {
        let (name, argument) = (path.to_shown_text(), path_argument(path)?);
        let index = PathBuf::from(self.ask(&["rev-parse", "--path-format=absolute", "--git-path", "index"], read_text)?);
        let no_copy = |error: Error| failed(&format!("Git's index could not be copied: {error}"));
        let folder = tempfile::tempdir().map_err(no_copy)?;
        let copy = folder.path().join("index");
        match fs::copy(&index, &copy) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(no_copy(error)),
            // Without an index nothing is staged yet.
            Ok(_) | Err(_) => {}
        }
        let run = |arguments: &[&str], input: &[u8]| {
            let ended = self.run_with_index(&copy, arguments, input)?;
            let reason = || failed(&format!("Git cannot stage {name}: {}", ended.message.as_str().trim()));
            if ended.status.success() { Ok(ended.message.as_str().trim().to_owned()) } else { Err(reason()) }
        };
        if let Some(StoredFile { mode, object }) = staged {
            // Written anew the entry has no time and size of the file, so Git reads the file even when both are those from before.
            run(&["update-index", "-z", "--index-info"], &[format!("{mode} {object}\t").as_bytes(), path.as_bytes(), b"\0"].concat())?;
        }
        run(&["update-index", "--add", "--", argument], &[])?;
        let object = run(&["rev-parse", "--verify", &format!(":0:{argument}")], &[])?;
        if is_object_id(&object) { Ok(object) } else { Err(failed(&format!("Git cannot stage {name}: {object}"))) }
    }

    /// Returns the text of `file`, or an empty one when there is no file. A text that would not be written back as it is, is refused.
    fn stored_text(&self, part: &IndexPart, file: Option<&StoredFile>) -> Result<StoredText, OperationOutcome> {
        let bytes = file.map_or_else(|| Ok(Vec::new()), |stored| self.ask(&["cat-file", "blob", &stored.object], read_bytes))?;
        let name = part.path.to_shown_text();
        let path = self.path_on_disk(&part.path).unwrap_or_default();
        let decoded = part.detection.decode_file(&path, &bytes).map_err(|error| failed(&format!("{name} cannot be changed in parts: {error}")))?;
        if decoded.encoding.try_encode(&decoded.text).is_ok_and(|written| written == bytes) {
            let encoding = (!bytes.is_empty()).then_some(decoded.encoding);
            return Ok(StoredText { text: TextSnapshot::new(&decoded.text, TextVersion::default()), encoding });
        }
        Err(failed(&format!("{name} cannot be changed in parts, because its encoding does not keep all of its characters.")))
    }

    /// Writes `bytes` into the repository as they are and returns the id under which they are there. Nothing refers to them yet.
    fn write_object(&self, bytes: &[u8]) -> Result<String, OperationOutcome> {
        let written = self.change_run(&["hash-object", "-w", "--stdin"], bytes)?;
        let id = written.message.as_str().trim();
        if written.status.success() && is_object_id(id) {
            return Ok(id.to_owned());
        }
        Err(failed(&format!("Git could not store the changed file: {id}")))
    }
}

/// Returns the bytes of `text`, the staged text `into` with lines of `from`, in the encoding of the staged one.
///
/// # Errors
///
/// Returns why the bytes cannot be right: a character is missing in that encoding, or whoever reads them would find another text (COMPARE-086).
fn bytes_with_lines(part: &IndexPart, text: &str, into: &StoredText, from: &StoredText) -> Result<Vec<u8>, String> {
    let known = into.encoding.zip(from.encoding).map(|(own, other)| own.with_lines_from(&into.text, other));
    let encoding = known.or(into.encoding).or(from.encoding).unwrap_or(TextEncoding::Utf8);
    let bytes = encoding.try_encode(text).map_err(|error| error.to_string())?;
    let read = part.detection.decode_file(Path::new(&part.path.to_shown_text()), &bytes);
    if read.is_ok_and(|decoded| decoded.text == text) {
        return Ok(bytes);
    }
    Err(format!("in {} these lines would be read as others. Stage the whole file instead.", encoding.name()))
}

/// Returns whether `text` is the id of an object, as Git writes it.
fn is_object_id(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Returns `path` as an argument for Git.
fn path_argument(path: &RepositoryPath) -> Result<&str, OperationOutcome> {
    str::from_utf8(path.as_bytes()).map_err(|_| failed(&format!("The name of {} is no text. Stage the whole file instead.", path.to_shown_text())))
}

/// Returns the entries of a list that Git printed: what stands before the tab, and the path behind it.
fn records_of(output: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    output.split(|byte| *byte == 0).filter_map(|record| {
        let (metadata, name) = record.split_at_checked(record.iter().position(|byte| *byte == b'\t')?)?;
        Some((metadata, name.get(1..)?))
    })
}

/// Returns the three fields of `metadata`.
fn fields_of(metadata: &[u8]) -> Result<[&str; 3], OperationOutcome> {
    let fields = str::from_utf8(metadata).ok().and_then(|text| text.split(' ').collect::<Vec<_>>().try_into().ok());
    fields.ok_or_else(|| failed("Git printed a list of files that cannot be understood."))
}

/// Returns the file at `path` with `mode` and the content `object`, unless it is a link or a repository.
fn ordinary_file(path: &RepositoryPath, mode: &str, object: &str) -> Result<StoredFile, OperationOutcome> {
    if FILE_MODES.contains(&mode) { Ok(StoredFile { mode: mode.to_owned(), object: object.to_owned() }) } else { Err(no_ordinary_file(path)) }
}

/// Returns that what is at `path` has no lines to stage.
fn no_ordinary_file(path: &RepositoryPath) -> OperationOutcome {
    failed(&format!("{} is no ordinary file, so it can only be staged whole.", path.to_shown_text()))
}

/// Returns how Git marks the file with `metadata`.
#[cfg(unix)]
fn mode_of(metadata: &Metadata) -> &'static str {
    use std::os::unix::fs::PermissionsExt as _;
    let [ordinary, can_run] = FILE_MODES;
    if metadata.permissions().mode() & 0o100 == 0 { ordinary } else { can_run }
}

/// Returns how Git marks the file with `_metadata`: as every new file on a system that does not tell which can be run.
#[cfg(not(unix))]
const fn mode_of(_metadata: &Metadata) -> &'static str {
    let [ordinary, _] = FILE_MODES;
    ordinary
}
