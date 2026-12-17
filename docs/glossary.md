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
- **Snapshot**: the text at one version, which never changes (`TextSnapshot`).
- **Version**: the number of a snapshot; each applied set of edits makes the next one (`TextVersion`).
- **Edit**: a replacement of a range of text with other text (`TextEdit`). Results worked out for an older version are
  **mapped** through the edits made since, or dropped.
- **Buffer**: the current snapshot and the history of edits that version mapping needs (`TextBuffer`).

## Editor

- **Selection**: the selected text, from its **anchor**, where it started, to its **head**, where the caret is. An
  empty selection is just the **caret**.
- **Goal column**: the visual column moving up and down tries to keep.
- **Visual column**: a column as drawn, with tabs reaching the next tab stop.
- **Region**: a multi-line construct the editor knows about (`StructureRegion`): a **block** in braces, which can be
  collapsed, or a **list** in parentheses, which only gets a structure guide. Its **header** line carries the
  collapse glyph.
- **Outlining**: collapsing and expanding regions. A **collapsed** region shows as its header row with a box standing
  for the hidden text.
- **Structure guide**: the dashed vertical line beside the inner lines of a region.
- **Structure provider**: what finds a text's regions; a language service contributes one for its languages.
- **Display row**: a row the editor shows, counted from 0 (`DisplayRow`). Rows differ from lines where collapsed
  regions hide lines; the **display map** turns one into the other.
- **Zoom**: how large the editor draws its text and margins, in percent of the normal size (`ZoomLevel`).
- **Save point**: where in the undo history a save started; the document is unmodified while the history is there.
- **Margins**: from left to right, the **indicator margin**, the **line numbers**, the **selection margin** with the
  change marks, and the **outlining margin**.

## Shell

- **Document well**: the area holding the open documents, with a tab for each.
- **Document editor**: a kind of view that opens documents, chosen by the file a person opens.
- **Tool window**: a dockable window such as the Solution Explorer.
- **Command**: a user action with a stable identifier; menus, keys and automation all run commands.
- **Key context**: the name of a view whose shortcuts work only while it holds the focus, such as `Editor`.
