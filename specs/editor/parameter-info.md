# Parameter info

Observed in: Visual Studio 2022 (version not recorded), Windows 10, Dark theme, 100% display scale, editor zoom 90%
Observer: agent session, 2026-12-25
Sources: a sample solution of our own; public documentation, section Parameter Info
(https://learn.microsoft.com/en-us/visualstudio/ide/using-intellisense). The captures named are kept in
`plan/inspiration/observer-2026-12-25/`

## Summary

While the arguments of a call are typed, a small box below the call shows what the method expects: its parameters, with the
one in question in bold, what the documentation says about them, and the other overloads.

Each requirement names its source: **observed**, **documented**, **inferred** or **decision**.

## Requirements

### Opening and closing

- **PARAMINFO-001** — **By itself** (observed). The box opens when `(` is typed after the name of a method or after `new` and
  a type (2026-12-25-03-27-21.png, 2026-12-25-03-28-16.png), and when `,` is typed between arguments, also after Esc
  has closed it (2026-12-25-03-29-44.png). In the same way, for C#: `[` of an indexer, `<` of a generic type or method, and the
  brackets of an attribute (documented for attributes and type parameters, inferred for the characters).
- **PARAMINFO-002** — **By command** (observed; documented). `edit.parameter-info` "Parameter Info" (MENUBAR-031),
  Ctrl+Shift+Space, and Ctrl+K, P as the shortcut that the menu shows. It opens the box for the innermost call whose
  brackets the caret stands in, also in a finished call and also with the caret inside a text such as `"x"`
  (2026-12-25-03-27-34.png). Outside of brackets it opens nothing (inferred), and the status bar says so (decision).
- **PARAMINFO-003** — **Closing** (observed). The box closes
  - with Esc; when the completion list is open too, the first Esc closes only the list, the second the box;
  - when the `)` of the call is typed, or the caret leaves the brackets in another way, or the line by Up or Down with a
    single overload (PARAMINFO-008);
  - when the editor loses the focus or its text scrolls away (inferred).

  Moving the caret back between the brackets does not open it again; `,`, `(` or the command does.
- **PARAMINFO-004** — **Setting** (documented). "Parameter information" on the page Text Editor > C# > General
  ([../options/pages/text-editor-csharp.md](../options/pages/text-editor-csharp.md)), on by default, switches PARAMINFO-001
  off; the command still opens the box.

### Look

- **PARAMINFO-005** — **Place** (observed). Always **below** the line of the caret, about 5 px under it, with its left edge at
  the first character of the called expression: at `basket` for `basket.Add(`, at `Twice` for the inner call in
  `basket.Add("x", Twice(`, at the type's name for `new Basket(`. It does not move while arguments are typed. It covers the
  lines below and may reach over the editor's lower edge, over the bottom bar and the status bar
  (2026-12-25-03-28-45.png). Where the screen ends it goes above the line (decision). When the call spans several lines,
  it is below the caret's line (inferred).
- **PARAMINFO-006** — **Content** (observed). Up to three parts, one below the other:
  1. the signature, in the colors of the editor and the font of the user interface: the type it returns, the type it
     belongs to, a dot, the name, and all parameters with type and name in round brackets. A constructor has no returned
     type and only its type's name: `Basket(string label)`. A parameter that may be left out is in square brackets with its
     default, `[bool washed = false]`; `params` is shown too;
  2. the text of the method's documentation comment (its summary), if it has one;
  3. for the current parameter, its name in bold italics with a colon and its text in italics, if the comment has one.

  Before the signature, if there is more than one overload, stand an arrow up, "1 of 3", and an arrow down.
- **PARAMINFO-007** — **The current parameter** is bold in the signature, type, name and square brackets (observed). It
  follows the caret: typing `,` goes on to the next, moving the caret back into an earlier argument goes back
  (2026-12-25-03-27-28.png, 2026-12-25-03-27-30.png). All arguments from the place of a `params` parameter on belong to it.
  With a named argument it is the named one (inferred). Part 3 changes with it.

### Overloads

- **PARAMINFO-008** — **Up and Down** go through the overloads, around at both ends: after 3 of 3 comes 1 of 3, before 1 of 3
  comes 3 of 3 (observed). A click on an arrow does the same (inferred). **While the completion list is open the keys
  belong to the list** (observed); after Esc they change the overload. With a single overload the keys move the caret as
  usual, which closes the box (observed, 2026-12-25-03-28-10.png).
- **PARAMINFO-009** — **Which one is shown** (observed). First the overload with the fewest parameters. The overloads are in
  the order of the number of their parameters, and those with equally many in the alphabetical order of the types of these
  (open question 2: of `Console.WriteLine`, the 8th is that for `int` and the 9th that for `long`). When the arguments
  typed so far do not fit the one shown any more, the box goes on by itself to the first that takes so many:
  `basket.Add("x", ` shows 2 of 3. One that the user has chosen with the keys stays as long as it can take the arguments
  (2026-12-25-03-27-28.png). When the command opens the box in a finished call, or the `)` of an inner call brings back a
  finished one, the overload that is really called is shown.

### Together with other things

- **PARAMINFO-010** — **Nested calls** (observed). `(` of an inner call replaces the box by the one of the inner call; the
  `)` that ends the inner call brings back the one of the outer call, with the right parameter
  (2026-12-25-03-27-57.png, 2026-12-25-03-27-59.png). The `)` of the outermost call closes it.
- **PARAMINFO-011** — **With the completion list** (observed). Both are open after `(`. The box is directly below the line, and the
  list begins below the box (2026-12-25-03-26-33.png). Where there is no room for the list below, it opens above the line
  and the box stays below (2026-12-25-03-28-44.png). The list's own information box is not affected.
- **PARAMINFO-012** — **Never in the way of typing** (decision; AGENTS.md rules 24 to 26). The box comes when the language
  service has answered; the request carries the snapshot's version, is cancelled when a further character makes it
  useless, and a late answer for brackets that the caret has left is dropped. Which argument the caret is in is worked
  out in the editor at once, so that the bold parameter does not lag behind.
- **PARAMINFO-013** — **State and command** (decision). The state `parameterInfo` of a text document, `null` while no box is open,
  gives the overloads with their parameters and documentation, which one is shown, and which parameter is current. The
  commands work headless: `edit.parameter-info` opens the box, `parameter-info.next-overload` (Down) and
  `parameter-info.previous-overload` (Up) change the overload, `parameter-info.close` (Esc) closes the box. The box can open
  after the command has ended, because the language service answers later.
- **PARAMINFO-014** — **What the language service tells** (decision). The request names the document, the version of its text, the
  caret, and the character that was typed, if one was. The answer is the innermost call whose brackets the caret stands
  in: where the called expression begins, where its bracket opens, the overloads that can be used from there in the order
  of PARAMINFO-009, and which one a finished call calls. A character typed into a text or a comment asks for nothing, and a
  block of statements inside of the brackets, such as the body of a function without a name, is not inside of the call.
- **PARAMINFO-015** — **Other brackets than those of the call** (decision). `[` and `<` that are typed as something else, such as
  the comparison in `basket.Add(a < b`, do not open a box that the user has closed. In an attribute, `Name = value` is no
  argument of the constructor: no parameter is bold there, and it does not count for PARAMINFO-009.

## Measurements

Screen pixels at 100%, from 2026-12-25-03-27-21.png; the box does not scale with the editor's zoom (inferred).

| Item | Value |
|---|---|
| Box for one parameter with two lines of documentation | 228 × 51 px |
| Fill, border | #424242, 1 px #393939 |
| Text of the documentation | #F1F1F1 |
| Distance between two lines | 16 px |

## Edge cases

- **No such method, or a name that is not known**: no box (inferred).
- **Long signatures** are wrapped at the width that the editor has (decision). The documentation is cut off after ten lines,
  with an ellipsis (decision).
- **A file with errors elsewhere**: the box works as long as the call itself can be read (observed in part: the open
  bracket was an error of its own).

## Out of scope

- Names of parameters shown inside the code at the arguments.
- Files other than C#.

## Open questions

1. What do overloads look like that come from a library and are many?
   **Observed 2026-12-25:** the same: `Console.WriteLine(` shows "1 of 18" with the overload without parameters first, and the
   library's documentation, without a third part because there is no parameter (2026-12-25-03-29-51.png).
2. Which overload is shown in a finished call of a library's method, and what does Down do there?
   **Observed 2026-12-27:** as PARAMINFO-008 and PARAMINFO-009 say: Ctrl+Shift+Space in `Console.WriteLine(total)`, with
   an `int`, showed "8 of 18", the overload for `int` that is called, with its parameter in bold, the summary and the
   parameter's text (2026-12-27-09-31-51.png); Down showed "9 of 18", the one for `long`, and the code stayed as it was
   (2026-12-27-09-31-57.png). The captures are kept in `plan/inspiration/observer-2026-12-27/`.
