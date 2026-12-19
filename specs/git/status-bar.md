# Git items in the status bar

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18
Sources: an operator-provided capture of the status bar's right end (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/reference/accessibility-tips-and-tricks (page dated 2026-10-08: the
two pickers and their shortcuts); https://learn.microsoft.com/en-us/visualstudio/version-control/git-browse-repository
(page dated 2026-10-13: the outgoing and incoming link) with its published screenshot of the whole window

## Summary

At the right end of the status bar Rustide shows where the open solution stands in Git: the commits not exchanged with
the server yet, the number of changed files, the branch and the repository. A user glances at them while coding, and
clicks them to get to the matching window or list. The status bar itself is in
[../shell/main-window.md](../shell/main-window.md) (MAINWIN-033 to MAINWIN-036). Stages, sources and example names are
explained in [shared-behavior.md](shared-behavior.md). Colors: THEMEDARK-174.

## Requirements

- **GITBAR-001** (stage 1) — The items are, from left to right: outgoing and incoming commits, changed files, branch,
  repository; the notifications bell follows (capture; MAINWIN-035). They are shown only while the solution has a
  usable repository (GITBASE-004) (decision; in the product they stay after the solution is closed, for the repository
  it was in, and for a solution in no repository they are replaced by "Add to Source Control" and "Select Repository",
  observed). They are right-aligned, so a longer branch name moves those to its left
  (inferred).
- **GITBAR-002** (stage 1) — Each item is a 16 px glyph, 8 px of space, its value in near-white, and, for all but the
  changed files, a small triangle pointing up, which says that it opens something above the bar (capture):

  | Item | Glyph | Value | Example |
  |---|---|---|---|
  | Outgoing and incoming | two arrows, up and down | both numbers with " / " between them | "3 / 0" |
  | Changed files | a pencil | the number of files with changes, staged, unstaged and in conflict, each file once (decision, see below) | "12" |
  | Branch | the branch glyph | the branch's name, or the commit's short id when there is none (inferred) | "feature/cart-total" |
  | Repository | an archive box | the repository's name | "Shop" |

  In the product the number of changed files is the number that the Commit button would commit: the staged files as soon
  as something is staged, otherwise the files in conflict and those in Changes together (observed).
- **GITBAR-003** (stage 1) — Numbers over 99 show as "99+" (capture), each on its own.
- **GITBAR-004** (stage 1) — **The branch glyph** tells whether the branch follows one on the server: if it does, a
  small green disc with an arrow pointing up sits on its lower right corner, otherwise there is none (observed; in the
  status bar the product's disc is light gray, in lists green). A followed branch that is gone from the server counts
  as none (decision, 2026-12-19). The archive box carries a small light disc with an arrow (capture; that it stands for a
  repository with a remote is inferred); Rustide shows the plain box until it knows the remotes, from stage 4 on
  (decision, 2026-12-19).
- **GITBAR-005** (stage 1) — A branch name longer than 40 characters is shortened in the middle with "...", to 40
  characters with the dots (decision). A commit's short id is its first 8 characters, as in the Git Repository window
  (decision, 2026-12-19).
- **GITBAR-006** (stage 1) — **Tooltips** (our own words; the product's give the numbers, the staged and the other
  changes apart, "Name:" and the branch, "Path:" and the folder, each with its shortcut in parentheses: Ctrl+E, Ctrl+C;
  Ctrl+Alt+F7; Ctrl+Alt+F3; Ctrl+Alt+F4, observed): "3 outgoing and 0 incoming commits", "12 changed
  files", "Branch: feature/cart-total" with the whole name and, in a second line, the branch it follows or "Not on a
  server yet", and "Repository: C:\Projects\Shop". They open above the bar, with the look and timing of MAINWIN-042.
  The details (decision, 2026-12-19): numbers are exact, also above 99. With one it is "1 changed file", and "commit" follows
  the second number: "0 outgoing and 1 incoming commit". The second line for a branch is "Follows origin/main", and
  "Follows origin/main, which is no longer on the server" for one that is gone. Without a branch the tooltip is
  "Commit: " and the whole id, with "Not on a branch" in the second line.
- **GITBAR-007** (stage 1) — An item under the pointer gets a lighter fill over the bar's full height (observed;
  THEMEDARK-301), and keeps it while what it opened is open (observed), if a click on it does something or will once it
  is built. An item without a command and the text at the left do not change (decision).
- **GITBAR-010** (stage 1) — **Clicking changed files** shows the Git Changes window (observed).
- **GITBAR-011** (stage 3) — **Clicking the branch**, or Ctrl+Alt+F3, opens the branch picker above the bar (observed).
  It is the list of the Git Changes window ([branches.md](branches.md), GITBRANCH-001), 350 × 320 px, with its lower
  edge on the bar's top and its right edge at the main window's right edge (observed).
- **GITBAR-012** (stage 6) — **Clicking outgoing and incoming** opens the Git Repository window at the current branch,
  whose history starts with these commits (public documentation). In the product it opens a menu above the bar instead
  (observed): "View All Commits" (Ctrl+0, Ctrl+Y), a line, "Fetch", "Pull", "Push" and "Sync (Pull then Push)", each
  with its glyph. Rustide opens the same menu (decision), from stage 4 on.
- **GITBAR-013** (stage 7) — **Clicking the repository**, or Ctrl+Alt+F4, opens the repository picker, the list of the
  repositories known to Rustide, to switch to one of them (public documentation).
- **GITBAR-014** (stage 1) — Until the stage of its command arrives, an item's value and triangle are drawn in the
  not-implemented red, like every control whose command does nothing yet (NOTDONE-004, GITBASE-070; AGENTS.md rule 30).
  The value itself is right.
- **GITBAR-015** (stage 1) — While an operation runs, the text at the left of the bar names it (GITBASE-031), and goes
  back to what it was when the operation ends (decision).
- **GITBAR-016** (stage 1) — The items follow the state of GITBASE-010. While the first state is being read they are
  not shown, so the bar never shows a wrong number (decision).
- **GITBAR-020** (stage 1) — **Other features do not know about Git.** The items come into the status bar through an
  extension point for status bar items, which gives each an id, a place, a glyph, a value, a tooltip and a command
  (AGENTS.md rule 57). Without the Git feature the bar shows none of them (decision).
- **GITBAR-021** (stage 1) — **Automation:** the state `shell.status-bar` lists the items with their id, value as
  shown, tooltip, command and `isImplemented` (NOTDONE-006). The exact numbers are in `git.repository` (GITBASE-081).
  The ids are `git.commits`, `git.changed-files`, `git.branch` and `git.repository` (decision, 2026-12-19).
  Commands: `view.git-changes` (stage 1), `git.show-branch-picker` (3), `view.git-repository` (6) and
  `git.show-repository-picker` (7). The two pickers are called "Show Branch Picker" and "Show Repository Picker"; they and
  their shortcuts are registered from stage 1 on, as not implemented (decision, 2026-12-19).

## Icons

Rustide draws its own glyphs (AGENTS.md rule 16), 16 px, at every supported scale.

| Glyph | What the product shows (for metaphor and color only) | Rustide's drawing |
|---|---|---|
| Outgoing and incoming | As in [git-changes.md](git-changes.md). | The same drawing. |
| Changed files | A slanted pencil outline, light gray. | Our own pencil, shorter, with a visible tip. |
| Branch | Three small rings joined by a vertical line and a curve to the right. | Our own branch: two rings on a line and a third at the end of a straight diagonal. |
| Branch that follows one on the server | The same with a green disc and an arrow pointing up at the lower right. | Our branch glyph with our own green badge. |
| Repository | As in git-changes.md, with a small light disc and an arrow. | Our repository glyph, with our own badge. |

## Measurements

Image pixels at 100% display scaling (inferred), from the capture.

| Item | Value | How measured |
|---|---|---|
| Glyph to value | 7 to 8 px | glyph extents |
| Value to triangle | 7 px; the triangle is 8 × 4 px | glyph extents |
| From one item's end to the next glyph | 24 to 30 px | glyph extents |
| Capitals | 9 px tall, 7 px below the bar's top | glyph extents |

## Edge cases

- **A narrow window**: first the status text is shortened, down to nothing. Then whole items are left out, one after the
  other: outgoing and incoming, changed files, the repository, and the branch last. They come back when there is room
  (decision, revised 2026-12-19).
- **No remote**: outgoing and incoming is not shown (decision; the product shows the ring of a commit and the number of
  commits of the branch there, observed).
- **A merge in progress**: the branch item reads "feature/cart-total (merging)" (inferred). The others read "(rebasing)",
  "(cherry-picking)" and "(reverting)"; the name is shortened before them, never they. While a branch is rebased Git has
  none checked out, and the item shows the one that is being rebased (decision, 2026-12-19).

## Out of scope

- The notifications bell and the rest of the status bar.

## Open questions

1. Please capture the status bar with the pointer on the branch, then after a click on each of the four items, one
   capture for each list that opens. *Answered in part (observed, 2026-12-19):* GITBAR-006 to GITBAR-012. The list of
   repositories was not opened, as it shows the operator's own ones.
