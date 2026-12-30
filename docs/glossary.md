# Glossary

The domain terms Rustide's code uses, spelled exactly as here. A change that brings in a new domain term adds it to
this list (see `docs/technical/templates/RustConventions.md`).

## Text

- **Byte offset**: a position in a text, counted in bytes of its UTF-8 form from the start. Every text position in the
  frontend is a byte offset (`ByteOffset`).
- **Line**: a run of text ended by a line break or by the end of the text, counted from 0 (`LineIndex`). Line numbers
  shown to people count from 1.
- **Line break**: LF, CRLF or CR. A text's **line ending** is the kind of line break new lines get (`LineEnding`).
- **Encoding**: how a file's bytes stand for its text: UTF-8, UTF-8 with a byte order mark, UTF-16 little-endian or
  UTF-16 big-endian (`TextEncoding`). Saving keeps the encoding a file was read in.
- **Clipboard history**: the texts that were copied or cut in Rustide, the newest first, kept in memory only
  (`ClipboardHistory`). A **copied entry** is one of them with its number (`CopiedEntry`).
- **Snapshot**: the text at one version, which never changes (`TextSnapshot`).
- **Version**: the number of a snapshot; each applied set of edits makes the next one (`TextVersion`).
- **Edit**: a replacement of a range of text with other text (`TextEdit`). Results worked out for an older version are
  **mapped** through the edits made since, or dropped.
- **Buffer**: the current snapshot and the history of edits that version mapping needs (`TextBuffer`).
- **Text comparison**: two texts beside each other, the left and the right **side** (`ComparedSide`), in **rows**
  (`ComparedRow`), with their differences and the changed words in them (`TextComparison`).
- **Difference**: neighboring lines that differ between two texts, with an equal line or an end of the texts on both
  sides of them (`TextDifference`).
- **Summary** of a comparison: it shows only what differs with some equal lines around it (`ComparisonSummary`). The
  equal lines that it hides between are **folded** to one row (`FoldedLines`), until they are opened.
- **Joined text**: both texts of a comparison as they are seen in one editor, in which an equal line is there once and
  removed lines are above the added ones (`JoinedText`, and `JoinedLayout` for where each line of it comes from)
- **Hidden line** of a comparison: one that is equal only because white space at the ends of lines is ignored
  (`WhiteSpaceAtEnds`).

## Editor

- **Selection**: the selected text, from its **anchor**, where it started, to its **head**, where the caret is. An
  empty selection is just the **caret**.
- **Carets**: an editor can have several selections at once (`Selections`), each with its caret; they all take the
  same typing and commands. The **primary caret** is the one most recently added, which the bottom bar shows and
  which stays when the others are cleared.
- **Column selection**: one selection per line across a rectangle of lines and visual columns, made with Shift+Alt
  and the arrows, or with Alt, Shift+Alt or Ctrl+Shift and the mouse.
- **Past the line's end** (virtual space): where a column caret stands on a line shorter than its column
  (`VirtualSpace`, counted in columns). Nothing there is text until something is typed, which first pads the line
  with spaces up to the caret. A single caret on an empty line stands there too, at the line's **indentation**: the
  display columns the line needs before its text, which the language's **indentation provider** decides
  (`IndentationProvider`); typing there first fills the line with that indentation.
- **Goal column**: the visual column moving up and down tries to keep.
- **Visual column**: a column as drawn, with tabs reaching the next tab stop.
- **Region**: a multi-line construct the editor knows about (`StructureRegion`): a **block** in braces, which can be
  collapsed; a **list** in parentheses, which only gets a structure guide; a **statement** whose parenthesized
  arguments span lines, which can be collapsed but gets no guide; or a **directive** region from `#region` or `#if`
  to its closing directive, which can be collapsed. Its **header** line carries the collapse glyph, and its **start**
  line, where the construct begins, places its guide.
- **Reference hint**: the small line between two rows, above a declaration, that says how often it is used. It is no row; how far down something is with
  the hints counted is its **offset**, in heights of a row.
- **Hint part**: what a feature adds to the line of a reference hint, before or behind the number of references (`HintPart`), such as the state of a test.
  A click on it opens the **hint box** (`HintBox`), whose content comes from the same feature.
- **Calling method**: a method that uses a member in its own body (`CallingMethod`), as the language host names it.
- **Reference search**: a search for everything that uses a symbol (`ReferenceSearch`). It tells what it has found in **steps** while it goes on: a **definition**
  is a symbol whose uses are told, and a **place** is one of these uses.
- **Arrangement**: which places a window with symbol results shows, in which order and in which groups (`SymbolResultArrangement`), as its **grouping**, its
  **scope** and its search text say. The places themselves keep the order in which they were found.
- **Row gap**: room below a row, some whole rows high, that holds something that is no text of the document, such as an embedded editor (`RowGap`).
  Like a hint it is no row and only moves the rows below it down.
- **Embedded editor**: an editor that a feature puts into a row gap of another editor, its **host**, to show a file there (`EmbeddedEditor`). While its
  file is open in a document tab it **follows** that document's text; otherwise it reads the file itself. In a split editor it is in one pane, and
  the other pane has no row gap.
- **Embedded box**: a view of a feature in such a row gap that is no editor (`EmbeddedBox`), such as a form about its line. An
  editor has one embedded thing at a time.
- **Peek view**: the embedded editor of Peek Definition with the strip above it. Each definition peeked in it is an **entry**, shown as a dot.
- **Outlining**: collapsing and expanding regions. A **collapsed** region shows as its header row with a box standing
  for the hidden text.
- **Structure guide**: the dotted vertical line beside the inner lines of a region, broken where a line's text
  reaches into its column.
- **Structure provider**: what finds a text's regions.
- **Region place**: what a `#region` block is recognized by in a later text of its file: its name, those of the blocks
  around it, and its number among equal ones, never its line.
- **Region index**: a text's regions, kept so that finding those around a line, or moving them along with an edit, does
  not look at every one of them.
- **Bracket pair**: an opening character whose closer typing inserts with it, such as `(` and `)` or a quote and
  itself (`BracketPair`); an **inserted pair** is one typing inserted, whose closer is stepped over when typed.
  **Wrapping** a selection puts a pair's two characters around it.
- **Opening brace style**: where a language puts the `{` that opens a block (`OpeningBraceStyle`): at the **end of
  line**, after the text it follows, or on its **own line**, in the column of its `}`.
- **Language support**: what a language gives the text editor (`LanguageSupport`): its structure provider, its
  line comment marker, its classifier, its indentation provider, its bracket pairs and its opening brace style; a
  language service registers it for its files.
- **Classification**: what a piece of text is, for coloring, named with dotted names such as `keyword.control` that
  fall back to their parents (`Classification`). A **classified span** is a range of text with its classification;
  the theme gives each classification its **classification style**.
- **Classifier**: what classifies a language's text (`Classifier`); for each open document it starts a **document
  classifier**, which classifies each new version and returns the range that changed (`ClassificationUpdate`).
- **Syntax pass** and **semantic pass**: the two passes of coloring. The syntax pass classifies by the grammar alone,
  in the frontend, as soon as the text changes; the semantic pass classifies by meaning, from the language host,
  when its answer arrives.
- **Syntax extension**: what a language adds to a grammar-based classifier (`SyntaxExtension`): the text the grammar
  must not see, such as preprocessor directives and inactive code, and finer spans inside the query's spans.
- **Diagnostic**: an error, a warning or a message of the compiler about a place in a text (`Diagnostic`), drawn as a wavy
  line. It moves along with edits until the language service has looked at the text again.
- **Formatting** code: putting its white space where the style wants it. The **formatting scope** (`FormattingScope`) is what
  is to be formatted, the **formatting style** (`FormattingStyle`) how white space is written, and a **formatting trigger**
  (`FormattingTrigger`) something typed or pasted after which code is formatted without being asked.
- **Inactive code**: code that conditional compilation leaves out, shown dimmed.
- **Display row**: a row the editor shows, counted from 0 (`DisplayRow`). Rows differ from lines where collapsed
  regions hide lines; the **display map** turns one into the other.
- **Zoom**: how large the editor draws its text and margins, in percent of the normal size (`ZoomLevel`).
- **Line spacing**: how high a row is, as a multiple of the height that its text needs (`LineSpacing`).
- **Typing mode**: whether a typed character is inserted or takes the place of the one behind the caret (`TypingMode`).
- **Step**: one thing Undo takes back and Redo makes again, with a name such as "Typing" (`UndoEntry`). Characters typed
  in one go are one step.
- **Coding conventions**: what a project says in its **convention files**, called `.editorconfig`, about how a document is
  indented, ended and written (`CodingConventions`, `ConventionFile`). **Tidying** is what they make of its text when it is
  saved (`TextTidying`).
- **Undo history**: the steps of one document or text field, those that can be undone and those that can be redone
  (`UndoHistory`); it has no size limit.
- **Net edits**: the edits that change a text as several steps after each other do, all at once (`compose_edits`).
- **Save point**: where in the undo history a save started; the document is unmodified while the history is there.
- **Margins**: from left to right, the **indicator margin**, the **inheritance margin** (when shown), the **line
  numbers**, the **selection margin** with the change marks, and the **outlining margin**. A read-only text can have a
  **notes margin** before all of them, with a **margin note** beside some of its lines (`TextWithNotes`, `MarginNote`).
- **Annotations**: who changed each line of a file last, as the margin notes of a tab of its own show it (`Annotations`).
  Lines of the same commit that follow each other are an **annotation block** (`AnnotationBlock`).
- **Inheritance margin**: the strip beside the line numbers holding the icons of declarations that implement, override
  or inherit something, and the list of **inheritance targets** that opens from an icon (`InheritanceMargin`). Each
  target has an **inheritance relationship** to the declaration: what it is to it, such as a base type or an
  implementing member (`InheritanceRelationship`).
- **Split editor**: an editor that shows its document in two **panes**, the **upper pane** and the **lower pane**, with
  the **divider** between them (`EditorSplit`, `SplitPane`), or side by side in the **left pane** and the **right pane**
  (`SplitDirection`). Both panes show the one text with its one undo history;
  each has its own scroll position and its own **pane carets** (`PaneCarets`): the carets and selections it keeps
  while the other pane has the focus. The **share** is the upper pane's part of the height, or the left
  pane's part of the width, that both panes have together.

## Shell

- **View split**: how a view divides its room between two parts with a border that can be dragged (`ViewSplit`). The
  first part's **share** is its fraction of the room.
- **Document well**: the area holding the open documents, with a tab for each.
- **Document group**: a part of the document well with a row of tabs of its own, beside or below another one
  (`DocumentGroups`). The **group with the focus** is that of the document of the well that was used last.
- **Tab color**: the color that marks a document's tab (`TabColor`), by the kind of its file or by its project, as the
  user chose (`ColorTabsBy`). A tab can be **uncolored**.
- **Pinned row**: the row of their own that pinned tabs have above the others when the user chose so
  (`TabStripLayout::with_pinned_row`).
- **Modal dialog**: a dialog that Rustide draws in a window of its own (`ModalDialog`); every other window waits until it
  closes. A question is shown in one.
- **Question**: what Rustide asks before it loses something or does anything else that cannot be taken back
  (`Question`); every other window waits until it is answered, and headless it is state that a command answers. Each is of
  a **kind** that a feature registers (`QuestionKind`), and lists the **items** it is about (`QuestionItem`).
- **Answer**: one of the things a question can be answered with, each with a button (`QuestionAnswer`). The **default
  answer** never loses anything and has the focus at first; the **way out** changes nothing, and Esc gives it.
- **Unfinished save**: a save that a crash or a power failure has cut off (`UnfinishedSave`). Its new text is in a
  **temporary file** whose name says which file it is for and how long and which text it has to hold. **Recovering** it
  (`RecoveredSave`) makes that text the file, unless the file was changed since: then there are **two versions**, and
  the user chooses.
- **Saves folder**: the folder `.rt/saves` beside a solution file, where the temporary files are while files of the
  solution are saved (`SavesFolder`, `SolutionSaves`).
- **Solution's state folder**: the folder `.rt/<name of the solution file>` beside a solution file, where Rustide
  remembers things about that solution for this user on this computer (`SolutionStateFolder`, `SolutionState`). Every file
  in it begins with a **mark**, a checksum made with the user's secret **key** (`StateKey`); without the right one a file
  counts as not there.
- **Place of a document**: where the user is in it: its carets, its selections and what is in view, as lines and columns
  (`DocumentPlace`).
- **Reading turn**: when a document is read of those that are opened together, as when they come back with a solution
  (`ReadingTurns`).
- **Copy** (of unsaved work): what Rustide keeps of a document with unsaved changes while it runs (`RecoveryStore`,
  `CopiedDocument`). After a crash it is **left behind** (`LeftCopy`, `LeftCopies`) and offered at the next start, unless its
  **condition** says that it is damaged (`CopyCondition`). A copy that the user has **declined** is kept for some days.
- **Held folder**: a folder that one process has for itself until it ends, however that happens (`HeldFolder`).
- **File fingerprint**: length and checksum of what a file held (`FileFingerprint`).
- **Save prompt**: the question whether to save documents with unsaved changes before they close, Rustide exits, or Git
  reads their files.
- **Exit work**: what a feature has to finish before Rustide ends, such as changing a repository or writing a file, with the
  longest time it may take (`ExitWork`). Every way out leads through `exit_rustide`, which asks all features at once and
  waits for them; **exit progress** says how far that is (`ExitProgress`).
- **Work in progress**: the pieces of one kind of work that are under way on any thread (`WorkInProgress`), such as files
  being saved, which an exit work can wait for.
- **Document editor**: a kind of view that opens documents, chosen by the file a person opens.
- **Tool window**: a dockable window such as the Solution Explorer.
- **Floating panel**: a floating group of tool windows that is drawn inside the main window, where the desktop does not tell a
  program the places of its windows (`FloatingPanels`). Elsewhere a floating group has a window of its own
  (`FloatingToolWindow`). The **floating host** says which of the two it is (`FloatingHost`).
- **Default place**: where a tool window is until the user moves it, and again after Reset Window Layout
  (`DefaultPlace`): docked at an edge of the main window or **below the documents**, or floating, and then closed until
  it is shown.
- **Window layout**: where the tool windows and the main window are, kept from one run to the next (`WindowLayout`) in a file
  beside the settings (`WindowLayoutFile`). It has a **section** for each kind of thing it keeps. A tool window that stands in
  it and that nobody has registered is **absent**: it takes no room and comes back to its place when it exists again.
- **Arrangement**: where all tool windows are, as one thing that can be switched. The **usual** one is in force until a
  feature switches to one of its own, which has a name (`ToolWindowArrangement`), such as that of debugging sessions.
- **Monitor**: a screen of the desktop with the part of it that windows can use (`Monitor`). Each counts in logical pixels of its
  own scaling, so a place is only known together with its monitor (`MonitorId`). A window is **reachable** when enough of its
  title bar can be seen to move it.
- **List with columns**: the control for tool windows that list things with several properties (`ColumnList`): **headings**
  over the **columns** (`ListColumn`), and under them rows of one **cell** for each (`ListCell`). Its rows are known by
  their **keys** (`ListRows`), so that the selection and the place on the screen stay while rows come and go.
  A list **with groups** has a **group strip** at its left: the row that stands for a group shows its **expander** there, the
  triangle that says whether the rows under it are shown (`RowExpansion`), and each row under a group a part of the **guide**,
  the bar that joins the rows of one group. A cell of **classified text** draws each part in the color of its classification.
- **List selection**: which rows of a list are selected (`ListSelection`). The **anchor** is the row a range starts from, the
  **current row** the one the keys go on from.
- **Text field**: a box the user types into (`TextField`), with one line, such as the editor's zoom box, or with several.
  In one with one line, Enter and Esc report to the view that owns it. A long line of one with several lines wraps: its
  text goes on in the next **row** (`TextRows`), without a line break.
- **Row source**: what a tree control asks for the rows it is about to draw (`TreeView::set_row_source`), so that rows
  out of view are never built.
- **State**: what a feature shows, registered under a stable identifier so that agents and tests can read it
  (`StateRegistry`). A **long state** has a list that can grow with the solution, such as the rows of Solution
  Explorer, which is read in parts; every other state is read whole.
- **Part**: the items of a long state's list that one read asks for (`StatePart`): where they start and how many there
  are at most.
- **Command**: a user action with a stable identifier; menus, keys and automation all run commands.
- **Placeholder**: a command that the shell lists as not implemented until a feature registers the real one, which takes
  its place (`CommandDispatcher::register_placeholder`).
- **Agent access**: whether AI agents may run a command (`AgentAccess`): a **harmless** command always, a **dangerous** one
  only with the permissions it needs, and a **user only** one never. What a command that **depends on the state** needs is
  worked out each time it is run (`CommandAgentNeeds`), such as for the answer to a question. People may always run all of
  them.
- **Agent connection**: an AI agent's link to Rustide, from when it connects until it ends (`AgentConnectionId`). The **agent
  folders** are those whose files the agent may use: the ones it was given when it connected, and the open solution's
  (`AgentFolders`).
- **Origin**: on whose behalf a command runs or a question is asked: the user, an agent or Rustide itself
  (`CommandOrigin`). The **origin in force** is the one behind what runs right now (`CommandDispatcher::origin`).
  **Later work** is what a command leaves for the end of the update in which it runs, such as an event that a
  subscriber answers; an agent's later work has the agent's origin.
- **Closed folder**: a folder whose files AI agents cannot open, change or save, whatever their permissions, such as the
  folder of Rustide's settings (`ClosedFolder`). Folders named `.git` or `.rt` are always closed. The text of such a file
  is **withheld** from agents also while the user has it open: a state says so in the place of the text. **File access** is
  the answer to whether somebody may use a file, and if not, why (`FileAccess`).
- **Lost document**: a document that was open with a solution and did not come back with it, because its file is gone or no
  editor shows it any more (`LostDocuments`).
- **Destination**: where a path leads once its links are followed (`PathDestination`). A document keeps the one of its file.
- **Permission**: something dangerous that the user can allow AI agents to do, such as Run Programs (`AgentPermission`).
  All are off until the user turns them on by hand.
- **Permission group**: the frame on the page Dangerous Actions that a permission stands in. A permission with its group, its
  setting and its risk in a few words is a **permission entry** (`AgentPermissionEntry`). It is **needed** while a command
  that works, or an answer to a question, names it.
- **Acceptance**: whether AI agents can reach this Rustide now (`AgentAcceptance`). It follows the user's switch for MCP a
  moment later, and says why when it cannot.
- **Guarded value**: a value that comes from a sensitive source, such as a word that a person selected in the output of a
  debugged program, together with its **reading needs**, the permissions without which an AI agent may not read it. What is
  made of it is as guarded, from where it is taken to where it is told (`Guarded`, `ReadingNeeds`).
- **Permission need**: a permission that a command names, for any arguments or only for some values of one argument, such
  as the way to reset a branch that throws changes away (`PermissionNeed`).
- **Group**: the rows of a menu, the buttons of the main toolbar or the items of the status bar that one feature adds
  together (`MenuGroup`, `ToolbarGroup`, `StatusBarGroup`). The shell's own rows and buttons form groups too, split by
  separators.
- **Group place**: the number that orders the groups of one menu, of the main toolbar or of one part of the status
  bar (`GroupPlace`); the shell's own groups stand at 100, 200, 300 and so on.
- **Named toolbar**: a part of the toolbar row with a name, such as Standard or Debug, which the user shows and hides
  (`NamedToolbar`). It is made up of toolbar groups; those that no other one names belong to Standard. Which are hidden
  (`ShownToolbars`) is kept with the window layout.
- **Selected kind**: what is selected in the tool window that the user works in, as far as the menus go by it: files,
  projects, references to projects or something else (`SelectedKind`).
- **Status bar item**: a text, an icon or a progress bar in the status bar, beside its message, with an optional tooltip
  and an optional command that a click on it runs (`StatusBarItem`).
- **Priority** of a status bar item: the number that says which items are **left out** first when the window is too narrow
  for all of them, the lowest first (`StatusBarItem::with_priority`). An item that always shows has none.
- **What runs**, in the status bar: something that goes on right now, such as a build, with its progress and what stops
  it. It has a place of its own between the message and the items at the right end (`StatusBarSide::Running`), where it
  is held while it runs.
- **Taskbar button**: the main window's button in the taskbar of the operating system (`TaskbarButton`), which can show the
  same progress as the status bar: a **share**, or a moving **band** while nobody knows how much there is to do.
- **Key context**: the name of a view whose shortcuts work only while it holds the focus, such as `Editor`.
- **Navigation history**: the list of places the user has worked at in the main window, which Navigate Backward and
  Navigate Forward walk through (`NavigationHistory`, kept by `NavigationService`); it has no size limit.
- **Place**: one entry of the navigation history (`NavigationPlace`): a position in a document, or a tool window with
  the item selected in it. Places of a document move with its text as it is edited. The search history has places of its
  own.
- **Jump**: a move that records a place: opening or activating a document or a tool window, or moving the caret 11
  lines or more at once.
- **Enablement**: whether a registered command can run right now (`CommandEnablement`); a disabled command draws
  disabled and does nothing when its shortcut is pressed.
- **Visibility**: whether menus list a command's rows right now (`CommandVisibility`), such as Start Automatic Outlining
  in the place of Stop Outlining while outlining is off. A menu asks when it opens.
- **Run check**: whether an enabled command has something to do right now (`CommandRunCheck`); one that has not draws as
  usual, does nothing and shows no message, and only its outcome says why, such as Home in the Solution Explorer while
  the whole solution is shown.
- **Starting command**: a command that starts an operation, such as a build, which goes on after the command has returned
  (`CommandDispatcher::register_starting`). Its outcome has the operation's number, under which the feature's state says how
  it went. One that starts an operation only for some of its runs, and otherwise opens a dialog for example, is
  registered with `CommandDispatcher::register_maybe_starting`.
- **Setting**: something the user chooses and Rustide keeps from one run to the next (`Setting`), registered by the
  feature it belongs to (`SettingsRegistry`). Only chosen values are in the settings file (`SettingsFile`).
- **Options entry**: a section, a group of pages or a page in the tree of the options window (`OptionsEntry`). An
  **announced** entry has only a name and a place, and is red until a feature registers its page
  (`register_options_entry`).
- **Options page**: what a feature puts into the options window (`OptionsPage`): its settings, texts, buttons and links,
  some of them in groups (`OptionsItem`). A **dependent** setting is disabled while the one it depends on is off.
- **Control of a setting**: how a page shows a setting: a check box, a box for a number, or a choice from a list
  (`OptionsSetting::check_box`, `number`, `choice`), which must fit what the setting allows. A list names each value
  of its setting (`OptionsChoice`). **Wrong input** is what stands in a box for a number and is no number that the
  setting takes: it stays in the box, never reaches the setting, and OK saves nothing while there is one.
- **Harmless for agents**: a setting that AI agents may change by themselves, because it protects nobody from anything
  (`OptionsSetting::harmless_for_agents`). All others are for the user only.
- **Configuration folder**: the folder of the user's account that holds the settings file and the window layout
  (`configuration_folder`).
- **Watch**: an expression that the user keeps in one of the windows Watch 1 to Watch 4 (`WatchNumber`), whose value is shown at every pause (`Watch`). A folder watch is something else.
- **Folder watch**: what reports changes on disk to all of Rustide, whichever program makes them (`FolderWatch`). The
  folders it watches are **followed**, each as deep as its **depth** says (`FolderDepth`): alone or with its subfolders.
- **Lost changes**: changes on disk that could not be reported one by one, because there were too many at once
  (`FolderWatchEvent::ChangesLost`); everything in the followed folders is then looked at again.
- **Process tree**: a program that Rustide runs in the background, with everything that program starts in turn
  (`ProcessTree`). Cancelling an operation ends the whole tree. It is ended **by force** when its work can be done again, as
  a build's can; otherwise its programs are asked to end.
- **Command label**: what a command is called right now (`CommandLabel`); menus and tooltips ask for it when they are
  drawn, because some commands are named after what they apply to, such as "Save Customer.cs".
- **Bringing forward** a tool window: showing it where it last was because something has news in it, without taking the user
  there (`DockingService::bring_forward`), unlike **showing** it, which the user asks for and which moves the focus to it.
- **Tool window in use**: the tool window the user works in, the one that last took the keyboard focus, or none while
  they work in a document (`ToolWindowInUse`).
- **Text field in use**: the text field the user works in, or none while they work elsewhere (`TextFieldInUse`). Opening a
  menu or a list does not end it.
- **Edit target**: what an editing command changes when no document is named: the text field in use or the active
  document (`EditTarget`). A tool window in use that has commands of its own for rows of the Edit menu
  (`ToolWindowEditCommands`) is one too.
- **Undo list**, **Redo list**: the lists of steps under the toolbar's Undo and Redo (`UndoListPopup`). The selected steps
  always reach from the first row down, and the **count line** under the rows says how many a click takes.
- **Undo direction**: whether steps are undone or redone (`UndoDirection`).
- **Selected items**: what is selected in the tool window in use, as far as Save Selected Items names it
  (`SelectedItems`). A tool window whose items stand for files says which ones (`ToolWindowSaving`).

## Output and Error List

- **Output**: the text that one feature writes to the Output window, under its own name, such as "Build" (`OutputText`,
  registered with `OutputService`). The **chosen output** is the one the window shows.
- **Message**: a text in an output, or an entry of the Error List, that a tool reports with a **severity**: error,
  warning or message (`OutputMessage`, `Severity`). The third severity has the same name as the whole.
- **Block**: some lines of an output that follow each other and are kept and removed together (`OutputBlock`).
- **Line kind**: what a line of an output is, such as an error, a warning or a build message, which decides its color
  (`OutputLineKind`). It comes from what wrote the line where that is known.
- **Line number**: the number of a line among all lines written since the output was last emptied. It stays the same when
  older lines are removed (`OutputSnapshot::number_of`, `index_of`).
- **Summary**: what a message says without its place, such as "error CS0103: ...", for the status bar
  (`OutputLine::summary`).
- **Reading**: how the user reads one output: where it is scrolled to, the caret, the selection and the **opened line**,
  whose place was opened last (`OutputReading`). It **follows** the output while new text scrolls into view by itself.
- **Window state**: what the Output window adds to the state `output.text` because only it knows it, such as its toolbar.
- **Entry**: an error, a warning or a message in the Error List (`ErrorListEntry`), with an id that no other entry ever
  gets (`ErrorListEntryId`).
- **Source**: a feature that adds entries to the Error List under its own name (`ErrorListSource`). It replaces only its
  own entries.
- **Run**: one time that a source looks at the projects, such as a build. Entries of earlier runs go project by project. A run **reports**
  by adding an entry, finishing a project or ending; until then the Error List says that nothing was built.
- **Left-out entries**: those the Error List counts but does not keep, because there are too many.
- **Publishing**: making the entries added so far readable, as one snapshot (`SharedErrorList`).

## Building

- **Build**: one time that Rustide builds the solution, from its command to its end, with a number that no other build has
  while Rustide runs (`BuildRecord`). It has **ended** when nothing it started runs any more and all it said can be read.
- **Build process**: the host in its build mode (`HostLaunchOptions::for_builds`), started for one build and ended with it
  (`BuildRun`). It is no language host, and the language services never notice it.
- **Project number**: the number of a project in one build, in the order in which the projects start or turn out to need
  nothing (`ProjectNumber`).
- **Batch**: lines of output that the build process sends at once. Rustide tells it when one is **taken**, so that no more
  than a few are on their way.
- **Abandoned build**: the build of a solution that was closed. It is cancelled, shows nothing any more, and does not keep
  the next one from starting.
- **Turn**: while a build has it, what it says goes to the output and the Error List (`BuildReporter`).
- **Build text**: what the status bar says of the running or last build. While one runs it comes back within a second after a
  message of another feature; after the end the next message replaces it.
- **Cancel limit**: how long a cancelled build gets to end by itself before it is ended by force.
- **Unloaded project** (`ProjectState::Unloaded`): one that the user has taken out of the session without taking it out of
  the solution. It is not read, built or searched until it is loaded again. A **failed project** is one that should be loaded
  and could not be; neither of the two is loaded.
- **Startup item**: what Start and Start Without Debugging start, shown by the button of that name in the debug toolbar.
  It is one project, the **startup project** (`StartupCandidate`), or a launch profile. The **startup choice**
  (`StartupChoice`) says which: the project of the current selection, a single project, or a profile.
- **Launch profile**: a named list of projects of a solution that are started together, in order, each with the debugger or
  without (`LaunchProfile`, `LaunchAction`). It is kept beside the solution, in a file that is **shared** with others or
  in one that is the user's own (`LaunchProfiles`).
- **Global using**: a namespace or type that every file of a project knows without naming it (`GlobalUsing`). The project
  file names its **own** ones; the **imported** ones come from .NET or another file.
- **Launch settings**: what `Properties/launchSettings.json` of a project says about starting it: arguments, environment
  variables and the working folder (`LaunchSettings`). They are the project's own; a **launch profile** is the solution's.
- **Start target**: how the program of a project is started once it is built (`StartTarget`): the command, its arguments,
  the working directory, and whether it is a **console program**, which wants a console window. A library has none.
- **Start**: one time that Rustide builds the solution and then starts the startup project, with a number that no other
  start has while Rustide runs (`StartService`). It **waits** until its program was started or was not. It starts the
  program by itself or hands it to the debugger (`StartKind`); a start under the debugger follows its debugging session
  from then on.
- **Console host**: `rustide-cli console`, under which a console program runs in a console window of its own, so that
  the window stays open when the program has ended and says how it ended. For a program under the debugger it opens the
  **console window** (`ConsoleWindow`), into which the program moves by itself: the **startup hook**, a small library of
  ours that the .NET runtime runs before the program's own code, does that. Host and hook reach Rustide over the pipe of a
  `ConsoleServer` and prove with a **console secret** each (`ConsoleSecret`) that they belong to the window.
- **Console screen**: what a console window shows, as its host tells Rustide (`ConsoleScreen`): lines of text, cleaned and
  no more than the last 300.

## Solution Explorer

- **Full tree**: the solution's whole tree as the Solution Explorer shows it without a search, as opposed to the
  results of one.
- **Search query**: the text typed in the search box, taken apart into the words and phrases a name is compared with
  (`SearchQuery`).
- **Match**: a node whose text a search query finds. The parts of its text that the query found are highlighted.
- **Searched tree**: the matches of a search query with the parents that lead to them (`SearchedTree`). It is found in
  steps, so that it can be shown while the search still runs.
- **Search history**: the full trees and searches that Back, Forward and Home of the Solution Explorer's toolbar move
  through (`SearchHistory`). Each is a place (`SearchPlace`); it is separate from the navigation history.
- **Expansion**: which nodes of a tree are expanded (`Expansion`); the full tree and the results of a search each have
  their own.
- **New item**: a file or folder to be made, as the user named it (`NewItem`): the folders before its name and the name
  of the file, if it has one. Its **place** is the project or the folder of one that it is added to (`NewItemPlace`).
- **File operation**: something the Solution Explorer does to files on the disk, such as adding a list of new items
  (`FileOperations`). It runs in the background, one at a time, and can be stopped between two items.
- **Project model**: what the kind of a project decides about operations on its files (`ProjectModel`): whether an item
  can be added, and which files would have to be written for that (`ProjectChange`).
- **Container project**: a project whose file ends with `.dcproj` (`ProjectKind::Container`). It names the files with which
  a container engine runs several containers together, and it is no C# project.
- **Item pattern**: an entry of a project file that names files by a pattern, such as `**/*.cs` (`ItemPattern`). A
  project whose patterns take a new file contains it without a change to the project file.
- **New file contents**: what a language puts in a new file (`LanguageSupport::new_file_contents`), from the file's name
  and its place in the project (`NewFilePlace`).
- **Reference** between projects: an entry in a project file by which a project uses the types of another one
  (`ProjectReferences`). A project **depends on** another one when it references it, directly or through others
  (`DependentProjects`); a reference that would make two projects depend on one another closes a **circle** and is refused.
- **Kind of project**: what New Project offers (`OfferedProjectKind`), one for each language; the .NET SDK calls it a template. Each version of the SDK
  brings its own **edition** of a kind (`ProjectKindEdition`). A **creation plan** names every file and folder before the first one is made
  (`ProjectCreationPlannedNotification`).
- **Creation** of a project: one time that a project is made with a host of its own and gets into its solution (`CreationRun`), as somebody wanted it
  (`WantedCreation`). Its **ground** is what was on the disk right before (`CreationGround`), of which nothing is ever taken away. A **kept file** is one that
  was not taken away after a creation that broke off (`KeptFiles`).

## Find in Files

- **Match**: a part of a file's text that the search finds. Matches do not overlap, and one can go on over several lines.
- **Result**: a line in which at least one match begins, with all its matches **highlighted**. It is what the list shows
  and what the number of matching lines counts.
- **Place to look in**: the choice of files a search goes through, such as the entire solution or the current directory.
- **Searched file** and **unread file**: a file whose text was searched, and one that should have been but could not be
  read. Files that are left out, such as binary ones, are neither.
- **Find step**: one Find Next, Find Previous or Skip File. It looks for the next match from the caret on and opens it; it
  does not touch the list of results.
- **Choice**: something that the user sets in the window "Find and Replace", such as the text or the place to look in
  (`FindChoice`). A **search option** is one that is on or off and says what matches, such as Match case (`SearchOption`).
- **Text at hand**: what is selected in the active document, or the word at its caret. The window begins with it.
- **Result row**: a row of the list: a result, or a **group**, which is a folder or a file with the number of results in it
  (`ResultRows`).

## Building

- **Build mode**: the language host started to build one solution (`BuildSession`), in a process of its own for each build.
- **Build plan**: what a build covers (`BuildPlan`): the solution's projects that take part, those they need from outside it,
  each with its own configuration and platform, and the projects **left out** of the solution configuration.
- **Need**: a project needs another when it has to be built after it, because it references it or because the solution file
  says so. Projects that need each other form a **circle**, which fails.
- **Project number**: a project's number in one build (`ProjectNumber`), counted from 1 in the order in which projects start
  or are skipped.
- **Build output**: something a build says (`BuildOutput`): a **plain line**, or one with a **diagnostic** (`BuildDiagnostic`),
  which is an error, a warning or a message as data.
- **Batch**: the build outputs sent in one message. It is **pending** until the frontend has **taken** it, and the host sends
  only a limited number ahead.
- **Omitted output**: plain lines the host left out because they came faster than the frontend took them; only their number
  arrives.
- **Up to date**: the result of a project for which nothing ran that writes a file. A **skipped** project was not looked at.
- **Worker process**: a process of MSBuild that builds projects for the host. The host itself builds none. In each one, the
  **worker logger** chooses what the host gets to know (`WorkerLogger`).
- **Quiet task**: a task of MSBuild that says nothing about whether a project was up to date (`QuietTasks`).

## Git

- **Repository**: the Git repository that the open solution lies in. Its **top folder** holds the files, and its **data
  folders** hold what Git keeps about them.
- **Repository snapshot**: everything the Git parts show about the repository as it was at one moment
  (`RepositorySnapshot`). All of them show the same one.
- **Read**: finding out the repository's state with the installed Git, in the background (`RepositoryReader`). What it
  finds is a **reading** (`RepositoryReading`): a snapshot, or why there is none.
- **State number**: the number that grows when what is known about the repository has changed, so that parts of
  different states are not mixed.
- **Repository path**: the path of a file relative to the top folder, as bytes, because it need not be valid text
  (`RepositoryPath`). Its **quoted form** names such a path exactly; its **shown text** is for people.
- **Committed version**: what Git tells of a file in a commit, as a checkout would write it: a text, or why there is none
  (`CommittedVersion`).
- **Version without a text**: a version in a comparison that is there but is no text, or too large to compare its lines
  (`VersionWithoutText`). It is compared **as a whole**: the same or not.
- **Section**: where a changed file is listed: **unmerged**, **staged**, or **changes** that are not staged
  (`ChangeSection`). A file can be in two.
- **Ongoing operation**: a merge, rebase, cherry-pick or revert that was started and is not finished
  (`OngoingOperation`). Its **current** side has the user's own commits; the other is the **incoming** one.
- **Followed branch**: the branch on the server that a branch exchanges commits with (`FollowedBranch`). **Outgoing**
  commits are not on the server yet, **incoming** ones are not in the branch yet (`CommitCounts`).
- **Operation**: something Rustide has Git change in the repository, such as staging files or a commit (`GitOperation`).
  Not to be confused with an ongoing operation, which is Git's own. An **operation runner** does it in the background
  (`OperationRunner`), and how it ended is its **outcome** (`OperationOutcome`).
- **Over**: an operation is over when the repository has been read again after it ended. Until then it counts as running.
- **Message bar**: the place that says how the last operation went (`BarMessage`).
- **Unfinished commit message**: what the user has typed for the next commit of a repository (`CommitMessages`).
  Rustide keeps it in a file from one run to the next (`CommitMessageFiles`).
- **Merge block**: neighboring lines in which at least one of the two versions of a merge differs from their common text.
- **Open conflict**: a merge block that both versions changed differently and about which nobody has decided yet.
- **Merge editor**: the tab in which the two versions of a file in conflict are merged into one text, its **result**
  (MergeEditorTab). **Accepting** the merge writes the result into the file and stages it (AcceptedMerge).
- **Row room**: empty rows between two lines of a text, which keep it level with the texts beside it (`RowRooms`).
- **Marked block**: lines of a text that the tab of a feature draws with colors, a border or a check box
  (`MarkedBlock`).
- **Text bar**: a bar above the text of a document with which a feature says something of the file (`TextBar`).
- **Prepared message**: the message that Git has ready for the commit that finishes a merge, cherry-pick or revert.
- **Scope**: which changes a commit takes: what is staged, all of them, or all but new files (`CommitScope`).

## Debugging

- **Debugger**: netcoredbg, the program that Rustide runs as a process of its own to debug a .NET program, and talks to
  over the Debug Adapter Protocol (`DebugAdapterClient`). Only `rustide-debug-adapter` knows it (AGENTS.md rule 27). One
  debugger serves one debugging session and is never started again.
- **Debugged program**: the program that the debugger started and controls.
- **Adapter request**, **adapter response**: what Rustide asks of the debugger and what the debugger answers
  (`AdapterRequest`, `AdapterResponse`). A request that the debugger answers with a refusal fails as refused; the session
  goes on.
- **Debug adapter event**: something that the debugger reports without being asked (`DebugAdapterEvent`): the program
  paused, runs on, wrote something, loaded a module, ended.
- **Frame**: one call on the call stack of a paused thread, with the statement it is at (`CallFrame`). The debugger
  lists the newest first. A frame without a source file belongs to code whose source the debugger does not know.
  A debugging session knows the newest frames of the thread that paused, or why the debugger did not list them
  (`PausedFrames`), and forgets them when the program runs on.
- **Next statement**: the statement that a paused program runs next, at the place that the debugger told
  (`NextStatement`): the file, and the lines and columns at which the statement begins and ends, counted from one, the
  columns in UTF-16 code units. It is the place of the newest frame of the thread that paused. Its document is marked
  there while the program is paused.
- **Elapsed time**: how long the program took from the step or Continue that the user asked for until the debugger had told
  of the pause (`DebugSession::elapsed_time`). The work of the debugger is in it, so it is told as "at most".
- **Mark words**: what a feature says beside the marks it has in a text (`MarkWords`): a **line note**, which stands small
  and gray behind the end of the line and is no part of the text, and the tooltip of the marks' icon in the margin.
- **Mark note**: a small icon behind the line in which a mark ends (`MarkNote`), with a window that can point at it
  (`NoteWindow`). The **pause note** is the one that a feature gives to the pause of the debugged program; whoever marks the
  statement of the pause puts it there. The **exception window** (`ExceptionWindow`) is such a window.
- **Breakpoint line**, **breakpoint status**: a breakpoint of a source file as the debugger is told it (`BreakpointLine`),
  and what the debugger says about it (`BreakpointStatus`): its own identifier of it (`AdapterBreakpointId`), the line it
  is at, and whether it is **bound**, which means that code of the program belongs to it so that the program pauses
  there, or why it is not. The breakpoints of a file are always told together, and take the place of the earlier ones.
- **Session breakpoint**, **binding**: a breakpoint as a debugging session knows it (`SessionBreakpoint`): the line it
  was set on, and its binding (`BreakpointBinding`), which is what the debugger says about it: nothing yet, bound at a
  line, or not bound and why. A session knows the breakpoints of each source file from the moment they are set in it
  until it ends; which breakpoints the user has is kept elsewhere.
- **Breakpoint**: a place in a source file at which the user wants a debugged program to pause (`Breakpoint`): the file, the
  statement and whether it is on. The breakpoint service keeps all of them (`BreakpointService`), each as a listed
  breakpoint with an identifier (`ListedBreakpoint`, `BreakpointId`).
- **Label**, **breakpoint group**: words that the user gives a breakpoint to find it by, and a name under which the user puts
  several together, to switch them on and off at once. A group can be empty, and a breakpoint is in one group at most. The
  breakpoints of a solution with their groups are its **kept breakpoints** (`KeptBreakpoints`).
- **Settings box**: the embedded box Breakpoint Settings of one breakpoint (`SettingsBox`). A condition or a message in it is
  edited until its text is **taken over**, which means that the command for it has saved it.
- **Shared breakpoints file**: a file with breakpoints that the user exports and somebody imports (`SharedBreakpointsFile`). Its
  paths go from the folder of the solution, and what is in it is not trusted.
- **Pause place**: a place in a source text at which a program can pause, such as a statement or the brace of a block. The
  structure provider of a language finds them, and a breakpoint stands at one.
- **Indicator margin**: the strip at the left edge of the editor with the icons of marks, such as the dot of a breakpoint
  (`IndicatorMargin`).
- **Scope**, **variable set**: a scope is a group of variables that a frame of a paused program can see, such as its
  local variables (`VariableScope`). A variable set is the debugger's name for the variables of a scope or the members
  of a value (`VariableSetId`), by which they are asked for, in parts if there are many. A variable or member as the
  debugger shows it is a `DebuggedVariable`: name, value as text, type, and the set of its members if it has any. The
  names of sets hold only until the program runs on.
- **Current frame**: the frame of the paused program whose variables are shown: the newest one until the user chooses
  another (`DebugService::current_frame`).
- **Variables window**: a tool window with variables as a tree: Locals and Autos (`VariablesWindowKind`). A **node** is a
  variable or a member in it that is the same one from pause to pause (`NodeId`). A **statement name** is a word in a
  statement that can be the name of a variable, by which Autos chooses.
- **Value at the pointer**: the value of the variable or member that the text at the pointer or the caret names while the
  program is paused, in a box in the editor (`PointedValues`, `PointedValue`). The expression that names it is a
  `NamedValue`: the names from a variable, or from a member of `this`, on to the one that is pointed at.
- **Plan**: the steps by which the debugger evaluates an expression, or sets something (`EvaluationStep`). The language
  service makes it, and the session has it carried out (`DebugSession::evaluate_plan`). Plans and the user's expression run
  one after the other, and each plan ends once, as a `FinishedPlan` with a `PlanAnswer`.
- **Expression reader**: what a language offers so that an expression that the user typed is read before the debugger gets
  it (`ExpressionReader`). Its answer has the **facts** of the expression (`ExpressionFacts`) and the plan. An expression is
  **plain** when its syntax alone shows that the debugger can evaluate it as typed (`PlainSyntax`).
- **Sheet**: the text of the Immediate window (`Sheet`): **inputs**, each a line that was run in the paused program, with
  the lines of its answer below it, and the **last line**, which a person types in. The **history** has the inputs of the
  person (`InputHistory`).
- **Thrown exception**: the exception that a thread of the debugged program is paused at, as the debugger describes it
  (`ThrownException`): a sentence about what happened, why the debugger paused for it (`ExceptionBreakMode`), and the
  exception object with its type, message, stack trace and the exception inside it (`ExceptionDetails`).
- **Exception breaks**: at which exceptions the debugger pauses the program, beside the unhandled ones
  (`ExceptionBreaks`): those where they are thrown, and those that leave the user's code and only other code handles. Each
  is a selection of types (`ExceptionSelection`): none, all, only some, or all but some.
- **Exception choices**: what the user set in Exception Settings, as far as it differs from the defaults
  (`ExceptionChoices`), by **exception group**: the exceptions of one platform (`ExceptionGroup`).
- **Pause reason**: why the debugged program paused (`PauseReason`): a step ended, a breakpoint, an exception, the user
  asked, the program's first statement, or a reason that is not known because the message was too long.
- **Answer time limit**: how long a request to the debugger may wait for its answer before the debugger counts as not
  answering and is stopped (`ANSWER_TIME_LIMIT`).
- **The debugger stopped**: the one end of a debugger: its process ended or could not be started, it broke the protocol,
  it did not answer in time, or Rustide ended the session. Every waiting request fails and the session ends.
- **Debugging session**: one program under the debugger, from the moment it is handed to the debugger until it has
  ended (`DebugSession`). It is starting, running or paused, and says running or paused only once the debugger has
  said so; an ended session counts as stopped, as no session does (`DebugSessionState`).
- **Current program**: the one of several programs, debugged together from one launch profile, that the windows and
  commands of debugging are about (`DebuggedProgram`). Each program has a debugger and a `DebugSession` of its own; for the
  user they are one session, which the debug service holds together (`ProgramGroup`). An **unseen stop** is that of a
  program that stopped by itself while another one was shown.
- **Detaching**: letting go of a debugged program, so that it runs on without the debugger.
- **Session end**: how a debugging session ended (`DebugSessionEnd`): the program ended by itself, the session was
  stopped, the program was detached, or the debugger failed. A debugger that could not be started, or went before it had answered for the first
  time, ends a run that never became a session.
- **A session has begun** once its debugger has answered for the first time and was handed the program. Until then
  nothing shows a session; the start that waits for it is starting.
- **Debug service**: the one owner of the debugging session in the user interface (`DebugService`). It starts the
  debugger in the background, brings the debugger's answers and events back to the session, and is what commands and
  windows ask about the session; no feature holds a session of its own.
- **Phase**: how far the debugging session is, as everything that shows it tells it (`DebugPhase`): stopped, starting,
  running or paused. Stopped also stands for no session and for one that has ended.
- **Debug start**, **debug progress**: what the debug service needs to begin a session for a start (`DebugStart`), and
  what it tells of that start afterwards (`DebugProgress`): starting, running, ended, or not started with the cause.
- **Session controls**: the buttons of the main toolbar that are there only during a debugging session, right of the
  start controls: Break All, Stop Debugging and Restart, the steps, and Show Threads in Source.
- **Session step**: what follows from one thing that a debugging session took (`DebugSessionStep`): what happened in
  the session (`DebugSessionEvent`), and the answers of the debugger it now waits for (`PendingDebugAnswer`), which
  whoever owns the session brings back to it.
- **Step**: letting the paused program run to the next statement (`DebugStepKind`): into a method that the statement
  calls, over it, or out of the current method. A step ends in a pause. It is not a session step.
- **Session time**: how long the debugged program has run (`SessionTime`, kept by the `SessionClock`). It stands still while the program is paused, so
  the time line of Diagnostic Tools has no gaps for pauses.
- **Stretch**: the time that the program ran between two pauses (`RunStretch`), drawn as a bar. The pause at its end
  gives it its name and its color.
- **Diagnostic event**: something that Diagnostic Tools lists at its session time: a pause, an exception or an output
  (`SessionEvent`).
- **Diagnostic source**: where some of what Diagnostic Tools shows of the debugged program comes from (`DiagnosticSource`):
  the operating system for its memory and its use of the processor, and the program's .NET runtime for its garbage
  collections and for its exceptions, each over a connection of its own. When one fails, the others go on.
- **Debugged program event**: what the debug service tells its subscribers at the moment it happens to the debugged
  program (`DebuggedProgramEvent`): the session began, the process is known, it runs, paused, wrote, or the session
  ended. A pause that is none for the user is not told.

## Memory Profiler

- **Heap snapshot**: what was on the heap of a .NET program at one moment (`HeapSnapshotCapture` takes it). The runtime
  of the program tells it during a garbage collection, for which the program stands still: the **standstill**.
- **Told heap**: everything the runtime has told for a heap snapshot, in a file and in the order of the telling
  (`ToldHeap`), as **blocks** (`HeapBlock`). It is not looked through yet, so nothing in it has an object number.
- **Gap**: a part of the telling that never arrived, so that the heap snapshot is not complete (`HeapSnapshotGap`).
- **Object number**: the place of an object in the order of the addresses of its snapshot (`ObjectNumber`). Everything
  about objects is in arrays by it.
- **Root**: something outside of the heap that holds an object, such as a static field (`HeapRoot`, `RootKind`). An
  object is **held** when a path of references leads from a root to it.
- **Holder** of an object: an object that refers to it.
- **Direct dominator**: the nearest object that every path from the roots to an object goes through
  (`DirectDominator`). The direct dominators of all objects are a tree (`DominatorTree`).
- **Retained size** of an object: its own size and that of everything it dominates.
- **Way**: a path from the end of the stretch that all paths to an object share up to a root (`HoldingPaths`).
- **Holding stretch**: a part of the paths from an object to its roots: the one that all of them share, or one way
  (`HoldingStretch`). Not a stretch of a program's run (`RunStretch`).
- **Box** in the drawing of What Holds It: one object, named by its stretch and its place there (`HoldingBox`).
- **Left out** objects: those in the middle of a long stretch, which one box stands for until the user opens them.
- **Set**: objects that belong together, such as all of one type (`ObjectSet`).
- **Memory session**: the snapshots of the memory of one program, and the comparison of two of them (`MemorySession`).
  All of a running Rustide share one `MemoryProfiler`.
- **Memory snapshot**: a heap snapshot as the user sees it: with a name, and either still worked on, ready or failed
  (`MemorySnapshot`). Its **kept heap** (`KeptHeap`) is in memory.
- **News** of a memory session: what a background thread has finished for it (`MemorySessionNews`).
- **Leftover**: the folder of a heap snapshot that a Rustide has not deleted, because it crashed.
- **Memory analysis**: what one document of the Memory Profiler is about (`MemoryAnalysis`): a memory session, or the
  choice of a program for one.
- **Trail**: the subjects by which the user has come to the present one in the Memory Profiler (`Trail`). Each is a
  **block** (`TrailBlock`), and its **subject** is a snapshot, a comparison, a set or one object (`Subject`).
- **Opening** of a set: working out in the background which objects belong to it, before it is shown.
- **Finding** in the overview of a snapshot: objects that stand out for one reason, such as waiting for a finalizer.
- **Stretch** of the heap: addresses that belong to one generation (`HeapStretch`). Its **fill** is what is used, pinned
  and free there (`GenerationFill`).
- **Table** of the Memory Profiler: the running programs, the types, the objects of a set, a comparison, the generations,
  or the objects around one (`TableKind`). Its rows are **arranged**, which is filtered and sorted, in the background (`TableRows`).
- **Side** of a comparison: the older of its two snapshots or the newer one (`ComparisonSide`).
- **Allocation sample**: one of the few allocations that a .NET runtime tells about, which stands for the bytes of many
  (`AllocationSample`). The **allocation watch** listens for them (`AllocationWatch`), and the **allocation record** keeps them (`AllocationRecord`).
- **Allocation estimate**: how many bytes were allocated, worked out from samples, with the number of these (`AllocationEstimate`).
  It is **rough** when that is fewer than 10.
- **Call bars**: a tree of calls drawn as bars below each other, each as wide as its share of the allocated bytes (`CallBars`).
- **Rundown**: a .NET runtime telling everything that it has, such as all compiled methods, when a session with it is stopped.
- **Call place**: a method, or an address in it, together with the calls that led there from the start of the thread.
- **Allocation part**: a type, namespace or assembly, for all allocations made by its methods (`AllocationPart`).
- **Loss on closing**: what a document keeps nowhere else and saving does not write (`DocumentView::loss_on_closing`),
  such as memory snapshots. It is given up only after a question.

## Tests

- **Test**: one case that a test framework can run and give a result for (`TestItem`). It belongs to a project and a
  target framework, and has an **identifier** that stays the same from finding to running.
- **Group**: a row of the Test Explorer that holds tests: a project, a namespace, a class, or a method with several
  cases.
- **Test state**: failed, skipped, passed or not run (`TestState`). A group has the first of these that one of its tests
  has.
- **Outdated**: said of a result of an earlier run that may not hold any more, because its project has been built again
  since or because a later run did not get to its test.
- **Finding tests**: asking for the tests of the solution without running them. A **run** finds the chosen tests again
  and runs them; it has a number that no other run has while Rustide runs.
- **Run scope**: what a command says of the tests to run, before anybody has looked which those are (`RunScope`); the
  **run selection** is the tests it turned out to be (`RunSelection`), which Repeat Last Run uses again.
- **Test place**: a place in a source file as the tests are asked for it: the file, the type around the place and the
  method around it (`TestPlace`). It comes from the **caret place**, the caret of a document with the text it is in
  (`CaretPlace`), and names the tests that Run Tests runs in the editor.
- **Stack trace line**: a line of the stack trace of a failed test, as the details show it (`StackTraceLine`). An
  **entry** is a line that names a method; it has a **place** when it also names a file and a line, and is a **link**
  when that file belongs to the open solution.
- **Tally**: how far a run is, counted from the rows of the list: how many of its tests passed, failed and were skipped
  (`RunTally`).
- **Test process**: the host in its test mode (`HostLaunchOptions::for_tests`, `TestSession`), started to find or to run
  tests once and ended with that. It is no language host and no build process.
- **Test target**: what a test project builds for one of its target frameworks (`TestTarget`): the file its tests are
  found in and run from.
- **Test box**: the box that a click on the tests in the line of a reference hint opens (`TestBoxService`): one test, or a table of several.
- **Hold on builds**: what a feature puts on building the solution while it uses the built files (`SolutionBuilds`).
  Commands that build are disabled meanwhile and say why.

## Task List

- **Task**: a comment of a file that begins with a token, as the Task List shows it (`Task`). Its **description** is the
  line of the comment from the token on. A task keeps its **id** while its file says the same.
- **Token**: a word that makes a comment a task, such as TODO (`TaskToken`), with a **priority**: high, normal or low
  (`TaskPriority`). Which words are tokens is a setting (`TaskTokens`).
- **Scope**: which tasks the Task List shows: those of the entire solution, the current project, the open documents,
  the changed documents or the current document (`TaskScope`).
- **Unread file**: a file of the solution that could not be read, so that the Task List does not know its tasks.
- **Open to agents**: said of a file that every agent may use, which is one that an agent without folders of its own
  may use. Automation **gives** the tasks of these files only (`TaskLists`), and a person's window shows every task.
- **Left-out file**: a file that is not open to agents, so that automation gives none of its tasks.
- **Pending edit**: an edit of a document that its tasks have not been found again after (`PendingEdits`). Until then
  the tasks stay on their lines, moved with the edits.

## Containers

- **Container engine**: the program on the user's computer that keeps and runs containers and images. Rustide never
  talks to it directly.
- **Client**: the command-line program of a container engine that Rustide runs to list, describe and change what the
  engine has (`ContainerEngineClient`). Each run is kept to **limits** of time and output (`EngineLimits`).
- **Container entry**, **image entry**: a container, or one name of an image, as the client lists it
  (`ContainerEntry`, `ImageEntry`). A **listing** is all of one kind (`Listing`).
- **Description**: what the client says about one container or image, as the tables of the detail tabs
  (`ContainerDescription`, `ImageDescription`).
- **Passable**: an identifier or a name is passable when its form allows Rustide to hand it to the client.
- **List tab**, **detail tab**: the Containers window's tabs for its two lists, and for what it shows of the selected
  row (`ListTab`, `DetailTab`).
- **Read**: one run of the client that changes nothing, in the background (`RunningRead`). Each has a number, and only
  the answer of the last one started is taken (`ReadState`).
- **Engine action**: something that changes the container engine, such as starting a container or removing an image
  (`EngineAction`). The **operation log** holds the last ones with how they ended (`OperationLog`).

## Packages

- **Package source**: the server or folder that packages come from (`PackageSource`), named by the NuGet configuration
  files.
- **Top-level package**: one that the project file names. A **transitive package** comes with another package or project
  (`InstalledPackageLevel`).
- **Trying out** a package change: working out with NuGet what a change would bring, without writing anything into the
  project (`PreparePackageChangeRequest`).
- **Obstacle**: why a top-level package is no simple case, so that not everything can be done with it (`PackageObstacle`).
