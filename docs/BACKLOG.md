# BACKLOG

What is done, under the step of `TODO.md` it was an item of.

## 1. The skeleton

- [x] The repository: the crate `aildb` with a library and one
  executable, `make test` (the format of the sources, the lints,
  the tests), the workflow that runs it on Linux, Windows and macOS
  for a pull request, `LICENSE` and `NOTICE`, `AGENTS.md` with the
  rules, and the knowledge base. The executable prints its version
  and answers anything else with its usage and status 2
  (2026-12-06).

## 2. The file and its store

- [x] `docs/format.md`: the file of an index, version 1. A header (the
  dimension and the measure), blocks that are segments (vectors of
  binary32, records of a name and typed fields, the data of a record
  if they are kept) and roots (the segments that are alive, the
  ranges of records taken out, sections of bytes with a name), each
  part with a CRC-32; which root a reader takes, who checks what, the
  validation and the limits (2026-12-06). The column of 8-bit
  integers and the groups are parts that steps 3 and 4 add; the
  identity of a model, the manifest and the configuration are
  sections that steps 5 and 6 define.
- [x] `src/format/`: the header, a block header, the head of a
  segment, the records and data parts and a root, written as bytes
  and read back with every rule of the document checked, with a test
  of each refusal (2026-12-06).
- [x] The reader of a file, `src/store/reader.rs`: the file mapped,
  the blocks walked from the start, the last whole root taken and the
  heads of its segments checked; `verify` sums every part, checks the
  zeros, the vectors, the records, the data and the sequences of the
  roots (2026-12-06).
- [x] The writer of a file, `src/store/writer.rs`: a new file
  written beside its name, synced and renamed, and an append that
  cuts what an interrupted writer left, syncs its segments and then
  writes and syncs a root; records taken out as ranges, and a segment
  of which nothing is left dropped from the root (2026-12-06).
- [x] The lock of a writer, the file `<index>.lock`, and status 5 for
  a second one (2026-12-06).
- [x] `docs/durability.md`: the steps of a new file and of an append,
  what an interruption leaves at each, the statuses 4 and 6, a reader
  while the file changes, and what is assumed of the system
  (2026-12-06).
- [x] `aildb check`: the line of a file that is accepted, the status
  3 and the first fault of one that is not valid, the status 4 for
  one that cannot be read; `docs/usage.md` with the exit statuses
  (2026-12-06).
- [x] `aildb compact`: the index written again as one segment
  without what was taken out, with the sections kept, and renamed
  over the old file; a file that is not valid is left as it is
  (2026-12-06).
- [x] Stop points behind the feature `failpoints`, which the
  distributed executable has not: `tests/kill_compact.rs` ends a
  compaction at each of the four points of a publication and has
  `check` accept the file, which is the old index before the rename
  and the new one after it (2026-12-06).
- [x] A segment written part by part, and `compact` without the
  vectors in memory: a writer takes the vectors as runs of bytes and
  makes each part twice, once for its sum and once into the file,
  and a compaction gives it the runs of the old file as they are
  mapped, in the order of the groups too. `tests/memory.rs`
  compacts 40,960,000 bytes of vectors with 16,000 KiB for the data
  of the process (2026-12-06).
- [x] A reader that has the file mapped while `compact` replaces it,
  a test of two processes in `tests/cli_compact.rs`: the reader keeps
  the file it mapped, on Windows too, where the test passed on
  Windows 11 and NTFS (2026-12-06).
- [x] `compact` in memory that does not grow with the index: a
  writer takes a segment as parts that are fed piece by piece
  (`Writer::add_parts`), and a compaction feeds the names, the fields
  and the data of the records from the mapping of the old file as it
  feeds the vectors; the two numbers a segment with groups has for
  each record are in files beside the index. It takes the lock
  before it reads the index. `tests/memory.rs` compacts 40,000
  records, of 16,800,000 bytes of fields, as many of data and
  40,960,000 of vectors, plain and with groups, with 16,000 KiB for
  the data of the process (2026-12-06).
- [x] The bytes of a file beside its records: an attachment, bytes
  with a name in a block of their own that the section `attachments`
  of the root names with their place, length and CRC-32
  (`Writer::attach`, `detach`, `Index::attachment`). The index of a
  directory keeps one for each path that has a record, of the bytes
  its records were made of, and none with `--store off`; the line of
  a run counts them (`originals`). The block has the kind of a
  segment and no head, so aildb 0.3 opens and searches the file
  (`docs/format.md`, 2026-12-15).
- [x] An attachment is put, replaced and taken away by the root that
  changes the records of its file, and a mark of a writer takes it
  back. `check` finds the block, the sum and the zeros of each and
  says the bytes that are named no longer (`detached`); `compact`
  copies those the root names, and a run compacts a file of which
  more than half is such bytes. An index of 0.3 gets its originals
  at the next run with nothing embedded, as does one that 0.3
  compacted or wrote since. `tests/kill_index.rs` ends a run at an
  original that is written and not published (2026-12-15).
- [x] The original of a file read by its path: `index::original`
  gives the bytes where the index is mapped, summed by the CRC-32
  of the root and the SHA-256 of the list, or why the index has
  them not (`NotKept`), and `aildb original FILE PATH -o OUTPUT`
  writes them to a file. `tests/cli_original.rs` compares the bytes
  and their SHA-256 before and after the index is moved and the
  directory removed (`docs/usage.md`, 2026-12-15).

## 3. The exact search

- [x] `aildb build`: records as lines of JSON (a name, fields, the
  data and the vector, or the vectors as a file of binary32) written
  as a new index of the measure `cosine`, `l2` or `dot`; vectors of
  the cosine normalized, and `check` refuses one that is not of the
  length 1. `docs/format.md` has the definition of a score
  (2026-12-06).
- [x] `aildb search` by a vector, given as a file of binary32 or as
  numbers: every record that was not taken out scored, the nearest
  kept, records of equal scores in the order of the index, a line of
  JSON for each with its rank, score, name, fields and, if asked for,
  data (2026-12-06).
- [x] Filters of a search, `-f`: a field equal to a text or a number,
  a text that starts with a prefix, a number compared, a range as
  two filters; an integer and a real number compared with no
  rounding (2026-12-06).
- [x] The scan on several threads, `-t`: the records cut into tasks
  of 4096, each thread keeping its nearest, and what they kept put
  together; the result is that of one thread, bit for bit
  (2026-12-06).
- [x] `tests/oracle_search.rs`: what `search` prints against scores
  that the test computes from `docs/format.md` with no code of the
  engine, for the three measures, at dimensions about the 16 partial
  sums (1, 2, 15, 16, 17, 31, 32, 33, 100), at 768 and 1024, and for
  more records than one task of a thread. It passes in a debug build
  and in a release build, where the loop uses vector registers
  (2026-12-06).
- [x] The vectors as integers of 8 bits, `build --int8`: a part of a
  segment that a search reads first, bounding how far each record
  can be, and then the vectors of only the records that can be in
  the result. The result is the one a search of the vectors gives,
  bit for bit, so nothing of it is lost and there is no recall to
  measure; what is to be measured, in step 9, is how many vectors a
  search still reads and what it takes (2026-12-06).

## 4. The approximate search

- [x] The groups of a segment, `build -g [N]`: the means found by
  k-means on a sample of the records, every record put in the group
  of the nearest mean, the records written in the order of their
  groups with the mean and the radius of each; the vectors moved in
  place. The same input gives the same file (2026-12-06).
- [x] A search without probes of a segment with groups prints what a
  search of every record prints and leaves out the groups whose
  bound is farther than the result, for the three measures: the
  distance of the mean less the radius for `l2`, the product with
  the mean and the radius for the others (2026-12-06).
- [x] `search --probes N`: the groups whose means are nearest the
  query scored, and no other (2026-12-06).
- [x] `search --recall SHARE`: `build` measures with records of the
  segment as queries which share of the ten nearest each number of
  probes finds and writes the table in the groups part; a search
  takes the fewest probes that found the share (2026-12-06).
- [x] A search by `recall` with the measure `l2`: the mean of a
  group that is spread wide is nearer to a query than its records
  are, and for queries unlike every record the search found 0.115
  of the ten nearest of 100,000 records where `cosine` found 0.934.
  It now expects a record at the squared distance of the mean plus
  the spread of the group, which it computes from 2 of its records,
  and reads the other groups in that order, in steps. It finds 0.895
  (`docs/format.md`, `docs/performance.md`, 2026-12-07).
- [x] How far apart the records of a group lie is a number of the
  groups part, its spread: the mean of the squared distances of its
  records from its mean, which `build` writes and `check` computes
  again. A search by `recall` with `l2` reads it where it computed
  one from 2 records of each group at every search: 0.98 ms against
  1.31 ms at the median of 100,000 records, and in 16 segments 2.34
  ms against 4.68 ms, where the exact search takes 5.26 ms. The
  groups of `--probes` and of the table in that order were tried and
  found less; they stay in the order of the means
  (`docs/format.md`, `docs/performance.md`, 2026-12-09).
- [x] The groups of an index that is appended to: a segment that is
  appended has as many groups as the index it joins asks for, the
  square root of its records with those of the segment, of 16
  records a group at the least, where it had the square root of its
  own; and a search ranks the groups of each segment on a thread of
  its own. A search by `recall` of queries unlike the records finds
  0.837 of the ten nearest of 100,000 records in 16 segments where
  it found 0.515 and one segment finds 0.934, and with `l2` 0.925
  where it found 0.855 (`docs/performance.md`, 2026-12-09).
- [x] `check` computes every record's distance from the mean of its
  group and refuses a radius that does not hold it, without which a
  search would leave out a group with a result in it (2026-12-06).
- [x] A writer publishes more than once with the lock held, and one
  of a new file appends to it after its first publication
  (2026-12-06), for a run of `index` that publishes part by part.
- [x] `build` holds the vectors once, or not at all: those of the
  records are kept as the bytes that are written, and a file of
  vectors is mapped, to be read for `l2` and `dot` and with its
  changes private for `cosine`, where a vector of the length 1 is
  left on the disk. With `-g` the segment is written from the
  vectors where they are, in the order of the groups, and no vector
  is moved. `tests/memory.rs` builds 40,960,000 bytes of vectors with
  `dot` and integers under 16,000 KiB for the data of the process,
  and with groups under 24,000 (2026-12-06).
- [x] `build` in memory that does not grow with its input: the name
  and the fields of each record, its data and the vector it gives
  are written to files beside the index as the records are read, and
  the index is written from those files, mapped; a key has the number
  of its first appearance there, and its number in the segment when
  the record is written to the index. The vectors of a file are
  divided by their lengths for `cosine` as they are written; with
  groups they are copied beside the index with the length 1 first,
  unless they have it where they are. A build takes the lock before
  it reads. `tests/memory.rs` builds 40,000 records, of 16,800,000
  bytes of fields, as many of data and 40,960,000 of vectors, with
  `dot` and with `cosine`, plain and with groups, and 9,000 records
  that give 18,432,000 bytes of vectors themselves, each with 16,000
  KiB for the data of the process and each the file that a build
  without a limit writes (2026-12-06).

## 5. Embeddings in the process

- [x] `src/embed`: llama.cpp linked into the executable by the crate
  `llama-cpp-2` (0.1.161, without OpenMP), a model file of GGUF named
  by a path, texts in and vectors out; `aildb embed` prints them. An
  engine of the tests, the feature `fake-embedder`, is no part of the
  distributed executable. For one text of nomic-embed-text the vector
  has the cosine 1.0 with the one `llama-embedding` of llama.cpp
  `b12676` prints, the largest difference of an element 0.0022
  (2026-12-06, by hand, on the processor of the development
  machine).
- [x] The identity of a model: `embed::file_sha256`, the SHA-256 of
  its file; the prefixes are given by the command that embeds
  (2026-12-06). Where they are kept is step 6.
- [x] Several texts in one run of the model, each a sequence of its
  own: at most 32, and no more tokens together than the model takes
  for one text. The index of 381 chunks took 1 minute 19 seconds
  where it took 1 minute 57 (`docs/embedding.md`, 2026-12-06).
- [x] The feature `cuda` built and run on a card: the index of 381
  chunks in 8.2 seconds against 78.1 on the processor. The log that
  llama.cpp writes while it starts a card is turned off, and
  `--gpu-layers 0` gives the card no operation either
  (`docs/embedding.md`, 2026-12-06).
- [x] `aildb devices`, the devices the engine can compute on, and
  `--device NAME` of the commands that embed, by a name or by `cpu`,
  `gpu` or `igpu` (2026-12-06).
- [x] The feature `vulkan` built and run on the card of the
  processor and on the card beside it: the index of 381 chunks in
  58.4 seconds on the first, 5.9 on the second, 75.8 on the
  processor (`docs/embedding.md`, 2026-12-06).
- [x] The device of a machine named once: an index keeps no device,
  since it is carried to machines whose devices are others, and the
  variable `AILDB_DEVICE` names it for every command that takes
  `--device`, which goes before it (2026-12-06).
- [x] The feature `metal` built and run: a job of `release.yml`
  builds it on a machine of Apple, lists its devices and runs the
  test with a model file, which passed, the vectors of the card
  0.999997 of those of the processor. The archives for macOS compute
  on the card without the feature. No archive nor the image is built
  with `cuda` or `vulkan`: the executable for CUDA is 729 MB, and
  the one for Vulkan does not start where there is no
  `libvulkan.so.1` (`docs/embedding.md`, 2026-12-07).
- [x] The work of the processor that is not the model, on a card: a
  scan of 100,000 vectors of 768 dimensions as a kernel of cubecl on
  wgpu, in a program that was not kept, took 12.1 ms at the median
  on the card of the processor and 8.0 ms on the other, after 0.39
  seconds to give the card the vectors, where `make bench` had 7.75
  ms on the processor and 4.27 ms with the integers of 8 bits
  (2026-12-06). It is not taken up, and the means of `build -g`,
  which were not tried, are not either: that work stays on the
  processor (2026-12-09).
- [x] The cause of a context that llama.cpp does not make: the line
  of the error has the first error llama.cpp logged while it made
  one, as it has for a model that does not load, where it said
  "null reference from llama.cpp" (`docs/embedding.md`, 2026-12-14).
- [x] The context of a model sized for the texts and for the card:
  it is made for the longest run of the texts of a call and not for
  the 8192 tokens a text may have, and one that llama.cpp does not
  make is asked again for runs of half the tokens. An NVIDIA GeForce
  RTX 3050 Laptop GPU of 4 GB, which refused Qwen3-Embedding-0.6B
  Q8_0 with any number of its layers, indexed 493 chunks with it in
  49.90 seconds and at most 3240 MiB of its memory
  (`docs/embedding.md`, 2026-12-14).
- [x] The prefixes of Qwen3-Embedding in `docs/embedding.md`: none
  before a document, and a line of instruction, a line end and
  `Query:` before a query (2026-12-14).
- [x] An image embedded: `Embedder::embed_images` takes the bytes of
  a picture of PNG or of JPEG, for a model that was given its
  projector (`--projector FILE`, `embed::Options::projector`), by the
  library `mtmd` of llama.cpp, which the feature `llama` now links.
  The inputs of such a model are put in the form of its chat and
  the vector is that of the last token; a picture is at most 576
  tokens. `aildb embed --image FILE` prints the vector. With
  Qwen3-VL-Embedding-2B three pictures drawn by a test were each
  nearest the text that names them (`docs/embedding.md`,
  2026-12-15).
- [x] One model for the texts and the pictures of an index: the
  configuration keeps the projector as it was named, and the
  identity of the model is the SHA-256 of the two files, so another
  projector, or none, is another model and the index is made anew.
  `search --text` and the MCP server of a directory load the
  projector of the index; `aildb mcp -s FILE -m MODEL` takes
  `--projector`. A configuration with a projector is of the version
  2, which an aildb before 0.4.0 refuses (`docs/index.md`,
  2026-12-15).

- [x] The engine of speech, `src/transcribe/`: the trait
  `Transcriber`, which is given samples of 16 kHz and gives the
  passages that are said with their times in milliseconds;
  whisper.cpp 1.8.3 as its engine, three files in
  `vendor/whisper.cpp` that `build.rs` compiles with the headers of
  the ggml of llama.cpp and links with it, so that the executable
  has one ggml (the feature `whisper`, on by default); and the
  engine of the tests, `fake-speech:`, in which a tone is a word.
  `docs/speech.md` (2026-12-18).

## 6. The index of a directory

- [x] The files of a directory, `src/index/tree.rs`: those git lists
  in a work tree, every file outside one, no link taken or followed
  (2026-12-06).
- [x] The chunker of text files, `src/index/chunk.rs`: whole lines up
  to 40 lines and 1500 bytes, ended at a blank line once half full, a
  long line cut at characters (2026-12-06).
- [x] `aildb index`: the index is the one file `.aildb`, with the
  configuration and the list of files as sections of its root; the
  model is named once (2026-12-06).
- [x] A later run embeds only the files that are new or have other
  bytes, appends their segment and takes the old records out; a run
  with nothing to do writes nothing; another model, prefix of a
  document, cut or `--store` makes the index anew (2026-12-06).
- [x] Runs that fail, overlap or are killed: status 7 and 5, and
  `tests/kill_index.rs` for a run ended at the stop points of a
  publication and after a part was published (2026-12-06).
- [x] `aildb search DIRECTORY --text`: the index refreshed, the words
  embedded by its model with the prefix of a query, the text of a
  record with `--data` (2026-12-06).
- [x] A PDF file cut page by page (the crate `pdf-extract`): the
  number of a page is the two lines of its records and its language
  is `pdf`; a file that cannot be read gives no record and writes
  nothing (2026-12-06).
- [x] Which PDF files give no record, and whether another reader
  takes more of them: `make pdfs` cuts the PDF files of a directory
  and gives each to `pdftotext`. Of 546 files of the development
  machine 407 gave chunks, 57 were read and had no text, of which
  the other reader took nothing either, and 75 were not read, of
  which it took three files of any length; the reader stays
  (`docs/index.md`, 2026-12-09).
- [x] A run that leaves more than 16 segments, or more records taken
  out than kept, compacts the file, in groups if the index is to
  have them and has 1024 records or more; its line has `compacted`
  (2026-12-06).
- [x] The tests of step 6 on Windows and on macOS: the workflow ran
  every test on the three systems for the pull request 54, its run
  47723131031, and all of them passed, names beyond ASCII and a path
  of more than 260 bytes among them (2026-12-07).
- [x] What a compression of the data part would save, measured:
  `make parts INDEX=FILE` prints the bytes of an index by the kind
  of their part and its data compressed whole. For the index of the
  corpus `ail` the data are a tenth of the file and `xz -9` would
  take less than a twelfth of it away, so the data stay as they are
  (`docs/index.md`, 2026-12-07).
- [x] `make parts INDEX=FILE` says every byte of a file once: the
  originals, the zeros after them, the headers, the roots, what no
  root names any more and the tail, which add up to the file, and the
  originals by the ending of their names with how many bytes are of
  distinct contents (`tests/example_parts.rs`, 2027-01-01).
- [x] The numbers at which a run compacts, measured: `make bench
  SEGMENTS=` for 4, 16, 64 and 256 segments of 100,000 records, and
  `aildb compact` of each. An exact search costs little more from 4
  segments to 256, a search with `recall` finds least about 16, and
  a compaction takes what a build with groups takes, whatever the
  number. The 16 segments stay (`docs/performance.md`, 2026-12-07).
- [x] The records of one language together in a segment, measured
  and not done: an index of the records of one language alone is not
  searched faster than the whole index with the filter
  (`docs/performance.md`, 2026-12-07).
- [x] A PDF file read page by page: a page the reader ends on gives
  no record and the others give theirs, and a page that draws a form
  within itself, or is its own parent, is not given to the reader.
  Of 511 files of the development machine none is left unread, and
  what `pdftotext` has more is 347 characters (`docs/index.md`,
  2026-12-14).
- [x] A file of any length: a text of more than 1 MiB is read in
  parts and cut as they come, its chunks written a segment at a time
  and published together, at most 16384 segments of a file, and a
  PDF file has no limit of its length. What was written of a file
  that is no text any more when it is embedded is taken back
  (`docs/index.md`, 2026-12-14).
- [x] An index of aildb 0.3.0 refreshed: the manifest names the
  rules its files were read by, and the files that version passed
  over or read otherwise are read again, once (`docs/index.md`,
  2026-12-14).
- [x] A PDF file of which pages were not read is said, by its path
  and the numbers of those pages: in the line of `aildb index`, of
  every run for as long as the index has the file so, in the
  summary of a run of the library and in the result of the MCP tool
  for a file among the results. The index keeps the records of the
  other pages. An index of aildb 0.3.1 has its PDF files read for
  them, and not embedded again (`docs/index.md`, `docs/mcp.md`,
  2026-12-14).
- [x] A reader for each format behind one interface, the trait
  `FileExtractor` of `src/index/extract.rs`: what names a file of
  the format, what its bytes begin with, whether it is read whole,
  and what its bytes give. A run asks the reader that is chosen for
  a file. The text and the PDF file are read so and give the chunks
  they gave (`docs/index.md`, 2026-12-15).
- [x] The reader of a file chosen by the end of its name and the
  bytes it begins with: a PDF file, a picture of PNG or of JPEG, and
  a ZIP package named `.xlsx` or `.docx`, which is a workbook or a
  document by the part it has (`xl/workbook.xml`,
  `word/document.xml`) and not by its name. The crate `zip` reads
  the list of the parts. The readers of the four new formats give
  no record yet (`docs/index.md`, 2026-12-15).
- [x] A workbook of Excel (`.xlsx`) indexed by the rows of its
  sheets, read with the crate `calamine` cell by cell: a chunk is
  rows of one sheet within the limits of a chunk, under the name of
  the sheet and its first row, the headings, which every chunk of
  the sheet repeats; its record says the sheet and the range of its
  cells (`sheet`, `cells`, as `Prices` and `A2:F40`) and its first
  and last row (`docs/index.md`, 2026-12-15).
- [x] A document of Word (`.docx`) indexed by its headings, its
  paragraphs and its tables in their order, read from the part
  `word/document.xml` with the crates `zip` and `quick-xml`: a
  chunk is the paragraphs under a heading, or rows of a table under
  its first row, and begins with the heading; its record says the
  heading (`heading`), the first and the last block it is of, and
  for a table its number and its rows (`table`, `first_row`,
  `last_row`) (`docs/index.md`, 2026-12-15).
- [x] The manifest names the readers its files were read by, each
  with a number, as the rules 3: a run that finds a format without
  its reader, as in an index of aildb 0.3.2, or with a reader of a
  smaller number reads again the files whose name ends as that
  format does, once. A run of a directory as it was reads no file,
  and a file that is written again or goes away leaves no record of
  what it was (`docs/index.md`, 2026-12-15).
- [x] What a reader cannot read is bounded and said: a file of a
  format that is corrupt, encrypted, of a kind that is not read or
  too large gives no record, the run goes on with the other files,
  and the line of `aildb index` and the summary of a run say it by
  its path with the reason (`skipped`), for as long as the index
  has it so. A workbook or a document is read up to 256 MiB and its
  parts are expanded, and counted, up to 1 GiB; a picture is read
  up to 64 MiB and 2^28 points, which its head says before any
  point is made (`docs/index.md`, 2026-12-15).
- [x] One record for a picture of PNG or of JPEG, in an index whose
  model was given its projector (`aildb index --projector FILE`):
  the vector of the picture, the path, the format and the size, no
  data, and the picture as the original of its path. A picture is
  read from the directory when it is embedded, alone, and a run
  publishes after 16 of them. An index whose model embeds no image
  leaves the pictures out, counts them (`images_skipped`) and
  indexes the texts (`docs/index.md`, 2026-12-15).
- [x] A file that has the head of a picture and that the engine
  cannot make one of ended the run, as a text the engine fails on
  does. The engine says an image that it cannot read as an error of
  its own kind, `Error::Image`, which is no failure of the model:
  a run says the file among `skipped` with the reason, keeps it
  beside the list of its files and goes on, and `aildb embed` ends
  with status 3. A failure of the model on a picture still ends a
  run with status 7 (`docs/index.md`, `docs/embedding.md`,
  2026-12-16).
- [x] An option for the most tokens of a picture, which was 576 for
  every picture: `--image-tokens N` of `aildb index` and of `aildb
  embed`, 64 to 4096, and `embed::Options::image_tokens` in the
  library. The number is of the configuration of an index: a run
  that names another one makes the index anew, a run that names
  none has the one of the index, and an index that says nothing of
  it is one of 576 (`docs/index.md`, `docs/embedding.md`,
  2026-12-16).

- [x] The place of a record that is an interval of a recording or
  of a video: `Place::Interval`, with the modality `speech` or
  `visual`, `start_ms`, which is of it, `end_ms`, the first
  millisecond that is not, from where the file begins to play, and
  for a scene `frame_ms`; the fields of those names in the place of
  `start` and `end`, the name `<path>:<modality>:<start>-<end>`, and
  the object and the line of `source` (2026-12-18). No reader gives
  such a record yet.

- [x] The sound of a recording or of a video, `src/index/audio.rs`:
  the format of a file by its name and its first bytes, for WAV,
  MP3, FLAC, M4A, Ogg, MP4, MOV, MKV and WebM; the containers and the
  codecs of the crate `symphonia`, Opus not among them; the first
  track that has a decoder as samples of one channel at 16 kHz, a
  part at a time, on the time of the playing, with silence where a
  packet could not be decoded; the tracks listed with their codec;
  and what a file that is cut gives. `docs/media.md` (2026-12-18).

- [x] What is said in the recordings and the videos of a directory,
  `aildb index --speech-model FILE`: a file that is one by its name
  and its first bytes is heard a minute at a time
  (`src/index/speech.rs`), the last passage of a part heard again
  with the next; the passages that follow one another are a chunk,
  within the bytes of a chunk and until a silence of two seconds,
  and each chunk is a record with its interval on the time of the
  playing, embedded as a text. The model of speech is kept in the
  configuration, of the version 4, and is of the recordings alone:
  another one, or none, changes their records and no other. Without
  one a recording is counted (`speech_skipped`); one that cannot be
  read or is of Opus is among `skipped`. The file is summed and not
  held, its bytes are its original with `--store on`, a run says
  `transcribed_ms` as it goes and ends between two parts when it is
  told to, and the library, the command and the MCP server give the
  same `source` (2026-12-18).

- [x] No record of speech for sound without a voice: a model of
  Whisper wrote `Thank you.`, `The` and full stops for the wind,
  for music and for silence, and those records were above every
  picture and every scene for a query in words. The engine of
  speech asks a detector of a voice first, Silero VAD 5.1.2, which
  whisper.cpp computes and whose model of 885,098 bytes is a part
  of the executable (`vendor/silero-vad`): samples without a voice
  are not given to the model, and a passage is kept that is within
  an interval of a voice and has a letter or a digit. The reader
  `media` has the number 2, so a run hears the recordings of an
  older index again (`docs/speech.md`, `docs/media.md`,
  2026-12-19).

- [x] The frames of a video, `src/index/video.rs` (the feature
  `video`): the first track of pictures that has a decoder, H.264 by
  OpenH264 and VP9 by the decoder of libvpx, each compiled into the
  executable by its crate; the frames in the order they are shown,
  each with its time of the playing, from a time that is asked for;
  a picture as its three planes and as red, green and blue; a track
  of VP8 or of another codec listed and said. `docs/media.md`
  (2026-12-18).

- [x] The scenes of a video as records, `src/index/scene.rs`: in an
  index whose model embeds an image, a frame of a video is looked
  at each half second, a scene ends at a cut, where the picture has
  become another, or each half minute if it is no longer the one
  the scene began with, and each scene is a record `visual` with
  its interval and the time of the frame that was embedded, a file
  of PNG of at most 768 points a side. The records of what is said
  in the same video are beside them, and either is found alone; a
  video without a sound has its scenes, and one of which neither is
  read is said with why of each (2026-12-18).
- [x] The originals of an index compressed without loss (2027-01-01):
  version 2 of the format, in which each is in frames of 256 KiB that
  Zstandard compressed one by one, or as it is where they do not leave
  out a fiftieth, and equal ones are one block after a compaction. A new
  index that keeps its files is of it, `aildb compact --compress`
  makes an index of version 1 one of it, and every later run keeps the
  version an index has. A search decodes none, and a reader that seeks
  one frame (`docs/format.md`, `docs/index.md`,
  `tests/store_compressed.rs`, `tests/store_shared.rs`,
  `tests/index_compressed.rs`, `tests/index_version.rs`).

## 7. The MCP server

- [x] `aildb mcp -d DIRECTORY` and `aildb mcp -s FILE`, `src/mcp`:
  the protocol on lines of JSON, written here with no SDK, and the
  tool `search` with a query in words or a vector, a limit, filters
  and `recall`; a result is a name, its fields and its text
  (2026-12-06).
- [x] The model loaded once and the file mapped between two calls;
  the file mapped again after an append and after a compaction, and
  the index of a directory refreshed before a call with the model
  that is loaded; `tests/mcp.rs` has each (2026-12-06).
- [x] The tests of `tests/mcp.rs` on Windows: they passed there in
  the same run of the workflow. A file that is replaced is told from
  the one before by its length and its time there, which is left so
  (`.agents/knowledge/architecture/mcp.md`, 2026-12-07).
- [x] The server added to Claude Code and to Codex with the lines of
  `docs/mcp.md` and called from each, on Windows: Claude Code by
  words, with the executable for Linux through `wsl.exe`, and Codex
  by a vector, with an executable for Windows; `codex exec` calls a
  tool only with `--approve-for-me` (2026-12-07).
- [x] Codex with a search in words, with the executable of the
  archive for Windows and with the one for Linux through `wsl.exe`:
  each call gave the two records `aildb search --text` gives. A
  server that misses the time Codex gives it to start gives the
  model no tool and no message, which is what a first trial through
  `wsl.exe` had shown (`docs/mcp.md`, 2026-12-07).
- [x] The source of a result: the tool `search` and `aildb search`
  give of a record of the index of a directory the same object
  `source`, its path, the format it was read as and its place, the
  lines of a text, the page of a PDF file, the sheet, cells and
  rows of a workbook, the blocks, heading and table rows of a
  document of Word, or the size of a picture
  (`index::source::of`); the text of the tool says it in a line. A
  picture has no text in a result, and no byte of a file is in one
  (`docs/index.md`, `docs/mcp.md`, 2026-12-15).

## 8. The desktop interface

- [x] The window, `src/gui`, drawn by iced 0.14: `aildb` without a
  command, or `aildb gui`, in the one executable (the feature `gui`).
  The targets at the left with pins, kept in `gui.json` with the view
  and the theme; the views Search (words for a directory, a vector
  for a file, a record shown whole), Index (the configuration, the
  progress and the numbers of a run), Browser (`check` and the first
  records), Build and MCP (2026-12-06).
- [x] The window calls the library on a thread of its own and starts
  no process; the model stays loaded between searches (2026-12-06).
- [x] Tests without a display: the messages of a flow given to the
  state (`tests/gui_flow.rs`), and every view drawn, clicked and
  typed into with the simulator of iced (`tests/gui_window.rs`)
  (2026-12-06).
- [x] A run of the index stopped from the window: `index::Options`
  has a flag that a run reads before each part and before each call
  of the engine, and a run that finds it set ends with what it
  published and says so in its summary (2026-12-06).
- [x] The records of the browser page by page, 200 a page, read
  without a second check of the file (2026-12-06).
- [x] The window moved out of the executable, to the package
  `aildb-desktop` in a repository of its own, which names aildb as a
  dependency: `src/gui`, its tests and `docs/desktop.md` are no
  longer here, the feature `gui` and the command `gui` are gone, and
  `aildb` without a command is a usage error in every build. The
  items above say what the window was when it left (2026-12-06).
- [x] The library says its version, `aildb::VERSION`, which is what
  `aildb --version` prints and what the MCP server announces: the
  window has the engine in it and says with it which one
  (2026-12-14).

## 9. Measurements and evaluation

- [x] `make bench`, `benches/search.rs`: vectors generated about
  centres, queries near them and anywhere, an index built plain, with
  the integers of 8 bits and with groups, `check`, and warm searches
  exact, with `recall` and with two filters. `docs/performance.md`
  has the runs of 2026-12-06 at 10,000, 100,000 and 1,000,000
  records of 768 dimensions.
- [x] `make eval`, `tools/eval.sh` and `examples/eval.rs`: the three
  corpora and their queries of aildb in AIL, the place of each query,
  the hit rates, the mean reciprocal rank, and how much of the exact
  result `recall 0.95` and a search without the integers of 8 bits
  give. `docs/evaluation.md` has the run of 2026-12-06 with
  nomic-embed-text.
- [x] `make bench` with an exact search on one thread and with the
  same records as 16 segments, each with integers and groups, exact
  and with `recall`; the three runs made again
  (`docs/performance.md`, 2026-12-06).
- [x] `recall` for queries that are unlike the records: after the
  groups of its table a search reads every group in which a record
  as far before its mean as those found are before theirs would be
  among the nearest, a share that the query itself measures
  (`docs/format.md`). Of the ten nearest it found 0.910 where it had
  found 0.548 for such queries of `make bench` at 1,000,000 records,
  0.934 where it had found 0.624 at 100,000, and 0.99 where it had
  found 0.82 for the queries in words of the corpus `ail`
  (`docs/performance.md`, `docs/evaluation.md`, 2026-12-06).
- [x] What `make bench` did not measure: the exact search on 1, 2, 4
  and 8 threads, and a table of the executable itself, a build and a
  compaction with the memory they took, searches that start a
  process, and those after the file left the memory of the system.
  It was run with `l2` and with `dot` too (`docs/performance.md`,
  2026-12-07).
- [x] `make eval-large`, `tools/eval-large.sh` and
  `examples/eval_large.rs`: a million word vectors of fastText,
  fetched by their address and checked by their SHA-256, every
  thousandth a query, built and searched exactly and with `recall`,
  which found 0.9806 of the ten nearest for 0.95 and 0.9965 for 0.99
  (`docs/evaluation.md`, 2026-12-07).
- [x] The rows of `make bench` that are of the threads, of the
  command and of the segments on a machine that is no virtual one,
  with every other run of `docs/performance.md`: an exact search of
  the integers of 100,000 records takes 24.90 ms at the median on
  one thread and 4.27 ms on all twenty, the command 6.55 ms where
  the library takes 3.44 ms, and 46.17 ms when the file is read
  from a disk; an exact search of a million records 33.07 ms at the
  99th percentile and one with `recall 0.95` 5.10 ms (2026-12-09).
- [x] A collection of 1,000,000 chunks of text that this engine
  embeds, at 768 dimensions and with queries in words: `make
  eval-text MODEL=FILE` fetches the passages of MS MARCO, embeds
  the first million and the 238 queries that one of them answers,
  builds an index and searches it. The exact search took 34.13 ms
  at the 99th percentile and `recall 0.95` found 0.9887 of the ten
  nearest (`docs/evaluation.md`, 2026-12-10).
- [x] Queries in Portuguese with their answers: `example/eval-pt`,
  24 technical notes and 68 queries, in the words of their text, in
  other words, by a code, and 12 that nothing answers; `make eval-pt
  MODEL=FILE` gives the places of each kind and the first scores of
  the queries with an answer beside those without
  (`docs/evaluation.md`, 2026-12-14).
- [x] The models compared with the tools of the repository:
  nomic-embed-text v1.5 of 4 and of 16 bits and Qwen3-Embedding-0.6B
  of 8 bits, each with its prefixes, on the same texts and chunks, on
  the processor and on a card, by `make eval-pt` and `make eval`. By
  other words than a text has, Qwen3 found 7 of 24 texts in
  Portuguese at the first place and 19 within ten, nomic 3 and 12;
  it took 153.8 ms for a query on the processor where nomic took
  16.9 ms. The figures that were taken by hand on 2026-12-14, with
  scripts outside the repository, are in no document
  (`docs/evaluation.md`, 2026-12-15).
- [x] What a score says, and a least score against the labels: a
  score is of one model and one collection, and with the texts of
  `example/eval-pt` no least score leaves out the queries without an
  answer and keeps the right ones, so `--min-score` is asked for and
  has no default (`docs/usage.md`, `docs/evaluation.md`, 2026-12-15).
- [x] The executable built for a card run with model files on a card
  that is no virtual one: the device `CUDA0`, an NVIDIA GeForce RTX
  3050 Laptop GPU of 4 GB, at the revision `3733848`, with the three
  files of the comparison by their SHA-256 (`docs/embedding.md`,
  2026-12-15).
- [x] From a search to an answer: `make answer` gives the passages
  that a search found, each under its file and its lines, to
  `llama-completion` of llama.cpp with a model that generates, and
  says whether the answer names the passage that has it, or says
  that it does not know where the passages have none. With
  Qwen3-4B, seven questions of seven were as expected in two runs
  and six in a third; a search took 15.1 ms at the median and a
  generation 29.1 s (`docs/evaluation.md`, 2026-12-15).
- [x] A directory of the six formats, with the engine of the tests,
  on the three systems of the workflow: `tests/mixed_directory.rs`
  indexes a text, a PDF file, a workbook, a document of Word and two
  pictures, compares the path and the place that `aildb search
  --text` and the tool of the MCP server give of each, and writes
  each file again from the index when it was compacted and moved
  and its directory is gone (`docs/index.md`, 2026-12-15).
- [x] A directory of several formats with a model of images: `make
  eval-files` makes a text, a PDF file, a workbook, a document of
  Word and eight pictures from sources of the repository, indexes
  them and says the place of what each of 24 queries names. With
  Qwen3-VL-Embedding-2B on a processor, 14 were first and 22 within
  three, the four pages first; the index was made in 36.81 s with at
  most 4409404 KiB, a search took 0.041 ms, and the index is 5086432
  bytes with the originals and 251496 without (`docs/evaluation.md`,
  2026-12-15).
- [x] A chunk of a few words that says nothing, as the headings a
  text begins with, came first for seven of 24 queries of `make
  eval-files` with Qwen3-VL-Embedding-2B. A blank line ends no
  chunk of a text of fewer than 16 words, so the headings are in
  the chunk of the paragraph under them: 19 of the 24 queries were
  first where 14 were, 22 within three as before, the mean of
  1/place 0.867 where it was 0.754, and no query had a worse place.
  `make eval-pt` with nomic-embed-text had 24 of 56 first before
  and after and a mean reciprocal rank of 0.5647 where it was
  0.5641. The reader of texts has the number 4, and an index of
  before has its texts read once and those that are cut otherwise
  embedded again; the number 3 was of the revisions of the branch
  in which a run that ended before the batch of a text could leave
  it as it was cut before (`docs/evaluation.md`, `docs/index.md`,
  2026-12-16).

## 10. Distribution

- [x] `make dist`, `tools/dist.sh`: the sources of a revision taken
  out of git, built, and packed with `LICENSE`, `NOTICE` and `BUILD`.
  On Linux the executable is built in a container of Debian 12 with
  the C++ library linked in (the feature `static-stdcxx`), so it asks
  for `GLIBC_2.36` at most (2026-12-06).
- [x] `make dist-check`, `tools/dist-check.sh`: the archive run in a
  container without Rust, git and network, its lines compared, and
  with `MODEL=` a directory indexed and searched there (2026-12-06).
- [x] `Containerfile`, `make image` and `docs/container.md`: an image
  of the executable without the window, with git (2026-12-06).
- [x] `docs/install.md`: from the archive and a model file to a
  directory searched in words (2026-12-06).
- [x] The history of the engine in Rust merged into the repository
  of aildb, on the branch `rust-engine`, whose tree has no file of the
  engine in AIL (2026-12-06).
- [x] `make image-check [MODEL=FILE]`, `tools/image-check.sh`: the
  image run in containers without a network, with what they print
  compared, a work tree made by its git, and with a model that tree
  indexed and searched in words (2026-12-06).
- [x] `.github/workflows/release.yml`: for a tag `v<version>`, `make
  dist` on Linux, Windows and macOS, the archive for Linux checked
  by `make dist-check`, and the archives kept as artifacts; not run
  yet. `tools/dist.sh` takes `shasum` where there is no `sha256sum`
  (2026-12-06).
- [x] The archive and the image built and checked by podman, 5.7.0
  and not run by root: `make dist`, `make dist-check` and `make
  image` passed as they were, and `tools/image-check.sh` gives such
  a podman `--userns=keep-id`, without which no container could
  write what is mounted (`docs/container.md`, 2026-12-07).
- [x] The archives for Windows and for macOS, and those of both
  processors: `release.yml` runs for a pull request that changes
  what builds an archive too, and its first run built the five
  archives, of Linux and of macOS for x86-64 and for ARM of 64 bits
  and of Windows, and started each (`docs/install.md`, 2026-12-07).
- [x] The archive for Linux on a system older than Debian 12: built
  there it did not start on Debian 11, Ubuntu 20.04 and 22.04 and
  Rocky Linux 9. The build stage of `Containerfile` is AlmaLinux 8
  since, the executable asks for `GLIBC_2.28`, and `make dist-check`
  passes in each of those (2026-12-07).
- [x] The image on a host with SELinux, and with a graphics card
  given to the container: `make image-check` gives what it mounts
  the label of containers and passed on Fedora CoreOS with podman;
  `make image FEATURES=llama,cuda BASE=...` builds an image for a
  card of NVIDIA, and `make image-check GPU=1` passed with docker
  and a GeForce RTX 3050 (`docs/container.md`, 2026-12-09).
- [x] An archive for macOS run on another machine than the one that
  built it, and with a model file: the job `elsewhere` of the
  workflow takes each to runners that have no sources, for ARM one
  of macOS 15 and one of macOS 26, where it indexes three files with
  a model that is fetched and finds one by words, on the processor
  and on the card (`docs/install.md`, 2026-12-09).
- [x] The archive for Windows of the workflow run on another machine
  and with a model file: it indexed a directory, searched it in
  words, and its vectors are those of an executable for Linux to a
  cosine of 0.9999993 (`docs/install.md`, 2026-12-07).
- [x] The release of 0.3.0: the branch `rust-engine` merged into
  `main` by the pull request 54, the tag `v0.3.0` on that merge,
  `15879f0`, and the five archives that the workflow built for the
  tag, each with its `.sha256`, in the release of that tag
  (2026-12-13).
- [x] The release of 0.3.1, which reads a PDF file page by page and
  takes a file of any length: the pull requests 55 and 56 merged
  into `main`, the tag `v0.3.1` on the second merge, `38814ca`, and
  the five archives that the workflow built for the tag, each with
  its `.sha256`, in the release of that tag (2026-12-14).
- [x] The release of 0.3.2, which makes a context for the texts of
  a call, says the pages of a PDF file that were not read and takes
  a least score for a search: the pull request 59 merged into
  `main`, the tag `v0.3.2` on that merge, `c4056b3`, and the five
  archives that the workflow built for the tag, each with its
  `.sha256`, in the release of that tag (2026-12-15).
  aildb-desktop 0.1.2 names the engine by that tag.
- [x] The release of 0.5.0, which compresses the files that an index
  keeps, writes them back, indexes a repository of git and reads by
  `recall` in steps: the pull requests 76 to 78 merged into
  `version-0.5.0` and that into `main` by the 79, the tag `v0.5.0` on
  that merge, `9fad54e`, and the five archives that the workflow built
  for it, each with its `.sha256`, in the release of that tag
  (2027-01-02, UTC). The desktop client is on the engine 0.4.1 still,
  which refuses a new index of this one.
- [x] The release of 0.4.0, which indexes workbooks of Excel,
  documents of Word, pictures, recordings and videos, says the
  source of a result and keeps the original of each file: the pull
  requests 62 to 69 merged into `main`, the tag `v0.4.0` on the last
  merge, `a60a2b0`, and the five archives that the workflow built
  for that merge, each with its `.sha256`, in the release of that
  tag (2026-12-20). aildb-desktop 0.2.0 names the engine by that
  tag.
- [x] A video read for its frames from the bytes that an index
  keeps of it, from a file that is open, and up to where it is told
  to end (2026-12-19): `Video::kept`, `Video::of`,
  `Video::next_until`, `index::sum_until` and
  `index::original_until`, for the preview of a scene in
  aildb-desktop (`docs/media.md`, `tests/index_video_kept.rs`).
- [x] A frame of a video as it is shown (2026-12-19): the turn
  that a file of MP4 or of QuickTime says of a track, by a quarter
  or a half, is read from its boxes and every frame is turned by
  it, for the scenes and for a program that shows one; a transform
  that is no such turn is said among `incomplete` (`docs/media.md`,
  `tests/index_turn.rs`).
- [x] A scene of a video ends at a window (2026-12-19): after two
  seconds where a part of the picture, of 8 each way, is another
  than in the frame of the scene, so that what changes within a
  shot has a frame; a picture that stands still is one scene. The
  reader `visual` has the number 2, and an index of the number 1
  has its scenes made again, with nothing heard and no other file
  read. `make eval-media` measures the windows with a model of
  images (`docs/media.md`, `docs/evaluation.md`,
  `tests/index_window.rs`, `tests/index_seen_later.rs`).
- [x] What a video shows for less than a window has a frame
  (2026-12-19): a frame in which a part of the picture is another
  thing is held, and where the picture is again as it was the scene
  ends at that frame, which is given of the scene that begins
  there. A square that was shown from 1.2 to 1.9 seconds of a video
  had no frame (`docs/media.md`, `tests/index_window.rs`).
- [x] What a video shows until it ends has a frame (2026-12-19):
  the last scene ends where a frame in which a part of the picture
  was another thing is held, and the scene from that frame to the
  end of the video has it. A square from 1.2 seconds to the end of
  a video of 1.9 had none (`docs/media.md`,
  `tests/index_window.rs`).
- [x] What a video shows until a cut has a frame (2026-12-20): a
  scene that ends at a cut while a frame is held ends where that
  frame is, and one from there to the cut has it. A square from
  1.2 seconds to a cut at 1.9 had none (`docs/media.md`,
  `tests/index_window.rs`).
- [x] The reader `visual` has the number 3 (2026-12-19): an index
  of the number 2, which builds of that day wrote with the window
  and without the frame of what is shown briefly or until the end,
  has its scenes made again by the next run as one of the number 1
  has, with nothing heard (`docs/index.md`,
  `tests/index_seen_later.rs`).
- [x] The reader `visual` has the number 4 (2026-12-20), for the
  scene of what is shown until a cut: an index of the number 3 has
  its scenes made again by the next run as the older ones have
  (`docs/index.md`, `tests/index_seen_later.rs`).
- [x] `release.yml` runs for a merge into `main`, for a tag and by
  hand, and for no pull request (2026-12-19, `docs/install.md`).
- [x] Query an indexed directory by a picture in the library
  (2026-12-29): `Texts::query_image` embeds a PNG or JPEG picture
  with the index's model, projector and `image_tokens` after
  checking the picture size and header bounds, and
  `index::read_picture` reads a picture file up to `MAX_PICTURE`
  (`docs/index.md`, `tests/index_image.rs`).
- [x] Search an indexed directory by a picture on the command line
  (2026-12-29): `aildb search DIRECTORY --image FILE` reads the
  picture before refreshing or loading the model, embeds it with
  the index's multimodal model and supports all search options
  including `-f`, `-k`, `--min-score` and `--stale`
  (`docs/usage.md`, `docs/index.md`, `tests/cli_search_image.rs`).
- [x] Link the listing of the MCP server on Glama (2026-12-30):
  `glama.json` names the maintainer who may claim it, and the
  README has the link to it (`README.md`).
- [x] Write every file that an index keeps to a directory
  (2027-01-01): `aildb restore FILE -o DIRECTORY` and
  `index::restore::restore`, to a new directory or an empty one, with
  the files it has no bytes of said with why. A path that leaves the
  directory is refused before anything is written (`docs/usage.md`,
  `tests/cli_restore.rs`).
- [x] The index of a repository of git that is not on the disk
  (2027-01-01): `aildb index -r REPOSITORY` and
  `index::repository::run_repository` fetch its last commit, index it
  to a file of its own and remove the copy; the file says the
  repository and the commit, and a run on the same commit fetches
  nothing. `aildb search FILE --text` and `--image` take the file of
  an index (`docs/index.md`, `tests/cli_repository.rs`).
- [x] No file is written or removed that the run did not make
  (2027-01-01): the files beside an index have names that are free,
  the index of a repository is of no other run, a copy that is removed
  has a mark, and a restored file takes no place that is taken
  (`docs/durability.md`, `docs/index.md`, `docs/usage.md`,
  `tests/cli_compact.rs`, `tests/index_repository_race.rs`,
  `tests/index_restore_race.rs`).
- [x] A program that knows no lock loses no file to a run
  (2027-01-01): a new index takes a name that is free or the place of
  the file that was read, and a restore looks at its directories and
  at the bytes of each file it placed (`docs/durability.md`,
  `docs/usage.md`, `tests/index_repository_race.rs`,
  `tests/index_restore_race.rs`, `tests/store_writer.rs`,
  `tests/index_moved.rs`, `tests/store_writer_moved.rs`).
- [x] The files of a repository are those of its last commit, byte for
  byte, and are read again by readers that are new (2027-01-01;
  `docs/index.md`, `tests/cli_repository.rs`,
  `tests/index_repository_readers.rs`).
- [x] What a search by `recall` misses (2026-12-31): `make
  bench-recall`, and the share by which it reads on widened by what
  is asked for in an index of one segment (`docs/format.md`,
  `tests/search_groups.rs`,
  [recall-width.md](../.agents/knowledge/testing/recall-width.md)).
- [x] A search by `recall` in rounds (2026-12-31): in an index of one
  segment with `cosine` or `dot` the groups to read are chosen again
  from all that was read, until none may hold a record
  (`docs/format.md`, `tests/search_groups.rs`,
  [recall-width.md](../.agents/knowledge/testing/recall-width.md)).
- [x] The search of a segment with groups and removed records in a
  build that checks its sums (2026-12-31): it ended where a group lay
  outside a run of the records left (`tests/store_reader.rs`).
- [x] The checks of a search by `recall` (2026-12-31): each run of
  `make bench-recall` in a directory of its own
  (`tests/bench_runs.rs`), its rule compared with the engine by the
  groups read and the records found for every share, and the same
  rounds on any number of threads (`tests/search_threads.rs`).
- [x] A search by `recall` in steps (2026-12-31): with `cosine` or
  `dot`, in any number of segments, the groups that may hold a record
  are read the most promising first, and the search ends after two
  steps that find nothing (`docs/format.md`, `tests/search_groups.rs`,
  [recall-width.md](../.agents/knowledge/testing/recall-width.md)).
- [x] The groups of a segment ranked by all the threads (2026-12-31):
  in an index of ten million records a search by `recall` 0.95 for a
  query like the records takes 2.93 ms where it took 3.94, and reads
  the same (`src/search/groups.rs`,
  [recall-width.md](../.agents/knowledge/testing/recall-width.md)).
- [x] A search by `recall` measured with passages, and in two to
  sixteen segments (2026-12-31): 0.9962 found for 0.95 in one segment
  and 0.9798 in 16
  ([recall-width.md](../.agents/knowledge/testing/recall-width.md)).
- [x] The loops of the scores (2026-12-31): each over whole runs of 16
  elements is a function of its own, which the compiler does not take
  apart. The exact search of ten million records takes 180.95 ms where
  it took 301.94, on any processor and with the same bits
  (`tests/search_sums.rs`,
  [reading-integers.md](../.agents/knowledge/testing/reading-integers.md)).
- [x] The loops of the scores with AVX2 where the processor has it
  (2026-12-31), chosen as the program runs and with the same bits as
  without it: the exact search of a million records with one thread
  takes 69.91 ms where it took 115.96, and a processor without AVX2
  runs the other version (`tests/search_sums.rs`,
  [reading-integers.md](../.agents/knowledge/testing/reading-integers.md)).
- [x] A processor without the instructions of the engine of the models
  (2026-12-31): a command that needs a model says which are missing and
  ends with 7, where the system ended it; how an executable for such a
  processor is built (`docs/install.md`, `tools/old-cpu-check.sh`).
- [x] A search by `recall` measured in 16 segments at ten million
  records, with `dot` and `l2`, with queries of another domain and with
  a second model (2026-12-31): in one segment the present rule finds
  what 0.4.1 found or more, and in 16 a recall of 0.99 finds less for
  passages. `NORMS=S` gives the records of `make bench-recall` lengths
  (`benches/recall.rs`,
  [recall-width.md](../.agents/knowledge/testing/recall-width.md)).
- [x] What many readers, `build` and little memory do to a search
  (2026-12-31): eight readers of a process take all the processor gives,
  `build` of a million passages takes less than half the time it took,
  and an index of 39 GB is searched by `recall` 0.95 in 8 GB of memory
  ([readers.md](../.agents/knowledge/testing/readers.md),
  [reading-integers.md](../.agents/knowledge/testing/reading-integers.md)).
- [x] A search by `recall` of 0.99 or more reads every group that may
  hold a record (2026-12-31): in 16 segments it finds 0.9953 at ten
  million records where it found 0.9533, and takes 107.08 ms where it
  took 57.21; below 0.99 nothing changed (`docs/format.md`,
  `tests/search_groups.rs`,
  [recall-width.md](../.agents/knowledge/testing/recall-width.md)).
- [x] A search by `recall` with `l2` finds what is asked for, and 16
  segments find 0.95 for passages (2026-12-31): `l2` has the widths and
  the steps of `cosine` and `dot` and finds 0.990 for 0.95 at a million
  records where it found 0.792, and a step has more groups the smaller
  they are, so that one that finds nothing ends the search
  (`docs/format.md`, `tests/search_groups.rs`,
  [recall-width.md](../.agents/knowledge/testing/recall-width.md)).
- [x] A search by `recall` with `dot` where the lengths of the records
  differ (2026-12-31): for 0.95 at a million records it takes 0.65 ms
  where it took 10.65, and in 16 segments 5.15 where it took 17.97, and
  finds 0.954 or more (`docs/format.md`, `tests/search_groups.rs`,
  [recall-width.md](../.agents/knowledge/testing/recall-width.md)).
- [x] Two to sixteen segments at ten million records, queries that arrive
  at a rate, an exact search in place of the last steps, and the engine
  of the models without AVX, measured (2026-12-31): four segments find
  the least, eight to sixteen searches at once keep the longest waits
  from growing, the exact search gains 2 ms at the most and is not made,
  and the engine without AVX takes ten times as long
  ([recall-width.md](../.agents/knowledge/testing/recall-width.md),
  [readers.md](../.agents/knowledge/testing/readers.md)).
- [x] A search by `recall` at ten million records finds what is asked
  for (2027-01-01): the share it measures has a least value, and it
  reads six groups of a segment first. For 0.95 and a query unlike the
  records it finds 0.9935 in one segment where it found 0.9295, 0.9660
  in four where it found 0.8215 and 0.9725 in 16 where it found 0.8810,
  and between two centres 1.0000 where it found 0.7400
  (`docs/format.md`, `tests/search_groups.rs`,
  [recall-width.md](../.agents/knowledge/testing/recall-width.md)).
- [x] An exact search with `l2` of an index with groups and integers
  finds the nearest at every distance (2027-01-01): since 0.3.0 the
  groups read last were bounded by the square of a distance where the
  integers bound the distance, and with distances below 1 a nearest
  record could be left out. A search without the integers, by `cosine`
  or by `dot`, and an index without groups were right
  (`docs/format.md`, `tests/search_groups.rs`).
- [x] `make bench-recall` holds a search to answers that no part of it
  made (2027-01-01): they are of the vectors without the integers, some
  of them are held to every record scored by hand, and the groups of
  each round are compared in their order. A setting that says nothing is
  refused before a file is written, runs that start together make the
  files they share once, `NORMS` changes the lengths and nothing else,
  the searches are timed in both orders, and each line of the results
  has the records found and wanted (`benches/recall.rs`,
  `benches/common/mod.rs`, `tests/bench_runs.rs`).
- [x] `make bench` and `make bench-recall` refuse and report alike
  (2027-01-01): the shape of the records is read by one function, which
  knows the most dimensions and segments of a file; an exact search is
  held to the order; a number of threads is timed with and without the
  start of them; the command is waited for and not asked; a share that
  is given twice is refused; a multiplier of any size reads every
  record; and what the table of a segment says is beside what the rule
  begins with (`benches/`, `tests/bench_runs.rs`).
- [x] The figures of `docs/performance.md` on the machine that is no
  virtual one are those of 0.5.0, with ten million records beside the
  other sizes (2027-01-01): `make bench` of each size, of `l2` and
  `dot`, of 4, 64 and 256 segments and with the files on a disk, and
  `make originals`, at the revision `b68dc99`
  ([bench-0.5.0.md](../.agents/knowledge/testing/bench-0.5.0.md)).
