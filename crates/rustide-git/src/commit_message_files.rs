//! The [`CommitMessageFiles`] type.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use rustide_text::TextEncoding;
use rustide_workspace::TextFile;
use serde_json::{Value, json};

/// The files that keep unfinished commit messages from one run to the next, one for each repository (GITCHANGES-031).
///
/// Reading and writing block, so they run on a background thread (AGENTS.md rule 24).
#[derive(Debug, Clone)]
pub(crate) struct CommitMessageFiles {
    /// The folder the files are in, whether it exists or not.
    folder: PathBuf,
}

impl CommitMessageFiles {
    /// Names the files in `folder`.
    pub(crate) const fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// Returns the message that was kept for the repository with the top folder `top_folder`. It is empty when there is none or its file is damaged.
    pub(crate) fn read(&self, top_folder: &Path) -> String {
        let (path, name) = self.place(top_folder);
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    tracing::warn!(%error, "an unfinished commit message could not be read");
                }
                return String::new();
            }
        };
        let kept = serde_json::from_slice::<Value>(&bytes).unwrap_or_else(|error| {
            tracing::warn!(%error, "an unfinished commit message is lost because its file is damaged");
            Value::Null
        });
        // The name of the file is only a number made from the repository's, so another repository could have the same.
        let is_own = kept.get("repository").and_then(Value::as_str) == Some(&name);
        kept.get("message").and_then(Value::as_str).filter(|_| is_own).unwrap_or_default().to_owned()
    }

    /// Keeps `text` as the message for the repository with the top folder `top_folder`. An empty one leaves no file.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written or deleted.
    pub(crate) fn write(&self, top_folder: &Path, text: &str) -> Result<(), String> {
        let (path, name) = self.place(top_folder);
        if text.is_empty() {
            return match fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.to_string()),
                Ok(()) | Err(_) => Ok(()),
            };
        }
        fs::create_dir_all(&self.folder).map_err(|error| error.to_string())?;
        let kept = json!({ "repository": name, "message": text });
        TextFile::write(&path, &format!("{kept}\n"), TextEncoding::Utf8).map_err(|error| error.to_string())
    }

    /// Returns the file for the repository with the top folder `top_folder`, and the name of the repository in it. The same folder can be written in several
    /// ways, so its real path counts.
    fn place(&self, top_folder: &Path) -> (PathBuf, String) {
        let real_folder = top_folder.canonicalize().unwrap_or_else(|_| top_folder.to_owned());
        let name = real_folder.to_string_lossy().into_owned();
        (self.folder.join(format!("{:016x}.json", number_for(name.as_bytes()))), name)
    }
}

/// Returns a number made from `bytes` with the FNV-1a hash function. It is the same in every version of Rustide, which the hash functions of the standard
/// library do not promise.
fn number_for(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |number, byte| (number ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01B3))
}

#[cfg(test)]
#[path = "../tests/unit/commit_message_files.rs"]
mod tests;
