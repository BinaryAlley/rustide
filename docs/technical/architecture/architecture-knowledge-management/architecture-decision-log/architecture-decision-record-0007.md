# ADR 0007: What Rustide remembers of a solution is in a hidden folder beside it

- **Status:** accepted
- **Date:** 2026-12-19

## Context

Rustide remembers things that belong to one solution: what each project read and wrote in its last good build, so that
projects without changes are not built (`specs/build/up-to-date.md`), and later which files were open and how far they
were scrolled. The settings file of ADR 0004 is for choices that hold everywhere. The operator decided on 2026-12-19
that such things are in a hidden folder `.rt` beside the solution file. What the user gets from it is in
`specs/shell/solution-folder-state.md`.

A folder beside the solution can come from somewhere else: in a repository, an archive, or from another computer. A
record of a build that is believed wrongly makes the user run old code, which is the worst error. So what is in the
folder must prove that this user's Rustide on this computer wrote it.

## Decision

1. **`.rt/<name of the solution file>/`** beside the solution file, with its extension, such as `.rt/Shop.slnx/`, since
   a folder can hold several solutions. Below it each feature has a folder or file of its own; the records of builds are
   in `builds/`.
2. **Created only when there is something to remember**, and never without a solution. With it Rustide writes
   `.rt/.gitignore` with the single line `*`, so Git never sees the folder. The user's own `.gitignore` is not touched.
   On Windows the folder gets the attribute "hidden".
3. **Nothing in it is trusted as found.** Every file but `.gitignore` begins with a line that holds a mark: a keyed
   checksum (HMAC-SHA-256, as 64 hexadecimal digits) of everything after that line. If it does not fit, the file counts
   as not there. So files of another computer and forged ones are never believed. What goes into the checksum begins with
   a line that says what it is for, `rustide-file` here and `rustide-value` in point 16, so that the checksum of a value
   somebody else chose is never a valid mark for a file. The mark says nothing about the place,
   so that open documents, which are remembered relative to the solution, survive renaming its folder. What holds only
   at one place names that place in its content: a record of a build holds the solution's full path and counts as none
   elsewhere.
4. **Links are not followed.** A solution from elsewhere could bring `.rt` as a link to another folder, and Rustide
   would write and delete there. If `.rt` or a folder or file in it that Rustide wants to use is a link, nothing is
   remembered, as when the folder cannot be written. A `.gitignore` that is there already is left as it is.
5. **The key** is 32 random bytes from the operating system, made when it is first needed, in the file
   `solution-folder.key` in Rustide's folder for what belongs to this computer: `Rustide` in `%LOCALAPPDATA%` on Windows
   and in `~/Library/Application Support` on macOS, and `rustide` in `~/.local/state` elsewhere. `XDG_STATE_HOME`
   replaces the user's folder on every platform, as `XDG_CONFIG_HOME` does in ADR 0004. On Windows the settings folder
   would be wrong, because it can follow the user to another computer. Only the user may read the file. Two processes
   that need it first at the same time are kept apart by the lock that the settings file uses. Without a usable key,
   what was remembered counts as not there and a new key is made.
6. **Files are replaced as a whole**: written beside the old one and renamed. They are not forced to the disk first; a
   file that a power cut damaged does not fit its checksum.
7. **Every file is UTF-8 JSON after the first line and begins with its kind and the number of its format**, so that two
   files that were exchanged are noticed. A file of another kind or with another number counts as not there, and there
   is no conversion. A file that fits its checksum can still be wrong, so it is read as carefully as any other: no
   length in it is believed before the content is there.
8. **If the folder cannot be written**, nothing is remembered and everything is built. No dialog says so; the log does,
   and for builds the most detailed level of their output.
9. **Both folders are closed to agents** for every command, as the settings folder is (ADR 0006): `.rt` and the one with
   the key. `.rt` is not watched for changes, not shown in the Solution Explorer and not searched.
10. **One service does all of this**, below the features, and no feature opens a file in `.rt` by itself. Its interface
    is below.

Added on 2026-12-20, by the operator's decision:

- **`.rt/saves/` holds the temporary files of saves**, for all solutions in the folder together (FILECMD-044,
  SOLSTATE-010). They are not remembered things but texts of the user on their way to their files. So points 3 and 6 do
  not hold for them: they have no mark with the key, are flushed to the disk, and are named and checked by the module
  that saves whole files, in `rustide-platform`, which gets the folder from outside. What protects the user from a
  forged one is that it can only become a file whose real place is below the folder that has the `.rt`. Points 2, 4, 8
  and 9 hold.

For the **records of builds** there is more:

11. **One file for each project and way of building**: project file, configuration, platform, and every other setting
    Rustide gives to MSBuild. It is complete in itself. And one file for each configuration and platform of the
    solution, with its projects, what they need, and the .NET SDK. File names are checksums of these values; the values
    are in the file and are compared. After a build, files that no file of the solution names any more are deleted.
12. **Another version of Rustide counts as another format**, so after an update every project is started once. The
    number of the format also changes whenever the host reports something else than before.
13. **Marked as void by its name.** Before a project is started, the ending of its file becomes `.void.json` instead of
    `.json`, which is one step, so after a crash a record is either valid or void. A void one never proves that nothing
    changed, but still tells which files are different (UPTODATE-005, UPTODATE-012). If both are there, the valid one
    counts, since it is written last.
14. **Two processes at once.** Whoever marks a record as void puts a random number into it. A valid record is written
    only if the void one still has that number, and looking and writing happen under one lock of the folder, held by the
    operating system so that it ends with the process. Otherwise one process could join the files of one build to the
    result of the other. Open documents need none of this: the last one to write counts.
15. **Checksums of files are SHA-256**, of the whole content and never of samples, because one changed letter between
    two samples would go unnoticed. The record has one for every file a project reads, except those of the SDK and of
    packages, and none for what the project writes (UPTODATE-006). Rustide computes them after the project has ended, so
    that no build waits for it; the host reads only the few files whose time proves nothing (UPTODATE-013).
16. **No secrets.** Of an environment variable the record holds the name and a checksum of the value, made with the key
    of point 5 and the line `rustide-value` of point 3, because a plain checksum of a short value can be guessed.

The checksums come from the crates `sha2` and `hmac` and the key from `getrandom`, all `MIT OR Apache-2.0` and already
among our dependencies' own; the host uses what .NET brings. A faster checksum that is not made against intent, such as
XXH3, would need new dependencies on both sides and gain little, since reading the file takes longer.

## The service

`rustide-workspace` does the work on the disk and knows nothing of what is remembered:

```rust
/// The folder in which Rustide remembers things about one solution. Everything here asks the disk, so it runs on a
/// background thread (AGENTS.md rule 24). Clones are cheap and stand for the same folder.
pub struct SolutionStateFolder { /* private */ }

impl SolutionStateFolder {
    /// Names the folder of the solution file at `solution_path`. Its files are marked with the key in `key_folder`.
    /// Neither folder has to exist, and nothing is created yet.
    pub fn new(solution_path: &Path, key_folder: &Path) -> Self;
    /// Returns where the folder is.
    pub fn path(&self) -> &Path;
    /// Returns the content of `file`, or `None` when it is not there or its mark does not fit. The log says why.
    pub fn read(&self, file: &StateFileName) -> Option<Vec<u8>>;
    /// Returns the content of `file` as `read` does, or `None` when it has more than `limit` bytes.
    pub fn read_at_most(&self, file: &StateFileName, limit: u64) -> Option<Vec<u8>>;
    /// Returns whether the file at `path` is inside the folder that the solution file is in, going by its name alone.
    pub fn is_beside(&self, path: &Path) -> bool;
    /// Marks `content` and puts it in the place of `file` in one step, with the folders and the key that it needs.
    pub fn write(&self, file: &StateFileName, content: &[u8]) -> Result<(), SolutionStateError>;
    /// Gives `file` the name `new_name` in one step, in place of a file that has it. Without `file` nothing happens.
    pub fn rename(&self, file: &StateFileName, new_name: &StateFileName) -> Result<(), SolutionStateError>;
    /// Deletes `file`, if it is there.
    pub fn remove(&self, file: &StateFileName) -> Result<(), SolutionStateError>;
    /// Returns the files directly in `folder`, such as `builds`, whether their marks fit or not.
    pub fn files_in(&self, folder: &StateFileName) -> Vec<StateFileName>;
    /// Waits for the lock of this solution's folder, which other Rustide processes respect, and holds it until the result
    /// is dropped or the process ends. The other functions do not take it themselves; who looks and then writes does.
    pub fn lock(&self) -> Result<SolutionStateLock, SolutionStateError>;
    /// Returns the keyed checksum of `value`, for what must not be written as it is, or `None` without a key.
    pub fn keyed_checksum(&self, value: &[u8]) -> Option<String>;
}

/// The lock of a solution's folder, the file `folder.lock` in it. Dropping it gives it up.
pub struct SolutionStateLock { /* private */ }

/// The name of a file or folder below that of a solution, with `/` between its parts, such as `builds/3f9a.json`.
pub struct StateFileName(String);

impl StateFileName {
    /// Creates a name. It is refused when it is empty or absolute, or when a part is empty, `.`, `..` or has a `\` or
    /// `:` in it, so that no name leads out of the folder.
    pub fn try_new(name: impl Into<String>) -> Result<Self, SolutionStateError>;
    /// Returns the name.
    pub fn as_str(&self) -> &str;
}

/// Why something could not be remembered.
pub enum SolutionStateError {
    /// The name is refused.
    InvalidName { name: String },
    /// A file, a folder or the key cannot be written.
    Unwritable { path: PathBuf, reason: String },
}
```

`rustide-user-interface` has the extension point for features, made like `SettingsRegistry`:

```rust
/// What Rustide remembers about the open solution.
pub struct SolutionState { /* private */ }

impl SolutionState {
    /// Begins to remember, with the key in `key_folder`, which the application gets from
    /// `rustide_platform::local_state_folder()`. Without a folder, and when this is never called, nothing is
    /// remembered. From then on the folder of the key and every folder named `.rt` are closed to agents.
    pub fn start(app: &mut App, key_folder: Option<PathBuf>);
    /// Returns the folder of the open solution, or `None` when there is no solution or nothing is remembered.
    pub fn folder(app: &App) -> Option<SolutionStateFolder>;
}
```

A feature chooses its file names and the content, and decides when to write. A failure to write goes to the log, once
for each solution, and not to the user.

## Consequences

- Deleting `.rt` costs one slower build and what was remembered of open files, and nothing else, unless Rustide or the
  computer was cut off in the middle of a save: then the only copy of that text can be in `.rt/saves`. The folder goes
  away with the solution's folder.
- A solution that was moved or copied on this computer keeps its open documents and loses its records. One that comes
  from another computer starts without anything remembered. When two computers use the same shared folder, they replace
  each other's files.
- Someone who gets the folder in an archive can read the paths, names of variables and open files in it, but no values.
- `git clean` with the option for ignored files deletes the folder, as it deletes `bin` and `obj`.
- A new feature that remembers something for a solution uses this service and no way of its own (AGENTS.md rule 58). The
  service comes before the first two that need it: the records of builds and the open documents.
- Rust and the C# host must read the same values alike: sizes in bytes, times in steps of 100 nanoseconds since 1970 in
  UTC, which is the finest that both know, and SHA-256.
