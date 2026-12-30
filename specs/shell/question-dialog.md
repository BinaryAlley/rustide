# Question dialog

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme as captured, for the save prompt only
(EDITOR-121); everything else is a decision of this project
Observer: agent session, 2026-12-18
Sources: one operator-provided capture of the save prompt (not kept in the repository), as EDITOR-121 describes it; the
questions that other specs already ask for; AGENTS.md rules 22, 24, 58 and 61 to 63; ADR 0006

## Summary

Rustide asks the user before it loses work, deletes something or does anything else that cannot be taken back. All
these questions are one dialog: a title, a question, if needed a list of what is affected, and buttons named after what
they do. The answer that loses nothing is always the one that Enter gives. Features only say what to ask and which
answers there are; the shell shows the dialog, hands back the answer, and lets automation read and answer it. This spec
covers that dialog. What is asked, and when, belongs to the features.

Each requirement names its **stage** in brackets after its id, and its source: **capture**, **public documentation**,
**operator**, **inferred** or **decision** (a choice of this project).

## Stages

| Stage | What it brings |
|---|---|
| 1 | the dialog, its state and its command, with the save prompt as its first user |
| 2 | questions Rustide asks by itself (QUESTION-040 to QUESTION-043), for [changes-outside.md](changes-outside.md) |

## Requirements

### One dialog for every question

- **QUESTION-001** (stage 1) — **Every question is this dialog.** No feature draws a question of its own, and none uses
  a dialog of the operating system (AGENTS.md rule 58; operator for "native dialogs only for picking files"). The save
  prompt (EDITOR-121) is one of its questions and keeps its look, texts and behavior.
- **QUESTION-002** (stage 1) — **What is not a question:** a dialog whose purpose is to enter something, such as a new
  file's name, a new branch or the options window. Those are dialogs of their features, with the same colors, buttons
  and keys. Picking files and folders to open or save uses the operating system's dialog. A message that needs no
  decision goes to the status bar or a message bar; Rustide has no dialog with only an OK button (decision).
- **QUESTION-003** (stage 1) — **Who uses it:**

  | Feature | Questions | Specs |
  |---|---|---|
  | Documents | save before closing, saving over a file changed by another program, write-protected files, which version to keep | EDITOR-121, OUTSIDE-020, OUTSIDE-040, OUTSIDE-043 |
  | Solution Explorer | delete, remove, replace existing files, save the project file first | FILEOP-050, FILEOP-094, FILEOP-122, FILEOP-172 |
  | Undo | a global action whose files were edited since | UNDOREDO-050 |
  | Git | everything in the table of GITBASE-060, and staging a file with conflict markers | GITBASE-050, GITBASE-060, GITCONFLICT-021 |
  | Build | removing a configuration or platform | [../build/configurations.md](../build/configurations.md) |
  | Agents | Enable All | MCPOPTIONS-030 |

### What it shows

- **QUESTION-010** (stage 1) — **From top to bottom** (capture for the save prompt's order; the rest is a decision):
  1. the title bar with the title and a close button;
  2. the question: one to three sentences in our own words, wrapped at the dialog's width;
  3. if the question is about several things, or about one that has to be named in full, a list box;
     A question about two versions of one file has a comparison in its place (FILECMD-043). Such a dialog takes 80% of the
     main window in both directions, and its size can be changed by dragging its edges (decision, 2026-12-20);
  4. if needed, a note below the list: one or two sentences, for example what happens to open documents;
  5. the buttons, at the bottom right.
- **QUESTION-011** (stage 1) — **The title** names the action without a question mark, for example "Delete Files". The
  save prompt's title is "Rustide" (capture: the application's name).
- **QUESTION-012** (stage 1) — **The question says what will happen**, not only "Are you sure?": what is affected, how
  many there are, and whether it can be brought back and how, such as from the recycle bin (decision).
- **QUESTION-013** (stage 1) — **The list is always complete.** It holds every item, however many, in a box that
  scrolls; nothing is shortened to "and 12 more". The question or the note gives the number from 10 on (decision: an
  answer is only informed if one can look at everything, and one kind of list is simpler than two). An item is one line
  of text, such as a file name; a second, dimmer text after it, such as its folder or "unsaved edits", tells equal
  names apart. Items cannot be chosen one by one: an answer holds for all of them.
- **QUESTION-014** (stage 1) — **The buttons** are two to four. Each carries the action's name, such as "Delete" or
  "Undo in All Files", never "Yes", "No" or "OK" (decision, as GITBASE-061). The order from left to right is the order
  the feature gives, with the answer of QUESTION-021 last.
- **QUESTION-015** (stage 1) — **No check box and no text field.** None of the questions of QUESTION-003 needs one, and
  there is no "do not ask again" (decision, as GITBASE-062). A feature that needs one later adds it here, for all; QUESTION-072 is such a one.
- **QUESTION-072** (stage 1) — **A question with a look of its own** (decision, 2026-12-30), for the preview and the licenses of packages (NUGET-033,
  NUGET-034), whose looks were observed:
  - **A size of its own**: the dialog is as large as the feature says, whatever its contents, and the list box takes all the room that the rest leaves. Its
    buttons are 86 px wide and 6 px apart.
  - **A check box** left of the buttons. It stands for a setting: it runs a command of the feature at once and shows what the setting is then, whatever
    answer follows. Tab goes from the last button to it, and Space ticks it. The state has its label, its command and whether it is ticked, as `checkBox`.
  - **Copy** at the right of the question copies the question's list as text, one line for each item. The command is `window.copy-question` with `question`,
    and an agent copies only what it may read. Tab goes to it after the check box.
  - **Headings in the list**: an item can stand in large or in bold text.
- **QUESTION-016** (stage 1) — **In the active theme.** Title bar, body, list, buttons and scroll bar use theme tokens,
  and change with the theme while the dialog is open: THEMEDARK-185, the list's rows THEMEDARK-185's labels, the
  dimmer text THEMEDARK-243, the scroll bar THEMEDARK-017, the focused control THEMEDARK-245 (operator for following
  the theme). If the operating system draws the title bar, BUILDBASE-010 applies.

### The safe answer

- **QUESTION-020** (stage 1) — **One answer is the default**: its button has the default look (EDITOR-121) and the
  keyboard focus when the dialog opens. It is always an answer that loses nothing. In the save prompt that is "Save";
  where every answer except giving up loses something, it is "Cancel" (capture for Save, decision for the rest, as
  GITBASE-061). An answer that needs the permission Discard Unsaved Work or Delete Files loses something (ADR 0006). So the
  questions about saving before a stash is applied or popped and before a checkout, whose answers need Discard Unsaved
  Work (GITBASE-084), have "Cancel" as the default, and so has the one before a branch change is undone, because undoing
  moves the branch (decision, 2026-12-25).
- **QUESTION-021** (stage 1) — **One answer is the way out**: it changes nothing and loses nothing. Esc and the title
  bar's close button give it. It is called "Cancel", unless the question is not about something the user has started, so
  that there is nothing to cancel; then its button says what stays, such as "Keep My Edits" (decision). Wherever another
  spec speaks of answering a question with Cancel, it means this answer.
- **QUESTION-022** (stage 1) — **When something changed meanwhile.** Before an answer is carried out, the feature checks
  that what the question named is still true. If not, nothing happens, and the question is shown again with the new
  facts (decision, as GITBASE-063). If nothing is left to ask, because the documents have been saved meanwhile, what the
  user started goes on without a question (decision, 2026-12-19).
- **QUESTION-023** (stage 1) — **After saving, the save prompt looks again** (decision, 2026-12-19). When something has
  unsaved changes once the files are written, the question is shown again with what is unsaved now, so nothing typed
  while files were being written is lost. When documents are being closed, only those count, and the ones without changes
  close; another document with changes stays open and asks nothing. When Rustide exits, every document counts, and it
  does not exit before. A document that could not be saved stays open with its changes, the status bar says why, and
  Rustide does not exit; the question does not come back by itself, since the same failure would follow.
  Closing a solution follows this rule and QUESTION-022 too (decision, 2026-12-25). The changed solution and project files
  (BUILDCONFIG-052) count like documents. When one has changed that the question did not list, whether it was open or its
  files were being saved, the answer closes nothing and throws nothing away, and the question is shown again with all that
  is unsaved now.
  The same holds before Rustide exits (decision, 2026-12-25): there too the changed solution and project files count like
  documents, and Rustide does not exit while one of them is unsaved, being saved, or could not be saved.

### Keyboard and mouse

- **QUESTION-025** (stage 1) — **Enter** presses the focused button, which is the default one until the focus is moved;
  with the focus in the list it presses the default one. **Space** presses the focused button. **Esc** gives the way
  out. **Tab** and **Shift+Tab** go around the buttons and the list, if it scrolls; **Left** and **Right** go from
  button to button, and at either end on to the other end. In the list, Up, Down, Page Up, Page Down, Home and End scroll
  (observed for the save prompt: Enter, also with the focus in the list, where the default button looks like it; Tab;
  Left and Right with the wrap; decision for the rest). The product's Tab goes to the list even if it does not scroll,
  and Down on a button goes there too; Rustide does not need that.
- **QUESTION-026** (stage 1) — **A key that was already down** when the dialog opened does not answer it, and neither
  does its repeat: the key has to be released first. So holding Del or Enter in the tree cannot confirm what the first
  press asked (decision).
- **QUESTION-027** (stage 1) — After the answer the keyboard focus is back where it was (inferred).

### Size and place

- **QUESTION-030** (stage 1) — **Width**: 336 px, as the save prompt (capture). It grows up to 560 px when the buttons
  in one row or the longest list row need it (decision). Only the row with the most characters is measured, so that many
  rows open as fast as one. A list row that is still too long is cut in the middle, with
  its full text as the tooltip.
- **QUESTION-031** (stage 1) — **Height** follows the contents. The list box is always 157 px tall, about eight rows
  (capture), however many items it holds. Without a list there is no gap in its place. On a screen that is too low the
  list gets smaller first; the buttons are always visible (decision). With one line of question and a list this gives
  the captured 336 × 292 px. The list box has the colors measured for the save prompt (EDITOR-121), not the general ones
  of THEMEDARK-185 (decision, 2026-12-19).
- **QUESTION-032** (stage 1) — It opens centered over the window that asked: the main window, or a dialog such as the
  options window. It cannot be resized, and it can be moved by its title bar (inferred).

### One at a time

- **QUESTION-035** (stage 1) — **Modal.** While a question is open, all other windows of Rustide take no clicks and keys
  (capture for the save prompt being modal). Everything behind it goes on: drawing, builds, language services, agents
  (AGENTS.md rule 24).
- **QUESTION-036** (stage 1) — **Never two.** While a question is open, a command that would ask another one does not
  run. Its result says which question is open. A person cannot get there, since the dialog is modal; agents can
  (decision; it is how the save prompt works today). The same holds while the options window is open (OPTIONS-005),
  except for a question that window itself asks.
- **QUESTION-037** (stage 1) — **An operation asks before it starts**, and everything it has to ask, as far as that is
  known, in one question. An operation that is running in the background never stops to ask (decision). The save prompt
  before another question, as for a checkout with unsaved files, is a question of its own that comes first.

### Questions Rustide asks by itself

Most questions answer something the user just did. Some come from outside, such as a file that another program changed.

- **QUESTION-040** (stage 2) — **They wait** until the main window is active, no other question, dialog or menu is
  open, no drag is going on, and the user has pressed no key or mouse button for one second. Nobody then answers by
  accident what they have not read (decision). The window of a floating document counts as the main window here, since
  the user works in it as in a tab (DOCWELL-072; decision, 2026-12-30).
- **QUESTION-041** (stage 2) — **They gather.** Questions of the same kind that wait are one question with one list. If
  the reason goes away while a question waits, it is not asked (decision). The exception is `files.choose-version`, of
  which each file has its own question (FILECMD-043).
- **QUESTION-042** (stage 2) — While one is open, more of the same kind do not change it: they form the next one. After
  an answer, the next one waits for a second again, so a stream of changes cannot lock the user out (decision).
- **QUESTION-043** (stage 2) — They are never asked while Rustide runs without a window. The state says what is
  undecided, and nothing is lost meanwhile (decision).

### What a feature hands over

The contract for features, an extension point (AGENTS.md rule 57). All of it is a decision.

- **QUESTION-050** (stage 1) — **A feature registers each kind of question** once, at start-up: its id, such as
  `documents.save-changes`; a description; its possible answers, each with an id, the permissions it needs
  (QUESTION-062) and whether it is the default or the way out; and whether it is for the user only. A kind without
  exactly one default and exactly one way out, or whose default needs a permission of losing work, is refused at
  start-up, which a test finds.
- **QUESTION-051** (stage 1) — **To ask**, a feature names the kind and gives the title, the texts, the items, and the
  labels of the buttons, which may change with the case, such as "Delete Branch and 3 Commits". It may leave out answers
  that make no sense in the case. It then gets exactly one answer, later: asking never blocks the UI thread. When
  Rustide exits or the question becomes pointless, for example because the solution is closed, the feature gets the way
  out.
- **QUESTION-052** (stage 1) — The feature keeps no dialog and no state for it. Only the shell knows the open question.

### Automation

- **QUESTION-060** (stage 1) — **State `shell.question`**, a long state (LONGSTATE-001) whose list is `items`, with
  `itemCount` and `firstItem`. An item has its text, its detail and, if it stands for a file, its path. Next to them it holds, all null or empty while no question is open: the question's number
  `id`, which grows with each one; its `kind`; title, question and note; the answers in order, each with id, label,
  whether it is the default or the way out, the permissions it needs, and whether an agent may give it now; whether it
  is for the user only; and who caused it: the user, an agent, or Rustide itself.
- **QUESTION-061** (stage 1) — **Command `window.answer-question`** with `question`, the number, and `answer`, the
  answer's id. Both are required, so an answer never reaches another question than the one that was read. It is refused,
  and nothing changes, when no question is open, the number is not the open one's, or the answer is not one of its
  answers. The dialog's buttons run the same command (AGENTS.md rule 22).
- **QUESTION-062** (stage 1) — **Permissions belong to the answers** (ADR 0006, points 2 and 4). For an agent, the way
  out never needs one. An answer that does something dangerous needs the permission of that, such as Discard Unsaved
  Work for "Don't Save". Other answers, such as "Save", need none. What
  follows from the answer counts too: in the save prompt that comes before exiting, "Save" needs Exit Rustide, and "Don't
  Save" needs both, so the prompt before exiting is a kind of its own, `documents.save-changes-before-exit`. So is the
  question before saving over another program's version when it comes before exiting (OUTSIDE-103): an agent that answers
  it so that exiting goes on needs Exit Rustide, also when the user wanted to exit. In the same way both questions are
  kinds of their own when they come before the solution closes or another one opens, and the answers that go on need Open
  Solutions (RECENTSLN-012). The check comes first, at the place
  ADR 0006 names, and a refused answer leaves the question open.
- **QUESTION-070** (stage 1) — **An answer that cannot be carried out leaves the question open** (decision, 2026-12-23).
  Whoever answers, the feature that asked can refuse the answer before the question closes, for example because an agent's
  answer would change a file outside the folders it may use (MCPOPTIONS-059). Then `window.answer-question` fails with the
  feature's reason, nothing is done, and the question stays open as it was, under the same number, so that the person can
  still answer it. The feature is asked on behalf of the one for whom things would go on after the answer. The way out is
  never refused. What a permission forbids is checked before (QUESTION-062). A person whose answer is refused sees the
  reason in the status bar, as after every command that fails, and the dialog stays. When the feature takes the question
  back while it is asked about an answer, the answer fails, whatever the feature says about it: the message says that the
  question is no longer open. That answer never reaches a question that was asked meanwhile.
- **QUESTION-071** (stage 1) — **Links in the list** (decision, 2026-12-29). The dimmer text of an item can be a link to a page of the web, such as
  the text of a license (NUGET-033). It is drawn in the color of links, and a click opens the page in the browser while the question stays open.
  The command is `window.open-question-link` with `question` and `item`, the place of the item counted from 0; an agent needs Run Programs for it,
  because it starts another program. The state has the address of such an item as `link`.
- **QUESTION-063** (stage 1) — **Commands that ask.** A command that does something dangerous, such as deleting, needs
  its permission when it is run, so without it no question opens (GITBASE-087). A command that is harmless but can meet
  a question, such as closing a document, runs, and the question opens; the answers then need what QUESTION-062 says. No
  command takes an argument that skips its question.
- **QUESTION-064** (stage 1) — The result of a command that asked says that a question is open, with its number, and
  that nothing has been done yet (AGENTS.md rule 30). A command that first has to find out something in the background
  says that it has started; its question shows in the state with who caused it (decision, 2026-12-19).
- **QUESTION-068** (stage 1) — **Names cannot disguise themselves.** In the title, the question, the items and the note,
  control characters and those that change the direction of writing are shown as the replacement character U+FFFD. Line
  breaks stay in the question and the note only (decision, 2026-12-19).
- **QUESTION-069** (stage 2) — A question caused by an agent waits for a quiet moment like those of QUESTION-040, so it
  does not open under the user's typing. Until then the rule of QUESTION-025 about keys held down protects the answer,
  and the default never loses anything (decision, 2026-12-19).
- **QUESTION-065** (stage 1) — **A person sees who asks.** When an agent's command caused the question, the dialog has
  the line "An AI agent started this." under the question (decision). Whoever answers first, the person or the agent,
  decides. When the agent's connection ends before that, its question gets the way out.
- **QUESTION-066** (stage 1) — **For the user only.** For a kind marked so, such as Enable All (MCPOPTIONS-052), an
  agent can read the question but give no answer, not even the way out. The result is the text of MCPOPTIONS-053, or the
  one the feature registered.
- **QUESTION-067** (stage 1) — Without a window there is no dialog: the question exists as state and is answered by the
  command. Everything else is the same (AGENTS.md rule 22).

| Commands | Arguments | For an agent |
|---|---|---|
| `window.answer-question` | `question`, `answer` | the answer's permissions; harmless for the way out; not possible for a question for the user only |
| `window.copy-question` | `question` | harmless: an agent copies only what it may read |
| reading `shell.question` | `start`, `count` | harmless |

## What this replaces

| Before | Now |
|---|---|
| EDITOR-121: the save prompt's look and texts | still there; the dialog, its keys and its automation are this spec. Its white title bar was the operating system's and is not copied (operator: dialogs follow the theme) |
| GITBASE-061: look, buttons, default answer | QUESTION-010 to QUESTION-021. The list is complete (QUESTION-013) instead of 10 items "and 12 more" |
| GITBASE-062, GITBASE-063 | QUESTION-015, QUESTION-022 |
| GITBASE-064: all dialogs follow the theme | stays, for all dialogs; QUESTION-016 says it for questions |
| GITBASE-084: the same questions for agents | QUESTION-060 to QUESTION-067; permissions stay as GITBASE-087 says |
| MCPOPTIONS-030 and MCPOPTIONS-031: the question of Enable All | stay; its complete list is now the rule for all |
| UNDOREDO-050 and UNDOREDO-065 | stay; their question is one of these |
| the command `window.answer-save-prompt` and the state `shell.save-prompt` | `window.answer-question` and `shell.question`, kind `documents.save-changes` with the answers `save`, `dont-save` and `cancel`. There are not two ways (AGENTS.md rule 58) |

## Measurements

The sizes of the title bar, the paddings, the list box and the buttons are those of EDITOR-121 (capture). The texts use
the UI font.

| Item | Value | How measured |
|---|---|---|
| Space between question and list, and between list and note | 6 px | the first EDITOR-121, the second decision |
| Space between the last text or the list and the buttons | 19 px | worked out from EDITOR-121's sizes for the list; decision without one |
| Space between an item and its dimmer text | 12 px | decision |

## Edge cases

- **10,000 items**: the dialog opens as fast as with one; only visible rows are drawn, and agents read the list in
  parts.
- **An item's name with line breaks or control characters**: shown on one line, with a replacement character for each.
- **A very long single word in the question**, such as a path: it is broken where the line ends.
- **Rustide is closed while a question is open**: not possible with the mouse or keys. When the computer shuts down, the
  question gets the way out, and the unsaved documents then follow EDITOR-121.
- **The theme or the display's scale changes while it is open**: it is drawn again and stays in place.
- **An answer by an agent while a person moves the pointer to a button**: the dialog closes; the click goes nowhere,
  because the window behind takes clicks again only after the button is released (decision).

## Out of scope

- Dialogs for entering something, such as the New Item dialog or the Configuration Manager.
- Message bars, tooltips and the status bar.
- Asking the user at the moment an agent wants something dangerous (see
  [../options/mcp-page.md](../options/mcp-page.md), Out of scope).
- Letters underlined in the buttons, until all dialogs have them (BUILDBASE-012).

## Open questions

1. When an agent has caused a question, should the dialog say so? *Answered (operator, 2026-12-18):* yes
   (QUESTION-065).

For a session that may use the product, on our own sample solution:

2. Change two files, close the solution, and look at the save prompt: does Tab go to the list, do Left and Right move
   between the buttons, and does the dialog remember a size? Press Enter and note what happened. *Answered (observed,
   2026-12-18), except for the size, which was not tried:* Tab goes from the last button to the list and on to the first
   button; Left and Right move between the buttons and wrap; Enter in the list saved and closed. The list shows the
   solution, its project and the file below each other, indented by 12 px per level (QUESTION-025).
