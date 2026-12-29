# Merges in progress and conflicts

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme
Observer: agent session, 2026-12-18, from published material; a second session, 2026-12-19, marked "observed"
Sources: https://learn.microsoft.com/en-us/visualstudio/version-control/git-resolve-conflicts (page dated 2026-10-15)
with its published screenshots; https://git-scm.com/docs/git-status (the kinds of conflict) and
https://git-scm.com/docs/git-merge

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
  incoming commits (observed for merge and rebase; inferred for the rest). The glyph goes when no file is in conflict
  any more (observed):

  | Situation | Text |
  |---|---|
  | a merge with files in conflict | a warning glyph and "Merge in progress with conflicts" |
  | a merge, all conflicts resolved | "Merge in progress" |
  | a rebase | "Rebase in progress (2 of 5)", with " with conflicts" while there are some |
  | a cherry-pick or revert | "Cherry-pick in progress", "Revert in progress", the same way |

  The product's line for a rebase has no step numbers (observed, with one commit); Rustide keeps them (decision).
  A message bar with a warning glyph says the same in a sentence when the operation stops; it stays until it is closed,
  also after the conflict is resolved or the operation aborted (observed). Rustide takes it away then (decision).

- **GITCONFLICT-003** (stage 4) — An **Abort** button stands right of the Commit button, in the place of the Amend
  check box (observed). In a rebase, the Commit button is replaced by **Continue**, which goes on with the
  next commit and is disabled while files are in conflict (observed), and a **Skip** button, which leaves the present
  commit out, stands before Abort (decision; the product has none, observed). The branch box then reads "Detached at"
  and the commit's short id, and the message box shows "Enter a message" without "<Required>" (observed). In stage 1 to
  3 the Commit button is disabled during a rebase, and the message bar says that it has to be finished in a terminal.
- **GITCONFLICT-004** (stage 1) — Fetch, Pull, Push and Sync are disabled meanwhile (observed), and so are
  making, checking out, renaming and deleting a branch, merge and rebase (observed), and stash (inferred).

### The files in conflict

- **GITCONFLICT-010** (stage 1) — **Unmerged Changes** is a section above Staged Changes and Changes, with the number
  of files in conflict, a "..." button and no "+" (observed). Its tree is that of GITCHANGES-045. Files
  that merged without conflict are in Staged Changes (observed). When nothing is staged, the number in the status
  bar (GITBAR-002) counts them too (observed).
- **GITCONFLICT-011** (stage 1) — A row shows the file's name, then in dimmer text the kind of conflict in square
  brackets, for example "[both modified]", and the letter C (observed). Under the pointer it has no buttons, and its
  tooltip is that of GITCHANGES-045 with the status "conflict [both modified]" (observed). The kinds are those of Git's
  status, in which "us" and "them" are put into words (public documentation of Git; our wording):

  | What happened | Text |
  |---|---|
  | both changed it | both modified |
  | both added it | both added |
  | both deleted it, for example by renaming it differently | both deleted |
  | changed here, deleted there | deleted in incoming (corrected 2026-12-29, question 17) |
  | deleted here, changed there | deleted in current (corrected 2026-12-29, question 17) |
  | added only here, or only there, for example by a rename | added by current, added by incoming |

- **GITCONFLICT-012** (stage 1) — A double click opens the file in the editor, where Git has put both versions between
  its markers (decision). A file that both sides changed or added opens in the merge editor (observed; MERGEEDITOR-001).
  For a file that one side deleted, the remaining version opens in the editor, as text (observed).
- **GITCONFLICT-020** (stage 4) — **The context menu** of a file in conflict (observed):

  | Row | Label | What it does | Stage |
  |---|---|---|---|
  | 1 | Merge... | the merge editor (MERGEEDITOR-001) | 7 |
  | — | | | |
  | 2 | Compare Current and Incoming | the two versions side by side | L1 |
  | 3 | Compare Current (Local) | the current version against the common one (inferred) | L1 |
  | 4 | Compare Incoming (Remote) | the incoming version against the common one (inferred) | L1 |
  | — | | | |
  | 5 | Keep Current (Local) | GITCONFLICT-022 | 4 |
  | 6 | Take Incoming (Remote) | GITCONFLICT-022 | 4 |
  | — | | | |
  | 7 | Stage | GITCONFLICT-021 | 1 |

  In a merge the rows name the branches in place of "(Local)" and "(Remote)": "Compare Current (main)", "Keep Current
  (main)", "Take Incoming (harvest)" (observed; corrected 2026-12-29, question 17). In a conflict from applying stashed
  changes the product writes "(Ours)" and "(Theirs)" (observed). Rustide adds "Open" above them all (decision).

  A file that **one side deleted** has another menu (observed; question 15), here with `main` as the current and
  `harvest` as the incoming branch. "Compare" is with the common version (inferred); "Delete File" deletes the file and
  stages that at once, "Keep File" stages the version that is left (inferred):

  | Deleted in incoming | Deleted in current |
  |---|---|
  | Compare Current (main) | View Current (main) |
  | View Incoming (harvest) | Compare Incoming (harvest) |
  | — | — |
  | Keep File (main) | Delete File (main) |
  | Delete File (harvest) | Keep File (harvest) |
  | — | — |
  | Stage | Stage |

  "View" is for the side without the file and shows beside each other the common version and that nothing is left of it.
  A file that only one side has after a renaming has the menu of a file that the other side deleted. A conflict counts as
  one from stashed changes when no operation is in progress and there is a stash, which Git keeps after a conflict
  (decisions of 2026-12-29).

- **GITCONFLICT-021** (stage 1) — **Stage** says that the conflict is resolved with the file as it is on disk, which is
  how Git itself is told (public documentation of Git). If the file still holds conflict markers, Stage is refused in
  stage 1, with a message that names the first line that has one; from stage 2 on, when there are questions
  (GITBASE-061), a question does so and offers "Stage Anyway" and "Cancel" (decision).
- **GITCONFLICT-022** (stage 4) — **Keep Current** and **Take Incoming** replace the whole file with one side's version
  and resolve the conflict (observed: the file goes to Staged Changes at once, nothing is asked). Where that side
  deleted the file, it is deleted (inferred). When the file was edited since the conflict arose, it asks first
  (GITBASE-060).
- **GITCONFLICT-023** (stage 4) — **Which side is which.** "Current" is the side of the branch the user is on and
  "Incoming" the other one. In a rebase Git's own words "ours" and "theirs" are the other way round; Rustide keeps its
  meaning: the user's own commits are Current (decision). The tooltip of both rows names the branch or commit, so
  nobody has to know.

### Finishing and giving up

- **GITCONFLICT-025** (stage 1) — When no file is in conflict any more, the section goes, and the Commit button is
  enabled; its label is "Commit Staged" (observed). An empty message box is filled with the message Git
  prepared for the merge (decision; in the product the box stays empty, observed). Committing finishes the merge, also
  when nothing is staged because the result equals the last commit.
- **GITCONFLICT-026** (stage 1) — Finishing a merge commits what is staged. Changes that are not staged stay out, and
  while there are some, the message bar says so after the commit (decision).
- **GITCONFLICT-030** (stage 4) — **Abort** asks first (GITBASE-060) and then puts the branch and the files back to
  what they were before the operation (observed; the product only asks whether one is sure, with Yes as the default
  button, where Rustide follows GITBASE-060). Changes
  that were uncommitted before a merge may not come back exactly, which Git's documentation warns about, so the
  question says it.
- **GITCONFLICT-031** (stage 5) — Conflicts from **applying a stash** have no operation to abort. They show in Unmerged
  Changes, and the stash is kept (observed; GITSTASH-022). The line under the branch box reads "Conflicts to resolve"
  after a warning glyph, with a tooltip that says where and what to do; Amend stays, and there is no Abort (observed).
  Fetch, Pull, Push and Sync stay enabled (observed).

### Merge editor

- **GITCONFLICT-040** (stage 7) — Conflicts are resolved in the merge editor, with both versions above the result, check
  boxes that say which side goes into the result, and "Accept Merge". Its requirements are in
  [merge-editor.md](merge-editor.md), which counts where the two differ. Corrected on 2026-12-29 by question 17: a
  conflict has two boxes, a difference that was merged by itself only one; F10 and F11 take one difference and the boxes
  in the headings a whole side; the two upper texts share one vertical scroll bar; "Accept Merge" does ask while
  conflicts are open. What was observed with one conflict on 2026-12-19:
  - Its tab has the file's name. Its toolbar holds: previous and next difference; "Show Conflicts Only", "Take
    Incoming", "Take Current"; "Compare" with a menu (current with incoming, current with base, incoming with base);
    "Accept Merge"; and at the right "Show Word Diffs", on, and a gear with a menu: vertical, horizontal and mixed view
    (chosen), and moving the focus to the incoming, result and current part with Alt+1, Alt+2 and Alt+3.
  - A line below counts the conflicts and those that remain. Left above is "Incoming:" and the other branch's name,
    right above "Current:" and the current one's, each with a check box for all its differences; below, over the whole
    width, "Result:" and the file's path. Each part has its own scroll bars and position line. The result starts with
    the text the two branches had in common.
  - The conflict has a check box in both upper parts. Not decided, its lines are red in all three parts, with a
    dashed border and the changed words stronger. Ticked, they are green in that part and in the result; the side not
    taken loses its fill, and its text is dimmed. Both can be ticked: the result then has both, the one ticked first on
    top, and hatched rows keep the two sides level.
  - "Accept Merge" saves the result, stages the file and closes the tab, without a question when all is decided. Closing the tab without it
    asks whether to save, and the entry in that question names the number of unresolved conflicts.

### Automation

- **GITCONFLICT-050** (stage 4) — Commands: `git.keep-current` and `git.take-incoming` (`path`), `git.abort-operation`,
  `git.continue-operation`, `git.skip-commit`; staging and committing as in GITCHANGES-090. The operation in progress,
  its step and the names of both sides are in `git.repository`, and the files in conflict with their kind in
  `git.changed-files`, both from stage 1 on. An agent resolves a conflict in the merge editor (MERGEEDITOR-080), or by
  editing the open file, saving and staging it.

## Measurements

| Item | Value | How measured |
|---|---|---|
| Merge editor, difference not decided | fill #5E2A23, changed words #924339; in the result #853D34 | most common pixel (observed) |
| Merge editor, difference taken | fill #215D4A, changed words #256954 | most common pixel (observed) |
| Abort and Continue | 75 × 23 px | pixel rows (observed) |
| Warning glyph | yellow triangle, #FFE39E (THEMEDARK-184) | published screenshot, most common pixel |
| Message bar | fill #433519 (THEMEDARK-184) | published screenshot, most common pixel |

## Edge cases

- **A binary file in conflict**: it has no markers; only Keep Current, Take Incoming and Stage make sense (inferred).
- **The conflict is resolved in a terminal**: the section follows (GITBASE-011).
- **A rebase step that changes nothing after resolving**: Continue leaves it out (public documentation of Git).

## Out of scope

- The merge editor, which has [a spec of its own](merge-editor.md), and other merge programs set in the user's Git
  configuration.

## Open questions

1. Please make a conflict in a test repository (change the same line on two branches, then merge), and capture: the
   whole window; the context menu of the file; what Abort asks. *Answered (observed, 2026-12-19):* GITCONFLICT-002 to
   GITCONFLICT-030.
2. Please start a rebase that conflicts, and capture the buttons under the message box.
   *Answered (observed, 2026-12-19):* Continue and Abort, see GITCONFLICT-003.

The questions below prepare the requirements of the merge editor (GITCONFLICT-040). They were asked and answered in one
session: Visual Studio 2022 (17.14), Dark theme, 100% display scale, editor zoom 90%, a console project of our own in a
local Git repository. The branch `harvest` was merged into `main`; `Basket.cs` had five conflicts and three differences
that Git had merged by itself. Captures: `plan/inspiration/observer-2026-12-28/`, named here by their time, so 00-52-36
is `2026-12-28-00-52-36.png`.

3. Merge editor: which texts stand where, with which headings, and what is measured?
   **Observed 2026-12-28:** (00-52-36) The editor is a document tab with the file's name, and it has the mark of unsaved
   changes from the start. From top to bottom:
   - the toolbar, centered 107 px below the window's top edge, about 28 px high; then the line of counts, about 26 px;
   - two texts side by side, "**Incoming:** harvest" at the left and "**Current:** main" at the right (the label bold,
     the branch's name not), each heading 25 px high, with a check box of 14 px in front;
   - "**Result:** Willow/Basket.cs" (the path from the repository's folder, with slashes) below, over the whole width,
     with no check box.

   Each of the three is an editor with line numbers, its own horizontal scroll bar, and at the right end of that bar the
   line, the column, spaces or tabs, and the kind of line ending. The zoom box is only in the result's bar. There is one
   vertical scroll bar at the right of the current text for both upper texts, and one for the result. The result is the
   only text that can be edited; typing in the two others does nothing, and no message says so.
   The result starts with the text that both branches had in common, in which the differences that are no conflict are
   already merged.
4. Merge editor: what is in the toolbar?
   **Observed 2026-12-28:** From left to right; the tooltip repeats the name and adds the key:

   | Control | Kind | Key | What it does |
   |---|---|---|---|
   | arrow up, arrow down | buttons | Shift+F8, F8 | previous and next difference, conflicts and merged ones |
   | "Show Conflicts Only" | switch, off | — | question 9 |
   | "Take Incoming", "Take Current" | switches | F10, F11 | the check box of the difference with the caret, question 7 |
   | "Compare" | split button | — | the button compares current with incoming; its arrow has three rows: current with incoming, current with base, incoming with base (00-55-23) |
   | "Accept Merge" | button | — | question 12 |
   | "Show Word Diffs", at the right end | switch, on | — | question 5 |
   | gear, at the right end | menu | — | "Vertical View", "Horizontal View", "Mixed View" (on), and moving the focus to the incoming, result and current text with Alt+1, Alt+2, Alt+3 (00-55-25) |

   A switch that is on has a border `#7160E8` and the fill `#2E2E2E`. The line of counts begins with two more buttons,
   27 px wide each, fill `#3F3F46`: previous and next conflict, Shift+F9 and F9. A comparison opens as a further
   document tab and looks like every other comparison of the product.
5. Merge editor: how do differences look?
   **Observed 2026-12-28:** A difference is a block of whole lines, over the whole width of the text. Neighboring
   changed lines are one block, also when one side changed the first line and the other side the second (00-53-27).

   | State | In the upper texts | In the result |
   |---|---|---|
   | conflict, not decided | both sides `#5E2A23`, changed words `#924339` | the common text, `#853D34`, no words marked |
   | side taken | `#215D4A`, changed words `#256954` | the taken text, `#215D4A` |
   | side not taken, once decided | no fill, text dimmed (`#A4A5A4` for white), changed words `#673730` (00-53-46) | — |
   | decided, no side taken | both sides as "not taken" (00-54-10) | the common text on `#215D4A` |
   | merged by itself, only one side changed | that side as taken; the other side has no mark at all (00-53-30) | `#215D4A` |
   | merged by itself, equal on both sides | incoming as taken; current `#163F32`, no check box | `#215D4A` |
   | written by hand in the result | hatched rows in gray in both, to keep the level | `#215D4A` |

   The difference that holds the caret has a dashed border of 1 px in light blue in all three texts at once (over the
   dark background it measures about `#6C8095` to `#8BBAE0`). "Show Word Diffs" off: the fill of the changed words goes,
   the rest stays (00-56-35).

   **Hatched rows** stand for lines that a side does not have, so that the two upper texts stay level. They are
   thin diagonal lines on the editor's background, falling to the right in the incoming text and rising in the current
   text; in the result, where a conflict has no text yet, both directions are crossed. They are red (`#822222`) while
   the conflict is open and gray (`#7B7B7B`) once it is decided; where only the side with the missing lines is taken,
   they are dull green (`#6A794C`) there and in the result (00-54-35, 01-07-56). While undecided, the shorter side
   has the hatched rows **above** its lines, and the result too.
6. Merge editor: which check boxes are there?
   **Observed 2026-12-28:** One for each block, between the line numbers and the text, 12 px in size, border `#E1E1E1`,
   fill `#2C2C2F`, in the middle of the block's height. A block of two rows or more also has a bracket of 1 px over its
   height, dark red (`#7F1F1F`) while undecided, then gray. **There are no check boxes for single lines**, also not
   under the pointer; whoever wants a part of a block edits the result. A conflict has a box on both sides; a difference
   that was merged by itself has one only on the side it came from, ticked; one that is equal on both sides only at the
   left. The boxes in the headings have three states: empty, a filled square when some conflicts are taken from that
   side, and a tick when all are. The differences merged by themselves do not count for them.
7. Merge editor: what does each click do?
   **Observed 2026-12-28:** Each conflict has two boxes that are independent of each other, with one exception below:
   - Ticking one side writes its lines into the result in place of the common text; the conflict counts as decided.
   - Ticking the second side as well adds its lines **below** those of the side ticked first. The upper texts show the
     order: the first one has its hatched rows below its lines, the second one above (00-53-47). Unticking one and
     ticking it again puts it last, which is how the order is changed.
   - Unticking the last side puts the common text back, but the conflict **stays decided**: the count does not go up
     again, and the result is green (00-54-10). Only undoing brings it back to undecided.
   - **When one side deleted the lines**, the two boxes exclude each other: ticking one unticks the other (00-55-29).
     The side that deleted shows only hatched rows, and when it is taken, the result has no lines there,
     but hatched rows too (01-07-56).
   - F10 and F11 and the two buttons do the same for the difference that holds the caret; pressing again unticks. The
     buttons look switched on for each side that is taken, both when both are. Without a difference at the caret both
     are disabled; at a difference that was merged by itself only the side with the box is enabled.
   - The box in a heading takes all conflicts from that side; what was already taken from the other side stays, so
     ticking both headings takes both sides everywhere, in the order of the two clicks (00-54-55).
   - A difference that was merged by itself can be unticked: the result then has the common text there, on green.
     The counts do not change.

   A click on a box also moves the caret of all three texts to that block.
8. Merge editor: undoing.
   **Observed 2026-12-28:** Ctrl+Z takes back one click at a time, with boxes, colors and count, and works wherever the
   focus is (tried in the upper texts and in the result); Ctrl+Y does it again. Taking a whole side by the heading is
   one step. Typed text in the result is in the same history. A side ticked over a text typed by hand can be undone too,
   and the typed text is there again. When everything is undone back to the last save, the mark in the tab goes.
9. Merge editor: moving about, and the counts.
   **Observed 2026-12-28:** The line of counts reads "5 Conflicts (5 Remaining) | 3 AutoMerged (Incoming: 1, Current: 1,
   Both: 1)", with "1 Conflict" for one. The second number goes down with each decided conflict; the first and those of
   the merged ones never change. On opening, the caret is at the first difference.
   F8 and Shift+F8 go through all differences, F9 and Shift+F9 through the conflicts only, and these stop at the decided
   ones too. Neither goes on at the other end of the file: at the last one nothing happens, without a message. The caret
   goes to the block's first line in all three texts, and they scroll only when it is not in view.
   One slip of the product: once the result is colored as C#, F9 also sets a breakpoint in the result, at the line the
   caret leaves; F9 belongs to breakpoints elsewhere (01-07-56).
   "Show Conflicts Only" hides no text: it takes away the colors and the check boxes of the differences that were merged
   by themselves, and disables the two arrows for differences (00-56-16).
10. Merge editor: what happens when the result is edited by hand?
    **Observed 2026-12-28:** Typing inside an undecided conflict decides it: the block turns green, both upper sides
    look "not taken", both boxes stay empty, and the count goes down. Typing inside a block that was
    taken leaves its box ticked. Ticking or unticking a box afterwards **replaces what was typed without asking**;
    only undo brings it back. A new line outside of every difference is green, has no box, changes no count, and gets
    gray hatched rows beside it in both upper texts (00-57-23).
11. Merge editor: scrolling, layouts, search, highlighting, errors.
    **Observed 2026-12-28:** All three texts scroll together vertically, wherever the wheel turns, and the caret line is
    marked in all three. Scrolling is by lines that belong together, so the result can be some rows off.
    - **Layouts** (gear): *mixed* as in question 3; *vertical* puts three texts side by side: incoming, result, current,
      with the check boxes of the incoming text at its right edge, next to the result, and its heading's box at the
      right end of the heading (00-55-51); *horizontal* puts them below each other in the same order, each over the
      whole width, boxes at the left (00-55-55). The change is at once and keeps everything decided.
    - **Splitters**: the one between the upper texts is 3 px wide (`#2C2C2F`), the one above the result as well. Both
      are dragged; the texts follow (00-57-52). At first the two upper texts are equally wide, and the result is a
      little less high than they are.
    - **Search**: Ctrl+F opens the usual search box in the text that has the focus and marks what it finds there only
      (00-57-41).
    - **Highlighting is uneven.** Opened first after the start, no text was colored; opened again later, the result and
      the current text were colored as C#, and the incoming one stayed white each time (00-59-38). Where colored, the
      changed words' fill lies below the text's colors, and text not taken is dimmed with its colors.
    - **Help while typing**: new lines are indented and brackets closed where the result is colored. There is no
      completion list, no reference hints, no folding, no light bulb, and errors get no wavy lines in any of the three
      (watched for 4 s after an obvious mistake); nothing was looked up in the Error List.
12. Merge editor: accepting.
    **Observed 2026-12-28:** *Without open conflicts* "Accept Merge" asks nothing: it writes the result into the file,
    stages it, closes the tab, and Git Changes moves the file from Unmerged Changes to Staged Changes.
    *With open conflicts* a box says how many are unresolved, with OK and Cancel; Cancel is the default (01-00-40). OK
    leads to a second question, whether to keep the merged file, with Yes (default) and No; the tab is closed by then
    (01-01-32). Yes writes the file **with the common text where nothing was decided**, no conflict markers, and stages
    it. No leaves the file with Git's markers, still in conflict, and all that was decided is lost.
    After accepting, Ctrl+Z does nothing about it, and the file's menu offers only what every staged file has, nothing
    that brings the conflict back. (With Git itself, `git checkout --merge -- <file>` did.)
    If the file is also open in the text editor, that tab stays and shows the accepted text at once, without a question.
13. Merge editor: saving, and closing without accepting.
    **Observed 2026-12-28:** **Ctrl+S does not write the file of the project.** The mark in the tab goes, but the file
    on disk keeps Git's markers and stays in conflict; the merged text lies in a temporary file (00-59-38).
    Closing the tab with changes shows the usual question with Save, Don't Save and Cancel. Its one entry has a
    temporary file's name and says in brackets how many conflicts are unresolved, or that all are resolved (00-58-10,
    01-02-19). After Save comes the second question of question 12, also when all conflicts are decided; Yes there
    accepts and stages, No drops everything. What was decided is not kept: opened again, all five conflicts were
    open. Don't Save closes the tab without a further question, and the file stays as it was, in conflict.
14. How does the merge editor open?
    **Observed 2026-12-28:** By a double click on a file "[both modified]", or by "Merge..." in its menu (label seen,
    not clicked). Opened as text, from the Solution Explorer, such a file shows Git's markers with red wavy lines and
    above the text a bar, 27 px high, fill `#433519`: a blue information glyph, one sentence that the file holds
    conflicts, the link "Open Merge Editor" and a cross at the right (01-03-44). The link opens the merge editor in a
    tab of its own beside the text's tab, with the same name. The bar goes when the merge is accepted.
15. What about a file that one side deleted?
    **Observed 2026-12-28:** There is no merge editor for it. The row reads "[deleted in incoming]" or "[deleted in
    current]". A double click opens the remaining version in the text editor, without markers and without a bar. The
    menu is another one (01-03-10, 01-05-11):

    | Deleted in incoming | Deleted in current |
    |---|---|
    | "Compare Current (main)" | "View Current (harvest)" |
    | "View Incoming (harvest)" | "Compare Incoming (main)" |
    | — | — |
    | "Keep File (main)" | "Delete File (harvest)" |
    | "Delete File (harvest)" | "Keep File (main)" |
    | — | — |
    | "Stage" | "Stage" |

    The names in brackets are the two branches; in the right column the merge ran the other way round. "Delete File"
    deletes the file on disk and stages that at once, without a question. The others were not clicked.
16. What about other line endings on one side?
    **Observed 2026-12-28:** Line endings are not a difference: a file with LF on the incoming and CRLF on the current
    side, in which Git's own merge saw every line changed, had one conflict and one merged difference, exactly the lines
    with another text (01-02-44). The bars below the texts say LF, CRLF and, for the result, MIXED. The result takes
    each line with the ending of the side it comes from, and accepting writes the file like that, with both kinds,
    without a word.
17. What differs from the requirements above?
    **Observed 2026-12-28:**
    - Differs from GITCONFLICT-011: the words are "deleted in incoming" and "deleted in current", not "deleted by".
    - Differs from GITCONFLICT-020: in a merge the rows name the branches, "Compare Current (main)", "Keep Current
      (main)", "Take Incoming (harvest)", and not "(Local)" and "(Remote)" (01-03-21); a file deleted on one side has
      the menu of question 15.
    - Differs from GITCONFLICT-040: not every difference has two boxes (question 6); F10 and F11 take one difference,
      not all of one side, which is what the boxes in the headings do; the two upper texts share one vertical scroll
      bar; "Accept Merge" does ask while conflicts are open (question 12).
    - Confirms GITCONFLICT-012 for files that both sides modified, and the bar of GITCONFLICT-040.
