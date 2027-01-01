---
title: The originals compressed
last-verified: 2027-01-01
sources: docs/format.md, src/format/frames.rs, src/store/compressed.rs, src/store/compact.rs
status: current
---

# The originals compressed

An index keeps the bytes of each file that has a record. Version 2 of
the format has them compressed without loss, in frames that are decoded
alone. A search reads none of them in either version.

- **A version, and no section more** (2027-01-01). Version 1 is read by
  aildb 0.3, whose compaction copies a section it does not know and
  leaves out the blocks it names, and by 0.4, which would give what is
  stored for the bytes. A file whose header has another version is
  refused by both before they write. Rejected: an optional section, and
  a form in the four bytes of version 1 that are 0, which 0.4 refuses
  too but 0.3 does not.
- **The version is of the file.** It is appended to in the version it
  has, and becomes of another by being written again, by
  `aildb compact --compress`. Rejected: to change the header in place,
  the only byte of a file that would be written over.
- **A new index that keeps its files is of version 2** (2027-01-01),
  once the measurements showed that a search takes as long and that
  files that do not compress stay as they are. An index that was there
  keeps its version, also when a run makes it anew or compacts it: no
  index that an older aildb reads is taken from it by a run. `build`,
  and `index --store off`, have nothing to compress and make version 1.
  Rejected: an option to make a new index of version 1.
- **Frames of one length, each alone.** A reader that seeks in a video
  decodes one frame. Rejected: one frame for a file, which is decoded
  from its start, and one for several files, which decodes files nobody
  asked for.
- **The table before the frames, and both in a file beside the index
  first.** The header of a block says how long its body is, and nothing
  that was written is written over. Rejected: the table in the root,
  which every publication would write again.
- **The bytes as they are where nothing is gained.** What is stored so
  is read where it is mapped, with no copy. The first four frames say
  whether the rest is tried, and not the ending of the name, by which
  the drawn videos of `example/eval-media` would not have been tried.
- **A fiftieth at the least, and frames of 256 KiB** (2027-01-01),
  by `make originals`. Nine photographs lost a six-hundredth of their
  bytes and with it the reading where they are mapped. A recording of 29
  MB, not compressed before, is smaller in frames of 256 KiB than in
  those of 1 MiB or 4 MiB, and a seek in it decodes a fourth: Zstandard
  has other settings for 256 KiB and less. For texts the length of a
  frame changes next to nothing. The level 9 takes three to six
  times as long as the level 3 for five to seven hundredths less
  (`docs/performance.md`).
- **The source is read once.** A file may be written while a run reads
  it. So what was given up is decoded from its frames again and is not
  read a second time, and the one sum of `index::keep` is of what is
  stored.
- **A codec that fails is an error of the system**, and not of an
  input: `keep` takes an invalid input for a file that changed, and
  would leave it out without a word.
- **A descriptor for each name, and no table of blocks.** Two names of
  one block say the same of it, which `check` compares. A table of
  blocks would save some bytes for each name that shares, and be a
  second thing to hold together.
- **Equal files are one block after a compaction** (2027-01-01), and
  not as they are appended: a writer would have to read every
  attachment of the same length again, or keep a sum of each in the
  root. Those of one length and one CRC-32 are compared byte by byte:
  two files may have both and not be equal, and no SHA-256 is asked
  for that.
- **A compaction copies frames and makes none again.** `check` has just
  decoded them, and a run compacts by itself.
- **Zstandard by the crate `zstd`**, its C sources compiled in, in every
  build: an executable without the engines is still to read every index.
  Not taken: `ruzstd`, in Rust alone, which would ask for no C
  compiler. The two were not compared.
