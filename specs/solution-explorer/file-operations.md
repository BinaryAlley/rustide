# File operations in Solution Explorer

Observed in: Visual Studio 2022 (version not recorded), Windows, Dark theme, through the captures that
[context-menus.md](context-menus.md) describes and one of the options window; what a requirement calls "observed" was
seen in use with our own sample solution of SDK-style projects in a Git repository, 2026-12-19
Observer: agent session, 2026-12-18
Sources: operator-provided captures of the product (not kept in the repository);
https://learn.microsoft.com/en-us/visualstudio/ide/use-solution-explorer (page dated 2026-10-08), with its published
pictures of the Add submenu and of the dialog for a new file;
https://devblogs.microsoft.com/visualstudio/adding-new-files-just-got-a-lot-faster/ (2022-12-20: the same dialog);
https://learn.microsoft.com/en-us/visualstudio/ide/default-keyboard-shortcuts-in-visual-studio (2026-10-15);
https://learn.microsoft.com/en-us/visualstudio/ide/projects-and-solutions-options-dialog-box (2026-10-13: the options
about moving and renaming files);
https://learn.microsoft.com/en-us/visualstudio/ide/solutions-and-projects-in-visual-studio (2026-10-08: solution
folders);
https://learn.microsoft.com/en-us/azure/devops/repos/tfvc/delete-restore-files-folders (2026-05-07: the message before
deleting, and the recycle bin);
https://devblogs.microsoft.com/visualstudio/copy-files-across-instances-of-visual-studio/ (2024-11-20);
https://learn.microsoft.com/en-us/dotnet/core/project-sdk/overview (2026-07-01: which files an SDK-style project
includes by pattern); https://learn.microsoft.com/en-us/visualstudio/msbuild/common-msbuild-project-items (2026-10-20);
https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file (2025-04-11: names a file cannot have);
older versions, taken as still valid where nothing newer contradicts them:
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2010/0ebzhwsk(v=vs.100) (remove, delete,
exclude), https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2010/9f4t9t92(v=vs.100)
(existing items and links),
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2010/1ee8zw5t(v=vs.100) (solution items),
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2010/0fb6xxhb(v=vs.100) (copying),
https://learn.microsoft.com/en-us/previous-versions/visualstudio/visual-studio-2008/b85e3zdx(v=vs.90) (moving and
dragging)

## Summary

Solution Explorer is where files are made, renamed, moved and deleted. Each operation changes the disk, and where needed
the project or solution file, and everything else follows: the tree, open documents, Git and the language services. Most
projects today include their files by pattern, so their project file is left alone. Where it has to change, only the
lines concerned change. Files are never replaced or deleted without a question, and deleted ones go to the recycle bin.
This spec covers all operations on files, folders, solution folders and projects in the tree.

Each requirement names its **stage** in brackets after its id, and its source: **capture**, **observed**, **published
picture**, **public documentation**, **operator**, **inferred** or **decision** (a choice of this project). Examples use
the solution `SampleSolution` with the project `Sample.Library`, its folders `Models` and `Services` and the file
`Customer.cs`.

## Stages

Each is meant as one task for one implementer and can be shipped on its own. Until a stage is built, its commands stay
registered as not implemented and red (NOTDONE-001).

| Stage | Name | What the user can do after it | Needs |
|---|---|---|---|
| 1 | New | add a new file or folder to an SDK-style project | |
| 2 | Delete | delete a file or folder | the question dialog, stage 1 |
| 3 | Rename | rename a file or folder in place | |
| 4 | Project files | do the same in projects that list their files, and with files a project names one by one | 1 to 3 |
| 5 | Copy and move | cut, copy and paste, also with the file manager; add existing files, or links to them | 2, 4 |
| 6 | Several at once | select several items, and delete, cut and copy them together | 2, 5 |
| 7 | Drag | move and copy by dragging | 5; better after 6 |
| 8 | Solution folders | solution folders and the files in them; take items and projects out of the solution | 2, 3 |
| 9 | Rename projects | rename a project and the solution | 4, 8 |
| 10 | Later | the requirements marked so, each with what it waits for | |

Of stage 4, renaming and deleting are built: the entries of the project files follow. Stages 5 and 7 are built, except
the option of FILEOP-126 and the entries of empty folders in project files that name each file. Of stage 6, deleting several items is
built, and of stage 8 Remove on links. Of stage 10, Exclude From Project and Include In Project are built. Adding a file or a folder still does not write a project file. Such an operation (FILEOP-091) does not run, and the status bar says "This would change Sample.Library.csproj, which Rustide cannot do yet." (AGENTS.md rule 30).

## Requirements

### What holds for every operation

- **FILEOP-001** (stage 1) — **The same steps each time** (decision): check whether it can be done; ask, if it has to be
  asked (QUESTION-037); change the disk; change the project or solution file, if needed; tell everything that shows the
  files. Checks that do not need the disk happen at once; everything else runs away from the UI thread (AGENTS.md rule
  24).
- **FILEOP-002** (stage 1) — **All or nothing for one item.** If a later step fails, the earlier ones are taken back: a
  renamed file gets its old name again when the project file cannot be written (decision). With several items see
  FILEOP-143.
  - **Files that were copied or moved** (decision, 2026-12-30). Whether the project file can be written is looked at before
    the first file is touched; if it cannot, nothing is copied or moved. If writing it fails at the very end all the same, the
    files stay where they came, nothing is deleted, and the failure says that the project's entries were not written.
- **FILEOP-003** (stage 1) — **Nothing is ever replaced without a question**, also when a file appears at the target
  between the check and the change (decision).
- **FILEOP-004** (stage 1) — **One operation at a time.** While one runs, the commands of this spec are disabled, and so
  they are while Git replaces files (GITBASE-032). One that takes longer than half a second shows the progress line of
  SESEARCH-068 over the tree, and the status bar says what is done. Esc in the tree stops it after the current file;
  what is done stays done, and the status bar says how far it came (decision).
- **FILEOP-005** (stage 1) — **Not undoable for now** (operator, UNDOREDO-045). None of these operations is a step of a
  document's history or a global action. Questions say what brings a file back, if anything does. Ctrl+Z in the tree
  goes to the active document (UNDOREDO-010) and never brings a file back.
- **FILEOP-006** (stage 1) — **Which item.** A command acts on the selected node, or on the one its menu was opened on.
  With the focus in the tree, the Edit menu's Cut, Copy, Paste and Delete run these commands, enabled as they are
  (capture for the rows, MENUBAR-028; inferred that they act on the tree).
- **FILEOP-007** (stage 1) — **What each kind of node has** (capture for the menus of the solution, solution folders,
  projects, folders and files; public documentation for links and solution items; the rest inferred):

  | Node | Add | Rename | Delete | Remove | Cut | Copy | Paste into it |
  |---|---|---|---|---|---|---|---|
  | Solution | yes | yes | | | | | yes |
  | Solution folder | yes | yes | | yes | yes | | yes |
  | File in a solution folder | | yes | | yes | yes | yes | |
  | Project | yes | yes | | yes | yes | | yes |
  | Folder of a project, also Properties and wwwroot | yes | yes | yes | | yes | yes | yes |
  | File of a project, also a nested one | | yes | yes | | yes | yes | |
  | Link to a file elsewhere | | | | yes | yes | yes | |
  | Dependencies and what is below it | not in this spec | | | | | | |

- **FILEOP-008** (stage 2) — **Delete and Remove are two commands with one key.** Delete takes a file off the disk;
  Remove only takes an item out of the solution or project, and the file stays (public documentation). No node has
  both, so Del and Edit > Delete run the one the selected node has (SECTX-007).

### Kinds of projects

The tree knows nothing about MSBuild. Other kinds of projects, for Rust or C++, come later (operator), and their
operations must look and work the same.

- **FILEOP-010** (stage 1) — **The tree asks, the project's kind decides.** For each operation, Solution Explorer hands
  the project's kind the files and folders concerned, as they were and as they will be, and gets back one of three
  answers: nothing has to be written; these changes to these files have to be written; it cannot be done, and why. The
  disk work, the questions, the clipboard, open documents and the tree are the same for every kind (decision).
- **FILEOP-011** (stage 1) — **What a kind says about a node**: whether files and folders can be added, renamed, moved
  and deleted there, and how a new file there is named at first (FILEOP-022). A command the kind does not allow is
  disabled, not hidden (decision).
- **FILEOP-012** (stage 1) — **What a project contains** is always the answer of the kind's own reading of the project,
  never a guess from the disk. After an operation the tree shows the expected change at once and corrects itself when
  the project has been read again (decision).

### New files

- **FILEOP-020** (stage 1) — **Add > New Item...** (Ctrl+Shift+A; published picture, public documentation) on a project
  or a folder opens the dialog "Add New Item". With a file selected, Ctrl+Shift+A adds to the folder the file is in;
  with the focus in a document, to the folder of that document's file in the tree (inferred). Shift+F2 opens it too
  (public documentation). The product also has a row "Class..." (Shift+Alt+C, observed); FILEOP-200 and open question
  16.
- **FILEOP-021** (stage 1) — **The smallest first version of the dialog** (published picture and observed for all but
  the message; the product shows only the folders below the project before the box, such as "Models/", and has messages
  in boxes of their own, after which the dialog is open again with the whole name selected):

  | Part | What it is |
  |---|---|
  | Title bar | "Add New Item", close button |
  | Folder | the place the file goes to, as text before the box: the project's name and the folder, with `/` between them and at the end, for example "Sample.Library/Models/" |
  | Name | a text field in the same row, up to the right edge |
  | Message | one line below it, empty while the name is good |
  | Show All Templates | a button at the left, in the not-implemented red (stage 10) |
  | Add, Cancel | at the right; Add is the default button |

  It has the look, colors and keys of Rustide's other dialogs (THEMEDARK-185, THEMEDARK-205; operator for following the
  theme). It is 460 px wide, and a long folder is cut in its middle so that the box keeps 240 px (decision).
- **FILEOP-022** (stage 1) — **The name at first** is one that can be used as it is: `Class1.cs` in a C# project, with
  the lowest number that is free in the folder, and `File1.txt` where the kind of project says nothing else (decision;
  this dialog of the product shows "FileName.cs", observed, the larger one "Class1.cs"). The part before the
  extension is selected, so typing replaces it and keeps the extension (observed). Esc empties the box while
  its text is the one the dialog put there, so that a name without or with another extension can be typed (public
  documentation, observed; the empty box then shows a dimmed example of what can be typed, and Add is disabled);
  otherwise Esc closes the dialog (observed for the second Esc).
- **FILEOP-023** (stage 1) — **What can be typed** (public documentation):
  - a name with any extension or none, such as `README` or `.gitignore`; nothing is added to it (the product asks first
    whether a name without an extension is meant, with OK as the default, observed; Rustide does not);
  - folders before the name, with `/` or `\` between them; those that do not exist are made;
  - only folders, ending with `/`: they are made, and no file;
  - several, separated by commas: all are made.

  `..`, a drive or a `/` at the start are refused: the dialog makes files below the folder it shows (decision). The
  message for them is "Only names and folders below this one are possible here.", and for nothing between two commas
  "A name is missing between two commas." The same name twice in one list, without regard to case where the disk makes no
  difference, is refused with "Customer.cs is in the list twice.", and so is one that would be a file and a folder, as in
  `Data, Data/Order.cs`. A comma at the start or the end is refused like one with nothing beside it. Nothing of a list
  is made when one entry is refused (decision, 2026-12-19).
- **FILEOP-032** (stage 1) — **One dialog at a time** (decision, 2026-12-19). While the dialog for a new item is open, the
  commands that would open it are disabled, and an agent that runs one is told "The dialog for a new item is open
  already." Nothing in the open dialog changes.
- **FILEOP-024** (stage 1) — **The message** follows the typing, and Add is disabled while there is one (decision). An
  empty box has no message, but Add is disabled. A bad name has that of FILEOP-075. For a name that exists it says
  "Customer.cs already exists here." Nothing is replaced from this dialog.
- **FILEOP-025** (stage 1) — **Add** makes the file and closes the dialog. The tree expands the folder and selects the
  new file, and the file opens in the editor (observed). Of several files all open, the last one active (observed). If
  the file cannot be made, the dialog stays open and shows the reason as its message.
- **FILEOP-026** (stage 1) — **What is in a new file** depends on its extension (public documentation: an empty file or
  a simple C# class). The contents are written by us:

  | Extension | Content |
  |---|---|
  | `.cs` | the namespace, and an empty `internal class` named like the file. A name of `I` and another capital letter makes an `internal interface` (observed). The product puts five `using` lines before it, also where the project has them implicitly (observed); Rustide does not (decision) |
  | `.json` | `{` and `}` on two lines (decision; the product's is empty, observed) |
  | `.xml`, `.config` | the XML declaration |
  | any other, or none | nothing |

  ```csharp
  namespace Sample.Library.Models;

  internal class Customer
  {
  }
  ```

  The namespace is the project's root namespace and the folders below the project, each made into a valid name. The
  form with braces is used when the project's language version does not know the short one. The class is named after the
  file up to its first dot, with the characters that a name cannot have replaced as FILEOP-019 says; if nothing usable is left, the file holds
  the namespace only. New files are UTF-8 without a byte order mark and have the system's line breaks (decision; the
  product writes a byte order mark, observed).
- **FILEOP-029** (stage 1) — **C# files use a file-scoped namespace**, `namespace Sample.Library.Models;`, without braces
  and without indenting what follows (the product used braces for a new class and interface, observed). This holds for
  every kind of type Rustide ever creates a file for: class, struct, record, enum, interface and any other, also from
  the templates of stage 10 (operator, 2026-12-18). Only in a project whose C# version does not know this form, below C#
  10, the namespace has braces, because the new file would not compile otherwise (decision).
- **FILEOP-019** (stage 1) — **Names in a new C# file** (decision, 2026-12-19). What cannot stand in a name of C# becomes
  "_", one that begins with a digit gets "_" before it, and a keyword gets "@", so `class.cs` holds `@class`. The same
  holds for each part of the namespace that comes from a folder. The setting of OPTCSHARP-005 decides between
  file-scoped and block-scoped; an `.editorconfig` of the solution will go before it once Rustide reads such files.
- **FILEOP-027** (stage 1) — The contents come from the language that owns the extension, through an extension point, so
  that a later language brings its own (AGENTS.md rule 57).
- **FILEOP-028** (stage 10) — **Show All Templates**: a window with a list of templates by category, a search box, a
  description, the name, and "Show Compact View" to come back; Rustide remembers which of the two was used last (public
  documentation for the two buttons and the remembering, the rest inferred). Also a list of extensions in brackets, such
  as `Customer.(cs, json)` (public documentation). It is a feature of its own with its own spec.

### New folders

- **FILEOP-030** (stage 1) — **Add > New Folder** on a project or folder makes a folder named `NewFolder1`, with the
  lowest free number, selects it in the tree and starts editing its name as FILEOP-070 says (observed; the product's
  first name is `NewFolder`, without a number). Esc while editing keeps the folder with that first name (observed).
  A folder with another name can be made at once with FILEOP-023, and a command that gives the name edits nothing
  afterwards. Nor does a folder that an agent made: a new name needs a permission that New Folder does not (decision,
  2026-12-29).
- **FILEOP-031** (stage 1) — **Empty folders.** An SDK-style project includes files, not folders, so an empty folder is
  in none of its patterns. Rustide shows empty folders on disk inside such a project, except where the project leaves
  everything out, such as in the build output, and writes nothing into the project file for them. A folder that holds
  only files the project does not include is not shown (decision; the documentation knows a placeholder entry for empty
  folders, which Rustide reads, and writes only in projects that list their files, FILEOP-091). The product writes that
  entry also for an SDK-style project when an empty folder is made in the tree, and does not show an empty folder that
  another program made (observed, also when the solution is opened). A folder whose last file was moved away stays in
  the product's tree for the time being (observed).

### Existing files and links

- **FILEOP-035** (stage 5) — **Add > Existing Item...** (Shift+Alt+A; published picture, public documentation) opens the
  operating system's dialog for choosing one or more files, starting in the target folder. Chosen files that lie
  elsewhere are **copied** into the target folder (inferred; the documentation says "directly", as opposed to a link).
  Files that lie there already are not copied; if the project leaves them out, they become part of it. The rest is as
  for pasting (FILEOP-122). They are selected in the tree but not opened (inferred).
  - **In detail** (decision, 2026-12-30). Only files can be added this way, no folders. The dialog starts where the operating
    system has it start, since the toolkit cannot name a folder for it. An agent names the files in `paths`, with semicolons
    between them as in `nodes`, each with its full path; without them it is refused, because the dialog is for a person.
- **FILEOP-036** (stage 5) — **A link** adds the file to the project and leaves it where it is (public documentation).
  The product offers it in a list at the Add button of its dialog, which the operating system's dialog does not have, so
  Rustide has a row of its own below: "Existing Item as Link..." (decision). A file inside the project's folder cannot
  be linked, and a link shows a small arrow on its icon (public documentation for both). Removing it takes away the
  entry only. It is shown in the folder it was added to and can be moved to others, which changes only the entry. It
  has no Rename in this version (decision).
  - **In detail** (decision, 2026-12-30). A project that has a file already gets no second link to it. When one of several
    files cannot be linked, none is, and the status bar says why.
- **FILEOP-037** (stage 8) — With a solution folder or the solution selected, existing files are never copied: they
  become solution items (FILEOP-165).

### Deleting

- **FILEOP-050** (stage 2) — **Delete** (Del; capture) on a file or folder asks first (public documentation: a message
  before deleting). The question is the dialog of [../shell/question-dialog.md](../shell/question-dialog.md), in our own
  words (decision):

  | Case | Title | Question |
  |---|---|---|
  | a file | "Delete File" | "Customer.cs will be deleted. You can bring it back from the recycle bin." |
  | a folder | "Delete Folder" | "The folder Models and everything in it will be deleted: 12 files. You can bring it back from the recycle bin." |
  | several items (stage 6) | "Delete Items" | "These 3 items will be deleted, with 14 files. You can bring them back from the recycle bin." |
  | no recycle bin there | as above | the second sentence is "Nothing will bring it back." |

  The buttons are "Delete" and "Cancel", and Cancel is the default (QUESTION-020). The product's message says for files
  and folders that they are deleted for good, although they go to the recycle bin, and OK is its default (observed). The
  list shows the files: for a folder all files below it with their folders, also those the project does not include,
  marked "not in the project". For a single file there is no list.
- **FILEOP-051** (stage 2) — **Unsaved edits.** If documents with unsaved edits are among the files, they come first in
  the list, marked "unsaved edits"; a single file gets the list as well; and the note says "Unsaved edits are lost for
  good." (decision; the product does not mention them, observed).
- **FILEOP-052** (stage 2) — **To the recycle bin** (public documentation, observed): the one of Windows, the Trash of
  macOS, or on Linux the trash that desktops share. It is called by the system's own name in the texts. A folder goes
  there as one item. Where there is none, such as on many network drives, the question says so before (decision).
- **FILEOP-053** (stage 2) — If moving to the recycle bin fails although there is one, for example because the folder is
  too large for it, nothing is deleted for good on that account. Rustide asks again, with the text for no recycle bin
  and the reason (decision).
  Windows may delete for good, without a word, what its recycle bin does not take, such as something too large or with
  paths that are too long. Rustide makes sure that this never happens: the file or folder stays where it is, and that
  counts as a failed move (decision, 2026-12-20).
- **FILEOP-054** (stage 2) — **Afterwards** the next sibling is selected, else the previous one, else the parent
  (observed for the next and the previous one, the last inferred). Documents of deleted files are closed without a save
  prompt, since the question has said it (observed, decision; this differs from a file deleted by another program,
  OUTSIDE-030).
- **FILEOP-055** (stage 2) — **What belongs to a file.** Files the project itself ties to it, such as the designer and
  resource files of a form, are deleted with it (public documentation; observed: the product's question names only the
  file itself, and deletes the nested one and its entry too). The question then has the list. Files that only
  a nesting rule shows under it stay and move up in the tree, and the note says "The files shown under it stay."
  (decision).
- **FILEOP-056** (stage 2) — **A link of the file system to a folder** elsewhere on the disk is deleted as a link; what
  it points to stays (decision).
- **FILEOP-057** (stage 2) — **What the question showed is what goes** (decision, 2026-12-30):
  - **Looked at again.** Between the question and the deletion each file and folder is looked at once more. It stays when
    it is another file by then, a folder has more or fewer files in it or became a link, or a file was changed. The reason
    is "it has changed since the question". The same holds for unsaved edits that the question did not name. What changed
    while the question was open is asked about again instead.
  - **An empty folder**: "The folder Models, which has no files in it, will be deleted." **Several files** without a folder:
    "These 3 files will be deleted." **A link**: "The link Models will be deleted. What it leads to stays."
  - **No recycle bin for some.** When one of several items has none, the question says for all that nothing will bring them
    back. Those that have one go there all the same.
  - **Refused by the recycle bin.** Rustide asks again (FILEOP-053) when the item is too large for it, or the system gives
    no reason that Rustide has words for. When the item is in use or the user has no permission, it could not be deleted
    for good either, so the status bar says so and nobody is asked. The second question is only about what was refused.
  - **The bin says yes and the item is still there** (decision, 2026-12-30). Rustide looks after each item whether it is really
    gone. If it is not, that counts as refused by the recycle bin, and the project keeps its entry.
  - **A file with others tied to it** (FILEOP-055) goes first. When it cannot be deleted, they stay. When one of them cannot
    be, it is told by its own name.
  - **For good, in part.** A folder that has no recycle bin can be deleted in part when something in it is in use. Then the
    entries of the files that are gone go, and those of the others stay.
  - Files that lie in `.git` keep a folder from being deleted by an agent, wherever in it they are (FILEOP-212).

### Renaming

- **FILEOP-070** (stage 3) — **In place.** Rename (F2; capture) turns the node's name into a text field in its row, with
  the colors of THEMEDARK-283. The icon stays, and so do the frame and the fill of the selected row, although the field has
  the keyboard (observed). It is the same text field as elsewhere, with its own undo (UNDOREDO-012).
  - **Place** (observed 2026-12-29): the text begins at the same x as the name in the row did and stands 1 px higher. The
    field begins 4 px left of the text, its frame of 1 px included. It is 17 px high, from the upper edge of the row, whose
    frame it covers there, and leaves the rest of the row free below it.
  - **Width** (observed 2026-12-29): the text and 7 px at its right, the frame included. It grows and shrinks with every
    letter. At the right edge of the tree it is cut off without its right frame, and the text scrolls inside it with the
    caret; the tree does not scroll to the side.
- **FILEOP-071** (stage 3) — **Selected at first** is the name without the extension; for a name that begins with its
  only dot, such as `.gitignore`, and for folders, projects and solution folders, the whole text (observed for a file, a
  folder, a project and the solution). A project is edited as the tree shows it, without the extension of its file; the
  solution by its name alone, without the words around it (observed).
- **FILEOP-072** (stage 3) — **Enter** renames. **Esc** keeps the old name (both observed). Leaving the field, by a
  click elsewhere or another window becoming active, renames too if the name is good, and else keeps the old one, with
  the reason in the status bar (observed for a click on another row with a good name, the rest inferred). The same name
  changes nothing.
- **FILEOP-073** (stage 3) — **A name that cannot be used** keeps the field open on Enter. It gets the warning border,
  and a box below it shows the reason (THEMEDARK-283) until the text changes (decision). No dialog opens. The product
  shows a message box, and the field is then open with the old name again (observed).
- **FILEOP-074** (stage 3) — **A name that exists** in the folder, as a file or a folder, cannot be used: "Order.cs
  already exists here." Renaming never replaces or merges (decision).
- **FILEOP-075** (stage 3; from stage 1 on for new files) — **Which names are refused**, with the same rules on every
  system, so that a solution can be opened on all of them (public documentation for what Windows refuses; decision for
  applying it everywhere):
  - an empty name, `.` and `..`: "Enter a name.";
  - one with `< > : " / \ | ? *` or a control character: "A name cannot contain <character>.";
  - one that ends with a dot: "A name cannot end with a dot." Spaces at both ends are dropped;
  - a name Windows reserves for devices, such as `CON` or `LPT1`, with any extension: "Windows reserves this name.";
  - longer than 255 characters: "The name is too long."

  An item that has such a name already can be renamed to a good one.
- **FILEOP-076** (stage 3) — **Only the letter case** changes, such as `customer.cs` to `Customer.cs`: this works on
  every system, also where both are the same file, and is no name that exists (observed). Project files and solution
  files that name the file follow.
- **FILEOP-077** (stage 3) — **Another extension** is allowed without a question (decision; the product warns that the
  file may become unusable and asks Yes or No, with Yes as the default, observed). The file's icon, its language in the
  editor and its place in the project follow the new one. In an SDK-style project the patterns decide that, for example
  that `Notes.txt` is not compiled any more as `Notes.cs` was. The product instead writes an entry into the project file
  that keeps compiling the `.txt` file (observed).
- **FILEOP-078** (stage 3) — **An open document** goes along: new name on the tab, new path, with its unsaved edits,
  carets, history, places and place among the tabs (NAVHIST-038; observed for the name and the place). It is not saved.
  The same holds for every open document below a renamed folder (decision). The bookmarks and breakpoints of the files go
  along too, whether the files are open or not (BOOKMARK-012; decision, 2026-12-29).
- **FILEOP-079** (stage 3) — **Nested files.** Files the project itself ties to a renamed one and whose names begin with
  its name follow: renaming `Form1.cs` renames `Form1.Designer.cs` and `Form1.resx` (decision). If one of the new names
  exists, nothing is renamed. Files nested only by a rule keep their names, and move in the tree if the rule no longer
  fits. A name begins with that of the renamed file when the name of that file without its last extension stands there
  with a dot behind it, whatever the letter case; the rest of the name stays (decision, 2026-12-29). When that part does
  not change, as with another extension only, the nested files keep their names.
- **FILEOP-080** (stage 3) — The renamed item stays selected and expanded and moves to its place in the order
  (SETREE-029; observed). So does everything below a renamed folder: what is expanded there stays expanded, and a
  selected node there stays selected (decision, 2026-12-29).
- **FILEOP-082** (stage 3) — **What cannot be renamed yet** (decision, 2026-12-29). Nothing is renamed that
  the solution file names or that a project imports, or that has something like that below it; the message is the one
  above the requirements, with the solution file or the project file that would have to change. What project files name
  follows as FILEOP-090 to FILEOP-097 say, by what these files have on the disk when the rename begins. The solution, solution folders, the files in these and projects say "Rustide cannot rename <name>
  yet." until their stages. A linked file says "<name> is a link, which has no name of its own.", and so does a file or
  folder that is a link on the disk. Anything else in the tree says "<name> cannot be renamed.". In the menus of the
  solution, solution folders, the files in these and projects, Rename is a command of its own that is not implemented, so
  the row is red and not dimmed (NOTDONE-001; decision, 2026-12-29).
- **FILEOP-083** (stage 3) — **What must be still while a name changes** (decision, 2026-12-29). A document that is being
  saved is waited for, and one that somebody wants to save meanwhile is saved under the new name afterwards. When a
  document of a file concerned opens, closes or gets another name between the check and the change, nothing is renamed, or
  the names are put back, and the message says which one it was. A build or a restore does not stand in the way: what it
  has open counts as used by another program (FILEOP-181).
- **FILEOP-084** (stage 3) — **The tree while a name is edited** (decision, 2026-12-29). The field stays with its text,
  its caret and the keyboard when the tree changes, is searched, or is scrolled so far that the row is out of view;
  typing brings the row back into view. When the item is not in the tree any more, because it is gone, a filter leaves it
  out, the folder it is in is collapsed or the solution is closed, the field closes and the old name stays. When a
  command begins to edit another name, the field closes too, and the old name stays; a new folder that is ready while a
  name is edited is only selected. The keys and menus of the tree do nothing in the field.
- **FILEOP-085** (stage 3) — **After the field** (decision, 2026-12-29). Enter and Esc give the keyboard to the tree. When
  the new name is good, the field closes before the disk is changed; if that fails, the old name stays and the status bar
  says why, without a new field.
- **FILEOP-086** (stage 3) — **A name edited by an agent** (decision, 2026-12-29). An agent that begins, changes or
  cancels the editing of a name takes the keyboard from nobody. While a person has a field open, an agent cannot begin to
  edit another name. A text that an agent put into the field last never renames by a person leaving the field: the old
  name stays, because the agent may not be allowed to rename. The person can still confirm it with Enter.
- **FILEOP-081** (stage 10) — **Renaming the class with its file.** The product renames the class of the same name and
  all its uses when a file is renamed, and can ask before (capture: "Enable symbolic renaming when renaming files" is
  on, "Prompt for symbolic renaming when renaming files" is off; public documentation; observed: no question, open
  documents are changed but not saved, files that are not open are changed on disk at once; a folder's new name changes
  no namespace). It waits for the rename refactoring, whose change in the code is then a global action (UNDOREDO-045).
  Until then only the file is renamed.

### What is written to project files

- **FILEOP-090** (stage 4) — **As little as possible.** Only the entries concerned change. Everything else stays byte
  for byte: order, comments, blank lines, indentation, line breaks, encoding, attributes and their quotes. A new entry
  copies the indentation and line breaks of its neighbors (decision). If nothing has to change, the file is not
  written, and its time stays the same.
- **FILEOP-091** (stage 4) — **When something is written** for a .NET project (public documentation for what the
  patterns include; observed for adding, renaming and deleting a file in both kinds; the rest is a decision):

  | The project | Operation | What is written |
  |---|---|---|
  | includes files by pattern (SDK-style) | add, delete, rename, move or copy inside its folder, with no entry that names the file | nothing |
  | the same | delete, rename or move a file that an entry names, for example to set its options | the entry goes, or gets the new path; an entry that covers it with a pattern stays as it is (FILEOP-223 for what is excluded) |
  | the same | rename or move a folder that entries name in their paths | those paths |
  | the same | add a file that the project leaves out | an entry for the file |
  | the same | add a link | an entry with the link's place in the tree |
  | lists its files (older projects, or patterns switched off) | add, copy into it | an entry of the kind that fits the extension, after the last one of that kind |
  | the same | delete, move out of it | the entry goes; a group that is then empty goes too |
  | the same | rename, move inside | the entry gets the new path, in its place; if the extension now means another kind, that kind |
  | the same | new folder | a folder entry, which goes when the folder gets its first file (public documentation) |
  | both | delete, rename or move a file that others are tied to | the ties in their entries |

- **FILEOP-092** (stage 4) — **Entries in other places.** An entry inside a condition is changed where it is. If the
  entry lies in a file that the project imports, which other projects may use too, nothing happens, and the status bar
  names that file: "Customer.cs is named in Directory.Build.props. Change it there first." (decision). For a folder
  it is the name of the folder.
- **FILEOP-093** (stage 4) — Paths are written the way the file does already, with `\` or `/`, and with `\` where there
  is no example (decision). In a `.slnx` file it is `/` where there is no example, as the SDK writes it (decision, 2026-12-26).
- **FILEOP-094** (stage 4) — **The project file is open with unsaved edits.** Rustide asks before anything happens:
  "Sample.Library.csproj has unsaved edits, and this operation changes the file." with the buttons "Save and Continue"
  and "Cancel", the default (decision). Without unsaved edits the open document follows as OUTSIDE-011 says; one that is
  edited while the file is written is asked about as in OUTSIDE-020. The same holds for the solution file when a project
  is added to it (decision, 2026-12-26). If the operation does not change the project file, nobody is asked.
  A rename finds that out while it runs, so it counts as running while the question is open; Cancel ends it as stopped, and
  whoever answers is behind it from then on (decision, 2026-12-29).
- **FILEOP-095** (stage 4) — **The project file changed on disk** since it was read: OUTSIDE-076. If it is
  write-protected, the operation does not run, and the status bar says why (decision). A rename is worked out again from
  what is in the file then, up to three times, before it gives up (decision, 2026-12-29).
- **FILEOP-097** (stage 4) — **Names that only MSBuild can tell** (decision). When an entry seems to name the item, but a
  property is in its path, such as `$(Shared)\Customer.cs`, nothing happens, and the status bar says "Sample.Library.csproj
  names Customer.cs by a property, so it has to be changed there by hand first." The same holds for a project file that is
  no valid XML, with the reason. Patterns do not count, as FILEOP-091 says. A project that has the item by an entry
  that Rustide does not find is refused with the same message (decision, 2026-12-29).
- **FILEOP-098** (stage 4) — **What a deletion takes out of project files** (decision, 2026-12-30):
  - An entry goes with its line, and a group that is then empty goes too, in both kinds of projects. A group with a
    comment in it stays. An entry that names several files loses only those that are deleted, and a pattern loses the
    exception (`Exclude`) that names one.
  - With a folder the entries of everything in it go.
  - The project files are written before the first file goes to the recycle bin. If an item then cannot be deleted, its
    entries come back as they were, in one more write for all of them. So no file is ever gone while only its entry could
    not be taken out.
  - FILEOP-092 and FILEOP-097 stop the whole operation, also when they hold for one of several items.
  - A solution file that names the file, or a project in the folder, stays as it is. A folder that holds the solution file
    itself cannot be deleted: "This would change Shop.slnx, which Rustide cannot do yet."
- **FILEOP-096** (stage 10) — **Exclude From Project** (capture, SECTX-018 and SECTX-020) takes a file or folder out of
  the project and leaves it on disk; **Include In Project** brings it back (public documentation). In an SDK-style
  project the first writes an entry that takes the file out of the pattern's result. Both come with Show All Files
  (SETOOL-008), without which an excluded file could not be found again. In detail (decision, 2026-12-30):
  - The project file is written at once and not with Save All (FILEOP-162). When it has unsaved edits, Rustide asks to save them first.
  - Items of several projects are changed one project after the other. Each project file is written once. When one cannot be written, the
    projects before it stay changed, those after it are not tried, and the failure names that project file (FILEOP-143).
  - An agent hears of them what FILEOP-217 says, also in the question about unsaved edits.
  - An entry in a file that the project imports is not changed; the operation is refused as in FILEOP-092.
  - A project that names each of its files loses the entry, or gets one. It gets no entry for the folder.
  - It is no step of Undo (FILEOP-005).
  - The kinds of the operations (FILEOP-213) are `exclude-from-project` and `include-in-project`.
- **FILEOP-220** (stage 10) — **What Exclude From Project writes** in an SDK-style project (observed 2026-12-30):

  | Excluded | Entry |
  |---|---|
  | a file of the pattern | `Remove` with its path, in the kind the pattern gives it: `<Compile Remove="Fruit\Pear.cs" />`, `<None Remove="words.txt" />` |
  | a folder with files | three entries in one group, for `Compile`, `EmbeddedResource` and `None`, each with `Remove="Plants\**"` |
  | a file that an entry includes, in an excluded folder | that entry goes. If the folder then has no file in the project, a folder entry `<Folder Include="Plants\" />` keeps it in the tree |
  | a folder that only a folder entry keeps | the folder entry goes |

  Each kind has an item group of its own. The groups with `Remove` stand directly after the first property group, those with
  `Include` after them. Nobody is asked, and nothing happens on the disk but the change of the project file.

  In detail (decision, 2026-12-30): only the chosen items are taken out, not the files that are shown under them. An entry that takes
  something out stands behind an entry of the project file itself that takes files in by a pattern, since it would not count before it. When
  the project's patterns take files in the folder in further kinds, such as `Content`, the folder gets an entry for these too.
- **FILEOP-221** (stage 10) — **What Include In Project writes** in an SDK-style project (observed 2026-12-30): for a file or
  folder that an entry of its own takes out, that entry goes, and an item group that is then empty goes too, so the project file is
  as it was before. For a file in an excluded folder an entry includes it (`<Compile Include="Plants\Fern.cs" />`), the
  folder's entries stay, and the folder counts as part of the project again while its other files do not. An empty folder gets
  `<Folder Include="Empty\" />`.

  In detail (decision, 2026-12-30): only an entry that takes out exactly the item goes. A file with an entry of its own stays out when its
  folder is included. A folder inside an excluded folder, or in `bin`, gets only a folder entry; its files are included by themselves.
- **FILEOP-222** (stage 10) — **Afterwards.** With Show All Files on, the row stays, selected, and changes its icon. With it
  off, the row goes and the next sibling is selected. An open document of an excluded file stays open, as a file that belongs to no
  project (observed 2026-12-30).
- **FILEOP-223** (stage 10) — **What is out stays out** (decision, 2026-12-30). A file or folder that no project includes, although it lies in the
  folder of one, does not come into a build by getting another name or place, with Rename, Cut, Copy, Paste or dragging:
  - An entry `Remove` of its own gets the new name or path. So does the pattern of an excluded folder, such as `Plants\**`, and of anything in it.
  - When a pattern of a project would take it under the new path, an entry `Remove` for that path is written, as FILEOP-220 says: also for
    another kind after a new extension, where the entry for the old kind goes, and for a copy, whose original keeps its own. A folder of which the project
    includes nothing gets the three entries for a folder.
  - In a project that lists its files it gets no entry.
  - The same holds for the excluded files in a folder that is itself in the project.
  - The project has it so at once, and not only when it has been read again.

  A file that was chosen in another program, while its project does not show all files, has no row that says that it is out. It is pasted as any file from the
  disk. Add Existing Item and Include In Project take things in, whatever they were.
- **FILEOP-224** (stage 10) — **New Item and New Folder in a folder that is not in the project**, which Show All Files shows, make the file or folder as
  anywhere else, and it is opened, selected or named as there (decision, 2026-12-30). It is not in the project, and nothing is written into the project
  file, as with Paste (SECTX-041). The same holds for a name with a folder that the project leaves out, such as `bin/notes.txt`. A folder on the way that is
  still closed is opened. What is moved out of the project into such a folder loses its entry.

### Cut, copy and paste

- **FILEOP-120** (stage 5) — **Copy** (Ctrl+C) and **Cut** (Ctrl+X; capture for both) put the item on the operating
  system's clipboard as files, so that the file manager and other windows of Rustide can paste it, and files copied
  there can be pasted here (public documentation: between windows of the product, with the effect on the disk). Nothing
  changes on disk before pasting.
  - **What goes there** (decision, 2026-12-30). What lies in a copied folder goes with it and is not named again. When one
    of the files is gone from the disk, or the clipboard does not take them after a few attempts, the clipboard keeps what it
    has, and the status bar says why. Both are operations of FILEOP-213, of the kinds `copy` and `cut`.
  - **Where** (decision, 2026-12-30). On Linux the files are on the clipboard only while Rustide runs. macOS has no form that
    says that files were cut, so other programs there copy them. A program without a window, and one whose clipboard was not
    handed in, keeps the files to itself.
  - **A cut link** (decision, 2026-12-30). A file that a project or a solution folder only links to goes on the clipboard as a
    copy, also when it was cut, so that no other program ever moves the real file. When such a file is cut together with
    others, all of them are on the clipboard as copies. In Rustide they are cut all the same: they are dimmed, and Paste
    moves the entry of a link (FILEOP-036) and the files themselves of the others.
- **FILEOP-121** (stage 5) — **A cut item** is drawn dimmed (THEMEDARK-280; observed) until it is pasted, something else
  is put on the clipboard, or Esc is pressed in the tree, which also empties the clipboard (inferred).
  - **Which rows** (decision, 2026-12-30). Those that were selected, and not what is below a cut folder. While an operation
    runs, Esc stops that one first (FILEOP-004). Esc never takes away what another program has put on the clipboard since.
  - **Renamed or pasted** (decision, 2026-12-30). When a cut file, or a folder that it is in, gets another name in Rustide, the
    cut ends as with Esc, since the clipboard would lead to nothing. Once Paste has moved something, the cut ends too and the
    clipboard is emptied, also when another program had cut the files, and also when some of them stayed.
- **FILEOP-122** (stage 5) — **Paste** (Ctrl+V) puts the files into the selected project or folder. The row is enabled
  while the clipboard holds files that can go there (SECTX-004). With a file selected, Ctrl+V pastes into the folder it
  is in, although a file's menu has no Paste (observed). The product asks for each file whether to replace it, with Yes,
  No, Cancel and a box to apply the answer to all, and Yes as the default (observed). If names exist at the target,
  Rustide asks once for all (decision):

  | Part | Text |
  |---|---|
  | Title | "Replace Files" |
  | Question | "These files already exist in Models. Replacing them deletes the ones that are there. You can bring them back from the recycle bin." |
  | List | the files that exist, with their folders; those with unsaved edits marked as in FILEOP-051 |
  | Buttons | "Replace", "Keep Existing", which brings only the others, and "Cancel", the default |

  Replaced files go to the recycle bin first; where there is none, the last sentence is "Nothing will bring them back."
  - **In detail** (decision, 2026-12-30). For one file the question says "This file already exists in Models. Replacing it
    deletes the one that is there. You can bring it back from the recycle bin." Files come one after the other. A new file
    lies complete beside the old one before that one goes to the recycle bin. After the answer everything is looked at again: a file that was not
    in the question is never replaced, and one that has changed stays, with the reason. The document of a replaced file
    closes. A copy is what the disk has, without unsaved edits.
  - **Project files** (decision, 2026-12-30). They are written once, after the files, with the entries of what has really come. One
    with unsaved edits is asked about first (FILEOP-094).
  - **Progress** (decision, 2026-12-30). The operation counts each file and folder on the disk, and each link. Its kinds are `paste`,
    `add-existing-item` and `add-existing-item-as-link`. Its target is the folder.
  - **The clipboard** (decision, 2026-12-30). Rustide looks four times a second whether something else is on it, and reads the
    files in the background, only when there is something else. Paste reads them again.
- **FILEOP-123** (stage 5) — **Copied into its own folder**, a file gets a new name: `Customer - Copy.cs`, then
  `Customer - Copy (2).cs` (observed); a folder the same (inferred). Cut and pasted into its own folder, nothing
  happens.
- **FILEOP-124** (stage 5) — **Folders** go with everything in them, also files the project does not include, but not
  the build output of a project (decision). A folder with the same name at the target is merged with, and only files
  ask. A folder cannot be put into itself or below: Paste is then disabled.
  - **In detail** (decision, 2026-12-30). The build output is `bin` and `obj` beside a project file; it stays only when the folder is
    copied, and goes along when it moves. Links on the disk are not followed: they stay where they are, and are named as
    failed. Two chosen items with the same name are refused, and so is a folder where a file has its name.
- **FILEOP-125** (stage 5) — **Moving** keeps open documents open as renaming does (FILEOP-078). To another drive, a
  file is copied first, and the old one is only deleted when the copy is complete (decision). Files tied together move
  and are copied together.
  - **In detail** (decision, 2026-12-30). The copy on the other drive is compared with the original before that is deleted. When
    the original cannot be deleted, both are there, and the status bar says so. A copy that is cut short or has other bytes is
    removed, and the original stays, as does a file that it would have replaced. Tied files are those in the same folder; a copy
    beside them gets a matching name, such as `Customer - Copy.Designer.cs`.
- **FILEOP-126** (stage 5) — **No question before moving** (capture: "Prompt before moving files to a new location" is
  off; its default is not documented). The option comes with its page of the options window.
- **FILEOP-127** (stage 5) — Pasted items are selected (decision; in the product the selection stays on the copied file,
  or on the target folder, which is expanded, observed); they are not opened (observed). The text of a pasted or moved
  file is not changed.
- **FILEOP-128** (stage 10) — **Namespace after moving.** The product adjusts the namespace of a moved file, and can ask
  (capture: "Enable namespace update when moving files" is on, the prompt off; public documentation; observed: without a
  question when a file is dragged to another folder of its project, and not at all for a copy in another project). It
  waits for the language services.
- **FILEOP-129** (stage 5) — **Between the solution's structure and projects** nothing can be pasted in this version: no
  file of a solution folder into a project, and no file of a project into a solution folder. Paste is disabled
  (decision). When such a file is on the clipboard together with others, Paste can run and is refused with its name.

### Several items

- **FILEOP-140** (stage 6) — **Selecting**: Ctrl+click adds or takes away one row (public documentation), Shift+click
  selects from the last clicked row to this one, Shift+Up and Shift+Down grow or shrink that range, a click or an arrow
  key alone goes back to one (inferred). All selected rows look like the selected row (THEMEDARK-016, THEMEDARK-122;
  inferred, open question 4 of [tree.md](tree.md)). A right-click on a selected row keeps the selection (inferred).
- **FILEOP-144** — **Selecting, in detail** (decision, 2026-12-30, as in the Error List and lists of the operating systems):
  - Ctrl is Cmd on macOS. Ctrl+Space is Ctrl there too, because Cmd+Space belongs to the system.
  - **One of the selected rows is the one selected last.** It is the row clicked, or the one that a key went to. When Ctrl+click or Ctrl+Space
    takes a row away, it is the nearest selected row below that one, or else above it. Taking away the only selected row leaves nothing selected.
  - **Shift** with Up, Down, Home, End, Page Up and Page Down selects from the row that the range began at to the one that the key alone would go
    to. The range begins at the row that was last selected without Shift.
  - **The place of the keys** is the row that the next key goes on from. It is the row selected last, except after a row was taken away, which it
    stays at, and after **Ctrl** with one of these keys, which moves it and changes nothing else. A place that is not selected has the frame of a
    selected row without its fill while the tree has the focus. **Ctrl+Space** adds the row there or takes it away.
  - **Ctrl+A**, and Edit > Select All, select every row that is there, also those outside of the view, and none inside of a collapsed node. It
    does not scroll.
  - **Expanding** a node leaves its children unselected. **Collapsing** one takes the rows that go out of the selection. If none is left, the one
    selected last stays selected inside the collapsed node, as a single one does.
  - **When the solution changes,** what is left stays selected. While something is left, nothing is selected in the place of what is gone.
  - Leaving a search keeps the row selected last only (SESEARCH-061), and so does switching the pending changes filter.
  - Enter opens the selected files when all are files, and otherwise does nothing. Right and Left Arrow go by the place of the keys alone.
  - **A command for one item** is refused while several are selected, unless it is told which one. So F2 renames none of them.
  - However many rows there are, a click or key takes no longer; only what acts on every selected row looks at each of them, once.
- **FILEOP-141** (stage 6) — **Which commands work**: Delete, Remove, Cut, Copy, and Open for files, if every selected
  item has the command (FILEOP-007). With items that have Delete and others that have Remove, both are disabled. Rename,
  Add and Paste need exactly one item. The menu shows only what all of them have (inferred).
- **FILEOP-142** (stage 6) — An item inside another selected one counts with it, not again (decision).
- **FILEOP-143** (stage 6) — **One after the other.** One question covers all. If an item fails, the others are still
  done. The status bar then says how many failed and why the first did, for example "2 of 14 files could not be deleted:
  Order.cs is used by another program." The items that failed stay selected, so that the user can try again (decision).
  A project file is written once for all, not once per file.

### Dragging

- **FILEOP-150** (stage 7) — **Starting.** Pressing the button on an item and moving the pointer by 4 px starts a drag
  (decision). The pointer shows what dropping would do: move, copy, link, or not possible (public documentation).
  - **In detail** (decision, 2026-12-30). All selected items are dragged when the button was pressed on one of them, and otherwise that one alone. A
    press on one of several selected rows, or with Ctrl or Shift on a selected row, changes the selection only when the button is released without a
    drag, so that several items can be dragged and the keys of FILEOP-152 can be held from the beginning.
  - **The pointer** is the arrow alone for a move, with a small box beside it for a copy, which has a plus, and for a link, which has the arrow of
    linked files. Where nothing is possible it is the sign for that.
- **FILEOP-151** (stage 7) — **Where it goes.** The folder or project under the pointer is the target and is marked
  (THEMEDARK-281; observed). Over a file, the file's folder is the target, and the file's own row is marked. Resting on a
  collapsed node does not expand it. Near the tree's upper or lower edge the tree scrolls (observed 2026-12-30, question
  20).
  - **In detail** (decision, 2026-12-30). A row is marked only where a drop does something. Near means within the height of a row of the edge, inside
    of the tree or beyond it, and the tree goes on scrolling, 20 rows a second, while the pointer rests there.
- **FILEOP-152** (stage 7) — **Move or copy** (public documentation: the modifier keys change the outcome, without
  saying which does what; the rest is inferred): inside one project it moves, into another project it copies. Ctrl
  copies, Shift moves, and Ctrl+Shift makes a link in the target project. Observed by the pointer inside one project,
  without dropping: no key and Shift show a move, Ctrl a copy, and Ctrl+Shift that nothing is possible. The keys can be
  pressed and released while dragging. Observed with a drop without a key: in the same project the file is moved, its
  new folder opens and it is selected there; into another project it is copied, and the original stays selected; neither
  asks.
  - **In detail** (decision, 2026-12-30). Ctrl is Cmd on macOS, as in FILEOP-144. Several items without a key move when all of them are in the project
    of the target, and otherwise all are copied. What has come is selected in every case, as after pasting (FILEOP-127). A link that is moved changes
    its entry only, and one that is copied brings the file itself, as with Cut and Copy (FILEOP-120). Folders cannot be linked, and neither can
    files in the folder of the target project (FILEOP-036), so Ctrl+Shift does nothing there.
- **FILEOP-153** (stage 7) — **Files from the file manager** dropped on a project or folder are copied there (public
  documentation that they can be dragged), as by FILEOP-035; with Shift they are moved.
  - **In detail** (decision, 2026-12-30). Folders come too, with everything in them, as by pasting (FILEOP-124). Ctrl copies, and Ctrl+Shift makes
    links, as in FILEOP-152. The file manager draws the pointer, which always shows a copy, since the toolkit cannot tell it anything else. On Linux
    no system tells which keys are held while another program drags, so files are always copied there.
- **FILEOP-154** (stage 7) — Esc, or dropping where nothing is possible, changes nothing. A drop does what cut or copy
  and paste would do, questions included. Dropping on the folder the item is in does nothing; with Ctrl it makes a copy
  as FILEOP-123 says (decision; the observed product shows an error dialog when a file is dropped in its own folder,
  question 20, which helps nobody, since nothing was to be done).
  - **In detail** (decision, 2026-12-30). A drop runs `solution-explorer.move-to`, `solution-explorer.copy-to` or `solution-explorer.link-to`
    (FILEOP-210). While an operation on files runs, nothing can be dropped (FILEOP-004). Several items of which only some are in the folder can be
    moved there, and those stay as they are. The clipboard and what was cut are left alone, but for what is moved (FILEOP-121).
- **FILEOP-155** (stage 8) — Solution folders, projects and solution items are dragged onto solution folders or the
  solution, which changes only the solution file (inferred). It needs stage 7. Dragging files out of Rustide into other
  programs, and onto the editor to open them, is stage 10.

### Solution folders, solution items, projects

- **FILEOP-160** (stage 8) — **Add > New Solution Folder** on the solution or a solution folder (published picture for
  the solution) adds a folder named `NewFolder1` and starts editing its name (inferred). It exists only in the solution
  file; nothing is made on disk (public documentation). Two in the same place cannot have the same name; the rest of
  FILEOP-075 holds too.
- **FILEOP-161** (stage 8) — **Rename** on a solution folder changes the solution file only.
- **FILEOP-162** (stage 8) — **The solution file** is changed as FILEOP-090 says for project files, in both of its
  formats, and at once, not only with the next save (decision; the product writes it with Save All, observed).
  FILEOP-094 and FILEOP-095 hold for it too, also when what is unsaved comes from the Configuration Manager
  (BUILDCONFIG-052).
- **FILEOP-165** (stage 8) — **Files in solution folders** are entries that point to files anywhere on disk (public
  documentation: they are only links). New Item... there makes the file in the folder of the solution file and adds the
  entry; on the solution itself the entry goes into a solution folder named "Solution Items", which is made if needed
  (public documentation, 2010). Existing Item... adds only the entry. Renaming one renames the file on disk and the
  entry (inferred).
- **FILEOP-170** (stage 8) — **Remove** (Del; capture) on a link, a file in a solution folder or an empty solution
  folder takes the entry away without a question; the file stays on disk (public documentation for the file staying,
  decision for not asking; the product does not ask for a file either, but for an empty solution folder it does,
  observed). The operation has the kind `remove-links`. A link that the project file does not name in an entry of its own,
  such as one from an imported file, stays, and the status bar says so (decision, 2026-12-30).
- **FILEOP-172** (stage 8) — **Remove on a project, or a solution folder with something in it**, asks (decision; the
  product's message only says that the item is removed, not what that means for the files, with OK as the default,
  observed):

  | Part | Text |
  |---|---|
  | Title | "Remove from Solution" |
  | Question | "Sample.Library will be removed from the solution. Its files stay on disk." or "The solution folder src and everything in it will be removed from the solution. All files stay on disk." |
  | List | for a folder, what is in it |
  | Note | if other projects refer to one of them: "2 projects use it and may no longer build: Sample.App, Sample.Library.Tests." Their references stay as they are |
  | Buttons | "Remove" and "Cancel", the default |

  What the solution file says about the project elsewhere, such as its configurations and dependencies on it, goes too.
  Its open documents stay open.
- **FILEOP-175** (stage 9) — **Renaming a project** renames its project file, not its folder, and changes the
  solution file and the references to it in the projects of the solution (observed; the product writes the last two only
  with Save All, FILEOP-162). If one of these files cannot be written,
  nothing is changed. What the project does not name itself, such as the program it builds, follows the file's name;
  Rustide adds nothing to prevent that (decision).
- **FILEOP-176** (stage 9) — **Renaming the solution** renames the solution file; its folder keeps its name (observed).
  The product then refuses to give it the old name back, because files of that name exist; Rustide does not (decision).
- **FILEOP-177** (stage 8) — **Cut and paste** of projects, solution folders and solution items moves them between
  solution folders and the solution. Nothing moves on disk (inferred). It needs stage 5.

### When something goes wrong

- **FILEOP-180** (stage 1) — **A failed operation says why** in the status bar, with the item and the reason in our own
  words, such as "Customer.cs could not be renamed: another program is using it." The system's own message goes to the
  log (decision). Reasons with a text of their own: used by another program, no permission, write-protected, gone
  already, a path too long for the system, no space left, the drive cannot be reached.
- **FILEOP-181** (stage 2) — **Used by another program**: Rustide tries again for one second before it gives up, since
  virus scanners and indexers let go quickly (decision). Rustide itself never keeps a file open (OUTSIDE-006). Windows
  does not tell a folder with something in use from one that the user may not rename. So Rustide tries again there too,
  and then says that something in the folder is in use, or that the user has no permission for it (decision, 2026-12-29).
- **FILEOP-182** (stage 2) — **The file has gone meanwhile**: deleting it counts as done, with its entry in the project
  file (decision). Anything else fails.
- **FILEOP-183** (stage 2) — **Write-protected files** can be renamed and moved. Before deleting one, the question marks
  it as "write-protected" in its list (decision).

### What follows

- **FILEOP-190** (stage 1) — **The tree** keeps its expanded nodes and its place. A shown search follows. If a new item
  does not match it, the search is cleared, so that the item can be seen and selected (decision).
- **FILEOP-191** (stage 1) — **Git** shows the change as it shows any change on disk; nothing is staged (GITLINK-026).
  For a rename or move Rustide tells the Git feature both names (GITCHANGES-066).
- **FILEOP-192** (stage 1) — **The language services** hear of files added, gone and renamed at once, before the project
  has been read again, so that a new class can be used without waiting (decision). The same holds for files that a Git
  operation adds or removes, up to the number of OUTSIDE-066 (decision, 2026-12-26).
- **FILEOP-193** (stage 1) — **The watcher** (OUTSIDE-001) sees the same changes; they are recognized as Rustide's own
  and cause no question and no second load (OUTSIDE-004).
- **FILEOP-194** (stage 1) — **Speed.** Typing and scrolling are not affected by an operation on 10,000 files (AGENTS.md
  rule 24). Targets (decision): the new, renamed or deleted row shows within 100 ms after the disk has answered, also in
  a solution with 1,000 projects and 100,000 files; a paste of 10,000 small files is limited by the disk only.

### Menus and shortcuts

- **FILEOP-200** (stage 1) — **The Add ▸ submenu** (observed, except "Existing Item as Link...", FILEOP-036). "—" is a
  separator:

  | On | Rows, from top to bottom |
  |---|---|
  | Solution | New Project..., Existing Project..., Existing Web Site..., —, New Item... (Ctrl+Shift+A), Existing Item... (Shift+Alt+A), New Solution Folder, —, New EditorConfig |
  | Solution folder | as the solution (observed) |
  | Project | New Item... (Ctrl+Shift+A), Existing Item... (Shift+Alt+A), Existing Item as Link..., New Folder, —, Project Reference..., Shared Project Reference..., COM Reference..., —, Service Reference..., —, Class... (Shift+Alt+C), —, New EditorConfig |
  | Folder | as the project, without the rows of references |

  The product's submenu also has rows for a cloud orchestrator, a machine learning model and connected services, which
  Rustide leaves out (operator: nothing that belongs to one vendor). The rows of references run the same commands as the
  Dependencies node's rows, under the shorter names, since "Add" stands before them already (decision, 2026-12-19). The
  Dependencies node has no submenu: its menu
  begins with Add Project Reference..., Add Shared Project Reference... and Add COM Reference... (observed).

  The published picture also has a row for a file of the product's own installer, which Rustide leaves out. Rows of
  later stages and other features are red. The icons are in Icons below.
- **FILEOP-201** (stage 1) — All other rows stand where [context-menus.md](context-menus.md) shows them. The shortcuts
  F2, Del, Ctrl+X, Ctrl+C and Ctrl+V work only while the tree has the focus, not in its search box and not while a name
  is edited; those of the Add submenu work everywhere in the main window (public documentation: global).

### Commands

- **FILEOP-210** (stage 1) — **All commands** also work headless and through MCP (AGENTS.md rules 22, 61 and 62). `node`
  is the key of a node as `solution-explorer.tree` lists it; without it they act on the selected node. `nodes` (stage 6)
  is a list of keys, with semicolons between them; a key with a semicolon in it stands in double quotes. Ids that exist already are kept.

  | Command | Parameters | Enabled when | For an agent | Stage |
  |---|---|---|---|---|
  | `solution-explorer.add-new-item` | `node`, `name`; with `name` no dialog opens, and the file is made as if the name had been typed | the node, or the folder it is in, takes files | harmless; Open Solutions in the cases of MCPOPTIONS-061 | 1 |
  | `solution-explorer.set-new-item-name`, `solution-explorer.confirm-new-item`, `solution-explorer.cancel-new-item` | `name` for the first | the dialog is open; the second with a good name | harmless; the second Open Solutions in the cases of MCPOPTIONS-061 | 1 |
  | `solution-explorer.add-new-folder` | `node`, `name` | as above | harmless; Open Solutions in the cases of MCPOPTIONS-061 | 1 |
  | `solution-explorer.delete` | `node`, `nodes` | FILEOP-007 | Delete Files | 2 |
  | `solution-explorer.rename` | `node`, `name`; with `name` no field opens | FILEOP-007 | Rename and Move Files | 3 |
  | `solution-explorer.rename-in-solution` | | the solution, a solution folder, a file in one or a project is selected | Rename and Move Files | 8 and 9 |
  | `solution-explorer.set-rename-text`, `solution-explorer.confirm-rename`, `solution-explorer.cancel-rename` | `text` for the first | a name is being edited | the second Rename and Move Files, the others harmless | 3 |
  | `solution-explorer.cut`, `solution-explorer.copy` | `node`, `nodes` | FILEOP-007 | harmless: nothing changes on disk | 5 |
  | `solution-explorer.cancel-cut`, as Esc does (FILEOP-121) | | something is cut | harmless | 5 |
  | `solution-explorer.paste` | `node` | FILEOP-122 | Rename and Move Files, whatever is on the clipboard, and Read the Clipboard; Open Solutions too for a file that the build reads | 5 |
  | `solution-explorer.copy-to`: copies without the clipboard | `node`, `nodes`, `paths`, `target` | the target takes files | harmless; Open Solutions in the cases of MCPOPTIONS-061 | 5 |
  | `solution-explorer.add-existing-item` | `node`, `paths`; with `paths` no picker opens | the node takes files | harmless; Open Solutions in the cases of MCPOPTIONS-061 | 5 |
  | `solution-explorer.add-existing-item-as-link` | `node`, `paths` | a project or folder | harmless; Open Solutions once an agent has written what the project is made from (MCPOPTIONS-061), but not for the file itself, since a link does not make the build read it | 5 |
  | `solution-explorer.select-nodes` | `nodes`; an empty list selects nothing | always | harmless | 6 |
  | `solution-explorer.select-node` | `node`, `selection`: `only`, which is meant when it is left out, `toggle` as with Ctrl, `range` as with Shift, or `place`, which only moves the place of the keys (FILEOP-144) | always | harmless | 6 |
  | `solution-explorer.select-all` | | a solution is open | harmless | 6 |
  | `solution-explorer.open`, `solution-explorer.copy-full-path` | `node`, `nodes` | SECTX-046 | harmless | 6 |
  | `solution-explorer.compare-selected` | `node`, `nodes` | something is installed that compares files | harmless | 6 |
  | `solution-explorer.move-to`, `solution-explorer.link-to`: what a drop does, with `copy-to` | `node`, `nodes`, `paths`, `target` | FILEOP-152 | the first Rename and Move Files; both Open Solutions in the cases of MCPOPTIONS-061, `link-to` as `add-existing-item-as-link` | 7 |
  | `solution-explorer.add-solution-folder` | `node`, `name` | the solution or a solution folder | harmless | 8 |
  | `solution-explorer.remove` | `node`, `nodes` | FILEOP-007 | Delete Files | 8 |
  | `solution-explorer.exclude-from-project`, `solution-explorer.include-in-project` | `node`, `nodes` | a file or folder of a project; an excluded one | Rename and Move Files | 10 |

  Remove needs its permission also for items that ask no question, so that one command has one rule (decision).

  **`copy-to`, `move-to` and `link-to`** (decision, 2026-12-30). `target` is the key of a project, a folder or a file, which stands for its folder, and
  has to be given. `paths` stands in the place of `node` and `nodes` and names files and folders by their full paths, as files from the file manager
  come (FILEOP-153). The kinds of their operations (FILEOP-213) are `copy-to`, `move-to` and `link-to`.
- **FILEOP-211** (stage 1) — **Why these permissions** (ADR 0006; decision). Making something new is harmless: it
  replaces nothing, and what was there stays. The exception is MCPOPTIONS-061: after an item was added its project is
  evaluated again, which must not happen for an agent that has written what the build reads. Renaming, moving and taking out of a project lose no contents, but Rustide
  cannot undo them and other files may depend on the old name; in doubt they are dangerous. The description of Delete Files does not name them, so they have one of their own (MCPOPTIONS-037):

  | Group | Permission | Description | Setting |
  |---|---|---|---|
  | Your Files | Rename and Move Files | "Agents may rename and move files, folders and projects, and take files out of a project. Nothing is deleted, but Rustide cannot undo it, and code that uses the old names may stop working." | `mcp.allow-rename-and-move-files` |

  In the question of Enable All: "rename and move files and projects". It stands in the list of ADR 0006 and on the page of MCPOPTIONS-022, after
  Delete Files, and is first needed with stage 3 (operator, 2026-12-18).
- **FILEOP-218** (stage 1) â€” **Until the first file.** What is switched off right before the first file on the disk is changed still counts, however
  long the operation has waited for its turn: a permission that it needs, MCP itself, and the end of the agent's connection. Nothing is changed then. This holds for Rename, Delete, for copying
  and moving, for Exclude From Project and Include In Project, for undoing and redoing an action in several files (UNDOREDO-048), and for the
  files that are saved before one of these or before a project is unloaded (SECTX-057). What has begun goes on (MCPOPTIONS-041) (decision, 2026-12-30).
- **FILEOP-212** (stage 1) — **Folders an agent may use** (AGENTS.md rule 63): every file an agent's command reads,
  makes, changes or deletes has to lie in them, the target and the project or solution file it changes included; if
  one does not, nothing happens. Rustide's configuration folder stays closed (MCPOPTIONS-054), and so is Git's own data
  folder in a repository, because programs put there would run at the user's next commit (decision). What a path shows
  by its name is refused by the command itself. Where a link leads only the disk knows, so then the command says that it
  has started, and the operation ends as failed with the reason, with nothing made or changed (decision, 2026-12-19).
  - **Links** (decision, 2026-12-30). With Delete Files, an agent may delete a link of the file system that lies in its folders,
    wherever it leads, and take the link of a project in its folders to a file elsewhere out of that project. Only the link
    or the entry goes. What it leads to is never touched, and where that is, is not told. The same holds for Exclude From Project
    and Include In Project: the agent may take the link itself out or bring it in, but nothing that lies behind it outside of its folders.
  - **Links in the tree** (decision, 2026-12-30). A link in the agent's folders that leads outside is a row that the agent reads as any other. Where it leads is not
    told, and what is below it is withheld.
  - **A permission that is switched off** (decision, 2026-12-30). Before the first item is gone or has come, nothing is deleted,
    copied or moved. After it, the operation goes on (MCPOPTIONS-041).
- **FILEOP-213** (stage 1) — An operation goes on after its command has returned. Its result says that it has started,
  and the state `solution-explorer.file-operations` gives its number, kind, target, how far it is, and how it ended:
  succeeded, failed with the reason for each item, or stopped. The target of a deletion, a copy, a cut or a removal of
  several items has the names of the first three and how many more there are (decision, 2026-12-30). The last 20 are kept, as in GITBASE-082. The command
  `solution-explorer.stop-file-operation`, with the `number` of one or without it for the one that runs, stops after the
  current item. It needs no permission. When nothing runs, or that number does not, it is refused and changes nothing.
  Esc in the tree and Cancel in the dialog run the same command while an operation runs; otherwise they do what they
  always do (decision, 2026-12-19).
- **FILEOP-217** (stage 1) — **What a person adds and an agent reads** (decision, 2026-12-26), as REFS-056 has it for references. When
  a file or folder is added outside the agent's folders, `solution-explorer.file-operations` has "a folder outside the folders AI agents
  may use" in the place of the target, and for an item that failed "an item outside the folders AI agents may use" with the reason "The
  item could not be added.", which the status bar says then too. The number, how far it is and the result can be read. The folders are
  those that the agent has when it reads. No permission opens it, and a person reads all of it.
  - **The dialog** (decision, 2026-12-26). While a person has New Item open for such a folder, `solution-explorer.new-item`
    has "a folder outside the folders AI agents may use" as `folder`, and null as `name` and `message`; whether Add is
    enabled can be read. An agent's Add is refused with the sentence of MCPOPTIONS-059, before what is wrong with the name.
  - **Refused at once** (decision, 2026-12-26). When a person's command to add an item or a reference (REFS-056) there is
    refused before an operation begins, such as for a name given twice, the status bar tells an agent "The item could not
    be added." or "The references could not be changed." instead of the reason. The same goes for New Folder, for removing
    a reference and for the check box of a project in the dialog of REFS-001.
  - **Deleting, cutting, copying and pasting** (decision, 2026-12-30). The same holds for these, also when only the source or only
    the target lies outside. An agent is told neither the name nor the path of a file that it may not use: not in the
    question, its note and its list, not in the operation, the status bar and the reason of a failure, and not by `isCut` in
    the tree. In the place of the question it reads "This is a question about files outside the folders AI agents may use.",
    and in the place of such a file in the list "an item outside the folders AI agents may use". The number, the kind and the
    answers of the question can be read.
- **FILEOP-216** (stage 1) — After a list of items that failed or was stopped, what was made is in the tree, but is
  neither opened nor selected. While the New Item dialog is open, adding by name through a command is refused
  (decision, 2026-12-19).
- **FILEOP-214** (stages 1, 3, 5 and 6) — **State** (AGENTS.md rule 61). `solution-explorer.new-item` holds the open
  dialog: folder, name, message, whether Add is enabled. `solution-explorer.tree` holds the name being edited with its
  node, text and message (stage 3; for an agent all three are null when the item lies outside of the folders it may use,
  as in FILEOP-217), and for each row whether it is cut (stage 5) and whether it is selected (stage 6); `drag` holds what a person drags over the tree,
  or null: how many items, the key of the target, and what a drop does, `move`, `copy` or `link`, both null where nothing is possible (stage 7);
  `selectedRow` (LONGSTATE-022) is then the one the keyboard is at.
- **FILEOP-215** (stage 2) — **The kinds of question** (QUESTION-050) and what their answers need from an agent; Cancel
  is in all of them and harmless:

  | Kind | Answers | For an agent |
  |---|---|---|
  | `solution-explorer.delete` | `delete` | Delete Files |
  | | `delete-unsaved`, the same button when the list has unsaved edits | Delete Files and Discard Unsaved Work |
  | `solution-explorer.replace-files` | `replace`, `replace-unsaved` | the same two |
  | | `keep-existing` | harmless; the other files come only if the agent has what the command needs, else nothing comes |
  | `solution-explorer.save-project-file` | `save` | what the operation needs that goes on after it (decision, 2026-12-30), so nothing for adding and copying; Delete Files when a reference is taken away (REFS-055) |
  | `solution-explorer.remove` | `remove` | Delete Files |

## Icons

Rustide draws its own icons (AGENTS.md rule 16). The second column says what the published picture shows, for metaphor
and color only.

| Row | What the product shows | Rustide's drawing |
|---|---|---|
| New Item... | a light gray window outline with a small gold star at its upper left | our own page outline with the star of our New Project glyph |
| Existing Item... | the same outline with a green plus | our own page outline with a green plus |
| Existing Item as Link... | no such row | our page outline with the arrow of a link |
| New Folder, New Solution Folder | a gold folder outline with a small gold star (published for the second) | our folder with our star |

A link's arrow on a file's icon: a small light arrow on a dark square at the lower left, drawn by us.

## Measurements

| Item | Value | How measured |
|---|---|---|
| New file dialog of the product | 374 × 117 px, with 8 px of padding; box 302 × 23 px; buttons 24 px tall, Add and Cancel 75 px wide, 10 px apart | observed at 96 dpi |
| Order of its parts | folder text, then the box to the right edge; below, one button at the left and two at the right | published picture |
| Rustide's dialog | 460 px wide, title bar 30 px, padding 21 px, box 24 px tall, buttons 24 px tall and at least 80 px wide, as in EDITOR-121 | decision |
| Field for renaming | as tall as the row, 19 px; text at the place of the name | decision |

## Edge cases

- **No solution open**: all commands are disabled.
- **The project is still loading or failed to load**: nothing below it can be changed; the project itself can be removed
  (decision).
- **Two projects in one folder, or a file in two projects**: the file is changed once on disk, and all projects of the
  solution that contain it follow (decision).
- **The file is used by a running build**: FILEOP-181.
- **A new file would lie where the project leaves files out**, such as in the build output folder: the dialog says
  "Sample.Library leaves this folder out." and Add is disabled until stage 4, which writes the entry. While the project shows all files,
  FILEOP-224 holds instead.
- **Deleting a folder that holds another project's file**: the question's note names the project. Afterwards it is shown
  as one whose file is gone (OUTSIDE-074).
- **Deleting `wwwroot` or `Properties`**: like any other folder.
- **An item is deleted by another program while its name is edited or a question about it is open**: the field closes,
  or the question's answer does nothing (QUESTION-022).
- **Clipboard with text only**: Paste is disabled.
- **Cut in Rustide, pasted in the file manager**: the file manager moves the files, and Rustide follows as OUTSIDE-033
  and OUTSIDE-060 say.
- **Right after deleting a file the user presses Ctrl+Z**: the active document takes back its last edit, and the file
  stays deleted (FILEOP-005).

## Out of scope

- The New Project dialog, adding existing projects, and adding references.
- Undoing file operations (UNDOREDO-045).
- The window with all templates (FILEOP-028), and templates that users bring.
- Show All Files itself ([toolbar.md](toolbar.md), SETOOL-024), and Open With....
- Choosing how files are nested ([file-nesting.md](file-nesting.md)).
- Folders opened without a solution.

## Open questions

For the operator to decide:

1. Deleting a file moves it to the recycle bin. In the question before that, should Enter delete or cancel? *Answered (operator, 2026-12-18):*
   cancel (FILEOP-050).
2. May AI agents rename and move files without a permission, since nothing is deleted? *Answered (operator, 2026-12-18):*
   no, a new permission
   "Rename and Move Files", off like the others (FILEOP-211).
3. Dragging a file into another project: copy or move? *Answered (operator, 2026-12-18):* copy (FILEOP-152), unless the product is seen to move.

For a session that may use the product, on a copy of our own sample solution that can be thrown away. Please capture
each dialog and menu:

4. Add ▸ open on the solution, a solution folder, a project, a folder and the Dependencies node; also File > Add ▸ and
   the whole Project menu. Is there a row for a class, and what is its shortcut? *Answered (observed, 2026-12-19):*
   FILEOP-200; yes, Shift+Alt+C. File > Add ▸ has New Project..., —, Existing Project..., Existing Web Site....
   The Project menu with a folder of a project selected: Add Class... (Shift+Alt+C), Add New Data Source..., —, Add New
   Item... (Ctrl+Shift+A), Add Existing Item... (Shift+Alt+A), —, Edit Project File, —, New Folder, —, Exclude From
   Project, Show All Files, —, Add Project Reference..., Add Shared Project Reference..., Add COM Reference..., —,
   Connected Services ▸, Configure Startup Projects..., Set as Startup Project, Project Dependencies..., Project Build
   Order..., Export Template..., Manage NuGet Packages..., —, Sample.Library Properties.
5. Add > New Item... on the folder `Models`: which name is in the box, what is selected, what does Esc do once and
   twice? Type `Order`, then `IOrder.cs`, `Data/Order.cs`, `Data/`, `Customer.cs` (which exists), `a?.cs` and `CON.cs`,
   each with Add, and note the new file's content or the message. *Answered (observed, 2026-12-19):* FILEOP-021 to
   FILEOP-029. `a?.cs` and `CON.cs` get one message with all the rules for names, `Customer.cs` one that it exists.
6. Add > New Folder: its first name, and what Esc does. Is an entry written to the project file? After a restart, is the
   empty folder still in the tree? Make an empty folder in the file manager: does it show? *Answered (observed,
   2026-12-19):* FILEOP-030 and FILEOP-031. After opening the solution again an empty folder
   without an entry is not in the tree (observed).
7. F2 on Customer.cs: capture the field; which part is selected? Then try an empty name, `a/b.cs`, the name of a file
   that exists, `customer.cs`, and a click elsewhere while the field is open. The same on a folder, a project and the
   solution: what is renamed on disk? *Answered (observed, 2026-12-19):* FILEOP-071 to FILEOP-076, FILEOP-175 and
   FILEOP-176.
8. F2, then change `.cs` to `.txt`: is there a message? Does the open tab follow? *Answered (observed, 2026-12-19):* yes
   and yes (FILEOP-077).
9. F2 on Customer.cs to Client.cs: is the class renamed, is there a message, and what does Ctrl+Z in the document do
   afterwards? *Answered (observed, 2026-12-19):* yes, with its uses and without a message (FILEOP-081). Ctrl+Z takes
   back the change in that document only; the file keeps its new name, and the other files keep the new class name.
10. Del on a file, on a folder with three files, on a file with unsaved edits, on a file with nested ones
    (`appsettings.json`): the messages, the default button, what is in the recycle bin, what is selected afterwards, and
    what happens to open tabs. *Answered (observed, 2026-12-19):* FILEOP-050 to FILEOP-055.
11. Del on a project, on a solution folder with a project in it, on an empty one, and on a file in a solution folder:
    the messages, and what changes in the solution file. Is it written at once or only with Save All? *Answered
    (observed, 2026-12-19):* FILEOP-170 and FILEOP-172; only with Save All (FILEOP-162). When a project is
    removed that has changes not saved yet, the product asks whether to save them first; its documents close, the
    startup project is selected, and its files stay on disk.
12. Copy Customer.cs and paste it into the same folder, into `Services`, then again into `Services`: names, messages and
    buttons. With a file selected, does Ctrl+V paste? How does a cut row look? *Answered (observed, 2026-12-19):*
    FILEOP-121 to FILEOP-127.
13. Drag Customer.cs to `Services`, then into the other project, each with no key, Ctrl, Shift and Ctrl+Shift: which of
    move, copy and link does the pointer show? How does the target row look? Is the namespace changed? *Answered in part
    (observed, 2026-12-19):* the pointer and the row inside one project, and drops without a key (FILEOP-152,
    FILEOP-128, THEMEDARK-281).
    **Observed 2026-12-25**, drops with a key, all without a question: Ctrl copies, inside the same project too (`Class1.cs` dropped on its own
    project makes `Class1 - Copy.cs`); Shift moves a file into the other project; Ctrl+Shift does nothing, also between two
    projects, and the pointer shows that. Differs from FILEOP-152: there is no link by Ctrl+Shift, so the link there is a choice of
    Rustide's own.
14. Select two files, then a file and a folder, then a file and a project: capture the rows and each context menu.
    *Answered (observed, 2026-12-19):* SECTX-023 and SECTX-024.
15. In a project that lists its files: add, rename and delete a file, and compare the project file before and after. In
    `Sample.Library.csproj`, write an entry that names Customer.cs, then rename and delete the file: what happens to the
    entry? *Answered (observed, 2026-12-19):* as FILEOP-091 says, for both projects. The product writes the project
    file only with Save All or when the solution is closed.

For the operator to decide:

16. Should "Class..." (Shift+Alt+C), in the Add submenu and on the Project menu, open the dialog of FILEOP-021 with a C#
    file's name, as New Item... does? Default: yes, since that dialog already makes classes and interfaces; the row is
    red until it is built.

Observed 2026-12-25 beside the questions above:

17. What does Add > Existing Item... do in a program and a library of ours? **Observed 2026-12-25:** a file from elsewhere is
    copied into the project's folder without a question, as FILEOP-035 infers, and is not opened. Differs from FILEOP-035: the
    project stays selected in the tree, not the new file. When the target has a file of this name that is open in an editor, a
    message with OK alone refuses to add it. The file dialog shows C# files only at first and has a list at its Add button.
    Default: keep FILEOP-035, since a selected new file is easier to find.
18. How does the field for a new name look in the tree (FILEOP-070)?
    **Observed 2026-12-29** (dark theme, 100%; captures in `plan/inspiration/observer-2026-12-29/`), with F2 on a
    folder, a file with a long name, a project and the solution. The row is 19 px high and keeps the frame and the fill
    of the selected row.
    - **Place:** the field begins 4 px left of the name and 1 px after the icon; its text begins at the same x as the
      name did and stands 1 px higher (2026-12-29-18-15-42.png, 2026-12-29-18-15-43.png). It is 17 px high, from the
      upper edge of the row, and leaves 2 px of the row free below it.
    - **Colors:** white with black text and a frame of 1 px #569DE5; what is selected has #0078D7 with white text. These
      are light colors in the dark theme.
    - **Width:** the text and 7 px of room at its right. It grows and shrinks with every letter; with one letter it is
      about 17 px wide (2026-12-29-18-15-46.png, 2026-12-29-18-15-55.png, 2026-12-29-18-15-59.png).
    - **At the edge of the window:** it grows to the right edge of the tree and is cut off there, without its right
      frame; the text then scrolls inside it with the caret, and Home shows its beginning again
      (2026-12-29-18-15-56.png, 2026-12-29-18-15-57.png). The tree does not scroll sideways.
    - **Selected at first:** of the file the name without its extension; of the folder and the project the whole name;
      of the solution its name alone, and the words around it are gone while the field is open (2026-12-29-18-16-02.png,
      2026-12-29-18-16-06.png). This confirms FILEOP-071. The field of a project covers the bold or plain name, in plain
      letters.
    - Esc closed the field in every case and nothing was renamed.
    - The light colors confirm what THEMEDARK-283 says of the product; Rustide follows its dark theme there on purpose.
19. What do Exclude From Project and Include In Project write, and what do they leave behind (FILEOP-096)?
    **Observed 2026-12-30** (captures in `plan/inspiration/observer-2026-12-30/`; a library of the .NET SDK without entries of
    its own, the project file read after every step): FILEOP-220 to FILEOP-222.
    - A C# file out (2026-12-30-04-30-15.png) and in again (2026-12-30-04-30-39.png); a folder with two C# files and a text
      file out (2026-12-30-04-30-57.png), one of its files in (2026-12-30-04-31-22.png) and out (2026-12-30-04-31-38.png), the
      folder out (2026-12-30-04-31-47.png) and in (2026-12-30-04-32-01.png); an empty folder in (2026-12-30-04-32-18.png); a text
      file out (2026-12-30-04-32-29.png); a C# file out with Show All Files off (2026-12-30-04-32-51.png).
    - The project file is written only with Save All, as in question 15: six seconds after including a file it was still the
      old one. Rustide does not wait for Save All with the solution file (FILEOP-162); default: the same here.
    - A project that lists its files was not tried.
20. Which of the inferred parts of FILEOP-054 and FILEOP-150 to FILEOP-154 are so?
    **Observed 2026-12-30** (the same sample, one project at a time expanded; captures in
    `plan/inspiration/observer-2026-12-30/`):
    - **After deleting the last file of a folder** the folder is selected (2026-12-30-04-36-42.png), as FILEOP-054 infers. It
      stays in the tree, without a chevron.
    - **Over a file** the file's own row is marked, not that of its folder (2026-12-30-04-35-34.png). Dropped there, the
      dragged file goes into the folder of that file, as FILEOP-151 says (2026-12-30-04-36-11.png), since
      2026-12-30 with this row marked.
    - **Resting on a collapsed folder** did not expand it, neither with the pointer still for four seconds nor with small
      movements for three more (2026-12-30-04-35-13.png, 2026-12-30-04-35-32.png). FILEOP-151 says so since 2026-12-30.
    - **At the lower edge** the tree scrolls while the pointer rests on the last visible rows, by itself and fast, more than 17
      rows in a second and a half (2026-12-30-04-37-58.png). Over the horizontal scroll bar below them it moved by one row and
      stood still (2026-12-30-04-37-36.png). At the upper edge it scrolled back up (2026-12-30-04-37-43.png).
    - **Over Dependencies** nothing is marked and the pointer shows that a drop is not possible (2026-12-30-04-35-44.png).
      Esc ends the drag at once, although the button is still down, and nothing is changed, as FILEOP-154 says.
    - **Dropped on a file of the same folder** a dialog with the red error mark says that the file cannot be moved, since it
      is in that folder already (2026-12-30-04-36-47.png). *Differs from FILEOP-154*, by which nothing happens: that stays so (decision).
    - The moved file's namespace was changed to that of its new folder without a question; a box with a progress bar named the
      file meanwhile (2026-12-30-04-36-11.png).
    - FILEOP-050 to FILEOP-053 have nothing inferred any more, and the keys of FILEOP-152 are answered under question 13.
