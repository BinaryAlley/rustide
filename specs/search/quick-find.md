# Quick Find and Quick Replace

Observed in: not yet; the look waits for captures of the operator (open question 1)
Sources: https://learn.microsoft.com/en-us/visualstudio/ide/finding-and-replacing-text?view=vs-2022;
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio?view=vs-2022;
https://learn.microsoft.com/en-us/visualstudio/ide/using-regular-expressions-in-visual-studio?view=vs-2022
(all read on 2026-12-19)

## Summary

A small box in the upper right corner of the editor finds text in the open document while the user types it, marks every
match, and replaces matches one by one or all at once. Searching many files is
[find-in-files.md](find-in-files.md).

Requirements are marked **observed**, **public documentation**, **inferred** or **decision** (Rustide's own choice).

## Stages

| Stage | Name | What the user can do after it |
|---|---|---|
| 1 | Find | search the document, see all matches, go from one to the next |
| 2 | Replace | replace one match or all, and take it back |
| 3 | More places | limit to the selection, all open documents, the Output window, incremental search |

## Requirements

### The box

- **QUICKFIND-001** (stage 1; Replace stage 2) — **Edit > Find and Replace > Quick Find** and Ctrl+F open the box in the
  upper right corner of the active editor; **Quick Replace** and Ctrl+H open it with a second row for the new text
  (public documentation). A button in front of the search text switches between both forms (public documentation). It
  lies over the text, which does not move (decision).
- **QUICKFIND-002** (stage 1) — **Controls** (public documentation, where named; the rest inferred): the search text with a
  list of earlier ones, Find Next with a list of Find Previous, Find Next and Find All, Close; below them Match case
  (Alt+C), Match whole word (Alt+W), Use regular expressions (Alt+E, public documentation) and where to search. With
  Replace: the new text with a list of earlier ones, Replace Next (Alt+R) and Replace All (Alt+A).
- **QUICKFIND-003** (stage 1) — **Opening.** The search text is the selected text if it is in one line, or else the word at
  the caret, or else the last text; it is selected, so that typing replaces it, and the focus is in the box
  (FINDFILES-005; inferred). Ctrl+F while the box is open does the same again. The setting
  `find.fill-from-editor` ("Automatically populate Find What with text from the editor", on) switches the filling off.
- **QUICKFIND-004** (stage 1) — **Esc** in the box or in the editor closes it and puts the focus into the editor, with the
  match that the view went to selected, also if Find Next was never used (decision). If nothing was found, caret and scroll
  position are again where they were when the box was opened. The marks go away with it. Each press does one thing: it
  closes an open list or menu or the completion list, then the box, then it leaves one caret (EDITOR-102), then no
  selection (EDITOR-058) (decision). In the zoom box Esc belongs to that.
- **QUICKFIND-005** (stage 1) — Text and options are shared with Find in Files and kept for the next time, also over a
  restart (decision; FINDFILES-007). Since no feature may need another, they are kept in a place that both share. A text
  joins the earlier ones when it is used (Find Next, Find Previous, Find All, Ctrl+F3) or when the box closes, not with
  every letter (decision).
- **QUICKFIND-006** (stage 1) — Each editor has a box of its own, and it stays open when the user goes to another document
  and back (inferred). Each keeps its own text and place while it is open; the options are the same in all of them. One
  that is opened later begins with the last text. The box closes with its document and does not come back after a
  restart. Without an open document the commands are disabled; from a tool window that has no Ctrl+F of its own, Ctrl+F
  opens the box of the active document (decision).
- **QUICKFIND-008** (stage 1) — **Keys.** While the focus is in the box, Alt+C, Alt+W, Alt+E, Alt+R and Alt+A belong to it
  and not to the menu bar (MENUBAR-003). Ctrl+Z undoes what was typed in the box (UNDOREDO-012). All other shortcuts
  work as everywhere (decision).
- **QUICKFIND-007** (stage 1) — **The box never hides what was found**: if a match lies under it, the view scrolls so that
  the match can be seen (decision).

### Finding

- **QUICKFIND-010** (stage 1) — **While the user types**, every match in the document is marked at once (public
  documentation), and the view goes to the first one at or after the place where the caret was when the box was opened
  (inferred). Deleting letters goes back accordingly. The caret itself moves only with Find Next, Find Previous or Esc
  (decision).
- **QUICKFIND-011** (stage 1) — **Find Next** (F3, Enter in the box) and **Find Previous** (Shift+F3, Shift+Enter in the box)
  select the next or previous match and scroll it into view (public documentation for the commands and F3; Enter
  inferred). Right after typing, Find Next selects the match that the view already shows. They begin again at the other
  end, and the status bar says each time "The search began again at the start of the document." or "... at the end of the
  document."; a single match that is selected already stays selected. They also work while the box is closed, with the
  last text (inferred), and from a tool window, where the focus stays; F8 belongs to the lists (FINDFILES-035). They are
  jumps of the navigation history if the match is far enough away (NAVHIST-020); typing in the box is none (decision).
- **QUICKFIND-012** (stage 1) — **Find Next Selected** (Ctrl+F3) and **Find Previous Selected** (Ctrl+Shift+F3) search for the
  selected text or the word at the caret, without opening the box (public documentation for the commands). It goes by
  the options, but never takes the text for an expression. An open box then shows the text (decision).
- **QUICKFIND-013** (stage 1) — **How many**: the box shows which match is selected and how many there are, such as
  "3 of 17", or "17 matches" while none is exactly the selection, and "..." until the whole text has been searched
  (decision). Nothing found gives the text box the look of a wrong field; after a command the status bar says it too.
- **QUICKFIND-014** (stage 1) — **Marks** show behind the text and as small marks in the vertical scroll bar (decision for
  the scroll bar). They follow every edit. A collapsed region with a match is opened only when the user goes to that
  match with Find Next, Find Previous or Esc, and stays open then; while the user types, the view goes to its first line
  (decision).
- **QUICKFIND-015** (stage 1) — **Expressions**: the same syntax and the same look of a wrong one as in Find in Files
  (FINDFILES-015, FINDFILES-017). One mechanism finds for both (AGENTS.md rule 58). The button "(a)+" of FINDFILES-016 is
  here too (stage 2).
- **QUICKFIND-016** (stage 1) — **Speed** (AGENTS.md rules 24 and 46): typing in the box and in the editor never waits for the
  search. What is on screen is marked first, the rest in the background; in a 100,000-line file too. A result for an
  older text is mapped or dropped (rule 25). The engine has a guaranteed run time, so there is no time limit; another text and closing the box stop a
  search. Find Next before the search is done goes to the right match as soon as it is known.
- **QUICKFIND-017** (stage 1) — **Find All** lists the matches of the document in the results window of Find in Files, with
  "Current document" as the place (inferred). Without that feature the button is disabled.
- **QUICKFIND-018** (stage 1) — **When the text changes** while the box is open, by typing, Undo, an agent or a file that is
  loaded again, the marks move with the edit at once, the search runs again in the background, and neither the view nor
  the caret moves. The place where the search began moves with the edit, and a click or a caret movement in the editor
  makes the new caret that place (decision).
- **QUICKFIND-019** (stage 1) — **What counts** is as in Find in Files: matches do not overlap and are counted from the
  start of the document, words are letters, digits and "_", `^` and `$` are the ends of lines. With several carets the
  main one is where the search begins; Find Next leaves one selection, typing in the box leaves all carets (decision).

### Replacing

- **QUICKFIND-020** (stage 2) — **Replace Next** (Alt+R, Enter in the box for the new text) replaces the selected match and
  selects the next one; if no match is selected, it only selects the next one (public documentation for the button;
  the rest inferred).
- **QUICKFIND-021** (stage 2) — **Replace All** (Alt+A) replaces every match in the place that is searched, as **one** step of
  Undo, and the status bar says how many (decision). The caret and the scroll position stay where they are as well as
  they can. Text that was put in is not searched again.
- **QUICKFIND-022** (stage 2) — `$1`, `${name}` and Preserve case work as in FINDFILES-056. The document stays unsaved. One
  that cannot be changed has the buttons disabled (decision).

### More places

- **QUICKFIND-030** (stage 3) — **Where to search**: Current Document, the default, Selection, Current Project's documents
  that are open, and All Open Documents (public documentation names the current file and all open documents). With
  several lines selected, opening the box chooses Selection and does not take the selected text as search text; the
  setting `find.limit-to-selection` ("Automatically limit search to selection", on) switches this off. The place stays
  marked while its text is edited (decision).
- **QUICKFIND-031** (stage 3) — **The Output window** has the same box with Ctrl+F, without replacing (OUTPUT-034; public
  documentation).
- **QUICKFIND-032** (stage 3) — **Incremental search** (Ctrl+I, backwards Ctrl+Shift+I, public documentation for the
  commands): letters typed then go into the search instead of the text; the same keys again go on to the next match;
  Backspace takes a letter back; Esc, Enter, an arrow key or a click ends it at the match (inferred). The status bar shows
  what is searched for.
- **QUICKFIND-033** (stage 3) — **Carets at matches** (Shift+Alt+. for the next, Shift+Alt+; for all, public
  documentation) use the same search as Find Next Selected.

### Settings and automation

- **QUICKFIND-040** (stage 1 to 3, with what they control) — The settings of Environment > Find and Replace
  (OPTENV-006): the two above; "Keep search results by default" belongs to FINDFILES-037; "Display informational
  messages" and "Display warning messages" switch the notes in the status bar about beginning again and about nothing
  found (decision).
- **QUICKFIND-041** — Every command works headless and through MCP (AGENTS.md rules 22, 61 and 62). The **state** names
  for each editor whether the box is open, the text, the options, the place, the number of matches and the selected one.
  Replacing in an open document is harmless for agents, since Undo takes it back (FINDFILES-063). An agent's search does
  not change the user's text and options (FINDFILES-064).
- **QUICKFIND-042** (stage 1) — **Commands and state** (decision): `edit.quick-find`; `quick-find.find-next`,
  `quick-find.find-previous`, `quick-find.find-next-selected`, `quick-find.find-previous-selected`, `quick-find.find-all`,
  `quick-find.close`; `quick-find.set-choice` (`choice`, `value`), for the user only. An agent gives Find Next a text and
  options of its own; that moves the selection, but not the user's box, text, options and marks. The state
  `quick-find.boxes` has one entry for each open document: `path`, `isOpen`, `text`, the options, `place`, `matchCount`
  (null while counting), `isCountComplete`, `selectedMatch` (from 1, or null) and `error`. The settings
  `find.fill-from-editor`, `find.show-informational-messages` (beginning again) and `find.show-warning-messages` (nothing
  found) are on at first, and agents may change them.

## Edge cases

- **An empty match**, as with `^` or `x*`: it counts, is marked as a thin line, and Find Next goes to the first match that
  begins after the caret, so it always gets past it.
- **Matches over several lines**: marked on each line; the box itself holds one line, where `\r?\n` stands for a line end.
- **Find Next while the text is being edited in another place by an agent**: it goes by the text as it is then.
- **100,000 matches and more**: all are counted as far as 1,000,000; after that the number reads "1,000,000+" (decision). Find Next and Find
  Previous reach the matches after those too.

## Open questions

1. Where exactly is the box, how big are its parts, which colors do the marks and the selected match have, and what do the
   lists and tooltips say? Wanted: captures of the box after Ctrl+F with several matches, after Ctrl+H, with the list
   of places open, with the list beside Find Next open, and with nothing found.
2. What becomes of the caret while the user types in the box, and where does Esc put it? Default: QUICKFIND-004 and
   QUICKFIND-010.
