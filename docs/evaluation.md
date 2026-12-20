# The retrieval evaluation

Whether a search in words finds the place a person would point at,
measured on repositories at fixed revisions with queries that were
written before any of them was embedded.

## The corpora and the queries

`example/eval/` has, for each corpus, `<corpus>.pin`, a repository
and a revision, and `<corpus>.tsv`, its queries: the words, a path
and a line of that path, with tabs between them. They are those of
aildb in AIL, taken as they were:

| Corpus | Is |
|---|---|
| `ail` | AIL at `a5b4559`, the sources of a language and its libraries |
| `aildb` | aildb in AIL at its tag `v0.1.0` |
| `hiredis` | hiredis at its tag `v1.2.0`, a repository of other authors, in C |

A query is not changed for the place it gets.

## What is computed

The repository is indexed by `aildb index`, and each query is
embedded and searched for among all records, exactly. The **place**
of a query is the rank of the first record whose path is the
expected path and whose lines have the expected line. For a corpus:

- **in the first k**, for k of 1, 5 and 10: how many queries have a
  place of at most k;
- **mean reciprocal rank**: the mean of 1/place;
- **of the ten nearest**: the share of the ten nearest records of
  the exact search that a search with `recall 0.95` gives, and that
  a search which does not read the integers of 8 bits gives. The
  second is 1 if the integers change nothing of a result, as
  `docs/format.md` says they do not.

## How it is run

```
make eval MODEL=/path/to/model.gguf [CORPORA="ail aildb hiredis"]
```

`tools/eval.sh` clones each repository at its revision into
`build/eval/<corpus>`, indexes it with the model, with the integers
of 8 bits, and runs `examples/eval.rs` on it. The prefixes of a
document and of a query are those of nomic-embed-text unless
`DOCUMENT_PREFIX` and `QUERY_PREFIX` say others. It needs git, the
network the first time, and the time of embedding every file. The
report is `build/eval/report.txt`. It is no part of `make test`.

## The run of 2026-12-06

`make eval MODEL=<the GGUF of nomic-embed-text>`, the file whose
SHA-256 is `970aa74c0a90…f0e6` (the first line of the report has it
whole), at the revision `7df47c9` with the evaluation of this commit,
on a 12th Gen Intel Core i7-12700H, on the processor. It took 14
minutes 30 seconds, nearly all of it embedding. What it printed:

```
model sha256-970aa74c0a90ef7482477cf803618e776e173c007bf957f635f1015bfcfef0e6, sha256 970aa74c0a90ef7482477cf803618e776e173c007bf957f635f1015bfcfef0e6
aildb 7df47c9bf94025b532a71693d00374f07fd54b5d, 2026-12-06

== ail, https://github.com/CristianosLeite/ail.git at a5b4559c2cffbef49538a668579a3820d5e16da5
{"files":2982,"records":4326,"added":2982,"changed":0,"removed":0,"unchanged":0,"embedded":4326,"passed_over":474,"rebuilt":false,"git":true,"bytes":20741568}
     1  print an unsigned number in decimal
     2  wait for a child process to end and kill it after a time limit
     3  run a thread on one CPU only
     1  add a value to the heap
     1  take the oldest value out of the queue
     4  what do I need to install to build the compiler
    16  read a whole file into a buffer
     6  list the names in a directory
    12  look up a key in the hash map
    10  under which license is the project published

records 4326, queries 10
in the first 1: 3, 5: 6, 10: 8
mean reciprocal rank 0.4496
of the ten nearest: recall 0.95 found 0.8200, a search without the integers 1.0000

== aildb, https://github.com/CristianosLeite/aildb.git at 467b91bcb6e9070d67b400c00ddbd67366a79ff4
{"files":119,"records":531,"added":119,"changed":0,"removed":0,"unchanged":0,"embedded":531,"passed_over":1,"rebuilt":false,"git":true,"bytes":2572160}
     1  compute the CRC-32 of a run of bytes
     1  divide a vector by its norm
    68  keep a score if it is among the best seen so far
     1  check that bytes are well-formed UTF-8
    18  does a path with .. leave the repository
     1  print a double with six digits after the point
     9  verify the checksum of the vectors of a snapshot
     1  what does exit status 5 mean
     1  what is left when a build is killed before the rename
     1  how is the score of a record computed

records 531, queries 10
in the first 1: 7, 5: 7, 10: 8
mean reciprocal rank 0.7181
of the ten nearest: recall 0.95 found 1.0000, a search without the integers 1.0000

== hiredis, https://github.com/redis/hiredis.git at 60e5075d4ac77424809f855ba3e398df7aacefe8
{"files":72,"records":739,"added":72,"changed":0,"removed":0,"unchanged":0,"embedded":739,"passed_over":0,"rebuilt":false,"git":true,"bytes":3473656}
     2  append a number of bytes to the end of a dynamic string
     1  split a string into pieces at a separator
     2  grow the hash table when it has as many elements as slots
    87  turn on TCP keepalive for a connection
   167  connect to a server over a unix domain socket
     9  parse a string of digits into a 64-bit integer
    32  build the protocol bytes of a command from a format string and arguments
    17  send several commands at once and read their replies afterwards
     2  replace the functions that allocate memory
     6  limit how large the buffer of the reply reader may stay

records 739, queries 10
in the first 1: 1, 5: 4, 10: 6
mean reciprocal rank 0.2885
of the ten nearest: recall 0.95 found 1.0000, a search without the integers 1.0000
```

### The corpus `ail` with the search that reads on

A search with `recall` reads on beyond the groups of its table since
2026-12-06 ([format.md](format.md#what-a-search-may-leave-out)). On
that day `make eval MODEL=<the same file> CORPORA=ail`, at the
revision `c2174b9` with the search of this commit, on an index of
the corpus that an earlier
revision had made, on the same processor under WSL 2, printed:

```
== ail, https://github.com/CristianosLeite/ail.git at a5b4559c2cffbef49538a668579a3820d5e16da5
{"files":2982,"records":4326,"added":0,"changed":0,"removed":0,"unchanged":2982,"embedded":0,"passed_over":474,"rebuilt":false,"compacted":false,"git":true,"bytes":20753504}
     1  print an unsigned number in decimal
     2  wait for a child process to end and kill it after a time limit
     3  run a thread on one CPU only
     1  add a value to the heap
     1  take the oldest value out of the queue
     4  what do I need to install to build the compiler
    16  read a whole file into a buffer
     6  list the names in a directory
    12  look up a key in the hash map
    10  under which license is the project published

records 4326, queries 10
in the first 1: 3, 5: 6, 10: 8
mean reciprocal rank 0.4496
of the ten nearest: recall 0.95 found 0.9900, a search without the integers 1.0000
```

The run before it on that system, of the search that read the groups
of its table alone, printed the same places and
`recall 0.95 found 0.8200`. The two other corpora have no segment in
groups, and a search with `recall` of them is the exact search.

## A large collection

The three corpora are a few thousand records each. `make eval-large`
(`tools/eval-large.sh`, `examples/eval_large.rs`) is of a million
vectors that a model made of real text: the word vectors of fastText
that `example/eval-large/collection.pin` names by their address and
their SHA-256, 999,994 words of 300 dimensions, which their authors
publish under CC BY-SA 3.0 and which are fetched and not kept in
this repository. No model embeds anything, so it asks for no model
file and no hours: what it measures is the search, not the places of
a query in words. Every thousandth word is a query and no record, so
a query is like the records without being one of them; the rest are
built into an index with the integers of 8 bits and groups, by
`aildb build`. The example then searches it for each query exactly
and with `recall`, and says the times and the share of the ten
nearest that `recall` found.

On 2026-12-07, at the revision `0f8ee0a` with the command of this
commit, on the system of the last subsection of
[performance.md](performance.md), a processor of 16 threads under
WSL 2, in a container, it printed:

```
collection wiki-news-300d-1M.vec.zip, sha256 bdeb85f44892c505953e3654183e9cb0d792ee51be0992460593e27198d746f8
aildb 0f8ee0a2971fa5fe191755798bf5df45cc7e9212, 2026-12-07
998995 records and 999 queries of 300 dimensions, 0 lines left out
{"records":998995,"dimension":300,"measure":"cosine","bytes":1530532888}
built in 69 s
records 998995, dimension 300, segments 1, queries 999, threads 16
exact: p50 63.99 ms, p99 92.00 ms
recall 0.95: found 0.9806 of the ten nearest, p50 31.64 ms, p99 97.34 ms, read 0.1007 of the records
recall 0.99: found 0.9965 of the ten nearest, p50 42.63 ms, p99 104.80 ms, read 0.3060 of the records
```

## A large collection of texts

`make eval-large` is of vectors that were published. `make eval-text
MODEL=FILE` (`tools/eval-text.sh`, `examples/eval_text.rs`) is of
texts that this engine embeds: the passages of MS MARCO, which
`example/eval-text/collection.pin` names by the address of their
archive and its SHA-256, 8,841,823 passages of the pages of the web
with 6,980 queries that people typed and, for each query, the
passages that were judged to answer it. Their authors give them for
research that is not commercial; they are fetched and not kept in
this repository. The first `PASSAGES` of them (1,000,000) are
embedded, each by its first 1500 bytes, and the queries that one of
those passages answers. The vectors are built into an index with the
integers of 8 bits and groups, by `aildb build`, and the example
searches it for each query, exactly, without the integers and with
`recall`. For each kind of search it says the times, how many
queries have an answer among their ten nearest records, and the mean
of 1/place of the first answer, 0 for a query that has none there;
and for `recall` the share of the ten nearest of the exact search
that it found.

The embedding takes hours on a processor. `FEATURES=cuda` builds the
commands for a graphics card, and `AILDB_DEVICE` names the device;
`DOCUMENT_PREFIX` and `QUERY_PREFIX` are what the model asks before
a text. A run that was ended goes on after the last passage whose
vector it has, if the vectors are of the same collection, model and
prefix of a document, which a file beside them says by the SHA-256
of the two files (`vectors.key`); if they are of another, every
passage is embedded again, and vectors beyond `PASSAGES` are cut
off. The run below was made before the vectors had that key, with
one model and one prefix from its first passage on.

On 2026-12-09 and the day after, at the revision `0f01507` with the
command of this commit, on the Intel Core i7-12700H with 20 threads
and 61 GB of memory of [performance.md](performance.md), Linux 7.0,
with the feature `cuda` and its GeForce RTX 3050 of 4 GB, the GGUF
of nomic-embed-text v1.5 and the prefixes `search_document: ` and
`search_query: `. The first 20,544 passages were embedded by a run
that was ended, and the tests of the repository ran beside the
embedding for a while, so its seconds are of no idle machine; the
build and the searches were. It printed:

```
collection collectionandqueries.tar.gz, sha256 decac356eb8cc5b9cea2e30b8738dc6f367e4147aaefe8fc7526ddda382fd2fc
model sha256-970aa74c0a90ef7482477cf803618e776e173c007bf957f635f1015bfcfef0e6, sha256 970aa74c0a90ef7482477cf803618e776e173c007bf957f635f1015bfcfef0e6
aildb 0f015075503f3abc67bbc06297b0c01a139ffee6, 2026-12-10
1000000 passages and 238 queries of 768 dimensions; 979456 passages embedded in 4474 s
{"records":1000000,"dimension":768,"measure":"cosine","bytes":3860977352}
built in 52 s
records 1000000, dimension 768, segments 1, queries 238, threads 20
exact: p50 31.27 ms, p99 34.13 ms; an answer among the ten nearest of 165 queries, the mean of 1/place 0.3671
exact, without the integers: p50 71.94 ms, p99 74.40 ms; an answer among the ten nearest of 165 queries, the mean of 1/place 0.3671
recall 0.95: found 0.9887 of the ten nearest, p50 2.80 ms, p99 32.30 ms, read 0.1556 of the records; an answer among the ten nearest of 163 queries, the mean of 1/place 0.3659
recall 0.99: found 0.9983 of the ten nearest, p50 7.45 ms, p99 31.63 ms, read 0.2810 of the records; an answer among the ten nearest of 164 queries, the mean of 1/place 0.3664
```

## Queries in Portuguese

`example/eval-pt/` is a collection for what the repositories do not
ask: texts in another language than English, questions in other
words than their text, and questions that nothing answers.

`texts/` has 24 technical notes in Portuguese, written for it on
2026-12-14: what went wrong with a machine or a service of a factory
and what was done, each of 20 to 27 lines. `queries.tsv` has 68
queries, each with its kind before the words:

| Kind | Queries | Is |
|---|---|---|
| `direct` | 24 | one for each text, in words of the text |
| `paraphrase` | 24 | one for each text, in other words than the text has: a person who does not know how it was written |
| `identifier` | 8 | a code, a tag or an address of a text and little else: `F0021`, `AP-07`, `10.20.4.90` |
| `none` | 12 | what no text answers, of which seven are about a thing a text is about, as the flow of the compressor, and five about nothing of the texts; the path is `-` |

The queries were written before any text was embedded and are not
changed for the place they get.

```
make eval-pt MODEL=/path/to/model.gguf [FEATURES=cuda]
```

`tools/eval-pt.sh` copies the texts into a directory that it makes
for the run in `build/eval-pt` and takes away at its end, indexes
them with chunks of 12 lines, so that a text is three or four
records and the line of a query tells them apart, and runs
`examples/eval.rs`, which prints for a query with a kind its place,
the score of its first record and the kind, and then:

- for each kind that has answers, how many queries have a place
  within 1, 3, 5 and 10, and the mean of 1/place;
- for the queries without an answer, the lowest, the highest and
  the median of their first scores;
- the first scores of the queries whose first record is the right
  one, how many of them are not above the highest first score of a
  query without an answer, and the least score that tells the two
  best apart, the share kept of the ones and the share left out of
  the others weighing the same ([usage.md](usage.md#a-least-score)).
  That score is printed as `search` prints one, with every digit
  that tells it from the next, so that `--min-score` given those
  digits keeps the records the line counts: `tests/example_eval.rs`
  gives them back to a search;
- the time of a query with the model loaded, its embedding and its
  search, at the median.

The script then asks every query of `aildb search --text`, a process
for each, which loads the model, and prints the median of their
times. The prefixes are given as for `make eval`. It needs a model
file and no network, and its report is `build/eval-pt/<model>.txt`.
A run of which a step fails, the index, the evaluation or a search,
ends with the status of that step and writes no report: the one of a
run before it is left as it is (`tests/tools_eval_pt.rs`). Beside
its report a run writes only in that directory of its own: a model
file that is in the directory of the reports, and a directory there
by its name, are as they were after it. The lines of a report are
written in that directory too and take the name of the report when
they are whole, so two runs of one model at a time, as one on the
processor and one on a card, each write a report of their own, and
the one that ends last is the report.

## The models compared

Two models were given the same texts, cut the same way, each with the
prefixes its authors ask for ([embedding.md](embedding.md#a-model)):
nomic-embed-text v1.5, of 768 dimensions, as a file of 4 bits
(`nomic-embed-text-v1.5.Q4_K_M.gguf`, SHA-256 `d4e38889…95ac`) and as
one of 16 (`nomic-embed-text-v1.5-f16.gguf`, SHA-256
`970aa74c…f0e6`), and Qwen3-Embedding-0.6B, of 1024 dimensions and of
many languages, as a file of 8 bits (`Qwen3-Embedding-0.6B-Q8_0.gguf`,
SHA-256 `06507c7b…e439`). Qwen3 was given no prefix before a document
and its line of instruction before a query:

```
DOCUMENT_PREFIX= QUERY_PREFIX='Instruct: Given a web search query, retrieve relevant passages that answer the query
Query:' make eval-pt MODEL=Qwen3-Embedding-0.6B-Q8_0.gguf [FEATURES=cuda]
make eval MODEL=... CORPORA="aildb hiredis" [FEATURES=cuda]
```

The runs are of 2026-12-15 (UTC), those of the queries in Portuguese
at the revision `a3c76ea` and those of the two repositories at
`3733848`, on Linux
x86-64 with an Intel Core i7-12700H, whose twenty threads the engine
used, and with `FEATURES=cuda` on an NVIDIA GeForce RTX 3050 Laptop
GPU of 4 GB, the device `CUDA0`. The figures are those their reports
have.

The queries in Portuguese, of 94 records. In the first 1, 3 and 10,
and the mean of 1/place, for each kind:

| Model | On | `direct`, of 24 | `paraphrase`, of 24 | `identifier`, of 8 |
|---|---|---|---|---|
| nomic, 4 bits | the processor | 18, 23, 24; 0.8507 | 3, 7, 12; 0.2510 | 6, 8, 8; 0.8750 |
| nomic, 4 bits | the card | 18, 24, 24; 0.8542 | 3, 6, 13; 0.2313 | 6, 7, 8; 0.8281 |
| nomic, 16 bits | the processor | 18, 24, 24; 0.8542 | 1, 7, 13; 0.2162 | 5, 7, 7; 0.7375 |
| nomic, 16 bits | the card | 18, 24, 24; 0.8542 | 1, 7, 13; 0.2159 | 5, 7, 7; 0.7375 |
| Qwen3, 8 bits | the processor | 17, 24, 24; 0.8403 | 7, 15, 19; 0.4727 | 6, 8, 8; 0.8750 |
| Qwen3, 8 bits | the card | 16, 24, 24; 0.8194 | 7, 15, 19; 0.4725 | 6, 8, 8; 0.8750 |

The scores, for a least score ([usage.md](usage.md#a-least-score)).
The first scores of the 12 queries that nothing answers, from the
lowest to the highest and their median; the first scores of the
queries whose first record is the right one, and how many of those
are not above the highest of the others; and the least score that
tells the two best apart, with what it keeps of the ones and leaves
out of the others:

| Model | On | Without an answer | Right at the first place | Not above | The least score |
|---|---|---|---|---|---|
| nomic, 4 bits | the processor | 0.639 to 0.769, 0.726 | 27, from 0.541 to 0.868 | 16 | 0.7449671 keeps 17 of 27, leaves out 11 of 12 |
| nomic, 4 bits | the card | 0.671 to 0.765, 0.733 | 27, from 0.530 to 0.856 | 14 | 0.7728808 keeps 13 of 27, leaves out 12 of 12 |
| nomic, 16 bits | the processor | 0.663 to 0.756, 0.716 | 24, from 0.495 to 0.856 | 11 | 0.7349371 keeps 17 of 24, leaves out 10 of 12 |
| nomic, 16 bits | the card | 0.663 to 0.756, 0.716 | 24, from 0.495 to 0.856 | 10 | 0.7564832 keeps 14 of 24, leaves out 12 of 12 |
| Qwen3, 8 bits | the processor | 0.268 to 0.620, 0.502 | 30, from 0.367 to 0.928 | 15 | 0.5188432 keeps 24 of 30, leaves out 9 of 12 |
| Qwen3, 8 bits | the card | 0.266 to 0.619, 0.496 | 29, from 0.369 to 0.927 | 14 | 0.51282895 keeps 23 of 29, leaves out 9 of 12 |

The times of those runs: `aildb index` of the 24 texts, a query with
the model loaded, its embedding and its search, and `aildb search
--text` as a process for each query, which loads the model, at the
median:

| Model | On | Indexed | A query embedded | Searched | A process for a query |
|---|---|---|---|---|---|
| nomic, 4 bits | the processor | 3.66 s | 17.1 ms | 0.060 ms | 74 ms |
| nomic, 4 bits | the card | 2.49 s | 5.5 ms | 0.039 ms | 323 ms |
| nomic, 16 bits | the processor | 5.92 s | 20.6 ms | 0.057 ms | 62 ms |
| nomic, 16 bits | the card | 1.15 s | 6.1 ms | 0.038 ms | 373 ms |
| Qwen3, 8 bits | the processor | 23.36 s | 151.7 ms | 0.064 ms | 351 ms |
| Qwen3, 8 bits | the card | 3.02 s | 30.2 ms | 0.044 ms | 520 ms |

The two repositories, with chunks of 40 lines and ten queries each:
`aildb`, 531 records, and `hiredis`, 739. In the first 1, 5 and 10,
the mean of 1/place, and the time of `aildb index`:

| Model | On | `aildb` | Indexed | `hiredis` | Indexed |
|---|---|---|---|---|---|
| nomic, 4 bits | the processor | 6, 7, 7; 0.6618 | 82.51 s | 1, 5, 5; 0.2725 | 100.23 s |
| nomic, 4 bits | the card | 6, 7, 7; 0.6606 | 10.57 s | 2, 5, 5; 0.3390 | 12.98 s |
| Qwen3, 8 bits | the processor | 7, 8, 8; 0.7401 | 695.50 s | 3, 7, 9; 0.4391 | 651.40 s |
| Qwen3, 8 bits | the card | 7, 8, 8; 0.7404 | 47.33 s | 3, 7, 9; 0.4377 | 51.58 s |

Not measured: the corpus `ail` with Qwen3, and a file of Qwen3 of 4
bits. No search by the words themselves, beside the vectors or in
their place, was tried for the queries that are a code
([TODO.md](TODO.md)).

## From a search to an answer

aildb finds passages and writes no answer. A model that generates
text writes one from them, and is a program of its own:
`example/answer/` and `tools/answer.sh` show the two together, with
`llama-completion` of llama.cpp as that program.

```
make answer MODEL=/path/to/embedding.gguf GENERATOR=/path/to/generator.gguf LLAMA=/path/to/llama-completion
```

The texts in Portuguese of `example/eval-pt/texts` are indexed as
`make eval-pt` indexes them. `examples/answer.rs` then searches them
for each question of `example/answer/questions.tsv`, and gives the
four nearest records to the generator, each under its name in
brackets, `[nobreak.md:8-16]`, which is its file and its lines, with
the question after them and the instructions of
`example/answer/system.txt` before: to answer from the passages
alone, to name the passage of each statement, and to say `NÃO SEI`
where the passages have no answer. The records are given whatever
their scores: no least score is asked for.

A line of the questions is a kind, the question, a path, a line of
that path and words. Four questions are of the kind `answered`: a
text answers them at that line, with those words. Three are of the
kind `none`: no text answers them, and two of those are about a
thing a text is about. A question is as expected:

- if the search found the passage that has its line, when the answer
  names that passage and has the words, and does not say `NÃO SEI`;
- if the search did not find it, or no text answers, when the answer
  is `NÃO SEI` and nothing else, as the instructions ask: the
  generator was given no evidence, and an answer that says those
  words and then more is not as expected, whatever the rest says.
  The case of the words and the points around them are not looked
  at (`tests/example_answer.rs`).

For each question the passages, the answer and the verdict are
printed, with the time of the search, which has the embedding of the
question in it, and the time of the generation, which has the load
of its model in it: the generator is a process for each question.
A thought that the model writes before its answer, between `<think>`
and `</think>`, is no part of the answer. The status is 1 if a
question was not as expected, and the report is
`build/answer/report.txt`; a run whose index fails, or that could
not ask a question, writes none. Its texts, their index and the
lines of its report are in a directory of the run, as those of
`make eval-pt` are. It needs the two model files and a
llama.cpp that is built, and no network.

Three runs of 2026-12-15 (UTC), at the revision `a3c76ea`, on the
machine of [the models compared](#the-models-compared), with
`Qwen3-4B-Q4_K_M.gguf` (SHA-256 `7485fe6f…fdf5`) as the generator, on
the processor, by `llama-completion` of llama.cpp at its build 12676
(`d35dc4d9e`):

| Embedding model | Instructions | The search found the passage of | As expected | A search | A generation |
|---|---|---|---|---|---|
| nomic, 4 bits, on the processor | `system.txt` | 2 of 4 | 3 of 7 | 16.0 ms | 33.7 s |
| nomic, 4 bits, on the processor | `system-no-think.txt` | 2 of 4 | 6 of 7 | 14.4 ms | 12.2 s |
| Qwen3-Embedding, 8 bits, on the card | `system.txt` | 4 of 4 | 4 of 7 | 48.6 ms | 24.7 s |

The times are medians of the seven questions. `SYSTEM=` names
another file of instructions to `tools/answer.sh`, and
`example/answer/system-no-think.txt` is the same instructions with
the word by which a model of Qwen3 is told to write no thought before
its answer; the third run had `FEATURES=cuda` and the prefixes of
Qwen3-Embedding.

Where the search found the passage, the answer named it and had its
words in every run: "As cópias diárias são mantidas por 30 dias
[backup-banco-de-dados.md:9-14]". No answer to a question without
evidence gave a fact that no passage has, but one.

The generator that thinks before its answer said `NÃO SEI` and then
why, against its instructions, to seven of the eight such questions
of its two runs: "NÃO SEI. Nenhum dos trechos fornecidos menciona o
prazo de garantia do robô de soldagem." Those are counted as not as
expected, which is all that the 3 of 7 and the 4 of 7 lack: the
example does not read what follows the words, so it does not tell
such a sentence from an answer. The generator that does not think
said the words alone to four of its five, and answered the fifth, one
of the two whose passage the search with nomic did not find, from a
passage that is about something else, with its name: that the
servers stay on for 30 minutes if the power fails, from the passage
that says an account is locked for 30 minutes
(`[senha-erp.txt:15-20]`). A name in brackets says where a statement
was taken from, and not that the passage says it.

## A directory of several formats

`make eval-files MODEL=FILE PROJECTOR=FILE` (`tools/eval-files.sh`)
asks of a directory that is not of texts alone what a search in
words finds in it, with a model that embeds images
([embedding.md](embedding.md#a-model-of-images)). The directory is
made for the run from `example/eval-files/files`, sources that a
person reads, by `examples/eval_files.rs` and no other program: a
note of 23 lines, a manual of five pages as a PDF file, a workbook
of two sheets, of ten items and of five suppliers, a document of
Word of four sections with a table of four rows, and eight pictures
of PNG of 448 by 448 points, each a shape of one colour on white or
on black. `example/eval-files/queries.tsv` has 24 queries, each with
the path and the place that answers it: a line of the note, a page,
a row of a sheet, a block of the document, a row of its table, or a
picture. The place of a query is the rank, among all the records,
of the first whose source ([index.md](index.md#the-source-of-a-result))
is that path and has that place. The index is made with `--lines 6
--bytes 400`, so that a sheet and a section are several records, and
with no prefix. `AILDB_DEVICE` names the device of the report: the
two runs of the index are computed on it, and so are the queries,
which the example embeds on the device that the variable names, as
`aildb search --text` does. The example of the run below opened the
model with no device named; the executable of that run was built
for the processor alone, without `FEATURES`, and `aildb devices` of
such a build names no other device. The report takes the place of
the one before only if every step of the run was done: a run that
cannot say the sum of the model or of the projector, or the
revision, as one in sources without their history, ends there with
the report of before as it was.

On 2026-12-15, on an Intel Core i7-12700H with 20 threads, on the
processor (`AILDB_DEVICE=cpu`), at `68b2019`, with
`Qwen3-VL-Embedding-2B-Q4_K_M.gguf`
(`feec6d40b22cacd3860863fb2e2fa2c3d20e4842dd6a65f290a3d501ab44ed1e`)
and `mmproj-Qwen3-VL-Embedding-2B-F16.gguf`
(`d35b24beca8f743ed2ebd56fb357881b90457d2509fea5521cd71a28378f790a`),
one run printed what follows. Its report says the day as the script
does, in UTC, where it was 2026-12-16 by then:

| | |
|---|---|
| the files | 12, of 4829648 bytes together |
| the records | 30, of which 8 are pictures |
| the index made | in 36.81 s, with at most 4409404 KiB of memory |
| the index, with the originals | 5086432 bytes |
| the index, with `--store off` | 251496 bytes, made in 36.53 s |
| a query embedded, the model loaded | 199.4 ms at the median |
| a query searched | 0.041 ms at the median |

| Kind | Queries | First | Within 3 | Mean of 1/place |
|---|---|---|---|---|
| a line of the text | 3 | 1 | 3 | 0.667 |
| a page of the PDF file | 4 | 4 | 4 | 1.000 |
| a row of a sheet | 4 | 1 | 4 | 0.625 |
| a paragraph of the document | 3 | 2 | 2 | 0.722 |
| a row of its table | 2 | 1 | 2 | 0.667 |
| a picture | 8 | 5 | 7 | 0.762 |
| all | 24 | 14 | 22 | 0.754 |

Of the ten queries that had not their place first, seven had first
the record `notes/handover.md:1-4`, the two headings the note begins
with and no sentence, at scores of 0.28 to 0.60: three queries of a
picture, two of a sheet and two of the note itself. A chunk of a
few words that says nothing is near to much with this model; a
least number of words for a chunk was tried next, and is below. `a yellow star on a
black background` had its picture tenth, and `what to do with a
leaking drum` its paragraph sixth, after a page of the manual. Each
of the eight pictures was the first of the pictures for its words
but for the star.

The originals are nearly all of that index: the pictures are not
packed, 602 KiB each, and the index keeps them as they are. The run
with `--store off` embeds the same records, and takes as long.

### A least number of words for a chunk

Since 2026-12-16 a blank line ends no chunk of a text of fewer than
16 words ([index.md](index.md#how-a-file-is-cut)), so the two
headings of the note are in the chunk of its first paragraph,
`notes/handover.md:1-6`, and the directory has 29 records. On that
day, on the same machine, processor and two files, `make eval-files`
was run once at `341a76c`, before the change, and once with the
sources of the commit that has this paragraph, whose report names
the commit before it, `dc9d57d`, since the script asks git for the
revision. The run before printed the places of the run of
2026-12-15, every one of them:

| Kind | Queries | First, before | First, after | Within 3, before | Within 3, after | Mean of 1/place, before | Mean of 1/place, after |
|---|---|---|---|---|---|---|---|
| a line of the text | 3 | 1 | 3 | 3 | 3 | 0.667 | 1.000 |
| a page of the PDF file | 4 | 4 | 4 | 4 | 4 | 1.000 | 1.000 |
| a row of a sheet | 4 | 1 | 3 | 4 | 4 | 0.625 | 0.875 |
| a paragraph of the document | 3 | 2 | 2 | 2 | 2 | 0.722 | 0.733 |
| a row of its table | 2 | 1 | 1 | 2 | 2 | 0.667 | 0.750 |
| a picture | 8 | 5 | 6 | 7 | 7 | 0.762 | 0.826 |
| all | 24 | 14 | 19 | 22 | 22 | 0.754 | 0.867 |

Of the seven queries that had the two headings first, five have
their place first now: the two of the note, two of a sheet and `an
orange ring`. `black and white stripes` has the chunk of the
headings and the first paragraph first still, at 0.236 where the
headings alone were at 0.280, and its picture second; `a yellow
star on a black background` has its picture ninth, where it was
tenth, and a page of the manual first at 0.370. No query has a worse place than before. The
run after made the index in 34.76 s with at most 4409044 KiB of
memory, 5078144 bytes with the originals and 243216 with `--store
off`, and embedded a query in 206.2 ms and searched it in 0.044 ms
at the median; other programs ran on the machine during both runs,
and the times of the run before are not said for that.

The number 16 is not measured: the two headings are nine words, and
every number from 10 to 18 cuts the note of this directory the same,
which `chunk::cut_with` was asked for each number from 0 to 79; from
19 on a paragraph of 18 words is no chunk of its own either. The
texts in Portuguese were asked for a
text that gets worse: `make eval-pt` with nomic-embed-text v1.5
(`970aa74c0a90ef7482477cf803618e776e173c007bf957f635f1015bfcfef0e6`),
chunks of 12 lines, at the same two revisions on the same day. It
had 94 records before and 93 after, 24 of 56 queries first and 44
in the first ten in both, 41 and then 42 in the first five, and a
mean reciprocal rank of 0.5641 and then 0.5647: 0.8542 for the
queries in the words of their text in both, 0.2162 and then 0.2107
for those in other words, 0.7375 and then 0.7583 for those that are
a code. The place of seven queries moved, by one each, up for five
and down for two. `make eval`, on chunks of 40 lines of sources,
was not run for it.

Thirty records and 24 queries say that the path works from each
format to its place, and are no measure of the model: the corpus was
written for the run, its pictures are drawn shapes, and no query is
without an answer.

## The scenes of a video

`make eval-media MODEL=FILE PROJECTOR=FILE` (`tools/eval-media.sh`)
asks what a search in words finds of what a video shows, by the
window at which a scene ends where a part of the picture changed
([media.md](media.md#the-scenes-of-a-video)). The files are those of
`example/eval-media/files`, nine of them, which
`tools/media-fixtures.sh` drew with ffmpeg and which are kept: the
evaluation needs no ffmpeg. They are of 320 by 240 points, drawings
on white, silent and of H.264:

| File | Shows |
|---|---|
| `two-colours.mp4` | a square that is red for three seconds and blue for three |
| `blue.mp4`, `red.png`, `blue.png` | the square in blue for six seconds, and a picture of it in each colour: what shows the same thing elsewhere |
| `shapes.mp4` | a green circle, an orange triangle, a black cross and a brown bar, two seconds each, in one shot |
| `brief.mp4` | ten seconds of white, with a cyan diamond from the fourth second to the fifth |
| `grows.mp4` | a blue circle that grows for ten seconds |
| `sideways.mp4` | the word `HARBOUR`, stored on its side and shown upright |
| `stripes.png` | black and white stripes, which no video has |

`example/eval-media/queries.tsv` has 16 queries, 12 in Portuguese
and 4 in English, each with its answers: the scene of a video whose
frame is shown in an interval, or a file. The first answer is the
place that the query names, and the others show the same thing
elsewhere, as the picture of a blue square beside the video in
which the square becomes blue. Two queries have no answer. The
example indexes a copy of the files once for each window, none and
1, 2, 3 and 5 seconds (`WINDOWS`), with the model and no model of
speech, and prints for each query three places: of the first record
that is the place named, among all records; of the first record
that is any answer; and of the place named among the records of its
file alone, which says whether the video has a frame of what is
asked, and before its other frames, whatever a picture elsewhere
scores. Then how many are within 1 and within 5, how many of the
first five results of the queries are of the file of a result
before them, and the first score of the queries that nothing
answers. The time of a run is that of the index, the model loaded
in it, and its memory the most the process had (`VmHWM`), on Linux.
The script runs the example that cargo says it built, so a
directory of what is built that the configuration of cargo names is
found as `target` is; `BIN` names a directory in which it is built
already.

On 2026-12-20, at the revision `934500f`, on an Intel Core
i7-12700H with no graphics card asked, `make eval-media` with
Qwen3-VL-Embedding-2B of 4 bits (`Q4_K_M`, SHA-256 `feec6d40...`)
and its projector of 16 bits (`d35b24be...`) printed, for the 14
queries that something answers:

| Window | Records | Bytes of the index | Indexed in | Most memory | Named within 1 | within 5 | Any answer within 1 | within 5 | Named first of its file | Of the first five, of a file before |
|---|---|---|---|---|---|---|---|---|---|---|
| none | 9 | 158,568 | 14.6 s | 2,802,692 kB | 4 | 6 | 8 | 8 | 6 | 0 |
| 1 s | 25 | 291,544 | 36.7 s | 2,802,272 kB | 11 | 13 | 13 | 13 | 14 | 21 |
| 2 s | 20 | 250,000 | 30.8 s | 2,802,216 kB | 11 | 14 | 13 | 14 | 14 | 21 |
| 3 s | 18 | 233,376 | 33.0 s | 2,801,896 kB | 11 | 13 | 13 | 13 | 13 | 20 |
| 5 s | 16 | 216,752 | 29.0 s | 2,802,464 kB | 9 | 12 | 11 | 12 | 12 | 17 |

- Without a window the square that becomes blue, three of the four
  drawings and the diamond have no frame, and no score finds them:
  the picture of a blue square is first for the blue square, and
  the video in which it becomes blue has nothing to give.
- With a window of 1 or 2 seconds every scene that a query names
  has a frame and is the first of its video. The three queries that
  are not first among all records are the two of the red square,
  where the picture of a red square is first and the scene second,
  which is an answer too, and the black cross, which comes fourth
  with a window of 2 seconds and sixth with one of 1: the model
  scores nothing high for it, 0.085 for the record that is first,
  and a window of 1 second has more records of other drawings
  before it.
- A window of 3 seconds has no frame of the cross, which is shown
  from the fourth second to the sixth, after a scene that began at
  the third; one of 5 seconds has the cross and none of the
  triangle. What is shown for less than a window and followed by
  another drawing may begin and end within one.
- What is shown and gone, the picture as before, and what is shown
  until a video ends have a frame with every window since the
  revisions `a348484` and `b5829c4`: at `c0fb270` the window of 5
  seconds had no frame of the diamond, which is shown for a second,
  nor of the bar, the last drawing of its video, 12 records and 9
  of the 14 within 5. Every window has a record more for it than
  at `a348484`, and two with 5 seconds. The scene of what is shown
  until a cut, of `993ae1b`, changes nothing here: the records and
  the places are those that `23d6c75` gave, and no video of the
  files has a cut.
- Two seconds is the window of `aildb index`
  (`scene::WINDOW_MS`): the one at which every scene that a query
  names is within 5, with 20 records where a window of 1 second
  makes 25.
- The word that is stored on its side is first for its query with
  every window: its frame is turned before it is embedded.
- The picture that no video has stays first for its query, and the
  first score of the two queries that nothing answers is at most
  0.134 with every window, where the least first score of the
  others is 0.085: a score does not tell them apart here either.
- With a window, of the 80 first five results of the 16 queries,
  17 to 21 are of the file of a result before them, where none was:
  the scenes of one video come beside one another
  ([TODO.md](TODO.md)).
- The time of a run has the loading of the model in it, and the
  memory is that of the model: neither says much of the window on
  nine small files.

The drawings are no video that is filmed: they say whether a scene
has a frame of what is shown and whether a model finds it by its
name, and not how a window does on what a camera takes.

## What it says

- The places are those of a model of general use on chunks of 40
  lines: where a query names what a function does in the words of
  its comment, the place is 1; where the words are a person's and
  the file says it otherwise, the place is far.
- `hiredis`, in C and by other authors, has the worst places: 6 of
  10 in the first ten.
- The integers of 8 bits changed nothing of any result.
- `recall 0.95` found 0.82 of the ten nearest in `ail`, the one
  corpus with a segment of enough records to be in groups, and all
  of them in the two that have no groups. The share that `recall`
  names is measured with records as queries, and a query in a
  person's words is less like the records than a record is
  ([performance.md](performance.md)). The search that reads on by
  what the query finds found 0.99 of them.
- Of a million vectors of real text, a search with `recall` found
  what it was asked for and more: 0.9806 for 0.95 and 0.9965 for
  0.99, of queries that are words like the records and none of them.
  It read a tenth and three tenths of the records for it. Its time
  at the 99th percentile was that of the exact search on that
  system, 97.34 ms against 92.00 ms, and half of it at the median:
  the queries that read on are the slow ones. The vectors are of
  300 dimensions and of words, not of 768 and of chunks of text, so
  the latency target of [performance.md](performance.md) is not
  what this run is of.
- Of a million passages that this engine embedded, at 768
  dimensions and with queries that people typed, the exact search
  took 34.13 ms at the 99th percentile, which is within the 50 ms of
  the latency target of [performance.md](performance.md), and 74.40
  ms without the integers of 8 bits, which is not. `recall 0.95`
  found 0.9887 of the ten nearest and read 0.1556 of the records,
  in 2.80 ms at the median and 32.30 ms at the 99th percentile: the
  queries that read on take what the exact search takes. Of 238
  queries 165 have an answer among their ten nearest records, and
  `recall` lost it for two of them at 0.95 and for one at 0.99.
- In Portuguese both models find a text by its own words: 16 to 18
  of 24 at the first place, and all 24 within the first three but
  for one run. By other words than the text has, Qwen3 finds 7 of 24
  at the first place and 19 within ten, and nomic 3 and 12. A code
  of a text is found at the first place for 6 of 8 by both. In the
  two repositories Qwen3 has the better places too, and `hiredis` is
  still the worst.
- The file of 16 bits of nomic has no better places than the one of
  4 bits: 1 of the 24 paraphrases at the first place against 3.
- Qwen3 costs time: 151.7 ms for a query on the processor where
  nomic takes 17.1 ms, and 695.50 s to index the 531 records of
  `aildb` where nomic takes 82.51 s. On the card it takes 30.2 ms
  and 47.33 s: it indexes there in less time than nomic does on the
  processor.
- An executable built for a card takes longer as a process for each
  query, 323 ms against 74 ms for nomic, since each process starts
  the card: the card serves a program that keeps the model loaded,
  as `aildb mcp` does, and a run of `aildb index`.
- The vectors of the card are not those of the processor to the
  last bit, and a place can be another: the figures of the two
  differ by one query at the most.
- A score does not tell an answer from none. Of the queries whose
  first record is the right one, from 10 of 24 to 16 of 27 have a
  score that is not above the highest first score of a query that
  nothing answers, whichever the model. The least score that tells
  the two best apart leaves out 9 to 12 of the 12 queries without an
  answer and loses 6 to 14 of the right ones with them; it is 0.7449671 for nomic and
  0.5188432 for Qwen3 on the processor, and for nomic of 4 bits 0.7728808
  on the card. So `--min-score` has no default, and a least score
  is found for one model, one collection and one build
  ([usage.md](usage.md#a-least-score)).
- A model that generates text and is given the four nearest
  passages named the right one for every question whose passage the
  search had found, and said that it did not know for every question
  that no text answers, though mostly with a sentence after those
  words that its instructions do not ask for. What the search does
  not find, no generator answers: at best it says so, and one of the
  three runs has an answer that is wrong and names a passage.
- A file is cut by its lines alone. aildb in AIL cut `.aiw` and
  `.md` files of its two own corpora at functions and headings, so
  its figures for them are not of the same chunks.
