# ADR 0009: Memory snapshots in files

- **Status:** accepted
- **Date:** 2026-12-29

## Context

A snapshot of the Memory Profiler can have some gigabytes. It has to stay when its session is closed, open again in a fraction of a second, be passed on to
another computer with another operating system, and still open in later versions of Rustide (MEMPROF-100 to MEMPROF-103, MEMPROF-120, MEMPROF-123). Whoever opens
a file did not necessarily write it, so nothing in it can be believed (MEMPROF-124).

## Decision

1. A snapshot is one file with the ending `.rtsnapshot`. It holds the arrays that Rustide works with, and so is read as if it were memory instead of being
   turned into something else first. All numbers are little endian.
2. The file begins with the 16 bytes `Rustide snapshot`, a version (32 bits, 1 or 2), the number of parts (32 bits, at most 256) and the XXH3 checksum (64 bits)
   of the table that follows. The table has 40 bytes for each part: its kind and the length of one entry (32 bits each), its place, its length, its number of
   entries and its XXH3 checksum (64 bits each). Each part begins at a place that eight divides.
3. The kinds and the lengths of their entries are listed in `snapshot_part_kind.rs` in `rustide-workspace`. A number never changes its meaning and is never
   used again. A reader skips kinds that it does not know, so that a later version can add parts. What an older reader would misunderstand gets a new version,
   and a reader refuses each version that it does not know. A later Rustide reads all versions before.
4. What a person sees beside the objects (names, times, sizes) is one part with JSON, whose unknown names are left alone.
5. The dominators and what is worked out from them are there together or not at all. All other parts are always there.
6. When a file is opened, first the table is checked against the length of the file, then each checksum, and then all numbers against each other by the same
   functions that check what the runtime tells: starts rise, numbers are below their counts, the tree has no circle, the holders are the references in the other
   direction. Only then does anybody else see the arrays. Memory is only asked for in proportion to what the file has.
7. A checksum finds damage, not intent: whoever writes a file can write a right checksum too. That is why the checks of the numbers do not rely on it.
8. Only `rustide-platform` maps files, and only where the operating system promises that nobody changes the file meanwhile. Elsewhere the file is read into
   memory as a whole.
9. A snapshot from a dump also has the texts and values of the program (MEMPROF-084, MEMPROF-105). They are five parts more, numbers 27 to 31: how long an
   address is and how many bytes were missing in the dump, the bytes of all objects, where the values of each type are, its fields, and their names. The five
   are there together or not at all. Such a file has version 2, because an older reader would skip these parts and count objects that nothing holds as if
   something did. A file without them keeps version 1, so that older versions of Rustide open it.
10. The values are not worked out in the file. Each is read from the bytes of its object when it is looked at, and every place is checked against these bytes
    then, so a layout that lies can show a wrong value but never lead outside of the object.

## Consequences

- On Windows an open snapshot takes little memory of its own, and the system reads what is looked at. On macOS always, and on Linux for files with a name, the
  whole file is in memory while it is open.
- Checking everything takes time in proportion to the size of the file. The sizes of large snapshots in the goals of MEMPROF-131 have to be measured on the real
  program; if they are missed, the checks can be remembered for files that this Rustide has written itself and that nobody has changed since.
- On Windows nobody can delete or replace a file while its snapshot is open.
- The names of types and fields of the program are in the file and can be read by whoever gets it. Saving says so.
- A file of version 2 has whatever the program had in its memory, such as passwords, without encryption. Saving says so, and an agent needs a permission of its
  own for it (MEMPROF-144).
