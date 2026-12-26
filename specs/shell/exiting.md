# Exiting Rustide

Observed in: not observed. Every requirement is a decision of 2026-12-19, made so that nothing is lost or left behind.
Sources: GITBASE-095 and BUILD-043, which ask for the waiting; QUESTION-020 to QUESTION-023 and EDITOR-121 for the question
about unsaved changes.

## Summary

Some work must not be cut off when Rustide exits: Git changes the repository, a build has to end its programs, files are
being written. Features say what they still have to finish, and Rustide ends when they have, or after a limit. The user
sees the window close at once.

## Requirements

### The way out

- **EXITING-001** — **One way out.** File > Exit, closing the main window, the answer to the question about unsaved
  changes, an agent's `file.exit` and the end of a session without a window all go the same way: first the question, if
  there are unsaved changes; then the window closes; then Rustide waits for what features still have to finish; then the
  process ends.
- **EXITING-002** — **The window closes at once**, floating windows too, whatever has to be waited for. There is no
  message about the waiting. An open question gets its way out before that, as QUESTION-052 says.
- **EXITING-003** — Once Rustide is exiting, it starts nothing new: commands do nothing and say "Rustide is exiting.",
  for people and agents. Choosing Exit again changes nothing.
- **EXITING-004** — When nothing has to be finished, Rustide ends at once, without a pause that could be noticed.
- **EXITING-005** — **One question for everything that is not saved** (decision, 2026-12-25), as before a solution closes
  (RECENTSLN-009): the save prompt (EDITOR-121), of the kind `documents.save-changes-before-exit`. It lists the documents
  with unsaved changes and after them the changed solution and project files (BUILDCONFIG-052), and it also comes when only
  such files have changed. Save writes all of them, and Rustide exits only when they are written; when one could not be
  written, and after Cancel, Rustide stays open with everything in it, and the status bar says what could not be saved.
  Don't Save exits and writes none of them. It is asked anew as QUESTION-022 and QUESTION-023 say. For agents the same
  holds: Don't Save needs Discard Unsaved Work, whoever made the changes, and Save leaves out what BUILDCONFIG-054 says.
  What cannot be saved, such as snapshots of memory, is not in this question. A second one asks about it afterwards
  (MEMPROF-100).

### What is waited for

- **EXITING-010** — **Extension point.** A feature registers, with its name, what it has to finish and how long it may
  take at most. When Rustide exits, all features are asked at the same time, and each begins to finish at once. Rustide
  ends when the last one is done or over its own limit; a feature that takes long does not take time from another.
- **EXITING-011** — **The limits**: an operation of Git that changes the repository has ten seconds and is then left to
  finish by itself (GITBASE-095); a running build is cancelled, and what is left of it after five seconds is ended by
  force (BUILD-043); a project that is being created is cancelled, and taking away what was made of it has ten seconds
  (NEWPROJ-095); files and settings that are being written have ten seconds. No limit is longer than ten seconds, so
  Rustide always ends.
- **EXITING-012** — A feature that fails while it finishes does not keep the others from finishing or Rustide from
  ending. The log says which feature was over its limit or failed.
- **EXITING-013** — What was asked to be written before the exit is on the disk when the process has ended, such as the
  user's settings, the window's layout and an unfinished commit message.
- **EXITING-014** — When the operating system ends Rustide because the user signs out or shuts down, the same begins,
  but the system may allow less time. Programs that Rustide started never stay behind (BUILDBASE-026).

### Automation

- **EXITING-020** — An agent's `file.exit` needs the permission Exit Rustide. Its answer is sent before the connection
  ends.
- **EXITING-021** — Without a window, the same holds when the agent's input ends: open requests are answered, then
  everything above happens. Nobody is left to answer the question about unsaved changes then: they are not written, since
  nobody asked for that, and the session says on its error output which documents had some, and which solution and project
  files (BUILDCONFIG-052; decision, 2026-12-25). A session that keeps copies of unsaved work leaves those of these
  documents, and the next Rustide with a window offers them (RECOVER-006, RECOVER-007; decision, 2026-12-25). The same
  holds when the session ends because MCP is switched off.

## Edge cases

- A document, or a solution or project file, whose saving is still running when Rustide is asked to exit counts as unsaved
  until it is written, so the question or the waiting covers it.
- Work that a feature starts while it finishes, such as the second step of a commit, belongs to what is waited for.
- A second Rustide with the same solution is not affected.

## Out of scope

- Reopening documents and the solution at the next start.
- Asking before a running build is cancelled (decided against, BUILD-043).
