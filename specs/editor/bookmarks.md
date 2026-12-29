# Bookmarks

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured: the rows of the Edit menu only
Observer: agent session, 2026-12-18 and 2026-12-20 (MENUBAR-028, MENUBAR-031); written by the implementing session, 2026-12-29
Sources: https://learn.microsoft.com/en-us/visualstudio/ide/setting-bookmarks-in-code ("documented" below)

## Summary

A bookmark marks a line of code that the user wants to come back to. It has a name, stands in the margin of the editor and in
the window Bookmarks, can be switched off without losing it, and can be put into a folder with others that belong together.
Commands go from one to the next. Bookmarks belong to the solution and are there again when it is opened the next time.

Each requirement names its source: **captured**, **documented**, or **decision** where neither says anything.

## Requirements

### Setting

- **BOOKMARK-001** — **Toggle Bookmark** (`edit.toggle-bookmark`, Ctrl+B, T) sets a bookmark on the line of the caret, or
  removes the one that is there (documented; the shortcut is captured, MENUBAR-031). A line has at most one (decision). Every
  document that the text editor shows can have bookmarks, whatever its language (decision). With a file and a line as
  arguments the command acts there, also in a file that is not open (decision).
- **BOOKMARK-002** — **Names.** A new bookmark is called "Bookmark1", "Bookmark2" and so on (observed): one more than the
  highest number in use, where a space before the number, as earlier versions wrote it, counts too (decision). The user can
  give it another name, which is one line of at most 100 characters; two bookmarks can have the same name (documented that it
  can be renamed; the limits are a decision).
- **BOOKMARK-003** — **On and off.** Enable Bookmark (`edit.enable-bookmark`, Ctrl+B, E) switches the bookmark on the line of
  the caret off, or on again. A bookmark that is off stays where it is and keeps its name and folder, but the commands that go
  to the next one pass it by (documented). The row reads "Disable Bookmark" while the bookmark there is on (decision), and is
  disabled where there is none (decision).
- **BOOKMARK-004** — **All on and off.** Enable All Bookmarks (`edit.enable-all-bookmarks`) switches every bookmark off while
  at least one is on, and all on otherwise. Its label says which: "Disable All Bookmarks" or "Enable All Bookmarks"
  (documented). Without a bookmark it reads "Enable All Bookmarks" and is disabled (captured label; disabling is a decision).

### In the editor

- **BOOKMARK-010** — A line with a bookmark has an icon in the indicator margin (documented): the light gray outline of a
  ribbon, whose inside is filled with slanting stripes when the bookmark is off (observed). It lies over the icon of a
  breakpoint in the same line, which stays visible around it and through it (observed). It is drawn in every document that
  shows the file. The scroll bar shows a mark at the line, in the color of THEMEDARK-810; where a breakpoint is in the line
  too, the mark of the breakpoint shows (observed). Without the indicator margin (`editor.indicator-margin`) there is no icon.
- **BOOKMARK-011** — **Following the text.** A bookmark stays with its code while text is typed or deleted above it or in its
  line, as a breakpoint does (BREAKPOINT-018) (decision). What it stays with is the first character of the line that is not
  white space. When its whole line is deleted, it goes. When a text that holds its line is replaced by another one, as by a
  file that is read again, it stays as many lines below the start of that text as before, or at its end. Two that come
  together on one line become one, the upper one. Undo does not bring back a bookmark that went with its line.
- **BOOKMARK-012** — A document that is closed without saving takes its edits with it, and the bookmarks stand where they
  stood in the file (decision). A file or folder that is renamed or moved in Rustide keeps its bookmarks (decision).

### Going to them

- **BOOKMARK-020** — **Next Bookmark** (`edit.next-bookmark`, Ctrl+B, N) and **Previous Bookmark** (`edit.previous-bookmark`,
  Ctrl+B, P) go to the next one that is on, in the order of the window, and from the last one to the first (documented that
  they go through all; the order and the wrapping are a decision). They count from the bookmark on the line of the caret;
  when there is none, from the one that was gone to last; else they begin with the first or the last one (decision).
- **BOOKMARK-021** — **In the folder**: `edit.next-bookmark-in-folder` and `edit.previous-bookmark-in-folder` do the same among
  the bookmarks in the folder of the one that they count from; for one in no folder, among those in no folder (documented;
  the second half is a decision).
- **BOOKMARK-022** — **In the document**: `edit.next-bookmark-in-document` and `edit.previous-bookmark-in-document` go to the
  next one that is on below or above the caret in the active document, and from the last one to the first (documented; the
  wrapping is a decision).
- **BOOKMARK-023** — Going to a bookmark opens its file, or brings it to the front, and puts the caret at the first character
  of the line that is not white space. It is a jump of the navigation history (NAVHIST-020). When the file has fewer lines by
  now, the caret goes to its end; when it cannot be opened, the message says so and the bookmark stays (decision). A command
  that finds no bookmark to go to is disabled (decision).

### Clearing

- **BOOKMARK-030** — **Clear Bookmarks** (`edit.clear-bookmarks`, Ctrl+B, C) removes all bookmarks of the solution, after a
  question, since nothing brings them back; the folders stay (decision). **Clear All Bookmarks In Document**
  (`edit.clear-all-bookmarks-in-document`) removes those of the active document without a question (decision). Each is
  disabled while there is nothing to remove.

### The window

- **BOOKMARK-040** — View > Bookmark Window (`view.bookmark-window`, Ctrl+W, B) shows the tool window "Bookmarks" (captured
  row, MENUBAR-024). It stands below the documents after Breakpoints, and is closed at first (decision).
- **BOOKMARK-041** — **Toolbar**, left to right (documented): Toggle Bookmark, New Folder; Previous Bookmark, Next Bookmark;
  Previous Bookmark In Folder, Next Bookmark In Folder; Disable All Bookmarks or Enable All Bookmarks; Delete. Separators
  stand between these groups (observed).
- **BOOKMARK-042** — **Rows** (observed, where nothing else is said). The columns are Bookmark, File Location, with the whole
  path, and Line Number. Bookmark holds a check box, which switches the bookmark, a filled light gray ribbon, which is the same
  for a bookmark that is off, and the name. Below the bookmarks in no folder stand the folders, each with an arrow, a check box
  for all bookmarks in it, and its name in bold without an icon, and those bookmarks below it. The check box of a folder is
  checked while at least one bookmark in it is on; a click on it switches all of them off then, and else on. The order is that
  in which bookmarks and folders were made, until the user drags them elsewhere (BOOKMARK-045) (decision). Without a row the
  window is empty, without a text. The columns can be moved, resized and hidden as in other windows (LISTCOL), kept in the
  setting `bookmarks-window.columns` (decision).
- **BOOKMARK-043** — **Keys and mouse** (decision): a double click or Enter on a bookmark goes to it, and on a folder opens
  or closes it; Right and Left open and close a folder; Space switches the selected ones; Del deletes them; F2 renames; Ctrl+A
  selects all. Several rows can be selected.
- **BOOKMARK-044** — **Folders** (documented): New Folder makes one, called "Folder1" and so on (observed), numbered as
  bookmarks are (BOOKMARK-002), and lets the user type its name at once. Two folders cannot have the same name, whatever its
  capitals (decision). Rename, in the menu of a row, or F2 puts a text box in place of the name (documented for the menu):
  Enter or leaving the box takes the name, Esc does not. A name that cannot be used is refused with a message and the old one
  stays (decision). Deleting a folder deletes the bookmarks in it too. When a folder is among the selected rows, the window
  asks first, with Yes and No, since nothing brings the bookmarks back (observed); No is the default (QUESTION-020), and with
  it everything stays, also the other selected rows. Bookmarks alone are deleted without a question (decision).
- **BOOKMARK-045** — **Dragging** (documented that bookmarks are dragged into folders). A bookmark that is dropped below a
  folder's row or below a bookmark in it is in that folder then, at that place; above the first folder it is in none. If the
  dragged row is one of several selected bookmarks, all of them go. A folder is dragged to another place among the folders,
  with what is in it (decision).
- **BOOKMARK-046** — **The menu of a row** (observed): Delete, Rename, a line, and Disable All Bookmarks, which reads Enable
  All Bookmarks when all are off (BOOKMARK-004). Going to a bookmark and switching the selected ones have their keys and the
  mouse (BOOKMARK-043).

### Keeping

- **BOOKMARK-050** — Bookmarks and folders belong to the open solution. They are kept in its state folder
  ([solution-folder-state.md](../shell/solution-folder-state.md)) in `bookmarks.json`, never in a file of the user, and are
  written as they stand in the files on the disk, so that unsaved edits do not move them. Files inside the solution's folder
  are written relative to it. Without a solution bookmarks can be set too, and last until a solution is opened or Rustide
  ends (decision).
- **BOOKMARK-051** — Nothing waits for that file: reading and writing happen in the background, one after the other, and
  Rustide waits for the last writing when it exits. What the user sets while the file is read stays. Whatever makes no sense
  in the file is left out. At most 20,000 bookmarks and 1,000 folders are kept (decision).
- **BOOKMARK-052** — **Speed.** With thousands of bookmarks typing stays as fast as without: an edit looks at the bookmarks of
  its own document alone, and the window makes its rows only when it is drawn (AGENTS.md rules 24 and 46).

### Automation

- **BOOKMARK-060** — Everything works without a window and through MCP. The state `editor.bookmarks` gives the bookmarks in the
  order of the window, each with its name, file, line, whether it is on and its folder, and the folders. The state
  `bookmarks.window` gives what the window shows. Rows are named by file and line, or by the name of the folder (AGENTS.md
  rules 22, 61 and 62).
- **BOOKMARK-061** — **Agents.** An agent sees and changes only the bookmarks in files that it may use, also when it goes to
  the next one or switches all; a folder is told to it when it may use one of its bookmarks or the folder is empty
  (AGENTS.md rule 63). Clear Bookmarks and Clear All Bookmarks In Document cannot be undone, so they need the permission
  Discard Unsaved Work, and only the user can answer the question of the first (ADR 0006). Deleting a folder asks an agent's
  user as well (BOOKMARK-044), and an agent can say yes only with that permission. A folder that holds a bookmark that the
  agent may not use stays, with all that is in it; when nothing else is selected the command says that nothing can be deleted.

## Icons

Drawn by Rustide (AGENTS.md rule 16), on a 16 × 16 grid:

| Icon | Drawing |
|---|---|
| `bookmark` | The light gray outline of an upright ribbon with a notch cut into its lower end. |
| `bookmark-disabled` | The same with slanting stripes in it, which rise to the right. |
| `bookmark-filled` | The same ribbon filled, for the rows of the window. |
| `bookmarks-window` | A small window in gray outline with a ribbon over its lower left corner. |
| `next-bookmark`, `previous-bookmark` | The outlined ribbon at the left with a blue arrow down, or up, at its right. |
| `next-bookmark-in-folder`, `previous-bookmark-in-folder` | The filled ribbon over the lower edge of a small yellow folder, with the same arrow. |
| `switch-bookmarks` | Two outlined ribbons, the second a little lower. |

## Measurements

None were taken. The rows, the toolbar and the columns are those of the other tool windows.

## Edge cases

- **A bookmark in a file that is gone** stays until the user deletes it (BOOKMARK-023).
- **An empty line** can have a bookmark; it stays with the start of the line.
- **A version in a comparison** has no bookmarks (COMPARE-036).
- **The same file open in two views** shows the icon in both.

## Out of scope

- Shortcuts for the entries of the Task List (Add Task List Shortcut), which stays not implemented.
- Searching and sorting in the window.
- The setting Show marks of the scroll bar (OPTEDITOR-008), which is for all marks and comes with its page.
- Exporting bookmarks.

## Open questions

BOOKMARK-002, 010, 041, 042, 044 and 046 follow the observation since (decision, 2026-12-29). What "differs" below was so
before. Left out: the bold name of the bookmark made last, since what it stands for was not seen.

1. How do a bookmark's mark, its row in the menu View and the window Bookmarks look in the product?
   **Observed 2026-12-29** (dark theme, 100%, editor at 90%; captures in `plan/inspiration/observer-2026-12-29/`):
   - **The mark** stands in the indicator margin: an upright ribbon with a notch at its lower end, about 10 × 13 px, as
     a light gray outline (about #B0B0B0), dark inside (2026-12-29-18-16-34.png). *Differs from BOOKMARK-010*, where it
     is blue.
   - **With a breakpoint** in the same line the red dot shows behind the ribbon and through it, so that both can be seen
     (2026-12-29-18-16-45.png, line 7). This matches BOOKMARK-010.
   - **Switched off** it has the same outline, and its inside is filled with slanting stripes (the same capture, line
     9). *Differs from BOOKMARK-010*, where only the outline is left.
   - **The scroll bar** has a small light gray square of 5 × 6 px in the middle of the bar at the line; where a
     breakpoint is in the line too, only the red one shows (the same capture).
   - **The row Bookmark Window** in the menu View has as its icon a small window with a ribbon over its lower corner, in
     gray outline (2026-12-29-18-16-48.png).
   - **The window** opened at the bottom, as one more window that slides out from the bottom strip, with the title
     "Bookmarks" (2026-12-29-18-16-52.png). In what order it stands among the tabs there may come from the operator's
     layout.
   - **Its toolbar**, left to right: Toggle, New Folder | Previous, Next | Previous in Folder, Next in Folder | Disable
     All | Delete, with a line between the groups (2026-12-29-18-17-06.png). This matches BOOKMARK-041. The tooltips are
     short sentences, some with the shortcut (2026-12-29-18-17-23.png, 2026-12-29-18-17-25.png, 2026-12-29-18-17-27.png,
     2026-12-29-18-17-29.png).
   - **Its columns** are Bookmark, File Location and Line Number; the first is as wide as its longest name. File
     Location has the whole path. *Differs from BOOKMARK-042*, which has Name, File and Line.
   - **A row** is 19 px high: a check box, the ribbon (filled light gray, the same for one that is off), the name. A
     bookmark is called "Bookmark1", without a space, a folder "Folder1" in bold. The one made last had its name in bold
     as well (2026-12-29-18-16-52.png). *Differs from BOOKMARK-002 and BOOKMARK-044*, which write a space.
   - **A new folder** stands below the bookmarks, not checked while it is empty, with its name in a white field for
     typing; Enter takes it (2026-12-29-18-17-01.png, 2026-12-29-18-17-02.png).
   - **Two bookmarks dragged into it** stand below it, 19 px further right, the folder with an arrow. A bookmark dropped
     on the folder's row came to the first place in it. The folder was checked while one of its two was on and the other
     off (2026-12-29-18-17-04.png, 2026-12-29-18-17-06.png).
   - **The menu of a bookmark's row** has Delete, Rename, a line, Disable All Bookmarks (2026-12-29-18-17-30.png).
     *Differs from BOOKMARK-046*, which has Go To and Enable or Disable, and not the last one.
2. What becomes of a bookmark when its line is deleted?
   **Observed 2026-12-29:** the text from inside line 8 to the end of line 9 was deleted, with a bookmark in line 9. The
   mark went at once, and the bookmark was gone from the window too; Undo brought the text back and not the bookmark
   (2026-12-29-18-17-10.png, 2026-12-29-18-17-11.png, 2026-12-29-18-17-21.png). This matches BOOKMARK-011. Here the
   bookmark was one that was switched off; one that is on was not tried.
3. What becomes of the bookmarks in a folder that is deleted?
   **Observed 2026-12-29:** Del on a folder with one bookmark asked first, in a message box with Yes and No
   (2026-12-29-18-18-12.png). After Yes the folder was gone and the bookmark too, also its mark in the editor. In the
   empty window only Toggle and New Folder are enabled, and there is no text (2026-12-29-18-18-19.png). *Differs from
   BOOKMARK-044*, where the bookmarks stay, in no folder, and from BOOKMARK-042, where the empty window says that there
   are none.
