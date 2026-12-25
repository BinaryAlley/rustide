# Quick Find and Quick Replace

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scaling (inferred from the
sizes)
Observer: agent session, 2026-12-19, from sixteen operator-provided captures, twelve of them of the
box, the others of Find in Files (not kept in the repository); the places, the current block, the selection, the zoom,
the tooltips, the Output window and incremental search also by an agent session, 2026-12-20, in the product (Visual Studio 2022, version not recorded) with our own sample files
Sources: https://learn.microsoft.com/en-us/visualstudio/ide/finding-and-replacing-text?view=vs-2022;
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio?view=vs-2022;
https://learn.microsoft.com/en-us/visualstudio/ide/using-regular-expressions-in-visual-studio?view=vs-2022;
for the current block, which these pages do not name, the page of an older version:
https://learn.microsoft.com/en-us/previous-versions/87a13zt0(v=vs.110)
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
| 3 | More places | limit to the selection or the current block, all open documents, the Output window, incremental search |

## Requirements

### The box

- **QUICKFIND-001** (stage 1; Replace stage 2) — **Edit > Find and Replace > Quick Find** and Ctrl+F open the box in the
  upper right corner of the active editor (observed); **Quick Replace** and Ctrl+H open it with a second row for the new
  text (observed for the row, public documentation for the command). A button in front of the search text (observed)
  switches between both forms (public documentation). It lies over the text, which does not move (observed).
  **Without a document** and without an output in use, Ctrl+F opens the window "Find and Replace" instead (operator,
  2026-12-20), and Ctrl+H its page for replacing (decision). An agent gets the answer that no document is open.
- **QUICKFIND-002** (stage 1) — **Controls**: the search text with a list of earlier ones, Find Next
  with a list of Find Previous, Find Next and Find All, Close; below them Match case (Alt+C), Match whole word (Alt+W),
  Use regular expressions (Alt+E) and where to search. With Replace: the new text with a list of earlier ones, Replace
  Next (Alt+R), Replace All (Alt+A) and Preserve case (Alt+V) (observed for all controls, and for the keys in their
  tooltips, 2026-12-20).
- **QUICKFIND-003** (stage 1) — **Opening.** The search text is the selected text if it is in one line, or else the word at
  the caret, or else the last text; it is selected, so that typing replaces it, and the focus is in the box
  (FINDFILES-005; inferred). Ctrl+F while the box is open does the same again. The setting
  `find.fill-from-editor` ("Automatically populate Find What with text from the editor", on) switches the filling off.
- **QUICKFIND-004** (stage 1) — **Esc** in the box or in the editor closes it and puts the focus into the editor, with the
  caret where it was (operator, 2026-12-19): typing in the box does not move it, and Esc does not either. The view goes
  back to the caret if it is out of view. After Find Next or Find Previous the caret is at the match they selected, and
  that stays selected (inferred). The marks go away with the box. Each press does one thing: it closes an open list or
  menu or the completion list, then the box, then it leaves one caret (EDITOR-102), then no selection (EDITOR-058)
  (decision). In the zoom box Esc belongs to that.
- **QUICKFIND-005** (stage 1) — Text and options are shared with Find in Files (observed) and kept for the next time,
  also over a restart (decision; FINDFILES-007). Since no feature may need another, they are kept in a place that both
  share. A text joins the earlier ones when it is used (Find Next, Find Previous, Find All, Ctrl+F3) or when the box
  closes, not with every letter (decision).
- **QUICKFIND-006** (stage 1) — Each editor has a box of its own, and it stays open when the user goes to another document
  and back (inferred). Each keeps its own text and place while it is open; the options are the same in all of them. One
  that is opened later begins with the last text, and Ctrl+F in an open one keeps its own text where the editor has no
  word at the caret (decision, 2026-12-20). The box closes with its document and does not come back after a restart.
  Without an open document the commands are disabled; from a tool window that has no Ctrl+F of its own, Ctrl+F opens the
  box of the active document (decision).
- **QUICKFIND-008** (stage 1) — **Keys.** While the focus is in the box, Alt+C, Alt+W, Alt+E, Alt+R, Alt+A and Alt+V belong to it
  and not to the menu bar (MENUBAR-003). Ctrl+Z undoes what was typed in the box (UNDOREDO-012). All other shortcuts
  work as everywhere (decision).
- **QUICKFIND-007** (stage 1) — **The box never hides what was found**: if a match lies under it, the view scrolls so that
  the match can be seen (decision).
- **QUICKFIND-050** (stage 1) — **Place and arrangement** (observed; sizes under "Measurements"). The box touches the
  navigation bar above it and the vertical scroll bar at its right, with a thin border at the left, right and bottom.
  From left to right the first row holds the button that switches to Replace, the search text, Find Next with its arrow,
  and Close. The second row begins under the search text: Match case, Match whole word, Use regular expressions, then
  where to search, whose arrow stands under the one of Find Next. Along the bottom edge runs a line in the accent color
  while the focus is in the box; without the focus the line is gone and the box keeps its height. While a search or a
  replacement that was started in the box runs, and it takes longer than a moment, only a part of that line has the accent
  color and goes from left to right and back until the end, with the focus or without it (operator, 2026-12-20).

  With Replace (stage 2) a row for the new text stands between the two: its box under the search text and as wide, then
  Replace Next and Replace All. The options move down, the box grows by that much, and everything else keeps its place.
  A fourth button, Preserve case, follows Use regular expressions; where to search begins further right and ends at the
  same place. The box for the new text shows "Replace..." while it is empty and without the focus.
- **QUICKFIND-051** (stage 1) — **Icons**, as metaphors to draw our own from (AGENTS.md rule 16; observed):

  | Control | What it shows |
  |---|---|
  | Switch to Replace | a chevron: down while the box has no row for Replace, up while it has one |
  | Search text, empty | a magnifier at the right end with its handle to the lower left, then a small arrow for the list |
  | Search text, with text | a small cross in the magnifier's place, then the same arrow |
  | Find Next | an arrow to the right, then a small arrow for the list |
  | Close | a cross, larger than the one in the search text |
  | Match case | a capital and a small letter A |
  | Match whole word | the letters "Abl" between a line above and a line below |
  | Use regular expressions | a small square at the bottom, an asterisk at its upper right |
  | Preserve case | the capital letters "AB" |
  | Replace Next | a bent arrow in the accent color, from a small letter at the upper right down to a letter on a filled square |
  | Replace All | the same with two letters each, and an edge behind the squares as of a second sheet |
  | In the menu of Find Next | the arrow to the right, an arrow to the left, a magnifier |

  An option that is on has a frame around its icon; the icon itself looks the same on and off.
- **QUICKFIND-052** (stages 1 to 3, with their controls) — **The open lists** (observed). They lie over the box and
  the text.
  - **Earlier texts** begin at the lower edge of the search text and at its left edge. The box of the search text is
    lighter while the list is open. Each text has one row. A thin line follows, then the dimmed heading "Search options"
    and the entry "Find In Files...". The list of the new text is the same with "Replace In Files..."; without an
    earlier text it begins with the heading.
  - **Find Next**: a menu that begins at the lower edge of the first row, with its left edge at the small arrow, and may
    reach beyond the editor. Its rows have an icon, a name and a shortcut: "Find Next" F3, "Find Previous" Shift+F3,
    "Find All" without one. After Find Previous the arrow of the button in the box points to the left (observed,
    2026-12-20), and a click on it goes to the previous match, until Find Next is used again (inferred).
  - **Where to search**: the list begins at the lower edge of its control; its width is in QUICKFIND-030. The present choice has a
    darker row. The control is lighter while the list is open, its arrow's part a little more than the rest.
- **QUICKFIND-056** (stage 1) — **The lists with the keyboard** (decision, 2026-12-19). Arrow down in the search text or the
  new text opens its list of earlier texts. In an open list the arrow keys go from row to row, Enter takes the row, and
  Esc closes the list. The state has `openList`: `earlier-texts`, `earlier-new-texts`, `find-next`, `places` or null.
- **QUICKFIND-057** (stage 1, with their controls) — **Tooltips** (observed, 2026-12-20). Only the first one is in our own words:

  | Control | Tooltip |
  |---|---|
  | Switch to Replace | Switch between finding and replacing |
  | Search text; new text | Search term; Replacement term |
  | Small arrow in either | Show Dropdown |
  | Cross in the search text | Clear search, and Stop search while a search runs |
  | Find Next; Close | Find Next (F3); Close |
  | Match case; Match whole word | Match case (Alt+C); Match whole word (Alt+W) |
  | Use regular expressions; Preserve case | Use Regular Expressions (Alt+E); Preserve case (Alt+V) |
  | Replace Next; Replace All | Replace next (Alt+R); Replace all (Alt+A) |
  | "(a)+" | Insert an expression (decision, 2026-12-20) |
  | Where to search | the label of the place, such as "Current document" |

  The small arrow at Find Next and the grip have none. After Find Previous the button says "Find Previous (Shift+F3)"
  (decision, 2026-12-20).
- **QUICKFIND-053** (stage 1) — **The cross in the search text** shows while there is a text. It empties the box, takes the
  marks away and leaves the focus in the box (the cross observed, the rest decision).
- **QUICKFIND-054** (stage 1) — **The grip** in the lower left corner makes the box wider or narrower while it is dragged
  to the left or right; the texts and where to search take the room. It is never narrower than at first and never wider
  than the text area. The width holds for all boxes and is kept for the next time (the grip observed, the rest
  decision).
- **QUICKFIND-055** (stage 1; "Replace In Files..." stage 2) — **"Find In Files..." and "Replace In Files..."** at the end of
  the lists of earlier texts open Find in Files on that page with the same text and options (observed). Without that
  feature they are not there.

### Finding

- **QUICKFIND-010** (stage 1) — **While the user types**, every match in the document is marked at once (public
  documentation), and the view goes to the first one at or after the place where the caret was when the box was opened
  (inferred). Deleting letters goes back accordingly. The caret itself moves only with Find Next and Find Previous
  (decision; operator for Esc). When the box was filled from the editor, that place is the start of the word or of the selected text. If there is no match after it, the view
  goes to the first one in the document, without a message (decision).
- **QUICKFIND-011** (stage 1) — **Find Next** (F3, Enter in the box) and **Find Previous** (Shift+F3, Shift+Enter in the box)
  select the next or previous match and scroll it into view (public documentation for the commands and F3; Enter
  inferred). Right after typing, Find Next selects the match that the view already shows. If exactly
  that match is selected already, as after Ctrl+F with a selected word, it goes on to the next one. They begin again at the other
  end, and the status bar says each time "The search began again at the start of the document." or "... at the end of the
  document."; a single match that is selected already stays selected. They also work while the box is closed, with the
  last text (inferred), and from a tool window, where the focus stays; F8 belongs to the lists (FINDFILES-035). They are
  jumps of the navigation history if the match is far enough away (NAVHIST-020); typing in the box is none (decision).
- **QUICKFIND-012** (stage 1) — **Find Next Selected** (Ctrl+F3) and **Find Previous Selected** (Ctrl+Shift+F3) search for the
  selected text or the word at the caret, without opening the box (public documentation for the commands). It goes by
  the options, but never takes the text for an expression. An open box then shows the text (decision).
- **QUICKFIND-013** (stage 1) — **How many**: the status bar shows which match is selected and how many there are, such
  as "3 of 17", or "17 matches" while none is exactly the selection, and "..." until the whole text has been searched
  (decision; the product shows no number, observed). It stands there and not in the box, where it took the room of a
  longer search text (operator, 2026-12-20). When nothing is found in the current document, the current block or the
  selection, the search text has a red border, already while the user types (observed, 2026-12-20), and "No matches"
  stands in the place of the number, also after a command (decision; the product shows a message
  box as well, observed). With a wider place the border never gets red, also after a step that found nothing (observed,
  2026-12-20). The selection in the editor stays as it was (observed).
  The number is that of the document in front, so there is none while that has no open box; after the box of a tool
  window such as Output was used it is that one's, until a document comes to the front (decision, 2026-12-20). A message that a
  step has, such as that the search began again, stands behind it. A wrong expression has the same red border (observed);
  it differs by its tooltip on the search text, which is the reason why it is wrong, and by having no "No matches"
  (decision).
- **QUICKFIND-014** (stage 1) — **Marks** show behind the text and as small marks in the vertical scroll bar (observed).
  They follow every edit. A collapsed region with a match is opened only when the user goes to that match with Find Next
  or Find Previous, and stays open then; while the user types, the view goes to its first line (decision).
- **QUICKFIND-015** (stage 1) — **Expressions**: the same syntax and the same look of a wrong one as in Find in Files
  (FINDFILES-015, FINDFILES-017). One mechanism finds for both (AGENTS.md rule 58). The button "(a)+" of FINDFILES-016 is
  here too (stage 2): it stands behind the options while expressions are on, opens the same list for the search text, and
  that for the new text while the focus is there (decision; the product's box has no such button, observed, 2026-12-20).
- **QUICKFIND-016** (stage 1) — **Speed** (AGENTS.md rules 24 and 46): typing in the box and in the editor never waits for the
  search. What is on screen is marked first, the rest in the background; in a 100,000-line file too. A result for an
  older text is mapped or dropped (rule 25). The engine has a guaranteed run time, so there is no time limit; another text and closing the box stop a
  search. Find Next before the search is done goes to the right match as soon as it is known.
- **QUICKFIND-017** (stage 1) — **Find All** lists the matches of the document in the results window of Find in Files
  (observed), with "Current document" as the place (observed, 2026-12-20). Without that feature
  the button is disabled.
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
- **QUICKFIND-023** (stage 2) — **The box with Replace** (decision, 2026-12-19). Ctrl+H always shows the form with Replace and
  Ctrl+F the one without, also while the box is open; both fill the search text and put the focus there (QUICKFIND-003).
  Tab goes from the search text to the new text and Shift+Tab back. Alt+R, Alt+A, Enter in the new text and the buttons
  leave the focus where it is. For the user the replacing needs the row for the new text to be there, so that nobody
  replaces with a text that they cannot see.
- **QUICKFIND-024** (stage 2) — **Replacing in detail** (decision, 2026-12-19):
  - **Replace Next** replaces the selection only if it is exactly a match of the present search. The next match is searched
    behind the new text; at the end it begins again as Find Next does. After the only match was replaced, the caret is
    behind the new text, nothing is selected, and no message says that nothing was found. Each press is one step of
    Undo, "Replace Next"; Replace All is one, "Replace All".
  - **Replace All** says "3 matches were replaced." or "1 match was replaced.", whatever the settings for messages are,
    since it changed the text. A caret outside of the matches stays at its text, the first line in view stays, regions
    stay collapsed, and it is no jump of the navigation history. Matches beyond the first 1,000,000 are replaced too.
  - It works in the background with the texts and options of the moment when it was started, so changing them or closing
    the box does not stop it; closing the document does. If the text is edited meanwhile, it is worked out again for the
    new text. It replaces everything or nothing. The limits are those of FINDFILES-057.
  - The place is also that of the moment when it was started, and moves with edits. While the block around the caret is not
    known yet, steps and replacements wait for it; if the box closes or gets another place before that, nothing is replaced.
    Replace Next is for the match that was selected then: if something else is selected before it is done, it leaves
    both. The status bar says when nothing was replaced for one of these reasons (decision, 2026-12-20).
  - A new text joins the earlier ones when it is used. An empty one works but is not listed. Earlier new texts and Preserve
    case are shared with Replace in Files under its settings (QUICKFIND-005).
- **QUICKFIND-025** (stage 2) — **Names** (decision): each entry of `quick-find.boxes` also has `isReplaceShown`, `newText` and
  `preserveCase`, which are choices of `quick-find.set-choice` too. `quick-find.replace-next` and `quick-find.replace-all`
  take what Find Next takes, with `newText` and `preserveCase`; `lastStep` then has `replacements` too, the number of that
  step. For agents they are harmless, answer "started", leave the user's box, texts and options alone, and are refused
  when `newText` is missing; an empty one is allowed. `edit.quick-replace` opens the box for them as in QUICKFIND-044.
  "Replace In Files..." is `quick-find.replace-in-files`, for the user only.

### More places

- **QUICKFIND-030** (stage 3; the list itself stage 1) — **Where to search**: "Current block (...)", "Selection",
  "Current document", "All open documents", "Current project" and "Entire solution", in this order (observed,
  2026-12-20). The block is there when there is one at the caret (QUICKFIND-038), Selection while something is selected,
  also within one line (observed, 2026-12-20). The list is as wide as its longest row and may reach beyond the editor
  (observed, 2026-12-20). Until stage 3 the other places are drawn as not implemented (AGENTS.md rule 30).
  - The place that was chosen last is there again when a box opens, in another document too. "Current block" means the one
    at the caret then. Where there is no block, and after a limited selection, it is Current document (observed,
    2026-12-20). After a restart it is Current document (decision, 2026-12-20).
  - With several lines selected, opening the box chooses Selection and does not take the selected text as search text
    (observed, 2026-12-20); the setting `find.limit-to-selection` ("Automatically limit search to selection", on)
    switches this off.
  - In the places that are wider than the document, Find Next, Find Previous, Find All and the replacing go through the
    files as in Find in Files, by its commands (FINDFILES-023, FINDFILES-050 to FINDFILES-059). Without that feature
    these places are not offered. Marks and number stay those of the document (decision).
- **QUICKFIND-031** (stage 3) — **The Output window** has the same box with Ctrl+F, without replacing (OUTPUT-034;
  observed, 2026-12-20).
- **QUICKFIND-032** (stage 3) — **Incremental search** (Ctrl+I, backwards Ctrl+Shift+I, public documentation for the
  commands): letters typed then go into the search instead of the text; the same keys again go on to the next match;
  Backspace takes a letter back; Esc, Enter, an arrow key or a click ends it (observed, 2026-12-20). A small form of the
  box shows what is searched for (QUICKFIND-037).
- **QUICKFIND-033** (stage 3) — **Carets at matches** (Shift+Alt+. for the next, Shift+Alt+; for all, public
  documentation) find what EDITOR-097 says, exactly and with the same capitals, whatever the options of the box are
  (decision, 2026-12-19).
- **QUICKFIND-034** (stage 3) — **Selection in detail** (observed, 2026-12-20, where nothing else is said):
  - Ctrl+F and Ctrl+H choose it by themselves when the selection goes over several lines, and for a rectangle; the search
    text stays the last one. With a selection in one line the place is Current document and the selected text is searched
    for. One whole line with its line break counts as one line: the text is the line with its indent, without the break.
    With several carets the place is Current document (decision).
  - It begins and ends exactly at the letters where the selection did, not at whole lines. It looks like the block of
    QUICKFIND-038. The selection lies over it until a match is selected; then the area stays.
  - Only matches that are wholly inside count, for the marks, the number, the steps and where they begin again. `^` and `$`
    stay the ends of lines (decision; marks and steps observed).
  - It ends, and the place is Current document, when the user clicks into the text, inside the area too. It also ends with
    Ctrl+F while a match is selected, as that is a selection in one line; the match is the search text then. Find Next and
    Find Previous do not end it.
  - Find Next right after opening goes to the first match inside and Find Previous to the last one, without the message
    about beginning again, whichever end of the selection has the caret. Moving the caret with the keys does not end it.
    Of a rectangle only its columns count, and the area is one rectangle for each line, as wide as the selected letters; a
    line that does not reach the columns has none (observed). `searchedRange` goes from its first letter to its last
    (decision, 2026-12-20).
  - Replace All stays inside, the area grows and shrinks with the new texts and stays, and one Undo takes everything back,
    with the area and the marks. When nothing is left of it, the place is Current document (decision).
  - Find All names "Selection" as the place, and Refresh searches the place where it has moved to.
  - Chosen from the list with several carets it is what the main one selects. Ctrl+F with nothing selected keeps a
    Selection that is being searched, and several selected lines choose it also in a box that is open with another place
    (decision, 2026-12-20).
  - Once the document is closed, Refresh of the results of a part of it is refused, as nobody knows any more where that is
    (decision, 2026-12-20; the same for a block).
  - In the state `place` is `selection`, and `searchedRange` is where it is; it is null for the places that are not a part
    of the document. Agents cannot choose it; they give Find in Files a text.
- **QUICKFIND-035** (stage 3) — **The wider places in detail** (decision, 2026-12-19):
  - They run the commands of Find in Files with the text and the options of the box, the default file types, and
    miscellaneous files. What the user has in the window Find and Replace stays as it is.
  - Current project and Entire solution are only offered while there is one.
  - When the next match is in another document, the box goes there: it closes in the document that it leaves, where the
    last match stays selected, and takes its text and its place along (observed, 2026-12-20), and also the row for the new
    text, the new text and Preserve case (decision). A box that is open there already takes over the text and the place.
  - The focus goes from the box to the box, whose text is selected then (observed, 2026-12-20), and from the text to the
    text. In a tool window it stays (QUICKFIND-011).
  - **The order** (observed, 2026-12-20, for All open documents): an open document is searched from its caret to its end
    and from its start back to the caret, so each match is visited once, and then the next document follows. The status
    bar says when the end of a document was passed. After the last one it says that there are no more matches in the
    documents that are searched, and the next step begins a new round in the document that is active then. The message
    about the end of a document comes only when the match is in that document too (decision, 2026-12-20).
  - **What belongs to one round** (decision, 2026-12-20): another text, option, place or direction begins a new round, and so
    does a caret that is no longer at the match to which the last step went, also one without a selection at the end of that
    match. When the text is edited meanwhile, the place where the round began and that match move along with it. An edit in
    the match ends the round, but not text put right behind it, and so does closing its document without saving. Replace
    Next goes on with the round that is under way, and one that begins with it ends before the new text. The message that
    there are no more matches is an informational one (QUICKFIND-040).
  - The commands of Find in Files do this only when they are run with `goesInRounds`, also for agents. The step then ends
    with the status `roundEnded` in place of `notFound`. When the first step of a round finds nothing at all, its status is
    `notFound`.
  - A file that was closed opens in an ordinary tab, not in the preview tab (observed, 2026-12-20).
  - The number says "No matches in this document" as soon as this document has none, and "No matches" only after a step, Find
    All or Replace All found nothing anywhere, until the text, the options or the place change. Nothing is searched in
    other files while the user types.
  - A place that is gone, because the solution was closed or the document belongs to no project any more, becomes Current
    document. Choosing a place that is not offered is refused and changes nothing. Ctrl+F in an open box keeps a wider
    place (QUICKFIND-006).
  - Find All and Replace All of the box never append to results, whatever Append Results in the window says.
  - Each entry of `quick-find.boxes` has `numberText`, the number for the status bar, such as "3 of 17", or null when it
    shows none.
  - Closing the box stops a step that runs. F3 without a box searches the current document.
  - Agents use Find in Files.
- **QUICKFIND-036** (stage 3) — **The Output window in detail** (decision, 2026-12-19, where nothing else is said):
  - The box lies over the output that is shown, in its upper right corner, and looks as in the editor, with the same
    controls (observed, 2026-12-20). Marks of matches have a fill of their own there (see "Measurements").
    The selected match differs from the measured color on purpose, because the gray text was hard to read on it: the plain
    and the gray text of the output have a contrast of at least 4.5 to 1 to its mark, the lines in other colors at least
    3 to 1, and the mark still differs clearly from the other
    matches, from the block that is searched and from the background (operator, 2026-12-20).
  - **The places** are "Current block (Current Paragraph)", "Selection" while there is one, "Current window", and then All
    open documents, Current project and Entire solution. The box begins with "Current window", the whole output that is
    shown (observed, 2026-12-20).
  - With a wider place the steps go to the documents, and the box moves along as between two of them (decision,
    2026-12-20).
  - **Find All** lists the matches of the output in the results window, without a file and without group rows. The line
    that repeats the search names "Current document" (observed, 2026-12-20).
  - **Replacing**: Ctrl+H and the button that switches to Replace show the second row, but its box for the new text is
    disabled (observed, 2026-12-20). Replace Next and Replace All are disabled too (decision).
  - While no output is chosen, Ctrl+F in the window opens the box of the active document (observed, 2026-12-20).
  - Going to a match ends following the last line. New lines are searched, removed ones are dropped, and showing another
    output searches that.
  - There is one box for the window. It stays open with its text when another output is shown.
  - Following also ends when typing in the box brings the view to a match; without a match it goes on. The search begins at
    the caret, which is at the end while the output follows it: Find Next begins again at the start and says so, and Find
    Previous goes to the latest match.
  - F3 goes by where the focus is, which is the active document when it is in neither of them (QUICKFIND-011), and Esc gives
    it back to the output. The steps of agents always go through the active document.
  - The entry in the state has `output`, the name of the output, instead of `path`. It is there while an output is shown;
    its `places` are as everywhere, and "Current window" is `current-window`. When the output is withheld from an agent
    (OUTPUT-063), the entry has only `output` and `withheld`, and neither the status bar, nor the navigation history, nor
    the results of Find All tell that agent what was found in it or how much.
  - The text of the output offers the same as that of the editor, so that one box serves both (AGENTS.md rule 58).
- **QUICKFIND-037** (stage 3) — **Incremental search in detail** (observed, 2026-12-20, where nothing else is said):
  - **The box shows it**: the keys open the box of Quick Find with its first row only, empty, with the hint "Find..." and
    without the line in the accent color, since the focus stays in the text. The letters typed appear in it. When the
    text is not found, its border is red, and also while there is no text yet. The status bar does not show the
    text. When the search ends, the box closes.
  - Each letter selects the first match from where the search began, and all other matches are marked as by the box. When
    there is none, the letter stays in the text and the last match stays selected. Backspace takes the last letter back and
    searches again from where the search began, also after steps from match to match. Without a text it does nothing.
  - It goes by none of the options: capitals never matter, parts of words are found, and every letter stands for itself.
    The product switches all three off for the box as well; Rustide leaves them as they are (decision).
  - Forwards it begins at the caret or at the end of the selection, backwards at the caret or at the start of the
    selection. Backwards, a letter selects the last match that ends at or before that place.
  - A letter also finds what is on the other side of that place. The status bar says each time that the end of the document
    was passed.
  - The same keys go to the next match, the other ones to the previous one. Without a text either of them takes the last
    text and searches in the direction in which the search began. The last text is that of a search that was ended with
    Enter, not one that was ended with Esc.
  - **Enter** ends it, puts no line break into the text and leaves the match selected. **Esc** ends it with the caret at
    the end of the match and nothing selected. **An arrow key** ends it and moves the caret from the end of the match, with
    Shift it extends the selection. **A click** ends it and puts the caret there. Every other command ends it and does
    what it does (decision).
  - If the box is open and the focus is in the text, the box becomes the small form and is closed at the end. While the
    focus is in the box, the keys do nothing. They work in the Output window too.
  - The small form keeps the arrow of the earlier texts; its cross, which ends the search and leaves the match selected,
    as every command does; and the switch in front, which opens Quick Replace (decision, 2026-12-20).
  - The focus going to another tool window does not end it, and what is typed there goes there. Back in the text, typing
    goes on with it, also when a command leads back that does nothing else: Esc in the tool window (DOCK-059) or a click on
    the tab of the same document (decision, 2026-12-20).
  - Enter while the match of the last letter is not known yet, as in a very large file, ends it too and leaves the caret
    and the selection as they are, so that nothing is selected later under what the user types next (decision,
    2026-12-20).
  - The mouse pointer over the text changes while it runs: a pair of binoculars with a small green arrow, which points down
    for forwards and up for backwards. What Rustide shows is open question 8.
  - When somebody else edits the text meanwhile, or it is loaded again, the search goes on in the new text
    (QUICKFIND-018; decision). Of several carets the main one stays (decision).
  - The text joins the earlier ones at the end (decision).
  - The commands are `edit.incremental-search` and `edit.reverse-incremental-search`, for the user only. The state
    `quick-find.incremental-search` is `{ path, text, isBackwards, isFound }`, or null (decision).
- **QUICKFIND-038** (stage 3) — **Current block** is a place that limits the search to the block around the caret.
  - More about the label (decision, 2026-12-20): of several variables in one declaration the first name counts, default
    values and modifiers of parameters are left out, and type parameters and the name of an explicit interface are shown.
    Undo and Redo do not count as moving the caret, so the block stays. While the block is not known yet, as right after
    opening a large file, the steps wait for it, and Find All is refused.
  - **In the list** it is the first row, before "Selection" and "Current document" (observed, 2026-12-20).
  - **Which block** (observed, 2026-12-20): the innermost declaration around the caret, also without a body: a method,
    constructor, finalizer, operator, property, indexer, event, field, enum member, delegate, class, struct, record,
    interface, enum or namespace. The accessors of a property belong to the property; a local function, a lambda and inner
    braces belong to their member. Outside of every declaration, as among the `using` lines, there is none.
  - **Where it begins and ends** (observed, 2026-12-20): at the first letter of the declaration with its attributes, and
    directly behind its last character. Comments above it do not belong to it, plain ones and documentation alike. With the
    caret directly before the first letter it is the member; with the caret in the indent in front of it, in a comment
    above it or directly behind its closing brace it is the next outer block, so for a member its type and for a type its
    namespace.
  - Behind the last character of a member without braces, the `;`, it is the next outer block too. A namespace that is
    declared for the whole file goes from the word `namespace` to the end of the last declaration in it; with the caret
    between two types it is the block, and behind the last one there is none, also in a comment. With Current block as the
    place, Ctrl+F on a match or another selection in one line keeps it and takes the selected text as the search text
    (observed, 2026-12-20).
  - **In a file without such a structure**, as a text file, it is the paragraph, the lines up to the next empty line, with
    the label "Current block (Current Paragraph)". On an empty line there is none (observed, 2026-12-20). It ends with
    its last letter, without the line break, and a line with nothing but spaces counts as empty (decision, 2026-12-20).
  - **Label** (observed, 2026-12-20): "Current block (...)" with the type of the result, the names of the types around it
    without the namespace, the name, and the parameters with types and names:
    "void Cart.Add(string name, int amount)", "Cart.Cart(int item)", "Cart.~Cart()", "int Cart.Total",
    "string Cart.this[int index]", "Cart Cart.+(Cart left, int right)", "int Cart.Line.Price()" for a type inside a type,
    "Cart", "Cart.Line", "Person(string item, int Age)" for a record with parameters, "void Handler(int item)" for a
    delegate, and "Shop" for a namespace. An enum member shows only "?" in the brackets; Rustide shows its name there, as
    in "Color.Red" (decision, 2026-12-20). The list shows the whole label;
    in the box it is cut off at the end of the control, in the middle of a letter and without dots.
  - **While its text is edited** (observed, 2026-12-20) it keeps to the text: what is typed inside belongs to it, what is
    typed directly before or behind it does not. When all of it is deleted, nothing is marked and the label stays until the
    next step or Ctrl+F, which take the block at the caret.
  - **The area**: every line has a rectangle of its own with a fill and a thin border on all four sides, so that two
    borders lie between two lines (observed). The first line begins at the first letter of the declaration; the others
    begin at column 1, so the indent belongs to them. Each ends one letter's width behind its text, the place of the
    line break, so that an empty line has a rectangle one letter wide at column 1; the last one ends directly behind the
    brace. The right side is therefore stepped and never reaches the end of the view. In a class the declarations of its
    members begin at column 1 too (observed). The margin with the line numbers, the margin for icons, the lines for
    collapsing and the row with the number of references above the declaration stay as they are (observed).
  - **Above and below it**: the dashed structure lines, the marks of matches and the selected match are drawn over the
    area and its borders; letters keep their colors. The frame of the current line, which shows while the focus is in
    the editor, lies below the area: it is weak inside and as always to the right of it. The text outside looks as
    always, it is not dimmed (observed).
  - **What is found**: matches are marked inside the area only, also in the scroll bar (two marks observed, both inside;
    that the text occurs outside too is inferred). The area has no mark of its own in the scroll bar (observed).
  - **In Rustide** (decision, 2026-12-19):
    - The structure is the one that the frontend has itself, so the block is there without the language host.
    - **It follows the caret** (operator, 2026-12-20: the product keeps the block that was chosen, so that another method
      needs Esc and Ctrl+F again, "more like a bug"). When the user puts the caret into another member, or between the
      members of a type, that is the block from then on, with its label, its area, its marks and its number, without
      opening the box anew. Where there is no block, as outside of every declaration, the last one stays. The steps from match to
      match and the replacing stay inside the block and do not change it.
    - Find All shows the label as the place, and Refresh searches where the block has moved to.
    - In the state `place` is `current-block`, with `searchedRange`; the entry in `places` has the whole label. Agents
      cannot choose it.

- **QUICKFIND-039** (stage 3) — **The box has the zoom of the editor** (operator and observed at 50%, 100% and 200%, 2026-12-20): its
  size, its letters, its icons and its lists grow and shrink with the zoom of the text that it lies over, also while it is
  open. The width of the setting `find.box-width` is that at 100%, and dragging the grip gives the width at 100% too, so
  that each editor shows it by its own zoom. It still never leaves the editor (QUICKFIND-054). Tooltips of the
  box and the menu of Find Next have the zoom too (observed, 2026-12-20).

### Settings and automation

- **QUICKFIND-040** (stage 1 to 3, with what they control) — The settings of Environment > Find and Replace
  (OPTENV-006): the two above; "Keep search results by default" belongs to FINDFILES-037; "Display informational
  messages" and "Display warning messages" switch the notes in the status bar about beginning again and about nothing
  found (decision). "Keep search results by default" shows the setting `find-in-files.keep-results-by-default`, which
  agents may change too; without Find in Files it is red (decision, 2026-12-20).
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
- **QUICKFIND-043** (stage 1) — **More names** (decision): the width of the box is the setting `find.box-width`
  (QUICKFIND-054), which agents may change; "Find In Files..." is the command `quick-find.find-in-files` (QUICKFIND-055), for
  the user only. The state also has `places`, each with its name and whether it is implemented (QUICKFIND-030), and
  `width`.
- **QUICKFIND-044** (stage 1) — **For agents** (decision). `edit.quick-find` opens the box for an agent with the last text:
  it is not filled from the editor, it does not take the focus, and a box that is open stays as it is. Finding runs in
  the background, so Find Next and Find Previous answer an agent with "started" and the number of the operation, as in
  Find in Files, and the state has `lastStep` for each document: `operation`, `status` (`running`, `found`, `not-found`)
  and `message`, which is `"text" was not found.` or null. If it is known already that there is nothing, the command may
  fail at once with the same sentence. It never says "completed" when nothing was found (AGENTS.md rule 30). The search
  text and the new text in the box are the user's: Cut, Paste, Delete, Undo and Redo there are refused to an agent, with
  the reason, and change nothing (decision, 2026-12-24). A search text that a person took from a file in a closed folder is
  withheld from agents, and so is what the search found there (MCPOPTIONS-054).

## Measurements

Sizes are screen pixels at 100%, measured on captures. Places inside the box count from its inner left or top edge.

| Item | Value | How measured |
|---|---|---|
| Box | 280 px wide with its borders of 1 px; inside 58 px high, the 4 px for the line of the focus included; below it a border of 1 px | pixel runs, the same on two captures |
| Box with Replace | the same width; inside 83 px high | pixel runs |
| Place | right border directly at the scroll bar, inside directly below the 2 px line under the navigation bar | pixel runs |
| Search text | 195 × 22 px, 22 px from the left, 4 px from the top, no border; text begins 6 px in | pixel runs |
| Caret in it | 1 × 16 px | pixel run |
| New text | 195 × 22 px with a border of 1 px, 4 px below the search text; the options 3 px below it | pixel runs |
| Replace Next, Replace All | glyphs 12 × 14 and 14 × 14 px, 9 px after the new text and 7 px apart | glyph extent |
| Switch to Replace | 21 × 21 px at the left edge, 4 px from the top; chevron 9 × 6 px | fill of the button on one capture, glyph extent |
| Magnifier | 13 × 13 px, 15 px from the right end of the search text | glyph extent |
| Cross in the search text | 8 × 8 px, 17 px from the right end | glyph extent |
| Arrows of the lists | 6 × 3 px; in the search text 3 px from its right end | glyph extent |
| Find Next | arrow 10 × 8 px, 8 px after the search text; its list's arrow 10 px further right | glyph extent |
| Close | cross 10 × 8 px, 7 px from the right | glyph extent |
| Options | 20 × 20 px, 24 px from one to the next, the first under the left edge of the search text, 4 px below it; frame of one that is on 2 px | pixel runs, the pitch from the glyphs |
| Where to search | 162 × 20 px, 70 px from the left edge of the search text: 149 px for the text, 1 px gap, 12 px for the arrow; with Preserve case it begins 22 px further right | pixel runs with the list open, text extent |
| Grip | six dots in a triangle, 7 × 7 px, in the lower left corner | glyph extent |
| List of earlier texts | 190 px wide, 65 px high with one text; rows 20 px, the line after the texts 1 px; the list of the new text as wide | pixel runs, row pitch from the text |
| Menu of Find Next | 206 × 72 px, rows 22 px, 2 px above and below them, border 1 px; icons 8 px, names 39 px, shortcuts 139 px from the left edge | pixel runs, glyph and text extent |
| Mark behind a match | as wide as its letters and as high as the line, here 46 × 17 px for six letters, so marks in two lines one above the other touch; a thin dark edge all around, about half a pixel | pixel runs of two marks |
| Mark of a match in the scroll bar | 5 × 6 px, 12 px from the left edge of the scroll bar, which is 23 px wide; drawn over the thumb | pixel runs of two marks |
| Selected match | the same place and size as a mark; its mark in the scroll bar too, with the caret's mark of 2 px across it, on top | pixel runs |
| Searched block: lines | one rectangle for each line, as high as the line (about 15.3 px here); border about 1 px on each side, between two lines 2 to 3 px together; right end 7 px behind the text, one letter's width, in the last line 0 to 1 px | pixel rows and columns; text at about 90% zoom (inferred from the width of the letters) |
| Searched block: empty line | 8 to 9 px wide with its borders, as high as every line, beginning at column 1 | pixel rows of three empty lines |
| Searched block at 100% zoom | lines 17 px apart, each with 14 px of plain fill; between two lines 3 px, #47535D, #83858B, #47535D; right end 8 px behind the text, one letter's width; an empty line 10 px wide with its borders | pixel rows and columns, own capture of the product |
| Searched block: left end | first line directly at the first letter; the others 3 px left of the first structure line, where column 1 begins | pixel rows |
| Box on that capture | 252 px wide with its borders, inside 52 px high, search text 175 px wide, line of the focus 3 px: 90% of the sizes above, so the box probably follows the zoom of the editor (inferred) | pixel runs |
| Box during incremental search | 280 px wide with its borders; inside 35 px high, below it a border of 1 px, no accent line; search text as always | pixel runs |
| Box at 50% and 200% zoom | 140 and 560 px wide; inside 29 and 116 px high, the line of the focus 2 and 8 px | pixel runs |
| Tooltip of the search text | 77 × 26 px with "Search term", directly below the search text, from its left edge | pixel runs |
| List of places | 162 × 74 px with four entries, rows 18 px, border 1 px | pixel runs |

Colors, in the Dark theme. Letters and glyphs are the brightest sample:

| Item | Value | How measured |
|---|---|---|
| Fill of the box; its border | #2E2E2E; #424242 | pixel runs |
| Line at the bottom with the focus | #7160E8 | pixel runs |
| Search text: fill; with its list open | #1F1F1F; #3D3D3D | pixel runs |
| New text, empty and without the focus: fill, border, "Replace..."; with its list open | #383838, #424242, #D6D6D6; fill #3D3D3D, the same border | pixel runs, brightest sample |
| Search text: letters and caret; selected | #FAFAFA; #FFFFFF on #006CBE | brightest sample, pixel runs |
| Chevron, magnifier, crosses, arrows of the lists, grip | #D6D6D6 | brightest sample |
| Arrow of "where to search" | #FAFAFA, with its list open #D6D6D6 | brightest sample |
| Find Next and the four options | #999999, with and without a text; Match case on, the others off | brightest sample |
| Replace Next, Replace All | arrow #7160E8, the rest #999999 | pixel runs |
| Switch to Replace, lighter on one capture, probably under the pointer (inferred) | fill #333333 | pixel runs |
| Frame of an option that is on | #707070 | pixel runs |
| Where to search: letters; with its list open the fill of the text and of the arrow | #FAFAFA; #333333 and #3D3D3D | brightest sample, pixel runs |
| List of earlier texts: fill, border, line; texts and entry; heading | #2E2E2E, #424242, #3D3D3D; #FAFAFA; #D6D6D6; a shadow of 4 px at the right and the bottom | pixel runs, brightest sample |
| Menu of Find Next: fill, border; icons; names; shortcuts | #2E2E2E, #424242; #999999; #D6D6D6; #A4A4A4 | pixel runs, brightest sample |
| List of places: fill, border; row of the present choice; letters | #2E2E2E, #707070; #1A1A1A; #FAFAFA | pixel runs, brightest sample |
| Mark behind a match; its edge | #653306, which is #773800 at 80% over the editor's background; #4C2604 inside and #161616 outside | pixel runs |
| Letters of a match | as without the mark: a keyword has #569CD6 in both | fully covered pixels |
| Mark in the scroll bar | #773800 | pixel runs |
| In the Output window: mark behind a match; selected match; mark in the scroll bar | #9E7225; #79857B; #773800 | pixel runs |
| Selected match after F3, with the focus still in the box: fill; edge | #4F5F73; #314860 at the top, #354455 at the left. The product's highlight of equal words is mixed in (note below) | pixel runs |
| The other match then | #453C35, which is #773800 at 25% over #343D47, the highlight of equal words | pixel runs, the share calculated |
| Letters of the selected match; its mark in the scroll bar | #569CD6 and #773800, both as without the selection | fully covered pixels, pixel runs |
| Searched block: fill; border | #12202A over the editor's #1E1E1E; #81858D where one pixel covers the border wholly, #505154 to #9A9FA6 where it lies between pixels or two borders meet | pixel runs |
| Searched block: opacity of the fill | about 80%, of a color of about #0F202D: the frame of the current line below it, #414141 and #464646, becomes #192731 and #1A2832 | pixel runs, calculated; the same in all three channels |
| In the searched block: mark of a match that is not mixed with the highlight of equal words | #633308, which is #773800 at 80% over #12202A | pixel runs |
| In the searched block: structure lines; selected match; other match | #656768 (outside #676767); #4F5C6B; #453B33, close to the values after F3 above; their edges cover the borders of the block | pixel runs |
| In the searched block: line of the caret | with the focus in the box and a selected match: bright line number, no frame to be seen; with the focus in the editor: the frame right of the area is #464646 as always | pixel runs |
| Nothing found or a wrong expression: border of the search text | 1 px, #FF99A4, all around, 197 × 24 px with it; fill and letters as always; only with the current document, block, selection or window as the place | pixel runs |
| Tooltip: fill, border, letters | #F1F2F7, #767676, #575757, as every tooltip (THEMEDARK-105) | pixel runs, most common letter pixel |
| In the editor while the focus is in the box: frame of the current line; mark of the caret in the scroll bar | #464646, 2 px; #DCDCDC, both still there | pixel runs |

**The highlight of equal words.** Once a match is selected, the product also highlights the other places with the same
name, a feature of its own ([../editor/syntax-coloring.md](../editor/syntax-coloring.md) names it). The capture with a
text that is not found shows it alone, because no match is marked there: #343D47 with a lighter edge, #1E62A9 for the
place that is still selected from the search before, and #B2B2B2 in the scroll bar. So the two fills after F3 are
mixtures. How a selected match looks without that feature is not known, nor whether the mark shows through it, nor why
the mark beside it is weaker than the 80% measured before F3.

## Edge cases

- **An empty new text** deletes the matches, as in Find in Files (operator, 2026-12-19).
- **An empty match**, as with `^` or `x*`: it counts, is marked as a thin line, and Find Next goes to the first match that
  begins after the caret, so it always gets past it.
- **Matches over several lines**: marked on each line; the box itself holds one line, where `\r?\n` stands for a line end.
- **Find Next while the text is being edited in another place by an agent**: it goes by the text as it is then.
- **100,000 matches and more**: all are counted as far as 1,000,000; after that the number reads "1,000,000+" (decision). Find Next and Find
  Previous reach the matches after those too.

## Open questions

1. Answered from captures (2026-12-19): where the box is, how big its parts are with and without Replace, its icons and
   its lists (QUICKFIND-050 to QUICKFIND-052), the marks, the selected match and the look when nothing is found
   ("Measurements"). After F3 the first match after the caret is selected, the caret's line is that of the match, and
   the focus stays in the box, whose text is selected as a whole. After a text that is not found the selection in the editor
   stays as it was. The tooltips are QUICKFIND-057. The product's status bar says that the text was not found, that the
   end of the document was passed, that there are no more matches, and how many were replaced (observed, 2026-12-20).
2. Answered (operator, 2026-12-19): Esc leaves the caret where it was (QUICKFIND-004). That it stays at the match after
   Find Next is inferred.
3. Answered (decision, 2026-12-19): the cross, the grip and the two entries of the captures are QUICKFIND-053 to
   QUICKFIND-055.
4. Answered (observed, 2026-12-20): the current block and the limited selection, QUICKFIND-030, QUICKFIND-034 and
   QUICKFIND-038. That the block does not follow the caret in the product is confirmed: it changes only with Ctrl+F, with
   Find Next and with opening the list of places. Rustide lets it follow (operator, 2026-12-20).
5. Answered (operator, 2026-12-20): the box has the zoom of the editor (QUICKFIND-039).
6. For the operator: in the product, typing selects the first match at once, Enter goes on to the second one, and Esc leaves
   the match selected (observed, 2026-12-20). QUICKFIND-004 and QUICKFIND-010 say that the caret stays where it was until
   Find Next, and is there again after Esc (operator, 2026-12-19). Until it is answered they hold.
7. Answered (decision, 2026-12-20): the product also opens a dialog when nothing is found, when every match was visited and
   after Replace All, and closes the list of places and the box with one Esc (observed). In Rustide the status bar says the
   first (QUESTION-002), and each Esc does one thing (QUICKFIND-004).
8. What does the mouse pointer look like during incremental search (QUICKFIND-037)? The product has a drawing of its own.
   Default: it stays as it is over text, since the small box already shows that a search runs.
