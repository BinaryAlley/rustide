# Merge editor

Observed in: Visual Studio 2022 (17.14), Windows, Dark theme, 100% display scale, editor zoom 90%
Observer: agent session, 2026-12-28; the observations are questions 3 to 17 of [conflicts.md](conflicts.md)
Sources: https://learn.microsoft.com/en-us/visualstudio/version-control/git-resolve-conflicts and
https://git-scm.com/docs/git-merge

## Summary

When both branches changed a file, the merge editor shows the incoming and the current version beside each other and the
result below them. Every difference is a block with check boxes that say which side goes into the result, and the result
can also be edited by hand. Accepting writes the file and stages it, which resolves the conflict.
Stages, sources and example names are explained in [shared-behavior.md](shared-behavior.md). A requirement marked
"(decision)" is where Rustide chose; all others are observed. Which side is which says GITCONFLICT-023.

Words used here: the **common text** is the version that both sides started from. A **block** is a run of neighboring
lines in which a side differs from the common text. A block is a **conflict** or was **merged by itself**. A conflict is
**open** until it is **decided**.

## Requirements

### Opening

- **MERGEEDITOR-001** — A double click on a file in conflict that both sides changed or added, or "Merge..." in its
  menu (GITCONFLICT-020), opens the merge editor in a document tab with the file's name. When it is open for that file
  already, its tab comes to the front with everything decided. It opens beside a tab that shows the file as text.
- **MERGEEDITOR-002** — The three versions are those that Git keeps for a file in conflict: the common one, the current
  one and the incoming one. They are read in the background and in the encoding rules of ENCODING-020. The file on disk
  with Git's markers is not used for the texts (decision). In a rebase the user's own commits are "Current"
  (GITCONFLICT-023).
- **MERGEEDITOR-003** — When **both sides added the file**, there is no common version. Every difference between the two
  sides is then a conflict whose common text is empty; lines that are equal on both sides stand in the result
  (decision).
- **MERGEEDITOR-004** — There is no merge editor for a file that a side **deleted**, for one that is not in conflict, and
  for one of which a version is not text, is too large to be compared, or cannot be read. The command says which of these
  it is and opens nothing, or the tab says it when it is found out only while reading; nothing is written then
  (decision for all but the deleted file).
- **MERGEEDITOR-005** — A file in conflict that is open in the text editor shows a bar above its text: one sentence that
  the file holds conflicts, the link "Open Merge Editor" and a cross that closes the bar. The bar goes when the conflict
  is resolved. One that was closed comes back only with another conflict of the file (decision). The state of the editor
  has it among its `bars`.
- **MERGEEDITOR-006** — The tab does not come back when a solution is opened again (decision, settled on 2026-12-29: what
  was decided is not kept, MERGEEDITOR-064, and a double click in Git Changes opens the file again).

### Parts

- **MERGEEDITOR-010** — From top to bottom: the toolbar; the line of counts; the incoming text at the left and the
  current text at the right; the result over the whole width. The headings are "Incoming:" and "Current:" in bold, each
  followed by the name of its branch or commit and with a check box in front, and "Result:" with the path from the
  repository's folder, with slashes and without a check box.
- **MERGEEDITOR-011** — Each text has line numbers, its own horizontal scroll bar, and at that bar's right end the line,
  the column, spaces or tabs, and the kind of line ending (LF, CRLF or MIXED). The zoom box is only at the result. The
  two upper texts share one vertical scroll bar; the result has its own.
- **MERGEEDITOR-012** — Only the result can be edited. Typing in an upper text does nothing.
- **MERGEEDITOR-013** — The result starts with the common text, in which the differences that are no conflict are merged
  already. The tab has the mark of unsaved changes from the start.
- **MERGEEDITOR-014** — **Layouts**: *mixed* (at first) is that of MERGEEDITOR-010. *Vertical* puts incoming, result and
  current side by side; the boxes of the incoming text and of its heading are at its right edge then. *Horizontal* puts
  the three below each other in the same order, the boxes at the left. A change is at once and keeps everything decided.
- **MERGEEDITOR-015** — Splitters stand between the parts and can be dragged. At first the upper texts are equally wide
  and the result is a little less high than they are. In the two other layouts the three parts are equally large at
  first. A double click on a splitter puts that size back, and no part gets smaller than a twentieth of the room
  (decision for the last two sentences).

### Toolbar and keys

- **MERGEEDITOR-020** — From left to right. The keys work only while the merge editor has the focus (decision for F9,
  which sets no breakpoint there; the product does both):

  | Control | Kind | Key | What it does |
  |---|---|---|---|
  | arrow up, arrow down | buttons | Shift+F8, F8 | MERGEEDITOR-050 |
  | "Show Conflicts Only" | switch, off | — | MERGEEDITOR-053 |
  | "Take Incoming", "Take Current" | switches | F10, F11 | MERGEEDITOR-036 |
  | "Compare" | split button | — | current with incoming; its menu also has current with base, and incoming with base |
  | "Accept Merge" | button | — | MERGEEDITOR-060 |
  | "Show Word Diffs", at the right end | switch, on | — | MERGEEDITOR-024 |
  | gear, at the right end | menu | — | "Vertical View", "Horizontal View", "Mixed View"; the focus to the incoming, result and current text with Alt+1, Alt+2 and Alt+3 |

  A tooltip has the name and the key.
- **MERGEEDITOR-021** — The line of counts begins with two buttons for the previous and the next conflict (Shift+F9 and
  F9), then the counts of MERGEEDITOR-052.

### Looks of a block

- **MERGEEDITOR-022** — A block is one or more whole lines over the whole width. Neighboring changed lines are one block,
  also when one side changed the first line and the other side the second. Line endings make no difference.
- **MERGEEDITOR-023** — The looks; the colors are under Measurements:

  | State | In the upper texts | In the result |
  |---|---|---|
  | conflict, open | both sides red, changed words stronger | the common text in stronger red, no words marked |
  | side taken | green, changed words stronger | the taken text, green |
  | side not taken, once decided | no fill, text dimmed, changed words dull red | — |
  | decided, no side taken | both sides as not taken | the common text, green |
  | merged by itself, one side changed | that side as taken, no mark at all on the other | green |
  | merged by itself, equal on both sides | incoming as taken; current dark green, without a box | green |
  | written by hand in the result | hatched rows in gray in both | green |

- **MERGEEDITOR-024** — "Show Word Diffs" takes away and brings back the fill of the changed words, and nothing else.
- **MERGEEDITOR-025** — The block that holds the caret has a dashed border of 1 px in light blue in all three texts.
- **MERGEEDITOR-026** — **Hatched rows** stand for lines that a side does not have, so that the upper texts stay level:
  thin diagonal lines that fall to the right in the incoming text and rise in the current one, and are crossed in the
  result where an open conflict has no text. They are red while the conflict is open, gray once it is decided, and dull
  green, there and in the result, where the side with the missing lines is the only one taken. While a conflict is open,
  the shorter side has them above its lines. When both sides are taken, the first has them below its lines and the second
  above, so the order shows.

### Check boxes

- **MERGEEDITOR-030** — A block has its box between the line numbers and the text, in the middle of its height, and from
  two rows on a bracket over its height, hatched rows included, dark red while open and gray then. There are no boxes for single lines. A
  conflict has a box on both sides; a block that was merged by itself has one only on the side it came from, ticked; one
  that is equal on both sides only at the incoming text.
- **MERGEEDITOR-031** — Ticking a side of a conflict writes its lines into the result in the place of the common text.
  The conflict is decided.
- **MERGEEDITOR-032** — Ticking the second side too adds its lines below those of the first. Unticking a side and ticking
  it again puts it last.
- **MERGEEDITOR-033** — Unticking the last side puts the common text back. The conflict stays decided; only undoing opens
  it again.
- **MERGEEDITOR-034** — Where one side deleted the lines, the boxes exclude each other: ticking one unticks the other.
  Taking the side that deleted leaves no lines in the result.
- **MERGEEDITOR-035** — A block that was merged by itself can be unticked and ticked: the result has the common text or
  that of the side. The counts do not change.
- **MERGEEDITOR-036** — "Take Incoming" (F10) and "Take Current" (F11) tick or untick the side of the block that holds the
  caret, and look switched on for each side that is taken. They are disabled without a block at the caret, and for a side
  that has no box.
- **MERGEEDITOR-037** — The box in a heading takes all conflicts from its side in one step; what was taken from the other
  side stays above it. When all are taken from its side already, it unticks them all (decision for unticking). It is
  empty, filled with a square when some conflicts are taken from its side, and ticked when all are. Blocks that were
  merged by themselves do not count for it.
- **MERGEEDITOR-038** — Clicking a box moves the caret of all three texts to its block.

### Editing by hand and undoing

- **MERGEEDITOR-040** — Typing inside an open conflict decides it: both boxes stay empty and the count goes down. Typing
  inside a block that was taken leaves its box ticked.
- **MERGEEDITOR-041** — Ticking or unticking afterwards replaces what was typed in the block, without asking. Undoing
  brings it back.
- **MERGEEDITOR-042** — New lines outside of every block are green and have no box, change no count, and get gray hatched
  rows beside them in both upper texts.
- **MERGEEDITOR-043** — Clicks and typing share one history. Ctrl+Z takes back one click or one piece of typing with its
  boxes, colors and counts, wherever in the merge editor the focus is, and Ctrl+Y does it again. That holds also for a
  click that changed no text (decision for the last sentence).
- **MERGEEDITOR-044** — Undoing everything leaves the mark of unsaved changes, because the merge is not accepted yet
  (decision; the product takes it away after its own way of saving, which Rustide does not have, MERGEEDITOR-063).

### Moving about and counts

- **MERGEEDITOR-050** — F8 and Shift+F8 go to the next and the previous block, conflicts and merged ones; F9 and Shift+F9
  only to conflicts, the decided ones too. Beyond the last or the first one nothing happens. The caret goes to the
  block's first line in all three texts, which scroll only when it is not in view.
- **MERGEEDITOR-051** — On opening, the caret is at the first block.
- **MERGEEDITOR-052** — The counts read "5 Conflicts (5 Remaining) | 3 AutoMerged (Incoming: 1, Current: 1, Both: 1)",
  with "1 Conflict" for one. The remaining ones are the open ones. The other numbers never change.
- **MERGEEDITOR-053** — "Show Conflicts Only" hides no text. It takes away the colors and boxes of the blocks that were
  merged by themselves, and disables going to the next and the previous block.
- **MERGEEDITOR-054** — All three texts scroll together vertically, by lines that belong together, and the line of the
  caret is marked in all three. Ctrl+F searches the text that has the focus.
- **MERGEEDITOR-055** — All three texts are highlighted in the file's language (decision; the product does it unevenly).
  New lines are indented and brackets closed in the result. There is no completion list, no reference hints, no folding,
  no light bulb and no wavy lines.

### Accepting, saving and closing

- **MERGEEDITOR-060** — "Accept Merge" without open conflicts asks nothing: it writes the result into the file, stages it
  and closes the tab. The file moves from Unmerged Changes to Staged Changes. A tab that shows the file as text stays and
  shows the accepted text.
- **MERGEEDITOR-061** — With open conflicts it asks **once**: how many are open, and that the common text is used there,
  without conflict markers. The answers are "Accept" and "Cancel", which is the default (decision; the product asks a
  second question).
- **MERGEEDITOR-062** — When writing or staging fails, the tab stays with everything decided and a message says why. The
  file is not staged when it was not written (decision).
- **MERGEEDITOR-063** — **Ctrl+S**, Save All included, accepts as MERGEEDITOR-060 says when no conflict is open, and asks
  as in MERGEEDITOR-061 otherwise. It never leaves something half saved (decision; the product keeps a temporary
  file).
- **MERGEEDITOR-064** — Closing the tab without accepting asks **once**, naming the number of open conflicts or that all
  are decided: "Accept Merge", "Discard" and "Cancel", which is the default. "Accept Merge" asks nothing more.
  "Discard" closes the tab and leaves the file as it was, in conflict; what was decided is not kept (decision; the
  product asks up to two questions).
- **MERGEEDITOR-065** — When the file changes on disk or its conflict ends elsewhere while the merge editor is open, a bar
  says so, accepting is off, and "Load Again" in the bar reads the versions anew, without what was decided. What was
  decided can be read until then. When the conflict has ended, "Load Again" says that there is none (decision).
- **MERGEEDITOR-066** — Accepting looks at the file once more right before writing. When it is not as it was on opening,
  nothing is written and MERGEEDITOR-065 applies (decision).
- **MERGEEDITOR-067** — When the conflict ended elsewhere and nothing was decided or typed in the tab, the tab closes by
  itself without a question. Otherwise it stays with the bar until the user closes it, which asks nothing, because no
  conflict is left to accept. What was undone counts as not decided (decision of 2026-12-29).

### Line endings and encoding

- **MERGEEDITOR-070** — A line that is taken from a side keeps that side's line ending; one that is equal on both sides
  has the incoming one's. The common text keeps its own. Outside of the blocks a line has the ending that only one side
  changed, and otherwise the current one's (decision for the last sentence). The file is written like that, also with
  both kinds.
- **MERGEEDITOR-071** — A last line without an ending stays without one when it is taken. When the lines of the other
  side follow it, it gets an ending (decision).
- **MERGEEDITOR-072** — The file keeps the encoding that the current version has. When the result has a character that
  this encoding lacks, nothing is written and a message says so (decision).

### Speed

- **MERGEEDITOR-075** — Reading and comparing run in the background and stop when the tab is closed. A click changes only
  its own block, so with 100,000 lines and 5,000 blocks it is as quick as in a small file (decision).

### Automation

- **MERGEEDITOR-080** — Commands. Those without a path act on the merge editor that is the active document. `block` is a
  number from the state, counted from 1; without it the block at the caret is meant:

  | Command | Arguments | What it does |
  |---|---|---|
  | `git.merge-file` | `path` | opens the merge editor |
  | `git.merge-next-difference`, `git.merge-previous-difference` | — | MERGEEDITOR-050 |
  | `git.merge-next-conflict`, `git.merge-previous-conflict` | — | MERGEEDITOR-050 |
  | `git.merge-take-incoming`, `git.merge-take-current` | `block` | ticks or unticks a side |
  | `git.merge-take-all-incoming`, `git.merge-take-all-current` | — | the box in a heading |
  | `git.merge-show-conflicts-only`, `git.merge-show-word-differences` | — | the switches |
  | `git.merge-vertical-view`, `git.merge-horizontal-view`, `git.merge-mixed-view` | — | the layouts |
  | `git.merge-move-splitter` | `splitter`, `share` | gives what is before the splitter `first` or `second` that share of the room, from 0.05 to 0.95 (MERGEEDITOR-015) |
  | `git.merge-show-options`, `git.merge-show-comparisons` | — | opens the menu of the gear, and that of "Compare" (MERGEEDITOR-020) |
  | `git.merge-focus-incoming`, `git.merge-focus-result`, `git.merge-focus-current` | — | moves the focus |
  | `git.accept-merge` | — | MERGEEDITOR-060 |
  | `git.load-merge-again` | — | MERGEEDITOR-065 |
  | `git.close-conflict-bar` | `path` | closes the bar of MERGEEDITOR-005 |

  The result is edited, undone and saved by the commands that every document has.
- **MERGEEDITOR-081** — The state `git.merge-editor` has the file, the names of both sides, whether it is loading, the
  problem or the reason of the bar, the counts, the number of the current block, the switches, the layout, where the
  splitters are, the part with the focus, and the blocks: number, kind, whether it is open, the sides taken in their order, whether it was edited by
  hand, and its lines in all three texts. The blocks are given in parts when there are many.
- **MERGEEDITOR-082** — An agent gets the merge editor of a file only when it may read that file, and accepts only when it
  may write it. Accepting needs what staging needs today, and the programs that Git would run count as for every other
  operation (GITBASE-101). "Discard" needs Discard Unsaved Work (decision).

## Measurements

| Item | Value | How measured |
|---|---|---|
| Toolbar | about 28 px high | pixel rows |
| Line of counts | about 26 px high; its two buttons 27 px wide, fill #3F3F46 | pixel rows |
| Switch that is on | border #7160E8, fill #2E2E2E | most common pixel |
| Heading | 25 px high, check box 14 px | pixel rows |
| Check box of a block | 12 px, border #E1E1E1, fill #2C2C2F | pixel rows |
| Bracket of a block | 1 px, #7F1F1F while open, then gray | pixel rows |
| Splitters | 3 px, #2C2C2F | pixel rows |
| Conflict, open | #5E2A23, changed words #924339; in the result #853D34 | most common pixel |
| Side taken | #215D4A, changed words #256954; in the result #215D4A | most common pixel |
| Side not taken | text #A4A5A4 for white, changed words #673730 | most common pixel |
| Equal on both sides, current text | #163F32 | most common pixel |
| Dashed border | 1 px, light blue, about #6C8095 to #8BBAE0 over the dark background | pixels |
| Hatched rows | #822222 while open, #7B7B7B decided, #6A794C where the missing lines are taken | most common pixel |
| Bar in the text editor | 27 px high, fill #433519 | pixel rows |

## Edge cases

- **No conflict among the blocks**, for example when only line endings differed: the counts read "0 Conflicts (0
  Remaining)", and Accept Merge asks nothing (decision).
- **Both sides are equal and differ from the common text everywhere**: one block, merged by itself.
- **An empty version**: a side with an empty file deleted all lines; the boxes exclude each other.
- **The repository is closed or another one is shown**: the tab stays, and accepting says that the file is in another
  repository (decision).

## Out of scope

- Other merge programs set in the user's Git configuration.
- Taking single lines of a block with a box; the product has none either.
- Bringing back the conflict after it was accepted.
