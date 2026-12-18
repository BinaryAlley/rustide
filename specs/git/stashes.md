# Stashes

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the product (not kept in the repository): the collapsed Stashes section and the
two stash rows in the menu of the Commit button;
https://learn.microsoft.com/en-us/visualstudio/version-control/git-make-commit (page dated 2026-10-08);
https://learn.microsoft.com/en-us/azure/devops/repos/git/howto (page dated 2026-08-03: what stashing is for);
https://devblogs.microsoft.com/visualstudio/streamlining-your-git-workflow-with-visual-studio-2026/ (a newer version: a
note for a stash, Pop Stash in the context menu); https://git-scm.com/docs/git-stash

## Summary

A stash puts uncommitted changes aside and leaves the files as in the last commit, so that the user can do something
else first. The Git Changes window makes stashes from the menu of its Commit button and lists them in its last section.
The whole spec belongs to stage 5; until then the section's header and the two menu rows are red (GITBASE-070). Stages,
sources and example names are explained in [shared-behavior.md](shared-behavior.md).

## Requirements

- **GITSTASH-001** (stage 5) — The **Stashes** section is the last one of the Git Changes window (capture). Its header
  shows the number of stashes in parentheses when there are any (public documentation: published screenshot), and a
  "..." button while it is expanded, whose menu holds "Drop All" (inferred). It starts collapsed (inferred from the
  capture).
- **GITSTASH-002** (stage 5) — Each stash is a row, the newest first: its message, and in dimmer text the branch it was
  made on and its age, for example "cart rounding · feature/cart-total · 2 hours ago" (inferred). The tooltip gives
  the date and the number of files. Expanded, a row shows the changed files as GITCHANGES-045 does (inferred).
- **GITSTASH-003** (stage 5) — Without stashes the expanded section says "There are no stashes." (decision).
- **GITSTASH-010** (stage 5) — **Making one**, from the menu of the Commit button (capture for the labels):
  - **Stash All (--include-untracked)** puts aside all changes, staged, unstaged and new files (public documentation of
    Git for the option). The files are then as in the last commit, and the new ones are gone from the folder.
  - **Stash All and Keep Staged (--keep-index)** does the same, but what is staged stays, in the files and staged
    (public documentation of Git). It leaves new files that are not staged where they are (inferred from the label,
    which does not name them).
- **GITSTASH-011** (stage 5) — The text in the message box becomes the stash's message and is taken out of the box;
  without text Git's own description is used (inferred; the product takes a note, public documentation). Neither asks
  first, since nothing is lost. The message bar says "Stashed 4 files." (decision).
- **GITSTASH-012** (stage 5) — Both are enabled while there is something to put aside and no file is in conflict
  (inferred).
- **GITSTASH-020** (stage 5) — **A stash's context menu**: "Pop Stash" (public documentation), "Apply Stash", "View
  Changes" (stage L1) and "Drop Stash" (inferred, open question 1). A double click shows its files (inferred).
- **GITSTASH-021** (stage 5) — **Apply** brings the changes back and keeps the stash; **Pop** removes the stash
  afterwards (public documentation of Git). What was staged comes back staged where Git can do that (inferred).
- **GITSTASH-022** (stage 5) — When the changes do not fit, files show in Unmerged Changes (GITCONFLICT-031), and Pop
  keeps the stash, which the message bar says (public documentation of Git).
- **GITSTASH-023** (stage 5) — When files that would be written have uncommitted changes, Git refuses; Rustide shows
  its message and the files (public documentation of Git).
- **GITSTASH-024** (stage 5) — **Drop** deletes the stash and asks first (GITBASE-060). Afterwards the message bar
  offers "Undo" until the next operation, which brings that stash back (decision). **Drop All** asks too, with their
  number, and has no Undo.
- **GITSTASH-025** (stage 5) — A stash is named by its commit in every command, not by its place in the list, as the
  places move when another program adds or drops one (decision).
- **GITSTASH-030** (stage 5) — **Automation.** Commands: `git.stash-all` and `git.stash-all-keep-staged` (`message`),
  `git.apply-stash`, `git.pop-stash` and `git.drop-stash` (`stash`), `git.drop-all-stashes`,
  `git.restore-dropped-stash`. State `git.stashes`, a long state: its list is `stashes`, newest first, each with its
  id, message, branch, date and number of files. The files of one stash are read through `git.commit-files`
  (GITHISTORY-091), which stage 5 brings for stashes.

## Edge cases

- **A repository without a commit**: stashing is not possible; the rows are disabled (public documentation of Git).
- **Hundreds of stashes**: the section scrolls within its share of the window (GITCHANGES-004).

## Out of scope

- Stashing only what is staged, which a newer version of the product offers.

## Open questions

1. Please make two stashes in a test repository and capture: the expanded section, the context menu of a stash, and
   the section's "..." menu.
2. Please capture what the message box does with its text when Stash All is chosen.
