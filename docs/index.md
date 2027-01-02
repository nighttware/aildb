# The index of a directory

`aildb index DIRECTORY` makes the index of a directory and refreshes
it: the files of the directory are cut into chunks, each chunk is
embedded by the engine in the executable
([embedding.md](embedding.md)) and is a record, and
`aildb search DIRECTORY --text WORDS` finds the chunks nearest a query
in words.

## What is in the directory

The index is one file, `DIRECTORY/.aildb`, a file of
[format.md](format.md) with the measure `cosine`. Beside it a writer
leaves `.aildb.lock`, the lock of its writers
([durability.md](durability.md)), and has `.aildb-new.<process>.<number>`
while it writes a new file. None of the three is a file that is indexed. There is no
other file and no directory of the index: the configuration and the
list of the files that were indexed are sections of the root of the
file, and the bytes of the files are in it
([the original of a file](#the-original-of-a-file)), so the file
copied elsewhere is the whole index.

## Which files

In a work tree of git, the files that git lists for the directory:
those it tracks and those it does not track and does not ignore
(`git ls-files --cached --others --exclude-standard`). Outside a work
tree, or where there is no git, every file below the directory but
those of a directory named `.git`.

A link is never followed and never taken, whether it is the file or a
directory on the way to it. A name that is not UTF-8 is passed over.
A path is kept with `/` between its names, on every system.

Of those files a record is made of each chunk of each file that is
text: UTF-8, with no byte below 0x20 but a tab, a line feed, a form
feed and a carriage return, and no 0x7F. A file is taken whatever its
length. One of more than 1048576 bytes is not read into memory: it is
read in parts of 65536 bytes and cut as they come, into the chunks
the whole of it would give, so a run holds a part and the chunks it
embeds next, 1024 of them but for a file of more than 16,777,216
chunks, and no more of the file. Such a file is
read twice, once for its SHA-256 and the number of its chunks and
once when they are embedded; one that is no text is read up to the
part that shows it.

Each format has a reader (`src/index/extract.rs`, the trait
`FileExtractor`), which says what names a file of the format, what
its bytes begin with, whether it is read whole, and what the bytes
of a file give. A run asks the reader that is chosen for a file,
the first whose format the path names and the first 8 bytes begin,
and the reader of a text for every other file; a file that the
chosen reader cannot read as its format at all is given to the
reader of a text. Since 2026-12-15 the text and the PDF file are
read so, and give the chunks they gave.

A file is of a format by its name and its bytes both:

| Format | The name ends with, in either case | The bytes begin with | And |
|---|---|---|---|
| `pdf` | `.pdf` | `%PDF-` | |
| `png` | `.png` | `89 50 4E 47 0D 0A 1A 0A` | |
| `jpeg` | `.jpg`, `.jpeg` | `FF D8 FF` | |
| `xlsx` | `.xlsx`, `.docx` | `50 4B 03 04`, a ZIP package | the package has the part `xl/workbook.xml` |
| `docx` | `.xlsx`, `.docx` | `50 4B 03 04` | the package has the part `word/document.xml` |

Which of the two a package of Word or of Excel is, is what its parts
say, and not which of the two ends its name has: only the list of
the parts of the package is read for it (the crate `zip`). A package
that has neither part, bytes that begin as a package and are none,
and a file that has the name of a format and not its bytes are read
as a text is, and give nothing if they are none. A file of one of
the five formats is read whole into memory. A file of `png` or of
`jpeg` is [a record of its own](#a-picture), in an index whose model
embeds an image.

A workbook of Excel is read for the cells of its sheets (the crate
`calamine`), those that are worksheets, hidden ones among them, in
the order of the workbook. A cell is what it says as a text: a text
without the blanks around it, a number as the file keeps it, a date
as `2026-12-15`, with its time as `2026-12-15 08:30:00` where it has
one, the value of a formula as the file keeps it and not the
formula. The cells are read one by one as they come in the file,
and a sheet is its rows that have a cell with something in it: no
sheet is held as a rectangle of its cells. A workbook of which a
sheet cannot be read gives no record.

A document of Word is read for the blocks of its body, the part
`word/document.xml` of its package (the crates `zip` and
`quick-xml`), in their order: a heading, a paragraph and a table
are each one, numbered from 1. A paragraph is the text of its runs
as one line, with a blank for a tab and for a line break, and one
without text is no block. Runs that follow one another are one
word where the document has no blank between them, a hyphen at
which no line is broken (`w:noBreakHyphen`) is a hyphen, as in
`AC-245`, and one at which a line may be broken (`w:softHyphen`)
is none. It is a heading if its style is one that
`word/styles.xml` names `heading 1` to `heading 9` or `Title`, the
whole name in either case, whatever the style is called in the
language of the program that wrote the file, or if it has a level
of the outline. A style whose name only begins so, as
`Heading Notes`, is none. Only in a package without that part is
the style asked by its identifier, a heading if it begins with
`Heading` or is `Title` in either case: where the part is there,
what a style is called says nothing, also where the part names no
heading. It is one by the style and the level it has now:
the properties it had before a change that is kept
(`w:pPrChange`) are not read, so a heading that was made text of
the body is a paragraph. A table is its rows of cells: the paragraphs of a
cell are one text, and so is a table within a cell. The paragraphs
of a text box are of the paragraph that has the box, once, with a
blank before them and after them, so that the last word of a box
and the word of the run after it are two. A table of a text box
is of that paragraph too, the texts of its cells with a blank
between two: those that are left of it, as of a table of the
body, so a row and a cell that were deleted while the changes are
kept give the paragraph no word. A text
that was deleted while the changes are kept, with all that is in
the runs that were deleted, the code of a field,
the headers, the footers, the notes and the comments are not read.
A row of a table that was deleted so, which its properties say
(`<w:trPr><w:del/></w:trPr>`) while its cells keep their text as
any other, is no row of its table: the rows that are left are
numbered without it, and the first of them is the headings of the
columns. A cell that was deleted so, which its own properties say
(`<w:tcPr><w:cellDel/></w:tcPr>`), is no cell of its row, with all
that is in it: a column that was deleted is in no row, and the
cells after it are under the headings that are left. A row of
which every cell was deleted is no row. The mark in the properties
that a cell had before a change (`w:tcPrChange`) deletes nothing.
A document whose XML does not end gives no record, and is said
with the files that are not read: one in which an element is still
open where the XML ends, also the document or its body after a
paragraph or a table that is whole, and one that has no body in a
document. What such a file has up to there is a part of what it
had, and is not indexed in the place of the whole. A part of the
package has no limit of its own: the limits are those of every
package, below, 268435456 bytes for the file and 1073741824 for
its parts together when they are expanded, so one part may be as
much as that.

A PDF file, one whose name ends with `.pdf` in either case and whose
bytes begin with `%PDF-`, is read for the text of its pages. It is
read whole into memory, whatever its length, since its reader takes
it so. It is read page by page: a page that cannot be read gives no
record, and the other pages give theirs. So does a page whose
content draws a form that is drawn within itself, or more than 32
forms one within another, or that is its own parent in the tree of
the pages, which the reader would not come to the end of; a form
that the resources of a page name and nothing draws is not looked
at. A file of which the reader could not read every page is none
that is passed over: the index has the records of its other pages,
and keeps the numbers of the pages that were not read, which every
run says ([the line](#the-line-of-a-run)). A page without text, as a
page that is a picture is, is none of them: it was read, and has
nothing to give. One that cannot be read as a PDF file at all gives no
record, and one of that name that is text is cut as text: a file of
that name whose bytes do not begin so is a text as any other, read
in parts if it has more than 1048576 bytes.

A file of a format that has a reader and that the reader cannot
read stops no run: it gives no record, the run goes on with the
other files, and the file is said with why
([the line](#the-line-of-a-run)) for as long as the index has it
so. The index keeps the path and the reason beside the list of its
files (`"skipped"`). What is said:

| The file | Is said to |
|---|---|
| has the name of a format, and neither its bytes nor those of a text | have the name of a file of that format and not begin as one. The format is the one that the end of the name says: `docx` for a name that ends with `.docx`, and `xlsx` for one that ends with `.xlsx` |
| is named `.xlsx` or `.docx` and begins with `D0 CF 11 E0 A1 B1 1A E1` | be encrypted with a password, or of the format of Office before 2007: both are kept in such a file, which is no ZIP package |
| is named so and begins as a ZIP package that cannot be opened, or that has neither part | begin as a ZIP package and not open as one; be a ZIP package that is neither a workbook nor a document |
| is a workbook, a document or a PDF file that its reader cannot read | not be read as one |
| is a package with a part that is encrypted, or whose bytes are not those its sum is of | have a part that is encrypted, or that cannot be expanded |
| is a package whose parts are more than 1073741824 bytes together when they are expanded | have parts of more than that |
| is a picture that ends before its head does, has no point, or more than 268435456 points, its width by its height | end before its head, or be a picture of that width by that height |
| has the head of a picture that is read, in an index whose model embeds images, and the engine cannot make a picture of its bytes | begin as a picture and not be read as one, with what the engine said |
| is a PNG file whose colours and bits are none that PNG has together, or a JPEG file whose frame is not the usual or the progressive one coded by Huffman, or has other samples than 8 bits | be of a kind that is not read |
| is named `.xlsx` or `.docx`, begins as a ZIP package and has more than 268435456 bytes, or is a picture of more than 67108864 | have that many bytes, where at most so many are read of a package of Word or of Excel, or of a file of `png` or of `jpeg`. Such a package is not opened, so it is not said which of the two it is |

The first two rows are said of a file of any length. One of more
than 1048576 bytes that has the name of a format and does not begin
as one that is read whole is read in parts as a text is, up to the
part that shows it to be none, and is then said by the bytes it
begins with, as a file of fewer bytes is by all of them. A file of
the last row is not read at all: its length says it. The
parts of a package are each expanded before the package is given to
its reader, and their bytes counted and not kept, so that what the
package says of their length is not believed; a package that holds
far more than its length is given up at the limit and never held.
The size of a picture is read from the head of its file, the first
chunk of a PNG file and the frame of a JPEG file, and no point of
the picture is made for it. A file that is no text and has the name
of no format is passed over as before, and not said.

## How a file is cut

A chunk is whole lines of a file: at most 40 lines and at most 1500
bytes, unless `--lines` and `--bytes` say other numbers. Once a chunk
has half of either limit it ends at a line that is blank, so a
paragraph or a function is seldom cut. A line of more bytes than the
limit is cut into pieces at characters, each a chunk of that one
line. A chunk of nothing but blank lines is not kept.

A blank line ends no chunk of fewer than 16 words: the chunk goes
on with the lines under it, up to the limits, which end it as they
end any other. So the headings that a text begins with are in the
chunk of the first paragraph, and no chunk of their own: a chunk of
a few words that says nothing is near to much, and came before the
passage that answers a query
([evaluation.md](evaluation.md#a-directory-of-several-formats)). A
word is what stands between blanks and has a letter or a digit, so
the signs of a heading and a rule of dashes are none. The number is
not an option, and it is of a text alone: a page of a PDF file is
cut as before, and the chunks of a workbook and of a document of
Word begin with what they are under. With the limits that an index
has if none are named, a chunk is half full at 20 lines or 750
bytes, which seldom have fewer words, so few texts are cut
otherwise for it; with limits of a few lines, as `--lines 6`, the
first chunk of a text that has headings is.

The record of a chunk:

| | Is |
|---|---|
| name | `PATH:START-END`, the path from the directory and the first and the last line, from 1 |
| `path` | the path, a text |
| `start`, `end` | the two lines, integers |
| `language` | what the end of the path names, such as `rust` for `.rs` and `markdown` for `.md`; `text` for one that names none, and for a text that has the name of a PDF file, since `pdf` is said of the pages of one |
| data | the text of the chunk, unless `--store off` |

A chunk of a PDF file is the text of a page. Its `start` and `end`
are both the number of the page, from 1, its `language` is `pdf`, and
a page of more text than the limits allow is several chunks of that
page. A page without text, as one that is a picture, gives none.

A chunk of a workbook is rows of one sheet that follow one another.
A row is a line: its cells from the first column that the sheet has
a cell in to the last that the row has, with ` | ` between two and
nothing for a cell that is empty, so that a cell is under the
heading of its column; a cell of several lines is one line. A
cell that comes after more than 8 empty ones, from the cell before
it or from the first column of the sheet, is written with the
letters of its column before it, as `XFD: Orange`, and those empty
cells are not written: a row with a cell far away is then a line
of its cells, and not thousands of bytes of nothing that are cut
into chunks without a cell. The cells after such a one follow it
as they follow any other. The chunk begins with two lines that every chunk of the sheet repeats,
the name of the sheet and the first row of the sheet that is not
empty, which is taken for the headings of its columns, and has at
most `--lines` rows after them and `--bytes` bytes in all. Where
those two lines, with their line feeds, would be more than half of
the bytes of a chunk the headings are a row as any other and the
chunk begins with the name alone, and where the name alone, with
its line feed, would be more than half, with nothing: what is half
of a chunk to the byte is repeated still. A row
of more bytes than a chunk has left is cut into pieces at
characters, each a chunk of that one row. The record of such a
chunk:

| | Is |
|---|---|
| name | `PATH:SHEET!CELLS`, as `books/prices.xlsx:Prices!A2:F40` |
| `path` | the path, a text |
| `start`, `end` | the first and the last row of the chunk, from 1, integers |
| `language` | `xlsx` |
| `sheet` | the name of the sheet, a text |
| `cells` | the range of the cells as Excel writes it, a text: from the first column of the sheet and the first row of the chunk to the last column of the sheet and the last row of the chunk. The first chunk of a sheet has the row of the headings in its range, and the others have not |
| data | the text of the chunk, unless `--store off` |

A chunk of a document is the paragraphs that follow one another
under a heading, a line each, at most `--lines` of them and
`--bytes` bytes with the line every such chunk begins with, the
heading. A heading ends the chunk before it; one with nothing under
it before the next is a chunk alone, and the paragraphs before the
first heading begin with none. A table is cut by itself, as the
rows of a sheet are: a row is a line with ` | ` between its cells,
without the cells that are empty at its end, and every chunk of the
table begins with the heading it is under and with its first row,
the headings of its columns. A row without a text is no line, and
the rows keep their numbers. A heading that is with its line feed
more than half of the bytes of a chunk is left out of what the
chunks begin with, and is said once all the same, so that a search
for its words finds it: above paragraphs it is the first of their
lines, one of the `--lines` of the first chunk, and above a table
it is a chunk alone, as a heading with nothing under it is, and
the first chunk of the table has the table alone in its range.
Every chunk of a table under such a heading begins with the
headings of its columns, as under no heading: the bytes of a
heading that is on no line are not counted against them, and they
are a row as any other only where they alone, with their line
feed, would be more than half of the bytes of a chunk: in a chunk
of 64 bytes, headings of 31 bytes, 32 with their line feed, begin
every chunk of the table, and headings of 32 are a row. The record of a chunk
says the whole heading in `heading` whether its text has it or
not. A heading, a paragraph or a row of more bytes than a chunk has left
is cut at characters.
The record of such a chunk:

| | Is |
|---|---|
| name | `PATH:START-END`, and for rows of a table `PATH:START-END:FIRST-LAST`, as `letters/tools.docx:7-7:1-3` |
| `path` | the path, a text |
| `start`, `end` | the first and the last block of the chunk, from 1, integers. The heading is in the range of the first chunk under it, and a table is one block |
| `language` | `docx` |
| `heading` | the heading the blocks are under, a text; no field where they are under none |
| `table` | for rows of a table, the number of the table among those of the document, from 1, an integer |
| `first_row`, `last_row` | for rows of a table, the first and the last row of the chunk, from 1, integers. The first chunk of a table has the row of the headings in its range, and the others have not |
| data | the text of the chunk, unless `--store off` |

Only the nearest heading is kept, and not those above it.

The first row is taken for the headings whatever it is: a sheet
that begins with a title, or whose table begins further down, has
that row repeated, or none where it is long. To find the headings
of a table is not done.

The text the model is given is the prefix of a document and the text
of the chunk.

## A picture

A model that was given its projector embeds an image
([embedding.md](embedding.md#a-model-of-images)), and in an index of
such a model a file of PNG or of JPEG that can be read is one
record: its vector is the one the model gives of the picture, in the
space the chunks of the texts are in, so words find a picture by
what it shows beside a passage by what it says. The name of the
record is the path of the file, and it has no lines:

| Field | Is |
|---|---|
| `path` | the path of the file |
| `language` | `png` or `jpeg` |
| `width`, `height` | the size of the picture in points, as the head of its file says it |

The record has no data, since a picture has no text; the picture
itself is [the original](#the-original-of-a-file) of its path. The
prefix of a document is not put before a picture.

A picture is given to the model alone, one run of it for each, and
its bytes are read from the directory then: a picture that is
written, or goes away, between the listing and its turn has no
record of this run, and the next run reads it: the manifest says of
its path that it is to be read whatever its length, its time and its
sum say, so a picture that has again the bytes the run had read is
embedded then, and one that stayed away leaves the index. A run
publishes after 16 pictures, as after 1024 chunks of text, a
picture counting as 64 of them: a part of pictures and texts takes
files for as long as the chunks of its texts and 64 for each of its
pictures are within 1024.

A picture is made at most 576 tokens of the model, and one of more
points is made smaller for it
([embedding.md](embedding.md#a-model-of-images)).
`--image-tokens N` asks for another number, 64 to 4096, which the
index keeps: a picture has another vector for another number, so
the number is of the configuration, and a run that names another
than the index has makes the index anew
([another configuration](#another-configuration)). A search by text
and the MCP server load the model with the number of the index, and
take no option for it.

A file that has the head of a picture and that the engine cannot
make one of, as one that ends after its head or whose points are
not those of a picture, stops no run: the engine says that it could
not read the image, which is another thing than a failure of the
model ([embedding.md](embedding.md#a-model-of-images)), the file
gives no record, and the run goes on with the files after it. It is
said among the files that were not read (`"skipped"`), with what the
engine said of it, for as long as the index has it so, and the model
is not asked for it again until the file is another. A failure of
the model on a picture ends the run with status 7 and the path, as
one on a text does; what was published before it stays. So does a
picture that was not read for what the machine lacked and not for
its bytes, as memory that the system did not give for its points:
the engine says it as a failure of its own and not as an image that
it cannot read, the run ends with status 7, and the index keeps the
record and the bytes it had of the file, which the next run reads
again. Such a picture was said among `"skipped"` before 2026-12-16,
without its record, and found unchanged by every run after it.

In an index whose model embeds no image the pictures have no record
and the run goes on with the texts: the line of the command counts
them as `images_skipped`. The list of the files names them
(`"pictures"`), each from the run that reads it as a picture until
one finds it with other bytes that are none, or gone: the name of a
file is not asked, since an empty file or one of blank lines may
have the name of a picture. To give the model its projector, or
another, or none, is to name another model, and the index is made
anew ([another configuration](#another-configuration)).

A picture in a mixed index does not score as a passage does. On
2026-12-15, with Qwen3-VL-Embedding-2B (Q4_K_M) and its projector
(F16), no prefix, an index of four pictures drawn for it (a red
circle, a blue square and a green triangle of 224 by 224 points, a
red rectangle of 2000 by 1500) and two texts of one line, one about
the sides of a triangle and one about an invoice: `a blue square`
had the picture of it first, at 0.433; `a red circle` and `a green
triangle` had the text about a triangle first, at 0.337 and 0.501,
and the picture each names second, at 0.322 and 0.390; with `-f
language=png` each of the three had its picture first. Six records
are no evaluation: `make eval-files` is to say it of a directory
that is one (`docs/TODO.md`, step 9).

## A recording and a video

A file that is a recording or a video by its name and its first
bytes ([media.md](media.md#which-file-is-a-recording-or-a-video)) is
read for what is said in it and, a video, for what it shows: the
two are records of their own, each found without the other.

It is read for what is said in it in an index that has a model of
speech
(`--speech-model FILE`, a file of whisper.cpp:
[speech.md](speech.md)). Its sound is heard a minute at a time, the
passages that follow one another are one chunk, of at most the
bytes of a chunk, a silence of two seconds begins another
([media.md](media.md#what-is-said-in-a-recording)), and each chunk
is a record whose vector is that of the words, embedded as a text
is. Its name is the path, `speech` and the interval in milliseconds
of the playing, the end not of it, and it has no lines:

| Record | Is |
|---|---|
| name | `talks/first.wav:speech:5000-7000` |
| `path`, `language` | the path of the file, and its format: `wav`, `mp3`, `flac`, `m4a`, `ogg`, `mp4`, `mkv`, `webm` or `mov` |
| `modality` | `speech` |
| `start_ms`, `end_ms` | the interval, integers |
| data | what was said, unless `--store off` |

A video is read for what it shows in an index whose model embeds
an image (`--projector FILE`), as [a picture](#a-picture) is. A
frame of it is looked at each half second, as it is shown, a scene
ends where the picture is another, or after two seconds where a
part of it is ([media.md](media.md#the-scenes-of-a-video)),
and each scene is a record whose vector is the one the model gives
of one frame of it, in the space the texts are in:

| Record | Is |
|---|---|
| name | `films/visit.mp4:visual:2000-4000` |
| `path`, `language` | the path of the file, and its format: `mp4`, `mkv`, `webm` or `mov` |
| `modality` | `visual` |
| `start_ms`, `end_ms` | the interval in which the scene is shown, the end not of it |
| `frame_ms` | when the frame that was embedded is shown |
| data | empty |

So a video has what its index has the models for:

| The index has | A recording gives | A video gives |
|---|---|---|
| a model of speech and one of images | what is said | what is said and its scenes |
| a model of speech | what is said | what is said |
| a model of images | nothing, counted as `speech_skipped` | its scenes, and is counted as `speech_skipped` too |
| neither | nothing, counted | nothing, counted |

The file is never read whole: its bytes are summed as they are
read, and a recording of hours takes the memory of a minute of its
sound and of two frames. Its records are of the index together,
when the last of them is written, and a run that is ended before
leaves none of them: the next run reads the file from its
beginning.

**The model of speech is of the recordings alone.** It is kept in
the index as the model is, by the SHA-256 of its file, and is no
part of what the other records are. A run that names another one,
or the first one, hears every recording again and reads no other
file; a run that names an empty one (`--speech-model ""`) takes
the records of the recordings out; and the index is made anew for
neither. In an index that has none, a recording has no record and
is not read beyond its first bytes: the line of a run counts such
files as `speech_skipped`, and the list of the files names them
(`"recordings"`).

A file of which nothing is read is among `skipped` with why, and
the run goes on: one that cannot be read as its container, one
whose sound is of a codec that is not read, as Opus, and in an
index that has a model of speech alone a video without a sound. A
video says why of its sound and of its pictures, with `; ` between
them, where neither gave a record: `it has no track of sound; its
pictures are of a codec that is not read: vp8`. One in which
nothing is said has no record, as a text of blank lines has none.

A file that has records and of which a track was not read whole is
not among them: its records stay, and it is in `incomplete` with
the track, `sound` or `pictures`, and why. That is a track of a
codec that is not read beside one that is, as the sound of Opus of
a video whose scenes are records; a track whose reading ended
before the end of the file; one of which packets could not be
decoded, with how many; and the pictures of a video that are shown
by a transform that is no quarter turn, as in a mirror, which are
read as they are stored. A track that the file has not is no part
of it that is missing: a video without a sound is whole. And a
track that the index has no model for is not said here, but
counted (`speech_skipped`).

The configuration of an index that has a model of speech is of the
version 4, which an aildb before 0.4.0 refuses: it would read a
recording as a text, which it is not, and take its records out. It
has the projector of its model and the most tokens of a picture as
the versions 2 and 3 have them, where the index has them.

## The original of a file

The index keeps the bytes of each file that has a record in it, as
they were when its records were made: one copy for a path, however
many chunks the file gave, as an attachment of the name of the path
([format.md](format.md#attachments)). They are apart from the data
of the records, the text of each chunk, which a search prints. So an
index that is moved, or whose directory is gone, still has the file
that a record is of: the picture, the workbook, the document.

A file that gives no record has no original: a file that is no text,
a blank one, a picture in an index whose model embeds no image, and
a file that its reader could not read. With `--store off` the index keeps neither
the data of a record nor the original of a file, and no byte of a
file is in it.

The bytes are copied from the file into the index when the records
of the file are written, and are of the index in the root that gives
it those records: a file that changed has its new bytes and its new
records together, and one that went away, or gives no record now,
loses both. They are kept only if they are the bytes the run read,
of that length and that SHA-256: a file that was written between
the two has no original until the next run, which finds it changed
and reads it. None of it is held in memory: the file is read once
more, in pieces, as it is written and summed.

A new index that keeps its files is of version 2 of the format
([format.md](format.md)), of a directory and of a repository, and an
aildb before 0.5.0 does not read it. One that was there stays of the
version it has, whatever a run does with it: also one that a run makes
anew for another model, or compacts. One that is begun with `--store
off` is of version 1, and stays so when it is told to keep its files.

Bytes that the index names and that cannot be read are an error of
`original` and of `restore`, with status 3, and no file is written. A
file whose bytes were never kept is none: that is said, and the next
run keeps them. A run over the directory keeps again the bytes of a
file whose block it cannot find, or of which the table of frames is not
one, wherever in the table that is; the run that a search makes of its
directory does so too, and a search with `--stale` looks at none of
them. What is looked at is the shape of the table: that each frame has
bytes, begins where the one before ends and is within the block. None is
decoded, so an end that is a wrong one and still between its neighbours,
and bytes that were changed within a frame, are not seen by a run, which
leaves them. `aildb check` finds both, and `original` and `restore`
refuse them.

In an index of version 2 they are compressed
without loss, in frames of 256 KiB of the file, each by itself with
Zstandard at its level 3: a reader that seeks decodes the frame it is
in and no other, and a search decodes none. A file is stored as it is
where its frames do not leave out a fiftieth of it, and where the
first four do not the rest is not tried: so a photograph or a video is
most often read from where the index is mapped
([performance.md](performance.md#the-originals-compressed)). The name
of a file says nothing here. The bytes are still read once: where the frames are given up, what was read
is made of them again. While a file of more than 1 MiB is compressed its
frames are in a file beside the index
([durability.md](durability.md#a-new-file)).

Two paths with the same bytes have one copy of them after a
compaction of such an index, and each loses nothing when the other is
written or goes away. A run that only appends writes the bytes of every
path. An index of version 1 becomes one of version 2 by `aildb compact
--compress` ([usage.md](usage.md#compact)).

The bytes that the index keeps no longer stay in the file until it
is compacted, as the records that were taken out do
([what a run does again](#what-a-run-does-again)).

`aildb original FILE PATH -o OUTPUT` writes them to a file
([usage.md](usage.md#original)), `aildb restore FILE -o DIRECTORY`
those of every file ([usage.md](usage.md#restore)), and a program that
calls the library asks `index::original` for them, with an index that is open
and the path: it gives a `store::Payload`, by which the bytes are
read whole or a piece at a time from where the file of the index is
mapped, and has summed them, by the CRC-32 of the root and by the
SHA-256 and the length that the list of the files has. To seek in
them, as a player does, is for `store::AttachmentReader`, which holds
the index and sums nothing.
Of a path whose bytes the index has not it says why
(`index::NotKept`): no such file, a file without a record, an index
made with `--store off`, or records that an aildb before 0.4.0
wrote and whose bytes the next run keeps.

## A repository

`aildb index -r REPOSITORY -m MODEL` makes the index of a repository
of git that is not on the disk. `REPOSITORY` is what `git clone` takes:
an address or a path. Git is needed, and what it needs to read the
repository, as a key or a password, is its own to find or to ask for.

The last commit of the branch that the repository names as its own
(`HEAD`) is fetched without its history to a directory of the
temporary files of the system (`TMPDIR`), which no other user may
read. It is indexed as a directory is, and the copy is removed when
the run ends, also with an error. A run that is killed, as by Ctrl+C,
leaves it, as `aildb-repository.<process>.<number>`, and the next run
of the same user on a repository that is fetched removes it. It knows
it by its name, by what the file `lock` in it says and by that no
process has that file locked; no other directory is removed.

The files are those that git tracks, also one that a `.gitignore`
names or that has a name which a directory leaves out, and not its
links, which are known by what the commit says of them. A file that git
does not write, as where it is told to leave a part of the commit out,
ends the command with 4. Their bytes are those of the commit. Git changes a file as
it writes it to a work tree, by what `.gitattributes` says and by the
system: the ends of its lines, its encoding, `$Id$`, or all of it by a
filter. None of that is done here, and no filter is run, so a file of
Git LFS is the few lines that the commit has in its place. What is in
a submodule is not fetched.

An address with `?` or `#` in it ends the command with 2. Git takes no
token there, and one would be in the index and in its name; where the
sign is of a name it is written `%3F` or `%23`.

The index is the file `NAME.aildb` in the directory the command is
started in, `NAME` being the last name of the address without `.git`,
or the file that `-o FILE` names. It keeps the original of each file
that gave a record, as every index does, so
`aildb restore NAME.aildb -o DIRECTORY` has them back
([usage.md](usage.md#restore)).

The index says what it is of, in the section `repository` of its root:

```
{"url":"https://github.com/nighttware/aildb","commit":"2b05e97...","aildb":"0.5.0","no_files":2}
```

the address, the commit, the version of aildb that wrote it and how
many names of the commit are no file that is indexed, as a link. The
address is kept and printed without what opens it: of one of HTTP the
name and the password, either of which may be a token, and the
password of any other. A path is kept from the root. The commit is
empty until every file of it is in the index.

The command again refreshes the index. Git is asked for the last
commit, and where the index is of it, by this version of aildb with
the same readers and with the configuration that is asked for, and no
file waits to be read again, nothing is fetched and nothing is
written. The line then says what that of the run before it said of the
files, `passed_over` too. Otherwise the commit is fetched whole, and the
files that the index has with the same bytes are not embedded again,
as in a directory. A file that is there and is the index of another
repository, or of none, ends the command with 2 and stays as it was.
That is asked again when the files were fetched, under the lock, and
where nothing is fetched before the line is printed: where another
process wrote the same index meanwhile, also at the same commit or by
a compaction, the command ends with 5, and the command again goes on from what that one wrote.

An index of a repository may be given any name, also that of the index
of a directory, `DIRECTORY/.aildb`. It is still of the repository:
`aildb index DIRECTORY` ends with 2, and a search of `DIRECTORY` in
words or by a picture, and `aildb mcp -d DIRECTORY`, search it as it
is, without a refresh.

The line has three keys more: `repository`, `commit` and `file`. A
repository that git cannot read ends the command with 4, with what git
said, and one without a commit with 3.

## The command

```
aildb index DIRECTORY [-m MODEL [--projector FILE]] [--image-tokens N]
                      [--speech-model FILE]
                      [--document-prefix TEXT] [--query-prefix TEXT] [--lines N]
                      [--bytes N] [--store on|off] [--groups on|off] [--int8 on|off]
                      [-t N] [--gpu-layers N] [--device NAME]
aildb index -r REPOSITORY [-o FILE] [-m MODEL] [the same options]
```

| Option | Is |
|---|---|
| `-r`, `--repository REPOSITORY` | [a repository](#a-repository) of git in the place of the directory |
| `-o`, `--output FILE` | with `-r`, the file of the index |
| `-m`, `--model FILE` | the model, a file of GGUF. It is needed for a directory that has no index |
| `--projector FILE` | the projector of a model that embeds images, a file of GGUF: with it [the pictures](#a-picture) of the directory are indexed. It is of the model: a run that names a model and no projector has none, and a run that names neither has those of the index |
| `--image-tokens N` | the most tokens of the model that [a picture](#a-picture) is made, 64 to 4096; 576 in a new index. It says nothing to a model that embeds no image, which keeps it |
| `--speech-model FILE` | the model of speech, a file of whisper.cpp: with it what is said in [the recordings and the videos](#a-recording-and-a-video) of the directory is indexed. It is not of the model: a run that names none has the one of the index, and an empty name is none |
| `--document-prefix TEXT` | what is put before the text of a chunk; nothing if it was never given |
| `--query-prefix TEXT` | what is put before the words of a query |
| `--lines N`, `--bytes N` | the most lines and the most bytes of a chunk, 1 or more and 64 to 65536 |
| `--store on\|off` | whether the text of a chunk is kept as the data of its record, and the bytes of a file as [its original](#the-original-of-a-file); `on` in a new index |
| `--groups on\|off` | whether a segment of 1024 records or more is written in groups ([format.md](format.md)), as many as the square root of the records of the index with it, of 16 records a group at the least; `on` in a new index |
| `--int8 on\|off` | whether the vectors are written as integers of 8 bits too; `off` in a new index |
| `-t`, `--threads N`, `--gpu-layers N`, `--device NAME` | of the engine, as for `aildb embed`; they are not kept |

What an option says is kept in the index, and a run without the
option does as the run before it. The model is kept as it was named,
and so is its projector: a path that is not from the root is found
from the directory a later command is started in.

<a id="the-line-of-a-run"></a>The command prints one line:

```
{"files":212,"records":1840,"added":2,"changed":1,"removed":0,"unchanged":209,"embedded":31,"passed_over":14,"rebuilt":false,"compacted":false,"git":true,"bytes":6120448,"originals":198,"images_skipped":0,"speech_skipped":0,"transcribed_ms":0,"partial":[{"path":"manuals/pump.pdf","pages":[2,17]}],"skipped":[{"path":"books/2019.xlsx","reason":"it is encrypted with a password, or of the format of Office before 2007"}],"incomplete":[{"path":"films/visit.webm","track":"sound","reason":"its sound is of a codec that is not read: opus"}]}
```

| Member | Is |
|---|---|
| `files` | the files the index knows, with those that gave no record. In the line of a run that was ended, those of the index that is published, as `records`, `originals` and `partial` are: the index of before, whole, if the run was to make it anew and published nothing |
| `records` | the records of the index |
| `added`, `changed`, `removed`, `unchanged` | the files that were new, that had other bytes, that went away, and that were as the index had them |
| `embedded` | the chunks this run embedded |
| `passed_over` | the names that gave no record: a link, a name that is not UTF-8, a file that is no text or is blank, and a file of `skipped` in the run that reads it |
| `rebuilt` | whether the index was made anew for another configuration |
| `compacted` | whether the run wrote the file again as one segment |
| `git` | whether git listed the files |
| `originals` | the files whose bytes the index keeps: those that have a record, unless `--store off` |
| `images_skipped` | the pictures of the index that have no record because its model embeds no image: the files that the reader of a picture read as one, which the list of the files names (`"pictures"`). A file that has the name of a picture and is a text without a chunk, an empty one or one of blank lines, is none of them. As `partial` it is of the index and not of the run. It is 0 in an index whose model has its projector |
| `speech_skipped` | the recordings and the videos of the index that have no record because it has no model of speech. As `images_skipped` it is of the index and not of the run, and it is 0 in an index that has one |
| `transcribed_ms` | the milliseconds of recordings and videos that this run heard |
| `partial` | the PDF files of the index of which pages could not be read, each with its `path` and the numbers of those `pages`, from 1 and in their order; an empty list for an index that has every page. It is of the index and not of the run: a file is in it for as long as the index has it so, also in the line of a run that read no file. The index has the records of the other pages, and a search finds them |
| `skipped` | the files of a format that has a reader of which the reader could read nothing, each with its `path` and the `reason`, a line for a person: an empty list for an index that has none. As `partial` it is of the index and not of the run. The index has no record of such a file, and the run went on with the others |
| `incomplete` | the recordings and the videos of the index that have records and of which a track was not read whole, each with its `path`, the `track`, `sound` or `pictures`, and the `reason`, a line for a person: an empty list for an index that has none. As `partial` it is of the index and not of the run. A search finds the records the file has |
| `bytes` | the length of the file, for a run that published and for one that wrote nothing alike. It is where the root in use ends, which `check` prints as `bytes`, but for a tail, which `check` counts beside it: bytes that a run which was ended left, or that could not be cut where a file is mapped. It is read while the run has the lock, or is what the run wrote when it compacted: the length of the index whose files and records the line counts, also when another run writes the file next |

## What a run does again

The index keeps, for each file, its length, the time it was last
written and the SHA-256 of its bytes. A file whose length and time
are those is not read, unless it was written when the run before
began or after it, when a change could hide within the grain of the
clock. A file that is read and has the bytes it had is not embedded.

So a run embeds the chunks of the files that are new or have other
bytes, and nothing else. It appends a segment with their records,
takes the records those files had, and those of files that went
away, out of the index, and writes a root. Nothing else of the file
is written again, and a run that finds the directory as the index
has it writes nothing. The records that were taken out stay in the
file until `aildb compact DIRECTORY/.aildb`, which the index of a
directory survives: the list of the files says nothing of where a
record is.

A run that embeds much publishes part by part, after each 1024 chunks
or so, each part a segment.

A run that leaves more than 16 segments in the index, or more records
that were taken out than records that are kept, or a file of which
more than half is originals that the index keeps no longer, compacts
the file when it has published: the index is then one segment, in groups if
the index is to have them and has 1024 records or more, and
`compacted` is true. So the segments of many small runs, none of
which is large enough for groups of its own, become one that has
them. The compaction checks the file and writes it whole, as `aildb
compact` does, under the lock the run has had since it began: no
other run writes the file, or puts another in its place, between
what the run published and the file that is written again.

## An index of another version

The list of the files names the rules its files were read by, and
the files that are still to be read by the rules of this version. A
run that finds a list of older rules reads again every file of
which they would give other records now, whatever its length, its
time and its sum say, and embeds what it gives: such a file is
counted in `changed`. The files are read again once: one leaves the
list of those to be read when its records are published, so a run
that is ended leaves the rest for the next.

| Rules | Written by | What is read again when it is found |
|---|---|---|
| none named | aildb 0.3.0 | a file that was passed over for its length, which has no sum there, and every file named as a PDF file, since that version gave one up at the first page it could not read |
| 1 | aildb 0.3.1 | every file named as a PDF file, for the pages of it that were not read, which that version did not keep. A file whose bytes are those the index has keeps its records and is not embedded again: it is counted in `unchanged`. And what is read again for the rules 2 |
| 2 | aildb 0.3.2 | every file whose name ends as a format that has a reader since (`.png`, `.jpg`, `.jpeg`, `.xlsx`, `.docx`), which that version read as a text and mostly passed over; every file named as a PDF file of which the index has no record, for why it has none, which that version did not keep; and every file named as a PDF file that has records, of which one that is a text is embedded again, since that version said it as `pdf` |
| 3 | this version | |

Since the rules 3 the list names the readers its files were read
by, each by its format with a number (`"readers"`, as
`{"docx":1,"jpeg":3,"pdf":1,"png":2,"text":3,"xlsx":1}`). A reader that gives
other chunks of the same bytes than it did, or whose chunks the
engine embeds otherwise than it did, has a greater number
(`FileExtractor::version`), and a format that the list does not name
had no reader. A run that finds a format without its reader, or with
one of a smaller number, reads again every file whose name ends as
that format does, as above: so the files of a format are indexed
when the first aildb with a reader for it refreshes the index, and
again when its reader changes, with no new number of the rules. A
list of older rules is taken to name the reader of PDF files as it
is, and says of no file why the index has no record of it
(`"skipped"`): a file named as a PDF file that has none is read
again, once, and is then said if it cannot be read as one or has
the name alone, as an index that is made now says it. One whose
pages were read and have no text is read for nothing and is not
said, and one of which pages were not read keeps their numbers.
Such a file is counted in `changed` by that run, and nothing of it
is embedded. The two readers of a ZIP package each name both of its ends, so
a file named `.docx` is read again with the workbooks.

The reader of texts is chosen for every file that no other reader
takes, so it is not asked which files it names. Its number is 4:
it was 3 since a blank line ends no chunk of a few words
([how a file is cut](#how-a-file-is-cut)), and a list that names
the number 3 may be of a run that ended before the batch of a text
and left it as it was cut before, with nothing that says so, which
a run did until the files that wait for a batch were kept among
those to read again (below). A run that finds a list
with a smaller number for it, or none, reads once every file that
has records, but one that is named as a workbook, a document or a
picture and begins as one: a text is cut as it was and as it is now,
and only one whose chunks are others is embedded again and counted
in `changed`; the others keep their records and are counted in
`unchanged`. A file that is named as a PDF file and begins as one is
read too, since it is a text all the same if it is not read as a PDF
file: such a text is cut again as any other, and a PDF file keeps
its records. A text of more than 1048576 bytes is read in parts
for each of the two cuts, and their chunks are compared by their
lines and lengths, of which none is held. In an index of the number
3 the texts whose two cuts differ are embedded once more, also
those that it has cut as they are cut now: its records do not say
by which cut they are.

The readers of `png` and of `jpeg` have the number 2 since
2026-12-16, and the one of `jpeg` the number 4 since later changes
of that day, which are said after this. What they say of a file is what they said; what the
engine does with a picture is not: it gives the model no picture of
more tokens than the index asks for, where a picture much longer
than it is high was given whole, and it reads the points itself
([embedding.md](embedding.md#a-model-of-images)). So the vector of
a picture in an index of the number 1 may be another than a file of
the same bytes gets now, and a picture that was said among
`"skipped"` may be read now. A run that finds the number 1 for a
reader of pictures reads again every file that its format names and
embeds again every picture that the engine reads, once, counted in
`changed`: which pictures have another vector only the model says,
by the tokens it makes of each, so none is left as it was. In an
index whose model embeds no image the pictures are read for their
size and nothing is asked of the engine. An index has the number 1
only if a build of this version before that day made it, since
aildb 0.3.2 had no reader of pictures. On 2026-12-16, on the
machine of [embedding.md](embedding.md#a-model-of-images) with the
model and the projector named there, a picture of PNG of 24000 by
32 points, stripes of red and of blue 100 points wide, was indexed
with the executable of `cargo build` of the commit `341a76c`
(`--device cpu -t 6`), the file was copied beside it under another
name, and `aildb index` of the commit that has this paragraph
embedded both; `aildb search --text 'red and blue stripes' --stale`
then gave the two the score 0.33345157, which is what an index of
the two files made anew gave of each, and the next run embedded
nothing and left the file of the index byte for byte. With the
executable of the commit before this one the same run embedded the
copy alone, and the search gave it 0.33345157 and the picture of
before 0.310062.

The reader of `jpeg` has the number 3 since the engine makes no
points of a file of JPEG that has, before its first scan, a segment
which cannot be read, or that has no scan
([embedding.md](embedding.md#a-model-of-images)): it made a vector
of such a file when the segment was after the frame, and an index
of the number 2 has that record of a file that is as the index has
it. A run that finds a smaller number than 3 reads again every file
that the format names and embeds again every picture of JPEG, once;
a file that is none loses its record and is said among `"skipped"`.
The reader of `png` has the number 2 still, and a picture of PNG in
an index of the number 2 is not read. Only builds of 2026-12-16
wrote the number 2. On that day, on the same machine and with the
same model, the executable of `cargo build` of the commit `81cea9b`
indexed (`--device cpu -t 4`) a picture of JPEG of 64 by 48 points
that FFmpeg made, written with its tables after the frame, the same
with the length of its table of quantization said as 66 where it is
67, and a picture of PNG: three records. `aildb index` of the
commit that has this paragraph then counted the two files of JPEG
in `changed` and the picture of PNG in `unchanged`, embedded one,
left two records and said the file of the shorter length among
`"skipped"`; a search found the two pictures and no other record,
and the next run embedded nothing and left the file of the index
byte for byte.

The reader of `jpeg` has the number 4 since the engine makes no
points of a file of JPEG that ends in its frame or in the head of
its first scan: the reader of pictures reads a byte after the last
one as 0, which the last byte of a frame may be, and gave the
points of no scan. An index of the number 3 may have the record of
such a file, and a run that finds a smaller number than 4 does as
is said of the number 3: every file of JPEG is tried again, once.
On 2026-12-16, on the same machine and with the same model, the
executable of `cargo build` of the commit that has this paragraph
(`--device cpu -t 4`) ended `aildb embed --image` with status 3 and
no vector for a file of 50 bytes that ends after a frame of 64 by 48
points and for the same file without its last byte, and `aildb
index` of the two made no record and said both among `"skipped"`,
as the next run did.

The reader of texts has a number too, and names every file, so its
number has a rule of its own. It is 2 since a text that has the name
of a PDF file is said as a text in the `language` of its records,
where it was said as `pdf` and [its source](#the-source-of-a-result)
as a page. A run that finds a list without that reader, or with its
number 1, as every list of an aildb before 0.4.0 is, reads every
file named as a PDF file of which the index has records, once: one
that the reader of texts gives the chunks of is embedded again and
counted in `changed`, and one that the reader of PDF files reads
keeps its records and is counted in `unchanged`.

A run that finds older rules or readers writes the list as of
those of now with the first batch that it publishes, for every file
of the index. A file that is another than the index has it is not
looked at for what the older ones left of it, since it is read and
embedded anyway. Until the batch of such a file is published the
list says that it is to be read again: if the run ends before, as
when the engine fails, and the file is then again as the index has
it, the next run reads it all the same and its records are those of
an index that is made now, where its sum alone would say that
nothing changed.

The reading of a recording or a video is named among the readers
as `media`, and the reading of the pictures of a video as `visual`,
by an executable that decodes them alone: one that was built
without the feature `video` writes the list without it. So an index
with a model of images that such an executable wrote has the scenes
of no video, and says so. A run of an executable that decodes them
reads every file named as a video for its scenes, though its
length, its time and its sum are those the index has. A video whose
bytes the index has keeps the records of what is said in it, which
is not heard again, and is counted in `changed`; no other file is
read for it. A video of which the index says that nothing could be
read, in an index that hears, is read whole, its sound with its
pictures: what the index then says of it is what a first run of
that executable says. A run that is ended before the scenes of such a video
are published reads the video whole the next time, its sound too.
An executable without the decoders that refreshes the index leaves
the scenes it has, and after it they are read once more.

The reading of the pictures has the number 4 since 2026-12-20. A
scene began to end at a window and where what was shown is gone,
and a frame to be given as it is shown, on 2026-12-19. An index whose list says
the number 1 has one frame of a shot, however much changes in it,
and the frames of a video that a telephone filmed upright on their
side. One that says the number 2, which builds of that day alone
wrote and no release did, has the window and the frames as they
are shown, and no frame of what a video shows for less than a
window, or from within its last window to its end; and one that
says the number 3, of builds of those two days, none of what a
video shows until a cut. The same run
reads the videos of each for their scenes again: the scenes it
had are taken out,
those of now are embedded, what is said in the videos is not heard
again, and no picture, text or recording is read. The index need
not be made anew.

aildb 0.3.0 reads an index that this version wrote, and searches it.
A run of it writes the list without the rules, and the next run of
this version reads those files again. aildb 0.3.1 does the same, and
a run of it writes the list with the number it found and without the
pages that were not read: a list of the rules 2 that names no such
pages, not even that there are none, is taken for one of the rules 1.
aildb 0.3.2 writes the list as of the rules 2 and without the
readers, and a list of the rules 3 that names none is taken for one
of the rules 2. A file of a workbook or of a document that one of
those versions finds written again loses its records there, since
it reads the file as a text, and the next run of this version reads
it again.

An index whose model has a projector says so in a configuration of
the version 2, which an aildb before 0.4.0 refuses with status 3:
it would embed a text without the projector, in another space than
the records are in. An index of a model of texts has the
configuration that such an aildb reads.

The most tokens of a picture are in the configuration only when
they are another number than 576 (`"image_tokens"`): an index that
says nothing of them, as every index that was made before the
number could be asked for, is one of 576, which is what its pictures
were embedded with, and no run makes it again for that. With a model
that embeds images such a configuration is of the version 3, and one
of 576 is of the version 2 as before: a build of 0.4.0 from before
2026-12-16, which knows no such number, reads the versions 1 and 2
alone and refuses the index with status 3, where it would embed its
next picture as 576 tokens and write the configuration without the
number. A configuration of the version 2 that has the number, which
a build of that day wrote, is read with it and written as the
version 3 at the next root. A model of texts has the version 1
whatever the number is, which is of none of its records.

An index that an aildb before 0.4.0 made has the original of no
file. The first run of this version reads each file that has
records, and keeps its bytes if they are those the index has the
SHA-256 of; it embeds none of them for that. aildb 0.3 opens and
searches an index that has originals, and does not keep them
([format.md](format.md#attachments)): its `compact` leaves the list
of them and none of their bytes, and a run of its `index` leaves the
original of a file that it found changed as it was. So a run of this
version keeps again every original the list names where the file
has none, and, after a run of an older aildb, which the list of the
files shows by its rules, the original of every file. Such a run of
aildb 0.3 also takes the records of a file that went away, or that
gives no chunk now, and leaves the original that the index kept of
it. So a run of this version sets the originals of the root beside
the list of the files as the index has it, before it reads a file:
the original of a path that the list has not, or has without a
record, leaves the index with the first root the run writes, which
it writes for that alone if for nothing else. Its bytes are in the
file until it is written again, as those of a file that this version
found gone ([`compact`](usage.md#compact)).

After a run of an older aildb the first root of a run of this
version names no original but those the run has kept again by then:
it takes every original out of that root and puts each back when it
has read the file and found the bytes the index has the SHA-256 of.
That root says by its rules that the list is of this version, and a
run that finds the list so asks of an original only that it is
there and as long as its file. A run keeps the originals again part
by part, a root after each 256 MiB of them, so a run that is ended
between two parts leaves the files it did not come to without an
original, and not with one of other bytes that are as many: the
next run keeps theirs, and until then `aildb original` says of each
that the next run keeps it.

## Another configuration

The vectors and the records of an index are of its model, by the
SHA-256 of the file and, for a model of images, that of its
projector, of the prefix of a document, of the limits of a
chunk and of `--store`, and with a model that embeds images of the
most tokens of a picture, `--image-tokens`. A run that names another of those makes the
index anew: every file is embedded, and the new file takes the place
of the old one at the first part that is published. The model file
or the projector moved elsewhere or written again with the same
bytes, another prefix
of a query, and `--groups` and `--int8`, which are of the segments
written from then on, change no record. Another model of speech
changes the records of [the recordings](#a-recording-and-a-video)
alone.

## Runs that fail, overlap or are killed

- The records of a file are of the index together. A file that is
  read in parts is written as a segment for every 1024 of its chunks,
  and they are published when the last is written. A root has at
  most 65536 segments, so a file of more than 16,777,216 chunks is
  written as 16384 segments of more chunks each, and a run then
  holds that many of its chunks, the chunks of the file divided by
  16384. If the segments of the file and those the index has are
  more than a root takes, the run ends with status 3 before the file
  is embedded and says that `aildb compact` makes room. A run that
  is ended or killed before the publication leaves none of the
  records of the file, and the next run embeds it from its start. If the file is written while the
  run reads it the second time, the index has the records of what
  was read then, and the next run reads it again, by its time. If
  it is then no text any more, the segments that were written of it
  are taken back and the index keeps what it had of the file, its
  records if it had any: the run counts it neither as new nor as
  changed, a file the index had not is counted in `passed_over`, and
  the next run reads it again.
- Only one run writes an index at a time. A second one ends with
  status 5 and has changed nothing. A run takes the lock before it
  reads the index or lists the directory and holds it until it has
  published, also when it makes the index anew for another
  configuration: what it publishes is of the index and the directory
  as no other run changed them meanwhile. The compaction that a run
  ends with is under the same lock, which the run does not let go of
  before it: a run compacts what it counted, and its line is of that.
- A file that is listed and cannot be read, for its permissions or
  for an error of the disk, ends the run with status 4 and the name
  of the file: the index keeps the records it has of it, and nothing
  of that run is published. That holds for the reading in which a
  run looks at every file, before it embeds. A file that is read in
  parts is read once more at its turn, when the run may have
  published the files before it: one that cannot be read then ends
  the run with status 4 and its name too, and the index keeps the
  records it has of that file, but what was published before it
  stays, as when the engine fails, and the next run does what is
  left. Only a file that is no longer there when
  it is read is one that went away. A name that is listed and cannot
  be looked at, for the permissions of a directory on the way to it,
  ends the run the same way before anything is read. So does a
  directory whose names cannot be listed: git leaves out the files it
  does not track there with no more than a warning, `could not open
  directory`, and a run that finds it in what git said takes its
  list for one that is not whole. A run does not rest on those words
  alone: of every file that the index has records of and git lists
  no more, it looks at the file and lists each directory on the way
  to it, and it takes the file for one that went away, or that git
  is told to ignore, only if it can. A search by text and a call of
  the MCP server, which refresh the index first, fail the same way
  until the file is read or is left out.
- If the engine fails, the run ends with status 7. The parts it
  published are of the index, and the next run does what is left.
- A run that is killed leaves the index as its last publication made
  it ([durability.md](durability.md)): the next run cuts off what was
  written after it and embeds what is left.
- A file `.aildb` that `aildb index` did not write is refused with
  status 3 and is not changed.

## A search by text

```
aildb search (DIRECTORY | FILE) --text WORDS [--stale] [--gpu-layers N] [--device NAME] [-k N] [-f FILTER]... [-p N | -r SHARE] [-t N] [--data]
```

The index is refreshed as `aildb index DIRECTORY` does it, the words
are embedded by the model of the index with the prefix of a query
before them (`Texts::query_with_index`), and the result is that of
`aildb search` ([usage.md](usage.md#search)), with `--data` the text
of each chunk. Before scoring, the opened root's configuration is
checked against the model, projector, `image_tokens` and text
prefixes (`document_prefix` and `query_prefix`) that embedded the
query: a concurrent rebuild with another model or prefix ends the
search with status 3. The filters are of the fields above: `-f language=rust`,
`-f path^=src/`.

`--stale` searches the index as it is. Without it, if another run
holds the lock, the search does not wait and searches what is
published.

The file of an index is searched in words too, as that of
[a repository](#a-repository) or one that was moved from its
directory: it is never refreshed, and its model is where the index
says, a path that is not from the root being found from the directory
the command is started in.

The model is loaded for each search, with its projector if the
index has one: the words are then embedded as the texts of the index
were, and find its pictures. A directory without an index ends the
search with status 3; a model file or a projector that has other
bytes than those the index was made with, too, and `aildb index`
makes the index again. `aildb search DIRECTORY -x NUMBERS` searches the same file by
a vector.

## A search by image

```
aildb search (DIRECTORY | FILE) --image FILE [--stale] [--gpu-layers N] [--device NAME] [-k N] [-f FILTER]... [-p N | -r SHARE] [-t N] [--min-score SCORE] [--data]
```

`FILE` is a picture of PNG or of JPEG. The file is read first, up
to 64 MiB: one that cannot be read ends the command with status 4
before the index is refreshed or the model is loaded, and one of
more bytes than that, or whose bytes cannot be read as a PNG or
JPEG picture within the limits of [a picture](#a-picture), ends it
with status 3.

The index is refreshed unless `--stale` is given, as for `--text`,
and the picture is embedded by the model of the index with its
projector and its `--image-tokens` (`Texts::query_image_with_index`),
so the query lies in the same space as the pictures of the index.
Before scoring, the opened root's configuration is checked against
the model, projector and `image_tokens` that embedded the query: a
concurrent rebuild with another model or incompatible picture
settings ends the search with status 3 instead of silently scoring
records from another vector space. An index
whose model was given no projector ends the search with status 7.
`--image` is mutually exclusive with `--text`, `-q` and `-x`.
Filters (`-f path^=equipment/`, `-f language=jpeg`), `-k` and
`--min-score` work as in any search.

## The source of a result

A result of a search of the index of a directory says where its
record is in its file, as the object `source`: in a line of `aildb
search`, by words or by a vector, and in a result of the tool of
the MCP server ([mcp.md](mcp.md)), which give the same object for
the same record. It is made from the fields of the record
(`index::source::of`), so that whoever shows a result need not know
which fields a format has:

| Format | `source` |
|---|---|
| a text | `{"path":"src/a.rs","format":"text","lines":[41,80]}`, its first and last line |
| a PDF file | `{"path":"manual.pdf","format":"pdf","page":7}` |
| a workbook | `{"path":"prices.xlsx","format":"xlsx","sheet":"Prices","cells":"A2:F40","rows":[2,40]}` |
| a document of Word | `{"path":"tools.docx","format":"docx","blocks":[3,7],"heading":"The tools"}`, without `heading` under none, and for rows of a table with `"table":{"number":1,"rows":[2,9]}` |
| a picture | `{"path":"photos/sunset.png","format":"png","width":640,"height":480}`, or `jpeg` |
| what is said in a recording or a video | `{"path":"talks/a.mp3","format":"mp3","modality":"speech","start_ms":61250,"end_ms":75000}` |
| what a video shows | `{"path":"b.mp4","format":"mp4","modality":"visual","start_ms":3600000,"end_ms":3604000,"frame_ms":3601500}` |

An interval is in milliseconds from where the file begins to play:
`start_ms` is of it and `end_ms` is the first millisecond that is
not, so its length is their difference and a player seeks to
`start_ms`. `frame_ms` is the time of the frame that was embedded
for a scene, which is of the scene: from `start_ms` and before
`end_ms`. An interval of no length is one too, the only one whose
end is of it: a frame alone, of which the file says when it is
shown and not for how long. A record whose end is before its start,
or whose frame is of another interval, has no source. The record has them as fields of those names, with
`modality`, and neither `start` nor `end`; its `format` is one of
`wav`, `mp3`, `flac`, `m4a`, `ogg`, `mp4`, `mkv`, `webm` and `mov`.
Since 2026-12-18 the library, the command and the MCP server say
such a record so; no reader gives one yet ([What is not done
yet](#what-is-not-done-yet)). `tests/index_interval.rs` has the
object and the line of each.

`format` is the reader that gave the record, and `text` for every
text whatever its `language` is: a file that has the name of a PDF
file and is a text has its lines, as
`{"path":"notes.pdf","format":"text","lines":[1,2]}`, and no page.
An index that an aildb before 0.4.0 made says `pdf` as the
`language` of such a text: until [a run reads the file
again](#an-index-of-another-version), a record of several lines is
said as the lines of a text all the same, and one of a single line
as a page, from which it cannot be told. A record of an index that is of no
directory has no `source`. The object has no byte of the file: the
file itself is [the original](#the-original-of-a-file) of `path`.

## What is not done yet

Opus, VP8, HEVC and AV1 are not decoded, and a video that is cut
gives nothing ([media.md](media.md)). A video in an index without
a model of images is not counted as a picture without one is. The
language of a recording is the one its
model hears, and no option names it. A chunk of speech does not
overlap the one before it.

A PDF file gives no record for a page that is a picture of text, and
a picture is not read for the letters it shows. A picture inside a
workbook, a document or a PDF file is not embedded.

## The data are not compressed

The text of a chunk is kept as it is. `make parts INDEX=FILE`
(`tools/parts.sh`, `examples/parts.rs`) prints the bytes of an index
by the kind of their part, and what the data of its records are when
they are compressed whole, which is more than a part that a search
reads one record of could be. On 2026-12-07, at the revision
`557128f` with the command of this commit, for the index of the
corpus `ail` of [evaluation.md](evaluation.md), 4326 records of 768
dimensions with the integers of 8 bits, it printed:

```
vectors 13289472
records 470017
data 2047907
integers 3322408
groups 379720
other 1243980
file 20753504
records 4326, segments 5
data of the records 2013259
data of the records, gzip -9 551926
data of the records, xz -9 448052
```

The data are a tenth of the file, and the best of the two would take
1.6 of its 20.8 million bytes away, less than a twelfth; without the
integers it is still less than a tenth of the 17.4 million. The
vectors are what an index is made of. For that a search would
decompress what it prints, and a file of the format would have two
kinds of data part, so the data stay as they are.

## What was checked

`tests/mixed_directory.rs` takes a directory of a text, a PDF file,
a workbook, a document of Word, a picture of PNG and one of JPEG
from its files to a result and back to a file, with the executable
and the engine of the tests, on Linux, Windows and macOS where the
workflow of a pull request runs it: the directory indexed and
checked; a query in the words of each file, of which `aildb search
--text` and the tool of `aildb mcp -d` give the same record, score
and source, the path written with `/` and the place that of the
format; a workbook that changed and a picture that went away, of
which one chunk alone is embedded; and the index compacted, moved
and left without its directory, of which a search by a vector says
the five sources and `aildb original` writes the five files with
their bytes and refuses the one that went away with status 3.

`tests/index_image.rs` indexes pictures of PNG and of JPEG with the
engine of the tests, whose model of images embeds the words that the
bytes of a picture have: one record each with the path, the format
and the size, found by words beside a text, with the bytes of the
picture as its original; a picture that changed or went away; a
model of texts that leaves the pictures out and counts them, also
in a run that reads nothing, and the index made anew for a model of
the other kind; an empty file and one of blank lines that have the
name of a picture, which are not counted, as a picture that is
written as a text or goes away is not any more; a picture that is written while the run embeds the
file before it, which has no record until the next run, one that
goes away then and is there again with the same bytes, which the
next run embeds and keeps the bytes of, with `--store off` too, and
one that stays away, which leaves the index; and 40
pictures of which a run that is told to end after 20 has published
16; a picture that the engine cannot read between a text and a
picture that it reads, which is said with its reason while the two
have their records, said again by a run that reads no file and asks
the engine for nothing, embedded when it is written as a picture
that is read, and out of the index when it is written as before;
and a picture that the model fails on, which ends the run with
status 7 and its path. `tests/cli_index.rs` gives the command `--projector`: the
records of the pictures and what `search --text` prints of one, the
projector kept for a run that names nothing, other bytes in its
file and the model named without it as another model, and a
projector that is not there, status 7 with the index as it was.
`tests/index_state.rs` has the configuration of the two versions
and the pictures that a list of the files names. For the most
tokens of a picture, the engine of the tests embeds that many of
the words of a picture: `tests/index_image.rs` indexes a picture of
81 words whose last word finds it at 576 and not at 64, has the run
that asks for 64 make the index anew and the runs after it, and a
refresh whose engine was opened with another number, keep 64 for a
picture that is new, has an engine that was loaded before another
run made the index anew for 576 not embed for it, 63 and 4097
refused with status 2, and an index of a model of texts keep
another number without a record made again. `tests/index_state.rs`
has a configuration of 576 written without the number and read as
one, and `tests/cli_index.rs` the option of the command.
`tests/index_image.rs` also checks `Texts::query_image` and
`index::read_picture`: a query picture of PNG or of JPEG finds a
similar picture of the index, non-picture bytes, corrupt bytes,
dimensions outside the bounds and files over the size limit end
with status 3, a missing file ends with status 4, and an index
without a model of images ends with status 7.

On 2026-12-15, on an Intel Core i7-12700H with 20 threads and
`--device cpu`, the executable of `cargo build --release` of the
commit that has this paragraph indexed the four pictures and two
texts of [a picture](#a-picture) with Qwen3-VL-Embedding-2B (Q4_K_M)
and its projector in 15.18 seconds and at most 3610700 KiB
(`/usr/bin/time`, once), wrote an index of 75856 bytes of which
`check` found nothing wrong, and `aildb original` wrote the picture
of 2000 by 1500 points with the bytes of the file. A run that named
the model without its projector made the index anew with the
records of the two texts and `"images_skipped":4`.

On 2026-12-16, on the same machine and with the same two files and
`--device cpu`, the executable of `cargo build` of the commit that
has this paragraph indexed a directory of a text of one line, a
picture of PNG of 224 by 224 points, the first 33 bytes of that
picture, its head, and the first half of its bytes: the run ended
with status 0 and two records, said the two files that are cut in
`skipped`, each as `it begins as a picture and is not read as one:
llama.cpp could not read an image: its bytes are no picture that it
reads`, and counted them in `passed_over`; a second run read no
file, embedded nothing and said the same two. Later on that day,
with the executable of `cargo build` of the commit by which the
engine reads the points of a picture itself
([embedding.md](embedding.md#a-model-of-images)), such a directory
gave the same counts and the same two files in both runs, and the
reason of the picture that is cut at half its bytes ended with the
words of the reader, `(outofdata)`.

`tests/index_extract.rs` asks which reader is chosen for a name and
the bytes a file begins with, and compares what the readers of a
text and of a PDF file give with what `chunk::cut` and `chunk::pdf`
give of the same bytes; the tests of the run and of the command were
not changed for the readers, and pass. It has the beginning of a
PNG and of a JPEG file under the name of each and of the other, and
ZIP packages that the test writes with the part of a workbook, of a
document and of neither, under both names.
`tests/index_xlsx.rs` reads workbooks that the test writes part by
part: sheets with a row and a cell that are empty, one that begins
at the cell C3, one without cells, numbers and texts; chunks cut by
their rows and by their bytes, with the headings in each and every
row in one of them; a row of more bytes than a chunk, whose pieces
give it back; headings and a name too long to repeat; a sheet of
the cells `A1` and `XFD2`, which is one chunk of the range
`A1:XFD2` and whose pieces by few bytes each have a part of the
cell, and rows with 8 and with 9 empty cells before one; and the
names of the columns up to `XFD`. `tests/cli_index.rs` indexes a workbook
beside a text of its name and a package that is none, compares the
fields and the data of a record, and runs again after a row was
added. On 2026-12-15, on the development machine, a run with the
engine of the tests of two workbooks that another program wrote,
with texts that the cells share, dates and formulas, gave 20
records and printed their rows with `search --data`; no figure of
it is kept.
`tests/index_original.rs` indexes a text of many chunks, a PDF
file, a workbook and a document beside four files that give no
record, and the index has the bytes of the four that do, which
`check` sums; a second run writes nothing; a file that changed, one
that went away, one that gives no record now and a new one leave
the originals of the files that have records, with their new bytes.
With `--store off` no byte of a file is in the index, and an index
made anew for the other choice has them or has none. An index from
which every original was taken, as one of aildb 0.3 has none, gets
them at the next run, which embeds only the file that changed; so
do one whose list names originals where the file has none, and one
that has an original of other bytes under a list of the rules 2.
`tests/index_original_ended.rs` has such an index of two files, the
original of the second of the bytes it had before and as many, and
a run that publishes after each original, by a point of the tests,
and is told to end at its first root: that root names the original
of the first file alone, the next run keeps the second and embeds
nothing, `aildb original` writes the bytes the file has, and the
run after it writes nothing. An
index as a run of aildb 0.3.2 leaves it that found one of three
files gone, or written with no byte, written by the test with the
library, names two originals after the next run, and after `compact`
its file has the bytes of those two and not the words of the third;
so does one that has bytes under a name its list has not. A
file that is written while its chunk is embedded, with another
length or the same, has no original after that run and has it after
the next. A text that is read in parts has its original, and a run
that leaves more than half of the file as originals it keeps no
longer compacts it. `tests/store_attachment.rs` has what a writer
puts, takes away and takes back, what `check` refuses of an
attachment, what a compaction keeps, and a reader written in the
test with the codec alone, which knows no attachment and finds the
root and the segments of a file that has them before, between and
after its segments. On 2026-12-15 the executable of aildb 0.3.2
that is installed on the development machine checked and searched
an index of two files with originals that this version had made,
with status 0, and compacted a copy of it, which `check` of this
version then refused and the next run of `index` mended.
`tests/cli_original.rs` indexes a workbook, a document and a text,
writes each with `aildb original`, moves the file of the index
elsewhere alone, removes the directory, and writes each again: the
bytes and their SHA-256 are those of the files as they were. It has
the line of each of the four cases of a file without bytes, of bytes
that were changed in the file of the index, and of a file that is
no index of a directory. It names the index as the file to write,
by its path and by a hard link to it in another directory: the
command ends with 2, the file has the bytes it had, and `check`
accepts it. On Unix it runs the command in a process that writes no
file beyond 1024 bytes, for an original of 12288: the status is 4, a
file that was there has the bytes it had, none is there where none
was, also through a symbolic link, and the directory has no other
file; with room for the bytes the file that the link names is
written, with the mode it had, and a pipe with a name is written
where it is and is a pipe still: it is read while the command
writes it an original of more than twice the bytes that the pipe
holds, which on Linux is what the system says of a pipe that was
asked to hold 4096. On Linux it names a file that is
not there through chains of 39, 40 and 41 symbolic links: the file
is made behind 39 and behind 40, as the system makes one that is
opened through them, and behind 41 the status is 4, the links are
as they were and no file is made.
`tests/index_skipped.rs` indexes a directory with a workbook, a
document and a picture that are read beside eleven files that are
not: a workbook and a document whose XML is cut, a package that is
cut, one of another kind, a file that begins as an encrypted one
does, a picture that ends, one of 70000 by 70000 points, one coded
without loss, one that has the name alone, and a workbook and a
picture of one byte more than is read, which are files of that
length with nothing written in them. The run gives the records of
the three, says each of the eleven with its reason, says them again
when it reads no file, says no more those that were mended or went
away, and says them again when the index is made anew. It expands
a package of a million bytes at the limit of that many and one
fewer, and one of which a byte of a part was changed. It indexes
two documents whose package is whole and whose XML ends after a
paragraph and after a table, beside one that is whole: the two
give no record and are said. And it indexes files with nothing
written after what they begin with, of 1048576 bytes and of one
more, under the name of a document with the first bytes of a file
of Office that is no package and under the name of a PDF file with
bytes of nothing: the four are said, each pair with one reason, a
run that reads no file says them again, and one that is written as
a text is read and said no more. And it indexes files that are
nothing under each of the two names of a package, one of them of
more than 1048576 bytes, and files of more than 268435456 bytes
that begin as a package under each: the first are said with the
format that the end of their name says, the others as a package of
Word or of Excel, and no reason of a file named `.docx` says
`xlsx`. `tests/index_extract.rs` asks the two reasons of the
library for a name of every format.
`tests/index_picture.rs` reads the size of the head of a PNG and of
a JPEG file, cut at every byte of it, of the kinds that are not
read, and at the limit of the points.
`tests/index_readers.rs` indexes a directory with a file of each
format: a second run reads none and writes nothing, a workbook and a
document that are written again leave no record of what they were,
and neither does a file that went away or that is no workbook any
more. It makes the index what aildb 0.3.2 would have left, the
rules 2 with no reader named and no record of the two files, and a
run gives their records and reads the text and the PDF file not at
all; and it gives a reader of the list a smaller number, after
which the files it names are embedded again, once.
`tests/index_docx.rs` reads documents that the test writes part by
part: headings in a style that is called `Ttulo1` and named
`heading 1`, by a level of the outline and, without the part of the
styles, by the identifier of a style; a hyphen at which no line is
broken within a run and between two, runs that are one word, a
hyphen at which a line may be broken, a text box between two runs,
one of two paragraphs and one of nothing, and such a hyphen in a
run that was deleted; styles named `HEADING 9`,
`Title` and `title`, which are headings, and `Heading Notes`,
`heading 10`, `heading 0` and `heading 1 Char`, which are none, with
the paragraph of one of them under the heading before it; styles
whose identifier says a heading and whose name another, and a part
of the styles that names no heading, where a level of the outline
alone makes one; runs with a tab, a line break and
references; a heading that was made text of the body while the
changes are kept, by its style and by a level of the outline, and
a text that was made a heading; a text that was deleted, the code of a field, a text
box with what is kept for an older program, a cell of two
paragraphs, a table within a cell, a row and a table of nothing; a
row of the data and a first row that were deleted while the changes
are kept, a table of which every row was, and a row whose former
properties alone say so; a column that was deleted so beside two
that are kept, of which the text of no chunk has a word, a cell
whose former properties alone have the mark, a table within a cell
that was deleted, and a row and a table of which every cell was; a
table in a text box with a cell and a row that were deleted, of
which the paragraph and its chunk have no word, the same table in
the body and in a box, a box whose table has nothing left and one
with paragraphs around its table, a table within a cell of the
table of a box, a box with such a table in a cell of a table of
the body and in a cell that was deleted, and a heading beside a
box whose cell has the style of one; a
package that is no document, XML that does not end, within a
paragraph, after one, after a table and after the body, and XML
that ends and has another root or no body. It cuts them
under their headings, a heading with nothing under it, a table
under one and two tables that follow one another among them, by
the lines and by the bytes of a chunk, and a paragraph of more than
a chunk, whose pieces give it back; and a heading of more than half
of a chunk above paragraphs, above a table and above both, which
one chunk has and no other, repeated where the chunk is longer, and
one of more than a chunk, whose pieces give it back; and a table of
several chunks under such a heading, each of which begins with the
headings of its columns as under no heading and says the whole
heading in its place, two tables after paragraphs of the same
section, the heading above the headings of the columns where the
chunk is longer, and headings of columns of more than half of a
chunk, which are a row as any other; and the bound itself, headings
of columns and a heading of 32 bytes and of 33 with their line feed
in a chunk of 64, of which the first are repeated and the second
are not.
`tests/cli_index.rs` indexes a
document beside a text of its name and compares the names, the
fields and the data of its records. On 2026-12-15, on the
development machine, a run with the engine of the tests of two
documents that another program wrote gave 45 records, with the
headings of their sections and the rows of their tables in what
`search --data` printed; no figure of it is kept.
`tests/index_pdf.rs` cuts a PDF file that the test writes byte by
byte, files of which a page cannot be read, draws a form within
itself, names one there that it does not draw, or is its own
parent, and files that are none, and has the numbers of the pages
that were not read beside the chunks. `tests/index_partial.rs` runs
the index of a directory with such files: a run says the pages, a
run that reads no file says them still, a file written with those
pages read is said no more, nor is one that went away, and an index
made anew for another model says them again; a page without text is
none of them. A run that is ended while it makes the index anew
says the files, the records, the originals and those pages of the
index that is published, the one of before until its first batch.
`tests/cli_index.rs` has them in the line of the
command, and `tests/index_upgrade.rs` an index as aildb 0.3.1 wrote
it, whose PDF files are read for them and not embedded. It makes an
index what aildb 0.3.2 and 0.3.1 would have left of PDF files
without a record, one whose page has no text, one with such a page
and a page that is not read, one that cannot be read and one that
has the name alone: the run reads the four again and embeds
nothing, and what the index then says of its rules, its readers,
those pages and the files that are not read is what the index said
when it was made by this version. And it writes an index again as
an aildb before 0.4.0 left it of two texts that have the name of a
PDF file, of two lines and of one, beside a PDF file: the records
of the texts say `pdf`, the source of the first is its lines and
that of the second a page, and the run embeds the two again, keeps
the records of the PDF file, and leaves the three sources as an
index that is made now has them.
`tests/index_chunk.rs` has two headings kept with the paragraph
under them where six lines are a chunk, the same text cut as before
with no least number, 15 words and signs that are not enough and 16
that are, and a text of single words that the limits cut.
`tests/index_upgrade.rs` writes an index again as the reader of
texts of the number 2 left it, of a text with headings, two texts
without, a text of more than 1 MiB with headings at its beginning,
one without, and a PDF file: the run embeds again the two texts
that are cut otherwise and nothing else, leaves the records that an
index made now has, and the run after it reads nothing. It also
writes an index again as the readers of pictures of the number 1
left it, with another vector for a picture, and puts a file of the
same bytes beside it: the run embeds every picture that the engine
reads, the two have the score that an index made now gives them,
and the run after it does nothing; and in an index whose model
embeds no image the picture is read and the engine is asked for
nothing. And it writes an index again as the reader of JPEG of the
number 2 left it, with the record of a file whose table after the
frame says a length of one byte less than it has: the run reads the
two files of JPEG, embeds the one that is a picture, takes the
record of the other out and says it among `"skipped"`, reads
neither the picture of PNG nor the text, and the run after it does
nothing.
`tests/index_chunk.rs` cuts texts that are read 1, 7 and 64 bytes at
a time and compares the chunks with those of the whole text, lines of
more bytes than the limit and characters of several bytes among
them. `tests/cli_index.rs` indexes a text of 3 MiB, which is more
than two segments of chunks, beside a file of 2 MiB that is no text
by a byte of its second half, compares the data of every record with
the chunk it is of, and runs again after the file grew and after it
went away; `tests/index_upgrade.rs` gives a run the list of the
files as aildb 0.3.0 wrote it, with a long text that was passed over
and a PDF file, and ends a run between the two; `tests/index_parts.rs` gives a file of three segments
to an index of 65534 and finds the error and no chunk embedded;
`tests/index_memory.rs` indexes a text of 48 MiB under `ulimit -d
24000`, once named as a text and once as a PDF file;
`tests/index_uncut.rs` compares `bytes` with the length of a file
that is not cut, for a run that publishes and for one that writes
nothing; `tests/index_taken.rs` has another run write the index as
soon as a run that was ended, or that compacted, lets go of it, and
finds the `bytes` of the index that the line counts, and has a run
and a writer of a new file ask for the index as the compaction
begins, which are both refused; `tests/index_stop.rs` ends a run within such a file,
and `tests/index_rewritten.rs` writes a byte that no text has into
one while its second segment is embedded, and puts a directory in
the place of one when the file before it is published.
`tests/index_chunk.rs`, `tests/index_tree.rs` and
`tests/index_state.rs` are of the cut, of the files that are taken
(a walk, links, a work tree of git made by the test, names beyond
ASCII and a path of more than 260 bytes) and of the two sections.
`tests/cli_index.rs`, `tests/cli_search_text.rs`,
`tests/cli_search_image.rs` and `tests/index_query_race.rs` run the
commands and concurrent-rebuild checks with the engine of the
tests, and `tests/kill_index.rs` ends
a run at the stop points of a publication and after a part was
published.

By hand on 2026-12-06, with the GGUF of nomic-embed-text and the
executable of `cargo build --release`: the six documents of `docs/`
at that day were 50 records in a file of 205608 bytes, a second run
embedded nothing, and searches in words found the sections that
answer them.

By hand the same day: fifteen PDF files of other repositories on the
machine, the fixtures of a PDF reader and the release notes of a
program, were 205 records, four of the files gave none, and a search
in words found pages of the release notes.

`make pdfs DIR=DIRECTORY` (`tools/pdfs.sh`, `examples/pdfs.rs`) says
which PDF files give no record and whether another reader takes more
of them. It cuts every file under the directory whose name ends with
`.pdf` as a run does and counts the files by what came of them, and
gives each to `pdftotext` of poppler, for at most 30 seconds: a
reader has a text of a file when it gave 16 characters of it that
are no white space. A file that was not read is given to the crate
once more, and counted by how that ended. It prints no name of a
file. On 2026-12-09, at the revision `5533174` with the command of
this commit and `pdftotext` 26.01.0, for the home directory of the
development machine, whose PDF files are those of repositories, of
programs and of documents:

```
546 files named as PDF files

| what came of a file | files | pdftotext has a text | characters | of pdftotext |
|---|---|---|---|---|
| chunks | 407 | 402 | 8199165 | 8238181 |
| read, no chunk | 57 | 1 | 0 | 27 |
| not read | 75 | 17 | 0 | 1326789 |
| no PDF file | 7 | 0 | 0 | 0 |
| too large | 0 | 0 | 0 | 0 |

15216 chunks of 5143 pages

| how the reader ended on a file not read | files | pdftotext has a text | of pdftotext |
|---|---|---|---|
| error: PDF error: decryption error: the supplied | 2 | 0 | 0 |
| panic: MediaBox | 63 | 7 | 448 |
| panic: called `Option::unwrap()` on a `None` val | 1 | 1 | 254874 |
| panic: index out of bounds: the len is 0 but the | 2 | 2 | 1069906 |
| panic: required | 7 | 7 | 1561 |
```

Of the files that give chunks the two readers take the same text
within one character in two hundred. A file that is read and gives
no chunk is one of pictures or of no text at all: the other reader
has a text of one of 57, and of 27 characters, so no reader of text
takes more of them, and one that reads the letters of a picture
would. Of the 75 that are not read, 63 end at a page that has no
`MediaBox`, and the other reader has a text of 7 of those, 448
characters in all; 2 ask for a password. What another reader takes
and this one loses is three files, where the crate ends on a font or
a string it does not expect: 1,324,780 characters, against the
8,199,165 that were taken. The reader stays the crate, since another
one is another program to install or another language to link; those
three are faults of the crate to be mended in it.

Since 2026-12-13 a file is read page by page, and a page the reader
ends on loses only itself. The same command on 2026-12-14, at the
revision `f48a461` with `pdftotext` 26.01.0, for the same home
directory as it was that day, with other files than on 2026-12-09:

```
511 files named as PDF files

| what came of a file | files | pdftotext has a text | characters | of pdftotext |
|---|---|---|---|---|
| chunks | 404 | 399 | 9405924 | 9445109 |
| read, no chunk | 101 | 6 | 0 | 347 |
| not read | 0 | 0 | 0 | 0 |
| no PDF file | 6 | 0 | 0 | 0 |

17406 chunks of 6207 pages

| how the reader ended on a file not read | files | pdftotext has a text | of pdftotext |
|---|---|---|---|
```

No file is one that is not read: a file of which no page can be
read is now one that is read and gives no chunk. What the other
reader takes and this one loses is 347 characters in 6 files,
against 1,326,789 in 17 before, and 9,405,924 characters are taken.
One of the files, a fixture of a PDF reader, has a form that is
drawn within itself: the first run of this count ended there with
the stack of its thread, which is why such a page is not read. At
the revision `ba4c8ca`, where a page was left out for every form
its resources name, drawn or not, the same count had 393 files with
chunks and 91,147 characters that only the other reader took.

By hand on 2026-12-13, at the revision `ba4c8ca` with the executable
of `cargo build --release`, the GGUF of nomic-embed-text v1.5
`Q4_K_M` and the 20 threads of an Intel Core i7-12700H: a directory
of a manual of 409 pages as a PDF file of 14,372,917 bytes, which
gave no record before, and of the same manual as a text of 1,147,242
bytes, which was over the limit there was. The run printed

```
{"files":2,"records":1962,"added":2,"changed":0,"removed":0,"unchanged":0,"embedded":1962,"passed_over":0,"rebuilt":false,"compacted":false,"git":false,"bytes":8074984}
```

in 4 minutes 20 seconds, and a search in words found pages of the
PDF file and lines of the text. With the engine of the tests
(`--features fake-embedder`, `-m fake:8`) a text of 200 MiB was
205,826 records in a file of 235,049,792 bytes, in 13 seconds; the
same run gave the same line under `ulimit -d 100000`, a limit of the
data of the process that is less than half of the file.

By hand on 2026-12-14, an index that aildb 0.3.0 made, the
executable of its release with a card, of a directory of a text of
20 bytes and one of 1,380,007: it printed `"records":1` and
`"passed_over":1`. The executable of `cargo build --release` at the
revision `faced72`, with no option, then printed

```
{"files":2,"records":1537,"added":0,"changed":1,"removed":0,"unchanged":1,"embedded":1536,"passed_over":0,"rebuilt":false,"compacted":false,"git":false,"bytes":6335968}
```

and a second run of it `"unchanged":2` and `"embedded":0`. A search
in words by aildb 0.3.0 of the index so written found the short
text.
