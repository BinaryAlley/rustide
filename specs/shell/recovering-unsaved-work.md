# Recovering unsaved work

Observed in: not operated for this spec; one captured page of the options window names two settings
Observer: none; an Implementer wrote it from the operator's request of 2026-12-25 and public documentation
Sources: the operator; OPTENV-003 in [../options/pages/environment.md](../options/pages/environment.md);
https://learn.microsoft.com/en-us/visualstudio/ide/autorecover-environment-options-dialog-box (page dated 2026-10-13: copies
of files with unsaved changes at an interval, new files too, in a folder of the user, for a number of days)

## Summary

When Rustide or the computer crashes, everything typed since the last save would be gone. So Rustide keeps copies of
documents with unsaved changes while it runs, and after a crash the next start offers them. Nothing on the disk is changed
by that: the user gets the documents back as they were, unsaved, and decides then. After a normal end there are no copies.

Each requirement names its **stage** and its source: **operator** (2026-12-25), **public documentation**, **capture** or
**decision** (a choice of this project, 2026-12-25).

| Stage | What it brings |
|---|---|
| 1 | the store: writing, finding, checking and removing copies |
| 2 | the documents are followed, the dialog, the command, the settings and the state |

Words used below: a **copy** is what Rustide keeps of one document with unsaved changes. A copy is **left behind** when the
Rustide that wrote it runs no more.

## Requirements

### Keeping copies

- **RECOVER-001** (stage 2) — **What is copied**: every document with unsaved changes, also one that was never saved
  (public documentation), whether a solution is open or not. A document without unsaved changes has no copy (decision).
- **RECOVER-002** (stage 2) — **When**: a document is copied 3 seconds after typing in it stops, or at the interval of
  OPTENV-003 after its last copy or its first unsaved change, whichever comes first, so that a crash costs little. But the
  same document is not copied more often than every 30 seconds (decision).
- **RECOVER-003** (stage 1) — **Only what changed is written.** A text that its copy holds already is not written again
  (decision). A copy that somebody has deleted meanwhile is.
- **RECOVER-004** (stage 2) — Copying never slows typing down: it runs in the background, from a snapshot (AGENTS.md rule
  24). If a copy is still being written when the next is due, that one waits, and only the newest text is written then.
  It never waits for copies that others have left behind or for the files these belong to, which can be on a computer that
  does not answer (decision, 2026-12-25).
- **RECOVER-005** (stage 1) — **What a copy holds**: the text, the full path of the file or, for a new one, the name of its
  tab, the encoding, the kind of line ends, the time, the solution that was open, and length and checksum of the file on
  the disk that the unsaved changes were made to (decision). A document whose path cannot be written as text is kept like a
  new one, under its name.
- **RECOVER-006** (stage 2) — **When copies go**: when the document is saved, when it is closed with "Don't Save", when
  Undo leads back to the saved text, and when Rustide ends normally (decision). A copy that cannot be removed then, for
  example because another program has it open, is removed as soon as that is possible.
  **At the end copies go only when the user was asked or nothing was unsaved** (decision, 2026-12-25). Otherwise the copies
  of the documents with unsaved changes get the newest texts and stay for the next start: when the operating system ends
  Rustide, because the user signs out or shuts down (EXITING-014), and when a session without a window ends (EXITING-021).
- **RECOVER-007** (stage 2) — A Rustide without a window writes no copies and offers none, unless it is started with
  `--keep-unsaved-work` (decision). With it, it writes copies, and the next Rustide with a window offers them after a
  crash, and also after a session that ended with unsaved changes about which nobody was asked (RECOVER-006). It still
  offers none itself, because nobody could answer (decision).

### Where and how

- **RECOVER-010** (stage 1) — **Where**: in the folder `recovery` in Rustide's folder for what belongs to this computer, which
  also holds the key of SOLSTATE-005, never beside the user's files (decision). On Windows that is
  `%LOCALAPPDATA%\Rustide` and not the folder of the settings: that one can be carried to a server when the user signs
  out, and copies are large and can be secret. Each running Rustide has a folder of its own in it, made by its first copy.
  When there is no such folder, nothing is copied, and the log says so.
- **RECOVER-011** (stage 1) — **For the user only.** A copy can hold secrets. On Linux and macOS nobody else can look into
  the folders; on Windows they have the access rights of the user's local data folder, which are the user's. The folder is
  closed to agents like the settings (MCPOPTIONS-054). Neither texts nor names of files go into the log (decision).
- **RECOVER-012** (stage 1) — **Whole or not at all.** A copy is written beside the earlier one, flushed, read again and
  compared before it takes its place (FILECMD-042). When that fails, the earlier copy stays. When a crash comes just before
  the last step, the new text counts, because it is complete (decision).
- **RECOVER-013** (stage 1) — **Links are not followed**: when `recovery` is a link, no copy is written or offered, and
  links in it are passed over (decision, as SOLSTATE-009).
- **RECOVER-014** (stage 1) — **Limits** (decision): 64 MB of text for one document, 512 MB for all copies of one
  Rustide, and 4,096 copies. What goes beyond is not copied, and an earlier copy of it stays.
- **RECOVER-015** (stage 2) — **Never silently.** When a document is not copied, because of a limit, a full drive, missing
  rights or for any other reason, the status bar says it once for each document and reason: "Customer.cs is too large to be
  kept for a crash. Save it often.", or "Unsaved changes in Customer.cs cannot be kept for a crash: " and the reason
  (decision). Rustide tries again each time a copy is due.

### Who has a copy

- **RECOVER-020** (stage 1) — **What a running Rustide has is never touched or offered**, also by an older or newer
  version (decision). Whether it runs is asked of the operating system, through a lock that ends with the process. Neither
  a time nor the number of a process decides, since numbers are given away again. If the system cannot tell, it counts as
  running.
- **RECOVER-021** (stage 1) — **One offers.** The Rustide that offers copies left behind has them until the dialog is
  closed. Another one that starts meanwhile does not offer them (decision).
- **RECOVER-022** (stage 2) — A crashed program can take a while to be gone. When another one seemed to run at the start,
  Rustide looks again when its main window becomes active, but at most once a minute, until there is no such folder or it
  has offered it (decision). Then it offers only copies that it has not offered since it was started, and says nothing
  again about those that cannot be used: closing the dialog holds until the next start (RECOVER-044).

### Checking

- **RECOVER-030** (stage 1) — **A damaged copy is never offered as good.** Each copy has checksums over everything in it,
  and all of it is read and checked before it is offered, and again when its text is taken. One that is full of zeros, cut
  off, longer than it says or made up counts as damaged (operator for the zeros, decision). If the part with the name is
  intact, the name is known all the same.
- **RECOVER-031** (stage 1) — A copy of a **newer Rustide** that this one cannot read is neither offered as good nor called
  damaged, and stays (decision).
- **RECOVER-032** (stage 1) — A copy that cannot be read at the moment stays, and is looked at again the next time
  (decision).
- **RECOVER-033** (stage 1) — **Has the file changed since?** Rustide compares the file on the disk with length and
  checksum in the copy: it is as it was, it has changed, it is gone, or it cannot be read. If it holds the text of the
  copy already, because the crash came right after a save, nothing is lost: such a copy is removed and not offered
  (decision). It waits at most five seconds for the drives of these files, longer than SOLSTATE-033 because the files are
  read in full; what is not known then counts as a file that cannot be read (decision, 2026-12-25).

### The offer

- **RECOVER-040** (stage 2) — **After a crash the next start asks** (operator), once the main window is there, without
  waiting for a solution. The dialog is drawn by Rustide in the theme (operator). It is a dialog for choosing from a list,
  not a question (QUESTION-002), and has its frame, buttons and keys:

  | Part | Text |
  |---|---|
  | Title | "Recover Unsaved Work" |
  | Text | "Rustide did not end normally. These files had changes that were not saved. Which ones do you want back?" |
  | List | a check box, the name, the folder or "never saved", the date and time of the copy, and a remark |
  | Note | "Nothing on the disk is changed. What you do not recover is kept for 7 days: File > Recover Unsaved Work." |
  | Buttons | "Recover", the default, and "Don't Recover" |

- **RECOVER-041** (stage 2) — **Rows**: all copies, the newest first, and all ticked. Of several copies of one file only the
  newest is ticked, and ticking another takes its tick away. The remark says "changed on disk since", "no longer on disk",
  "cannot be read on disk", or for a copy that cannot be ticked "damaged", "from a newer Rustide" or "cannot be read"
  (decision). The dialog does not open for such copies alone; the status bar then says once how many there are.
- **RECOVER-042** (stage 2) — **Recover** opens each ticked document with the text of its copy as an unsaved change, in the
  copy's encoding, so that Undo leads to the file on the disk (decision). Nothing on the disk is written. If the file has
  changed since, its versions differ and saving asks (OUTSIDE-022, OUTSIDE-040). A file that is gone is as OUTSIDE-030
  says; one never saved is a new document with its name. Its old copy goes only after this Rustide has written its own.
  Saving such a one asks for its place (FILECMD-051); while the user chooses none, it stays open and copied (decision).
  A copy that cannot be opened stays as it is, and the status bar says which and why; so does one whose document is closed
  before it has its text. A file that is slow to open holds up no other one, and its copy stays until it is open. If a file
  changes between that comparison and its opening, its versions differ too (decisions, 2026-12-25).
  When the solution is opened too (RECOVER-045), it opens beside the documents, as at the start of Rustide (SOLSTATE-029):
  nothing is asked, and every document stays open with its changes, the recovered ones and those that were open before
  (decision, 2026-12-25; RECENTSLN-008).
- **RECOVER-043** (stage 2) — **Don't Recover**, and Recover for the rows without a tick, keep the copies for the days of
  OPTENV-003 but do not offer them at a start again, so that a wrong click loses nothing (decision).
- **RECOVER-044** (stage 2) — **Closing the dialog**, with Esc too, decides nothing: the next start asks again (decision).
- **RECOVER-045** (stage 2) — **The solution** that was open is offered with a check box below the list, "Open Shop.slnx
  too", ticked, unless one is open or being opened already. With several, it is that of the newest copy (decision).
- **RECOVER-046** (stage 2) — **Together with SOLSTATE-020**: one document is opened once, and the copy wins over the file,
  whichever comes first (decision).
- **RECOVER-047** (stage 2) — **File > Recover Unsaved Work...**, after Save All, is there while any copy is left behind
  (MENUBAR-052). It opens the dialog with all of them, also those of RECOVER-043 (decision).

- **RECOVER-048** (stage 2) — **The columns of the list** are Name, Folder, Copied and Remark, and the user arranges them as in
  other lists: their widths and their order (LISTCOL-001 to LISTCOL-008). None can be hidden. Folder takes the rest of the
  width, but never less than 160 pixels, so that it can still be read; the list scrolls to the side then. The setting
  `recovery.columns` keeps the arrangement (LISTCOL-010), which the commands `recovery.move-column` and
  `recovery.set-column-width` change too (LISTCOL-011) (decision, 2026-12-26).

### How long

- **RECOVER-050** (stage 1) — **The days count from the moment the user decided against a copy** (RECOVER-043). After them
  it is removed at the next start. A copy that the user has not decided about stays, however old it is, and is offered
  again: who comes back from a long holiday, or whose clock is wrong after a power failure, loses nothing (decision).
- **RECOVER-051** (stage 1) — Only what Rustide itself has made is removed. A folder with something else in it stays
  (decision).

### Settings and automation

- **RECOVER-060** (stage 2) — The settings of OPTENV-003, on their page: `recovery.keep-unsaved-work` (on),
  `recovery.interval-minutes` (5; 1 to 60) and `recovery.days-kept` (7; 1 to 365) (capture for labels and defaults, decision
  for names and limits). Switching it off removes this Rustide's copies at once; those left behind are still offered.
- **RECOVER-061** (stage 2) — **Agents** read the list in the state `files.unsaved-work`: name, path, time and remark of
  each copy, without texts, and only of files that they may use (MCPOPTIONS-059). A copy without a path is only counted.
  Nothing else tells an agent more: what the status bar says of a copy that could not be recovered names only such files,
  and the state gives an agent no numbers of rows, since gaps would tell of others (decision, 2026-12-25). While the dialog
  is open, the state also has the columns of its list and their widths (LISTCOL-012).
- **RECOVER-062** (stage 2) — The commands `file.recover-unsaved-work`, which opens the dialog, and those of its buttons are
  the user's alone, as are the settings (decision). The two for the columns decide nothing about unsaved work, so agents may
  run them (LISTCOL-011).

## Measurements

None; no capture shows such a dialog. It takes the sizes of QUESTION-030 and QUESTION-031.

## Edge cases

- **Two new documents with the same name**: two copies, two rows.
- **The folder `recovery` is deleted while Rustide runs**: everything unsaved is copied anew when the next copies are due.
- **The computer crashes while copies are offered**: they are still there, and the next start offers them.
- **Rustide crashes while it opens a recovered document**: the old copy is still there (RECOVER-042).
- **The clock was put back**: the days get longer, never shorter.
- **Names with control characters**: shown as QUESTION-068 says.

## Out of scope

- Keeping unsaved work over a normal exit.
- Steps of Undo from before the crash, carets and scroll positions.
- Merging a copy with a file that has changed since.
- Unsaved changes in windows that are no documents, such as the options.

## Open questions

None. For the operator to know: a copy nobody has decided about is kept longer than the days of OPTENV-003 (RECOVER-050).
