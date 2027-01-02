# The command

`aildb` is one executable. This page is its commands, what each reads
and prints, and how it ends.

```
aildb build FILE -r RECORDS [-v VECTORS] [-d N] [-m MEASURE] [--int8] [-g [N]]
aildb search FILE (-q QUERY | -x NUMBERS) [-k N] [-f FILTER]... [-p N | -r SHARE] [-t N] [--no-int8] [--data]
aildb index DIRECTORY [-m MODEL] [OPTIONS]
aildb index -r REPOSITORY [-m MODEL] [-o FILE] [OPTIONS]
aildb search (DIRECTORY | FILE) (--text WORDS | --image FILE) [--stale] [OPTIONS]
aildb mcp (-d DIRECTORY | -s FILE [-m MODEL]) [OPTIONS]
aildb embed -m MODEL [-p PREFIX] [--query] [-t N] [--gpu-layers N] [--device NAME] [--projector FILE] [--image-tokens N] [--image FILE]... [TEXT]...
aildb devices
aildb check FILE
aildb compact FILE
aildb original FILE PATH -o OUTPUT
aildb restore FILE -o DIRECTORY
aildb --version
aildb --help
```

A command prints lines of JSON, one object a line, on its standard
output, and nothing else there. When it fails it prints nothing there,
or stops printing, and writes one line `aildb: ` and what went wrong on
its standard error.

## Exit statuses

| Status | Means |
|---|---|
| 0 | the command did what it was asked |
| 2 | the arguments are not those of a command; the usage is on the standard error |
| 3 | a file of aildb, or an input, is not valid |
| 4 | the system refused something: a file that is not there, a disk that is full, an output that is closed |
| 5 | another process is writing the same index |
| 6 | the index was written and the system did not confirm that it is on the disk ([durability.md](durability.md)) |
| 7 | the embedding engine failed |

## build

`aildb build FILE -r RECORDS` writes a new index of the records in
`RECORDS` to `FILE`, in the place of what is there. `FILE` has what it
had until the new index is whole
([durability.md](durability.md#a-new-file)).

| Option | Is |
|---|---|
| `-r`, `--records FILE` | the records, one object of JSON a line |
| `-v`, `--vectors FILE` | the vectors of the records, in their order, each element a binary32, little-endian, with nothing between them; for records that have no `vector`. The file is mapped and the index is written from it |
| `-d`, `--dimension N` | the number of elements of a vector; needed with `-v` and for no records, and otherwise checked against the first record |
| `-m`, `--measure NAME` | how vectors are compared: `cosine`, which is the default, `l2` or `dot` |
| `--int8` | write the vectors as integers of 8 bits too: a byte more for each element, a quarter more of the vectors. A search then reads the integers of every record and the vector only of those that can be in its result, and prints what it prints without them ([format.md](format.md#a-search-through-the-integers)) |
| `-g`, `--groups [N]` | put the records in `N` groups of vectors that lie near each other, or without `N` in as many as the square root of their number. The records are then in the order of their groups and not in that of `RECORDS`. A search reads only the groups that can hold a result, and prints what it prints without them; `--probes` and `--recall` of a search need them |

A line of the records is an object with these members and no other:

| Member | Is |
|---|---|
| `name` | a string of 1 to 65535 bytes, the name of the record; names need not be distinct |
| `vector` | an array of numbers; every record has it, or none has it and `-v` gives the vectors |
| `fields` | an object, if it is there: a member that is a string is a text, one that is a number without a fraction or an exponent and within 64 bits signed is an integer, another number is a real number |
| `data` | a string, if it is there: what a search gives back with the record |

For the measure `cosine` each vector is divided by its length before it
is stored, and a vector of the length 0 is refused; for `l2` and `dot`
a vector is stored as it is given. An element that is not finite, or
that binary32 cannot hold, is refused.

The memory a build takes does not grow with its input: it holds one
line of the records, their keys and, with `-g`, the means of the
groups. As it reads the records it writes the name and the fields of
each, its data and the vector it gives to files beside the index,
and with `-g` two numbers for each record, by names
`.aildb-new.<process>.<number>` ([durability.md](durability.md#a-new-file)); the index is written
from them and they are gone when the build ends. A file of vectors is read where it is. For
`cosine` each of its vectors is divided by its length as it is
written to the index; with `-g`, which reads the vectors in the order
of their groups, they are copied to such a file with the
length 1 first, unless every one has it already. The disk has room
for those files beside
the index, about as many bytes as the index has. A build takes the
lock of the index before it reads the records, so one that is
started while another process writes ends with 5 at once.

It prints one line:

```
{"records":1200,"dimension":768,"measure":"cosine","bytes":3781120}
```

An input that is not valid ends the command with 3 and says the line of
the records or the record that is wrong; nothing is written to `FILE`.

## search

`aildb search FILE` scores every record of the index for a query and
prints the nearest, nearest first.

| Option | Is |
|---|---|
| `-q`, `--query FILE` | the query as a file of binary32, little-endian, one for each dimension of the index; `-` reads it from the standard input |
| `-x`, `--values NUMBERS` | the query as numbers with commas between them, `-x 0.25,-1,3e-2` |
| `-k`, `--limit N` | how many records are printed at most, 1 to 65536; 10 if it is not given |
| `-f`, `--filter FILTER` | score only the records that pass the filter; given more than once, a record must pass every one ([Filters](#filters)) |
| `-t`, `--threads N` | on how many threads the records are scored; 0, which is the default, is one for each processor. The result is the same for every number |
| `-p`, `--probes N` | in an index built with `-g`, score only the `N` groups nearest the query. The result may miss records ([format.md](format.md#what-a-search-may-leave-out)) |
| `-r`, `--recall SHARE` | as `-p`, with the number of groups that found this share, above 0 and at most 1, of the ten nearest records when the index was built, of each segment six at the least, or an eighth of its groups where that is fewer, and then every other group that may still hold one of the nearest, by how far the records found lie from the means of their groups: a query that is unlike the records reads more groups. Below 0.99 it ends sooner, when a step of groups finds nothing nearer, and with `l2` for 0.99 or more after two such steps; with `cosine` and `dot` it then reads all that may, and for such a query can take as long as a search without the option. `-r 1` starts with as many as found all of them, and may miss records as any other share does ([format.md](format.md#what-a-search-may-leave-out)); a search without `-r` and `-p` misses none |
| `--no-int8` | score every record from its vector, also in an index built with `--int8`; the result is the same |
| `--data` | print the data of each record |
| `--min-score SCORE` | print only the records of at least this score, for an index of the cosine or of the product ([A least score](#a-least-score)) |

One of `-q` and `-x` is given, or `--text WORDS` or `--image FILE`
for a directory that `aildb index` indexed
([index.md](index.md#a-search-by-text),
[index.md](index.md#a-search-by-image)). `FILE` may be such a
directory for a query that is a vector too. A line of the result:

```
{"rank":1,"score":0.8731268,"name":"src/store/reader.rs","fields":{"end":80,"lang":"rust","start":41},"data":"..."}
```

| Member | Is |
|---|---|
| `rank` | the place of the record in the result, from 1 |
| `score` | the score of [format.md](format.md#scores): the cosine or the product, where higher is nearer, or the distance, where lower is nearer. It is written with the fewest digits that read back as the same binary32 |
| `name` | the name of the record |
| `fields` | its fields, in the order of their keys |
| `source` | for a record of the index of a directory alone: the file the record is of and its place in it ([index.md](index.md#the-source-of-a-result)), after `fields` |
| `data` | with `--data`: its data as a string, or `null` if the index keeps none or they are not UTF-8 |

Without `-p` and `-r` the result is exact: the nearest records of the
whole index, whatever the index was built with. With one of them the
search reads less and may miss some of those records. The share that
`-r` names was measured with records of the index as queries; for a
query that is unlike the records a search by `-r` reads more groups
than were measured, as many as the query itself shows it needs, and
is slower for it, and it can still find less than the share
([performance.md](performance.md)). In an index without groups the
two options change nothing.

Two records of the same score are in the order they have in the index.
For the measure `cosine` the query may have any length but 0. An index
of no records has no result, which is no error.

### A least score

A search gives the nearest records whatever their scores: a query
that nothing of the index answers has a result as well, the records
that are least unlike it. `--min-score SCORE` leaves out of the
result the records of a score below `SCORE`. The nearest are found
first, as many as `-k` says, and those below the score are then left
out, so the result may have fewer records, or none, which is no
error. Without the option nothing is left out.

A score is no probability, and it is not the same for two models.
For the cosine it is from -1 to 1 in theory, and can be beyond
either by a last digit, as `1.0000001` for a text that is the query:
the elements of the two vectors, once normalized, are rounded to
binary32, and so is their product, which is the score
([format.md](format.md)). A program that reads a score does not take
1 for a limit. What the nearest record of a query has depends on the model, on its prefixes and on the texts:
the score that one model has for a text that answers a question,
another has for one that does not. A least score is therefore found
for one model and one collection, from questions whose answers are
known, and is not carried to another.

`make eval-pt` prints one for its texts, the score that tells the
queries whose first record is the right one best apart from the
queries that nothing answers. For the models that were compared it
left out 9 to 12 of 12 queries without an answer and lost 6 to 14 of
24 to 30 right ones with them: with those texts no score leaves out
the ones and keeps the others
([evaluation.md](evaluation.md#the-models-compared)).

The option is of the measures whose higher score is nearer. With an
index of `l2`, whose scores are distances, it ends the command with
2, and so does a score that is not finite.

A query that has another number of elements than the index has
dimensions, or an element that is not finite, ends the command with 3,
and so does a score that binary32 cannot hold, which a query or a
vector of very large numbers gives with `dot` or `l2`. The whole result
is made before its first line is printed.

### Filters

A filter is a key, a sign and a value with nothing between them, and a
record passes it by the field of that key. A record without the field
does not pass.

| Filter | A record passes when its field |
|---|---|
| `KEY=VALUE` | is a text equal to `VALUE` byte for byte, or a number equal to the number that `VALUE` writes |
| `KEY^=PREFIX` | is a text that starts with `PREFIX` |
| `KEY<N`, `KEY<=N`, `KEY>N`, `KEY>=N` | is a number less than, at most, greater than or at least `N` |

A text is never compared as a number and a number has no prefix:
`start=10` passes an integer 10 and a real number 10.0, and a text
`10` too, since it is equal as a text. An integer and a real number
are compared as the numbers they are, with no rounding of the integer:
a number of a filter that no integer of 64 bits holds, as
`9223372036854775808`, is a real number, greater than every integer
of a record and equal to none.
A range is two filters, `-f 'start>=10' -f 'start<=40'`. The key is
what is before the first `=`, `<`, `>` or `^` of the filter, so a key
with one of those in it cannot be asked for.

A filter that has no sign or no key, or that compares with what is not
a finite number, ends the command with 2. `-k` counts the records that
pass.

## index

`aildb index DIRECTORY` makes or refreshes the index of a directory,
the file `.aildb` in it, with the embedding engine in the executable;
with `--projector FILE`, of a model that embeds images, its pictures
too, and with `--speech-model FILE`, a model of whisper.cpp, what is
said in its recordings and videos. `aildb index -r REPOSITORY` makes
that of a repository of git that is not on the disk, as a file of its
own ([index.md](index.md#a-repository)). Its options, its line and what a run does again are in
[index.md](index.md).

## mcp

`aildb mcp` serves the tool `search` to a client of the Model Context
Protocol on the standard input and output, for an indexed directory
or the file of an index: [mcp.md](mcp.md).

## embed

`aildb embed -m MODEL` prints the embedding of each text, and with
the projector of a model of images that of each image, computed by
the engine in the executable from a model file. Its options, its lines
and its failures, which are status 7, and status 3 for an image that
the engine cannot read as a picture, are in
[embedding.md](embedding.md#aildb-embed).

## check

`aildb check FILE` reads every byte of an index that is in use and
checks all that [format.md](format.md#validation) lists. For a file it
accepts it prints one line:

```
{"version":1,"dimension":768,"measure":"cosine","records":1200,"removed":40,"segments":2,"groups":35,"int8":0,"sequence":3,"bytes":3904512,"tail":0,"sections":{"config":212},"attachments":0,"attached":0,"stored":0,"detached":0}
```

| Field | Is |
|---|---|
| `version` | the version of the format that the file has, 1 or 2 ([format.md](format.md)) |
| `dimension` | the number of elements of a vector |
| `measure` | `cosine`, `l2` or `dot` |
| `records` | the records of the index |
| `removed` | the records that are in its segments and were taken out; `compact` frees their bytes |
| `segments` | the segments of the root in use |
| `groups` | the groups of all its segments; 0 for an index built without `-g` |
| `int8` | how many of its segments have integers of 8 bits |
| `sequence` | how many times the file was published to |
| `bytes` | where the root in use ends |
| `tail` | the bytes of the file after that, which a writer that was interrupted left; they are no fault |
| `sections` | the name of each section of the root and the length of its bytes |
| `attachments` | the attachments of the index ([format.md](format.md#attachments)): the files whose bytes the index of a directory keeps |
| `attached` | the bytes they are, as the files had them |
| `stored` | the bytes that the file has of them: fewer where they are compressed, or where several are one block, which is counted once |
| `detached` | the bytes of the blocks of attachments that the index names no longer; `compact` frees them |

For a file it does not accept it ends with 3 and says the first thing
that is wrong, and with 4 for a file it cannot read.

## compact

`aildb compact FILE [--compress]` writes the index again as a file of one segment,
without the records that were taken out, without the roots,
segments and attachments that are no longer in use and without a
tail, and puts it in
the place of the old file. The records keep their order, unless the
index had groups, which are then made again for the records that are
left, and the sections keep their bytes; the sequence of the new file is 1. It prints:

```
{"records":1200,"bytes_before":3904512,"bytes_after":3781120}
```

With `--compress` the new file is of version 2 of the format, whatever
the old one was: the files that the index keeps are compressed in it
([index.md](index.md#the-original-of-a-file)), and those of the same
bytes are there once, however many paths have them. Every later run of
`index` and every later compaction keeps the version, with the option
or without it, and a compaction copies what is compressed already. An
aildb before 0.5.0 does not read such an index, and no command makes it
one of version 1 again. Without the option an index of version 1 stays
one. `aildb index` makes a new index of version 2, unless it is to keep
no file, and `aildb build` one of version 1.

The old file is checked first as `check` checks it, and a file that is
not valid is left as it is, with status 3. The new file takes the name
in one step: a reader sees the old index or the new one
([durability.md](durability.md#a-new-file)).

The memory a compaction takes does not grow with the index. The
vectors, the names, the fields and the data of the records, and the
attachments, are read where the old file is mapped, as the new file
is written, and none of them is held. It takes the lock of the index before it reads it,
so nothing that another writer publishes meanwhile is lost: a
compaction while another process writes ends with 5. For an index
with groups it holds the means, and keeps two numbers for each
record in two files beside it, which are
gone when it ends; the disk has room for the new file beside the old one, and
for those.

## original

`aildb original FILE PATH -o OUTPUT` writes to the file `OUTPUT` the
bytes that the index of a directory keeps of the file `PATH`
([index.md](index.md#the-original-of-a-file)). `FILE` is the file of
the index, or the directory that was indexed, and `PATH` is the path
as the records have it in their field `path`: from that directory,
with `/` between its names. The directory is not read and need not
be there: the bytes are those of the index, as the file was when its
records were made. It prints:

```
{"path":"books/2026.xlsx","bytes":48213,"sha256":"5f2c..."}
```

with the number of the bytes it wrote and their SHA-256, the whole
64 digits. `OUTPUT` is made, or takes the place of the file that is
there, and only whole: the bytes are written to a new file beside
it, `.aildb-original.<process>.<number>.tmp` in its directory, which
is synced and then given the name `OUTPUT`. When the command fails
before it gives that name, also while it writes, as on a disk that
is full, that file is removed: a file that was `OUTPUT` has the
bytes it had, and where none was there is none. A command that is
killed while it writes may leave the file of that name beside
`OUTPUT`, which is of no use. So the directory of `OUTPUT` is one
that a file can be made in.

The line is printed when `OUTPUT` has its name, and a command that
cannot print it, to an output that is closed or on a disk that is
full, ends with 4 too: `OUTPUT` is then the new file, whole, and
the file of before is gone. The status alone does not say which of
the two it was, and the line of the error does, for an `OUTPUT`
that is a regular file or none:

| The line starts with | `OUTPUT` |
|---|---|
| `aildb: cannot write OUTPUT:` | as it was before the command |
| `aildb: cannot tell whether OUTPUT is the index:` | as it was before the command |
| `aildb: OUTPUT is written, and the line that says so cannot be printed:` | the new file, whole |

The file that takes the place of another has its mode; through
a symbolic link the file that the link names is the one written,
and the link stays. A link that names a file that is not there has
that file made as a new one is, beside where the link names it and
only whole, through as many links as the system follows in one
path and 40 at most, which is what Linux follows; a link whose file
cannot be found, in a directory that is not there, through links
that name each other or through more links than those, ends the
command with 4, and nothing is made. What is there and is no
regular file, a pipe or a device as `/dev/stdout`, is written where
it is.

The bytes are summed before they are written: bytes that have
another CRC-32 than the root of the index says end the command with
3. So does a file of which the index keeps no bytes, with a line
that says which of four it is:

| The line ends with | When |
|---|---|
| `the index has no file of that path` | no file of the index has the path |
| `the file gave no record, and the bytes of such a file are not kept` | the file is one of the index and has no record: one that is no text, a blank one, one that its reader could not read |
| `the index was made with --store off` | the index keeps no data and no original |
| `the index has its records and not its bytes, which the next run of aildb index keeps` | an aildb before 0.4.0 wrote its records, or the file was written while a run read it |

A file that is no index of a directory ends it with 3 too, `OUTPUT`
that is the index itself with 2, and one that cannot be written
with 4. `OUTPUT` is the index when it is the same file, under
whatever name: its path, a symbolic link to it, or another hard link
of it, which has a path of its own. The index is mapped while its
bytes are written, so the command asks the system whether the two
are one file before it opens `OUTPUT`, and the index is as it was.
A system that does not answer has not said that they are two: when
a file is at `OUTPUT` and the two cannot be compared, as in a
process that may open no file more, the command ends with 4 and a
line `cannot tell whether OUTPUT is the index`, and writes nothing.

## restore

`aildb restore FILE -o DIRECTORY` writes every file whose bytes the
index keeps ([index.md](index.md#the-original-of-a-file)) to
`DIRECTORY`, under the path its records have, with the directories on
the way to it. `FILE` is the file of the index, or the directory that
was indexed, which is not read otherwise and need not be there. It
prints:

```
{"files":2,"bytes":48961,"missing":[{"path":"tools/run.bin","reason":"the file gave no record, and the bytes of such a file are not kept"}]}
```

`missing` is the files of the index that it has no bytes of, each
with why: a file that is no text and has no reader, an empty one, one
that its reader could not read, and every file of an index that was
made with `--store off`. With files that are missing the command ends
with 0. The index has the bytes of a file and its path alone: a file
is written with the mode and the time of a new one, so a script is
not executable, and a link and an empty directory are not there.

`DIRECTORY` is made if it is not there, in a directory that is, and is
empty if it is: no file is written over, and one that has anything in
it ends the command with 2. The files are written to a directory
within it, `.aildb-restore.<process>.tmp`, and take their places when
all of them are written. A file or a directory that someone makes
there meanwhile, by a name that is to be placed, ends the command with
4 and stays. So does a directory that gets the name of one that was
placed: no file is written to it. Each file is read again once it has
its place, and one that is another by then, also with the same bytes,
that has other bytes than the index, or that the mask of the user does
not let be read, ends the command with 4. A command that fails before
the last file has its place removes what it wrote and nothing else: a
file that has the name of a restored one by then and is another stays,
as does one that the system does not say to be the same, and the error
has their number. What someone puts in the directory within it gets no
place and stays there. A command that is killed may leave that
directory and a part of the files.

Once every file has its place nothing is undone. The command may still
end with 4, where that directory cannot be removed, as for a file of someone else
in it, or where the line
cannot be written, as to a pipe that is closed: the error then begins
with `every file is in DIRECTORY`, and the command is not to be given
again.

The paths of an index are not believed, since an index may come from
anyone: one with a path that leaves the directory, or that is in a
directory `.git`, ends the command with 3, and nothing is written. The
bytes of each file are summed before they are written, as those of
`aildb original` are, and two paths that are one file to the system,
as `A` and `a` may be, end it with 4.
