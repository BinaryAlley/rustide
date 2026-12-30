# Comparing two versions of a text

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured
Observer: agent session, 2026-12-26, which operated nothing and read captures made on 2026-12-17 to 2026-12-19
Sources: operator-provided captures of the product and those of an Observer session, both with the setting "right file
only" (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/compare-with (page dated 2026-10-08: comparing two files, modes,
summary; its two screenshots); https://learn.microsoft.com/en-us/visualstudio/version-control/git-line-staging (page
dated 2026-10-08: staging lines, the view under a mark; its screenshots);
https://learn.microsoft.com/en-us/visualstudio/version-control/git-browse-repository (page dated 2026-10-13: commits and
branches; its screenshot of two branches);
https://learn.microsoft.com/en-us/visualstudio/ide/options-text-editor-advanced (page dated 2026-10-13: settings);
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (page dated 2026-10-15);
https://devblogs.microsoft.com/visualstudio/line-staging-interactive-staging/ (2022-02-17);
https://devblogs.microsoft.com/visualstudio/comparing-files-in-visual-studio/ (its screenshot in a light theme)

## Summary

A comparison shows two versions of a text and marks what was removed, added and changed, down to the words. A person uses
it to review work before committing it, to read a commit or a branch of somebody else, and to compare any two files. It
belongs to the editor and knows nothing of Git: whoever opens it hands in two texts with their names. Which texts Git
hands in is in [../git/connections-to-other-features.md](../git/connections-to-other-features.md) (GITLINK).

Each requirement names its source: **observed** (the captures), **documented** (public documentation), **published** (a
published screenshot), **inferred**, or **decision**.

**Stages.** CMP-1: finding the differences. CMP-2: side by side. CMP-3: the other modes, options, two files of the user.
CMP-4: reviewing staged changes, commits, branches and conflicts. CMP-5: parts of a file and the view under a mark.
CMP-6: annotate. A control whose stage is not built is red (AGENTS.md rule 30).

**Words.** The **left** text is the older one, the **right** text the newer one. A **difference** is a run of
neighboring lines that are removed, added or both. A **filler row** is an empty row that keeps equal lines level.

## Requirements

### Finding the differences

- **COMPARE-001** (CMP-1) — **By line.** Two lines are equal when their texts are, with upper and lower case and all
  spaces, but for COMPARE-004. A removed line is only in the left text, an added one only in the right. Every line of
  both texts is in the result exactly once and in order (decision).
- **COMPARE-002** (CMP-1) — **Pairing of rows** (published, both screenshots of two files). Equal lines are in the same
  row. Within a difference the first removed line is beside the first added line, the second beside the second, and so
  on; the shorter side is filled up at its **end** with filler rows. Lines are not paired by how similar they are
  (inferred). As many lines as possible are equal ones. When that can be had in several ways, the one is taken that has
  the earliest lines of the left text as equal ones: of two lines in the other order at the right, the upper one at the
  left stays (observed, operator, 27 Dec; the rule is inferred). Where one of several equal lines is new, it is the
  last of them (inferred from the same for words).
- **COMPARE-003** (CMP-1) — **By word** (observed and published for the look; decision for the rules). In a difference
  with lines on both sides, the removed lines as a whole are compared with the added lines as a whole:
  - A word is a run of letters, digits and underscores, a run of white space, or any other single character. A changed
    word is marked whole, also when only one letter of it differs (published).
  - Changed words that touch each other are one mark, white space between them included when it is changed too
    (observed: `, string Color` is one mark). White space that is the same on both sides separates two marks
    (published).
  - A mark never runs over the end of a line, and does not cover white space at the start of a line unless that alone
    is what changed.
  - Several equal characters of an operator in a row, such as `==`, `??` or `//`, are one word too; brackets, quotation
    marks and commas are always by themselves (inferred from the marks in a capture of the operator, 27 Dec: only with
    `==` as one word they are those of the best result).
  - When the two sides have too little in common, no words are marked and the lines count as wholly removed and wholly
    added (observed, operator, 27 Dec, for a call written anew and for a comment written anew). Too little is less than
    55 percent of the words, white space left out, of the side that has fewer of them. The number is inferred: in the
    captures, 53 percent have no marks, and 60 percent have.
  - As many words as possible, white space included, are equal ones. When that can be had in several ways, the changes
    decide: they are looked for from both ends at once, and up to where both ways meet, after as many changes from either
    side, words are equal as early as possible, and behind it as late as possible. Then each part that only one side has
    moves down as far as it goes, so of two equal words, one of them new, the second one is new. In `Side]);` against
    `Side],` and `[]);` that marks `,` and `[]` (observed, operator, 27 Dec; the rule is inferred, and is the only one of
    many tried that gives every mark in his captures).
  - A difference with more than 1,000 lines or 100,000 characters on a side is not compared by word, and is drawn like
    one that has nothing in common.
- **COMPARE-004** (CMP-1) — **Ignoring white space.** While "Ignore Trim Whitespace" is on (observed: on), spaces and
  tabs at the start and at the end of a line do not count; those inside a line do (published). A line that differs in this only is an
  equal line: it has no color, and each side shows its own text. Because this can hide a changed indentation, the
  number of such lines is told (COMPARE-025) (decision).
- **COMPARE-005** (CMP-1) — **Line endings and encoding** never make a difference (decision, as FILECMD-043). A line
  break at the end of the text does: without it the text has one line less. COMPARE-061 says when only the kind of line
  ending differs.
- **COMPARE-006** (CMP-1) — **Versions and cancelling** (AGENTS.md rules 24 to 26; decision). Comparing runs away from
  the UI thread, takes two snapshots, and its result names the versions of both. A comparison that is no longer needed,
  because a text or an option has changed or the tab was closed, is cancelled and stops soon. A result for old versions
  is mapped forward or dropped, never shown for the wrong lines.
- **COMPARE-007** (CMP-1) — **Never longer than sensible** (decision). The time grows about as the length of the texts,
  whatever they hold. With very many changes the result may mark more lines than needed; it is still correct: taking out
  the removed lines and putting in the added ones gives the right text. For the same reason a difference with more than
  1,024 words on both sides together takes the earliest equal words throughout, not only up to the middle (COMPARE-003).
- **COMPARE-008** (CMP-1) — **One mechanism** (AGENTS.md rule 58; decision). The margin marks of EDITOR-133, the
  comparison of FILECMD-043 and this spec find their differences with the same code. Each keeps its own rules for white
  space: the margin marks ignore nothing.

### The tab

- **COMPARE-010** (CMP-2) — **A document tab** shows the comparison. From top to bottom it has the upper line
  (COMPARE-020), a line with the names of the texts, and for each text an editor with its navigation bar, scroll bars and
  bottom bar (observed; published for two sides).
- **COMPARE-011** (CMP-2) — **Title.** "Diff - " and the file's name for two versions of one file, with the commit's short id after it when the right one is of a commit
  (observed), "Compare - "
  and "left vs. right" for two files, with the middle cut out when it is too long (published). A star follows while the
  right text is not saved (observed). The tooltip gives both names and full paths (decision). This replaces the title
  that GITLINK-012 had chosen: what is compared stands above the texts.
- **COMPARE-012** (CMP-2) — **Names above the texts** (observed, operator, 27 Dec; published for two sides). Each name
  has the icon of its kind of file before it and is bold. After it, in normal letters and in parentheses, comes the
  version: "(Working tree)", "(Index)" or a commit's short id. The left side of a comparison with the last commit has its
  short id too (decision; the product has "HEAD", published).
  - Side by side each name is above its text. The modes that show one text name only that one (observed).
  - One editor for both always names both, also when the name of the file is the same: "Circle.cs (Index) → Circle.cs
    (Working tree)" (observed, operator, 27 Dec). For two files the line reads "left vs. right" (published). The tooltip
    has the full paths of both (decision).
  - A comparison from the section Changes calls its left side "(Index)" also while nothing of the file is staged, when
    the text is that of the last commit (observed, operator, 27 Dec). The staged version in Staged Changes is called so
    too (inferred).
  - A renamed file has its old name at the left (decision).
- **COMPARE-013** (CMP-2) — **Preview and reuse.** A comparison opened from a list or a menu is a preview tab (observed;
  DOCWELL-023), so clicking through the files of a review leaves one tab. Editing it or "Keep Tab Open" makes it an
  ordinary one. Opening the same two versions again goes to the tab that is there (inferred). A comparison and an
  ordinary tab of the same file can be open together (observed).
- **COMPARE-014** (CMP-2) — **Where it opens** (observed): at the first difference, with the caret at its first line in
  the right text, or in the left one when nothing was added. A command that names a line opens it there.
- **COMPARE-015** (CMP-2) — **While it is worked out** (decision): both texts show at once, without colors for
  differences, and the counts are replaced by "Comparing...". When the result comes, the row at the top of the view stays
  where it is, unless nobody has scrolled yet; then the first difference is shown.
- **COMPARE-016** (CMP-2) — **After a restart** (decision) a kept comparison of files or commits opens again from the
  names of its texts. When one of them is gone, the tab says so (COMPARE-063).
  - That holds for two files; a file with the last commit, and from the sections Changes and Staged Changes; a file of a
    commit with the version before; the tab that compares two commits or branches (COMPARE-073); and the tab with the
    details of a commit (GITHISTORY-050). They come back with their solution as files do, in their places among the tabs
    (SOLSTATE-035). Comparisons of the versions of a file in conflict do not, because the conflict can be over (decision).
  - Only names, commit ids and options are kept, and never a text. So a file is compared with what is the last commit or
    the staged version now, and a branch with the commit that it is at now. A commit that is gone, a repository that is
    not the one of the solution any more and a file that a version does not have are told in the tab (decision).
  - One of two files that is gone has its side say so, with "Try Again"; the other side stays readable (decision).
  - A file that was deleted after its solution closed, or is there again, is compared as what it is now, in the place
    that the tab had and pinned as that was (decision, 2026-12-27).
  - The caret and the place of the text at the right come back as in a file (SOLSTATE-021), in place of the first
    difference. A tab that compares commits or shows one begins with its first file again (decision).
  - What a tab that came back shows an agent follows COMPARE-105, as for any other (decision).

### The upper line

- **COMPARE-020** (CMP-2) — **What it holds**, from left to right (observed, but for the tooltips, which are ours
  except the one marked):

  | Part | Look | What it does | Tooltip | Stage |
  |---|---|---|---|---|
  | Previous | arrow up | COMPARE-040 | "Previous Difference (Shift+F8)" | CMP-2 |
  | Next | arrow down | COMPARE-040 | "Next Difference (F8)" | CMP-2 |
  | "13 changes" | text | the number of differences, "1 change" for one | as COMPARE-025 | CMP-2 |
  | "-15" | on a red ground | the number of removed lines, also "-0" (observed, operator, 27 Dec) | "Removed lines" | CMP-2 |
  | "+142" | on a green ground | the number of added lines, also "+0" (observed, operator, 27 Dec) | "Added lines" | CMP-2 |
  | "2 hidden" | text | COMPARE-025 | as COMPARE-025 | CMP-4 |
  | "Stage All" | plus | `git.stage` for the file | "Stage All Changes of This File" | CMP-5 |
  | "Undo All" | arrow curving back | `git.undo-changes`, with its question | "Undo All Changes of This File" | CMP-5 |
  | *(free room)* | | | | |
  | "Show Staging Controls" | square with a slash | COMPARE-084 | "Toggle staging controls visibility" (observed) | CMP-5 |
  | "Summary" | page with plus and minus | COMPARE-055 | "Show Only What Differs (Ctrl+\\, Ctrl+5)" | CMP-3 |
  | *(line)* | | | | |
  | Options | gear with a small arrow | COMPARE-021 | "Comparison Options" | CMP-3 |

  The buttons for the whole file are disabled while another repository is shown than that of the comparison, or none,
  and work again once it is shown (GITBASE-104).
  "Unstage All" with a minus takes the place of "Stage All" and "Undo All" for staged changes (inferred). Comparisons in
  which nothing can be staged have none of the three and no "Show Staging Controls" (observed for a commit).
- **COMPARE-021** (CMP-3) — **The menu of the gear** (observed): "Inline Mode" (Ctrl+\\, Ctrl+1), "Side-By-Side Mode"
  (Ctrl+\\, Ctrl+2), "Left File Only" (Ctrl+\\, Ctrl+3), "Right File Only" (Ctrl+\\, Ctrl+4); a line; "Ignore Trim
  Whitespace" (Ctrl+\\, Ctrl+Space), "Auto-Synchronize Views" (Ctrl+\\, Ctrl+Down Arrow). The chosen mode, and each of
  the last two that is on, has a frame around its icon. Click on the gear or its arrow opens the menu (decision). Until
  the icons are drawn, the chosen mode has a check mark in the place of its icon.
- **COMPARE-022** (CMP-2) — **When it gets narrow** (decision), labels go before parts do: first the texts of the
  buttons, which keep their tooltips, then the number of hidden lines (COMPARE-025), then the counts of lines. The arrows
  and the gear always stay. A button whose icon
  is not drawn yet keeps its text.
- **COMPARE-023** (CMP-2) — The product also shows a toolbar for comparing in the main window while one is active
  (observed). Rustide has none, since it repeats the upper line (decision).
- **COMPARE-024** (CMP-2) — **The keyboard** (decision). The upper line does not take the keyboard, so pressing a button
  leaves the caret where it is. Everything it does is a command (COMPARE-100), with a shortcut, in the text's context
  menu or in the command search.
- **COMPARE-025** (CMP-3) — **What is hidden is told** (decision). While lines are equal only because white space is
  ignored, the tooltip of the number of changes says how many, for example "2 more lines differ only in white space at
  their start or end". When there is no other difference, COMPARE-061 says it in the open. When there are others, a
  button with only a text stands after the counts, "1 hidden" or "4 hidden" (the operator, 2026-12-26). Its tooltip is the
  same sentence, and it shows the lines with `comparison.toggle-ignore-trim-whitespace`. It is gone when nothing is
  hidden, and while the texts are compared.

### Looks

- **COMPARE-030** (CMP-2) — **Colors.** Each is a theme token; the values are under Measurements. Rustide has only the
  Dark theme; the light values are kept for when it has another.

  | Token | Used for | Source |
  |---|---|---|
  | `comparison.removed-line` | removed line without marked words | observed for the same fill; published |
  | `comparison.removed-line-with-words` | removed line with marked words | published |
  | `comparison.removed-word`, `comparison.removed-word-border` | the words | published |
  | `comparison.added-line` | added line without marked words | observed |
  | `comparison.added-line-with-words` | added line with marked words | observed |
  | `comparison.added-word`, `comparison.added-word-border` | the words | observed |
  | `comparison.filler-line` | slanted lines of filler rows | published |
  | `comparison.sign` | "−" and "+" | observed |
- **COMPARE-031** (CMP-2) — **A line that differs** is filled over the whole width of the view, not only of its text
  (observed; "Whole line", COMPARE-091). Left of the text, in a strip of its own 8 px wide, stands "−" for a removed and
  "+" for an added line (observed; documented). The strip always has the stronger fill, also beside a line with marked
  words (observed). Between the strip and the text are 2 px with the line's own fill (observed), so that a sign does not
  touch a text that begins in the first column. Rows of one difference join without a gap (observed).
- **COMPARE-032** (CMP-2) — **Marked words** are filled boxes over the row's height with a border 2 px thick at 100 %,
  which grows and shrinks with the zoom. The middle of the border is the edge of the word: half of it lies outside, at the
  top and the bottom too, so the borders of words in rows above each other lie on one another. Where it ends within a
  pixel, that pixel has only a part of its color. The letters are drawn over it (observed, operator, 27 Dec, at 90 % and
  100 %). A word that goes on out of view has no border where the view ends (inferred).
- **COMPARE-033** (CMP-2) — **Filler rows** have the editor's background with thin lines slanted like "/" (published).
  They have no line number, no sign and no caret, and nothing in them can be selected.
- **COMPARE-034** (CMP-2) — **Drawn over it** (observed): the text with its syntax colors, the caret line's frame, find
  results and squiggles. The caret line keeps the difference's fill. A selection is drawn over all fills (decision).
- **COMPARE-035** (CMP-2) — **Not by color alone** (decision). The signs, the borders of words and the slanted lines tell
  added, removed and missing apart without red and green. The fills are those of COMPARE-030, as measured, also where a
  syntax color has less contrast on them than on the plain background; the plain text color keeps at least 4.5 to 1 on
  every fill.
- **COMPARE-036** (CMP-2) — **Syntax colors on both sides** (published). Each text is colored by the language of its
  file name. The right text, when it is the open document, has what that document has: colors by meaning, squiggles and
  reference hints (observed). They are those of the file in its project, in whichever way the path of the file was written
  by what opened the comparison: Git writes `/` between folders on every system (operator, 2026-12-27). Every other text
  has the first pass only and no diagnostics, because no project holds it (decision). Without a language it is plain. That holds for a version from Git at the right as well, also while the file
  itself is open in a tab: it keeps its own text, has no reference hints, and its margin takes no marks such as
  breakpoints, because its lines are not those of the file (decision).
- **COMPARE-107** (CMP-5) — **Git and Breakpoint in the context menu** (EDCTX-011). On the side of the working file both
  submenus are those of the editor of the file, and none of their rows is dimmed for being in a comparison; Compare with
  Unmodified... is there as well (observed in the operator's captures of 2026-12-30). The rest is decision:
  - From every other side the Git submenu has the rows of the file that is compared, which act on that file: of a comparison
    with the last commit, of staged changes, of versions of commits, and of the view under a mark (COMPARE-087). In a
    comparison of two files each side has the rows of its own file. Whether an agent gets them is decided by the
    comparison (COMPARE-105) and by the file.
  - Stage Selected Range, Revert Selected Range and Copy Permalink are dimmed there, because the lines are not those of the
    file; Undo Changes and Blame (Annotate) are dimmed in a comparison that does not have the working file on any side.
  - On the side of the working file Stage Selected Range and Revert Selected Range act on the selected lines, or the
    caret's line, as GITLINK-046 says. Revert Selected Range asks first, with the question of COMPARE-108.
  - Breakpoint is dimmed on every side that is not the open document (COMPARE-036).
- **COMPARE-037** (CMP-2) — **Rows of different height** (published for hints). When one side has something above a line,
  such as a reference hint, the other side leaves the same room there, so lines stay level. Text is not wrapped in a
  comparison while two texts are side by side (decision).
- **COMPARE-038** (CMP-2) — **Folding.** A comparison has no outlining marks, and nothing in it is collapsed (observed),
  but for the equal lines that Summary hides (COMPARE-055). What is collapsed in the document's own tab stays so there. Sticky headers are not shown (decision).
- **COMPARE-039** (CMP-2) — **Marks on the scroll bar** (observed; published for the left side). Each difference has a
  mark over the whole width of the vertical scroll bar, at the place of its lines: green at the right side, red at the
  left. It has a border at half strength and a fill at about a third, and is at least 3 px high. The caret's mark is
  drawn over it. With one editor for both, both kinds are on its bar (published). For many differences marks that would
  overlap are drawn as one (decision). A difference without lines on a side has no mark there; marks of matches and of
  other features are drawn over those of differences (decision).

### Moving and scrolling

- **COMPARE-040** (CMP-2) — **Next and previous difference**: F8 and Shift+F8 (documented) and the arrows. They go from
  the caret's row to the start of the next or previous difference, put the caret there and scroll it to a third of the
  view's height, or to the top when it is higher than the view. At the last one nothing moves, and the status bar says
  "There are no more differences." (decision). They are disabled when there are none. In a comparison these keys mean
  this; elsewhere they keep their meaning. The previous one is the nearest that starts above the caret's row, so within a
  difference it is that one's start. The caret stays in the side with the keyboard when the difference has lines there,
  and goes with the keyboard to the other side when it has none (decision, as COMPARE-014). `comparison.go-to-difference`
  goes the same way to the difference with a number.
- **COMPARE-041** (CMP-4) — **On to the next file** (decision). In a comparison that belongs to a list of files
  (COMPARE-073), F8 at the last difference says "Press F8 again for the next file.", and the second press opens that
  one. Shift+F8 does the same backwards and arrives at the last difference. After the last file it says that there are
  no more. In detail (decisions):
  - Backwards it says "Press Shift+F8 again for the previous file.". After the last file, and before the first one, it
    says "There are no more differences.", as in any comparison.
  - The files are those that the tree shows, in its order. Those in collapsed folders are left out; from a file in one,
    it goes on from the folder.
  - A press is the second one only when it goes the same way and the caret has not moved since the first. What the status
    bar says after the first one goes away with the second one, and when the caret moves (2026-12-27).
  - A file without differences to go to, because its texts are equal or a version has no text, says at the first press
    how to go on. So F8 and Shift+F8 are disabled only when there is neither a difference nor another file that way.
  - The keyboard goes along when it was in the text, and stays where it is otherwise.
  - Files whose names this computer cannot have are passed over, because their place in the tab is only a sentence.
  - For an agent, files that are closed to it are passed over without a word (COMPARE-105). Whether there is another file
    is decided by the names that are open to it until it was looked up for that agent where the paths lead. The second
    press looks that up first; when no file is left then, the comparison stays, the status bar says "There is no other
    file to compare.", and whoever presses next begins anew.
- **COMPARE-042** (CMP-2) — **Scrolling together.** While "Auto-Synchronize Views" is on, which it is at first
  (observed), both sides show the same rows, whichever is scrolled and however; sideways too (decision). Filler rows
  make both sides equally high.
- **COMPARE-043** (CMP-3) — Off, each side scrolls by itself, and filler rows stay. Switching it on again brings the
  other side to the rows of the one with the keyboard. F8 always brings both sides to the difference (decision).
- **COMPARE-044** (CMP-2) — **The two sides** are equally wide at first (published). The line between them can be
  dragged; each side keeps at least 100 px; a double click makes them equal again. Zoom is the same for both (decision).
- **COMPARE-045** (CMP-2) — **From side to side**: Ctrl+\\, Ctrl+Tab moves the keyboard to the other side (documented),
  to the same row, or to the nearest one with text (decision). The nearest one is the one above, where the filler rows
  begin, and at the start of the text the one below. The column stays as far as the line reaches; the view does not
  scroll while that row is in it.

### Working in the texts

- **COMPARE-046** (CMP-2) — **Each side is an editor** with a caret and a selection of its own; the side with the
  keyboard draws its caret line (published: both carets shown). Selecting, copying, Go To Line, the context menu and the
  navigation bar act on that side. Copying gives the text only, without signs and filler rows. Selecting in one side
  leaves the other's selection alone (decision).
- **COMPARE-047** (CMP-2) — **Find** (Ctrl+F) opens the find box in the side with the keyboard and searches that text
  (decision). Replace works only in a text that can be edited. Each side has a box, a search text and marks of its own, so
  a search in one goes on while the other has the keyboard. In the state `quick-find.boxes` each side has an entry, whose
  `side` is `left` or `right`.
- **COMPARE-048** (CMP-2) — **Which side can be edited** (documented). The left text never. The right one when it is a
  file on the disk: the working file, or the file the user began from (COMPARE-066). Versions that Git keeps are
  read-only. A key that would change a read-only text does nothing, and the status bar says why (decision, as PEEK-007).
- **COMPARE-049** (CMP-2) — **It is the document itself** (GITLINK-013; decision). The right side is a second view of
  the open document: its unsaved text, its undo history, its saving, its breakpoints. Without an open document the
  comparison opens it and holds it; closing the last view of an unsaved document asks as ever (EDITOR-121).
  - **One tab, not two.** After a change was undone in a comparison, only the tab of the comparison becomes an ordinary
    tab with the mark for unsaved changes. The file gets no tab of its own (observed by the operator, 2026-12-30). The
    same holds for every other change of a document that only a comparison shows: typing, a quick action, formatting, an
    edit from elsewhere, and a file that is gone from the disk (inferred).
  - A document that had a tab of its own before keeps it, and both tabs show the mark.
  - Where such a document counts all the same is in COMPARE-109.
- **COMPARE-050** (CMP-2) — **Following an edit** (decision). The edited line is drawn at once, with its old fill mapped
  forward. The differences are worked out again in the background after each edit and replace the old ones together, so
  colors do not flicker and rows do not jump twice. The edited row stays where it is on the screen.
- **COMPARE-051** (CMP-2) — **Following Git and the disk** (GITLINK-002). When the version a side stands for is another
  one now, after a commit, a stage or a switch of branches, that side is read again. A commit named by its id never
  changes. A file changed by another program follows OUTSIDE-011. A comparison with the last commit is one tab, whichever
  commit that is: after another one, the text and the name at the left are the new ones, and the place in view stays
  (decision). In detail (decisions):
  - Each comparison with the staged version is looked at whenever the state of the repository was read again
    (GITBASE-015), also when the list of changed files is the same, since a file can be staged twice. Git tells the ids
    of both versions, and only when one of them or a name is another one are the texts read.
  - What a comparison compares stays. That of a staged file goes on comparing the last commit with the staged version
    after a commit or after unstaging, when both are the same (COMPARE-061). A staged version that is not there any more
    does not exist (COMPARE-064).
  - A comparison opened from the section Changes (COMPARE-071) shows what is not staged yet, for as long as it is open.
    As soon as something of the file is staged, its left side is the staged version, so a change that was just staged
    goes away from it. When nothing of the file is staged any more, its left side is the last commit again. It is one
    tab, whichever of the two is at the left, and another one than that of the comparison with the last commit, which
    is opened without a section and stays that.
  - After "Stage Change" in it, the caret goes to the next difference that is left, or to the last one when none comes
    after. The view moves only when that is not in view. The caret stays where it is when it was moved in the
    meantime, when no difference is left, and when another program staged something.
  - Beside the working file, a version from Git without a text does not take the place of a text (GITLINK-027).
  - While another repository is open, a comparison keeps what it shows.
  - A file that is only compared, without a tab of its own, follows the disk like an open document (OUTSIDE-011 to
    OUTSIDE-030): it takes the new text as one step that Undo takes back, and is compared again. When the file is gone,
    its text stays and counts as changed, in the comparison (COMPARE-049, COMPARE-109).

### Modes

- **COMPARE-052** (CMP-3) — **Four modes** (observed for the names; documented). Side by side is the first choice
  (published). The choice is a setting (COMPARE-090) and holds for all comparisons from then on (observed: every
  comparison came in the mode chosen once). Changing it keeps the caret and the row at the top.
- **COMPARE-053** (CMP-3) — **Inline**: one editor with both texts (published). In a difference the removed lines come
  first, then the added ones; there are no filler rows. Line numbers are those of the right text, and removed lines have
  none. Removed lines can be selected and copied, but not edited (decision). A selection that touches both kinds copies
  what is seen, and typing over it is refused (decision). Up, Down, Page Up and Page Down, with Shift too, go through
  every row that is seen as in one text, and keep their column. Dragging, up or down, takes in what lies between its two
  ends. What differs is filled without a gap, also where a hint stands between removed and added lines. Find goes through
  both texts from the top to the bottom; an equal line counts once, as one of the right text (decisions; CMP-3c).
  In detail (decisions):
  - There is one find box, whichever text has the caret. In `quick-find.boxes` its entry has the `side` `right`, and the
    left text has none. Its number, its marks and those of the scroll bar take in the hits in removed lines, and Find
    Next, Find Previous and the incremental search go through them. A hit can reach from a removed line into the next
    one that is seen, whichever text that is of.
  - Replacing changes the right text only. A hit with something of a removed line is passed over, and the message says
    how many were: "3 matches were replaced. 2 in removed lines were passed over."
  - Limited to a selection or a block, the search looks in that part of the right text and in the removed lines inside
    it. Removed lines that stand alone or at the edge of a selection are not taken in.
  - When the differences change, or the mode, the search starts anew by itself. Beside each other each side has its own
    box again (COMPARE-047), and one that was open at the left is closed by the change to inline.
- **COMPARE-054** (CMP-3) — **Left only and right only**: one text with its own marks, line numbers and signs, without
  filler rows (observed for the right one). What only the other text has is not shown at its place; the counts still
  tell it (observed). F8 stops there too, at the line that follows (decision).
- **COMPARE-055** (CMP-3) — **Summary** shows only the stretches that differ (documented). Around each, three equal lines
  stay; what is hidden between is one row that says, for example, "42 equal lines" and shows them when clicked or with
  Enter (decision). It works in all four modes. F8 and Find work as ever: Find opens what hides a hit (decision).
  Summary belongs to the tab and is off when a comparison opens (decision).
  Further decisions:
  - Two equal lines or more are hidden as one row; a single one stays, as its row would take the same room. At the start
    and the end of the texts nothing differs beyond, so no equal lines stay there. Equal texts are one row.
  - The hidden lines are the same ones for both texts, and so are those that were opened. The row that stands for them
    has no line number and no sign, and is no difference for the marks of the scroll bar.
  - When breakpoints stand in the hidden lines, the margin beside that row shows their icon, once for each kind. It only
    tells that there are some: the row is clicked to show the lines.
  - The caret can stand in that row. Enter there shows the lines and changes nothing. Typing there shows them and types
    at the caret.
  - F8, Go To, an undone step and whatever else goes to a hidden line shows the lines around it. The commands that only place
    the caret, such as `editor.set-selection`, put it in the row (decision, 2026-12-30). Moving the
    caret by a row does not.
  - What was opened stays open while texts are edited and compared again, until Summary is switched off or the left text
    becomes another version. A line that holds the caret and is seen is not hidden by a new comparison.
  - Outlining stays off, as in every comparison (COMPARE-038); Summary is the one thing that hides lines there.
- **COMPARE-056** (CMP-3) — The caret's place, the selection and unsaved edits survive every change of mode and option
  (decision).

### Special texts

- **COMPARE-060** (CMP-2) — **Equal texts** show without colors. The counts read "No changes", and the arrows are
  disabled (decision).
- **COMPARE-061** (CMP-2) — **Equal but for something not shown** (decision). A line under the upper one says so, for
  example "The texts are the same. Only the line endings differ: CRLF and LF.", "Only the encoding differs: UTF-8 and
  UTF-16 LE.", "Only the byte order mark differs: the left text has one." or "Only white space at the start or end of 2
  lines differs." Several of them stand in one sentence. The left text is named first. Only for UTF-8 is the byte order
  mark told by itself, because every text in UTF-16 has one. For white space a link "Show Them" switches the option off.
- **COMPARE-062** (CMP-2) — **No text, or too large** (GITLINK-014; decision). In place of a text its side shows size,
  date if known, and the reason. The upper line says "The versions differ." or "The versions are the same." Pictures are
  not compared as pictures. In detail (decisions):
  - A version of more than 16 MiB is too large, at either side. The file itself has no limit, because it is the open
    document.
  - Whether the versions are the same is found in the background, for a committed version by the ids that Git has for both
    contents, and for two files byte by byte. It is asked again when the file at the right changes on the disk and is read
    again, also when it has no text and no tab of its own. Until it is known the upper line says "Comparing...", and "Not compared" when it cannot be found out. A text
    with unsaved changes differs, and so does a version without a text from one that does not exist. Two versions that
    Git keeps are the same when it has both under one id, for example after only the right to run the file changed.
  - The reason is worded alike for a version from Git and for the file itself, and does not repeat the path, which the
    tooltip of the name has.
  - The other side stays readable, and in Inline Mode both sides show beside each other. Nothing is colored, and there are
    no differences to go to.
- **COMPARE-063** (CMP-2) — **A file that vanishes** (decision). When the right file is deleted while compared, its open
  document stays as any other does (changes-outside.md). When a text cannot be read at all, its side says which and why,
  with a link "Try Again" (`comparison.read-again`); the other side stays readable, also in Inline Mode, and the upper line
  says "Not compared" in place of the counts. "Try Again" reads each side that could not be read, in the background, and
  leaves the other as it is. Both sides can be versions that Git keeps (COMPARE-073); each has the link then.
- **COMPARE-064** (CMP-2) — **New and deleted files** (GITLINK-011): the missing side is empty and named "(Does not
  exist)". All lines of the other are added or removed. In Side-By-Side Mode both sides show (decision). At the right,
  a file that does not exist cannot be edited. When it is there again, the comparison shows it and it can be edited, in
  the same place among the tabs, pinned or not and active or not as before. A deletion that is staged stays one
  (decisions, 2026-12-27).

### Two files of the user

- **COMPARE-065** (CMP-3) — **Compare Selected** (SECTX-023) is for exactly two selected files. The one selected last is
  the right one (decision; documentation does not say). It waits for a Solution Explorer in which more than one node can be
  selected; until then its row is nowhere to be seen.
- **COMPARE-066** (CMP-3) — **Compare With...** asks for the other file with a file picker. The file it was run on is the
  right one and can be edited; the chosen one is the left one and cannot (documented). The same file chosen twice is
  refused with a message, also when one of the paths leads to it through a link (decision). The left text is read when the comparison opens, and again when the same two files are
  compared once more. Agents read the title without the name of the left file, which can be
  closed to them; `comparison.active` tells it (COMPARE-105). The left file is shown as an earlier version is: when it is
  no text, has more than 16 MiB or cannot be read, COMPARE-062 and COMPARE-063 hold. One that is not there when it is
  chosen is refused with a message (decision).

### Reviewing

- **COMPARE-070** (CMP-2) — **Compare with Unmodified** opens a comparison for GITLINK-010, from Git Changes, Solution
  Explorer and the editor. A double click in Git Changes does so (GITCHANGES-054).
- **COMPARE-071** (CMP-4) — **Staged changes** compare the committed version with the staged one, both read-only, and a
  file that was changed again after staging compares the staged version with the working file (GITLINK-011). In detail
  (decisions):
  - The section of the Git Changes window that the file is in decides, as the argument `section`: `staged` or `changes`.
    In `changes` a file of which nothing is staged is compared with the last commit, until something of it is staged
    (COMPARE-051). Without `section` it is always the last commit with the file, as from Solution Explorer and the editor. `staged` for a file that is not staged, and the
    section of the conflicts (COMPARE-076), are answered with a message.
  - What a double click does (GITCHANGES-054) depends on the change in that section only: a file that was modified,
    staged and then deleted still compares in Staged Changes.
  - The comparison of the staged version with the last commit and that with the working file are two tabs.
- **COMPARE-072** (CMP-4) — **A file of a commit** compares the version before with that of the commit (observed), inside
  the commit's details (GITHISTORY-050) or in a tab. For the first commit the left side does not exist. A merge is
  compared with its first parent, and the line above the texts says so (decision). In detail (decisions):
  - The first parent stands in the name: "Cart.cs (a1b2c3d4, first parent)". `commit` is the id of the commit, also a
    short one, and nothing else that Git could read as one (COMPARE-106). Without `commit` it is the one whose files are
    shown: that of the active tab, and otherwise that of the Git Repository window (decision, 2026-12-27). A file that
    the commit does not change is answered with a message.
  - A file of a stash is compared with the commit that the stash is based on (GITSTASH-026), without the words "first
    parent". One that Git did not know before the stash does not exist at the left.
  - For an agent both the path in the commit and the one before are checked, by name and on the disk, before a text is
    read (COMPARE-105).
  - Selecting a file in the commit's details shows its comparison there, and a double click opens it in a tab. While the
    details are shown, the commands and the state of comparisons are about the one in them. Until the next one is read,
    the one before stays.
  - The details of a commit belong to the repository that they were opened from (GITBASE-104). When another repository is shown by then,
    they go on comparing the files of their commit, also in a tab of its own from the menu of a file, and an agent's paths
    are checked in theirs. "Open", "View History" and "Blame (Annotate)", which are about the repository that is shown,
    are disabled in that menu then (decision, 2026-12-27).
- **COMPARE-073** (CMP-4) — **Two commits or two branches** open one tab, "Comparing Branches - A with B" or "Comparing
  Commits - A with B" (observed), where A is Base and B is Compare. At its left is the comparison of the chosen file, at first the topmost. At its right is a part
  headed "Comparing Branches" or "Comparing Commits" with (published): "Base:" and "Compare:", each with the name and
  short id as a link to the commit, its message in a box, author and date; then "Changes" with the number of files and
  their tree (GITCHANGES-045, GITCHANGES-081, GITCHANGES-082). "Switch Branches", at the upper right, swaps the two
  (published for the link; inferred for what it does). In detail (decisions):
  - The names in the title show a mark that changes how text is written as GITBASE-090 says of file names. The links to
    both commits open them in the repository of the tab (GITBASE-104).
  - Both texts are versions that Git keeps, so neither can be edited. A renamed file has its old path at the left and is
    one row of the tree with the new one. A file that one side does not have is empty there, "(Does not exist)".
  - A version without a text shows as COMPARE-062 to COMPARE-064 say, at either side and at both. What a commit has in
    place of a file, such as a repository inside this one, is told in the same way, without size and date.
  - The same two of the same repository compared again bring their tab to the front and read both ends anew. Without a difference the tab says
    "Both have the same files.".
  - What Git cannot do is said in a line above the comparison, with what Git said and the link "Try Again", which runs
    `git.compare-newest-commits`. When something was compared before, it stays below that line and can be used on. Closing
    the tab ends what Git still reads for it.
  - The files have the icons that they have in the Git Changes window.
  - When no file is chosen, as after an agent opened the tab to which all files are closed, "Choose a file to compare."
    stands in place of the comparison.
  - Two commits have no "Switch Branches", because the older one is always Base (COMPARE-074).
  - Both branches are looked up at once, and everything else is asked of the two commits found then, so what is shown is
    of one state also when a branch moves meanwhile. The line of COMPARE-077 tells of such a move once the read is done
    (decision, 2026-12-27).
- **COMPARE-074** (CMP-4) — **Which is which.** Base is the left side. For "Compare with Current Branch" the chosen
  branch is Base and the current one Compare (published: "BugFix with main"). For two commits the older one is Base,
  whatever was clicked first: the one from which the other comes, or else the one with the earlier committer date
  (decision). Two commits are compared directly.
  - **Two branches are compared directly** at first (observed 2026-12-27): the texts at the left are those of Base, and
    what only Base has shows as removed.
  - Below the two ends the part has the choice "Direct comparison" and "Changes since the branches parted" (decision).
    With the second one the texts at the left are those of the commit that both have in common, their merge base, so
    only what Compare changed shows, as in a pull request. When there are several such commits, Git's choice counts.
    What a person chooses is remembered as the setting `comparison.branches-from-merge-base` (off at first) for the
    comparisons opened after that.
  - Branches without a commit in common are compared directly, and the part says "These branches have no commit in
    common.". The choice is disabled then.
  - The state says which way it is and names the merge base (COMPARE-102). A command can name the way with its argument
    `way` (`sinceParted`, `direct`); this, and what an agent chooses, holds for the tab and changes no setting.
- **COMPARE-075** (CMP-4) — **Moving through the files** (decision). Up and Down in the tree choose a file, and its
  comparison follows without taking the keyboard; Enter goes into the text. The next file in the tree is read ahead.
  The tree, not the comparison, remembers which files were opened: their names are dimmed until the tab is closed.
  While a file is being read, the one before it stays, so nothing flickers; when files are gone through quickly, those
  passed over are not read.
- **COMPARE-076** (CMP-4) — **Files in conflict** compare as GITCONFLICT-020 says, each side named "Current", "Incoming"
  or "Common" with its branch or commit. All are read-only (decision). Where a side deleted the file, COMPARE-064 holds.
  In detail (decisions):
  - "Compare Current and Incoming" has Current at the left. The other two have the common version there.
  - A name reads "Cart.cs (Current, main)". The common version is named "Common" alone, because a merge can come from
    several commits. Without an operation, as after applying a stash, the other two have no branch either.
  - Which side is Current is as in GITCONFLICT-023, so in a rebase it is what Git calls "theirs".
  - The comparison follows the versions while the file is in conflict (COMPARE-051). Resolving the conflict removes them
    from Git, and the comparison then keeps what it shows.
- **COMPARE-077** (CMP-4) — **A branch that moves** while compared: the tab keeps the commits it was opened with, and a
  line offers "Compare the Newest" (decision), so a review does not change under the reader. The line stands above the
  comparison, says which branch has moved, and goes away when the branch is back at its commit. A branch that is gone
  counts as one that has not moved. Two commits never move.
- **COMPARE-078** (CMP-4) — **The files as a tree or a list, and the filter** of COMPARE-073 are as GITCHANGES-080 to
  GITCHANGES-082 say for the Git Changes window (published that the tab has them). In detail (decisions):
  - A "..." button stands at the right end of the line "Changes". Its menu has "Switch to List View" and "Show Filter",
    which change their labels as in Git Changes. "Open File as Default Action" is left out: the files are compared here.
  - Whether a tree or a list is shown, and whether the filter box is shown, are the settings of the Git Changes window,
    `git.changes-list-view` and `git.changes-filter-shown`. Both windows share them and change together. The text of the
    filter and the order of the list belong to each tab and are not kept.
  - Showing the filter from this menu puts the keyboard into the box of the tab, and not into those of Git Changes.
    Hiding it, wherever that is done, empties it.
  - The line reads "Changes (3 of 119)" while the filter has a text. Folders without a file that is shown are left out.
  - The chosen file stays chosen, and its comparison stays, when the filter leaves it out. A command can still choose
    such a file.
  - The tree joins folders that hold nothing but one folder (GITCHANGES-046), as they are without a filter, so that no
    row changes its name while a filter is typed. A command that names any of the joined folders means their row.
  - The files in the details of a commit (GITHISTORY-050) are shown the same way, as a tree or a list by the same setting
    and sorted by `git.sort-compared-files`. They have no filter.
  - F8 and Shift+F8 (COMPARE-041) go through the files in the order that is shown, and pass over those that the filter
    leaves out. From a file that is left out they go on from the place that it would have.
### Parts of a file

- **COMPARE-080** (CMP-5) — **Stage one difference.** Pointing at a difference in a comparison of the working file shows
  a button at the right end of its first line, "Stage Change" with a plus (documented; published). It puts just this
  difference into the next commit. The rest stays in Changes, and the file shows in both sections (GITCHANGES-050).
  Beside it is "Undo Change" with an arrow curving back (COMPARE-082). The buttons are over the right text, or the only
  one that is shown, and stay at its top while the first line is above the view (decision).
- **COMPARE-081** (CMP-5) — **Unstage one difference** the same way in a comparison of staged changes, "Unstage Change"
  with a minus (documented for lines). The working file does not change.
- **COMPARE-082** (CMP-5) — **Undo one difference** (observed in the view under a mark). It puts the left lines in the
  place of the right ones, as one edit of the open document and one step of its history. It is not saved. It asks first
  (operator, 2026-12-30; COMPARE-108). With the last difference the document is also written like the left version, with
  its encoding and line endings, and Undo takes that back with the step (COMPARE-086; decision).
- **COMPARE-083** (CMP-5) — **Lines instead of a difference.** With a selection in a difference the actions take only the
  selected lines and name them: "Stage Line 10", "Stage Lines 12-13", "Undo Line 10", "Unstage Line 10" (observed for the
  first three; documented for unstaging lines). With an added line goes the removed one that stands beside it
  (COMPARE-002); a removed line beside a filler row goes by itself when it is selected (decision). Undoing lines asks
  first as well (COMPARE-108).
- **COMPARE-084** (CMP-5) — **Show Staging Controls** switches the buttons over the text off and on (documented). It is a
  setting, on at first (documented). The commands work either way. The switch is drawn as checked while it is on
  (decision).
- **COMPARE-085** (CMP-5) — **From the keyboard and the menu** (decision). The text's context menu begins with "Stage
  Change", "Unstage Change" and "Undo Change" for the difference with the caret, those that apply. They have no
  shortcuts. Of several carets only the main one counts, which is the one whose place the bottom bar shows, as each
  action acts on one difference (2026-12-27).
- **COMPARE-086** (CMP-5) — **Only what was seen** (AGENTS.md rule 25; decision). Each action names the versions of both
  texts it was made for. When one has changed and the difference cannot be mapped forward, nothing is done, and a message
  says that the file has changed. Staging saves the document first, as `git.stage` does. Nothing but the chosen lines
  differs from before.
  - Taking every difference one after the other, in any order, gives exactly the bytes that Git gives for the whole file:
    for staging those of `git add` with the settings for line endings that hold, for unstaging those of the last commit,
    for undoing those that a checkout of the version at the left writes. So the difference after which no line differs any
    more also takes over what no difference shows: the line breaks of the other lines, the encoding and the byte order
    mark (decision). Where white space at the ends of lines is ignored (COMPARE-004) and hides something, these lines are
    not taken, and the bytes are not those of the whole file.
  - A line keeps the line break that it has in the text it comes from, after Git's own conversion. Only when each text has
    a single kind of line break, and not the same one, the line takes that of the text it comes into, until the last
    difference makes them alike (decision). Where the end of one line and the start of the next would become one line
    break, the first of them is CRLF (decision).
  - Git's conversion depends on what is staged already: a file that is staged with CRLF stays so. What Git would store is
    therefore found by staging the file in a copy of the index (decision).
  - A line comes in the encoding of the text it comes into. When that has only characters of ASCII, its bytes say nothing
    of its encoding, and it takes that of the text the line comes from, unless one of both has a byte order mark
    (decision). When a character is missing in the encoding, or the bytes would be read as another text, nothing is staged
    and the message says why. The whole file can still be staged.
  - The lines go into the staged version as it is at that moment, also in a comparison with the last commit. So several
    differences can be staged one after the other. Where the staged version has other lines at that place than the
    comparison showed, nothing is done and the message says that the file has changed; where it has the chosen lines
    already, it says that (decision).
  - Lines keep the order of the text they come from, also among equal ones. After lines of the same comparison were taken
    one by one in Rustide, their places are known, as long as white space at the ends of lines means the same
    (COMPARE-004), because equal lines can be shown at other places when it does not. When the staged version has all
    lines of the text they come from, the lines are there already, whatever white space means (decision, 2026-12-27).
    Where the places are not known, each one that fits is tried: when the staged version gets
    the same text at all of them, the lines go there, and when not, nothing is done and the message says that the place
    is not certain and that the whole difference or the whole file can be taken instead. The whole difference can also be
    taken when some of its lines are staged already (decision, 2026-12-27).
  - When another program has put other lines into the staged version, the place is worked out from the first line down and
    from the last line up. When the two would give different texts, as they can among equal lines, the place is not
    certain either (decision, 2026-12-27).
  - Nothing else goes out of the index for the lines. Where it has a folder with the name of the file, or a file where the
    path needs a folder, nothing is done and the message says what to unstage first (decision, 2026-12-27).
  - The file is the one that the index has, or else the last commit, also when the project spells its name in other letter
    cases and the system ignores them, those of letters outside of ASCII too. A file spelled exactly so comes first; when
    several others differ from the name only in letter case, nothing is done (decision, 2026-12-27).
  - The message is "Cart.cs has changed since then. Nothing was staged.", or "unstaged" or "undone" (decision).
  - While the texts are compared again after a change, a difference that is named by its number is refused with a message
    that says so, because the numbers can be others afterwards. The difference with the caret can still be taken
    (decision).
  - The number of a version from Git is a new one whenever another text is loaded there: another staged version, another
    commit, or the comparison opened again. No two such texts have the same number while Rustide runs (decision). An open
    document whose file is read anew, for example after its changes were given up, goes on counting after the numbers it
    has had, so an action that was made for a text from before is refused (decision).
  - A selection that goes beyond the difference is cut to it. Lines given as arguments have to lie in it completely,
    or the command is refused (decision).
  - `index`, `leftVersion` and `rightVersion` are all needed as soon as any argument is given; without `path` it is the
    active comparison (decision).
  - Saving first asks the same question as `git.stage` (GITBASE-050).
  - The first lines of a new file make it a staged file. When nothing is left of a file that the last commit does not
    have, or a deleted file is staged, it goes out of the index. Unstaging a deletion brings it back (decision).
  - Links, repositories in the repository, files in conflict, and files whose encoding would not keep every character
    are not staged in parts. A message says so (decision).
  - Without arguments a command acts on the selected lines, or on the difference with the caret. When removed and added
    lines are selected together in one editor, it is the whole difference (decision).
- **COMPARE-087** (CMP-5) — **The view under a mark** (GITLINK-033). A click on a change mark, Alt+F8 or "Peek
  Difference" in the context menu of a changed line (documented) opens a view under the line, over the width of the
  text, in the way of the peek view (PEEK-004, PEEK-027): 28 rows high at first, with a blue line at its top (observed).
  - It holds the comparison with the last commit for the whole file, scrolled to this change, without the names of the
    texts, the navigation bar, the zoom box and the reference hints (observed), in the mode of COMPARE-052.
  - It stands below the line that was clicked or has the caret; for lines that were removed, below the line above them,
    or below the first line when they stood at the start. The change it shows is the one that this line belongs to, else
    the lines removed right below or right above it, else the next change, else the last one, so Alt+F8 also works in a
    line without a change. Without any change it shows the line (decision).
  - It is a peek view as that of a definition: Esc, Shift+Esc, dragging its edges and the commands
    `editor.peek-close`, `editor.peek-promote`, `editor.peek-switch-focus` and `editor.peek-set-height` do there what
    they do in PEEK-011, PEEK-012, PEEK-013 and PEEK-027. Its least height leaves room for three rows of the texts. An
    editor has one of the two at a time: opening one closes the other. A peek at a definition that is opened in the right
    text stands in that text, and those commands act on it first while it is there (decision).
  - Opened again elsewhere in the document, the same view moves to the new line, shows the change there, takes the
    keyboard and keeps its height (decision).
  - Promote to Document puts this same comparison, with its carets, into a tab. When the comparison with the last commit
    has a tab already, that one is shown, with the caret where it was in the view (decision). The tab comes back after a
    restart as any other of its kind (COMPARE-016).
  - It closes when the tab of the document closes and when the document is saved or moved to another path, whose changes
    are others (decision). When the document was closed or renamed before the version was read, nothing opens and the
    status bar says so (decision).
  - Its upper line names the lines: "Stage Line 10" and "Undo Line 10" in place of "Stage All" and "Undo All"
    (observed). They follow the difference that F8 goes to (inferred): they are for the difference with the caret, or for
    the lines selected in it, else for the next one, else for the last one, and are not there without a difference
    (decision). Several lines are "Lines 12-13", as in COMPARE-083; lines that were removed are counted in the left text
    (decision). They stand after the counts (observed).
  - A tab at its upper right corner has the title, the button "Promote to Document" (Ctrl+Alt+Home, documented) and a
    cross. Esc closes it (observed). The mark's bar runs on beside the view (observed).
  - It is the same document, so editing works in it (observed: the light bulb shows there). When the last difference
    under it is gone, it stays open and says "No changes" (decision).
  - Files with the marks of "File changes" (GITLINK-034) have no such view: Alt+F8 says why in the status bar
    (decision). That holds for a new file, also a staged one, since the last commit does not have it, for a file whose
    rename is staged, since the last commit does not have it under this path ("Compare with Unmodified" is there for
    it), and while the tracking mode of EDITOR-007 is "File changes". With change tracking off, the view opens as ever (decision).
- **COMPARE-088** (CMP-5) — **One click or two** (documented): the setting of COMPARE-094 says whether a click, a double
  click or nothing opens it from the margin. Alt+F8 always does. A press that belongs to the mark neither selects the
  line nor moves the caret of the document. With "Double click" the first press, and with "Off" every press, is one in
  the margin around the mark. Marks of "File changes" and the marks in a comparison open nothing (decision). The tooltip
  of a mark names Alt+F8 (GITLINK-033).
- "Peek Difference" stands below "Peek Definition" in the context menu (EDCTX-001) while the caret is in an added or
  changed line, or right above or below removed ones (decision).

### Annotate

- **COMPARE-089** (CMP-6) — Annotating is GITLINK-040 to GITLINK-045. "Compare with Previous..." in its context menu and
  in that of a commit's file (GITHISTORY-050) opens the comparison of COMPARE-072 for the block's commit, at the block's
  first line (decision). It is disabled for the commit in which the file began (observed: dimmed). In detail (decisions):
  - `line` of `git.compare-with-previous` is that line in the version of the commit, from 1. The caret is put there in the
    right text, in the middle of the view, once the differences are found. A line behind the end is the last one. From the
    menu of a commit's file there is none, and the comparison begins as COMPARE-014 says.
  - A file that was renamed is named by the path that it has in the commit, and is compared with the version under the
    path before. The commit that renamed it is not the one in which it began.
  - The row is disabled as well where the history on this computer begins because it was fetched only in part.
  - In a merge a file counts as begun when the first parent does not have it.

### Settings

- **COMPARE-090** (CMP-3; CMP-5 for the last) — **Kept from the comparison itself** (decision; the product keeps them
  too, observed for the mode): `comparison.view-mode` (`sideBySide`, `inline`, `leftOnly`, `rightOnly`; first value),
  `comparison.ignore-trim-whitespace` (on), `comparison.synchronize-views` (on), `comparison.show-staging-controls` (on),
  `comparison.branches-from-merge-base` (off; COMPARE-074).
  They have no row on a page of the options window.
- **COMPARE-091** (CMP-3) — **Difference display mode** (OPTEDITOR-002; documented), `comparison.display-mode`:
  "Whole line" (`wholeLine`, the default) fills the width of the view; "Code contour" (`codeContour`) fills each line
  only to its last character; "Block outline" (`blockOutline`) draws lines and words as outlined boxes without a fill;
  "Mixed outline" (`mixedOutline`) draws lines as outlined boxes and words filled. Outlines have the border colors of
  the words; a run of lines has one outline (decision).
- **COMPARE-092** (CMP-3) — **Show the difference overview margin** (OPTEDITOR-002), `comparison.show-overview-margin`,
  on by default (documented; the operator has it off). With it a margin stands at the right edge of a comparison, right of the scroll bar, side by side
  and inline, over the height of the text (observed 2026-12-27; sizes and colors in open question 2):
  - Two columns stand for the whole left and the whole right text, from top to bottom. A mark shows each removed line in
    the left one, each added line in the right one, a changed line in both. Lines that are hidden as white space have
    none. A frame around both columns shows the part in view of either side.
  - A click scrolls both sides so that the clicked line stands a quarter down the view, and leaves the caret; dragging
    scrolls along.
  - In the modes with one side alone the margin shows too, with both columns (decision; not observed).
  - The marks of a long text are gathered to at most one for each pixel, away from the UI thread (decision).
  - In detail (decisions):
    - A mark is at least 3 px high, as on the scroll bar, and marks that would overlap are one. The marks are worked out
      anew when the differences were found anew or the height changes. After typing they stay until then, and scrolling
      moves only the frame.
    - The frame goes from the first line in view to the last one, also when only a part of it is seen, and is at least
      8 px high. Where a side has filler rows at an edge of the view, the line above them counts. A text that is shorter
      than the view has the frame around all of its column. With one side alone the frame shows, for the other text, the
      lines beside those in view.
    - A click counts for the column in whose half of the margin it is, and a drag stays with that column, also outside the
      margin and the window. Above the column is the first line and below it the last one. The other side comes along as
      for any scrolling, so not while each side scrolls by itself (COMPARE-043). With one side alone that side goes to the
      line beside the clicked one. While the texts are being compared a click works too.
    - Lines that the summary folds (COMPARE-055) keep their place in the columns; a click on one goes to the row that
      stands for it.
    - The margin is there in every tab that has a comparison, also in one with a list of files, but not in the view between
      the lines of a document (COMPARE-087), and not while a side has no text to show (COMPARE-062, COMPARE-063). The
      names above the texts stay as wide as the texts, so nothing stands above the margin in their row.
    - There is no command for it: an agent scrolls and goes to differences with those that exist. `comparison.active` says
      whether the margin is shown (COMPARE-101).
- **COMPARE-093** (CMP-3) — A changed setting takes effect at once in every open comparison (decision).
- **COMPARE-094** (CMP-5) — **Click to peek in margin** (OPTEDITOR-002; documented), `comparison.open-from-margin`:
  "Single click" (`singleClick`, the default), "Double click" (`doubleClick`), "Off" (`off`).

### Commands and state

- **COMPARE-100** (as in the table) — **Commands.** They act on the active comparison, or on the view of COMPARE-087 when
  it has the keyboard; without one they are disabled. Their keys hold only there.

  | Id | Arguments | Shortcut | Stage |
  |---|---|---|---|
  | `comparison.next-difference`, `comparison.previous-difference` | | F8, Shift+F8 | CMP-2 |
  | `comparison.go-to-difference` | `index`, from 0 | | CMP-2 |
  | `comparison.switch-side` | | Ctrl+\\, Ctrl+Tab | CMP-2 |
  | `comparison.read-again`, enabled while a text cannot be read | | | CMP-2 |
  | `comparison.set-view-mode` | `mode`, a value of COMPARE-090 | | CMP-3 |
  | `comparison.show-inline`, `comparison.show-side-by-side`, `comparison.show-left-only`, `comparison.show-right-only`: the rows of the menu | | the four of COMPARE-021 | CMP-3 |
  | `comparison.show-options`, which opens the menu of the gear | | | CMP-3 |
  | `comparison.toggle-ignore-trim-whitespace` | | Ctrl+\\, Ctrl+Space | CMP-3 |
  | `comparison.toggle-synchronized-views` | | Ctrl+\\, Ctrl+Down Arrow | CMP-3 |
  | `comparison.toggle-summary` | | Ctrl+\\, Ctrl+5 | CMP-3 |
  | `comparison.compare-files` | `leftPath`, `rightPath` | | CMP-3 |
  | `solution-explorer.compare-selected` | | | CMP-3 |
  | `solution-explorer.compare-with` | asks for the other file | | CMP-3 |
  | `git.compare-with-unmodified` | `path`, `section` | | CMP-2, `section` CMP-4 |
  | `git.compare-with-previous` | `path`, `commit`, `line` (COMPARE-089) | | CMP-4, `line` CMP-6 |
  | `git.compare-commits` | `commit`, `other-commit`: their ids | | CMP-4 |
  | `git.compare-branches` | `branch`: Base; `with`: Compare, the current branch when left out; `way` (COMPARE-074) | | CMP-4 |
  | `git.compare-with-current-branch` | `branch`: Base; `way` | | CMP-4 |
  | `git.choose-commit-file`, enabled while the active tab shows the details of a commit (GITHISTORY-050) | `path`, below the top folder | | CMP-4 |
  | `git.toggle-commit-folder`, enabled as that is: collapses or expands a folder of the files | `path`, below the top folder | | CMP-4 |
  | `git.choose-compared-file` | `path`, below the top folder | | CMP-4 |
  | `git.toggle-compared-folder`, for the tree only | `path`, below the top folder | | CMP-4 |
  | `git.toggle-changes-list-view`, that of the Git Changes window | | | CMP-4 |
  | `git.toggle-compared-filter`: shows or hides the filter box (COMPARE-078) | | | CMP-4 |
  | `git.set-compared-filter`, which shows the box when the text is not empty | `text` | | CMP-4 |
  | `git.sort-compared-files`, for the list only, that of the details of a commit too; sorted by it already, the order turns around | `column` (`name`, `path`) | | CMP-4 |
  | `git.switch-compared-branches`, enabled for two branches | | | CMP-4 |
  | `git.set-compared-way`, enabled for two branches with a commit in common | `way` | | CMP-4 |
  | `git.compare-newest-commits`, enabled after a branch has moved, or when both ends could not be read | | | CMP-4 |
  | `git.show-compared-commit` with `side` (`base` or `compare`): the details of that commit in their own tab | | | CMP-4 |
  | `git.compare-conflict` | `path`, `sides` (`currentAndIncoming`, `current`, `incoming`) | | CMP-4 |
  | `comparison.toggle-staging-controls` | | | CMP-5 |
  | `git.stage-difference`, `git.unstage-difference`, `git.undo-difference` | COMPARE-103 | | CMP-5 |
  | `git.peek-difference` | `path`, an open document; `line`, from 1 (COMPARE-087) | Alt+F8, in a text | CMP-5 |

  `git.choose-commit-file` and `git.choose-compared-file` take the path of a file as the states give it: in the quoted
  form of GITBASE-090 when it is not valid text. The commands for folders take the path that the tree shows (decision).
- **COMPARE-101** (CMP-2) — **State `comparison.active`**, a long state (LONGSTATE-001), null without a comparison. Its
  list is `differences`: for each its `index`, `kind` (`added`, `removed`, `changed`), the first line and the number of
  lines on each side, the texts of those lines, and the marked words as ranges in bytes of their line. Next to it:
  `differenceCount` and `firstDifference`; for each side its name, path, version (commit, `staged` or `workingTree`; the commit too where "(Index)" stands above it because nothing is staged),
  the version of its snapshot, whether it can be edited, its line endings and encoding; the numbers of added and removed
  lines and of those hidden by COMPARE-004; the mode and options (`ignoresTrimWhitespace`,
  `synchronizesViews`, and `isSummary` with COMPARE-055); `isComputing`; the message of COMPARE-061 to
  COMPARE-063; the current difference, the side with the keyboard, and each side's caret and selection. Of one
  difference at most 1,000 lines of each text are given, and no more once these have 1 MiB; it then says `isCutOff`
  beside the full number of lines (decision). While `isComputing` is true the differences are those from before the last
  change, and the versions of both snapshots are null, so that no command can name one of them (COMPARE-086; decision). A
  side whose text cannot be shown (COMPARE-062) has `withoutText` with the
  `reason`, `size` in bytes and `date` in seconds since 1970, null when not known; it is null for a side with a text.
  `message` is then what the upper line says. What is not known is null: the encoding of a version without a text, and
  `differenceCount` before the texts were compared. The version is named for programs and not as above the texts
  (decision): a commit by its short id alone, also when it is a first parent, and the sides of a conflict as `current`,
  `incoming` and `common`. One that is not there is "Does not exist".
  `actions` has the commands of COMPARE-080 to COMPARE-082 that are for
  this comparison, `fileActions` those that the upper line has for the whole file (COMPARE-020), `canRunFileActions` whether their buttons work now, `showsStagingControls` whether their buttons are shown, `showsOverviewMargin` whether the margin of COMPARE-092 is there, and `contextMenuStart` the rows of COMPARE-085
  (decision).
  The view of COMPARE-087 is told by the state of its document as `peekDifference`, null without one: the `line` it
  stands below, its height in `rows`, `hasKeyboard`, the `pane` as in PEEK-026, the `title`, `changes` as its upper line
  tells them, and `lineActions`, the texts of the buttons that name lines. While it has the keyboard, `comparison.active`
  is the comparison in it. For an agent that may not read the comparison (COMPARE-105) it is only `withheld`. Before
  each reading by an agent it is looked up where the files lie now, as for `comparison.active` (decision).
- **COMPARE-102** (CMP-4) — **State `comparison.files`**, a long state for the tab of COMPARE-073, null when the active
  tab is none: its list `files` with `path`, `oldPath` and `letter`; `fileCount` and `firstFile`; `kind` (`branches`,
  `commits`); both ends, `base` and `compare`, with `name` (null for a commit), `commit`, `author`, `date` and
  `message`; `way` (`sinceParted`, `direct`) and `mergeBase`; `chosenFile`; `isReading`, `problem`, in which an agent
  reads nothing that Git said (GITBASE-104); `hasMoved` (COMPARE-077); `stateNumber`, the same for parts that belong together. `comparison.active` tells the comparison of the
  chosen file as in a tab of its own, with the commit as the version of each side. How the files are shown
  (COMPARE-078) is told by `view` (`tree`, `list`), `sort` with `column` and `isAscending`, null for the tree, and
  `filter` with `text`, `isShown`, `isFiltering` and `shownCount`, null while the box is hidden and empty. `shownCount`
  is the number of files that the filter leaves, null without a text and while they are counted. `files` and
  `fileCount` are always those of all files, by path, as in GITCHANGES-092.
- **COMPARE-103** (CMP-5) — **The three commands for parts** take `path`, `index` of the difference, `leftVersion` and
  `rightVersion` as COMPARE-101 gave them, and, for lines only, `firstLine` and `lastLine` of the right text or
  `firstRemovedLine` and `lastRemovedLine` of the left one. Without arguments they take the difference with the caret.
  When the versions are no longer those, or the texts are being compared again, COMPARE-086 holds. The first line without the last one, or the last
  without the first, is refused: a single line is named twice (decision).
- **COMPARE-104** (CMP-2, CMP-5 for the last two rows) — **What an agent may do** (ADR 0006; decision):

  | Commands | For an agent |
  |---|---|
  | opening a comparison, moving in it, options; reading the states | harmless, within its folders (COMPARE-105) |
  | the commands of COMPARE-073 to COMPARE-077 | harmless; a file is shown for it only within its folders |
  | `window.move-comparison-divider` | harmless, within its folders |
  | `solution-explorer.compare-with`, which opens a file picker | user only; an agent uses `comparison.compare-files` |
  | `git.stage-difference`, `git.unstage-difference` | as `git.stage` and `git.unstage`, with GITBASE-101 and GITBASE-102 |
  | `git.undo-difference` | Discard Unsaved Work, although Undo brings it back: the history ends with the document. The answer that undoes needs it too (COMPARE-108) |

  Showing a comparison never looks at the disk, because the window would wait for it (AGENTS.md rule 24), so whatever
  opens one for an agent, such as `git.compare-with-unmodified`, first follows the paths of both sides in the background
  and refuses when a link leads one of them out of the agent's folders (decision).

  An agent may open the details of a commit whose first file is closed to it. The window shows the person the comparison
  of that file, as it does whoever opens the details, and the agent reads it as withheld (COMPARE-105). Nothing else is
  chosen in its place (decision).
- **COMPARE-105** (CMP-2) — **What an agent may read** (AGENTS.md rule 63; decision). Both files of a comparison must lie
  in the folders of its connection (MCPOPTIONS-059), and not in Git's own folder (GITBASE-098). A version from Git may be
  read when the path it had then lies there, also after a rename. When the user has opened a comparison with a side
  outside, the state gives the agent neither text, name nor path of that side, nor the differences, and says only that
  the comparison is not open to it (MCPOPTIONS-062). In detail (decisions):
  - Such a comparison is `{ "withheld": true }` in `comparison.active` and nothing else, not even `differenceCount`.
  - All other states follow the rules of an open document (MCPOPTIONS-059) for the text at the right. The tab of the
    comparison tells nothing beyond that and, when the earlier path is closed to the agent, neither that path nor the
    commit.
  - When only the earlier path is closed to it, an agent may still edit the text at the right: it is the document.
  - It copies nothing of a version whose path is closed to it, whoever selected that: a version from Git is no open
    document, at either side, and neither is the left one of two files. What is said of a file that cannot be compared
    names it only to an agent that may use it, also when a link in its path leads outside. What a command says of a file
    before anybody has looked where its path leads names it in the status bar to no agent; whoever runs the command gets
    it as the answer (decision, 2026-12-27).
  - Words that a person took from a closed earlier version to search for are withheld as MCPOPTIONS-054 says for closed
    folders.
  - `git.compare-with-unmodified` without a path takes the active document, with the same limits.
  - Where the two paths lead is looked up in the background anew before each reading of the state by an agent, because a
    link can lead elsewhere since. While that is not known, the comparison counts as closed to it. A reading that waits
    for the disk holds up neither another agent nor anything of the same agent but what it asked for later, ends with its
    connection, and is answered as a withheld one after ten seconds (MCPOPTIONS-059).
  - In a comparison that is closed to it, every command of the comparison answers an agent with the sentence of the
    closed place, that of a file outside its folders (MCPOPTIONS-059) or of Git's folder (GITBASE-098), before anything
    else is looked at. Otherwise "disabled right now" would tell whether there are differences. Menus and toolbars show
    these commands to the agent as disabled, always.
  - An agent that names a path which is closed to it gets the sentence of the closed place also when no comparison is
    open, or when the command cannot run for another reason (decision).
  - A command of an agent that acts on a comparison, in a tab or between the lines of a document, first looks up in the
    background where both paths lead now, and only then acts, whether or not the agent has read the state since a link was
    put in place. What is wrong with its arguments is said at once. When a path turns out to be closed, or another
    comparison is the active one by then, nothing changes and the status bar says why. A person's command looks up
    nothing and waits for nothing.
  - Such a command answers the agent with the number of an operation, not with "completed", because what comes of it is
    not known yet. The state `editor.agent-commands` has, of each agent, all that still run (at
    most a hundred, of which the oldest goes) and the last ten that are over, each with its `status` (`running`,
    `finished` or `failed`) and, when it failed, the sentence of the status bar as its `message`. An agent reads only its
    own, and a person those of every agent. The numbers are counted over all agents, so a gap can show an agent that
    something else ran, but never what or by whom (decision, 2026-12-27). The same holds for the commands of a text with notes beside its lines
    (GITLINK-041), for `git.undo-difference` (COMPARE-082) and for the commands that choose a file or collapse a folder
    among the files of a commit or of two commits (COMPARE-072, COMPARE-073) (decision). A choice before whose look has
    ended another file is chosen has failed (decision, 2026-12-27). When `comparison.next-difference` or
    `comparison.previous-difference` goes on to another file and finds none that is open to the agent, its operation has
    failed with "There is no other file to compare.", which does not say whether there are closed ones (decision,
    2026-12-27).
  - `git.peek-difference` and `comparison.compare-files` answer an agent the same way, because where the paths lead is
    looked up before anything opens. The operation has finished once the comparison is open. What follows from the names
    in the arguments alone is still said at once (decision). The other commands that open a comparison, or something with
    one in it, answer "completed": the state of what they opened says the rest.
  - `git.peek-difference` for a path behind a link that leads outside answers with the sentence of a file outside, also
    when no document has the file open and whether or not a file is there.
  - Searching in a comparison stays closed to agents for now, and so do the words that a person searched for there. An
    agent is told just that, with the same sentence whichever files are compared: not that there is no text, and not
    that a folder is closed. The same holds for a text with notes beside its lines (GITLINK-041).
  - In `comparison.files` a file of which one path is closed to the agent is `{ "withheld": true }` at its place in the
    list, and nothing else; it counts in `fileCount`. As `chosenFile` it is the same.
  - A filter (COMPARE-078) tells an agent nothing about a withheld file, or trying out texts would give its name away:
    `shownCount` counts for it only the files that are open to it. No answer of a command depends on whether the filter
    leaves a withheld file, and `git.toggle-compared-folder` knows a folder whether or not the filter leaves it.
  - Where the paths of the listed files lead counts as well as their names: one that leads outside through a link is
    withheld like any other closed file. The links are followed in the background; until that is known, the files are
    withheld. When an agent chooses a file and it turns out only then that it is closed, what the tab shows stays, and
    the refusal is told as a message.
  - The details of a commit name its changed files as the Git windows do (GITBASE-085), but give no text of a closed one.
  - The common version of a file in conflict counts by the path that Git keeps it under. When one side has moved the file
    there from a closed place, the agent may still read it: the file with the marks of the conflict, which is open to it,
    holds the same text.
  - A comparison of branches that an agent opens chooses the topmost file that it may read, or none.
    `git.choose-compared-file` refuses any other with the sentence of the closed place, whether or not the file is in
    the list.
  - `git.choose-commit-file` does the same for the files of a commit. Where the paths lead is looked up on the disk
    first; what is shown stays until then, and stays when the file is refused, which the status bar says. That holds for
    every path: only when it is open to the agent is it told that the commit does not have the file. The path that a file
    of the commit had before is refused at once, since `git.commit-files` names it as that.
  - `git.toggle-commit-folder` has the limits of `git.toggle-compared-folder`: a closed folder is refused with the same
    sentence whether or not the commit has it, also when only a link leads it outside. An agent may collapse and expand a
    folder that is open to it also when closed files are below it: that shows and changes nothing of them.
- **COMPARE-106** (CMP-4) — **Names of commits and branches** as arguments are looked up in the repository first, and what
  is not found, begins with "-" or has a line break or another control character, is refused, so that no argument is
  taken for an option of Git. Reading a version
  starts no program that the repository names, except as GITBASE-097 allows (decision). A branch is one of this
  repository or, when it has none of that name, one of the server; nothing else that Git can read as a commit counts. One
  of the server can also be named whole, such as `refs/remotes/origin/main`. The menus of branches do so, and the tab
  shows it as `origin/main` all the same, so a branch of this repository with that name is not taken for it. Two names of
  one branch are refused as one branch (decision, 2026-12-27). A
  commit is named by at least four digits of its id, never by an expression such as `HEAD~1`. That holds also when a
  branch is called like these digits (decision, 2026-12-27).
- **COMPARE-109** (CMP-2) — **Unsaved text without a tab of its own** (COMPARE-049; decision, 2026-12-30). A document with
  changes that only comparisons show is an open document in all but the tab, so that nothing of it gets lost:
  - **Saving.** Save and Save As in the comparison act on it. Save All, and saving before a build, before an operation of
    Git and before a command that needs the file on the disk, find it like any other.
  - **Closing.** Closing the last tab that shows it asks about it by the name of its file, whether that is one tab or one
    of several that close together. Cancel keeps everything, Don't Save gives the changes up. While another tab still
    shows it, a comparison or its own tab, closing one asks nothing, and the changes stay. Closing the solution, opening
    another one, unloading its project and exiting ask about it as about a document with a tab.
  - When a tab that shows it closes without a question, because the feature that the tab belongs to closes it, the
    document gets a tab of its own in its place.
  - **Recovering.** Copies for recovery are made of it. After a crash it comes back in a tab of its own with the unsaved
    text, and the comparison, when it comes back, shows the same document.
  - **From outside.** A change, deletion or renaming of its file, by another program or in Rustide, reaches it as one
    with a tab, and so do renaming a symbol and replacing in several files.
  - **Going to it.** Whatever opens its file, such as Go To Definition, gives it an ordinary tab with the same unsaved
    text and the same history. When that tab closes again while the comparison is open, it has none again.
  - The commands for tabs, such as pinning or closing a document by its path, refuse it, because it has no tab. It is not
    in the list of tabs nor in the Window menu.
  - **Automation.** In `shell.documents`, `isDirty` of the comparison is true, and its `unsavedDocument` is the path of the
    document that has to be saved, for `file.save` with `path`; null otherwise. `withoutTab` has the documents themselves,
    each with `path`, `title`, `isDirty`, `diskState` and `state`. What is closed to an agent stays closed there
    (MCPOPTIONS-054).
- **COMPARE-108** (CMP-5) — **The question before undoing** (operator, 2026-12-30; the texts are a decision). It comes from
  the button over the text, the menu, the view under a mark and every other place that runs `git.undo-difference`, and
  before Revert Selected Range (GITLINK-046). Its kind is `git.undo-difference`, with the answers `undo` and `cancel`.
  - The title is "Undo Change". The question names what is undone and the file: "This change to Cart.cs will be undone.",
    "The change to line 10 of Cart.cs will be undone." or "The change to lines 12-13 of Cart.cs will be undone." When
    Revert Selected Range takes several differences, it names the selected lines: "The changes in lines 3-40 of Cart.cs
    will be undone." The list has the file with its folder. The note says that Undo brings the text back while the
    document is open.
  - The buttons are "Undo Change", "Undo Line 10" or "Undo Lines 12-13", and "Cancel", which is the default button and
    what Esc gives, as in the question of GITCHANGES-062.
  - Nothing changes before the answer. When a text has changed by then, nothing is undone and the message of COMPARE-086
    says so; the question does not come again, which is the exception to GITBASE-063. When the comparison, or the document
    of Revert Selected Range, was closed meanwhile, a sentence of its own says that nothing was undone for that reason.
  - The answer is for the comparison that asked, also when another tab is active by then. A second `git.undo-difference`
    while a question is open is refused, as every command that asks is (QUESTION-037).
  - Ctrl+Z asks nothing, and neither do staging and unstaging.
  - An agent needs Discard Unsaved Work for the command and for the answer `undo` (GITBASE-087). The operation of its
    command has finished once the question is open; nothing is undone by then, and `shell.question` has the question.
    Where the paths lead is looked up before the question and again after the answer of an agent (COMPARE-105). When the
    agent's answer is refused then, because of a link or because the permission was switched off meanwhile, nothing is
    undone and the question opens again for the person as it was, whoever ran the command (GITBASE-085).
  - When MCP is switched off while the question of an agent is open, it stays for the person, who can answer it; no agent
    can.

### Speed

- **COMPARE-110** (CMP-1, CMP-2) — **Budgets** (AGENTS.md rule 46; decision), each for two texts of 100,000 lines with
  1,000 differences spread over them, in a release build. They go into `perf/budgets.toml`:

  | What | At most |
  |---|---|
  | working out all differences, by line and word | 300 ms |
  | from the command to both texts on the screen, once they are read | 100 ms |
  | from the end of an edit to the new differences on the screen | 350 ms |
  | typing in the right side, keystroke to painted frame, 99th percentile | 16 ms |
  | scrolling both sides together, dropped frames at 60 Hz | 0 |
  | going to the next difference, or changing the mode, to the painted frame | 50 ms |
  | undoing the last difference when every line ends otherwise (COMPARE-086), to the painted frame | 50 ms |
  | two texts of 100,000 lines without an equal line | 1,000 ms |
- **COMPARE-111** (CMP-2) — Only the rows on the screen are drawn and colored; nothing on the UI thread grows with the
  length of the texts or the number of differences (AGENTS.md rule 24; decision). A list of 10,000 changed files in
  COMPARE-073 opens as Git Changes does: read, sorted and made into a tree in the background, and drawn row by row.
  Filtering, sorting and counting them happen in the background too.
  - It holds for what is freed as well (decision): when a text gives way to another one or its tab closes, what was
    worked out for it, such as its colors and regions, is freed in the background, also for a document by itself. The next
    comparison in the preview tab (COMPARE-013) does not wait for the one before it to go.
  - A text that is read, from a file or as a version, is made ready for its editor where it is read, in the background
    (decision). When its tab opens, only what does not grow with the text is left to do.
  - Undoing the last difference can change the line break of every line (COMPARE-086). While that difference is on the
    screen, what the step changes is worked out in the background, when it is a thousand places or more; undoing puts it in
    place (decision). It is kept only until a text changes or the comparison is hidden. Whoever undoes the difference before
    that is done waits for it.
  - Of a line with very many changed words only the boxes in view are worked out for a frame, in one pass over the
    characters in view (decision).

## Measurements

Captures of the Dark theme at 100% display scaling, read pixel by pixel; "published" is a published screenshot of about
twice the size, whose lengths are halved.

| Item | Dark | Light (published) | How measured |
|---|---|---|---|
| Removed line, no words marked; ground of "-15" | #3C0000 | #FF9999 for the ground | capture for the ground; published for the line |
| Removed line with marked words | #2D0000 | #FFCCCC | published |
| Removed words, fill and border | #3C0000, #FF6666 | #FF9999, #FF6764 | published |
| Added line, no words marked; ground of "+142" | #265E4D | #D7E3BC | capture |
| Added line with marked words | #15352C | #EBF1DD | capture |
| Added words, fill and border | #265E4D, #76923C | #D7E3BC, #77974A | capture |
| Strip with the sign | 8 px wide; #265E4D and #3C0000 | #D7E3BC, #FF9999 | capture; published for the red one |
| Between the strip and the first column | 2 px, in the line's fill | not measured | capture |
| Sign | #DCDCDC | the text color | capture |
| Border of words | 2 px at 100 %, half of it outside the word; 1.8 px at 90 % | 2 px | capture |
| Slanted lines of filler rows | #413F41 on #1E1E1E, 1 px, every 10 px | #AAA4AF on #FFFFFF, every 10 px | published |
| Mark on the scroll bar, border | words' border at 50%: #526035 on #2E2E2E, 2 px above and below | the same way | capture; published for the red one |
| Mark on the scroll bar, fill | line's fill at 35%: #2A463D on #2E2E2E | the same way | capture; published for the red one |
| Mark for one line | 3 px high, border color only | — | capture |
| Overview margin | 68 px wide, #1E1E1E; at the right of the scroll bar | — | capture |
| Its columns | 16 px wide, 12 px apart and from the edges of the margin, 10 px from its top and bottom, #252925 | — | capture |
| Its marks | #FF6666 and #76923C, as wide as the column | — | capture |
| Its frame | 2 px, #424042, 5 px outside the columns at the sides, 1 px above and below the lines in view | — | capture |
| Upper line and names of the texts, together | 56 px high, #1F1F1F | #F7F9FE | capture |
| Grounds of the counts | 20 px high | 20 px | capture |
| View under a mark | upper line 30 px; blue line above it 1 px, #007ACC | — | capture |

The light values come from an older screenshot. #265E4D and #3C0000 are those of THEMEDARK-303; the changed words named
there, #256954, are the merge editor's.

## Edge cases

- **A very long line**: colored and compared by word up to the limit of COMPARE-003; scrolled sideways like any other.
- **Only upper and lower case differ**: a difference, with the word marked.
- **A line moved** to another place: removed there and added here; moves are not recognized.
- **Tabs against spaces** at the start of a line: equal while white space is ignored, and told (COMPARE-025).
- **A right text with unsaved edits against the last commit**: the unsaved text counts (GITLINK-013).
- **The same file in a comparison and in its own tab**: an edit in one shows in the other at once.
- **An undo in the document's own tab** changes the comparison as any edit does.
- **A solution is closed**: its comparisons close with its documents.
- **A file with conflict markers** against the last commit: the markers are added lines.

## Out of scope

- The merge editor (GITCONFLICT-040), which gets a spec of its own.
- One view with the changed lines of many files, which newer versions of the product have (documented).
- Comments on lines, reviews and pull requests of a hosting service.
- Comparing with the clipboard, comparing folders, and pictures as pictures.
- Starting a comparison from the command line of the desktop app.

## Open questions

1. Answered: "Ignore Trim Whitespace" ignores white space at both ends of a line (COMPARE-004).
   **Observed 2026-12-27:** confirmed, with a comparison with the unmodified version that had one line of each kind. It
   was on. On: a line with more spaces only at its start and one with spaces only at its end have no color, no sign and
   no mark in the scroll bar; a line with more spaces inside is a changed line, with the runs of spaces framed. The bar
   said "4 changes", -3 and +3 (one removed, one added, two changed lines), and nothing told that other lines differ
   (2026-12-27-09-25-11.png). Off: the two lines are changed lines too, with the spaces at the start framed on both
   sides, and those at the end framed at the right, where alone they are; "6 changes", -5 and +5, two more marks in each
   scroll bar (2026-12-27-09-25-14.png). It takes effect at once and the text does not move. The change marks of the
   ordinary editor leave the same two lines out (2026-12-27-09-24-12.png, seen with the option on only). The captures
   are kept in `plan/inspiration/observer-2026-12-27/`. Differs from COMPARE-004 only in that the product does not tell
   the number of hidden lines, which is a decision there.
2. What does the difference overview margin look like (COMPARE-092)? Please switch on Tools > Options > Text Editor >
   Advanced > "Show the difference overview margin" and capture the right edge of a side-by-side comparison with a
   removed, an added and a changed line.
   **Observed 2026-12-27** (100% scale, Dark theme; the option was off, and OK in the options applied it to the open
   comparison at once):
   - Off, there is nothing between the right scroll bar and the edge of the tab (2026-12-27-09-25-11.png). On, a margin
     68 px wide stands there, right of the right side's scroll bar, over the height of the text with the navigation bar
     and without the horizontal scroll bar; the right side gets narrower by it. The left side has none
     (2026-12-27-09-26-12.png).
   - It holds two columns, 16 px wide with 12 px between them, #252925 on the ground #1E1E1E: the left one stands for
     the left text, the right one for the right text. Each is the whole file from top to bottom, however long the view
     is.
   - Marks fill the width of their column: #FF6666 in the left one for removed lines, #76923C in the right one for added
     lines. A changed line has both, each at its own line's place, so they need not be level. An added line has a mark
     at the right only, a removed one at the left only. In a file of 61 lines a line was 12.8 px and its mark 14 px
     high. Lines hidden by "Ignore Trim Whitespace" have none.
   - The part in view is a frame around both columns, 2 px, #424042, with rounded corners and no fill. Its upper and
     lower edges have a step between the columns when the two sides show different lines.
   - The pointer stays an arrow and no tooltip came within about a second. A click scrolls both sides at once and leaves
     the caret where it is. The line clicked did not come to the middle but a little more than a quarter down the view
     (measured at two places) (2026-12-27-09-26-24.png). Dragging scrolls along while the button is held, by the same
     rule, up to the beginning of the file (2026-12-27-09-26-28.png).
   - "Inline Mode" has the same margin with both columns (2026-12-27-09-26-35.png). The one-sided modes were not looked
     at with it.
   - COMPARE-092: the place and the two colors are as documented. "On by default" could not be checked.
3. Does a comparison of two branches show what differs between both ends, or what one has changed since they parted?
   **Observed 2026-12-27:** what differs between both ends. The sample had `feature/harvest` and `main`, parted by one
   commit each: each added a file of its own, and both changed the same line of a third. "Compare 'feature/harvest' with
   'main'..." in the context menu of the branch that is not checked out listed all three files: the common one with M,
   the file that only `feature/harvest` has with D and struck through, the one that only `main` has with A. The common
   file was compared with the other branch's text, not with the text from before they parted (2026-12-27-09-28-13.png).
   - Direction and words: the chosen branch is Base, the current one Compare; the title is "Comparing Branches -
     feature/harvest with main"; at the right "Base:" and "Compare:" with name, short id, message, author and date, then
     "Changes (3)" and the tree, with the topmost file shown. In the one-sided mode that was on, the title above the
     text names the Compare commit's id.
   - "Switch Branches" swaps the two at once: Base and Compare change places, A becomes D and D becomes A, and the
     comparison is made anew. The title keeps the old order (2026-12-27-09-28-18.png).
   - No switch between the two ways was seen, neither in the part at the right nor in the bar above the text. The menu
     "..." beside "Changes" was cut off in the capture and not read.
   - It opened as a window floating over the main window, 1427 × 831 px, not as a tab among the documents. That may be a
     place remembered from an earlier use on this computer.
   - Differs from COMPARE-074: there, branches are compared from where they parted at first, and the way is a choice.
     The product has only what is called "Direct comparison" there. COMPARE-073 is confirmed, also what "Switch
     Branches" does, but for the title, which has "Comparing Branches - " before the names.
4. What does the product ask before it undoes a difference, and which tabs are there afterwards (COMPARE-108)?
   **Observed 2026-12-30** (Visual Studio 2022, main window of 1920 × 1040 px at 100% display scale, dark theme; a file
   with two differences, opened from Git Changes by a double click; captures in
   `plan/inspiration/observer-2026-12-30-afternoon/`):
   - **The question** is a themed box of 350 × 139 px in the middle of the window, titled "Undo change", with one short
     sentence that asks whether this change shall be undone. It names neither the file nor the lines, and it is the same
     for a single line. The buttons are "Yes" and "No"; No is the default. There is no box for not asking again, and the
     question came each time (2026-12-30-15-06-57.png, 2026-12-30-15-07-29.png).
   - **Esc** changes nothing: text, tabs and pointer are as before, with the preview tab still a preview
     (2026-12-30-15-07-04.png). The key Y answers Yes.
   - **The button** without the caret in the difference takes all of it; its tooltip says so in two short sentences, and
     how to take single lines (2026-12-30-15-06-54.png). With the caret in the difference of one line its neighbor is
     "Stage Line".
   - **Tabs after Yes:** the comparison was a preview at the right end of the tabs. It became an ordinary tab at the
     left, behind the pinned one, still a comparison, with "*" behind its title. No tab of the file itself was opened
     (2026-12-30-15-07-11.png).
   - **Nothing is saved:** the file on the disk is unchanged, Git Changes still lists it, also after the last difference
     is gone. Then the comparison stays open with "0 changes" (2026-12-30-15-07-32.png).
   - **Ctrl+Z** in the comparison brings the difference back, and the "*" goes. The tab stays an ordinary one
     (2026-12-30-15-07-13.png).
   Differs from COMPARE-108: the product's question is shorter, with "Yes" and "No", and names neither file nor lines
   nor Undo.
