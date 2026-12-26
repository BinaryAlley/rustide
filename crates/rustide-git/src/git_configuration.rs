//! The [`GitConfiguration`] type.

use std::{
    borrow::Cow,
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
};

use rustide_platform::path_from_bytes;

use crate::{
    GitProgram,
    agent_reach::AgentReach,
    command_words::{CommandWord, command_words},
    history_read::run,
};

/// How many quoted commands inside each other are taken apart. A word that is deeper counts as one that names something.
const MOST_LEVELS: usize = 8;

/// What stands before the path of the file that a setting comes from.
const FILE_ORIGIN: &[u8] = b"file:";

/// What an address of a remote begins with that names a program.
const PROGRAM_ADDRESS: &str = "ext::";

/// The settings of a repository from every configuration file that counts there, for finding out whether they have Git run a program that an AI agent could
/// have changed (GITBASE-101, GITBASE-103).
#[derive(Debug, Clone, Default)]
pub struct GitConfiguration {
    /// The settings in the order in which Git reads them, also those that a later one replaces.
    settings: Vec<GitSetting>,
}

/// One setting.
#[derive(Debug, Clone)]
struct GitSetting {
    /// The file that it stands in, or `None` when it comes from the command line or a variable.
    file: Option<PathBuf>,
    /// The first part of its name, in small letters.
    section: String,
    /// The last part of its name, in small letters. What stands between the two, such as the name of a filter, makes no difference here.
    key: String,
    /// Its value, or `None` when it has none or that is not text.
    value: Option<String>,
}

/// Which of the programs in a configuration somebody asks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProgramUse {
    /// Each that an operation could run (GITBASE-101).
    Any,
    /// Those that Git can run while it only reads (GITBASE-103).
    Reading,
}

/// How Git runs what a setting names.
#[derive(Debug, Clone, PartialEq, Eq)]
enum NamedProgram<'setting> {
    /// A shell gets the command.
    Command(Cow<'setting, str>),
    /// The whole value is the path of the program, also with blanks.
    Path(&'setting str),
}

impl GitConfiguration {
    /// Takes over what `git config --list --show-origin -z` printed.
    pub(crate) fn parse(output: &[u8]) -> Self {
        let mut parts = output.split(|byte| *byte == 0);
        let mut settings = Vec::new();
        while let (Some(origin), Some(entry)) = (parts.next(), parts.next()) {
            settings.extend(GitSetting::parse(origin, entry));
        }
        Self { settings }
    }

    /// Returns whether one of the programs that count for `program_use` is one whose doing the agent of `reach` could have changed: its command names something
    /// that the agent may change, or the agent may change the file in which the setting stands. This reads the disk, so it belongs on a background thread.
    pub(crate) fn names_changeable_program(&self, reach: &AgentReach, program_use: ProgramUse) -> bool {
        self.settings.iter().filter(|setting| program_use == ProgramUse::Any || setting.is_for_reading()).any(|setting| {
            setting.program().is_some_and(|program| {
                let is_named = match &program {
                    NamedProgram::Command(command) => names_changeable(command, reach, 0),
                    NamedProgram::Path(path) => leads_to_changeable(path, reach),
                };
                is_named || setting.is_changeable(reach)
            })
        })
    }

    /// Returns whether the agent of `reach` could add a program: it may change a file from which the configuration takes settings, or one that it takes in,
    /// whether that is there or not. This reads the disk, so it belongs on a background thread.
    pub(crate) fn takes_in_changeable_file(&self, reach: &AgentReach) -> bool {
        let files = self.settings.iter().filter_map(|setting| setting.included_file(reach.top_folder()));
        let own_files: BTreeSet<&Path> = self.settings.iter().filter_map(|setting| setting.file.as_deref()).collect();
        files.chain(own_files.into_iter().map(|file| reach.top_folder().join(file))).any(|file| reach.may_change_named(&file))
    }
}

impl GitSetting {
    /// Takes over a setting that Git printed as `entry`, with the place `origin` where it stands. Returns `None` for what is no setting.
    fn parse(origin: &[u8], entry: &[u8]) -> Option<Self> {
        let mut parts = entry.splitn(2, |byte| *byte == b'\n');
        let name = String::from_utf8_lossy(parts.next()?).into_owned();
        // A setting without a value means that it is on. One that is not text names something that nobody can look at.
        let value = parts.next().map(|value| str::from_utf8(value).map_or_else(|_| format!("$/{}", String::from_utf8_lossy(value)), str::to_owned));
        let (section, rest) = name.split_once('.')?;
        let key = rest.rsplit_once('.').map_or(rest, |(_, key)| key);
        Some(Self {
            file: origin.strip_prefix(FILE_ORIGIN).and_then(path_from_bytes),
            section: section.to_ascii_lowercase(),
            key: key.to_ascii_lowercase(),
            value,
        })
    }

    /// Returns whether this names a program that Git can run while it only reads.
    fn is_for_reading(&self) -> bool {
        matches!((self.section.as_str(), self.key.as_str()), ("filter", "clean" | "smudge" | "process") | ("gpg", "program"))
    }

    /// Returns the program that this has Git run, if it is one of the settings that do (GITBASE-101).
    fn program(&self) -> Option<NamedProgram<'_>> {
        let value = self.value.as_deref().map(str::trim).filter(|value| !value.is_empty())?;
        let command = || Some(NamedProgram::Command(Cow::Borrowed(value)));
        match (self.section.as_str(), self.key.as_str()) {
            ("core", "fsmonitor") | ("pager", _) => {
                if is_switch(value) {
                    None
                } else {
                    command()
                }
            }
            ("core", "sshcommand" | "gitproxy" | "editor" | "pager" | "alternaterefscommand")
            | ("sequence", "editor")
            | ("diff", "external" | "command" | "textconv")
            | ("interactive", "difffilter")
            | ("filter", "clean" | "smudge" | "process")
            | ("merge", "driver")
            | ("gpg", "defaultkeycommand")
            | ("trailer", "command" | "cmd")
            | ("uploadpack", "packobjectshook")
            | ("remote", "uploadpack" | "receivepack") => command(),
            ("core", "askpass") | ("gpg", "program") => Some(NamedProgram::Path(value)),
            ("credential", "helper") => Some(credential_helper(value)),
            ("submodule", "update") => value.strip_prefix('!').map(|inner| NamedProgram::Command(Cow::Borrowed(inner))),
            ("remote", "url" | "pushurl") => value.strip_prefix(PROGRAM_ADDRESS).map(|inner| NamedProgram::Command(Cow::Borrowed(inner))),
            _ => None,
        }
    }

    /// Returns whether the agent of `reach` may change the file in which this stands.
    fn is_changeable(&self, reach: &AgentReach) -> bool {
        self.file.as_ref().is_some_and(|file| reach.may_change_named(&reach.top_folder().join(file)))
    }

    /// Returns the file whose settings this has Git take in as well, in the repository with the top folder `top_folder`.
    fn included_file(&self, top_folder: &Path) -> Option<PathBuf> {
        if !matches!(self.section.as_str(), "include" | "includeif") || self.key != "path" {
            return None;
        }
        let named = path_in_home(self.value.as_deref()?);
        let folder = self.file.as_deref().and_then(Path::parent).unwrap_or_else(|| Path::new(""));
        Some(top_folder.join(folder).join(named))
    }
}

/// Asks `program` for the configuration that counts in the repository with the top folder `top_folder`.
///
/// # Errors
///
/// Returns what Git said when it did not answer.
pub(crate) fn read_configuration(program: &GitProgram, top_folder: &Path) -> Result<GitConfiguration, String> {
    run(program, top_folder, &["config", "--list", "--show-origin", "-z"]).map(|output| GitConfiguration::parse(&output))
}

/// Returns whether `value` only says yes or no, as Git reads that.
fn is_switch(value: &str) -> bool {
    ["true", "yes", "on", "false", "no", "off"].iter().any(|word| value.eq_ignore_ascii_case(word)) || value.parse::<i64>().is_ok()
}

/// Returns what Git runs for the credential helper `value`: a command after an exclamation mark, a program by its whole path, or one of its own programs, whose
/// name it puts together.
fn credential_helper(value: &str) -> NamedProgram<'_> {
    if let Some(command) = value.strip_prefix('!') {
        NamedProgram::Command(Cow::Borrowed(command))
    } else if absolute_path(value).is_some() {
        NamedProgram::Command(Cow::Borrowed(value))
    } else {
        NamedProgram::Command(Cow::Owned(format!("credential-{value}")))
    }
}

/// Returns whether `command`, which lies in `level` others, names something that the agent of `reach` may change (GITBASE-101, "What a command names").
fn names_changeable(command: &str, reach: &AgentReach, level: usize) -> bool {
    let home = home_text();
    command_words(command, home.as_deref()).iter().enumerate().any(|(index, word)| {
        let is_program = index == 0;
        word_names_changeable(word, is_program, reach, level)
    })
}

/// Returns whether `word` of a command names something that the agent of `reach` may change. `is_program` says whether it is the first word, and `level` how
/// many commands lie around that command.
fn word_names_changeable(word: &CommandWord, is_program: bool, reach: &AgentReach, level: usize) -> bool {
    let text = word.text.as_str();
    let holds_words =
        text.chars().any(|character| character.is_whitespace() || matches!(character, '\'' | '"' | '`' | ';' | '|' | '&' | '(' | ')' | '<' | '>'));
    if holds_words {
        // The path of a program or a file with blanks, or a command for another shell.
        let whole = absolute_path(text);
        let is_path = (is_program && whole.is_some()) || is_there(&whole.unwrap_or_else(|| reach.top_folder().join(text)));
        return if is_path && !word.has_unknown {
            leads_to_changeable(text, reach)
        } else {
            level >= MOST_LEVELS || names_changeable(text, reach, level.saturating_add(1))
        };
    }
    if is_address(text) {
        return false;
    }
    if word.has_unknown && has_separator(text) {
        return true;
    }
    let is_whole = absolute_path(text).is_some() || !text.contains('=') || is_there(&reach.top_folder().join(text));
    if is_whole { leads_to_changeable(text, reach) } else { text.split('=').any(|part| !is_address(part) && leads_to_changeable(part, reach)) }
}

/// Returns whether `text` is the path of something that the agent of `reach` may change, seen from the top folder. A name without a slash is one only when
/// something is there, because it could be that of a program elsewhere.
fn leads_to_changeable(text: &str, reach: &AgentReach) -> bool {
    if text.is_empty() {
        return false;
    }
    let whole = absolute_path(&path_in_home(text).to_string_lossy());
    let counts = whole.is_some() || has_separator(text);
    let path = whole.unwrap_or_else(|| reach.top_folder().join(text));
    (counts || is_there(&path)) && reach.may_change_named(&path)
}

/// Returns whether something is at `path`, also a link that leads nowhere.
fn is_there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Returns whether `text` has something that separates the parts of a path.
fn has_separator(text: &str) -> bool {
    text.contains('/') || (cfg!(windows) && text.contains('\\'))
}

/// Returns whether `text` is an address such as `https://example.invalid/program.sh`, and not the path of a drive.
fn is_address(text: &str) -> bool {
    text.split_once("://")
        .is_some_and(|(kind, _)| kind.len() > 1 && kind.chars().all(|character| character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.')))
}

/// Returns the path that `text` names from the root of a disk, also as Git's own shell writes it on Windows (`/c/...`), or `None` when it names none.
fn absolute_path(text: &str) -> Option<PathBuf> {
    if cfg!(windows)
        && let Some(rest) = text.strip_prefix('/')
        && let (drive, below) = rest.split_once('/').unwrap_or((rest, ""))
        && matches!(drive.as_bytes(), [letter] if letter.is_ascii_alphabetic())
    {
        return Some(PathBuf::from(format!("{drive}:/{below}")));
    }
    let path = Path::new(text);
    (path.is_absolute() || path.has_root()).then(|| path.to_path_buf())
}

/// Returns `text` as a path in which `~` at the beginning stands for the folder of the user.
fn path_in_home(text: &str) -> PathBuf {
    match (text.strip_prefix("~/"), env::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        (Some(_) | None, _) => PathBuf::from(text),
    }
}

/// Returns the folder of the user as a shell has it, if it is known.
fn home_text() -> Option<String> {
    env::home_dir().map(|home| home.to_string_lossy().into_owned())
}

#[cfg(test)]
#[path = "../tests/unit/git_configuration.rs"]
mod tests;
