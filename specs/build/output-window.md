# Output window

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, tried by a second session on 2026-12-18
on a solution of our own (marked **observed**); the rest written from public documentation
Observer: agent sessions, 2026-12-18
Sources: https://learn.microsoft.com/en-us/visualstudio/ide/output-window (page dated 2026-10-08: the
toolbar, scrolling); https://learn.microsoft.com/en-us/visualstudio/ide/walkthrough-building-an-application
(2026-10-20), with two published screenshots of the window in the Dark theme, at a larger display scale;
https://learn.microsoft.com/en-us/visualstudio/ide/how-to-view-save-and-configure-build-log-files (2026-10-20: saving
the text); https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (2026-10-15);
https://learn.microsoft.com/en-us/visualstudio/ide/find-and-fix-code-errors (2026-10-08)

## Summary

The Output window shows, as plain text and while it happens, what a running tool says: during a build, the lines of
MSBuild and the compilers. A user watches it to see how far a build is, reads it when the Error List does not explain a
failure, and goes from a message to its line. Several features can write to it, each into its own output, and the user
chooses which one to see. Stages, the meaning of the sources and the rules for all build specs are in
[shared-behavior.md](shared-behavior.md).

## Requirements

### Layout

- **OUTPUT-001** (stage 1) — A tool window titled "Output" (public documentation). From top to bottom: the title bar, a
  toolbar, and the text, which fills the rest (public documentation: published screenshots).
- **OUTPUT-002** (stage 1) — **Toolbar**, left to right (public documentation: published screenshots). Separators stand
  before items 2, 3, 5 and 6:

  | # | Control | Tooltip | Command | Stage |
  |---|---|---|---|---|
  | 1 | the label "Show output from:" and a drop-down box 230 px wide | Show output from | `output.select-source` | 1 |
  | 2 | Find Message in Code | Find Message in Code | `output.go-to-message` | 1 |
  | 3 | Go to Previous Message | Go to Previous Message | `output.previous-message` | 2 |
  | 4 | Go to Next Message | Go to Next Message | `output.next-message` | 2 |
  | 5 | Clear All | Clear All | `output.clear` | 2 |
  | 6 | Toggle Word Wrap | Toggle Word Wrap | `output.toggle-word-wrap` | 2 |

  Order, names and separators are confirmed, and the tooltips name no shortcut (observed). After a further separator the
  product has a seventh button, Show Timestamp, with a clock (observed); OUTCOLOR says what Rustide does about it. The
  box is shorter when the window is narrow, down to 80 px; then buttons are cut off at the right (decision). Sizes and
  button states are those of the Solution Explorer toolbar (SETOOL) (inferred).
- **OUTPUT-003** (stage 1) — **The text** is drawn in the editor's font at the editor's normal size (inferred from the
  published screenshots: a font with equal widths), near-white on a background slightly lighter than the toolbar's
  (public documentation: published screenshots; THEMEDARK-210). In the product it is smaller than the editor's at 100%:
  7 px for each character and 15 px from line to line, where the editor has 7.7 px and 17 px (observed). *Revised
  (operator, 2026-12-18):* lines have colors by their kind, such as errors and warnings
  ([output-coloring.md](output-coloring.md), OUTCOLOR-001 to OUTCOLOR-007); with that switched off, all text has this
  one color, as in the product without an extension (public documentation: a published screenshot with warnings).
- **OUTPUT-004** (stage 1) — There are no line numbers, no margins other than 13 px at the left, no outlining and no
  caret line box (observed). Scroll bars are those of the editor (THEMEDARK-017).
- **OUTPUT-005** (stage 1) — **Empty**: the text area stays blank, and the box shows the chosen output. With no output
  at all the box is empty and disabled (inferred).

### Which output

- **OUTPUT-010** (stage 1) — Each feature that writes registers its own **output** with a name; the box lists those that
  have been written to, in alphabetical order, and shows the chosen one (observed: Build, Build Order, Package Manager,
  Source Control - Git). The build's is named "Build" (public documentation). Features register outputs through one
  extension point of the core, whether or not the window is open (AGENTS.md rule 57).
- **OUTPUT-011** (stage 1) — Writing to an output that is not chosen changes nothing that is visible, except a build
  that starts (BUILD-050). Each output keeps its text, scroll position, selection and whether it follows its end
  (decision).
- **OUTPUT-012** (stage 3) — **"Build Order"**: a second output of the build with the same lines, sorted by project: all
  of project 1, then all of project 2 and so on. A project's lines appear there when the project has ended (public
  documentation for the name; its content is inferred).
- **OUTPUT-013** (stage 1) — Outputs live until the solution is closed or Rustide exits, and are not kept on disk
  (inferred).

### Following the end

- **OUTPUT-020** (stage 1) — While the view is at the end of the text, it follows: new lines scroll into view as they
  arrive (public documentation).
- **OUTPUT-021** (stage 1) — Moving with the mouse or the arrow keys stops the following, so that the user can read
  while text goes on arriving below (public documentation). That covers scrolling up, clicking into the text, selecting
  and moving the caret (inferred). Lines that arrive then never move what is on screen (decision).
- **OUTPUT-022** (stage 1) — Ctrl+End goes to the end and follows again (public documentation). Scrolling down to the
  last line does the same (inferred). Reaching the last line with the arrow keys does not, and a click into an empty
  output does not stop the following (decision, 2026-12-19).
- **OUTPUT-023** (stage 1) — An output that is emptied for a new build follows again (inferred).

### Reading and copying

- **OUTPUT-030** (stage 1) — The text can be selected and copied but not changed (inferred). It works with the mouse and
  keys of the editor for moving, scrolling, selecting and copying; typing, pasting and deleting do nothing. A blinking
  caret shows the place while the window has the focus (observed). While the view follows the end, the caret counts as
  being there. A third click selects the line. Dragging a selection out of the text scrolls by one row or column for each
  movement of the mouse. Copied text has the line breaks of the operating system; more than 1 MiB is put together in the
  background and is on the clipboard a moment later. Both scroll bars are always drawn (decisions, 2026-12-19).
- **OUTPUT-064** (stage 1) — **Width of the horizontal scroll bar's thumb** (operator, 2026-12-19). It goes by the widest
  line of the whole output, not of the lines on the screen: scrolling up and down never changes it. It gets smaller only
  when a wider line arrives, and larger again only when the widest line is gone (OUTPUT-042, Clear All, a new build) or
  the window gets wider. The bar itself is always drawn (OUTPUT-030). While Word Wrap is on, there is nothing to scroll.
  With hundreds of thousands of lines, neither scrolling nor arriving text looks at all lines again (OUTPUT-040).
- **OUTPUT-031** (stage 1) — **Context menu** (decision): Copy "Ctrl+C", Select All "Ctrl+A", a separator, Find Message
  in Code, Go to Previous Message, Go to Next Message, a separator, Clear All, Word Wrap with a check mark. The product
  has Copy "Ctrl+C", a separator, Clear All, Delete "Del", Stop Search "Alt+F3, S", a separator, Go To Location, Go To
  Next Location "F8", Go To Previous Location "Shift+F8" (observed, open question 3). A right-click moves the caret to
  the place clicked, and the first of the three is disabled on a line without a place (observed). On selected text it
  keeps the selection, so that Copy copies it (decision, 2026-12-19). Shift+F10 and the menu key open the menu at the
  caret (CTXMENU-010).
- **OUTPUT-032** (stage 2) — **Clear All** empties the chosen output (public documentation), also while a build writes
  to it; later lines follow. It changes nothing in the Error List, and entries whose message was cleared can still be
  opened (decision).
- **OUTPUT-033** (stage 2) — **Word wrap**: lines longer than the window continue on the next row, indented by two
  characters (observed). It is off at first; its button shows the checked look while it is on (THEMEDARK-007); it
  applies to all outputs and is remembered as the setting `output.word-wrap` (ADR 0004) (inferred). Switching keeps the
  first visible line at the top (decision).
- **OUTPUT-034** (stage 3) — **Find**: Ctrl+F searches the chosen output (public documentation) with the same find bar
  as the editor, once the editor has one; there is no second one (AGENTS.md rule 58). It also finds in lines that arrive
  while it is open.
- **OUTPUT-035** (stage 3) — **Save**: with the focus in the text, Ctrl+S asks for a file name with the operating
  system's picker and writes the chosen output to it (public documentation), as UTF-8, in the background. The name
  offered is the output's, with ".txt" (inferred). Until stage 3, Ctrl+S here does what FILECMD-020 says. The command
  is `output.save`; for an agent it takes a path and opens no picker, as Open File does (FILECMD-040).

### Very long output

- **OUTPUT-040** (stage 1) — **Hundreds of thousands of lines** scroll, follow and wrap as smoothly as a hundred
  (BUILDBASE-031). Only visible rows are laid out and drawn. The size of the scroll bar's thumb may be an estimate while
  wrapping is worked out in the background (decision).
- **OUTPUT-041** (stage 1) — New text is taken over in batches, at most once for each frame that is drawn, however many
  lines arrived (AGENTS.md rule 24; decision).
- **OUTPUT-042** (stage 1) — **Limit.** An output keeps its last 1,000,000 lines, and at most 256 MB. Older lines are
  removed from the top, in blocks, and the first line then says in our own words how many are missing. While the user
  reads above the end, what is on screen stays in place until those lines themselves are removed (decision).
- **OUTPUT-043** (stage 1) — A single line may be megabytes long. Scrolling and selecting stay quick, because only its
  visible part is laid out (decision).
- **OUTPUT-044** (stage 1) — When the host had to leave out lines because they came too fast (shared-behavior.md, item
  9), a line of our own at that place says how many (AGENTS.md rule 30; decision).
- **OUTPUT-045** (stage 1) — **Characters**: line breaks may be LF, CRLF or CR. Text written for a terminal loses its
  color and cursor sequences; a tab goes to the next multiple of four columns; any other control character is shown as
  the editor shows it (decision, 2026-12-19). Nothing in the text is ever run or opened by itself (decision).

### Going to the code

- **OUTPUT-050** (stage 1) — **Double-clicking** a message that names a place in a file opens the file there: the line
  is in view, the caret at the column, and the editor has the focus (public documentation: messages can be selected to
  go to their line; that it takes a double-click is observed). The status bar then shows the
  message, without its place: "error CS0103: The name ..." (observed; without a code "error: The name ...", decision, 2026-12-19), and the product draws a small outlined mark in
  the editor's margin beside the line (observed; left out until bookmarks and breakpoints bring that margin). Enter on
  such a line does the same (inferred). On any other line a double-click selects the word, as in the editor (inferred).
- **OUTPUT-056** (stage 1) — The command `output.go-to-message` with a `line` belongs to stage 1, as it is what the
  double-click runs. Without one it goes to the message of the caret's line. Its toolbar button and its row in the
  context menu do that from stage 1 on too, since the red follows the command (AGENTS.md rule 30; decision, 2026-12-19).
- **OUTPUT-051** (stage 1) — **Which lines have a place** is known from the data that came with them
  (shared-behavior.md, item 6), not from reading the text. A message of several lines has its place on each of them
  (decision).
- **OUTPUT-052** (stage 1) — The place is mapped through the edits made since the build, as ERRORLIST-033 says. A file
  that no longer exists is treated as when it is opened in any other way: its document opens and says in its place why
  the file could not be read. Whether a file is there is never asked on the way, since that could make Rustide wait for a
  disk or a network (AGENTS.md rule 24; decision, revised 2026-12-18).
- **OUTPUT-053** (stage 1) — The message whose place was opened last is marked by a box over its full row
  (THEMEDARK-212), until another is opened or the output is emptied (decision). For a message of several lines that is
  the line it was opened from (decision, 2026-12-19). The product selects the line's text
  instead, in the blue of selected text (observed).
- **OUTPUT-054** (stage 2) — **Find Message in Code** opens the place of the message at the caret (public
  documentation). **Go to Next Message** and **Go to Previous Message** go from the marked message, or the caret, to the
  next or previous one with a place, scroll it into view and open its place (public documentation). Errors, warnings and
  messages all count. At the end they stop, and the status bar says that there is no further message (decision). Each
  button is disabled when the output has no message it could go to (public documentation: published screenshots show the
  first disabled in both, and the other two only without warnings; observed: the first is enabled while the caret is on
  such a message).
- **OUTPUT-055** (stage 2) — **F8 and Shift+F8** go to the next and previous message of the window used last, Output or
  Error List (public documentation: "in Error List or Output window"; which of them is inferred), also while the editor
  has the focus. Their commands are `edit.go-to-next-location` and `edit.go-to-previous-location`, which later lists,
  such as find results, use too.

### Automation

- **OUTPUT-060** (stage 1) — **State `output.text`**, a long state (LONGSTATE-001) whose list is the lines of the chosen
  output: each with its text, the number of its project, and for a message its severity and place; OUTCOLOR-090 adds its
  kind and its time. Other fields: the
  names of all outputs, the chosen one, `lineCount`, the position of the first line returned, how many older lines were
  removed, whether it follows the end, whether wrapping is on, and the first visible line. A line longer than 10,000
  characters is cut there, and says so.
- **OUTPUT-061** (stage 1) — `output.select-source` takes a `name`; `output.go-to-message` takes a `line`. Reading the
  state does not stop the following and scrolls nothing (AGENTS.md rule 63).
- **OUTPUT-062** (stage 1) — The toolbar's controls are listed in the state with command, tooltip, whether each is
  enabled and `isImplemented` (NOTDONE-006).
- **OUTPUT-063** (stage 1) — **Permissions for agents**: reading, choosing the output, going to messages and wrapping
  are harmless. Clearing needs Discard Unsaved Work, since the text cannot be brought back. Saving to a new file is
  harmless, and over a file that exists it needs Delete Files (ADR 0006, BUILDBASE-055). An output that can hold private
  text, such as "Debug" (DEBUGRUN-082), names a permission of its own for reading it. While that is off, an agent gets no
  line of the output, no number that tells how much there is, and no copy; going to a message always fails with the same
  words. The state has `withheld` then, which says so and names the permission. Choosing the output stays harmless.
  - **Lines about files in closed folders** (decision, 2026-12-26). In every output, the line of a message whose place is
    a file in a folder that is closed to agents (MCPOPTIONS-054) is withheld from an agent, as its description is in the
    Error List: `text` is null, `withheld` says why, and severity, file, line and column are told. When an agent copies,
    that sentence stands in the place of the line. What the status bar says after a person has gone to such a message is
    not told to an agent. No permission opens it, and a person reads and copies all of it.
  - **Known limits.** A line without a place is told, also when a tool has written a word of such a file into it, because
    nobody can know that. Searching in the output (QUICKFIND-037) counts the withheld lines too.
  - **What a search has found** (decision, 2026-12-26). When Quick Find or Find in Files lists the lines of an output
    (QUICKFIND-036), a withheld line stays withheld from an agent in the results and when it copies them, as the line of a
    file in a closed folder is (FINDFILES-064). That there is a result can be read.

## Icons

Rustide draws its own (AGENTS.md rule 16). Colors: THEMEDARK-211. All are 16 px.

| Glyph | What the published screenshots show (for metaphor and color only) | Rustide's drawing |
|---|---|---|
| Find Message in Code | Lines of text with an arrow bending onto them; seen only disabled, in dark gray. | Our own text lines with an arrow that points into them. |
| Go to Previous Message | Four light gray lines, a blue arrow pointing left over the upper ones. | Our own lines, of different lengths, and arrow. |
| Go to Next Message | The same with the arrow pointing right. | The same drawing, mirrored arrow. |
| Clear All | Light gray lines with a small red cross at the upper left. | Our own lines and cross. |
| Toggle Word Wrap | Small letters on two rows with a blue arrow bending back to the second row. | Our own two text rows and a returning arrow. |
| Output (View menu, tab) | A box outline with a blue arrow pointing out of it (MENUBAR-024). | Our own box and arrow. |

## Measurements

The published screenshots are scaled by an unknown factor, so only proportions were used: the box is about 15 times as
wide as it is high, which gives about 340 px for a height of 22 px, and the text starts about 13 px from the window's
left border. Colors are pixel samples of these screenshots; see THEMEDARK-210 and THEMEDARK-211.

## Edge cases

- **The window is closed during a build**: the text is collected all the same and is there when the window is opened.
- **Rustide's theme changes**: all text changes color at once.
- **Text of a right-to-left language or with wide characters**: shown as the editor shows it.
- **A build without any message**: only the lines of BUILD-045.

## Out of scope

- Outputs of other features, such as Git (GITBASE-035) and the debugger. They register their own.
- Colors that a tool asks for (OUTPUT-045). Rustide's own colors and time stamps are in
  [output-coloring.md](output-coloring.md).
- Typing input for a running program.

## Open questions

The operator confirmed all defaults of the questions below on 2026-12-18. What asks for a capture or a try in the
product is still open.

1. *Answered (observed, 2026-12-18):* OUTPUT-002 and OUTPUT-010.
2. Should errors and warnings in the text be colored? The published screenshots show plain text. Default: plain, as in
   the product (OUTPUT-003). *Replaced (operator, 2026-12-18):* yes, output coloring is a built-in feature
   ([output-coloring.md](output-coloring.md)).
3. *Answered (observed, 2026-12-18):* the product's menu is in OUTPUT-031. It has Delete for the selected text and no
   Select All and no Word Wrap. Rustide's own is kept (default), because its text cannot be changed.
4. *Answered (observed, 2026-12-18):* the product selects the line's text (OUTPUT-053). Default: Rustide keeps the box
   over the row, which stays visible when the user selects other text.
