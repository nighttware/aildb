---
title: The index of a directory
last-verified: 2027-01-01
sources: docs/index.md, src/index/, examples/pdfs.rs, tests/cli_index.rs, tests/kill_index.rs, tests/index_stop.rs, tests/index_pdf.rs, tests/index_rewritten.rs, tests/index_parts.rs, tests/index_upgrade.rs, tests/index_original.rs, tests/index_original_ended.rs, src/cli/original.rs, tests/cli_original.rs, tests/cli_restore.rs, tests/cli_repository.rs, tests/index_repository_race.rs, tests/index_restore_race.rs, tests/index_repository_readers.rs
status: current
---

# The index of a directory

What was chosen for step 6 on 2026-12-06. It waits for review.

- **One file, `.aildb`, and no directory.** The configuration and
  the manifest are sections of the root, written in the root that
  gives the index the records they describe: the three cannot
  disagree, and the file copied elsewhere is the whole index. The
  lock file beside it is of every index. Rejected: a directory with
  a configuration file, a manifest and kept vectors, each of which
  needs its own rules for a run that is killed.
- **No kept vectors.** A file that did not change keeps its records
  in the segments that have them; what a cache of vectors would save
  is the embedding of a chunk that moved from one file to another,
  which is rare.
- **The manifest does not say where a record is.** The records of a
  file are those whose field `path` is its path, found by reading
  the records of the segments when a file changed or went away. A
  manifest of offsets would be wrong after `compact` and after a
  segment is put in groups, which change the order of the records.
- **A batch of about 1024 chunks is a segment and a publication.**
  A run that is ended keeps what it published, and the manifest of
  each root lists the files done so far. The old records of a file
  leave the index in the root that gives it the new ones.
- **A file is known by its length, its time and its SHA-256.** One
  written at or after the start of the run before is read again,
  since a change can hide within the grain of the clock.
- **What makes the index anew:** the bytes of the model, the prefix
  of a document, the limits of a chunk, `--store`. Where the model
  file is, the prefix of a query, groups and integers are not of the
  records that exist.
- **The model by the SHA-256 of its file**, and the hash is not made
  again while the file has the length and the time the index knows:
  a hash of a model for every search would cost more than the
  search.
- **Groups for a segment of 1024 records or more**, on in a new
  index, as many as the index it joins asks for since 2026-12-09
  ([the search](search.md)). A batch is 1024 chunks, so such a
  segment is of one file of that many chunks or more, and most
  segments of a run have no groups and are read whole; integers of 8 bits off, since they make the file a quarter
  longer.
- **A search by text refreshes the index first**, and searches what
  is published if another run holds the lock; `--stale` skips the
  refresh.
- **The measure is `cosine`**, and the vectors of the engine are
  normalized by the run.
- **The data are not compressed** (2026-12-07). They are a tenth of
  the index of the corpus `ail`, 2.0 of 20.8 million bytes, and
  compressed whole by `xz -9` they would be 0.45 million: less than
  a twelfth of the file at the most, and a compression that lets a
  search read one record saves less. Against it stand a second kind
  of data part in the format and a search that decompresses what it
  prints. `make parts` measures it for any index
  (`docs/index.md`). Waits for review.

`requires` of clap is not applied to an option whose required option
conflicts with one that is given, so `--stale` without `--text` is
refused by the command itself.

## The lock of a run (2026-12-10)

- **One lock from before the index is read to the publication.** A
  run that made the index anew dropped its writer, and the lock with
  it, listed and read the directory, and took the lock again for the
  new file: another run could publish between the two and be
  replaced by an index of the earlier configuration, both ending
  with status 0. A run now takes the lock itself, reads the state
  through a reader, and gives the lock to the writer it then needs,
  one that appends or one of a new file (`Held` in
  `src/index/mod.rs`). A directory without an index is locked before
  it is listed too.
- **A test of it runs alone in its process.** A lock is a file, and
  a process that was just started has the files of the one that
  started it until it becomes its program. A run starts git, so in
  a process of several threads the lock that one thread dropped can
  be held a moment longer by the git of another, and a second run
  right after finds it taken. `tests/index_lock.rs` and
  `tests/index_engine.rs` run their tests one at a time for it. A
  program that runs two indexes on two threads can meet the same
  moment, and gets the status of a lock that is held.

## A file that is there and is not listed (2026-12-10)

- **Only a file that is seen to be gone takes its records out.** A
  run took every path of the index that its listing had not for a
  file that went away, and a listing fails in parts: a file that
  cannot be read, a name that cannot be looked at, and, in a work
  tree of git, a directory that git cannot open, whose files it does
  not track it leaves out with a warning and status 0. Each is now
  an error of status 4 before anything is published, also when the
  index is made anew.
- **Two checks for the list of git.** The warning `could not open
  directory`, read with `LC_ALL=C`, ends the listing; and of every
  path that the index has and the list has not, the file is looked
  at and each directory on the way to it is listed
  (`tree::left_out`), which holds if a git says it in other words.
  The second alone does not see a file that was never in the index.
  Rejected: to take any line that git writes for an error, since a
  warning of its configuration would end every run. Waits for
  review.

## PDF files (2026-12-06)

- **The crate `pdf-extract`**, which gives the text of each page.
  It ends its thread for some files it cannot read; the call is
  wrapped (`quietly` in `src/index/chunk.rs`) so that such a file
  gives no record, and the hook that writes a line for a thread that
  ended so is taken away for the length of the call, since a command
  writes one line of an error and no other. It is put back after it;
  a thread that ended at the same moment elsewhere in the process
  would say nothing.
- **A page is a chunk, and its number is both lines of the record**,
  as in aildb in AIL, so a search filters and prints pages with the
  fields it has.
- **A file is a PDF file by its name and its first bytes both**: a
  text file named `.pdf` is cut as text.
- **Up to 64 MiB**, since such a file has pictures where another has
  text; a text file stays at 1 MiB. Both limits are gone since
  2026-12-13, see below.
- **The reader stays the crate** (2026-12-09). `make pdfs` gave 546
  PDF files of the development machine to it and to `pdftotext`
  (`docs/index.md`). The files that give no chunk though they are
  read, 57, have no text for the other reader either: they are
  pictures, and only a reader of the letters of a picture would take
  them, which is a model and not a reader of PDF. Of the 75 that are
  not read the other reader takes a text of 17, and all but 2,009
  characters of it are three files on which the crate panics (an
  index out of bounds, an `unwrap`). Rejected: `pdftotext` as a
  second reader, since it is a program to install where the
  executable is to need none, and a library of C++ under the GPL to
  link otherwise. Those three faults are to be mended in the crate.
  Waits for review.
- **A format is a reader behind one trait** (2026-12-15).
  `FileExtractor` of `src/index/extract.rs` says of a format what
  names its files, what their bytes begin with, whether a file is
  read whole and what its bytes give; the readers are a list in
  the order they are asked, and the reader of a text is the one of
  every file that none of them is chosen for, and of a file that
  the chosen one cannot read at all. The run of `src/index/mod.rs`
  names no format but for the rules of older manifests, which are
  of PDF files. The text and the PDF file give what they gave: the
  readers call `chunk::cut` and `chunk::pdf`, which stay public for
  the programs that call them. Rejected: an enumeration of formats
  matched in the run, which every new format would add a branch to
  in each place that asks for one. Waits for review.
- **A format is the name and the bytes both, and a package is
  what its parts say** (2026-12-15). As for a PDF file since the
  beginning, a picture is one of PNG or of JPEG if its name ends so
  and its bytes begin so, and anything else is read as a text is.
  A file named `.xlsx` or `.docx` that begins as a ZIP package is a
  workbook if it has `xl/workbook.xml` and a document if it has
  `word/document.xml`, whichever of the two names it has: a file
  that was renamed is still what it is, and a ZIP package of another
  kind under one of those names is none. The trait has `holds` for
  it, which is given the whole bytes, since the first 8 say only
  that it is a package. Rejected: the format by the bytes alone,
  which would take a picture or a package that a repository keeps
  under another name for a reason; and by the name alone, which is
  what a text named `.pdf` showed to be wrong. The crate `zip` is
  the one `calamine` asks for, in the same version, with the
  feature for deflate by `zlib-rs`, which is Rust alone. Waits for
  review.
- **A reason names the format that the name of the file says**
  (2026-12-15). The readers of a workbook and of a document both
  name `.xlsx` and `.docx`, and the one of a workbook is asked
  first: the two reasons that are given before the parts of a
  package are looked at took their format from that reader, so a
  file named `.docx` that was nothing, or too long, was said as
  `xlsx`. A file that has the name alone is now said with the
  format that the end of its name says (`extract::unlike`), and one
  that begins as a package and has more bytes than are read as a
  package of Word or of Excel (`extract::over`), since it is not
  opened and may be either under either name. The order of the
  readers and what each names are as they were. Rejected: to say a
  long package by the end of its name too, which says a document
  of what may be a workbook that was renamed; and readers that
  each name one end, with which a package under the other name
  would be read as a text. Waits for review.
- **A workbook is rows under their headings** (2026-12-15). The
  crate `calamine` 0.40 reads a workbook, and it is asked for the
  cells one by one (`worksheet_cells_reader`) and not for the range
  of a sheet, which is a rectangle of every cell between the first
  and the last: a sheet with one cell far away would be a hundred
  million of them before the crate refuses. A chunk is rows of one
  sheet, a line each with ` | ` between the cells, under the name
  of the sheet and its first row, which is taken for the headings
  and repeated in every chunk, so that a row far down is embedded
  with what its columns are. The record keeps what a text has
  (`path`, `start`, `end`, `language`) and adds `sheet` and
  `cells`; `start` and `end` are rows, so a filter by them works
  as it does for lines, and the name is `PATH:SHEET!CELLS`. The
  place of a chunk is beside it in what a reader gives (`Place`),
  and `Chunk` is as it was for the programs that make one.
  Rejected: a line of `heading: value` pairs for each row, which
  repeats the headings in every row and leaves a third of a chunk
  for the cells; the headings of a table found by the tables that
  the workbook names, which few workbooks have. The date of a cell
  is written without the crate `chrono`, from the numbers that
  `calamine` gives. Waits for review.
- **A cell far from the one before it is named by its column**
  (2026-12-15). A row was written with ` | ` for every empty cell
  up to its last, so that a cell is under its heading: a sheet of
  the cells `A1` and `XFD2` was a line of three bytes of nothing
  for each of 16383 columns before one word, cut into chunks
  without a cell, each embedded and each a record that a search
  may give. A cell after more than
  8 empty ones (`xlsx::GAP`) is written as `XFD: Orange` and the
  empty ones are left out; up to 8, which are 24 bytes, the line
  is as it was, so the tables that people write, with a column or
  two left empty, keep their cells under the headings. The range
  of the record is that of the cells in the sheet, as before.
  Rejected: to leave out the pieces of a line that have no cell
  where the lines are cut (`chunk::under`), which keeps the bytes
  of nothing in the pieces that do have one; and to name every
  cell by its column, which is the line of pairs that was rejected
  above. The number 8 was chosen and not measured. Waits for
  review.
- **A document of Word is blocks under their heading**
  (2026-12-15). `word/document.xml` is read with `quick-xml` 0.42
  as events, with no model of the document: a paragraph is the text
  of its `w:t`, a heading is a paragraph whose style
  `word/styles.xml` names `heading N` or `Title` (the name of a
  style is in English in the file whatever the language of Word,
  where its identifier is `Ttulo1` in Portuguese) or that has a
  level of the outline, and a table is rows of cells. A chunk
  begins with the nearest heading, as a chunk of a sheet begins
  with its headings, since a paragraph of a section says little of
  what it is about by itself; a table is cut apart from the
  paragraphs, so that its record says its number and its rows and
  a window can draw them. `chunk::under` cuts both, and the rows of
  a sheet. In that version of the crate a name and the value of an
  attribute are texts and a reference as `&amp;` is an event of
  its own (`GeneralRef`), which the reader resolves for the five of
  XML and for a character by its number. Rejected: a crate that
  reads documents of Word into a model, which is more code than
  the three elements that are asked of it; the path of the headings
  above a block, which is long for what a chunk begins with. The
  headers, the footers and the notes are other parts and are not
  read. Waits for review.
- **A cell of a table that was deleted is none of its row**
  (2026-12-15). Word keeps the text of a cell that was deleted
  while the changes are kept as that of any other, and says the
  deletion in the properties of the cell (`w:cellDel`), apart from
  that of a row (`w:del` in `w:trPr`): a column that was deleted is
  that mark in one cell of every row. The reader keeps it for the
  cell that is open in each table that is open and leaves the cell
  out of its row before the table is a block, so no heading and no
  chunk has it; the cells after it move under the headings that are
  left, as they do in Word when the change is accepted. A row that
  is left with no cell is no row, as one that was deleted is, so
  the rows after it are numbered as they will be. Rejected: an
  empty text in the place of the cell, which keeps the heading of
  a column that is gone above nothing. A cell that was inserted or
  merged while the changes are kept (`w:cellIns`, `w:cellMerge`) is
  read as any other. Waits for review.
- **A table within a paragraph is read apart from it**
  (2026-12-15). A text box is within a run of a paragraph and may
  have a table (`w:txbxContent`). The text of every run went to the
  one text of the outermost paragraph while a paragraph was open,
  so the words of a cell of such a table were in the paragraph
  before the cell ended, and a cell or a row that was deleted while
  the changes are kept left its words there: a search found them.
  Where a table begins within a paragraph, the paragraph waits with
  its text, its depth and whether it is a heading, and the table is
  read as one of the body is, its paragraphs counted from none;
  where it ends, the cells that are left are joined to the text of
  the paragraph, with a blank between two and before and after
  them, and the paragraph goes on. So the style of a paragraph of a
  cell says nothing of the paragraph the box is in. The table is no
  block of its own and the paragraph has its cells as words, not as
  rows with ` | `: a box is of its paragraph, as before. Rejected:
  to take the words of a cell out of the text of the paragraph where
  the cell is found deleted, which needs the place of each cell in
  that text; and a block of its own for the table of a box, which
  would cut the paragraph in two. Waits for review.
- **A heading is a style of one of ten names** (2026-12-15). The
  name of a style was taken for that of a heading if it began with
  `heading `, so `Heading Notes` and the `heading 1 Char` of the
  characters of a heading were headings, and a note under a heading
  took its place above what followed. The name is now compared
  whole, in either case, with `heading 1` to `heading 9` and
  `Title`. The identifier of a style was asked wherever the part of
  the styles named no heading, also where it named the style
  otherwise; it is asked only in a package that has no such part,
  where nothing else says what a style is, and there as before: one
  that begins with `Heading` or is `Title`. A part that is there
  and cannot be read is as one that names no heading. A level of
  the outline makes a heading as before, whatever the style.
  Rejected: the identifiers `Heading1` to `Heading9` alone in a
  package without the part, which no document was seen to need.
  Waits for review.
- **The words of a paragraph of Word are those of the document**
  (2026-12-15). The text of a paragraph is that of its `w:t`, one
  after another with nothing between, since a word may be in
  several runs. Two things made other words of it: a hyphen at
  which no line is broken is an element of its own
  (`w:noBreakHyphen`) and was left out, so `AC-245` was `AC245`;
  and a paragraph within a paragraph, as one of a text box, had a
  blank before it and none after it, so its last word and the word
  of the next run were one. The hyphen is written as `-`, the
  character that a search for the word is typed with, and not as
  U+2011; a blank is put where a paragraph within another ends. A
  hyphen at which a line may be broken (`w:softHyphen`) stays out,
  since it is drawn only where a line is broken. So that the hyphen
  of a run that was deleted is not read, what is within `w:del`
  that has something in it is not read at all; before, only its
  text was not, by its name `w:delText`. A text that was moved
  while the changes are kept is in `w:t` at the place it was moved
  from too (`w:moveFrom`), and is read at both: that is as it was,
  and is not done. Waits for review.
- **A heading that is not repeated is said once** (2026-12-15). A
  heading of more than half of the bytes of a chunk is left out of
  what the chunks under it begin with, so that the chunks have room
  for what is under it; it was then in no chunk at all, while the
  record of the first chunk had its block in its range and its text
  in the field `heading`, which no model is given: with `--bytes 64`
  a search for a word of the heading found nothing. `docx::cut`
  asks `chunk::repeats` whether a heading is repeated, and one that
  is not is the first line of the paragraphs under it, or a chunk
  alone before a table that follows it, since the lines of a table
  are its rows and have their numbers. Rejected: to repeat a long
  heading cut short, which is a rule for what a heading means; and
  the heading as a line of the first chunk of a table, which would
  make its first row another than the first of the table. The name
  of a sheet of a workbook that is as long is still in no chunk
  (`xlsx::cut`): it has at most 31 characters, so it is left out
  only where `--bytes` is very small. Waits for review.
- **A heading that is not repeated takes no room of the headings
  of the columns** (2026-12-15). `chunk::under` repeats the first
  row of a table where the name and that row are together, with
  their line feeds, at most half of the bytes of a chunk, and it counted the name also where
  the name was too long to be on any line: under a heading of 42
  bytes, with `--bytes 64 --lines 1`, the chunks of a table were
  `Baixa | 7` without `Hotel | Nights`, and a search for a heading
  of a column found the first row alone. `docx::cut` gives `under`
  nothing in the place of a heading that is not repeated
  (`docx::begun`), above a table and above paragraphs, so the
  chunks of a table are those of a table under no heading; the
  place of a chunk says the whole heading as before. Rejected: the
  same in `chunk::under` itself, for every caller: `docs/index.md`
  says of a sheet that it begins with nothing where its name alone
  would be more than half of a chunk, the name of a sheet has at most 31
  characters, and the chunks of a workbook would be other than they
  are; a sheet with such a name at a very small `--bytes` has
  chunks without the headings of its columns still. Waits for
  review.
- **The manifest names its readers, each with a number**
  (2026-12-15). Until the rules 2 a change of how a file is read
  was a new number of the rules, with a branch in the run that knew
  which files that number made stale. The rules 3 keep
  `"readers"`, the format of each reader with its number
  (`FileExtractor::version`): a run compares them with its own and
  reads again the files that a new or changed reader names, by the
  set `stale` that the rules 0 brought. So a format that gets a
  reader, as the pictures will, and a reader that is mended need no
  new number and no code in the run. An index of older rules is
  taken to name the reader of PDF files as it is, since its files
  are read again by the older rules where they need it. Rejected:
  to read again every file that has no chunk, which reads every
  binary file of a repository at each such change; and the number
  of a reader kept with each file, which a manifest of 0.3.0 has no
  place for. Waits for review.
- **The readers of pictures have the number 2, and every picture
  of an older index is embedded once** (2026-12-16). The number of
  a reader said how a file is cut into chunks. The engine now makes
  a picture smaller that the model would make more tokens than the
  index asks for, and reads its points with stb_image itself
  (`embedding.md`), so the same bytes may have another vector, and
  a picture that was skipped may be read, or the other way. An
  index that a build of before made kept the vector of before for
  a picture whose file did not change, while a file of the same
  bytes that was new got the other: with the model
  Qwen3-VL-Embedding-2B a picture of 24000 by 32 points had the
  score 0.310062 for a query and its copy 0.33345157. No number of
  the rules and no key of the manifest is new: the readers `png`
  and `jpeg` are 2, the number says since then what is done with
  the chunks of a reader too, and the run names stale every file
  that the two formats name, as for any reader of a greater
  number. Every picture is embedded again, not only those the rule
  changed: which those are is the number of tokens that the model
  makes of each, which costs the points of every picture and the
  model loaded to know, and the rule of the sides that holds for
  one model (`embedding.md`) is not one to keep in a run; a picture
  that was skipped, for memory or for a program of the machine, is
  to be tried again as well. Only builds of the version 0.4.0
  before this day wrote such an index: one of 0.3.2 names no
  reader of pictures, and its pictures are read for that already.
  Rejected: a number of the rule in the configuration, which is a
  version of it that older builds refuse, for what one run mends.
  `tests/index_upgrade.rs` writes the index of before with another
  vector for a picture. Waits for review.
- **A file that waits for its batch in a run of newer rules is
  said to be read again** (2026-12-16). The first batch of a run
  publishes the list with the rules and readers of now for every
  file. A file whose bytes were others than the index had was
  compared with nothing of before, went to its batch, and when
  the run ended before that batch, by an engine that failed or a
  process that was ended, and the file was written back, its sum
  said that nothing changed: the records of the reader of before
  stayed, as a text cut at a blank line after a few words. Every
  file that the index knows and that waits for a batch in such a
  run is in the list of the files to read again until its batch
  is published. A run of the same rules and readers does not do
  it, since the records of a file that is as the index has it are
  then of this reader. Rejected: to compare the two cuts of the
  bytes that the file has now, which says nothing of the records.
  Waits for review.
- **The reader of texts has the number 4** (2026-12-16). The list
  of the files to read again keeps a file that waits for its batch
  only since the decision above. A run of a revision before it,
  whose reader of texts had the number 3 already, published the
  list as of that number with its first batch, and when it ended
  before the batch of a text that was then written back, the index
  has the number 3, the text as the number 2 cut it and nothing
  that says so: the two cuts were compared only for a number below
  3. No release has that number, only revisions of the branch that
  the desktop named. With the number 4 the texts of an index of
  the number 3 are read for the two cuts as those of an older one
  are, once, and one whose cuts differ is embedded again. Such an
  index does not say by which cut the records of a text are, so
  the texts it has cut as they are cut now are embedded once more
  too if their cuts differ; one whose cuts are the same is not.
  Rejected: to say in the documents that an index of those
  revisions is made anew, which leaves a wrong passage in an index
  with no word of it; to compare the number of the records of a
  file with the chunks of each cut, which two cuts of the same
  number of chunks defeat. `tests/index_upgrade.rs` writes such an
  index. Waits for review.
- **The reader of JPEG has the number 4** (2026-12-16). The walk
  of `embed::check` took a file that ends in its frame for one the
  reader refuses, and the reader reads a byte after the last one
  as 0: without the last byte of its frame alone such a file gave
  the points of no scan, and a vector. The walk says it now, and
  a file that ends in the head of its first scan, and an index of
  the number 3 has its files of JPEG tried again once, for the
  reason of the number 3 below. Waits for review.
- **The reader of JPEG has the number 3** (2026-12-16). Since the
  same day the engine makes no points of a file of JPEG that has a
  segment which cannot be read before its first scan, or no scan
  (`embedding.md`); before, stb_image gave points of such a file
  when the segment was after the frame, and a vector was made of
  them. An index that a build of the number 2 made has the record
  of such a file, and the file is as the index has it, so no run
  read it again. With the number 3 every file that the format
  names in such an index is read and every picture of JPEG
  embedded again, once; the file that is none has no record and
  is said among `skipped`. The reader of PNG stays 2: nothing of
  what is made of a file of PNG changed. Only the files that the
  walk refuses could be tried again, which costs no model; that
  is not done, since the number of a reader is what a run has to
  know of an older index, and the builds of the number 2 are
  those of one day of a version that is not released.
  `tests/index_upgrade.rs` writes the index of the number 2 with
  the record of such a file.
- **The original of a file is copied from the file, and only if it
  is what was read** (2026-12-15). The bytes are read once more
  from the directory when the records of the file are written, in
  pieces, summed by SHA-256 as they go into the index: the run holds
  the chunks of the files it is to embed and would hold their bytes
  twice otherwise, a PDF file or a workbook many times. If the sum
  or the length is another, what was written is taken back and the
  file has no original until the next run, which finds it changed:
  an original of other bytes than the records were made of is worse
  than none. Only a file with a record has one; any file as an
  attachment is after 0.4.0 (`docs/TODO.md`). `--store off` keeps
  neither data nor originals, one choice for "no byte of a file in
  the index". A run compacts when more than half of the file is
  originals it names no longer: where originals are most of a file,
  as with pictures and documents, that is when the dead are more
  than the living, as for records; for texts the rule of the records
  comes first. Waits for review.
- **A run sets the originals of the root beside its list of the
  files** (2026-12-15). A run of aildb 0.3.2 on an index that has
  originals takes the records of a file that went away, or that
  gives no chunk now, writes the list without it, or with no chunk
  of it, and keeps the section of the attachments as it found it.
  The next run of this version saw no such file: what went away is
  what the list has and the directory has not, and a file without a
  chunk is not asked whether its original is there. The root named
  the bytes still, and a compaction copied them. So a run that
  appends takes, before it reads a file, every attachment whose
  path the list has not, or has with no chunk, and leaves it out of
  its first root; with one such it publishes also when it has
  nothing else to write. It is done whatever the rules of the list,
  since it costs a look at two maps and no version of the list has
  an original for such a path. Rejected: to do it in `compact`,
  which knows the sections of an index of a directory no more than
  those of another, and would leave the bytes named until then; and
  to count them in `removed`, which is the files that went away
  since the list was written. Waits for review.
- **After a run of an older aildb the first root names only the
  originals that were kept again** (2026-12-16). Such a run leaves
  the original of a file that it found changed as it was, so this
  version keeps every original again, a root after each 256 MiB.
  The first of those roots has the list with the rules of this
  version, by which the next run knows that the originals are its
  own and asks of each only its length: a run that was ended after
  that root left the originals it had not come to as the older run
  left them, and one of other bytes that were as many was never
  kept again, while `original` refused it by its sum. So a run that
  finds the list of older rules takes every original out of its
  first root, and `keep` puts each back with the bytes that were
  read. It fits the originals of paths without a record, which
  leave with the same root whatever the rules. It costs no byte
  more, since each original was written again already, and a run
  that is ended leaves files without an original until the next
  one, where they had one that might be of other bytes. Rejected:
  the paths that are still to be kept written beside the list,
  which is a new member of the manifest and a set to keep true at
  every publication for what the absence of an original says
  already; and the sum of every original compared at each run,
  which reads every original of an index each time. A run that is
  told to end while it keeps originals again says `stopped` now,
  also when it had published all it kept. The test has the run
  publish after each original by the point `originals-held` of
  `hook::fails`, since files of 256 MiB are no test. Waits for
  review.
- **The file an original is written to is not the index, by the
  file and not by its path** (2026-12-16). `aildb original` maps the
  index and writes bytes of the mapping, so a file that is the index
  would be cut to nothing as it is opened and read as it is written.
  It compared the two paths made canonical, which are one for a
  symbolic link and two for a hard link: with a hard link as the
  file to write the index was left with no byte. It asks now whether
  the two are one file, by the device and the number of the file on
  Unix and by the volume and the index of the file on Windows, which
  the crate `same-file` knows (the Unlicense or MIT, no notice
  asked; `Cargo.lock` had it already for another crate). Only a
  regular file is asked, so a pipe that is named as the file to
  write is not opened to be looked at. Rejected: the numbers read
  with `std` on Unix alone, which leaves Windows with the paths.
  Waits for review.
- **A comparison that fails is an error, and not two files**
  (2026-12-16). The crate opens the two files to compare them, and
  the command took an error of it for the answer that they are two:
  a process that could open one file and no second, as with a limit
  of four open files and the three it starts with, was let write,
  had the file open again once the first was closed, and renamed
  the original over its own index with the status 0. The error is
  returned now, as an error of I/O (the status 4, `cannot tell
  whether OUTPUT is the index`), and nothing is written. A path that
  names no file is not the index and is written as before; any
  other error of the question of what is there is returned too.
  `tests/cli_original.rs` runs the command with a limit of five
  open files, which is refused as the index is, and of four, and
  compares the index byte for byte and has `check` read it after
  each. Rejected: to go on when the comparison fails and the paths
  made canonical differ, which is the answer that a hard link got
  wrong. Waits for review.
- **An original is written beside the file and takes its name
  when it is whole** (2026-12-16). `aildb original` wrote into the
  file it was given, which cut what was there before the first
  byte: a write that failed, as on a full disk, left a part of the
  original in the place of the file of before. The bytes go now to
  a new file of the same directory, made under a name that no file
  has, which is synced and renamed over the file, and removed if a
  byte is not written. The directory is that of the file because a
  rename is one step only within a volume. A symbolic link is
  followed, and what is no regular file is written where it is: a
  rename would put a file in the place of `/dev/null` or of a pipe.
  The price is that the directory must take a new file, where a
  file that could be written in a directory that could not was
  enough before. Rejected: to write in place where the directory
  refuses a new file, which gives the old loss back without a word;
  and a stop point for the write that fails, since the limit of the
  length of a file, set for the child of a test alone, has the
  system refuse it. Waits for review.
- **A link to a file that is not there is written as a new file
  is** (2026-12-16). `aildb original` wrote through a symbolic link
  whose file was not there, for the system to make the file: a
  write that failed left the first bytes of the original where the
  link names it, a file that looks like one that was written. The
  command reads now what the link says, from the directory of the
  link when it is no path from the root and through every link
  that it names in turn, and writes the new file beside that path
  and renames it there. The system is not asked for the path, since
  it makes a path canonical only when a file is at its end. A link
  that leads nowhere, in a directory that is not there or in a
  loop, and any error of the question of what is at the path but
  that nothing is, end the command with 4, and the link and what it
  names are as they were. Rejected: to remove the file that a write
  through the link left, which removes a file that another process
  made there meanwhile. Waits for review.
- **A file is made behind as many links as the system follows**
  (2026-12-16). The command followed 40 links and then refused
  without a look at the path that the last of them names, so a file
  that is not there behind exactly 40 links was refused, which Linux
  itself makes when it is opened through them; behind 39 it was
  made and behind 41 the system refuses before the command counts.
  The path that is reached is looked at now after every link, the
  last too: a file behind 40 links is made, and a link there is one
  too many. The bound is of the command where a system follows
  more; one that follows fewer, as macOS, refuses a shorter chain
  itself when the command asks what the link names, and the command
  ends with 4. `tests/cli_original.rs` has chains of 39, 40 and 41
  links on Linux, each beside what the system does of a file that
  is made through the same chain. Waits for review.
- **A line that is not printed is said of a file that is written**
  (2026-12-16). `aildb original` prints its line when the file has
  its name, so a command whose output takes no byte ends with 4
  after the file of before is gone, and `docs/usage.md` promised
  that file to every command that fails. The page promises it now
  to a command that fails before the rename, and the error of the
  line says that the file is written (`OUTPUT is written, and the
  line that says so cannot be printed`), where it was `cannot write
  the output`, three words from the `cannot write OUTPUT` of a file
  that is not written. The command flushes its output itself, so
  that an error of a line that was held has those words too.
  Rejected: to print the line before the rename, which says of a
  file that it is written when a rename may still fail; and another
  status for it, since the statuses are those of every command and
  4 is what an output that cannot be written ends each with. Waits
  for review.
- **What a reader cannot read is said, and a run goes on**
  (2026-12-15). A reader gives its chunks or a line that says why
  not, and the run keeps the path and the line beside the manifest
  (`"skipped"`), as it keeps the pages of a PDF file that were not
  read: a person sees which files of a directory are not in its
  index, also after a run that read none. Only a file that has the
  name of a format is said; one that is no text and no format is
  passed over as it was, since a repository has many. The limits:
  256 MiB for a workbook or a document and 64 MiB for a picture,
  by the length of the file and before it is read; 1 GiB for the
  parts of a package when they are expanded; 2^28 points for a
  picture. The parts are expanded once more than the reader needs,
  into nothing, and counted: the crate `zip` reads what a part
  holds and not what the package says its length is, and the
  workbook reader keeps the texts of a workbook in memory, so the
  sum is known before it is given a package. The size of a picture
  is read from its head by code of this package, 150 lines, and not
  by a crate that draws pictures: nothing in the engine draws one
  yet, and the library that will (`mtmd`) is given only what passed
  here. A frame of JPEG that is not baseline or progressive, and
  samples of other than 8 bits, are refused because that library
  does not read them. Rejected: a limit that an option sets, which
  is one more thing to keep with an index, until someone has a file
  the limits refuse. Waits for review.
- **An index of older rules has its PDF files without a record
  read again** (2026-12-15). A manifest of the rules below 3 says
  of no file why the index has no record of it, and a PDF file that
  aildb 0.3.2 could not read is there with a sum and no chunk, as
  one whose pages have no text is: a run that took it for unchanged
  never said it, where an index that is made now does. The run that
  finds such a manifest puts every file named as a PDF file that
  has no chunk in `stale`, so it is read once more and the manifest
  then says what a new one says: a reason for a file that cannot be
  read or has the name alone, the pages that were not read, and
  nothing for pages without text. It is done by the step from the
  rules below 3 and not by a greater number of the reader of PDF
  files, which would read and embed again every PDF file of every
  index, those of this version too, for a reader that gives the
  chunks it gave. The files are counted in `changed`, as every file
  of `stale` is, though nothing of them is embedded. Rejected: to
  read them as the PDF files of the rules 1 are, counted in
  `unchanged`, which is a second path that must say the same as the
  first and is not kept by a run that is ended. Waits for review.
- **A file is read page by page** (2026-12-13). The crate gives the
  pages by a loop that a panic at any page ends, so one page lost
  the file: a manual of 409 pages gave nothing. The file is opened
  once (`Document::load_mem`) and each page is asked by itself
  (`output_doc_page`) under `quietly`. Of 511 files none is unread
  any more, and the other reader has 347 characters more, where it
  had 1,326,789. This takes back most of what the choice of
  2026-12-09 gave up, with the same crate. Waits for review.
- **A page whose forms or parents do not end is not read**
  (2026-12-13). To go on after a page that fails reaches pages the
  reader was never given, and it calls itself with no end for a
  form drawn within itself and for a page that is its own parent:
  the stack ends, which is no panic and ends the process. `ends` in
  `src/index/chunk.rs` follows the parents, and takes the content of
  the page apart for the forms that `Do` draws, and the content of
  those, as the reader does: a form with the resources it is drawn
  with that is drawn again within itself, or 32 forms one within
  another, and the page is not read. Rejected: to walk every form
  that the resources name, drawn or not, which was the first cut
  and left out a readable page whose form shared the resources that
  name it; and a process of its own for the reader, which is
  another program to start for every file. The content of a page is
  taken apart twice so. What is not covered is any other way the
  crate may have of not ending. Waits for review.
- **No limit of the length of a file** (2026-12-13). A text of more
  than 1 MiB is read in parts of 64 KiB and cut as they come
  (`chunk::stream`, which gives the chunks `cut` gives: one cutter,
  `Cutter`, is under both). A run reads it twice: once while it
  lists, for the SHA-256 and the number of chunks, which the count
  of what changed and the choice to load the model need before
  anything is embedded, and once at its turn, when 1024 chunks at a
  time are embedded and added as a segment. They are published
  together with the entry of the file in the manifest, so that an
  index never has a part of a file: a run that is ended within it
  drops what it added. A file that is no text is read to the part
  that shows it and has no sum, so a large file of another kind
  costs one part each time its time changes. Rejected: one reading
  that embeds as it goes, since what was added could not be taken
  back if a later part was no text; and parts published as they are
  embedded, which needs the manifest to say how far a file is. A
  PDF file is read whole into memory, as its reader takes it, with
  no limit. Waits for review.
- **What was written of a file is taken back if it is no text any
  more** (2026-12-14). The second reading of a long file may find a
  part that is no text, if the file was written since the first. The
  writer goes back to where it was when the file began
  (`Writer::mark`, `back_to`), and the manifest and the records the
  index had stay, so that an index never has the first part of a
  file. Rejected: to publish what was read with no sum, which was
  the first cut and left an index of half a file; and to take the
  records the index had out, since the file may be a text again at
  the next run and what was there answers until then. Waits for
  review.
- **At most 16384 segments of a file** (2026-12-14), since the
  segments of a file are in one root and a root has 65536: a file of
  more than 16,777,216 chunks has more chunks to a segment
  (`part_chunks`), and a run holds that many of them. Before a file
  is embedded its segments are added to those of the root, and a
  run that has no room says so then. Rejected: to compact in the
  middle of a file, which would publish a part of it. A run of very
  many small files can still fill a root before it compacts, as it
  could before. Waits for review.
- **The manifest names the rules its files were read by**
  (2026-12-14): `rules`, 1 for this version and none for 0.3.0, and
  `stale`, the files still to be read by the rules of this version.
  The two shortcuts of a run, by the length and the time and by the
  sum, say that a file gives what it gave, which does not hold when
  the reader changed: an index of 0.3.0 kept a long text without a
  record and a PDF file with the records of the other reader. A
  list of files and not the number alone, since a run that is ended
  publishes a part, and the rest must still be read at the next.
  Every PDF file of such an index is embedded once more, also where
  its pages give the same text, since the index keeps no text to
  compare when `--store off`. They are a struct of their own,
  `Rules`, read of the bytes of the manifest beside it: `Manifest`
  is public, and a field more would break a program that makes
  one. The keys are added to the object and
  the entries keep their five values, so 0.3.0 reads the manifest;
  a version that changes what a file gives adds a number and says
  which entries it makes stale. Rejected: a number for every file,
  which changes the entry that 0.3.0 reads; another version of the
  manifest, which 0.3.0 refuses. Waits for review.
- **The pages of a PDF file that were not read are kept beside the
  manifest** (2026-12-14): `partial`, a path and the numbers of its
  pages, a third key of `Rules`, and the rules 2. A run of 0.3.1
  said two records and no file passed over of a file of three pages
  whose second it could not read, and nothing told a reader of the
  line that the index had not all of it. They are kept and not only
  said by the run that read the file, since the next run does not
  read a file that did not change, and a search is made long after:
  the line of every run has them, and the result of the MCP tool
  for the files among its results. A page without text is none of
  them: the reader read it, and a page that is a picture is what
  `docs/index.md` already says is not done. An index of the rules 1
  has its PDF files read, and those whose bytes are the ones it has
  keep their records: only the pages are learned, so nothing is
  embedded, where the rules 1 embedded every PDF file of an index
  of 0.3.0 again because their records were others. They are all
  read before the first publication, so no list of files still to
  be looked at is kept. The key is written also when it names no
  file: 0.3.1 writes the number it found and drops the key, and a
  manifest of the rules 2 without it is taken for one of the rules
  1. Rejected: to count such a file in `passed_over`, which says a
  name that gave no record; a count alone, which does not say where
  to look. Waits for review.
- **A run compacts by itself** (2026-12-06) when it leaves more than
  16 segments or more records taken out than kept. The writer is
  dropped first and the compaction takes the lock again, so another
  run can come between; it then finds a whole index, and this run
  leaves the file as it is. The compaction is told whether to make
  groups, by the configuration and the number of records, since no
  segment of a small run has any. The two numbers were a guess. On
  2026-12-07 4, 16, 64 and 256 segments of 100,000 records were
  measured (`docs/performance.md`): an exact search costs little
  more from 4 to 256, a search with `recall` finds least about 16,
  and a compaction costs a build with groups. Nothing asked for
  another number, so 16 stays. Waits for review.
- **The records of a language are not kept together**
  (2026-12-07): an index of one language alone was not searched
  faster than the whole index with the filter.
- **A picture is one record of a model with its projector, and the
  two files are one model** (2026-12-15). The identity of a model in
  the configuration is the SHA-256 of the model file, a `+` and that
  of the projector, in the one field that was there, so everything
  that compares models compares both; the projector's path, length
  and time are beside those of the model, so its file is not read
  again by every run. A configuration with a projector is written as
  the version 2: aildb 0.3 would otherwise open the index, load the
  model alone and embed queries and changed files in another space
  without a word; a model of texts is still written as the version
  1. The projector is of the model and not an option that stays by
  itself: `-m` without `--projector` names a model that has none,
  since the projector of one model is of no use to another. A
  picture is a chunk without a text whose place says its size, so
  the run, the batches, the manifest and the originals treat it as
  any file; it is read from the directory when its turn comes and
  not held from the listing, compared by its SHA-256, so the memory
  of a run is one picture. It counts as 64 chunks of a batch of 1024, a
  guess from the 2 to 9 seconds a picture took on a processor. Its
  record has no `start` and `end`, which would say nothing, and the
  name of its path alone. With a model of texts the pictures are
  counted (`images_skipped`) and not listed: they are not failures,
  and a directory of photographs would make the line of the command
  thousands of paths. The count is made from the manifest, which
  names them (the decision below on the set `pictures`). A file
  the engine cannot make a picture of ended the run, as an engine
  that fails on a text does, until the engine told the two apart
  (the decision below, 2026-12-16). Rejected: a second index or a second
  model for the pictures, which is two files or two spaces. Waits
  for review.
- **A blank line ends no chunk of a text of fewer than 16 words**
  (2026-12-16). With `--lines 6` the two headings a note begins
  with were half of a chunk at the blank line under them, and a
  chunk of their nine words was first for seven of the 24 queries
  of `make eval-files`. Of the two things that were to be tried,
  the least number of words is the one that needs no reading of a
  format: a heading of Markdown is known by its sign, and a text is
  of any language or none; a chunk of a few words goes on with the
  lines under it, which keeps a heading with them whatever marks
  it. A word has a letter or a digit, so a rule of dashes and the
  signs of a heading count for nothing. The limits end such a
  chunk as any other, so no chunk is longer than it could be
  before. With it 19 queries were first where 14 were, and none
  had a worse place; `make eval-pt` had the same 24 of 56 first
  (`docs/evaluation.md`). The number 16 is a guess: 10 to 18 cut
  that directory the same, and it is a sentence or so. It is a
  constant, `chunk::LEAST_WORDS`, and no option and no part of the
  configuration: an option would be one more thing that makes an
  index anew, for a number nobody has a reason to change yet. It
  is of the reader of texts alone: a page of a PDF file is cut as
  before (`cut_with` with 0), since a greater number of the reader
  of PDF files embeds every PDF file of an index again, and the
  chunks of a workbook and of a document begin with what they are
  under already. The reader of texts had the number 3 for it, and
  has the number 4 since (above). It names
  every file, so a run that finds a smaller number does not read
  again the files it names, which would embed the whole index: it
  reads each file that has records, but one that is named as a
  workbook, a document or a picture and begins as one, cuts a text
  both ways and embeds again only one whose chunks are others,
  which with the limits of an index that names none is few of
  them. A text that is read in parts is read twice more for it,
  and the lines and lengths of the chunks of the two cuts are
  summed, not held. A file that is named as a PDF file and begins
  as one is read too, since 2026-12-16: `%PDF-` is what a text may
  begin with, and `extract` gives such a file to the reader of
  texts when it is not read as a PDF file, so its chunks were cut
  as those of a text and it kept the cut of before while the list
  named the number 3; the records of an index then were others for
  how it was made. It is embedded again only if its bytes are a
  text, the two cuts differ and the reader of texts is the one
  that gives its chunks, so a PDF file is read once, for its sum,
  and keeps its records (`tests/index_upgrade.rs`). The first
  bytes of a workbook, a document and a picture have a byte that
  no text has, so none of them is such a file. Rejected: the
  `language` of the records of a file asked for which reader gave
  them, which reads the records of the index where the file is
  read anyway for the two cuts. Rejected: the heading kept with the lines under it by
  the sign of a heading, which is of one format of text; a chunk
  of a few words joined to the one before it, which makes a chunk
  of more than the limits or moves every cut after it. Waits for
  review.
- **The most tokens of a picture are of the configuration**
  (2026-12-16). A picture of more points than the number has
  another vector for another number, so an index of pictures
  embedded with two numbers would be two spaces in part. The
  configuration has `image_tokens`; `same_records` compares it for
  a model that embeds images, so a run that names another number
  makes the index anew, as for another model, and a model of texts
  keeps the number and no record is made again. It is written only
  when it is not 576: the configuration of an index of 576 is byte
  for byte what it was, and an index made before the option reads
  as 576 without a run. Another number with a model that embeds
  images is the version 3 of the configuration, since 2026-12-16:
  it was written as the version 2, which a build of 0.4.0 from
  before the option reads (the revision `341a76c`, which a branch
  of the desktop client names as its engine): that build took the
  index, embedded
  its next picture as 576 tokens and wrote the configuration
  without the number, so the index had pictures of two kinds and
  said 576. Its `Config::decode` refuses every version but 1 and 2,
  so the version 3 is refused there with status 3. The version 2
  with the number, which the builds of that one day wrote, is read
  with it: such a build wrote the number in every root, so an
  index that has it has no picture of another kind. A model of
  texts has the version 1 whatever the number, which every aildb
  reads: the number is of none of its records. The engine of the
  tests that embeds images without a projector has the version 3
  with a projector of no name (`tests/index_state.rs`).
  A run that names no number has the one of the index
  (`Options::engine.image_tokens` is `None`), a refresh of `Texts`
  never asks for one, and an engine that was loaded with another
  number than the index has by now is not used for the run
  (`Embedder::image_tokens`). Rejected: to embed again the pictures
  alone, which needs the records of the pictures told from the
  others and a state between two numbers that a run which is ended
  leaves; and to leave the number out of the configuration, which
  lets two runs give one index pictures of two kinds. Waits for
  review.
- **A picture that the engine cannot read is one of `skipped`**
  (2026-12-16). The head of a file says a picture and its size, and
  only the engine finds that the rest is none: the run then has the
  file among those it embeds. It takes `Error::Image` of the engine
  for the file and anything else for the model: the picture has no
  record, its entry has the sum of its bytes and no chunk, and its
  path and what the engine said are in the set `skipped` of the
  rules, as for a file that a reader could not read, so every run
  says it and no number of the rules or of a reader
  changes. It is counted in `passed_over` by the run that finds it
  so, as the others of `skipped` are. Unlike a picture that went
  away at its turn it is not in `stale`: the same bytes give the
  same failure, and the model is asked again when the file is
  another. Since the same day the engine gives `Error::Image` only
  for what the bytes say: a picture that it did not read for
  memory is `Error::Embedding`, which ends the run before anything
  of the file is published, so its record and its bytes of before
  stay and the next run reads it
  ([embedding](embedding.md)). Rejected: to draw the picture in the
  reader, before the run embeds, which needs a crate that draws
  pictures and would say of a file what the reader of llama.cpp may
  still read otherwise. Waits for review.
- **A picture that was not embedded is read by the next run whatever
  its sum says** (2026-12-15). A picture is read twice, at the
  listing and at its turn, and one that went away or had other bytes
  at its turn has no record; its entry was written with the sum of
  the first reading and no chunk, so a file that had those bytes
  again, a picture that was moved away and back or written in two
  steps, was found unchanged by every run and never embedded, with
  nothing said of it. Its path is now in the set `stale` of the
  manifest until a run embeds it or finds it gone. A text needs
  nothing of the kind: its records are made of the bytes of the one
  reading that gave the sum, and a long text has the sum of its
  second reading. Rejected: an entry without a sum, which a run
  takes for a file that was not read to its end and counts
  otherwise. Waits for review.
- **The pictures that a model of texts leaves out are named by the
  manifest** (2026-12-15). `images_skipped` was counted from the
  names: a file named as a picture with no chunk that no reader
  refused. An empty file and one of blank lines named `.jpg` or
  `.png` are read as texts, have no chunk and were counted, so a
  directory without a picture said that it had two. The rules of
  the manifest now have the set `pictures`, the paths that the
  reader of a picture read as one in an index whose model embeds no
  image; a path leaves it when a run reads the file as another
  thing or finds it gone, and the count is the paths of the set that
  the manifest has. The number of the rules is as it was: a
  manifest without the set names none, and an index that a revision
  between 0.3.2 and this one made with a model of texts counts 0
  until its pictures are read again, so such an index is to be made
  anew. Rejected: to read the head of each such file in every run
  for the count, which reads files that a run otherwise does not
  open. Waits for review.
- **A text that has the name of a PDF file is said as a text**
  (2026-12-15). The `language` of a text is what the end of its path
  names, so a text named `notes.pdf` had `language` `pdf`, and
  `source::of` takes that word for the reader of PDF files: its
  source was `{"format":"pdf","page":1}`, a page that is none, and
  the last of its lines was lost. Such a text now has `language`
  `text`: `pdf` is said only of what the reader of PDF files gave.
  The records an index has are mended by a run: the reader of texts
  has the number 2 and is named among the readers of the manifest,
  and a list without it, or with 1, has every file named as a PDF
  file that has records read once; one that the reader of texts
  gives the chunks of is embedded again, the others keep their
  records. The bytes alone do not say which reader that is, since
  a PDF file may have no byte that a text has not, as those the
  tests write, so the file is given to the readers; a PDF file is
  read once and not embedded. Until that run, `source::of` says a
  record of `pdf` whose two lines differ as the lines of a text,
  since a page has its number twice, and one of a single line as a
  page. Rejected: a greater number of the reader of PDF files, which
  embeds every PDF file of an index again; a field of the record
  for the reader, which the records that are there have not.
  Waits for review.
- **What begins every chunk is at most half of it, to the byte**
  (2026-12-15). `chunk::under` and `chunk::repeats` compare the
  bytes without the last line feed with half of `--bytes` by `<`,
  so a name, or a name and the headings of the columns, that are
  with their line feeds half of a chunk are repeated, and a byte
  more is not: with `--bytes 64`, headings of 32 bytes with their
  line feed begin every chunk and those of 33 are a row. The guide
  said of the headings of a table and of the name of a sheet "would
  be half", and the comment of `under` "half or more", which is a
  byte less than the code does; the code is the rule, since a chunk
  of which half is its own text has room for a row, and the
  documents say "more than half" now. `tests/index_docx.rs` has the
  two lengths side by side. Waits for review.

## A query that is a picture (2026-12-29)

- **`Texts::query_image` and `index::read_picture`.** A program
  that already holds `Texts` open for an indexed directory can
  embed a PNG or JPEG query picture with the index's model,
  projector and `image_tokens`, using the same `embed_images`
  prompt that indexed the directory's pictures so image-to-image
  similarity stays symmetric. Before calling the engine it checks
  `config.images()` (`Error::Embedding`, status 7 when the index
  has no projector) and enforces the same bounds as indexing
  (`MAX_PICTURE`, `picture::size`, `picture::within`, returning
  `Error::Image`, status 3). `index::read_picture` reads at most
  `MAX_PICTURE + 1` bytes so an oversized file is refused without
  loading it whole into memory. Rejected: a separate struct for
  image queries, which would load the model a second time beside
  `Texts`. Waits for review.
- **`aildb search DIRECTORY --image FILE`.** Mutually exclusive
  with `--text`, `-q` and `-x`, and takes `--stale`, `--gpu-layers`
  and `--device` like `--text`. Reads the picture file with
  `read_picture` before refreshing or loading the model so a
  missing or oversized file fails immediately. Rejected: combining
  `--image` and `--text` in one command before evaluating how a
  multimodal prompt affects image-to-image scores. Waits for
  review.
- **Verify the scored root's configuration after embedding**
  (2026-12-29, updated 2026-12-30). `Texts::open_matching` (used by
  `Texts::query_with_index`) checks that the `Index` opened for
  scoring still matches the `model_sha256`, `images()`,
  `image_tokens`, `document_prefix` and `query_prefix` of the
  `Texts` that embedded the text query, returning `Error::Invalid`
  (status 3) if a concurrent rebuild replaced the index with another
  model or text prefix. `Texts::open_matching_image` (used by
  `Texts::query_image_with_index`) checks `model_sha256`, `images()`
  and `image_tokens` without checking text prefixes, since image
  queries do not use them. Concurrent appends under the same
  configuration continue to succeed. Covered deterministically via
  `after-query-embed` in `tests/index_query_race.rs`.
- **Every file that an index keeps is written at once by a command of
  its own, `aildb restore`** (2027-01-01), and not by `aildb original`
  without a path, which prints the sum of one file and may write to a
  pipe. It writes to a directory that is new or empty: nothing is
  asked of what is there, no file is written over, and no link in it
  leads a path elsewhere. What the index has no bytes of is said and is
  no error, since a directory has seldom none such. Rejected: to keep
  the bytes of every file, also of those without a record, so that the
  directory comes back whole; an index of a directory with many
  programs or archives in it would be mostly them. Waits for review.
- **The paths of an index are checked before one is written**
  (2027-01-01). An index is one portable file that is passed on, and
  its list of files is bytes as any: a path with `..` or from the root
  would be written where it says. One in a directory `.git` is refused
  too, since no list of files has one and git runs what is in it.
  Waits for review.
- **A restored file gets its place as a second name of the one that
  was staged** (2027-01-01), since a rename takes the place of a file
  that was written after the directory was found empty, and a link
  does not. A file system without links gets a copy to a new file.
  Which file each is, its number and when it was made, is kept as it is
  written: after an error only that file is taken away, and where the
  system does not say it the file stays and the error says so. What is
  placed is the list of what was staged, and not what the staging
  directory has by then. A directory is known in the same way before
  a file is placed in it and after. Each placed file is compared with
  the bytes of the index, since it is the staged one by another name
  and who has that open may write it. What that costs, with the
  release profile on a 12th Gen i7-12700H, three runs each by turns:
  0.22 to 0.23 s before and 0.26 to 0.27 s after for 8 files in an
  index of 550 MB, and 0.29 to 0.30 s and 0.29 to 0.33 s for 10,000
  small files in one directory. The directories on the way to a file
  are made once and not tried for each file: for 10,000 files below 12
  directories, 26 calls of `mkdir` and not 120,014, and 0.35 to 0.42 s
  and not 0.43 to 0.47 s. Waits for review.
  Rejected: the renames without replacement of each system, which are
  three calls outside the standard library. Waits for review.
- **The index of a repository is a file alone** (2027-01-01), and its
  files are in it as originals: no copy of the repository stays. So
  the index can be passed on, and nothing on the disk has to be kept
  as the index was made of it. Rejected: to clone to a directory and
  index that, which is `git clone` and `aildb index` as they are.
- **What an index is of is asked under the lock** (2027-01-01), by
  every run. The files of a repository are in its index alone, so a
  run on the directory it lies in, which a search makes too, took
  them out and put those of the directory in their place, and left
  the commit as current. And a fetch is long: what was asked before
  it is not so after it. A run that finds the index written meanwhile
  ends, also for the same repository, since its commit may be the
  older one. Rejected: to hold the lock while git fetches, which
  keeps every writer out for as long. Waits for review.
- **What changed is fetched whole** (2027-01-01). Without a copy git
  has nothing to fetch a difference to. The commit is asked for first
  (`git ls-remote`), so a run on a repository that did not change
  costs one answer, and one that did embeds the files that changed
  alone, which is what takes the time. Rejected for now: to give git
  the originals of the index as what it has, since they are not every
  file of the commit. Waits for review.
- **A run that changes nothing reads the list of files once**
  (2027-01-01). It was decoded four times. With 40,000 files in a
  repository on the disk, `fake:8` and the release profile on a 12th
  Gen i7-12700H, five runs each by turns: 0.15 to 0.16 s before and
  0.07 to 0.08 s after, with the same memory; git says the last commit
  in less than 0.01 s of it.
- **The bytes are those of the commit, and not of a work tree**
  (2027-01-01). Git is told by `.git/info/attributes`, which is before
  every `.gitattributes`, to change no file as it writes it: the same
  commit gives the same index on every system, and `aildb restore`
  gives what `git show` does. So no filter is run, and a file of Git
  LFS is its pointer. Rejected: what a checkout gives, which has the
  contents of such files where `git-lfs` is installed, and is another
  thing on each machine. Waits for review.
- **A repository on the disk is fetched as any other**
  (`--no-local`, 2027-01-01). Git ignores the depth for a path and
  takes the whole history. With eight files of 50 MB that a later
  commit removed and git 2.53.0, `git clone --depth=1 PATH` has 27
  objects and 382 MB, as links where the temporary files are on the
  same file system and as copies in 0.13 s where they are not; with
  `--no-local`, as with `file://`, it has 3 objects and 29 kB, in
  0.01 s.
- **The section `repository` has the version of aildb**
  (2027-01-01), and a run on the same commit compares the readers
  that the list of files names with its own too, since a version may
  be built without the decoders of video. So it knows without reading
  a file that no reader of a format is another. It has the number of
  the names that are no file, which nothing else keeps. Its commit is
  empty in every root but the last of a run: a run that is ended has
  published a part of the files, and the next one would take it for
  the whole. Waits for review.
- **An address is kept without its secret** (2027-01-01), since the
  index is passed on: of an address of HTTP all that is before the
  `@`, as a token is given as the name too. What git says of an error
  has the address replaced. An address with `?` or `#` is refused
  before git is started: nothing of git is there, and what is may be a
  token, which no rule tells from a name. Waits for review.
- **A search in words of a file is of the index as it is**
  (2027-01-01). Before, it was refused unless a directory was named,
  which a repository has not. There is nothing to refresh it from, and
  `--stale` changes nothing of it. Waits for review.
- **A copy of a repository that a killed run left is removed by the
  next one** (2027-01-01), which knows it by a lock that the system let
  go of. A run on a large repository is long, and is ended by Ctrl+C
  more often than by its end; the copy may be of a private repository.
  The name and the lock alone are not enough: a directory of someone
  else may have both, and one that is being made has no lock yet. The
  file says what it is, and says it once it is locked. Rejected: a
  directory above the copies for them alone, which is one more that
  stays and is known no better. Rejected: to catch the signal, which needs a crate and does not help
  where the process is killed otherwise. Waits for review.
