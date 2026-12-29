# Coding conventions of a project (`.editorconfig`)

Observed in: nothing; the captures show only the option (OPTEDITOR-001)
Observer: none
Sources: https://spec.editorconfig.org (the format of the files, how they are found, what the pairs mean);
https://learn.microsoft.com/en-us/visualstudio/ide/create-portable-custom-editor-options (what the editor does with
them); https://learn.microsoft.com/en-us/visualstudio/ide/reference/options-text-editor-general (the option)

## Summary

The people who work on a project often want its files to look alike: tabs or spaces, how wide, which line breaks. They
write that down in files called `.editorconfig` beside the code. Rustide follows them, so that whoever opens the project
types what the others do, whatever they chose for themselves.

Each requirement names its source: **specified** (the public specification of the files), **documented** or
**decision**.

A **convention** is what these files say in the end about one document. A **convention file** is a file called
`.editorconfig`.

## Requirements

### The option

- **CONVENTION-001** — The option **Text Editor > General > Follow project coding conventions** is on by default. While it is
  on, the conventions go before Rustide's own settings and before what a file shows by itself, such as its kind of
  indentation (documented). It is the setting `editor.follow-project-coding-conventions`. An agent may change it, since
  it does no harm (decision).
- **CONVENTION-002** — While it is off, no convention file is read, and every document behaves as if there were none
  (decision). Switching it counts for open documents at once, without changing their text: with the option off, a
  document gets back the indentation and the line breaks that its file showed when it was opened (decision; the product
  wants documents to be opened again, documented).

### Finding the files

- **CONVENTION-010** — Convention files are looked for in the folder of the document and in every folder above it, up to the
  first one that says `root = true`, or to the root of the drive (specified). The solution makes no difference: the
  search goes on above its folder, and a document outside of a solution has conventions too (decision). A new document has
  none until it is saved to a file. An earlier version of a file, as a comparison shows it, has those that the file has now, so
  that both sides show tabs equally wide (decision).
- **CONVENTION-011** — What a nearer file says goes before what one farther up says, and in one file a later section goes
  before an earlier one, pair by pair (specified).
- **CONVENTION-012** — A file has pairs `name = value` below sections `[pattern]`. White space around lines, names and values
  does not count. Lines that begin with `#` or `;` are comments; elsewhere these characters are part of the value.
  Names, and the values that Rustide knows, count without regard to case. A pair above the first section counts only
  when it is `root` (specified). A line that is none of these is skipped. A line that begins with `[` and is no section
  begins one that no file is in, so that its pairs do not count for the section before it (decision).
- **CONVENTION-013** — `unset` takes back what was said before for that name (specified). A value that Rustide does not know,
  such as `indent_size = wide`, does the same (decision).

### Patterns

- **CONVENTION-020** — A section counts for the files that its pattern matches, with regard to case on every system (decision):

  | Pattern | Matches |
  |---|---|
  | `*` | any characters except `/`, also none |
  | `**` | any characters, also none |
  | `?` | one character except `/` |
  | `[abc]`, `[!abc]` | one of these characters, or one that is none of them and not `/`; between the brackets every character stands for itself |
  | `{one,two}` | one of these patterns, which can be empty and can hold braces themselves |
  | `{3..12}` | a whole number from 3 to 12, negative ones too, written without zeros in front (decision) |
  | `\` and a character | that character |

  (specified). `/**/` also matches a single `/`, so that `a/**/b` has `a/b` in it (decision). Braces around one pattern
  without a comma, and braces and brackets without their partner or with a `/` between the brackets, stand for
  themselves (decision).
- **CONVENTION-021** — A pattern with a `/` outside of brackets is meant from the folder of the convention file; one without
  matches in that folder and in every one below it. One that ends in `/` matches no file (specified).

### Typing

- **CONVENTION-030** — `indent_style` is `space` or `tab`. It decides what Tab, Enter and the other commands that indent write
  (EDITOR-066, EDITOR-067, EDITOR-131), also in a file that is indented the other way (specified; documented). Without it
  the setting for adaptive formatting decides (EDITOR-143).
- **CONVENTION-031** — `indent_size` says how many columns one level is, and `tab_width` how many a tab spans (EDITOR-030).
  A level that is not as wide as a tab is written with tabs and then spaces (decision).
  Without `tab_width`, a tab spans `indent_size`. `indent_size = tab` means as many as a tab spans (specified), and so
  does leaving `indent_size` out when `indent_style` is `tab` and `tab_width` is given (decision). Both are whole
  numbers from 1 to 64; others are not known (decision). What no convention says is 4.
- **CONVENTION-032** — `end_of_line` is `lf`, `crlf` or `cr`. Line breaks that are typed or pasted from then on are of this
  kind (specified; EDITOR-048).
- **CONVENTION-033** — **What is in the file already stays as it is**: opening a document, a change of a convention file and
  switching the option change no text, and the document does not count as edited (documented).
- **CONVENTION-034** — The bottom bar shows the kind of indentation and of line breaks that typing really writes, whatever the
  file holds (decision; EDITOR-047, EDITOR-048).

### Saving

- **CONVENTION-040** — `trim_trailing_whitespace = true` takes the spaces and tabs away that stand at the ends of lines, in the
  whole document, when it is saved (specified). Other kinds of white space stay (decision). `false` does nothing.
- **CONVENTION-041** — `insert_final_newline = true` ends the document with a line break when it is saved, of the kind that
  typing writes, unless it has one or is empty; `false` takes the line breaks at its end away (specified). Without the
  pair nothing happens.
- **CONVENTION-042** — **Nothing goes that stands before a caret** or an end of a selection in its line, and no line in which one
  stands: whoever saves while typing goes on where they were. The next save takes it, once the caret is elsewhere
  (decision). In a split editor these are the carets of the pane with the focus. The carets of a comparison that is on the
  screen and in which the document is changed too (COMPARE-049) count as well.
- **CONVENTION-043** — What saving changes is one step for Undo, called "Apply Coding Conventions". Carets, selections and the
  lines in view stay where they are. When there is nothing to change there is no step (decision). Undoing it
  leaves the document edited, and the next save makes it again.
- **CONVENTION-044** — The text is worked out in the background when it is long. What is typed meanwhile is never lost, and is
  saved too (decision; AGENTS.md rules 24 and 25). A document without edits is not written, so nothing happens to it
  (FILECMD-024). Only saving a document does this: features that write files that
  are not open, such as Replace in Files, write what they were asked to (decision).
- **CONVENTION-045** — **Save As** does the same with the edits of the document, by the conventions that it has until then, and
  only the new file gets the result (FILECMD-048). From then on the document has the conventions of its new place, and the
  text stays. When the new file cannot be written, the step stays in the document, where Undo takes it back
  (decision).
- **CONVENTION-046** — While a new name is being typed for a symbol, saving leaves the text as it is where that name is drawn,
  because any other change of the text would give the rename up (RENAME-018; decision). The save after the next edit does it.

### The encoding

- **CONVENTION-050** — `charset` is `utf-8`, `utf-8-bom`, `utf-16le`, `utf-16be` or `latin1` (specified). **It counts only for a
  document whose file was empty when it was opened**, until it is first saved. A file that holds text or a signature
  keeps its encoding, whatever the convention says, because Rustide never changes the encoding of a file without being
  asked (decision; ENCODING-010).
- **CONVENTION-051** — It counts only when opening the file again finds that encoding: those with a signature always; `utf-8`
  unless the option of ENCODING-002 is off on a system with a code page; `latin1` only on a system with the code page
  windows-1252, which stands for it here and has all its letters, and not for a file whose format says its encoding
  (ENCODING-021). Otherwise the file gets the encoding that it would
  have had, so that no text is damaged later (decision). A character that the encoding does not have is refused as
  ENCODING-011 says.

### Changes

- **CONVENTION-060** — A changed, new, renamed or deleted convention file counts for the open documents below it at once and
  without a question: when it is saved in Rustide, and when the watch on the repository's folder reports it. Without
  a repository, or above its folder, what other programs change counts when a window of Rustide becomes active, and when
  the document is shown (decision; OUTSIDE-001, OUTSIDE-002). A convention file that is open with edits counts as it is
  on the disk. A document whose own file gets another name has the conventions for that one at once.
- **CONVENTION-061** — Reading and matching happen in the background, with the document's file when that is opened. Typing,
  scrolling and saving never wait for it, and go on with the conventions known last (AGENTS.md rule 24).

### Files that would do harm

- **CONVENTION-070** — A convention file above 1 MiB, or one that is no ordinary file or cannot be read, is as if it were not
  there. In one that is not valid UTF-8, the broken places stand for no character that a name can have, and the rest
  counts; a signature at its start is skipped (decision). Patterns and names of up to 1,024 characters and values of up
  to 4,096 count, as the specification asks; longer ones do not (decision).
- **CONVENTION-071** — No pattern takes a time that grows faster than its length times that of the path. When the sections of
  one file need more work than a fixed limit, which no ordinary file comes near, those that are left do not count
  (decision). The log says which file was left out or cut short.

### For agents

- **CONVENTION-080** — The state of a document has `codingConventions`: `null` while the option is off, and otherwise the
  conventions of this document that Rustide knows, by the names `indentStyle`, `indentSize`, `tabWidth`, `endOfLine`,
  `charset`, `trimTrailingWhitespace` and `insertFinalNewline`, each only when there is one. It also has `tabSize` and
  `indentSize`, what the editor really uses, beside `indentation` and `lineEnding` (AGENTS.md rule 61; decision).
- **CONVENTION-081** — Nothing else of a convention file is told: no path, no pattern, no other pair and no value that Rustide
  does not know. The files can lie above the folders that are open to agents (decision; AGENTS.md rule 63).

## Edge cases

- **Text in several lines**, such as a raw string, loses the white space at the ends of its lines too, as the specification
  has it for the whole file.
- **A document whose line breaks are mixed**: those that are there stay; the new ones follow the convention.
- **A template** writes its text before the document is opened, so `charset` does not count for that file.

## Out of scope

- What convention files say about C#: `csharp_*`, `dotnet_*` and how serious a message is. That is the language host's.
- Converting the indentation or the line breaks of a file, and formatting it. `max_line_length` and
  `spelling_language`, for which the editor has no behavior.
- Showing in the window that a convention goes before a setting, and an editor for convention files.
