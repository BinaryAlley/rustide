# Branches

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18; a second session, 2026-12-19, marked "observed"
Sources: operator-provided captures of the product (not kept in the repository): the branch picker of the Git Changes
window open on its Locals tab, on its Remotes tab, and with its "..." menu open;
https://learn.microsoft.com/en-us/visualstudio/version-control/git-create-branch,
https://learn.microsoft.com/en-us/visualstudio/version-control/git-manage-repository and
https://learn.microsoft.com/en-us/visualstudio/version-control/git-multi-repository-support (pages dated 2026-10-08)
with their published screenshots; https://learn.microsoft.com/en-us/visualstudio/version-control/git-browse-repository
(page dated 2026-10-13: checking out a commit, comparing branches);
https://devblogs.microsoft.com/visualstudio/introducing-new-git-features-to-visual-studio-2022/ (2022-01-06: checkout
with uncommitted changes, the right-click commands)

## Summary

The branch picker is the list that drops down from the branch box of the Git Changes window, and opens from the branch
in the status bar. A user opens it to switch to another branch, to find one by name, or to make a new one. This spec
covers the picker, checking out, creating, renaming and deleting branches, and merging and rebasing one branch with
another. The branch tree of the Git Repository window offers the same commands
([git-repository-window.md](git-repository-window.md)). Stages, sources and example names are explained in
[shared-behavior.md](shared-behavior.md). Colors: THEMEDARK-160 to THEMEDARK-163, THEMEDARK-172 and THEMEDARK-173.

## Requirements

### The picker

- **GITBRANCH-001** (stage 3) — Clicking the branch box, or its arrow, opens the picker (capture). It hangs from the
  box: it starts directly under the box's bottom border, their left borders are in line, and it is wider than the box,
  reaching under the buttons beside it (capture). While it is open the box has a lighter fill (capture; THEMEDARK-163).
  A second click, Esc, a click elsewhere or choosing a branch closes it (Esc and choosing: observed). From the status
  bar the same picker opens above the bar, at the right edge of the main window, 350 px wide (observed). However the
  picker opens, it is drawn over the main window and moves nothing of the window's layout: the panes, tab strips and
  status bar stay where they were (operator, 2026-12-21).
- **GITBRANCH-002** (stage 3) — From top to bottom it holds (capture): a line with the filter box, the button "New
  Branch" and a "..." button; two tabs, "Locals" and "Remotes", in bold; a 1 px line across; and the list. The selected
  tab has a 2 px light gray line under it, as wide as its label plus 1 px on each side. A tab under the pointer has
  dimmer text (inferred from the capture of the second tab).
- **GITBRANCH-003** (stage 3) — **Locals** lists the branches of this repository, **Remotes** those last seen on the
  server, each with the remote's name before it, for example "origin/main" (capture). The picker opens on Locals
  (inferred). With more than one remote all their branches are in one list (inferred).
- **GITBRANCH-004** (stage 3) — **A row** is the branch glyph and the branch's whole name in near-white, 26 px high
  (capture). Rows of Remotes have a small blue disc on the glyph (capture). Rows of Locals that follow a branch on the
  server have the green disc of GITBAR-004, the others no disc (observed). The current branch is in bold (observed).
  The tooltip has a line each for the whole name, the last commit's whole id, its author with e-mail address and its
  date, then an empty line and the commit's message (observed).
- **GITBRANCH-005** (stage 3) — The rows are sorted by name without regard to case (capture). The order does not depend
  on which is the current one (inferred). Opening the picker scrolls the current branch into view (inferred).
- **GITBRANCH-006** (stage 3) — A name that does not fit is shortened in the middle with "...", so that its start and
  its end can be read (capture).
- **GITBRANCH-007** (stage 3) — The list has a scroll bar when it is longer than the picker; the picker keeps its
  height (capture). The row under the pointer, or chosen with the keyboard, has a lighter fill and a 1 px border
  (capture).
- **GITBRANCH-008** (stage 3) — **Filter.** The box has the focus when the picker opens (capture: the caret is in it).
  Empty it shows "Filter branches" in gray (capture). Typing shows only the branches of the tab whose name contains the
  text, without regard to case; words divided by spaces must all be found, in any order (inferred). With no branch left
  the list says "No branch has this name." (decision). Changing the tab keeps the text (inferred).
- **GITBRANCH-009** (stage 3) — **Keys** (inferred): Down from the filter box goes to the list, Up and Down move, Enter
  checks the chosen branch out, Ctrl+Tab changes the tab, Tab leads through the controls, Shift+F10 and the menu
  key open the row's menu (CTXMENU-010).
- **GITBRANCH-010** (stage 3) — **The "..." button** opens a menu with one row, "Manage Branches", with the glyph of
  the Git Repository window (capture). It opens that window (stage 6; public documentation), and is red until then.
- **GITBRANCH-011** (stage 3) — **A row's context menu** (observed). It opens under the row, or above it when there is
  no room below; Esc closes the menu first and then the picker (observed):

  | Row | Label | Icon | What it does | Stage |
  |---|---|---|---|---|
  | 1 | Checkout | none | GITBRANCH-020 | 3 |
  | — | | | | |
  | 2 | Merge into Current Branch | two lines joining | GITBRANCH-060 | 5 |
  | 3 | Rebase Current Branch onto | a branch with a dashed outline and an arrow | GITBRANCH-061 | 5 |
  | — | | | | |
  | 4 | View History... | clock with an arrow | the branch in the Git Repository window | 6 |
  | 5 | Compare with Current Branch... | two lines joining | GITLINK-016 | L1 |
  | — | | | | |
  | 6 | Rename | a text field with a caret | GITBRANCH-050 | 3 |
  | 7 | Delete | red cross | GITBRANCH-052 | 3 |
  | 8 | Pin to Top | pushpin | keeps the branch at the top of the list, in a group of its own | 7 |

  For the current branch, rows 1 to 3, 5 and 7 are disabled (decision; the product opens no menu on the current branch,
  observed); a branch of Remotes has no Rename (inferred). While a merge or rebase is in progress, rows 1, 2, 3, 6 and 7
  and the button "New Branch" are disabled (observed). The row under the pointer shows a pushpin at its right end, which
  does what row 8 does (observed; stage 7). Of the rows
  for several repositories in the same screenshot, "Common branches" and "All branches", Rustide shows none before
  stage 7.

### Checkout

- **GITBRANCH-020** (stage 3) — **Checking out a branch**: a click on its row in the picker, Enter, or Checkout in its
  menu (public documentation: select the branch you want to check out). The picker closes, the operation runs
  (GITBASE-030 to GITBASE-033), and then the branch box, the status bar and the changes show the new branch. The
  message bar shows nothing for a success, as the box says it (inferred).
- **GITBRANCH-021** (stage 3) — **Uncommitted changes** are taken along when the two branches do not differ in the
  files concerned (public documentation: branches can be checked out with uncommitted changes). Nothing is asked then
  (inferred; the product asks whenever a tracked file is changed, observed, see question 5).
- **GITBRANCH-022** (stage 3) — **When changes are in the way**, Git refuses, and nothing has changed (public
  documentation). In stage 3 Rustide says that the changes must be committed or undone first, and lists the files Git
  names. From stage 5 on a question offers "Stash and Reapply", which stashes the changes, checks the branch out and
  applies them there, "Stash and Leave", which keeps them in a stash, and "Cancel" (public documentation: the product
  offers to reapply changes after the checkout; the wording and the second button are ours). When reapplying meets
  conflicts, GITCONFLICT applies and the stash is kept (observed). The product's dialog (observed) is called "Checkout
  'name'", says how many files are uncommitted, not counting new ones, and has three choices with a line of explanation
  each: bring the changes along (chosen at first), stash them, or discard them. Under the first choice it says
  beforehand whether conflicts are expected: a green tick and one line when not, otherwise a warning glyph with the
  number of files and an arrow that opens their tree. The buttons are "Continue checkout" and "Cancel"; see question 5.
- **GITBRANCH-023** (stage 3) — **A branch of Remotes**: when no local branch has its name, checking it out creates one
  that follows it, and switches to it. When one has, that one is checked out, if it follows this remote branch;
  otherwise Rustide opens the New Branch dialog with the remote branch as its base (inferred).
- **GITBRANCH-024** (stage 3) — The files that change on disk show up in open documents (GITBASE-052) and in Solution
  Explorer, and a changed solution or project file is loaded again, as with any other program's change (inferred).
- **GITBRANCH-025** (stage 3) — A branch that is checked out in another linked worktree cannot be checked out here;
  Git's message says so (public documentation of Git).
- **GITBRANCH-033** (stage 6) — **Checking out a commit** or a tag, "Checkout (--detach)" in the Git Repository window,
  leaves the repository without a current branch. It asks first, and says that new commits made there belong to no
  branch until one is made for them (public documentation). When the user then leaves such commits for a branch, the
  question names how many would be lost and offers "New Branch..." (decision).

### New branch

- **GITBRANCH-040** (stage 3) — "New Branch" in the picker, "New Branch..." in the "..." menu of the Git Changes window
  (GITREMOTE-020) and in the Git menu open the dialog **Create a new branch** (observed; drawn as GITBASE-064 says):

  | Part | What it is |
  |---|---|
  | "Branch name:" | a text box, with the focus; empty it shows "Enter a branch name (Required)" in gray |
  | "Based on:" | a drop-down with the filter box, the two tabs and the list of the picker, as wide as the field; the current branch is chosen |
  | "Checkout branch" | a check box, ticked |
  | "Track remote branch" | a check box, shown only when a remote branch is chosen; ticked when the names match, not ticked when they differ |
  | "Create", "Cancel" | Create is disabled until the name can be used |

- **GITBRANCH-041** (stage 3) — **The name is checked while typing**, against Git's rules for names and the existing
  branches. Below the box a line says what is wrong, for example "A branch with this name exists already." Spaces are
  turned into "-" while typing (decision). In the product the line has a red disc with an exclamation mark, its text and
  the box's border are pale red, and Create is disabled; a space stays in the box, and a line with a warning glyph says
  which name will be made, with "-" for the space (observed).
- **GITBRANCH-042** (stage 3) — Create makes the branch, and checks it out when the box is ticked. The changes not yet
  committed stay as they are when it starts at the current commit; otherwise GITBRANCH-021 and GITBRANCH-022 hold. On
  failure the dialog stays open and shows Git's message (decision).
- **GITBRANCH-043** (stage 3) — The new branch is not on the server until it is pushed (GITREMOTE-040) (public
  documentation).

### Rename and delete

- **GITBRANCH-050** (stage 3) — **Rename** opens a small dialog, "Rename Branch" and the branch's name, with a line
  "Name:" that holds the present name, and the buttons "Rename" (default) and "Cancel" (observed). The name is checked
  as GITBRANCH-041 says (inferred). Only the local name changes. When the branch follows one on the server, the dialog
  says that the one there keeps its old name (decision).
- **GITBRANCH-052** (stage 3) — **Delete** always asks (GITBASE-060), with Cancel as the default button. When commits
  are on this branch only, on no other branch here and none on the server, the question gives their number and the
  newest five, and the button reads "Delete Branch and 3 Commits" (decision). The local branch goes; the one on the
  server stays. The product deletes a branch that is merged into the current one without asking, and warns for one that
  is not, with Cancel as the default button; afterwards a line in the message bar says which branch is gone (observed).
- **GITBRANCH-053** (stage 4) — **Deleting a branch of Remotes** deletes it on the server. The question says so and
  names the remote, also when the branch has no commits of its own (decision).
- **GITBRANCH-054** (stage 3) — After deleting a local branch the message bar offers "Undo" until the next operation,
  which makes it again at the same commit (decision).

### Merge and rebase

- **GITBRANCH-060** (stage 5) — **Merge into Current Branch** asks first, naming both branches (observed),
  and then merges the chosen branch into the current one. It makes a merge commit by itself, unless the setting "Commit
  changes after merge by default" is off (public documentation); it is on by default (inferred). The dialog (observed)
  is called "Merge branches": "Merge into 'main':" with a drop-down of the branches, in which the chosen one stands;
  below it, when files will conflict, a line with a warning glyph, their number and an arrow that opens their tree; a
  check box that commits by itself when there is no conflict, ticked; and the buttons "Merge" and "Cancel". When the
  current branch has no commits of its own, it only moves forward (public documentation of Git). Conflicts: GITCONFLICT.
- **GITBRANCH-061** (stage 5) — **Rebase Current Branch onto** asks first, in a question box that names both branches
  (observed), and then puts the current branch's own commits on top of the chosen one (public documentation).
- **GITBRANCH-062** (stage 5) — When some of these commits are already on the server, the question says that they will
  be replaced by new ones, that others may have the old ones, and that pushing then needs force (decision).
- **GITBRANCH-063** (stage 5) — With uncommitted changes, merging is left to Git, which refuses only when they are in
  the way; rebasing is refused, with the offer of GITBRANCH-022 to stash and reapply (decision).

### Automation

- **GITBRANCH-070** (stage 3, or the stage in the table) — Commands. `branch` is a name as the picker shows it,
  or a whole one (GITBRANCH-073):

  | Command | Arguments | Stage |
  |---|---|---|
  | `git.show-branch-picker`, `git.close-branch-picker` | | 3 |
  | `git.select-branch-tab` | `tab`: `locals` or `remotes` | 3 |
  | `git.set-branch-filter` | `text` | 3 |
  | `git.checkout-branch` | `branch` | 3 |
  | `git.new-branch` | `name`, `based-on`, `checkout`, `track`; without `name` it opens the dialog | 3 |
  | `git.rename-branch` | `branch`, `name` | 3 |
  | `git.delete-branch` | `branch`; after its question | 3, remote branches 4 |
  | `git.restore-deleted-branch` | | 3 |
  | `git.merge-branch`, `git.rebase-onto-branch` | `branch`; after their questions | 5 |

- **GITBRANCH-071** (stage 3) — **State `git.branches`**, a long state: its list is `branches`, all local and then all
  remote branches by name, whatever the filter, each with its name, whether it is remote and current, its commit's id,
  date, author and first message line, the branch it follows, and its outgoing and incoming commits where they are
  known. In full it holds whether the picker is open, its tab and its filter. The New Branch and Rename dialogs are
  `git.branch-dialog`, with their fields, the line that says what is wrong, and whether Create is enabled.
- **GITBRANCH-072** (stage 3) — The list is read when the picker or the branch tree is first opened and after each
  change of the repository's data, away from the UI thread. The picker opens at once and fills when the list arrives;
  with 10,000 branches it filters within one frame for each typed letter (decision).
- **GITBRANCH-073** (stage 3) — **Equal names.** A branch of this repository can be called like one of the server, such as
  a local `origin/topic` beside the server's `topic`, and a tag like either. Then (decision, 2026-12-28):
  - What is chosen in a window (a row, its menu, the "Based on:" list) is what the action is done to, and the others stay
    as they are. Questions, messages and the message of a merge show the name as the row does.
  - Every command that takes a branch, or a commit that can be a branch, also takes a whole name:
    `refs/heads/origin/topic` for the branch of this repository, `refs/remotes/origin/topic` for the one of the server.
    `based-on` of `git.new-branch`, `branch` of `git.rebase-onto-branch` and `commit` take `refs/tags/...` for a tag too.
  - A short name is not refused. It stands for the branch of this repository, then for the one of the server, then for
    what else Git knows by it, so a branch goes before a tag. The question before the action says what it is about.
  - Deleting needs of an agent what the branch needs that the name stands for: Commit here, Push on the server
    (GITBASE-087).

## Icons

Rustide draws its own glyphs (AGENTS.md rule 16), 16 px, at every supported scale.

| Glyph | What the product shows (for metaphor and color only) | Rustide's drawing |
|---|---|---|
| Branch, with or without a badge | As in [status-bar.md](status-bar.md); the remote one has a blue disc with two small marks. | Our branch glyph, with a plain blue globe as the badge. |
| New branch | The branch glyph with a gold star burst at its upper left. | Our branch glyph with the star of our New Project glyph. |
| Manage branches | The archive box with the Git project's red-orange diamond mark over its lower left. | Our repository glyph with our own branch glyph over it. **Not** Git's logo or a drawing of it. |
| Merge | Two lines that join. | Our own two lines, joining at the bottom. |
| Rebase | A branch with a dashed outline and an arrow. | Our own: two commits lifted onto a line by an arrow. |

## Measurements

Image pixels at 100% display scaling (inferred), from the captures; x from the picker's left border, y from its top
border.

| Item | Value | How measured |
|---|---|---|
| Picker | 400 × 425 px including the 1 px border | pixel row and column |
| Filter box | x 7–278 (272 px), y 10–31 (22 px); text 9 px from its left border | pixel row and column |
| New Branch button | x 285–362 (78 px), 23 px high | pixel row and column |
| "..." button | glyph 13 px wide, ending 13 px before the right border | glyph extents |
| Tabs | "Locals" from x 15, "Remotes" from x 64; capitals y 43–51; line under the selected one y 61–62 | glyph extents |
| Line above the list | y 63 | pixel column |
| Rows | 26 px high; glyph 11 px and name 31 px from the picker's left border; a highlighted row starts 2 px and ends 18 px inside the borders | pixel rows |
| Scroll bar | 17 px wide, THEMEDARK-017 | pixel row |
| Create dialog | 500 × 239 px | window size (observed) |
| Picker from the status bar | 350 × 320 px, its bottom on the status bar's top | window size (observed) |
| Checkout question | 550 × 275 px; with conflicts 279, and 341 with their tree open (one file) | window size (observed) |
| Merge dialog | 500 × 211 px with the line about conflicts | window size (observed) |
| Rename dialog | 484 × 111 px | pixel rows (observed) |

## Edge cases

- **No branch yet**, in a repository without commits: the box shows the name the first branch will have; the list is
  empty; New Branch is disabled (inferred).
- **No remote**: the Remotes tab says "This repository has no server." (decision).
- **A branch and a tag with the same name**: commands always mean the branch (decision), unless the tag is named whole
  or chosen in a window (GITBRANCH-073).
- **The picker in a narrow window**: it keeps its width and moves left as far as needed to stay on the screen
  (inferred).
- **The branch is switched by another program** while the picker is open: the list stays and the bold name moves.

## Out of scope

- Pinning branches, the groups for several repositories, and linked worktrees as a feature of their own.
- Checking out a pull request.

## Open questions

1. Please capture the picker with the current branch in view, and the menu that a right click on another branch opens.
   *Answered (observed, 2026-12-19):* GITBRANCH-004 and GITBRANCH-011.
2. Please switch branches in a test repository with a changed file that differs between them, and capture what is
   asked. *Answered (observed, 2026-12-19):* the dialog described in GITBRANCH-022. Bringing the changes along stashes
   them, switches and applies them; when that conflicts, the message bar says so and the stash stays.
3. Please delete a branch that has commits of its own in a test repository, and capture what is asked.
   *Answered (observed, 2026-12-19):* GITBRANCH-052. The warning says that the branch is not fully merged and that
   commits may be lost, with "OK" and "Cancel"; it does not count them.
4. Is the branch glyph with the green disc right for "follows a branch on the server"? (GITBAR-004)
   *Answered (observed, 2026-12-19):* yes. A branch that follows none has the plain glyph.
5. The product's checkout question differs from GITBRANCH-021 and GITBRANCH-022: it comes for every changed tracked
   file, also when nothing is in the way and for a new branch at the same commit, it says beforehand whether conflicts
   are expected, and it offers to discard the changes. Should Rustide do the same? Default: ask only when changes are in
   the way, as now, but say which files will conflict, and leave discarding out.

