# Errors, warnings and messages in the text

Observed in: Visual Studio 2022 (version not recorded), Windows 10, dark theme, 100% scale, for the open questions; the option in the
operator's capture of Tools > Options > Text Editor > General
Observer: agent session, 2026-12-28 (open questions only)
Sources: public documentation of the option "Show error squiggles" and of the Error List; the C# compiler's messages as
Roslyn's public interface gives them; decisions of 2026-12-24

## Summary

While a C# file is edited, everything that the compiler finds wrong in it is underlined with a wavy line: errors, warnings
and messages. Resting the pointer on such a place tells what is wrong.

The compiler's errors, warnings and messages are together called **diagnostics** here. Each requirement names its source:
**documented**, **measured** (what the pinned Roslyn reports for texts of our own, 2026-12-24) or **decision**. All
decisions are of 2026-12-24.

The work comes in stages:

| Stage | What | Requirements |
|---|---|---|
| 1 | the lines in the text, the box, the setting and the state | DIAG-001 to DIAG-044 |
| 2 | the same diagnostics in the Error List | DIAG-050 to DIAG-056 |
| 3 | the marks in the scroll bar, with the setting "Show errors", and the file health indicator | DIAG-060 to DIAG-062, OPTEDITOR-008, EDITOR-045 |
| 5 | what the analyzers of the project's packages find | none yet |

## Requirements

### What is found (stage 1)

- **DIAG-001** — The language host finds the diagnostics of one open document in the frontend's text, saved or not: what the
  compiler says about its syntax and about its meaning (documented for the option; the division is a decision). It uses
  Roslyn's public interface. Analyzers do not run before stage 5.
- **DIAG-002** — **The project decides**, as in a build (decision): warnings that the project treats as errors are errors; what the
  project, an `.editorconfig` file or a `#pragma warning` switches off is left out; a severity that an `.editorconfig` file sets
  counts. Roslyn's "info" is a **message**. What is hidden, such as an unused `using`, and what is suppressed is left out.
- **DIAG-003** — Only what lies in the document itself is found, at its real place there: a `#line` directive changes nothing
  (decision). An error without a place, or in another file, is not this document's.
- **DIAG-004** — Each diagnostic has its **place**, which may be empty (measured: a missing `;` at the end of a line, or a missing `}`
  at the end of the file); its **id**, such as `CS0103`; its **severity**: error, warning or message; the compiler's **message**,
  unchanged; and the **address of its help**, if it has one that starts with `http://` or `https://`.
- **DIAG-005** — The same diagnostic is there once, also when the compiler reports it twice (measured for a missing `}`): the
  same place, id, severity and message.
- **DIAG-006** — A file that belongs to several projects, or to a project with several target frameworks, has the diagnostics of all of
  them, each once by DIAG-005 (decision: each of them would stop a build).
- **DIAG-007** — **No false errors** (decision). A file outside a project has only errors of syntax, because nobody knows what it may refer to,
  and only its own, also when another open file has the same name in other capitals.
  Only errors of syntax has also every file until its solution has been loaded for the first time, and a file of a project whose core library, the one with
  `System.Object`, is not known. A project that is loaded but lacks another project or package has the errors that this
  causes, as in a build. An answer says whether it is about syntax only, and so does the state, so that nobody takes the silence
  about the rest for a clean file (AGENTS.md rule 30).
- **DIAG-008** — **A document that was closed counts with the text of its file again** (decision, 2026-12-25), in every project that has the
  file: what was typed and not saved is gone for all other documents too, and so for their colors, completion and references. When the
  file has another text than the document had, the language services know something else than before (SYNTAX-083), so the other
  documents are asked for again. A file that is gone or cannot be read counts with the last text of the document.
- **DIAG-009** — **A C# script is read as one** (decision, 2026-12-25): a file outside a project whose name ends in `.csx`, in small or capital
  letters. What only a script may have, such as `#r`, `#load` and a last expression without `;`, is no error there. It has only errors of
  syntax, as DIAG-007 says, so nobody checks whether what `#r` and `#load` name exists.

### When it is asked for (stage 1)

- **DIAG-010** — The diagnostics are asked for as unnecessary code is (SYNTAX-087), with the same quiet time and by a request of their own
  (decision): for one document in one version, when it is shown, and again when its text has changed or the language
  services know something else than before (SYNTAX-083). An answered text is not asked for again without such a reason.
- **DIAG-011** — An edit in **another open document** can change what is wrong in this one. A document on screen is therefore asked for again
  when another one was edited, after the quiet time. An open one that no tab shows is asked for too, so that the Error List has its new
  errors without a look at it (observed 2026-12-28: within about 6 s): one after the other, when nothing on screen waits, and once more
  only when the edits have come to rest (decision). The same round follows when the language services have learned something new (DIAG-010)
  and when a solution was opened beside open documents (decision, 2026-12-28). A document whose answer does not come holds up the others no
  longer than 20 s, the time that the debugger gets for an answer too (decision, 2026-12-28).
- **DIAG-012** — A request whose answer is no longer needed is cancelled: when the text has changed, when the document is closed, and
  when a newer request takes its place (AGENTS.md rule 26). There is at most one at a time for a document, also when a peek view
  shows the document too (PEEK-006): only the editor of the document asks, and the view takes over what that one is told.
  A document that no tab shows is asked for as long as a peek view on screen shows it (decision, 2026-12-25).
- **DIAG-013** — A request that fails is repeated by the rules of SYNTAX-083: three failures in a row are the last. What is shown stays.
- **DIAG-014** — Nothing waits for diagnostics: not typing, colors, fading, completion or the box of a symbol, in the frontend or in the
  language host (AGENTS.md rule 24). The host finds them in the background, and gives way to requests that somebody waits for
  (REFHINT-014). When the host is slow, hangs or has ended, the document is edited as usual.

### Edits (stage 1)

- **DIAG-020** — **Diagnostics move with their text**, in the same frame as the edit, and stay until the next answer (decision). Unlike fading
  (SYNTAX-088), an edited piece keeps its line: while a wrong name is being corrected, the line must not flicker with every
  key.
  - Text typed inside a piece belongs to it. Text typed directly before or behind it does not.
  - When a part of a piece is deleted, the rest keeps the line.
  - When all of a piece is deleted or replaced, its diagnostic goes at once.
  - An empty one moves behind text typed at it, since it says what is missing behind the text (observed 2026-12-28). It goes when text on both sides of it is deleted in one edit.
    White space and line breaks typed there leave it at its place, because they are not the text that it is missing behind (decision; DIAG-027).
- **DIAG-021** — When an answer comes, it replaces all diagnostics of the document in one frame. An answer for an older version is moved
  forward by the rule of DIAG-020 or dropped (AGENTS.md rule 25), and never takes the place of one for a newer version. Undo and Redo
  are edits like any other.

### Files that change on the disk (stage 1)

All of it is a decision of 2026-12-25.

- **DIAG-015** — **A file that was changed counts as it is on the disk now**, for the diagnostics, colors, completion and references of all
  documents, once the language host was told of it (DIAG-044). This is about files that belong to a project of the solution and are
  not open.
  - The file is read anew when it is needed, in every project and for every target framework that has it. Whatever is asked
    after the message is answered from the new text. A request that is already running is answered from the old text or
    from the new one, and does not fail because of it.
  - A file that is gone declares nothing any more. Its projects still have it: when it is there again and the host is told,
    it counts again.
  - An empty file and one that is gone count as the same, since neither declares anything (decision, 2026-12-26).
  - A file that is there but cannot be read keeps the last text that was read.
  - An open document keeps the text of the editor. When it is closed, DIAG-008 holds.
  - Files that no project of the solution has are ignored, also when a pattern of a project would take them: a project
    gets files only when it is read again, or by the message for new files (FILEOP-192), which Rustide also sends for
    those that a Git operation has added (OUTSIDE-066).
  - When the host had read a file and it has another text now, or is gone, or is there again, the language services know something else
    than before (SYNTAX-083). The host says so once for a message, however many files it names. When all named files have
    the text that was read last, it says nothing.
  - What is told while a solution is being loaded holds for the loaded solution too.
- **DIAG-016** — **Rustide tells the host of the files that it wrote, made, replaced or deleted itself**, once that is done and never before:
  - Replace in Files, and undoing and redoing it as a whole: the files that were really written. One that could not be
    written is not named;
  - Git operations: every file that the operation changed in the working folder, whichever command did it, also when it
    stopped at conflicts or failed after a part of its work. The host is told at the latest when the state that is
    read after the operation is there. An operation that changes no such file, such as staging or
    committing, tells nothing.
    How the files are found is a decision of 2026-12-26: from the commit and the changed files that Git names before and after
    the operation, the files in which the two commits differ, and the length and the time of the files that had changes
    before. No text of a file is read or compared, so line endings and filters do not matter. A file that a hook of the user
    writes during a commit is found this way too. With more than 5,000 files with changes before the operation, all
    of those are named, changed or not, so that the operation does not wait for looking at them; the host finds
    that they have the same text. Not found are files that Git ignores before and after, and files of another repository
    inside this one;
  - operations of the Solution Explorer: renaming and moving name the old path and the new one, deleting the path that is gone,
    and pasting the files that were replaced or made. A new item of a project is told by the message of FILEOP-192, and needs
    no other;
  - the choice of a version of a file whose saving was interrupted, when it writes a file that is not open;
  - an interrupted save that Rustide finishes by itself while a solution opens or after that (FILECMD-044), unless the
    solution file has not been read yet: the host cannot have read any file of the solution then. A file that is there
    again because of it joins its projects as OUTSIDE-066 says (decision, 2026-12-26).

  Documents that are open for the language host are left out, since it has their text from the editor: saving one tells
  nothing. After Save As the document is open under its new path, and the host gets its text by being told that it was
  opened, so a file that was replaced this way is not named either.
  Files are named whatever their ending is, since only the host knows what belongs to a project. Telling never waits for the
  host (AGENTS.md rule 24). Without a running host nothing is told and none is started. Nothing is kept for a host that
  is started again: it reads all files anew.
- **DIAG-017** — **Project files are not covered.** A project or solution file, `Directory.Build.props`, `Directory.Packages.props` or an
  `.editorconfig` file may be named like any other, and the host ignores it: what it says counts once the solution or the
  project is loaded again, which Rustide does by itself after a Git operation (OUTSIDE-070, OUTSIDE-073). Changes that
  other programs make are not noticed either. A watcher of the disk that comes later sends the same message.

### The lines (stage 1)

- **DIAG-022** — **A wavy line** runs under the text of each diagnostic (documented). On a place of several lines it runs under each
  of them, from the first character of the line that is not white space to the last one (decision). It stays directly under the
  text at every line spacing (LINESPACE-002), and does not go down with the bottom of the row (decision, 2026-12-25).
- **DIAG-023** — **An empty place**, or one that holds only white space or a line break, is shown in the character cell that begins at
  the place, one cell wide, whether a character stands there or not: behind the last character of a line, and in the first cell of an
  empty line (observed 2026-12-28).
- **DIAG-027** — **What is missing at the end of the file** is missing behind its last text (observed 2026-12-28). An empty place that has
  only white space and line breaks before it back to that text, and nothing behind it, is therefore moved to directly behind the text:
  for the line, the box, the state and the entry of the Error List alike. So a `}` that is missing after `{ {` is shown at that line
  and not on an empty last one. A file without any text keeps the place.
- **DIAG-024** — **Colors** are tokens of our own: errors THEMEDARK-590, warnings THEMEDARK-591, messages THEMEDARK-592. Where several
  diagnostics cover the same text, only the line of the worst is drawn: an error over a warning, a warning over a message.
  Two of the same severity give one line (decision).
- **DIAG-025** — The lines are drawn only for the rows in view (AGENTS.md rule 24). Selection, marks and fading do not change them
  (SYNTAX-090). They take no room, so no text moves. Text in a collapsed region has none (decision).
- **DIAG-026** — Both panes of a split editor and an embedded editor of a definition show the lines of their document (decision).

### The box (stage 1)

- **DIAG-030** — When the pointer rests on text that has a line, the box of the symbol (SYMINFO-001) tells every diagnostic there, the worst
  first and then in the order of DIAG-041, each in a section of its own behind those of the symbol: the id, a colon, a space and the message,
  such as `CS0103: …` (decision). The section's kind is `diagnostic`.
- **DIAG-031** — Where there is no symbol, or the language host cannot tell about it, the box has the diagnostics alone. Its `kind` is `null`, and its `start`
  and `end` are those of the smallest place among them (decision). It opens after the same rest and does not wait for the host: the
  symbol's sections come before those of the diagnostics when they arrive. When the pointer has rested on the text already and no box is
  open, because nothing was known of it, an answer that finds something there opens the box without a movement of the pointer; so it is
  for `edit.quick-info` while it waits for the symbol (decision, 2026-12-25).
- **DIAG-032** — What applies to the box of a symbol applies here: when it closes, its place and its look (SYMINFO-002, SYMINFO-003, SYMINFO-020 to
  SYMINFO-022). It also closes when a new answer changes the diagnostics there (decision). `edit.quick-info` opens it at the
  caret. The option of SYMINFO-030 switches it off for the pointer.
- **DIAG-033** — Text that counts as having a line is the text over the line as it is drawn, so an empty place can be reached at the
  character of DIAG-023. The box shows at most the first 1,000 characters of a message, then "…", and at most ten
  diagnostics (decision).
- **DIAG-064** — **The id is a link** (observed in 2026-12-25-02-58-02.png). In the box, the id of a diagnostic that has a help address (the one of QUICKACT-010) is drawn in
  the color of links, without the colon behind it. A click opens that page through a command of its own, `edit.open-diagnostic-help` with the `id`, which needs the same permission of an agent as `edit.open-quick-action-help`, and
  closes the box. Without an address that can be opened the id is plain text. The message wraps as it does without the link.

### Setting and state (stage 1)

- **DIAG-035** — **The setting** `editor.show-error-squiggles`, on by default (the operator's value), is the row "Show error squiggles" of
  Text Editor > General (OPTEDITOR-001). It hides the lines and nothing else (decision): asking, the box and the state go on, so the lines
  are there at once when it is switched on again. It takes effect at once in all open editors. Agents may change it.
- **DIAG-036** — **The state** of a document has `diagnostics`, whatever the setting says: `{ items: [{ start, end, id, severity, message,
  helpAddress }], omittedCount, isSyntaxOnly, isCurrent }`, with places in bytes of the current text and in the order of DIAG-041. `helpAddress` is `null`
  when there is none. The whole field is `null` until the first answer, so that an agent can tell "nothing is wrong" from "not
  known yet". `isCurrent` says whether they are the answer for the current text and for what the
  language services know now: it is `false` from an edit until the next answer (AGENTS.md rule 61).

### Messages to the language host (stage 1)

They come with version 17 of the protocol (AGENTS.md rule 26).

- **DIAG-040** — `diagnosticsRequest` has `requestId`, `path` and `version`.
- **DIAG-041** — `diagnosticsResponse` has `requestId` and an `outcome`, whose `kind` is one of:
  - `completed`, with `diagnostics`, `omittedCount` and `isSyntaxOnly` (DIAG-007);
  - `cancelled`, also for a version that the host does not have and for a document that is not open;
  - `failed`, with a `message`.

  Each of the `diagnostics` has `start` and `length` in UTF-16 units, `id`, `severity` (`error`, `warning` or `message`),
  `message` and `helpAddress`, which is `null` when there is none. No field is ever left out. They come in the order of the text; of two that start at the
  same place the longer is first, then the worse, then the one whose id comes first.
  Every request is answered exactly once, a cancelled one too.
- **DIAG-042** — **Limits** (decision). They hold on both sides: the host keeps to them, and the frontend applies them again to what it gets.
  - An answer has at most **1,000** diagnostics. Of more, errors are kept before warnings and warnings before messages, and of the
    same severity those that come first in the text. `omittedCount` is the number of those left out by the host; the frontend adds what it
    leaves out for this limit.
  - A message has at most **10,000** UTF-16 units. A longer one is cut, not inside a character, and ends with "…", which
    counts.
- **DIAG-043** — **Hostile answers** (AGENTS.md rule 26). The frontend leaves out a diagnostic whose place does not fit the text of its version, because
  it ends past the text or lies inside a character, and keeps the others; these do not count as omitted. A help address that does not
  start with `http://` or `https://` is `null`. An answer nobody asked for is ignored.
- **DIAG-044** — **`sourceFilesChangedNotification`** (decision, 2026-12-25) has `paths`, the absolute paths of files that were changed, made,
  replaced or deleted on the disk (DIAG-015). It comes with version 20 of the protocol and has no answer.
  - A message has at most **1,000** paths. More go in several messages, in the same order. Each path is named once, and
    for no path no message is sent. The frontend leaves out paths that are not absolute.
  - The host ignores a message with more than 1,000 paths, a `null` among them or an unknown field, writes that to its diagnostic
    output, and goes on. A message with no path does nothing.
  - A path that is relative, empty, too long for the operating system, has characters that no path may have, or is outside the
    solution is ignored, and the others of the message count. A path that is named twice counts once.
  - The thread that reads the messages does not read the named files, so thousands of messages do not hold up
    a request.

### The Error List (stage 2)

- **DIAG-050** — The diagnostics of open documents are entries of the Error List with the source "Live Analysis" (ERRORLIST-050). They come from the same
  answers as the lines, through the extension point for entries, and nothing is asked for a second time. The setting of DIAG-035 does
  not touch them.
- **DIAG-051** — An answer replaces the live entries of its document and no others. They move with edits as the lines do (DIAG-020), and go when the
  document is closed (decision: a file that is not open has only the entries of the build). Opening or closing a solution takes away only the
  entries of documents that it closes; those of documents that stay open stay (decision, 2026-12-28; ERRORLIST-036 is about the build's). While the list is empty and nothing was
  built, it says what ERRORLIST-005 says, since only the open documents were looked at (decision, 2026-12-27).
- **DIAG-052** — **One error, one entry** (decision). A live entry and one of the build are the same when severity, code and file are equal and
  both begin on the same line of the current text (ERRORLIST-033). The project of a live entry is that of its file, or none when the file
  is in several. The text is not compared, since languages and versions of
  the compiler differ. The live entry is shown, and the build's is hidden, not removed. Files are equal as the document well has it, so on
  Windows other capitals in the path are the same file (decision, 2026-12-28).
- **DIAG-053** — **The build's entries give way** (decision). While a document has an answer for its current text with meaning, the entries of the build
  for it that the C# compiler made (`CS` and digits) are hidden: what the compiler says now is newer. All others stay, such as
  those of analyzers and of MSBuild, and so do all of a file whose diagnostics are only those of syntax (DIAG-007) or were cut off by the limit of
  DIAG-042. An edit does not bring them back: an answer that has moved with the text counts until the next one, so that the list does not
  flicker with every key (decision, 2026-12-27).
- **DIAG-054** — When the document is closed, the entries of the build are shown again as ERRORLIST-033 has them.
- **DIAG-055** — The Source box chooses "Build + Live Analysis" (the default from this stage on), "Build Only" or "Live Analysis Only". DIAG-052 and DIAG-053
  hide something only with the first; "Build Only" shows all entries of the build. The counts are those of what the source shows. The
  choice is made with `error-list.select-source`, whose `name` is one of the three, is `shownSources` in the state of ERRORLIST-060, and
  holds until Rustide ends (decision, 2026-12-27).
- **DIAG-056** — Live entries come at most four times a second into the list and keep the selection, as those of a running build do (ERRORLIST-032).
  The limits of ERRORLIST-041 count both sources together, and what a build found is left out last.

## Measurements

| Item | Value | How measured |
|---|---|---|
| Place of a missing `;` | the `}` behind it on the same line; empty at the end of the line otherwise | Roslyn 5.12.0 with texts of our own |
| Place of a missing `}` at the end of the file | empty, at the end of the text, and reported twice | the same |
| Longest message seen | 20,049 characters, for a name of 20,000 | the same |

## Edge cases

- An empty document has no diagnostics. A document that is not C# at all has many, by the rules above.
- A diagnostic of a whole file, such as a missing `*/`, begins where the comment begins or ends, as the compiler says; Rustide does not
  move it.
- A line that holds only a line break has no visible character, so DIAG-023 gives it the width of one.

### Marks and indicator (stage 3)

Observed 2026-12-28; sizes and colors under question 6.

- **DIAG-060** — **The vertical scroll bar** has a mark at its right edge, 5 x 6 px, for each line with a diagnostic, at the place that matches the
  line as for the other marks (EDITOR-037, EDITOR-038). A line with several has the mark of the worst. The marks move with the text as the
  lines do (DIAG-020). They are there whether the lines are shown or not (decision). In a long file they are found again only when
  diagnostics or lines have changed, never for each frame (AGENTS.md rule 24).
- **DIAG-061** — **The file health indicator** (EDITOR-045), in the lower bar right of the zoom box, shows the green check and "No issues found" when the
  document has neither errors nor warnings. Otherwise it shows the error glyph with their number, the warning glyph with theirs, a 0 too,
  and an arrow up and one down. Messages are not counted. Until the first answer (DIAG-036) it shows nothing, since nothing is known yet
  (decision). When diagnostics were left out (DIAG-042), a "+" stands behind each number that can be too small, such as "1000+", and its
  tooltip says so (decision, 2026-12-28). A click on the numbers shows the Error List. Its tooltips tell the numbers and the keys in our own words.
- **DIAG-062** — `edit.next-issue` (Alt+PgDn) and `edit.previous-issue` (Alt+PgUp), also the arrows, put the caret at the start of the next or
  previous error or warning in the order of the text, and go round at the ends. The severity of the one that was reached has a frame in the
  indicator until the caret moves on. With nothing to go to, the status bar says so (decision).

## Out of scope

- Links in the box that fix the problem, the light bulb, and opening the help from the box.
- Diagnostics of files that are not open, and those of other languages.
- Analyzers and their settings "Run background code analysis for" and "Show compiler errors and warnings for" (OPTCSHARP-004): stage 5.

## Open questions

Questions 1 to 6 were asked and answered by observation on 2026-12-28, in two console projects of our own: one whose `Program.cs` has
top-level statements, one with a class and `Main`. Dark theme, display scale 100%, editor zoom 100%, a character cell of 7.7 x 17 px. The
captures are in `plan/inspiration/observer-2026-12-28/`. Other programs were working on the computer, so every time is an upper limit; each
was taken three times unless it says otherwise. What differed from the requirements is said here; DIAG-011,
DIAG-020 and DIAG-023 follow the observation since, and entries keep moving at once with their text (DIAG-051), which is better.

1. What do a letter, `{` and `{{` give on an empty last line?
   **Observed 2026-12-28:**
   - *A letter alone* (`x` on the last line): three rows, CS0246 (the type or namespace is not found), CS1001 (identifier expected) and CS1002
     (`;` expected), all on that line. One continuous line under `x` and under the empty cell behind it, 16 px in all
     (2026-12-28-00-18-45.png).
   - *`{` typed*: a `}` comes by itself and the caret stands between them, with spaces: `{ }`. *The second `{`* gets its own `}` too: `{ { } }`.
     Nothing is wrong then, so **no line and no row** (2026-12-28-00-18-51.png). On an empty line between statements the pairs came in the
     same way, and the second one was put on a line of its own and indented (2026-12-28-00-19-25.png, closing braces deleted there).
   - *The closing braces deleted*: `{ {` gives **one** row, CS1513 (`}` expected), although two are missing, and one line, one cell wide,
     **directly behind the last `{`** (2026-12-28-00-19-07.png). With `{ { }` it is the same, behind the space that ended the line. With one or
     two empty lines after `{ {` line and row stay at the line of the last `{`: line 6, not the last line of the file
     (2026-12-28-00-19-13.png). A `{` alone in an otherwise empty file has it too, in line 1.
   - *`{` `{` in the middle of the file*, unclosed: line and row are at the last text of the file, however far away: behind the last
     statement with top-level statements (2026-12-28-00-19-25.png), behind the last `}` in the file with a class. Nothing is marked at the
     braces that were typed. In the class file a method behind them became a local function and got the warning CS8321, line 13
     (2026-12-28-00-25-01.png).

2. How does an error at an empty place look?
   **Observed 2026-12-28:** as a line **one character cell wide, in the cell that begins at the place**, whether something stands there or not.
   - *At the end of a line with text*: in the empty cell behind the last character, 8 px wide with its soft edges, from x 289 to 297 where
     `=` ends at 288 (2026-12-28-00-33-06.png). It is never drawn under the character before.
   - *Before another character*: under that character, such as the `;` of `Console.WriteLine(count;`.
   - *On an empty line*, which is the end of the file: under the first cell of that line, from the text's left edge (`#region a` without its
     end and one line break behind it: 2026-12-28-00-20-49.png). At the end of the file behind text: behind the text (2026-12-28-00-20-46.png).
   - *Shape*: 3 px high, a wave of 6 px length, soft edges, 2 px free below the baseline's lowest pixel row; strongest pixel of an error
     `#cf3731`, of a warning `#7db56a`. The same height and distance as under words.
   - **Differs from DIAG-023**, which puts it under the character before it. For an empty line the two agree.

3. Where are the usual slips marked, and with which rows?
   **Observed 2026-12-28:** each row has the glyph, the code, the message, the project, the file's name and the line.

   | Slip | Rows | Line under | Capture |
   |---|---|---|---|
   | last `}` of the file missing | CS1513, on the line of the last text (18), not on the empty last line (19) | the cell behind the last `}` that is there | 2026-12-28-00-21-33.png |
   | `)` missing: `Console.WriteLine(count;` | CS1026 | the `;` | 2026-12-28-00-21-46.png |
   | `]` missing: `new int[3;` | CS1003 for `,`, CS0443, CS1003 for `]` | the `;`, one line for all three | 2026-12-28-00-21-59.png |
   | `;` missing at the end of a line, code on a later line | CS1002, on the line where it is missing | the cell behind the `)` | 2026-12-28-00-22-11.png |
   | closing quotation mark missing: `("Hello);` | seven: CS1010 and CS1003 on that line; CS1525, CS1003, CS0103 and CS1026 on the next line with code; one more below the visible part, not read | the quotation mark alone; the cell behind the end of the line; `int`, `count` and `;` two lines below; the use of `count` | 2026-12-28-00-25-19.png |
   | one `}` too many inside a class | CS1519 | that `}` | 2026-12-28-00-22-23.png |
   | one `}` too many after top-level statements | CS1022 | that `}` | 2026-12-28-00-25-33.png |
   | unknown name `countx` | CS0103 | the name | 2026-12-28-00-22-51.png |
   | unknown type `Boat b = null;` | CS0246 | the type | 2026-12-28-00-23-07.png |
   | unknown member `Shells.Size(3)` | CS0117 | the member's name | 2026-12-28-00-23-23.png |
   | wrong argument `Shells.Count("a")` | CS1503 | the argument | 2026-12-28-00-23-39.png |
   | one argument too many | CS1501 | the method's name | 2026-12-28-00-23-55.png |
   | `return` missing | CS0161, on the line of the declaration | the method's name | 2026-12-28-00-24-12.png |
   | `int a = "b";` | CS0029 (and the message IDE0059) | the string | 2026-12-28-00-24-29.png |
   | `int total =` at the end of the file | CS1733, CS1002 | the cell behind `=` | 2026-12-28-00-25-47.png |
   | the same before a `}` on the next line | CS1525, CS1002 | the cell behind `=` | 2026-12-28-00-33-04.png |
   | `Console.` at the end of the file | CS1001, CS1002 | the cell behind the point | 2026-12-28-00-26-02.png |
   | `Console.WriteLine(` at the end of the file | CS1026, CS1002 | the cell behind `(` | 2026-12-28-00-26-17.png |

   Every error of the compiler had its row, also several at one place. The list was sorted by severity, then file and line. While an error
   stood in the file, messages of analyzers sometimes were missing from the list; why was not looked into.

4. When do line and row come and go?
   **Observed 2026-12-28**, counted from the last key:

   | What | Line in the text | Rows | Number on the button |
   |---|---|---|---|
   | an error appears (`x`) | 0.85 to 1.0 s | 1.7 to 1.9 s | about 0.5 s after the rows |
   | an error appears (`}` deleted) | 0.5 to 0.6 s | 1.5 s | 2.0 to 2.1 s |
   | it is repaired | under deleted text at once, the rest after 0.5 to 0.7 s | 1.55 to 1.65 s | up to 2.2 s |

   - **While typing goes on nothing new comes** (keys 0.15 s apart for 2.8 s; tried once): the first line came 0.7 s after the last key, the
     rows 1.7 s after it.
   - **Old lines stay and move with their text at once**: three line breaks typed at the top moved line and text together. **The Line column
     does not follow at once**: it kept the old number for at least 1 s and was right within 3 s, with the next answer
     (2026-12-28-00-29-35.png, 2026-12-28-00-29-36.png, 2026-12-28-00-29-38.png). Differs from DIAG-051, where entries move as the lines do.
   - Letters typed at the end of a marked word get no line until the next answer; deleted ones take their part of the line away. As DIAG-020
     has it.
   - **An empty place moves behind what is typed at it**: with `{ ` and the line behind it, typing `}` moved the line one cell to the right in the
     same moment, until the answer took it away; behind `q` it went along with every letter typed. **Differs from DIAG-020**, where an empty
     one stays and the typed text comes behind it.

5. What does an edit here do to the errors of another file? (Boxes "Entire Solution" and "Build + IntelliSense".)
   **Observed 2026-12-28:** a method was renamed by hand in one file; two others of the project used it.
   - *The other file open*, in a tab that was not in front: its error came into the list by itself, 6.1 to 6.2 s after the key, and went 7.7 s
     after the repair (three times each), without the tab being shown. Not there after 3.5 s (2026-12-28-00-30-14.png, 2026-12-28-00-30-23.png).
     Differs from DIAG-011, where a hidden document is asked for again only when it is shown.
   - *The other file closed*: nothing, also after 11 s, although the scope is the whole solution.
   - *Opened*: line and row were there within 4 s, beside those of the other open file (2026-12-28-00-30-28.png). *Closed again*: its row was
     gone within 3 s, and did not come back (2026-12-28-00-30-31.png). As DIAG-051 has it. No build was made in this round.

6. Several at one place, the marks in the scroll bar, the indicator.
   **Observed 2026-12-28:**
   - *An error and a warning on the same word*: only the error's line is drawn, as DIAG-024 has it; both have a row. The box at the pointer has
     the symbol, then CS0101 (the error), then CS8981 (the warning), each a paragraph with the code as a link, then "Show potential fixes"
     (2026-12-28-00-33-23.png).
   - *Two errors at one empty place*: one line; the box, opened with the pointer on that empty cell, has both in the order of the list and no
     symbol (2026-12-28-00-33-27.png).
   - *Scroll bar*: a mark of 5 x 6 px at the bar's right edge for each marked line, at the line's height in the file: error `#fc3e36`, warning
     `#95db7d`, message `#a5a5a5`. The line with an error and a warning had the red one only. No tooltip came on a mark within 1.5 s.
   - *Indicator*, in the editor's lower bar right of the zoom box: with nothing wrong the green check and "No issues found"; otherwise the
     error glyph with the number of errors, the warning glyph with that of warnings (a 0 is shown too), an arrow up and an arrow down. The
     numbers are those of this file; messages are not counted. The tooltip on the numbers says how many errors and warnings there are and
     that a click goes to the Error List (2026-12-28-00-33-06.png); the arrows' tooltips name Alt+PgUp and Alt+PgDn.
     An arrow puts the caret at the start of the previous or next error or warning, in the order of the text, and goes round at the ends:
     up from line 1 went to the last one. The severity of the one reached gets a frame in the bar (2026-12-28-00-32-28.png,
     2026-12-28-00-32-30.png, 2026-12-28-00-32-31.png). **There is no menu**: neither a left nor a right click opened one.
7. Where does F8 go when the entry it stands at is gone?
   **Observed 2026-12-29** (captures in `plan/inspiration/observer-2026-12-29/`), with the Error List sorted as it
   comes, errors before warnings. F8 keeps the selection of the Error List as its place, not the caret: from the last
   entry it went round to the first.
   - **Repaired:** F8 stood at an error in line 25; the text was mended. The entry went, and the entry that took its
     place in the list, an error in line 26, was the selected one at once; the caret stayed in line 25
     (2026-12-29-18-11-45.png). F8 then went to the entry *after* that one, a warning in line 15
     (2026-12-29-18-11-49.png). So the error in line 26, which nobody had been shown, was passed over.
   - **Replaced:** at an error in line 20 a slip was typed that made two other errors in the same line of it. F8 stayed
     in that line, at the second of the two as it seems, and the next F8 went to line 25 (2026-12-29-18-11-20.png,
     2026-12-29-18-11-25.png, 2026-12-29-18-11-27.png, 2026-12-29-18-11-28.png).
   - F8 puts the caret before the marked text and gives the marked text a blue ground; it selects nothing, so typing
     does not replace it.
   - *Settled 2026-12-29:* ERRORLIST-027. The selection moves as observed, but F8 then goes to the entry that has taken
     the place and does not pass it over.
