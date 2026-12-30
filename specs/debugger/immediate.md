# Immediate window

Observed in: Visual Studio 2022 (17.14), Windows 10, Dark theme, 100% display scale, with a small console program of our
own for .NET 9
Observer: agent session, 2026-12-25
Sources: observation only

## Summary

The Immediate window is a sheet of text in which one types an expression or a statement of the program's language, and
Enter runs it in the paused program and writes the answer below. This spec covers typing, answers and history. Values in
lists are [variables.md](variables.md).

Each requirement names its stage and its source: **observed**, **inferred** or **decision** (a choice of this project).
In the examples the program is paused with `depth` 4, `name` "Tamsel" and a list `gates` of 3, 5 and 8.

## Requirements

- **IMMEDIATE-001** (stage 1) — **Opening.** Debug > Windows > Immediate (Ctrl+D, I) opens a tool window titled
  "Immediate Window", at the lower edge, with the caret in it (observed; Ctrl+Alt+I does the same). It has no toolbar.
- **IMMEDIATE-002** (stage 1) — **A sheet of text** (observed): what was typed and what was answered stand below each
  other in the editor's font, without colors, line numbers or word wrap. New input goes to the last line.
- **IMMEDIATE-003** (stage 1) — **Enter** runs the last line. The answer begins on the next line, and the caret goes to
  a new empty line below it, which stays in view (observed). A question mark in front, `? name`, changes nothing
  (observed): the debugger does not get it, nor white space around the line (decision). Enter runs the last line
  wherever the caret is. A line of nothing but white space or a question mark runs nothing and is emptied (decision).
- **IMMEDIATE-004** (stage 1) — **Answers** (observed):

  | Input | Answer |
  |---|---|
  | `depth` | `4` |
  | `? name` | `"Tamsel"` |
  | `gates` | `Count = 3`, then one line for each element, indented by four spaces: `[0]: 3` |
  | `Double(depth)`, a method of the program | `8` |
  | `depth = 9` | `9`; the variable has the new value |
  | `int extra = 5;` | a sentence that there is no value; the variable can be used in later lines (the second half inferred) |
  | `nothing` | the compiler's message, `error CS0103: ...` |
  | `int.Parse("x")` | the type of the exception, then its properties, one in each line, indented |

  The pinned debugger answers some of these in another way, and that is what stands in the sheet (IMMEDIATE-005,
  measured on 2026-12-26 with netcoredbg): `gates` is its type with its fields and properties instead of the count and
  the elements; `depth = 9` and `int extra = 5;` are refused with a message of the debugger; the message for `nothing`
  has no number; `int.Parse("x")` is refused with an error number, while an exception that a method of the program throws
  comes with its type and its properties.
- **IMMEDIATE-005** (stage 1) — **What the debugger gives is written unchanged**, an object with its members one level
  deep (inferred from the exception), and at most 100 of them, then a line with the number of the others, or, when 100
  came and the debugger does not say how many there are, that there can be more (decision). If
  the pinned debugger cannot do something, such as declaring a variable, its message stands there (decision, AGENTS.md
  rule 30). What the debugger must not get (DEBUGRUN-151) is answered with our own reason in the same way. Of a line with more than 10,000 characters the sheet has the first 10,000, and a line below says how many
  more there are, as other views do with very long lines (decision, 2026-12-26). An answer is made ready away from the
  UI thread, and its input counts as awaited until it is written (IMMEDIATE-012). No answer, however long, holds the UI
  thread up for more than a frame (16 ms), and no key does with the caret in it.
- **IMMEDIATE-006** (stage 1) — **History** (observed). Up in the last line brings the input before, each further Up an
  older one; Down goes the other way (inferred). Esc empties the last line. The last 1,000 inputs are kept, and one that
  is the same as the newest is not added again. With the caret above the last line, Up and Down move it (decision).
- **IMMEDIATE-007** (stage 1) — **Completion** (observed). While typing, the list of the editor opens with the names
  that are known at the place where the program is paused, also after a period. It opens without a chosen row: Enter
  closes it and leaves the text as typed, and a second Enter runs the line; Esc closes the list and leaves the text. Tab
  takes the marked row (inferred). In Rustide one Enter runs the line while no row was chosen with the arrow keys
  (decision: two are a nuisance). IMMEDIATE-030 to IMMEDIATE-037 have the details.
- **IMMEDIATE-008** (stage 1) — **Text above the last line** can be selected and copied, but not changed. Typing on an
  earlier input copies that input to the last line and goes on there (observed). In Rustide a click on an answer and
  typing goes on in the last line, without copying the answer (decision; the product copies that line too).
  - All of these are decisions: the copied input takes the place of what was in the last line, and the caret stays at
    the same place in it. After a click on an answer, typing goes on at the end of the last line. Backspace and Delete do
    nothing above the last line. Of a selection that begins above the last line, typing, Cut, Backspace and Delete
    replace or remove the part that is in the last line, whichever end of the selection the caret is at. When it ends at
    the very start of the last line, that part is empty: typed or pasted text goes to that start, and the others do
    nothing.
  - Typed or pasted text that the command of IMMEDIATE-022 would refuse for its characters or its length is not taken,
    and the status bar says why.
- **IMMEDIATE-009** (stage 1) — **Context menu** (observed): Cut "Ctrl+X", Copy "Ctrl+C", Paste "Ctrl+V"; Clear All. A
  semicolon stands for a separator. Clear All empties the sheet and leaves the history, and the last line
  with the caret where it is (all but the first of these are decisions). Shift+F10 and the menu key open the menu at
  the caret (CTXMENU-010).
- **IMMEDIATE-010** (stage 1) — **After the session** the text stays, and the window can be opened (observed). In the
  product, input without a session builds and starts the program, runs the line in it and ends it again: `1+1` was
  answered with `2` after some seconds, and the caret of the editor had moved to the beginning of `Main` (observed).
  Rustide does not start a program without being asked: the answer is a sentence that a paused program is needed
  (decision).
- **IMMEDIATE-011** (stage 1) — **While the program runs** Enter answers with a sentence that it has to be paused
  (decision).
- **IMMEDIATE-012** (stage 1) — **An evaluation that takes long** never blocks the window (AGENTS.md rule 24). The last
  line cannot be run again until the answer is there; Esc gives the evaluation up, and VARIABLES-050 has the limit of
  time (decision). The limit is that of the connection to the debugger (DEBUGRUN-026); there is no other one. While an
  answer is awaited, the first Esc gives it up and only the next one empties the last line. The sheet says that it was
  given up, and that what follows was not run (decision).
- **IMMEDIATE-013** (stage 1) — After each input the variables windows are read again, since it may have changed values
  (decision).
- **IMMEDIATE-014** (stage 1) — **Commands and state** (AGENTS.md rules 22, 61 and 63; decision). Everything works
  without a window. `debug.evaluate-immediate` takes a text and runs it as Enter does; the state has the answer. The
  state has the text of the sheet, in parts when it is long. At most 10,000 lines are kept, and at most 32 MiB of text
  unless a single line has more. What somebody has scrolled to stays in view when an answer comes; the last line stays
  in view when it was. IMMEDIATE-020 to
  IMMEDIATE-029 say which commands and fields there are, and what of it is for agents; IMMEDIATE-036 has those of
  completion.
- **IMMEDIATE-038** (stage 1) — **All lines of one text run in one place** (decision, 2026-12-26): in the pause and in the
  call in which the first of them ran, for a person's text as for an agent's. When another call is chosen meanwhile, the
  lines behind still run in the first one. When the program has run on meanwhile, also when it is paused again by then,
  they are not run, and the sheet says so as for any line that cannot be run.
- **IMMEDIATE-039** (stage 1) — **Several lines pasted with the caret above the last line** (decision, 2026-12-26) are run
  with what stands in the last line, as if the caret were at its end, or in the place of what is selected of it
  (IMMEDIATE-008). An earlier input that the caret is on is not copied then, because that would run it again without
  anybody having pressed Enter.

### Commands, state and agents

An input runs code in the program, and the sheet holds what the program holds. All of these are decisions of 2026-12-26.
They need no new permission: the descriptions of those named here cover them (MCPOPTIONS-022, MCPOPTIONS-037).

- **IMMEDIATE-020** (stage 1) — **Commands.** "The last line" is the one that a person types in.

  | Id | Arguments | What it does | An agent needs |
  |---|---|---|---|
  | `view.immediate` | | shows the window | nothing |
  | `debug.evaluate-immediate` | `text` | runs the text, one input for each of its lines, and leaves the last line as it is | Read Program Output and Run Programs |
  | `immediate.cancel-evaluation` | | gives up the evaluation whose answer is awaited (IMMEDIATE-012), and the lines behind it | Run Programs |
  | `immediate.set-last-line` | `text` | puts one line of text in the place of the last line, as typing does | not possible, user only |
  | `immediate.run-last-line` | | Enter (IMMEDIATE-003) | not possible, user only |
  | `immediate.previous-input`, `immediate.next-input` | | Up and Down (IMMEDIATE-006) | not possible, user only |
  | `immediate.clear-last-line` | | empties the last line, as Esc does; an empty one stays so | not possible, user only |
  | `immediate.cut` | | Cut, in the last line | not possible, user only |
  | `immediate.paste` | | Paste, into the last line; several lines are run | not possible, user only |
  | `immediate.select-all`, `immediate.copy` | | select the whole sheet; Copy | Read Program Output |
  | `immediate.clear` | | Clear All | Discard Unsaved Work |

  Each names what it needs from the moment it is registered. The last line and the history are the person's: an agent
  has `debug.evaluate-immediate` for what they are for, and never puts words into a line that the person is about to
  run.
- **IMMEDIATE-021** (stage 1) — **State** `debug.immediate`, a long one (LONGSTATE-001) with the list `lines`. Always:
  `isShown`. The rest is as sensitive as the rows of VARIABLES-070:
  - `lines`, each with `text`; `kind`, which is `input`, `answer`, `error` (why the input was refused: the debugger's words, or ours by DEBUGRUN-151) or
    `message` (a sentence of Rustide's own); `input`, the number of the input that the line belongs to; and
    `isFromAgent`, whether that input came from an agent;
  - `lineCount` and `firstLine` (LONGSTATE-020), and `removedLineCount`, how many older lines are not kept any more;
  - `lastLine`, the text of the last line, which is not among `lines`;
  - `isEvaluating`, whether an answer is awaited or a line of the same text is still to be run;
  - the `contextMenu` with `isContextMenuOpen`.

  There are no other fields, but for the one of IMMEDIATE-036, which no agent gets. Inputs are numbered from 1 on, and
  no number is used twice before Rustide ends, also after Clear All.
- **IMMEDIATE-022** (stage 1) — **What the command answers.** `debug.evaluate-immediate` returns at once, with the
  number of its first input as that of the operation; the following lines have the numbers after it. The answer is in
  the state, under that number: Rustide holds no command back until the program has answered (DEBUGRUN-079). Neither the
  result of the command nor the status bar repeats anything of the input or of the answer.
  - It needs both permissions because its answer is something that the program holds, as for `variables.toggle-row`
    (VARIABLES-069). With only one of them nothing is run.
  - The permissions are looked at before anything else (MCPOPTIONS-040): the refusal is the same whatever the text is
    and whether or not there is a session.
  - Then it fails, for a person too: when the program is not paused, with the state's word as DEBUGRUN-075 says; while
    an answer is awaited; when the text has nothing but white space; when it is longer than 65,536 characters; and when
    it has a control character other than a tab or a line break (LF, CRLF or CR), a mark that turns the direction of
    writing, or one of the separators U+2028 and U+2029, because the sheet could then show something else than what is
    run.
  - Whenever it fails, the debugger was asked nothing, and the sheet, the last line and the history are as before. Enter
    in the window is another matter: there the sheet says why (IMMEDIATE-010, IMMEDIATE-011).
- **IMMEDIATE-023** (stage 1) — **What is withheld.** An agent without **Read Program Output** gets `isShown` and
  `withheld`, which names the permission, and nothing else: no text, no number that tells how much there is, not whether
  an answer is awaited, and not whether there is a session. No other state and no result of a command tells it either.
  Text of the sheet that gets into a search box is withheld there as that of the output "Debug" (DEBUGRUN-082).
- **IMMEDIATE-024** (stage 1) — **Paused in a file that an agent may not use**, because it is outside its folders or in
  a closed one (MCPOPTIONS-054, MCPOPTIONS-059). The sheet follows Locals: what the program holds is told to an agent
  with Read Program Output, wherever the program is paused, and to no other (DEBUGRUN-117). That holds for the state and
  the command alike, for what a person typed there, and also after the program has gone on to another file. The place
  itself is told to nobody who may not know it: no line, message or refusal of Rustide's own names the file, the line or
  the call that an input was run in. Should Locals one day withhold more there, the sheet withholds the same, for each
  input by the place in which it was run.
- **IMMEDIATE-025** (stage 1) — **Switched off while an answer is awaited.** What was started goes on (MCPOPTIONS-041).
  The answer comes into the sheet as always, because the input has run and the person has to see what it did. An agent
  gets it only if it may read at the moment when it reads.
  - Before each further line of the same text the permissions are looked at again. When Run Programs or Read Program
    Output is off by then, MCP is off or the agent's connection has ended, that line and those behind it are not run.
    The sheet shows the first of them as an input of the agent, and below it a `message` that says that it and what
    follows did not run and why; for a permission it names the permission.
- **IMMEDIATE-026** (stage 1) — **Which inputs came from an agent.** Behind such an input stands the remark "by an AI
  agent", in the dimmer text color. It belongs to the line and not to its text: it cannot be selected and is not copied,
  and no text that a program or an agent writes can pose as it. In the state it is `isFromAgent`. An agent's
  input that the person copies to the last line by typing on it (IMMEDIATE-008) is the person's own.
- **IMMEDIATE-027** (stage 1) — **History and completion are the person's.** No state tells an agent the inputs that Up
  would bring, nor the completion list of the sheet, whatever its permissions. The inputs of agents do not come into the
  history: Up and Enter never run what an agent wrote.
  - **Completion runs nothing.** The names come from the language service, and the debugger is asked nothing for them,
    also behind a period: a property runs only when the line is run.
  - The commands `completion.*` do nothing in the list of the sheet for an agent. They fail as if no list were open.
  - An agent cannot have the list opened either (IMMEDIATE-036), and there is no permission for it: the names are those
    of the code, which an agent reads in the files that it may use.
- **IMMEDIATE-028** (stage 1) — **Clear All by an agent** takes away what a person typed, and nothing brings it back. So
  it is dangerous (AGENTS.md rule 63) and needs Discard Unsaved Work, as Clear All of the Output window (OUTPUT-063). It
  needs no permission to read, and tells nothing: the command counts as enabled and completes also when the sheet is
  empty. The history stays (IMMEDIATE-009).
- **IMMEDIATE-029** (stage 1) — **No way around.** The commands of the Edit menu act in the sheet while the person works
  there. For an agent each needs what the command of IMMEDIATE-020 needs that it stands for: `edit.copy` and
  `edit.select-all` Read Program Output, and `edit.paste`, `edit.cut`, `edit.delete`, `edit.undo` and `edit.redo` are
  not possible, whatever its permissions. A text of several lines is no way around either: each line is an input of the
  agent.
  - **Undo and Redo** (decision, 2026-12-26). The last line has a history of its own, as a text field has (UNDOREDO-012),
    and while the person works in the sheet both act on that and never on a document. Whatever changes the last line is a
    step: typing, deleting, Cut, Paste, a row of the completion list, copying an earlier input, Up, Down and Esc. A run
    of typing is one step, as in a text field (UNDOREDO-012).
  - The history is empty after Enter and after Clear All, and both commands are disabled while it has nothing for them. A
    new pause and an input that an agent runs do not change what was typed, nor the history.
  - An agent's Undo and Redo are refused with the same words whether or not there are steps, and the states of UNDOREDO-063 tell it of
    none. With the `path` of a document its command acts on that document (UNDOREDO-061).

### Completion

All of these are of stage 1, and decisions of 2026-12-26 where nothing else is said. "The input" is the text that is
being completed, "the place" is where the program is paused.

- **IMMEDIATE-030** — **The message.** The window asks the language host with the `completionRequest` of the editor,
  which has the field `input` then: an object with `text`, the input, and `caret`, the place of the caret in it in
  UTF-16 code units. Without the field the request is that of the editor. This came with version 23 of the protocol.
  - `path` and `version` name the open document of the place, and `position` is the place in the text of that version:
    where the statement begins that runs next, or, for a call further up in the call stack, where the statement begins
    that the call returns to. `trigger` says what was typed in the input, or that the list was asked for.
  - The answer is the `completionResponse` of the editor, with `start` and `end` in the input instead of the document.
    `cancelRequestNotification` cancels the request, and `completionDescriptionRequest` describes an entry of the list.
- **IMMEDIATE-031** — **Which names are offered:** those that an expression at the place can use. These are the locals
  declared before it, the parameters, those of a lambda or a local function that the place is in with what surrounds it,
  the members of the class, private ones too, without `this.` in front or behind it, and the types, namespaces and
  keywords that the editor offers there.
  - A name that the statement at the place declares, or one below it, is not offered: it has no value yet. A loop that
    the program is paused in the head of has its variable.
  - When the program is paused at the brace that begins a body, the parameters are offered; at the brace that ends it,
    the locals of that body too.
  - An input of several lines is completed as statements that follow each other: what a line before the caret declares
    is offered. The window sends one line. Names that earlier inputs declared are not known (IMMEDIATE-005).
  - Types of namespaces that are not imported are offered as in the editor (observed), when the setting of
    COMPLETION-162 is on. They are put in with their namespace, since the input has no `using` directives.
  - There are no snippets, and each entry has its `insertionText`: nothing in the list needs the host to make edits.
- **IMMEDIATE-032** — **The input changes nothing in the host.** Neither the document nor what is answered about it
  later is another one, whatever the input holds, also an unfinished string, a comment that does not end or braces that
  close more than was opened. The list of an input does not take the place of the last list of the document, whose
  entries can still be described and committed. The host keeps the last list of an input beside it; no entry of one has
  the number of an entry of the other. A `completionCommitRequest` for an entry of an input is answered with
  `cancelled`.
- **IMMEDIATE-033** — **What cannot be completed.** The host answers every request, and goes on after each:

  | The request | The answer |
  |---|---|
  | The document is not open, or is open at another version | `cancelled` |
  | `position` is behind the end of the document | `failed` |
  | `caret` is behind the end of the input, or between the two halves of a character | `failed` |
  | The input has more than 65,536 characters, counted as in IMMEDIATE-022 | `failed` |
  | The input is nested deeper than 500 levels, such as with 501 open brackets | `failed` |
  | The place is in no body of a method, an accessor, a lambda or an initializer, such as an empty line between members | `completed`, without entries |
  | The caret is in a string or a comment of the input, or behind a number | `completed`, without entries |

  The message of `failed` repeats nothing of the input. An `input` that lacks a field, has an unknown one or has a value
  of another kind makes the message invalid, like any other message.
- **IMMEDIATE-034** — **When the window asks.** The list opens as in the editor while a person types in the last line
  (COMPLETION-001 to COMPLETION-009), after deleting when COMPLETION-012 says so, and with the commands of
  IMMEDIATE-036.
  - The host gets what the debugger would get: the line without the question mark and the white space in front of it
    (IMMEDIATE-003).
  - The place is that of the current call, which is the one chosen in the Call Stack or else the newest (VARIABLES-060).
    The debugger tells its column in UTF-16 code units (DEBUGRUN-044).
    It goes with the text when the document has been edited since the pause; the version is that of the text as it is
    now.
  - No list opens and the host is asked nothing while the program is not paused, when the current call has no source,
    and when its document is not open in an editor. Nothing is said when typing asked for the list; the commands say why
    there is none.
  - The request is cancelled, and an open list closes, when the program runs on or ends, another call is chosen, the
    line is run, emptied or replaced, or the window loses the keyboard. An answer for a line that has changed is moved
    forward to what the line is now, or dropped, as in the editor (AGENTS.md rule 25).
  - A failure that typing met with is not told, as with COMPLETION-186.
  - A name that begins while an answer is awaited, such as that for the space before it, is asked for by itself: after
    the space there may be no list.
- **IMMEDIATE-035** — **Working with the list.** It looks, filters, sorts, scrolls and describes like that of the
  editor, and follows the same settings, with these differences:
  - **No row is chosen** when it opens and after each typed or deleted character: the best match, or the first row, has
    the outline of COMPLETION-083 (observed), whatever the mode of COMPLETION-080 is. Punctuation then takes nothing.
  - **Down** and **Up** belong to the list while it is open, and the first of them chooses the outlined row
    (COMPLETION-060). Page Down and Page Up belong to it too. Without a list Up and Down are the history
    (IMMEDIATE-006).
  - **Tab** takes the outlined or the chosen row. Without a list Tab does what it did.
  - **Enter** takes the row that was chosen with the arrow keys or the mouse, and does not run the line; the next Enter
    does. Without a chosen row it closes the list and runs the line.
  - **Esc** closes the list and leaves the text, also while an answer is awaited; only the next Esc does what
    IMMEDIATE-006 and IMMEDIATE-012 say.
  - **Taking a row** replaces the word at the caret in the last line, with the caret behind it. It runs nothing, does
    not enter the history, and asks the debugger nothing. Lists prefer what was committed in the editor
    (COMPLETION-033), but what is taken here is not remembered: an agent reads the lists of the editor, and their order
    would tell it what a person has typed in the sheet.
- **IMMEDIATE-036** — **Commands and state of the list.** `immediate.complete-word` (Ctrl+Space) and
  `immediate.list-members` (Ctrl+J) do in the last line what COMPLETION-010 and COMPLETION-011 say. Like the other
  commands of the last line they are for the user only. While a person has a list open in the sheet, the commands
  `completion.*` without a `path` act on that one.
  - The state `debug.immediate` has the field `completionList` with the fields of the editor's list, whose `span` is in
    the last line, or null while none is open. Whoever reads it for an agent does not get the field at all, whatever the permissions are, also without a
    list: not even that there is one is told (IMMEDIATE-027).
- **IMMEDIATE-037** — **Beside an agent.** An input that an agent runs changes neither the last line nor the list that
  the person has open in it. Since the program is still paused at the same place, the list stays.

## Measurements

At 100% display scale, Dark theme: lines 15 px high; background `#252526`, text `#F1F1F1`; the text begins 3 px from the
left edge of the window. The option for fonts and colors has an entry of its own for this window in the product (not
looked at).

Captures, in `plan/inspiration/observer-2026-12-25/`: 2026-12-25-23-48-41.png, 2026-12-25-23-49-19.png and
2026-12-25-23-50-16.png (answers), 2026-12-25-23-49-32.png and 2026-12-25-23-49-43.png (completion),
2026-12-25-23-49-46.png (context menu), 2026-12-25-23-50-28.png (typing on an earlier line), 2026-12-25-23-51-33.png
(without a session).

## Edge cases

- **Several lines pasted** are run one after the other (decision). Each is an input of its own, and the next one begins
  when the answer to the one before is there; lines of nothing but white space are left out. What stands in the last line
  before and behind the caret is run with them. A single line, also with a line break at its end, is only put into the
  last line (decision).
- **A line cannot be run**, because the program is not paused or, for an agent, for a reason of IMMEDIATE-025: it stands
  in the sheet with a sentence below it that it, and what follows, was not run and why. What follows is dropped
  (decision).
- **The program ends through the input**: the answer says so, and the session ends as always (decision).

## Out of scope

- Commands of the IDE typed here with `>`, and the Command Window.
- Printing `Debug.WriteLine` here in place of the Output window (OPTDEBUG).
- Completion of names that earlier inputs declared, and of the names of variables that only the debugger knows.
