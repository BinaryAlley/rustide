# Encodings of text files

Observed in: nothing; no capture shows this behavior, only its option (OPTEDITOR-001)
Observer: none
Sources: https://learn.microsoft.com/en-us/visualstudio/ide/reference/options-text-editor-general (what the option is
for: files without a byte order mark are examined to find out whether they are UTF-8);
https://encoding.spec.whatwg.org (how bytes stand for characters in the older encodings);
https://learn.microsoft.com/en-us/windows/win32/intl/code-page-identifiers (the numbers of code pages)

## Summary

A text file does not have to say how its characters are stored. Most files are UTF-8, but older ones are often in the
encoding that a computer was set up for, such as Windows-1252 in Western Europe. Rustide opens both, says which one it
is, and never damages a file: what it cannot read or write without loss, it does not read or write.

Each requirement names its source: **documented** or **decision**.

A **signature** is what a file can begin with to say that it is UTF-8 or UTF-16 (a byte order mark). The **system's
encoding** is the active code page of Windows; everywhere else, and when Rustide does not know that code page, it is
UTF-8.

## Requirements

### Reading

- **ENCODING-001** — **A signature decides**, whatever the option says: UTF-8, UTF-16 little endian or UTF-16 big endian. It
  is no part of the text (decision; so it was before the option).
- **ENCODING-002** — The option **Text Editor > General > Auto-detect UTF-8 encoding without signature** is on by default. While
  it is on, a file without a signature whose bytes are valid UTF-8 is read as UTF-8 (documented), and any other in the
  system's encoding (decision).
- **ENCODING-003** — While the option is off, a file without a signature is read in the system's encoding (decision). This holds
  for a file of plain ASCII too, which reads the same either way: what is typed into it later is then written so that
  the next reading, with the same option, finds the same text.
- **ENCODING-004** — **Nothing is read with a loss.** A file is not opened when a byte of it stands for no character in its
  encoding, or when writing the text again would not give the same bytes. The document says so in place of the text
  (decision).
- **ENCODING-005** — A file without a signature that has a zero byte is never read in a code page, since it is most likely no
  text at all. It opens only as valid UTF-8, with the option on or off (decision).
- **ENCODING-006** — The option counts for files that are opened from then on. An open document goes on with the choice that it
  was opened with, also when its file changes on disk and is read again (decision; OUTSIDE-016).

### Writing

- **ENCODING-010** — Saving writes the encoding that the file had, with its signature if it had one, and without one if not
  (decision; FILECMD-038). Only a file that was empty can get the encoding that its project asks for (CONVENTION-050).
- **ENCODING-011** — **A character that the encoding does not have is never replaced.** The document is not saved, the file stays as
  it was, and the document keeps its edits and its "*". The status bar names the file, the character, its line and the
  encoding (decision; FILECMD-035). A command that saves first, such as a build or closing, then goes on as after any
  save that failed. Replacing in files that are not open leaves such a file alone and lists it with the reason
  (FINDFILES-055).

### Everything that reads files

- **ENCODING-020** — Whatever reads the text of the user's files reads it by these rules, so that it finds the text that the
  document would have (decision): documents, embedded editors, following changes on disk, finding and replacing in
  files, the Task List, the comparison of two versions of a file after a save that was cut off, and the change marks of
  Git with the committed version. The language host gets the text of open documents and not their bytes.
- **ENCODING-021** — Files whose format says what their encoding is, such as projects, solutions and Rustide's own settings, are not
  read in the system's encoding (decision). This is about Rustide reading them for itself, and about opening one as a document alike: XML files without a
  declaration and JSON files are UTF-8 by their formats (decision, 2026-12-25). A file that is not
  valid in the encoding of its format is read like any other, so that an old one with characters of a code page still opens
  (decision, 2026-12-25).
- **ENCODING-023** — A file that Rustide makes from a template gets a signature when it has a character outside of ASCII and the option is off, so that it is
  read as it was written (decision, 2026-12-25).
- **ENCODING-022** — A change of a file that is not open (Replace in Files and taking it back) is made to the text that was found,
  also when the option was switched in between (decision).

### For agents

- **ENCODING-030** — The state of a document has `encoding`: "UTF-8", "UTF-8 with BOM", "UTF-16 LE", "UTF-16 BE", or the name of the
  code page, such as "windows-1252" (AGENTS.md rule 61). An agent may change the option, which can do no harm.

## Edge cases and errors

- **A file in a code page whose edited text happens to be valid UTF-8** in its bytes, which needs an odd combination such as "Ã©":
  it is saved as it is, and opens as UTF-8 the next time while the option is on. The same holds for one whose text was
  made to begin like a signature.
- **A very large file**: examining, reading and checking happen in the background (AGENTS.md rule 24).

## Out of scope

- Choosing an encoding for a document or for a save, and UTF-16 without a signature.
- The language host reads files that are not open by itself, as UTF-8 or else as its own runtime decides. Names from a
  file in a code page that is not open can therefore look wrong in its answers.
- Quick Find and other features that work on the text of a document, which is read already.
