# ADR 0004: One settings file for what Rustide remembers about the user's choices

- **Status:** accepted
- **Date:** 2026-12-18

## Context

Some choices are remembered for the whole IDE and kept after a restart: an option of the Solution Explorer search
(SESEARCH-017), the completion list's mode, and later the options dialog. Nothing stores them yet. Every feature needs
the same thing, so there is one mechanism (AGENTS.md rule 58), and the file it writes outlives any version of Rustide,
which makes its format hard to change later. Rule 24 forbids the user interface thread from waiting for the disk, and
several Rustide processes can run at once.

## Decision

1. **One JSON file, `settings.json`**, in Rustide's folder in the user's configuration folder: `Rustide` in `%APPDATA%`
   on Windows and in `~/Library/Application Support` on macOS, and `rustide` in `~/.config` elsewhere. When
   `XDG_CONFIG_HOME` is set it replaces the user's configuration folder on every platform, as `XDG_RUNTIME_DIR` does for
   the automation endpoint, so that tests and second instances can have settings of their own. An empty or relative value
   is ignored, as the XDG specification says.
2. **A flat object from names to values.** A name is the feature's identifier and the setting's, as in command ids:
   `"solution-explorer.search-within-external-items": true`. People may edit the file.
3. **Features register their settings**, each with its name, its default value and a description, as they register
   commands and state. A feature reads the value from memory and is told when it changes. A value of the wrong type
   counts as absent.
4. **Reading and writing happen in the background.** The file is read once at startup; until then, and when there is no
   file, the defaults hold. A change takes effect in memory at once and is written soon after, and a write that is still
   due happens before Rustide exits.
5. **A write changes only the names that changed.** It reads the file again, replaces those names and puts the new file
   in the old one's place in one step, so a crash leaves the old or the new file, never half of one. Names it does not
   know are kept, because another version or extension may own them. While it does this it holds a lock that other
   Rustide processes respect, so that two writes at the same moment do not lose one of them. A write that fails is tried
   again with the next change and before Rustide exits. A value equal to the default is written too, so a
   later change of the default does not change a choice the user made.
6. **A file that cannot be understood is never overwritten silently.** A byte order mark is accepted and an empty file
   holds no settings; anything else that is not a JSON object, comments included, is renamed to `settings.broken.json`,
   in place of an earlier one, the
   defaults hold, and the log says so. When the file cannot be read or written, Rustide goes on with the values in
   memory and the log says so.
7. **Settings that protect the user reach every running Rustide at once.** The permissions of agents (ADR 0006) are such
   settings: a Rustide that is running notices when another one or the user changes the file. Added with the options
   window, together with the next point.
8. **A setting can have a preview value**, which is in force but not written, until the user confirms or cancels it, such
   as a theme that is being tried out. Settings that protect the user have no preview.

## Consequences

- Adding a setting needs no change to the file's format or to the core.
- Two running instances do not undo each other's choices, but each sees the other's only after a restart, except for
  the settings of point 7.
- Window layout and other things that hold for all solutions are larger and change often. They get files of their own in
  the same folder, not names in this one.
- What belongs to one solution, such as its open documents and the records of its builds, is not here but in a hidden
  folder beside the solution (ADR 0007).
