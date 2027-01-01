---
title: The file format
last-verified: 2026-12-15
sources: docs/format.md, src/format/
status: current
---

# The file format

`docs/format.md` is the format; this page has why it is so. All of it
was chosen on 2026-12-06 and waits for review.

- **Blocks with a header of their own.** A reader finds the root in
  use by going from block to block from the start, which reads 32
  bytes for each. Rejected: a trailer at the end of the file that
  points to the root, which an append that was cut short destroys, so
  that a reader would have to search backwards for bytes that look
  like one.
- **A head that a search checks and parts that it does not sum.** The
  CRC-32 of the vectors of 1,000,000 records of 768 dimensions is a
  read of 3 GB, which an approximate search exists to avoid. So the
  block header sums the head, the head sums each part, and only
  `check` and `compact` sum the parts. Everything is read within its
  bounds, so a damaged part gives a wrong answer or an error, not a
  read outside the file. aildb in AIL summed the whole file for every
  search; that is given up.
- **No fields declared for the whole file.** Each segment has its own
  keys, and a record names a key by its place among them. A file that
  is appended to can then take a record with a key no earlier segment
  had, and no root has to carry a schema.
- **Three types of a value.** A text, a signed integer of 64 bits and
  a binary64, which are what a filter compares.
- **Records in rows.** A filter reads every record it tests. Fields
  in columns would make a filter of one field read less; that waits
  for a measurement that asks for it.
- **Sections.** The identity of the model, the configuration and the
  manifest of an indexed directory are bytes with a name in the root,
  so the format does not change when a command keeps one more thing.
- **Ranges of records taken out.** An indexed file is a run of
  records, so what a refresh takes out is a few ranges.
- **Numbers read byte by byte.** `from_le_bytes` on slices, with no
  cast of the mapping to a slice of numbers: no `unsafe` but the
  mapping itself, and the same code on a machine of the other byte
  order.
- **CRC-32 by the crate `crc32fast`.** The sum zlib computes, so a
  test can compute it apart.
- **The data are stored as they are.** Compression of them is an
  item of step 6, where the text of a chunk is first kept.
- **A part is made twice, not written over** (2026-12-06). The head of
  a segment is before its parts and has the length and the CRC-32 of
  each, so a writer that is given the vectors as runs of bytes, and
  makes the integers and the data part piece by piece, runs every
  part once for its sum and once into the file. Rejected: a head
  written after the parts by going back in the file, which is one
  pass less and the only place where a written byte would change.
  The cost is a second read of what a compaction has mapped. With it
  `compact` holds no vector: `Rows` reads the runs of the old file as
  one sequence, also for `arrange`, whose order then names rows of
  the mapping. Waits for review.
- **A segment as parts that are fed, and nothing of a record held**
  (2026-12-06). `Writer::add_parts` takes each part as something
  that gives its bytes piece by piece, as often as it is asked. A
  compaction feeds the records of the old file from the mapping; a
  record is the bytes it was, with the number of each key written
  again (`rekey`) where its segment had other keys than the new one.
  The two numbers that `arrange` has for each record, its group and
  its place in the new order, are in files beside the index
  (`store/scratch.rs`), mapped shared, so they are pages of a file
  and no memory of the process. `tests/memory.rs` compacts under a
  limit that is below the vectors, the fields and the data, each.
  Rejected: an external sort of the records by their group, which
  nothing needs while a mapping is read in any order. A compaction
  takes the lock before it reads, where it took it when it wrote: an
  append between the two was lost. Waits for review.
- **A writer opens no file that it did not make** (2027-01-01). The
  new file was `<index>.tmp`, cut and written anew whatever it was,
  and `aildb index -r` lets an index have any name: one at
  `report.tmp` was lost when `report` was made. Each file is now made
  by a name that is free. What a killed writer left is known by the
  lock file, which has the name of the new file, its number in the file
  system and when it was made: a name alone may be another file by
  then, and a number is given again. The files of the numbers have no
  name, or are deleted as they are closed, so none is left. A lock file
  that is not such a line to the letter is someone's and is not
  written. Rejected: to refuse an output that ends with `.tmp`, which
  leaves every other file of that name to be lost; and a name made of
  that of the index, which took from how long that one may be. Waits for review.
- **A new file takes the place of the file that was read, or of none**
  (2027-01-01). The lock is of writers of aildb, and a copy or a move
  by another program takes none: a run that found no index put its own
  over one that had come since. A name that was free is taken by a
  hard link, which is an error where it is taken; an index that was
  read is compared before the rename: the file, held open, its length
  and the SHA-256 of its last root, since a copy into the same file
  keeps its number, and the sequence of a root says little. An append
  compares the same before its root and after, with the length its own
  writes give the file: an older or a later copy of an index has the
  same root in the same place. Before the root it reads the blocks it
  added again, since a copy may be as long and have others, and
  compares their heads, which it holds, and their CRC-32. Rejected: a
  sum of all that is written, which costs as much again as the SHA-256
  of an original, and a CRC-32 of whole blocks, which have their own
  in them and so all give the same. What a reader would do decides
  before a cut and a write too: where a root is after the last one of
  the writer, it is another's. The length alone does not say it, since
  it is not known after a write that failed, and zeros that were not
  cut leave room for a root. A root counts as it does to a reader,
  with its CRC-32: one that is damaged, or that was not written to its
  end, would else keep the index from being compacted. Before a block
  is written over such zeros all that follows the last root is walked,
  since what looks like the end of the writer may be within an
  attachment of another; that grows with the square of the blocks
  written before the zeros end or a root is published, and zeros stay
  only where the system does not cut a mapped file. A run gives its
  compaction the index it published. The root is read and summed each
  time: 40,000 small files with `fake:8`, which are about 40
  publications, took 1.66 to 2.22 s where they took 1.45 to 1.71, and
  one changed file of them 0.24 to 0.27 s where it took 0.22 to 0.30,
  in five runs each by turns of the release profile on a 12th Gen
  i7-12700H. To read the blocks again took no more that could be told:
  1.88 to 2.60 s for those files where it took 1.62 to 2.78, with 2.42
  to 2.50 s of the processor and not 2.19 to 2.32, and 2.42 to 3.57 s
  for 8 files in an index of 577 MB where it took 2.38 to 5.60.
  Rejected: an exchange of two names, which Linux and macOS have and
  Windows has not, for the moment between the two. Waits for review.
- **A lock that is dropped is given back, not only closed**
  (2026-12-15). The lock of a writer is a type of its own,
  `store::writer::Lock`, whose end unlocks the file before it closes
  it. A process that another thread starts has every open file of
  this one between its fork and its exec, and the system holds a lock
  for as long as any process has the file open: a writer that
  followed another in the same process was told `Busy` for that
  instant, which a test of the three in `tests/index_upgrade.rs` met
  once in sixty runs, and the tests of aildb-desktop on macOS once.
  `tests/store_writer_children.rs` fails without the unlocking.
  Rejected: tests that run one at a time, which leaves the window
  and any program of several threads with the same fault.
- **An attachment is a block of the kind of a segment, named by a
  section** (2026-12-15). The bytes of a file are kept whole, apart
  from the data of the records: one copy for a path, a CRC-32 of
  its own, read from the mapping. Three places were weighed against
  what aildb 0.3 does with each. A block of a new kind: its reader
  stops at a kind it does not know, so it finds no root, or, in a
  file that 0.3 began, an older root, silently, and its writer then
  cuts the file after that root. A part of a new kind in a segment:
  0.3 refuses the file, and the bytes of a file would be tied to one
  of the segments its chunks are in. A block of the kind 1 without a
  head, which no root names as a segment, and a section that names
  it: 0.3 passes the block and keeps the section, and opens, checks
  and searches the file; this was taken. The installed aildb 0.3.2
  did so on 2026-12-15. What 0.3 does not do is keep them: its
  compaction leaves the section and no block, and its run leaves a
  stale original, so a writer drops the names the file has not and
  a run of `index` keeps every original again after a run of an
  older aildb. The section is of the format and not of the manifest
  of `index`, so that `check` and `compact` know the attachments
  without knowing the index of a directory. A version 2 of the file
  was rejected: 0.3 would refuse every index made from now on, and
  an index of 0.3 could not get originals by an append. Waits for
  review.
- **A build through files beside the index** (2026-12-06). `build`
  writes what it reads of each record to scratch files and the
  segment from their mappings, so it holds one line. The keys of a
  segment are in their order, which is known only at the last
  record: a record is written with the number its key had when it
  was first seen, and `rekey` gives it the number of the segment as
  it is fed to the writer. The cost is the bytes of the index once
  more on the disk while it is built, and one more pass. Rejected:
  two passes over the records, which reads the JSON twice and cannot
  read a pipe; and the keys in the order they are first seen, which
  is another file for the same input. Waits for review.
