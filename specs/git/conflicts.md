# Merges in progress and conflicts

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme; from published material only
Observer: agent session, 2026-12-18
Sources: https://learn.microsoft.com/en-us/visualstudio/version-control/git-resolve-conflicts (page dated 2026-10-15)
with its published screenshots; https://git-scm.com/docs/git-status (the kinds of conflict) and
https://git-scm.com/docs/git-merge. No operator capture shows a conflict yet.

## Summary

When two branches changed the same lines, Git stops in the middle of a merge, pull, rebase, cherry-pick, revert or the
applying of a stash, and leaves it to the user to decide. The Git Changes window then says what is in progress, lists
the files in conflict, and offers to finish or to give up. Stage 4 needs this spec, since a pull can end this way.
Stages, sources and example names are explained in [shared-behavior.md](shared-behavior.md). Colors: THEMEDARK-184.

## Requirements

### What is in progress

- **GITCONFLICT-001** (stage 1) — Rustide recognizes that a merge, rebase, cherry-pick or revert is in progress,
  whoever started it, also in a terminal before Rustide was opened (decision). From stage 1 on it shows it
  (GITCONFLICT-002, GITCONFLICT-010) and does not offer Commit while files are in conflict. Finishing a merge by
  committing works from stage 1 on; aborting, and continuing a rebase, come with stage 4.
- **GITCONFLICT-002** (stage 1) — The line under the branch box says what is in progress instead of the outgoing and
  incoming commits (public documentation for the merge; inferred for the rest):

  | Situation | Text |
  |---|---|
  | a merge with files in conflict | a warning glyph and "Merge in progress with conflicts" |
  | a merge, all conflicts resolved | "Merge in progress" |
  | a rebase | "Rebase in progress (2 of 5)", with " with conflicts" while there are some |
  | a cherry-pick or revert | "Cherry-pick in progress", "Revert in progress", the same way |

- **GITCONFLICT-003** (stage 4) — An **Abort** button stands right of the Commit button, in the place of the Amend
  check box (public documentation). In a rebase, the Commit button is replaced by **Continue**, which goes on with the
  next commit, and a **Skip** button, which leaves the present commit out, stands before Abort (inferred). In stage 1
  to 3 the Commit button is disabled during a rebase, and the message bar says that it has to be finished in a
  terminal.
- **GITCONFLICT-004** (stage 1) — Fetch, Pull, Push and Sync are disabled meanwhile (public documentation), and so are
  checkout, merge, rebase and stash (inferred).

### The files in conflict

- **GITCONFLICT-010** (stage 1) — **Unmerged Changes** is a section above Staged Changes and Changes, with the number
  of files in conflict, a "..." button and no "+" (public documentation). Its tree is that of GITCHANGES-045. Files
  that merged without conflict are in Staged Changes (inferred from Git).
- **GITCONFLICT-011** (stage 1) — A row shows the file's name, then in dimmer text the kind of conflict in square
  brackets, for example "[both modified]", and the letter C (public documentation). The kinds are those of Git's
  status, in which "us" and "them" are put into words (public documentation of Git; our wording):

  | What happened | Text |
  |---|---|
  | both changed it | both modified |
  | both added it | both added |
  | both deleted it, for example by renaming it differently | both deleted |
  | changed here, deleted there | deleted by incoming |
  | deleted here, changed there | deleted by current |
  | added only here, or only there, for example by a rename | added by current, added by incoming |

- **GITCONFLICT-012** (stage 1) — A double click opens the file in the editor, where Git has put both versions between
  its markers (decision). Once Rustide has a merge editor, it opens that one (public documentation; GITCONFLICT-040).
- **GITCONFLICT-020** (stage 4) — **The context menu** of a file in conflict (public documentation: published
  screenshot):

  | Row | Label | What it does | Stage |
  |---|---|---|---|
  | 1 | Merge... | the merge editor (GITCONFLICT-040) | 7 |
  | — | | | |
  | 2 | Compare Current and Incoming | the two versions side by side | L1 |
  | 3 | Compare Current (Local) | the current version against the common one (inferred) | L1 |
  | 4 | Compare Incoming (Remote) | the incoming version against the common one (inferred) | L1 |
  | — | | | |
  | 5 | Keep Current (Local) | GITCONFLICT-022 | 4 |
  | 6 | Take Incoming (Remote) | GITCONFLICT-022 | 4 |
  | — | | | |
  | 7 | Stage | GITCONFLICT-021 | 1 |

  Rustide adds "Open" above them all (decision).
- **GITCONFLICT-021** (stage 1) — **Stage** says that the conflict is resolved with the file as it is on disk, which is
  how Git itself is told (public documentation of Git). If the file still holds conflict markers, Stage is refused in
  stage 1, with a message that names the first line that has one; from stage 2 on, when there are questions
  (GITBASE-061), a question does so and offers "Stage Anyway" and "Cancel" (decision).
- **GITCONFLICT-022** (stage 4) — **Keep Current** and **Take Incoming** replace the whole file with one side's version
  and resolve the conflict (public documentation). Where that side deleted the file, it is deleted (inferred). When the
  file was edited since the conflict arose, it asks first (GITBASE-060).
- **GITCONFLICT-023** (stage 4) — **Which side is which.** "Current" is the side of the branch the user is on and
  "Incoming" the other one. In a rebase Git's own words "ours" and "theirs" are the other way round; Rustide keeps its
  meaning: the user's own commits are Current (decision). The tooltip of both rows names the branch or commit, so
  nobody has to know.

### Finishing and giving up

- **GITCONFLICT-025** (stage 1) — When no file is in conflict any more, the section goes, and the Commit button is
  enabled; its label is "Commit Staged" (public documentation). An empty message box is filled with the message Git
  prepared for the merge (inferred). Committing finishes the merge, also when nothing is staged because the result
  equals the last commit.
- **GITCONFLICT-026** (stage 1) — Finishing a merge commits what is staged. Changes that are not staged stay out, and
  while there are some, the message bar says so after the commit (decision).
- **GITCONFLICT-030** (stage 4) — **Abort** asks first (GITBASE-060) and then puts the branch and the files back to
  what they were before the operation (public documentation: the button; Git's documentation for the effect). Changes
  that were uncommitted before a merge may not come back exactly, which Git's documentation warns about, so the
  question says it.
- **GITCONFLICT-031** (stage 5) — Conflicts from **applying a stash** have no operation to abort. They show in Unmerged
  Changes, the line under the branch box stays as usual, and the stash is kept (public documentation of Git;
  GITSTASH-022).

### Merge editor

- **GITCONFLICT-040** (stage 7) — The product resolves conflicts in an editor with both versions side by side above the
  result, with a check box for each difference, buttons and keys to take all of one side (F10 for incoming, F11 for
  current), and "Accept Merge" (public documentation). A file with conflicts that is open in the text editor shows a
  bar with a link to it (public documentation). It gets a spec of its own, after comparing (L1) exists. Until then the
  bar is not shown and row 1 of the context menu is red.

### Automation

- **GITCONFLICT-050** (stage 4) — Commands: `git.keep-current` and `git.take-incoming` (`path`), `git.abort-operation`,
  `git.continue-operation`, `git.skip-commit`; staging and committing as in GITCHANGES-090. The operation in progress,
  its step and the names of both sides are in `git.repository`, and the files in conflict with their kind in
  `git.changed-files`, both from stage 1 on. An agent resolves a conflict by editing the open file, saving and staging
  it.

## Measurements

| Item | Value | How measured |
|---|---|---|
| Warning glyph | yellow triangle, #FFE39E (THEMEDARK-184) | published screenshot, most common pixel |
| Message bar | fill #433519 (THEMEDARK-184) | published screenshot, most common pixel |

## Edge cases

- **A binary file in conflict**: it has no markers; only Keep Current, Take Incoming and Stage make sense (inferred).
- **The conflict is resolved in a terminal**: the section follows (GITBASE-011).
- **A rebase step that changes nothing after resolving**: Continue leaves it out (public documentation of Git).

## Out of scope

- The merge editor (GITCONFLICT-040) and other merge programs set in the user's Git configuration.

## Open questions

1. Please make a conflict in a test repository (change the same line on two branches, then merge), and capture: the
   whole window; the context menu of the file; what Abort asks.
2. Please start a rebase that conflicts, and capture the buttons under the message box.
