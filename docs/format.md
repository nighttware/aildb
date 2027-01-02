# The file of an index

An index is one file. It is written once, by `aildb build` or the first
`aildb index`, and after that it is only added to at its end: a
publication appends what is new and a root that says what the index now
is, and nothing that was written is changed. `aildb compact` writes the
file again without what no root names any more and puts it in the place
of the old one. This page is the format, versions 1 and 2. They differ
in what an index keeps of its [attachments](#attachments) and in
nothing else: version 2 may have them compressed, and may have one
block for several that are equal. A file has one version for as long
as it is appended to, and another only by being written again. aildb
0.3 and 0.4 read version 1 alone, and refuse a file of version 2 by its
header, before they read or write anything else of it.

A program that reads a file checks what [Validation](#validation) asks
before it uses a byte of it.

## Layout

Every number is an unsigned integer, little-endian, unless it is said
to be signed or a binary32 or binary64 of IEEE 754, which are
little-endian too. The file is a header of 32 bytes and then blocks,
one after another with nothing between them. A block is a block header
of 32 bytes and a body whose length is a multiple of 8, so every block
and every part of one starts at a multiple of 8.

| Part | Starts at | Bytes |
|---|---|---|
| header | 0 | 32 |
| block | 32 | 32 and its body |
| block | the end of the block before | 32 and its body |

There are two kinds of block. A **segment** has records and their
vectors. A **root** names the segments that the index is made of and
the records of them that were taken out, and carries the sections,
bytes with a name that the command which wrote the file keeps there.
A file has at least one root. A block of the kind of a segment that
has no head is an **attachment**, bytes with a name that the index
keeps beside its records ([Attachments](#attachments)).

## Header

| At | Bytes | Value |
|---|---|---|
| 0 | 8 | `89 41 49 4C 44 42 0D 0A`, the byte 0x89, `AILDB`, a carriage return and a line feed |
| 8 | 4 | the version, 1 or 2 |
| 12 | 4 | the dimension, the number of elements of every vector, 1 to 65536 |
| 16 | 4 | the measure: 0 `cosine`, 1 `l2`, 2 `dot` |
| 20 | 4 | 0 |
| 24 | 4 | the CRC-32 of the bytes 0 to 23 |
| 28 | 4 | 0 |

## Block header

| At | Bytes | Value |
|---|---|---|
| 0 | 4 | `41 42 4C 4B`, `ABLK` |
| 4 | 4 | the kind: 1 a segment or an attachment, 2 a root |
| 8 | 8 | the length of the body, a multiple of 8 |
| 16 | 8 | the length of the head, the first bytes of the body, at most the length of the body |
| 24 | 4 | the CRC-32 of the head |
| 28 | 4 | the CRC-32 of the bytes 0 to 27 of this block header |

The head is what a reader checks of a block before it uses it: the
whole body of a root, and of a segment the table that says where its
parts are and what the CRC-32 of each is.

## Segment

The head of a segment:

| At | Bytes | Value |
|---|---|---|
| 0 | 8 | the number of records, at least 1 |
| 8 | 4 | the number of parts |
| 12 | 4 | 0 |
| 16 | 24 for each part | the parts |

and a part in it:

| At | Bytes | Value |
|---|---|---|
| 0 | 4 | the kind of the part |
| 4 | 4 | the CRC-32 of its bytes |
| 8 | 8 | where it starts, counted from the start of the body, a multiple of 8 |
| 16 | 8 | its length in bytes |

The parts are in the table in the order of their kinds, each kind at
most once, and in the body in the same order: the first starts where
the head ends, each next one at the first multiple of 8 at or after the
end of the one before, and the body ends at the first multiple of 8 at
or after the end of the last. The bytes between two parts are zeros.

| Kind | Part | Is it there |
|---|---|---|
| 1 | vectors | always |
| 2 | records | always |
| 3 | data | if the data of a record are kept |
| 4 | integers | if the vectors are kept as integers of 8 bits too |
| 5 | groups | if the records are in the order of groups |

### Vectors

The vector of each record in the order of the records, each element a
binary32, so `4 * dimension * records` bytes. Every element is finite.
In a file of the measure `cosine` every vector has the length 1, as
near as binary32 has it: `build` divides a vector by its length before
it stores it ([Scores](#scores)), and the sum of the squares of its
elements, computed in binary64, is within 0.00001 of 1. In a file of
the other measures a vector is stored as it was given.

### Records

A record is a name and fields, and a field is a key and a value that is
a text, an integer or a real number. The part is three things one after
another:

1. The keys of the segment: their number in 4 bytes, and for each its
   length in 2 bytes and its bytes; then zeros to the next multiple
   of 8. A key is 1 to 255 bytes of UTF-8. The keys are distinct and
   in the order of their bytes.
2. The offsets: one of 8 bytes for each record and one more. The
   record `i` is the bytes from the offset `i` to the offset `i + 1`
   of what follows. The first is 0, none is less than the one before,
   and the last is the length of what follows.
3. The records. One is the length of its name in 2 bytes, the name,
   the number of its fields in 2 bytes, and the fields:

   | Bytes | Value |
   |---|---|
   | 2 | the key, its place among the keys of the segment, from 0 |
   | 1 | the type: 1 a text, 2 an integer, 3 a real number |
   | as the type says | a text: its length in 4 bytes and its bytes; an integer: 8 bytes, signed; a real number: a binary64, finite |

   A name is 1 to 65535 bytes of UTF-8, and a text is UTF-8. The
   fields of a record are in the order of their keys, and a key is in
   a record at most once. A record ends where its last field ends.

Names need not be distinct.

### Data

The data of a record are bytes that a search gives back with it: the
text that was embedded, for one. The part is the offsets, as in the
records part, and the bytes. A record that has no data has two equal
offsets.

### Integers

The vectors again, each element as a signed integer of 8 bits, for a
search to read before it reads the vectors
([Scores](#a-search-through-the-integers)). The part is the scale, a
binary32, four bytes of 0, and one byte for each element of the
vectors, in their order: `8 + dimension * records` bytes.

The scale is the largest magnitude of an element of the vectors of the
segment, or 1 if every element is 0. The integer of an element `x` is
`x / scale * 127`, computed in binary32 and rounded to the nearest
whole number, halves away from 0. So an element is within half a step
of its integer times the step, the step being the scale over 127.

The part says nothing that the vectors do not say: `check` computes it
again from them and compares.

### Groups

In a segment with this part the records are in an order in which
records whose vectors lie near each other are together: the segment is
cut into groups, each a run of records, and the part has the mean,
the radius and the spread of each. A search uses them to read less of
the segment
([What a search may leave out](#what-a-search-may-leave-out)).

| Bytes | Value |
|---|---|
| 4 | the number of groups, 1 to 65536 and at most the records |
| 4 | the number of entries of the table, at most the groups |
| 8 for each group and 8 more | the first record of each group, and after the last the number of records |
| 4 for each group | the radius of each group, a binary32 |
| 4 for each group | the spread of each group, a binary32 |
| 8 for each entry | the table: a number of probes in 4 bytes and a share, a binary32 |
| `4 * dimension` for each group | the mean of each group, binary32 |

A group has at least one record: the firsts rise, from 0. The radius
is a finite number of 0 or more, and no record of the group is farther
from the mean than it, the distance being the Euclidean one computed
in binary64 from the stored elements. For the measure `cosine` that is
the distance of the normalized vectors.

The spread says how far apart the records of a group lie: it is the
mean of the squares of those distances, over every record of the
group, a finite number of 0 or more. `check` computes it again from
the vectors and accepts one that differs from its own by at most a
thousandth of it. A search by a share reads it with the measure `l2`,
and with `dot` for a share below 0.99
([What a search may leave out](#what-a-search-may-leave-out)); the
part has had it since 2026-12-09, and a file with groups that was
written before is not valid.

The table says what `build` measured: with that many probes, the share
of the ten nearest records of a query that were in the groups a search
with probes takes. Its numbers of probes rise, from at least 1 to at
most the groups, and its shares do not fall and are 0 to 1. The
queries of the measurement are at most 64 records of the segment
itself, so the table says what a query that is like the records
finds; for a query that is unlike them a search by a share reads
more groups than the table says
([What a search may leave out](#what-a-search-may-leave-out)).

How `build` cuts a segment into groups is no part of the format: any
groups that hold what is said here are valid.

## Root

The whole body of a root is its head.

| At | Bytes | Value |
|---|---|---|
| 0 | 8 | the sequence: 1 in the first root of a file, and in each later one 1 more than in the root before |
| 8 | 8 | the number of records of the index: those of its segments less those taken out |
| 16 | 4 | the number of segments |
| 20 | 4 | the number of sections |
| 24 | | the segments, then the sections |

A segment in a root:

| Bytes | Value |
|---|---|
| 8 | where its block header starts in the file |
| 8 | the number of its records |
| 8 | the number of ranges taken out |
| 16 for each range | the first record of the range, from 0, and how many records it has, at least 1 |

The segments are in the order they are in the file, and each is a whole
block of the kind 1 that ends before the root starts. The ranges of a
segment are in order, and each starts after the end of the one before
and at least one record further. They do not take out every record of
the segment: such a segment is left out of the root.

A section:

| Bytes | Value |
|---|---|
| 2 | the length of its name |
| the name | 1 to 64 bytes, each a lower-case letter of ASCII, a digit or `-` |
| | zeros to the next multiple of 8 |
| 8 | the length of its bytes |
| its bytes | |
| | zeros to the next multiple of 8 |

The sections are in the order of their names, which are distinct. What
is in a section is the business of the command that writes it; this
format gives it a place and a CRC-32.

An index of no records is a root with no segment.

## Attachments

An attachment is bytes with a name that an index keeps whole, as the
index of a directory keeps the bytes of each file its records were
made of ([index.md](index.md#the-original-of-a-file)). It is no part
of a record and no search reads it.

Its block has the kind 1, a head of no byte, whose CRC-32 is 0, and
a body that is the bytes and zeros to the next multiple of 8. In a file
of version 2 what is stored in the body is the bytes or [their
frames](#the-frames-of-an-attachment), and the zeros are after that. A
segment has a head of 64 bytes at least, so no block is both. The
root names no attachment among its segments.

The section `attachments` of the root names them:

| Bytes | Value |
|---|---|
| 8 | the number of attachments |
| | the attachments |

and an attachment in it, in version 1:

| Bytes | Value |
|---|---|
| 2 | the length of its name |
| the name | 1 to 65535 bytes of UTF-8 |
| | zeros to the next multiple of 8 |
| 8 | where its block header starts in the file |
| 8 | the number of its bytes |
| 4 | the CRC-32 of its bytes |
| 4 | 0 |

and in version 2:

| Bytes | Value |
|---|---|
| 2 | the length of its name |
| the name | 1 to 65535 bytes of UTF-8 |
| | zeros to the next multiple of 8 |
| 8 | where its block header starts in the file |
| 8 | the number of bytes that are stored in the block |
| 8 | the number of its bytes |
| 4 | the CRC-32 of what is stored |
| 4 | the CRC-32 of its bytes |
| 4 | the form of what is stored: 0 the bytes, 1 their frames |
| 4 | 0 |

With the form 0 the two numbers are equal, and the two CRC-32. A form
that is not known is refused: no reader gives what is stored for the
bytes.

The attachments are in the order of the bytes of their names, which
are distinct. Each is a whole block of an attachment that ends
before the root starts, whose body is as long as what is stored needs.
In version 1 no two are the same block. In version 2 several may be,
and then all that the table says of them but the name is the same: the
block is in use for as long as one of them is named, and the others
lose nothing when one is replaced or taken away. A root with no attachment has no such
section. A block of an attachment that the root does not name is not
used, as a segment that it does not name: an attachment is replaced
and taken away by a root that names another block or none, and
`compact` leaves its bytes out.

### The frames of an attachment

The form 1 is the bytes of the attachment cut into frames, each
compressed alone, so that any of them is read without those before it:

| Bytes | Value |
|---|---|
| 4 | the bytes of the attachment that a frame has, 65536 to 8388608 |
| 4 | the number of frames, at least 1 |
| 8 for each frame | where the frame ends, counted from the start of the first |
| | the frames, one after another |

Every frame has that many bytes of the attachment but the last, which
has those that are left, at least 1: the number of frames is that of
the bytes over that of a frame, rounded up, and an attachment of no
byte is stored as it is. The ends rise, and the last is where what is
stored ends. A frame is one frame of Zstandard (RFC 8878) without a
dictionary, with nothing before or after it, that decodes to exactly
the bytes its place asks for. A reader gives the decoder room for
those and no more, whatever the frame says of its length.

How a writer chooses the form, the bytes of a frame and the level of
the compression is no part of the format
([index.md](index.md#the-original-of-a-file)).

### Why an attachment is no kind of its own

The attachments are a block of the kind 1 and a section, and not a
kind and a field of their own, for the readers that were written
before them. A reader goes from block to block and stops at the
first whose kind it does not know
([Which root a reader takes](#which-root-a-reader-takes)): behind a
block of a new kind aildb 0.3 would find no root, or an older one,
and its writer would cut the file there. It passes a block of the
kind 1 that no root names as a segment, and keeps the bytes of a
section it does not know. So aildb 0.3 opens, checks and searches a
file of version 1 with attachments. It does not keep them: its `compact` writes
the section as it was and none of the blocks, and a run of its
`index` leaves the attachment of a file that changed, or of one
that went away, as it was. So a writer of this version leaves out
of its next root the attachments that the file has not where the
root says, and `check` says the first of them; and a run of
`aildb index` leaves out those of the paths of which its list has
no record ([index.md](index.md#an-index-of-another-version)).

What version 2 has more could not be a section or a form in version 1
for the same reason: that compaction would keep a table of blocks that
are not there, and one that reads the table of version 1 would take
what is stored for the bytes.

## Which root a reader takes

A reader goes from block to block from the byte 32. A block is whole
when its header has its own CRC-32, a kind that is known and lengths
that the rules above allow, and its body ends at or before the end of
the file. The reader stops at the first block that is not whole or at
the end of the file. Of the roots it passed it takes the last whose
head has the CRC-32 that the block header says. The index is what that
root says, and what is in the file after it is not used.

So an append that was cut short, which leaves a block without its end
or a segment that no root names, leaves the index as it was, and the
next writer cuts the file at the end of the root in use before it
appends ([durability.md](durability.md)). A file in which no root is
found is not valid.

## Integrity checks

The CRC-32 is that of IEEE 802.3 (the polynomial 0x04C11DB7 reflected,
start and final XOR 0xFFFFFFFF), which zlib computes.

It covers every byte that is used but the zeros between parts, which
are checked to be zeros: the header and each block header sum
themselves, the head of a block is summed in its block header, and
each part of a segment in the head.

Who checks what:

- A **search** checks the header, the block headers it passes, the
  head of the root it takes, with the section of its attachments,
  and the head of each segment of that root. It does not sum the parts: it would read the whole file for
  a search that is to read little of it. Whatever it reads of a part
  it reads within the bounds of that part, so a part that was damaged
  gives a wrong answer or the status 3 and never a read outside the
  file.
- **`aildb check`** sums every part and every attachment too, and
  checks everything under [Validation](#validation).
- Whoever reads an **attachment** sums its bytes against the CRC-32
  that the root has of them: the reader gives them as they are, or as
  its frames decode to. No search decodes a frame.
- A **writer** checks what a search checks before it appends, and
  `compact` what `check` checks before it replaces the file.

That a search does not sum the vectors is a choice that waits for
review.

## Validation

`check` accepts a file when all of this holds, and says the first thing
that does not:

1. The header: the magic, the version, a dimension and a measure in
   their ranges, the zeros, the CRC-32.
2. A root is found.
3. The root in use: its segments and sections as [Root](#root) says,
   nothing after the last section but zeros to the multiple of 8, and
   the number of records equal to that of the segments less the
   ranges.
4. Each segment of that root: the head as [Segment](#segment) says,
   its number of records the one the root says, the CRC-32 of each
   part, the zeros between the parts, the length of the vectors, every
   element finite, for the measure `cosine` every vector of the length
   1 within the tolerance, the integers equal to those the vectors
   give, the groups as [Groups](#groups) says with every record within
   the radius of its group, every mean finite and the spread of each
   group that of its records, every key, name, text and real number
   as [Records](#records) says, and the offsets of the records and of
   the data.
5. Each attachment of that root as [Attachments](#attachments)
   says: its block where the root says, the CRC-32 of what is stored,
   the zeros after it, and for frames that each decodes to its bytes
   and that those have their CRC-32. A block that several name is
   checked once.
6. The roots before the one in use have sequences that rise by 1 up
   to it.

`check` also says how many bytes after the root in use the file has.
They are no fault: a writer leaves them when it is interrupted.

## Scores

The score of a record for a query is computed from the query, as
numbers of binary32, and the vector of the record as it is stored.

**The length of a vector** is the square root of the sum of the
squares of its elements, each made a binary64 and the sum taken in
binary64 in the order of the elements. A vector is normalized by
dividing each element, as a binary64, by that length and rounding the
quotient to binary32.

**A sum of terms**, one term for each element, is taken in binary32 in
16 partial sums: the term of the element `i`, counted from 0, is added
to the partial sum `i mod 16`, in the order of the elements, each
partial sum starting at +0. Then, with `p` for the partial sums:
`a[j] = p[j] + p[j + 8]` for `j` from 0 to 7, `b[j] = a[j] + a[j + 4]`
for `j` from 0 to 3, and the sum is `(b[0] + b[2]) + (b[1] + b[3])`.
Every product, difference and addition is one operation of binary32,
rounded to nearest with ties to even, and none is fused with another.
So a score has the same bits on every machine.

| Measure | The term of an element | The score | Nearer is |
|---|---|---|---|
| `cosine` | the product of the element of the normalized query and the stored element | the sum | higher |
| `dot` | the product of the element of the query and the stored element | the sum | higher |
| `l2` | the square of the difference of the two elements | the square root of the sum, in binary32 | lower |

The records of a result are in the order of the sums, nearest first;
for `l2` that is the order of the sums before their square roots. Of
two records with equal sums the one that is earlier in the index comes
first: the one in the earlier segment of the root, or the earlier of
one segment.

The cosine of this page differs from the cosine of the vectors as they
were given by the rounding of the stored elements to binary32, about
1e-7.

### A search through the integers

In a segment that has integers a search need not score every record
from its vector. The result is the same records with the same scores:
the integers only decide which vectors are read.

For each record the search computes from the integers the least and
the most that the record can be far from the query, in the order of a
result. With `h` for half a step, a thousandth more than the scale
over 254, and `r` for the rounding of a sum,
`2 * (dimension / 16 + 8) * 1.2e-7`:

- For `cosine` and `dot`, the product `p` of the query and the
  integers times the step differs from the true product by at most
  `s`, the sum of the magnitudes of the elements of the query times
  `h + r * scale`. The record is at least `-p - s` and at most
  `-p + s` far.
- For `l2`, the distance `d` of the query and the integers times the
  step differs from the true distance by at most `s`, the square root
  of the dimension times `h`. The record is at least
  `d * (1 - r) - s` and at most `d * (1 + r) + s` far.

A search for `k` records takes the `k`-th smallest of the mosts, over
every record that passed the filters. A record whose least is above
it has `k` records nearer than itself and is not scored. Every other
record is scored from its vector as [Scores](#scores) says, and the
result is taken from those. With fewer than `k` records every one is
scored.

Where groups are read after others, the `k`-th record found in those
before is scored already, and how far it is bounds the rest too, if
that is less than the `k`-th of the mosts. With `l2` it is its
distance, as the least and the most are, and not the square of it.

### What a search may leave out

In a segment that has groups a search need not read every group.

**A search that is exact** leaves a group out when no record of it
can be in the result. With `m` for the mean of a group, `radius` for
its radius and `r` for the rounding above: for `l2` no record of the
group is nearer to the query than the distance of the query and `m`
less `radius`, and for `cosine` and `dot` none has a greater product
with the query than the product of the query and `m` plus the length
of the query times `radius`, each bound made wider by `r`. The search
reads groups in the order of their bounds until it has `k` records,
and then every group whose bound is not above the `k`-th of them. The
result is the same records with the same scores as without groups.

**A search with probes** (`--probes N`) reads, of each segment with
groups, the `N` groups whose means are nearest the query, by the
distance for `l2` and by the product for `cosine` and `dot`, and no
other. A segment without groups is read whole. The result may miss
records.

**A search with a share** (`--recall SHARE`) reads first, of each
segment with groups, the fewest groups for which the table of the
segment has at least that share, every group if no entry has it, in
the same order. They are never fewer than 6, or than an eighth of the
groups of the segment, rounded down, where that is less; and with
`dot` and a share below 0.99 no more than 64. While those hold fewer
than `k` records, the next groups in the order of their means are
read with them. Then it reads on where the query asks for it, by where
the records of a group are expected and by a scale of how much they
differ in it.

For `cosine` and `dot` a record is expected at the product of the
query and the mean of its group, and the scale is the length of the
query times the radius. With `dot` and a share below 0.99 the scale
has, in place of the radius, the root of the product of the radius and
of the root of the spread of the group: where the lengths of the
records differ, the radius is that of the longest alone. For `l2` the mean alone does not say where the
records are: the squared distance of the query and a record is that of
the query and the mean, plus the squared distance of the record and
the mean, less twice the product of what the query and the record are
away from the mean. A group whose records lie far apart has a mean
that is nearer to a query than its records are. So a record is
expected at the squared distance of the query and the mean plus the
spread of the group, which the groups part says ([Groups](#groups));
and the scale is twice the root of the squared distance of the mean
times the spread.

Each of the `k` nearest records found so far is nearer than expected,
which with a product is that the product is greater, by a share of the
scale of its own group; a group whose scale is 0 is not counted. Let
`s` be the greatest of those shares, and never less than the root of
`ln(n) / d`, for the `n` records of all the segments, removed ones
too, and their dimension `d`: about what the nearest of the records of
a group would have if they lay about its mean in every direction
alike. It is taken `1.1 + 3.75 * (SHARE - 0.95)` times as great, never
less than it was and at most 1: 1.1 times for the share 0.95 and 1.25
times for 0.99, and with `dot` never less than 1.25 times.

A group that was not read may hold one of the nearest if a record that
is nearer than expected by `s` times its scale is not farther than the
`k`-th record found. Of those groups, of every segment together, the
ones for which such a record is nearest are read, in steps; before
each step `s` and the `k`-th record are taken again from all that was
read.

The first step has 64 groups, and each step after it twice as many as
the one before. Where the segments have together more groups than the
square root of all their records, removed ones too and 65536 at most,
which is the number that one segment of them is given, the first step
has as many times more.

The search ends when no group may hold one of the nearest. For a share
below 0.99 it also ends after a step that changed none of the `k`
nearest, and for 0.99 or more with `l2` after two such steps in a row.
A step does not count for that while fewer than `k` records are found,
nor if none of its records passes the filters.

With fewer than `k` records found every group is read. A query that
is like the records of a group reads few groups more; a query that
is unlike every record reads many. The result may still miss records,
and is the same on every run and with every number of threads.

## Limits

| What | At most |
|---|---|
| the dimension | 65536 |
| the records of an index | 2^40 |
| the segments of a root | 65536 |
| the sections of a root | 256 |
| the groups of a segment | 65536 |
| the keys of a segment | 65535 |
| the fields of a record | 65535 |
| a key | 255 bytes |
| a name | 65535 bytes |
| a text | 2^32 - 1 bytes |
| the name of a section | 64 bytes |
| the name of an attachment | 65535 bytes |
| the bytes of a frame | 8388608 |
| the frames of an attachment | 2^32 - 1 |
