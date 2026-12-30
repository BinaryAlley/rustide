# Formatting code

Observed in: Visual Studio 2022 (version not recorded), Windows 10, with the formatting options of
[../options/pages/text-editor-csharp.md](../options/pages/text-editor-csharp.md) (OPTCSHARP-006 to OPTCSHARP-010) as seen there
Observer: agent session, 2026-12-25
Sources: a sample solution of our own; public documentation
(https://learn.microsoft.com/en-us/visualstudio/ide/code-styles-and-code-cleanup). The captures named are kept in
`plan/inspiration/observer-2026-12-25/`

## Summary

Formatting puts spaces, indentation and braces of code where the chosen style wants them, without changing what the code
does. The user asks for it with Format Document or Format Selection, and gets it without asking after `;`, `}` and `{` and
after a paste.

Each requirement names its source: **observed**, **documented** (public documentation), **inferred** or **decision**.

## Requirements

### The commands

- **FORMAT-001** — **Commands** (observed for the keys and the effect; the rows are MENUBAR-031's). `edit.format-document`
  "Format Document", Ctrl+E, D, formats the whole document; `edit.format-selection` "Format Selection", Ctrl+E, F, what is
  selected. Both are rows of Edit > Advanced. They are enabled while the active document can be changed and its language has
  a formatter (FORMAT-012), take the optional argument `path`, and need no permission for agents, since undo takes them back
  (decision).
- **FORMAT-002** — **Caret, selection and view** (observed). The caret stays at the same place in the code, before the same
  character, also when that is on another line now (Ln 28, Ch 30 became Ln 31, Ch 30), and the first line on the screen stays
  the first. A selection keeps the code it had. In a place that formatting changed, such as spaces that went away, the caret
  goes to the nearest place that is left (inferred).
- **FORMAT-003** — **Undo** (observed). One Undo takes back the whole formatting, and the caret is where it was. The document
  is changed and not saved. When nothing has to change, there is no step, and the document does not count as changed
  (decision).
- **FORMAT-004** — **Format Selection** (observed) changes only the selected lines, with the indentation the code around them asks
  for; the lines before and after stay as they are, however bad they are. In a line that is selected in part only the selected
  part changes. *With nothing selected* the product changed only the code directly at the caret (the space behind the `foreach`
  on the next line, with the caret at a line's end). Rustide formats the line of the caret then (decision). *With several
  selections* the main one counts (decision).
- **FORMAT-005** — **Only what differs is replaced** (decision; AGENTS.md rules 25 and 46): the change is a list of small edits, so
  marks, breakpoints and the positions of other results keep their places, and the change bar marks only lines that
  changed (the last observed).

### What changes in C#

- **FORMAT-006** — **Changed**, with the options as seen (observed):

  | What | Before | After |
  |---|---|---|
  | Indentation of members, statements and `case` sections | any | 4 spaces for each level; `case` one level inside `switch`, its statements one more |
  | Opening brace of a type, member or control block that ends a line | `public int Sum( int a,int b ){` | on a line of its own |
  | `else` | `else {` | the brace on a line of its own |
  | Spaces around operators and `=`, `=>` | `a+b`, `first=1` | `a + b`, `first = 1` |
  | Several spaces between words, also those that line things up | `int   aligned   = 1` | `int aligned = 1` |
  | After keywords | `if(`, `for(`, `foreach(`, `switch(` | `if (`, `for (`, `foreach (`, `switch (` |
  | Inside parentheses | `Sum( int a )`, `act( )` | `Sum(int a)`, `act()` |
  | After commas and the `;` of `for` | `int a,int b`, `i=0;i<3` | `int a, int b`, `i = 0; i < 3` |
  | Before `;` | `return a+b ;` | `return a + b;` |
  | Braces that open and close in one line | `Name{get;set;}="none"`, `new int[]{1,2,3}` | `Name { get; set; } = "none"`, `new int[] { 1, 2, 3 }` |
  | Spaces at the end of a line of code | present | gone |
  | A `//` comment alone in its line | anywhere | indented as the code below it |
- **FORMAT-007** — **Left alone** (observed):
  - blank lines, also several one after the other;
  - line breaks inside a statement: no line is joined and none is broken for its length;
  - one exception comes from Roslyn and is passed on as it is: a statement behind a `/* */` comment that begins the line goes to a line of its own, though not when a `;` formats the statement while it is typed (decision, 2026-12-25);
  - two statements in one line, `int aligned = 1; int other = 2;`, and a block in one line, `{ first += i; }`;
  - the indentation of a statement's or a parameter list's following lines (parameters that stood on lines of their own kept
    their places);
  - an initializer over several lines: the `{` stays at the end of the line, and its lines are neither moved nor spaced;
  - the second and later lines of a `/* */` comment, and all text in strings, also over several lines; the comment's first
    line is indented as code is;
  - names, order of members and using directives, and braces that are missing. That is code cleanup, not formatting.
- **FORMAT-008** — **Code with errors** (observed) is formatted as far as it is understood: in a file with a missing operand
  and a missing `)`, all the rest was put in order, and only the line at the missing `)` got an odd indentation. No message
  is shown and nothing asks. Code is never lost or added.
- **FORMAT-009** — **The style** comes from, the first that says something counting (documented): the `.editorconfig` files
  that apply to the file; the options OPTCSHARP-003 and OPTCSHARP-007 to OPTCSHARP-010; their defaults. Until those pages
  exist Rustide uses the values listed there, which are the ones observed here (decision). Line ends of new lines are
  those of the document (decision). The frontend follows an `.editorconfig` for the indentation itself, so the sizes that it sends are the ones
  that count (FORMAT-019); the host takes everything else from the files, and nothing about line ends.

### While typing

- **FORMAT-010** — **What sets it off** (observed; the options are those of OPTCSHARP-006):

  | Typed | What is formatted | Setting | Default |
  |---|---|---|---|
  | `;` | the statement that ends there, all its lines: `int  x=1+count ` and `;` give `int x = 1 + count;`; a statement over two lines gets its first line formatted too, and its second keeps its indentation. In the head of a `for` each `;` formats what stands before it | `csharp.format-statement-on-semicolon` | on |
  | `}` | the whole block that ends there with the statement it belongs to | `csharp.format-block-on-closing-brace` | on |
  | `{` | the head before it, at once: `if(count>1){` gives `if (count > 1) { }` with the caret between the braces | `csharp.format-when-typing` (inferred) | on |
  | Enter between `{` and its `}` | both braces go on lines of their own below the head, the caret on an indented line between them | `csharp.format-on-return` (inferred) | on |
  | paste | what was pasted: spaces, braces and indentation as Format Selection does; lines around it stay | `csharp.format-on-paste` | on |

  `csharp.format-when-typing` is the box "Automatically format when typing"; while it is off, the ones for `;` and `}` are off and
  disabled. The last two do not depend on it.
- **FORMAT-011** — **Enter elsewhere formats nothing** (observed): the line the caret leaves stays as it is, even `if(count>5)`,
  until a `;` or `}` ends the statement; the new line gets its indentation (EDITOR-129), one level deeper inside an
  unfinished statement and below an `if` without a brace. Rustide's rule for Enter between braces that are on one line
  already stays with EDITOR-124.
- **FORMAT-013** — **Undo after typing** (observed). The formatting is a step of its own on top of what was typed: the first
  Undo brings back `int  x=1+count ;` with the semicolon, the next ones take back the typing. The same after a paste: the
  first Undo brings back the text as it was pasted, the second takes it out. After a paste the caret stands behind what was
  pasted, with the indentation its line needs.
- **FORMAT-014** — **Typing never waits** (decision; AGENTS.md rules 24 and 25). The typed character shows at once, and the
  formatting follows when the language host answers. The answer is used only while the text it was made for is still the
  text around it: when the user has typed on in the same statement, it is dropped; when they typed elsewhere, it is mapped
  forward. It never moves the caret to another place in the code.
- **FORMAT-015** — **Where typing formats nothing** (inferred): in comments, strings and code that a directive has switched off,
  and with several carets. With a completion list open, `;` first takes the selected item (COMPLETION-066) and then formats.

### Other files and agents

- **FORMAT-012** — **Files that are not C#** (observed). A JSON file is formatted by Format Document: 2 spaces for each level,
  one property a line, `"rows": [ 1, 2, 3 ]` and `"deep": { "a": true }` kept in one line. In a plain text file the
  command does nothing and says nothing. In Rustide the rows are disabled for a language without a formatter, and at first
  only C# has one (decision). A formatter is part of the language's service (AGENTS.md rule 57).
- **FORMAT-016** — **While the host is not ready** (decision) the commands wait for it without blocking, and the status bar says
  "Formatting...". When it fails, nothing changes and the status bar says why. A change of the text meanwhile cancels the
  request. An agent gets the same outcomes.
- **FORMAT-017** — **Automation** (decision). The state of a document needs nothing new: agents read the text. Each command
  answers with the number of lines that changed: it returns the number of its operation at once, and the state
  `editor.formatting` has the last ten operations, each with its `status` (`running`, `finished`, `cancelled` or `failed`), its
  `changedLineCount` when it is finished and its `message` when it failed. The status bar says the same in words. The formatting while typing follows an agent's typed text as it does the
  user's, and not a text that an agent puts in as a whole: a single character is typed, a longer text is put in.
- **FORMAT-018** — **Settings that come with this feature** (decision; AGENTS.md rule 57): the five of FORMAT-010 on the page
  Text Editor > C# > Code Style > Formatting > General. The pages Indentation, New Lines, Spacing and Wrapping
  (OPTCSHARP-007 to OPTCSHARP-010) are a round of their own, and so is reading `.editorconfig` if the language host does not do it
  by itself.

### Messages of the language host

All of this is a decision (AGENTS.md rules 25, 26 and 48). Places are UTF-16 offsets, as everywhere in the protocol.

- **FORMAT-019** — `formatRequest` asks for the edits that format code of an open document. It has `requestId`, `path`, `version`,
  - `scope`, whose `kind` is one of
    - `document`: the whole text;
    - `range`, with `start` and `end`: the selection of FORMAT-004. For an empty selection the frontend sends the line of the caret,
      without its line break;
    - `pasted`, with `start` and `end`: the text that was pasted, as it stands in this version;
    - `typed`, with `character` and `end`: the character typed last, one of `;`, `}`, `{` and a line feed for Enter, and the offset
      directly behind it. For Enter that is the caret's place, behind the new line's indentation. The host decides which code belongs to it (FORMAT-010) and answers without
      edits where nothing is formatted (FORMAT-011, FORMAT-015);
  - `style`, with `indentSize` and `tabSize`, both from 1 to 64, `usesTabs`, and `lineEnding`, one of `\n`, `\r\n` and `\r`. They are what the
    editor uses for this document (EDITOR-030, EDITOR-067). What an `.editorconfig` says about other things is the host's to find.
- **FORMAT-020** — `formatResponse` has `requestId` and an `outcome`, whose `kind` is one of:
  - `formatted`, with `edits`, in order and not overlapping, in the offsets of the version that the request named. None means that nothing
    has to change;
  - `cancelled`, also for a version that the host does not have and for a document that is not open;
  - `failed`, with a `message`.
- **FORMAT-021** — **Requests that make no sense**: a scope that ends before it starts, that is not inside the text or lies inside a
  character, a `character` other than the four, a size out of its limits or a line ending that is none of the three is answered with
  `failed`. The host goes on. When another character than the named one stands before `end` (for Enter: before the spaces and tabs there), the
  answer is `formatted` without edits.
- **FORMAT-022** — **Only white space changes**, which here is spaces, tabs, CR and LF and nothing else. The host leaves out an edit that would change
  another character, such as a space that does not break a line, so that the rest can be formatted. The frontend applies an answer as a whole or not at all. It refuses one with an edit that does not fit
  the text of its version, that overlaps another or is out of order, that lies inside a character, or that changes anything but white space: leaving
  spaces, tabs and line breaks aside, the replaced text and the new one must be the same. The text stays as it is then, and the
  status bar says that the code could not be formatted. While typing nothing is said; the log has the reason.
  - An edit is left out whole, so the indentation of the next line can be left out with it. For Enter any of the three line endings stands before the indentation
    (decision, 2026-12-25).
- **FORMAT-023** — **When the answer comes late.** The answer for a command is dropped when the text has changed since (FORMAT-016). One for typing or
  pasting is mapped forward when all changes since lie outside the lines that it edits, and dropped otherwise (FORMAT-014). There is at most
  one request for typing under way in a document: a new one cancels it. An answer nobody asked for is ignored.

## Measurements

None: the feature draws nothing. Captures: 2026-12-25-02-49-39.png and 2026-12-25-02-49-44.png (Format Document before and
after), 2026-12-25-02-50-04.png and 2026-12-25-02-50-07.png (Format Selection), 2026-12-25-02-50-32.png and
2026-12-25-02-50-36.png (with errors), 2026-12-25-02-51-09.png (JSON), 2026-12-25-02-52-01.png to 2026-12-25-02-52-04.png (`;` and
its undo), 2026-12-25-02-52-15.png and 2026-12-25-02-52-17.png (`{` and Enter), 2026-12-25-02-53-08.png to
2026-12-25-02-53-18.png (paste and its undo).

## Edge cases

- An empty document or selection of blank lines: nothing changes.
- A read-only document: the commands are disabled, as other commands that change text (inferred).
- Tabs in a file that uses them: the indentation follows EDITOR-067.
- A very long file: the commands may take a while, the editor stays usable (FORMAT-016).
- Collapsed regions stay collapsed where their code is still there (inferred).

## Out of scope

- Code cleanup, its profiles and the broom button in the bottom bar; formatting on save.
- Remove and Sort Usings: [sort-usings.md](sort-usings.md).
- Adding a missing using directive on paste (OPTCSHARP-004, off as seen).

## Open questions

1. What does "Automatically format on return" change beside the case in FORMAT-010? No difference was seen on Enter
   elsewhere, and the options were not switched. Default: only that case.
2. Does formatting while typing work with several carets? Not observed. Default: no.
