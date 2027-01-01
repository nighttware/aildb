# Performance

What a search costs, measured by a command of this repository on
vectors that it generates. A figure here is one that `make bench`
printed; the run, its day and its machine are named with it.

## What is measured

`make bench` (`benches/search.rs`) generates `N` vectors of `D`
dimensions that lie about `CENTRES` centres, each a centre with noise
added, and `QUERIES` queries: every second one near a centre, as the
records are, and the others anywhere in the space, unlike every
record. The numbers come from a generator of its own, so every run
has the same vectors.

From them it builds an index three ways, with `build` of the library:
plain, with the integers of 8 bits (`--int8`), and with those and
groups (`-g`). For each it says the seconds of the build, the length
of the file, the seconds of `check`, and for each kind of search the
median and the 99th percentile of the time of a search, in
milliseconds.

- A time is of `search` of the library for the ten nearest records,
  from the query vector to the hits, with the names of the ten
  records read: no process is started and nothing is printed. A
  command adds its start and its output to it.
- The searches are **warm**: eight searches are made before a time
  is taken, and the file was just written, so its pages are in the
  memory of the system. A cold search, of a file whose pages are
  not, is in the table of the command alone.
- The records are scored on every processor of the machine, or on as
  many threads as `RAYON_NUM_THREADS` says; both numbers are printed.
- The searches of an index are timed in one order and then in the
  other, `PASSES` (2) times together, so that none has always the
  warmer memory.
- **found** is, for a search that may miss records, the share of the
  ten nearest that it gave, for the queries near a centre and for
  those anywhere. A search without `recall` has to give all of them, in their order, or
  the run ends with an error. The nearest are found before a time is
  taken, from the vectors and not by the integers.
- **scored** is the share of the records that passed the filters
  whose vectors of binary32 were read: 1 without the integers of 8
  bits, and little with them, where the integers decide which
  records can be among the nearest.

The filters are of a field that an eighth of the records have
(`language=l3`) and of a prefix that a sixteenth have (`path^=dir5/`).

## The figures

All three runs: 2026-12-06, the revision `f68a310` with the benchmark
of this commit, rustc 1.99.0, a 12th Gen Intel Core i7-12700H with 20
threads and 61 GB of memory, Linux, the machine doing nothing else,
the measure `cosine`, 200 queries. The last two rows of each are of
the same records written as 16 segments, each with integers and
groups of its own.

`make bench N=1000000 D=768 CENTRES=1024`:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 4.1 | 3130153024 | 0.79 | exact | 70.93 | 75.54 | all | 1.0000 |
| plain | 4.1 | 3130153024 | 0.79 | exact, language=l3 | 15.06 | 16.54 | all | 1.0000 |
| plain | 4.1 | 3130153024 | 0.79 | exact, path^=dir5/ | 10.18 | 11.07 | all | 1.0000 |
| int8 | 7.8 | 3898153056 | 2.82 | exact | 30.43 | 33.16 | all | 0.0010 |
| int8 | 7.8 | 3898153056 | 2.82 | exact, 1 thread | 225.90 | 244.08 | all | 0.0010 |
| int8, groups | 47.5 | 3900910352 | 3.31 | exact | 29.81 | 33.70 | all | 0.0031 |
| int8, groups | 47.5 | 3900910352 | 3.31 | recall 0.95 | 1.16 | 2.11 | 0.970 near, 0.548 anywhere | 0.6023 |
| int8, groups | 47.5 | 3900910352 | 3.31 | exact, language=l3 | 12.17 | 13.65 | all | 0.0058 |
| int8, groups | 47.5 | 3900910352 | 3.31 | exact, path^=dir5/ | 9.76 | 11.56 | all | 0.0075 |
| int8, groups, 16 segments | 25.8 | 3910494536 | 3.34 | exact | 32.27 | 35.12 | all | 0.0012 |
| int8, groups, 16 segments | 25.8 | 3910494536 | 3.34 | recall 0.95 | 3.44 | 4.57 | 0.996 near, 0.069 anywhere | 0.1753 |

`make bench N=100000 D=768`:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 0.4 | 312815520 | 0.09 | exact | 7.75 | 9.45 | all | 1.0000 |
| plain | 0.4 | 312815520 | 0.09 | exact, language=l3 | 1.90 | 2.41 | all | 1.0000 |
| plain | 0.4 | 312815520 | 0.09 | exact, path^=dir5/ | 1.34 | 1.72 | all | 1.0000 |
| int8 | 0.8 | 389615552 | 0.30 | exact | 4.27 | 4.63 | all | 0.0047 |
| int8 | 0.8 | 389615552 | 0.30 | exact, 1 thread | 25.66 | 36.38 | all | 0.0047 |
| int8, groups | 3.1 | 390463832 | 0.34 | exact | 3.45 | 4.45 | all | 0.0126 |
| int8, groups | 3.1 | 390463832 | 0.34 | recall 0.95 | 0.34 | 0.66 | 0.950 near, 0.624 anywhere | 0.7576 |
| int8, groups | 3.1 | 390463832 | 0.34 | exact, language=l3 | 1.43 | 2.29 | all | 0.0232 |
| int8, groups | 3.1 | 390463832 | 0.34 | exact, path^=dir5/ | 1.20 | 1.81 | all | 0.0305 |
| int8, groups, 16 segments | 2.2 | 393518904 | 0.34 | exact | 3.95 | 5.45 | all | 0.0055 |
| int8, groups, 16 segments | 2.2 | 393518904 | 0.34 | recall 0.95 | 1.14 | 1.80 | 1.000 near, 0.194 anywhere | 0.2343 |

`make bench N=10000 D=768 CENTRES=64`:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 0.0 | 31261776 | 0.01 | exact | 1.27 | 1.51 | all | 1.0000 |
| plain | 0.0 | 31261776 | 0.01 | exact, language=l3 | 0.41 | 0.47 | all | 1.0000 |
| plain | 0.0 | 31261776 | 0.01 | exact, path^=dir5/ | 0.31 | 0.40 | all | 1.0000 |
| int8 | 0.1 | 38941808 | 0.03 | exact | 1.30 | 2.15 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 1 thread | 3.45 | 4.45 | all | 0.0205 |
| int8, groups | 0.3 | 39194840 | 0.03 | exact | 0.54 | 0.93 | all | 0.0534 |
| int8, groups | 0.3 | 39194840 | 0.03 | recall 0.95 | 0.14 | 0.29 | 0.978 near, 0.743 anywhere | 0.5874 |
| int8, groups | 0.3 | 39194840 | 0.03 | exact, language=l3 | 0.25 | 0.39 | all | 0.0935 |
| int8, groups | 0.3 | 39194840 | 0.03 | exact, path^=dir5/ | 0.23 | 0.35 | all | 0.1081 |
| int8, groups, 16 segments | 0.2 | 40180200 | 0.03 | exact | 0.66 | 1.07 | all | 0.0248 |
| int8, groups, 16 segments | 0.2 | 40180200 | 0.03 | recall 0.95 | 0.29 | 0.52 | 1.000 near, 0.437 anywhere | 0.2012 |

### The search with `recall` that reads on

The rows `recall 0.95` above are of a search that read the groups its
table names and no other. Since 2026-12-06 it reads on where the
query asks for it
([format.md](format.md#what-a-search-may-leave-out)). The rows below
are of `make bench` before and after that change, both run on
2026-12-06 on one system, which is another than that of the tables
above: the same processor with 16 threads and 15 GB of memory, Linux
6.18 under WSL 2, in a container, rustc 1.100.1, the machine doing
nothing else. Its times are to be compared with each other and not
with those above; the shares that were found are of the records and
the queries alone, and those of the rows *before* are the ones above.
*Before* is the revision `c2174b9`, *after* is that revision with the
search of this commit.

`make bench N=1000000 D=768 CENTRES=1024`:

| index | search | | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|
| int8, groups | exact | before | 83.00 | 196.97 | all | 0.0031 |
| int8, groups | exact | after | 80.63 | 157.69 | all | 0.0031 |
| int8, groups | recall 0.95 | before | 2.41 | 25.35 | 0.970 near, 0.548 anywhere | 0.6023 |
| int8, groups | recall 0.95 | after | 2.98 | 50.30 | 1.000 near, 0.910 anywhere | 0.1260 |
| int8, groups, 16 segments | exact | before | 102.93 | 140.26 | all | 0.0012 |
| int8, groups, 16 segments | exact | after | 94.88 | 140.82 | all | 0.0012 |
| int8, groups, 16 segments | recall 0.95 | before | 28.39 | 40.71 | 0.996 near, 0.069 anywhere | 0.1753 |
| int8, groups, 16 segments | recall 0.95 | after | 37.75 | 94.04 | 0.996 near, 0.332 anywhere | 0.0320 |

`make bench N=100000 D=768`:

| index | search | | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|
| int8, groups | exact | before | 23.50 | 78.67 | all | 0.0126 |
| int8, groups | exact | after | 28.00 | 71.29 | all | 0.0126 |
| int8, groups | recall 0.95 | before | 0.62 | 2.77 | 0.950 near, 0.624 anywhere | 0.7576 |
| int8, groups | recall 0.95 | after | 0.81 | 23.36 | 1.000 near, 0.934 anywhere | 0.3768 |
| int8, groups, 16 segments | exact | before | 50.13 | 76.92 | all | 0.0055 |
| int8, groups, 16 segments | exact | after | 53.08 | 112.99 | all | 0.0055 |
| int8, groups, 16 segments | recall 0.95 | before | 27.13 | 61.00 | 1.000 near, 0.194 anywhere | 0.2343 |
| int8, groups, 16 segments | recall 0.95 | after | 35.59 | 92.30 | 1.000 near, 0.515 anywhere | 0.0715 |

### The command, the threads, the measures and the segments

**Since 2027-01-01** a number of threads has two rows: `1 thread` is
the search that starts them, as `aildb search -t 1` does and as every
table here has it, and `1 thread kept` is of threads that are there for
all the queries, which is what says how a search grows with them. The
command is waited for and no longer asked every 2 ms whether it has
ended, and its memory is of a run of its own. The tables here are from
before. With an index of 2,000 records of 768 dimensions the median of
`search, exact` was 4.45 and 4.35 ms asked and 4.04 and 3.91 ms waited
for, in two runs by turns; with 100,000 it was 6.06 and 5.82 and then
6.12 and 6.20, which is no difference.

Since 2026-12-07 `make bench` has rows that it had not: the exact
search on 1, 2, 4 and 8 threads; the records of `language=l3` as an
index of their own, which is the least a filter by the language
could cost; and a second table, of the executable itself. Its builds
are `aildb build`, with the most memory that is no page of a file
that the process was seen with, asked of Linux every 2 ms. Its
searches are 50 of `aildb search -x` for ten records of the index of
the second build, each a process that is started and prints its
lines; the cold ones are 8 of them, each after `dd` with
`iflag=nocache` took the pages of the file out of the memory of the
system. The last row is `aildb compact` of the index of several
segments. `SEGMENTS=` is how many those are.

All of these were run on 2026-12-07 at the revision `96099f0` with
the benchmark of this commit, on the system of the subsection above,
whose times are not to be compared with those of the first tables.
On it a search that is given every thread is slower than one that is
given four, which the machine of the first tables does not show: its
16 threads are those of a virtual machine. The times of two rows
that differ by less than a half are not told apart there. The
subsection after this one has the same runs on that machine without
WSL 2, where it is not so.

`make bench`, 100,000 records, the measure `cosine`:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 1.3 | 312815520 | 0.11 | exact | 20.92 | 44.08 | all | 1.0000 |
| plain | 1.3 | 312815520 | 0.11 | exact, language=l3 | 17.68 | 30.60 | all | 1.0000 |
| plain | 1.3 | 312815520 | 0.11 | exact, path^=dir5/ | 17.52 | 32.35 | all | 1.0000 |
| int8 | 1.7 | 389615552 | 0.35 | exact | 35.15 | 55.37 | all | 0.0047 |
| int8 | 1.7 | 389615552 | 0.35 | exact, 1 thread | 30.98 | 44.91 | all | 0.0047 |
| int8 | 1.7 | 389615552 | 0.35 | exact, 2 threads | 17.63 | 26.44 | all | 0.0047 |
| int8 | 1.7 | 389615552 | 0.35 | exact, 4 threads | 13.86 | 23.70 | all | 0.0047 |
| int8 | 1.7 | 389615552 | 0.35 | exact, 8 threads | 22.52 | 64.51 | all | 0.0047 |
| int8, groups | 11.9 | 390463832 | 0.42 | exact | 20.90 | 66.02 | all | 0.0126 |
| int8, groups | 11.9 | 390463832 | 0.42 | recall 0.95 | 0.85 | 19.10 | 1.000 near, 0.934 anywhere | 0.3768 |
| int8, groups | 11.9 | 390463832 | 0.42 | exact, language=l3 | 10.25 | 63.32 | all | 0.0232 |
| int8, groups | 11.9 | 390463832 | 0.42 | exact, path^=dir5/ | 18.80 | 62.07 | all | 0.0305 |
| int8, groups, 16 segments | 31.1 | 393518904 | 0.42 | exact | 51.55 | 99.21 | all | 0.0055 |
| int8, groups, 16 segments | 31.1 | 393518904 | 0.42 | recall 0.95 | 32.22 | 82.33 | 1.000 near, 0.515 anywhere | 0.0715 |
| int8, groups, of language=l3 alone | 3.5 | 49049304 | 0.05 | exact | 35.86 | 62.42 | all | 0.0263 |

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| build --int8 | 2.2 | 2.7 | | |
| build --int8 -g | 12.0 | 5.5 | | |
| search, exact | | | 49.94 | 135.04 |
| search, exact, cold | | | 323.81 | 450.48 |
| compact, 16 segments | 12.0 | 5.4 | | |

`make bench MEASURE=l2` and `make bench MEASURE=dot`, the rows that
are of the measure:

| measure | index | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|
| l2 | int8 | exact | 35.38 | 48.47 | all | 0.0082 |
| l2 | int8 | exact, 4 threads | 18.25 | 28.53 | all | 0.0082 |
| l2 | int8, groups | exact | 34.82 | 68.29 | all | 0.0254 |
| l2 | int8, groups | recall 0.95 | 0.98 | 5.63 | 0.998 near, 0.115 anywhere | 0.3519 |
| l2 | int8, groups, 16 segments | exact | 83.93 | 128.48 | all | 0.0117 |
| l2 | int8, groups, 16 segments | recall 0.95 | 36.12 | 85.31 | 1.000 near, 0.395 anywhere | 0.0487 |
| dot | int8 | exact | 34.91 | 48.93 | all | 0.0038 |
| dot | int8 | exact, 4 threads | 12.91 | 21.43 | all | 0.0038 |
| dot | int8, groups | exact | 18.89 | 70.01 | all | 0.0119 |
| dot | int8, groups | recall 0.95 | 6.66 | 28.75 | 1.000 near, 0.938 anywhere | 0.1913 |
| dot | int8, groups, 16 segments | exact | 48.72 | 81.63 | all | 0.0044 |
| dot | int8, groups, 16 segments | recall 0.95 | 57.56 | 108.28 | 0.981 near, 0.694 anywhere | 0.0226 |

| measure | by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|---|
| l2 | build --int8 | 1.7 | 1.8 | | |
| l2 | build --int8 -g | 11.1 | 5.5 | | |
| l2 | search, exact | | | 50.84 | 105.45 |
| l2 | search, exact, cold | | | 287.23 | 383.74 |
| l2 | compact, 16 segments | 12.1 | 5.5 | | |
| dot | build --int8 | 1.6 | 1.8 | | |
| dot | build --int8 -g | 12.4 | 5.5 | | |
| dot | search, exact | | | 42.68 | 97.02 |
| dot | search, exact, cold | | | 254.51 | 871.49 |
| dot | compact, 16 segments | 12.5 | 5.5 | | |

A search by `recall` with `l2` expects the records of a group
farther than its mean since the commit that has this paragraph, and
a search of any measure scores fewer vectors after the first groups
([format.md](format.md), "What a search may leave out"). The same
three runs, made again that day on that system with the search of
that commit, which follows `b4def62`, gave for the searches with
`recall`:

| measure | index | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|
| l2 | int8, groups | exact | 32.52 | 63.90 | all | 0.0254 |
| l2 | int8, groups | recall 0.95 | 4.52 | 26.69 | 0.998 near, 0.895 anywhere | 0.2491 |
| l2 | int8, groups, 16 segments | exact | 86.61 | 127.37 | all | 0.0117 |
| l2 | int8, groups, 16 segments | recall 0.95 | 133.71 | 261.96 | 1.000 near, 0.909 anywhere | 0.0407 |
| cosine | int8, groups | recall 0.95 | 0.72 | 20.78 | 1.000 near, 0.934 anywhere | 0.2820 |
| cosine | int8, groups, 16 segments | recall 0.95 | 31.94 | 82.59 | 1.000 near, 0.515 anywhere | 0.0614 |
| dot | int8, groups | recall 0.95 | 6.12 | 30.72 | 1.000 near, 0.938 anywhere | 0.1390 |
| dot | int8, groups, 16 segments | recall 0.95 | 51.09 | 105.23 | 0.981 near, 0.694 anywhere | 0.0169 |

`make bench SEGMENTS=4`, `SEGMENTS=64` and `SEGMENTS=256`, the
measure `cosine`, with the rows of 16 segments from above; the one
segment is that of the run with 64:

| segments | build s | bytes | exact p50 ms | exact p99 ms | recall 0.95 p50 ms | p99 ms | found | compact s | memory MiB |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 10.6 | 390463832 | 20.58 | 62.81 | 0.66 | 20.44 | 1.000 near, 0.934 anywhere | | |
| 4 | 19.8 | 391504176 | 44.11 | 84.25 | 14.91 | 66.11 | 1.000 near, 0.725 anywhere | 12.0 | 5.5 |
| 16 | 31.1 | 393518904 | 51.55 | 99.21 | 32.22 | 82.33 | 1.000 near, 0.515 anywhere | 12.0 | 5.4 |
| 64 | 56.3 | 397530616 | 56.66 | 104.24 | 67.67 | 132.73 | 1.000 near, 0.938 anywhere | 11.7 | 5.5 |
| 256 | 110.8 | 405482080 | 60.78 | 94.27 | 65.58 | 125.54 | 1.000 near, 0.980 anywhere | 10.8 | 5.6 |

### The same rows on Windows, without WSL 2

The system of the subsection above is Linux under WSL 2 on a Windows
that is itself a virtual machine. The same runs were made on that
Windows on 2026-12-09 at the revision `2bfdf96`: Windows 11 as a
guest of QEMU with 16 threads of that processor and 32 GB of memory,
rustc 1.96.0, nothing else given to the machine. It has no `make`,
so each run is `cargo bench --bench search --no-default-features`
with the variables that `make bench` sets; the embedding engine,
which the benchmark does not call, is left out. The memory of a
build and the cold searches are asked of Linux and are not measured
there. It is one virtual machine less and still no machine that is
none, and its times are to be compared with each other.

`N=100000 D=768 CENTRES=256 QUERIES=200 MEASURE=cosine RECALL=0.95
SEGMENTS=16`, which are the values of `make bench`:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 6.9 | 312815520 | 1.36 | exact | 9.88 | 12.42 | all | 1.0000 |
| plain | 6.9 | 312815520 | 1.36 | exact, language=l3 | 3.81 | 5.78 | all | 1.0000 |
| plain | 6.9 | 312815520 | 1.36 | exact, path^=dir5/ | 3.25 | 5.36 | all | 1.0000 |
| int8 | 9.5 | 389615552 | 2.67 | exact | 7.08 | 9.93 | all | 0.0047 |
| int8 | 9.5 | 389615552 | 2.67 | exact, 1 thread | 31.14 | 48.87 | all | 0.0047 |
| int8 | 9.5 | 389615552 | 2.67 | exact, 2 threads | 17.18 | 25.31 | all | 0.0047 |
| int8 | 9.5 | 389615552 | 2.67 | exact, 4 threads | 12.20 | 16.93 | all | 0.0047 |
| int8 | 9.5 | 389615552 | 2.67 | exact, 8 threads | 9.51 | 12.34 | all | 0.0047 |
| int8, groups | 9.8 | 390463832 | 2.88 | exact | 6.47 | 11.70 | all | 0.0124 |
| int8, groups | 9.8 | 390463832 | 2.88 | recall 0.95 | 1.04 | 5.31 | 1.000 near, 0.934 anywhere | 0.2820 |
| int8, groups | 9.8 | 390463832 | 2.88 | exact, language=l3 | 3.44 | 7.52 | all | 0.0223 |
| int8, groups | 9.8 | 390463832 | 2.88 | exact, path^=dir5/ | 3.06 | 8.13 | all | 0.0295 |
| int8, groups, 16 segments | 8.2 | 393518904 | 2.74 | exact | 8.81 | 12.11 | all | 0.0055 |
| int8, groups, 16 segments | 8.2 | 393518904 | 2.74 | recall 0.95 | 4.38 | 8.70 | 1.000 near, 0.515 anywhere | 0.0614 |
| int8, groups, of language=l3 alone | 1.2 | 49049304 | 0.34 | exact | 1.86 | 3.64 | all | 0.0166 |

| by the command | s | p50 ms | p99 ms |
|---|---|---|---|
| build --int8 | 7.6 | | |
| build --int8 -g | 12.3 | | |
| search, exact | | 98.07 | 139.68 |
| compact, 16 segments | 10.0 | | |

`MEASURE=l2` and `MEASURE=dot`, the rows that are of the measure:

| measure | index | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|
| l2 | int8 | exact | 9.42 | 12.20 | all | 0.0082 |
| l2 | int8 | exact, 4 threads | 15.80 | 21.55 | all | 0.0082 |
| l2 | int8, groups | exact | 7.84 | 12.95 | all | 0.0254 |
| l2 | int8, groups | recall 0.95 | 2.91 | 7.66 | 0.998 near, 0.895 anywhere | 0.2491 |
| l2 | int8, groups, 16 segments | exact | 12.22 | 18.30 | all | 0.0117 |
| l2 | int8, groups, 16 segments | recall 0.95 | 12.37 | 24.17 | 1.000 near, 0.909 anywhere | 0.0407 |
| dot | int8 | exact | 7.06 | 10.57 | all | 0.0038 |
| dot | int8 | exact, 4 threads | 14.25 | 18.67 | all | 0.0038 |
| dot | int8, groups | exact | 7.12 | 13.83 | all | 0.0100 |
| dot | int8, groups | recall 0.95 | 1.64 | 5.51 | 1.000 near, 0.938 anywhere | 0.1390 |
| dot | int8, groups, 16 segments | exact | 9.98 | 17.70 | all | 0.0044 |
| dot | int8, groups, 16 segments | recall 0.95 | 5.39 | 11.55 | 0.981 near, 0.694 anywhere | 0.0169 |

| measure | by the command | s | p50 ms | p99 ms |
|---|---|---|---|---|
| l2 | build --int8 | 7.9 | | |
| l2 | build --int8 -g | 11.6 | | |
| l2 | search, exact | | 125.43 | 173.72 |
| l2 | compact, 16 segments | 10.2 | | |
| dot | build --int8 | 13.1 | | |
| dot | build --int8 -g | 14.4 | | |
| dot | search, exact | | 125.28 | 207.61 |
| dot | compact, 16 segments | 15.2 | | |

`SEGMENTS=4`, `SEGMENTS=64` and `SEGMENTS=256`, the measure `cosine`,
with the rows of 16 segments from above; the one segment is that of
the run with 64:

| segments | build s | bytes | exact p50 ms | exact p99 ms | recall 0.95 p50 ms | p99 ms | found | compact s |
|---|---|---|---|---|---|---|---|---|
| 1 | 11.6 | 390463832 | 6.28 | 9.94 | 0.81 | 3.63 | 1.000 near, 0.934 anywhere | |
| 4 | 8.6 | 391504176 | 6.03 | 10.60 | 2.82 | 6.00 | 1.000 near, 0.725 anywhere | 10.3 |
| 16 | 8.2 | 393518904 | 8.81 | 12.11 | 4.38 | 8.70 | 1.000 near, 0.515 anywhere | 10.0 |
| 64 | 10.3 | 397530616 | 12.21 | 16.39 | 8.75 | 13.72 | 1.000 near, 0.938 anywhere | 10.3 |
| 256 | 11.0 | 405482080 | 16.48 | 25.12 | 12.25 | 16.68 | 1.000 near, 0.980 anywhere | 10.3 |

The rows that the four runs of `cosine` share are not the same in
each: the exact search of a plain index took 9.38 ms to 11.54 ms at
the median and the search with `recall` 0.81 ms to 1.04 ms, so two
times that differ by less than a quarter are not told apart here
either.

### The spread of a group as a number of the file

Since 2026-12-09 the groups part says the spread of each group, which
a search by `recall` with `l2` had computed from 2 records of the
group at every search ([format.md](format.md#groups)). `make bench
MEASURE=l2` before and after, both on 2026-12-09 on the machine of
the first tables, which is no virtual one: the 12th Gen Intel Core
i7-12700H with 20 threads and 61 GB of memory, Linux 7.0, rustc
1.99.0. *Before* is the revision `35e79dd`, *after* is that revision
with the groups part and the search of this commit.

| index | search | | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|
| int8, groups | exact | before | 4.27 | 5.48 | all | 0.0254 |
| int8, groups | exact | after | 4.68 | 6.52 | all | 0.0254 |
| int8, groups | recall 0.95 | before | 1.31 | 2.99 | 0.998 near, 0.895 anywhere | 0.2491 |
| int8, groups | recall 0.95 | after | 0.98 | 2.50 | 1.000 near, 0.888 anywhere | 0.2557 |
| int8, groups, 16 segments | exact | before | 4.64 | 5.63 | all | 0.0117 |
| int8, groups, 16 segments | exact | after | 5.26 | 7.60 | all | 0.0117 |
| int8, groups, 16 segments | recall 0.95 | before | 4.68 | 7.28 | 1.000 near, 0.909 anywhere | 0.0407 |
| int8, groups, 16 segments | recall 0.95 | after | 2.34 | 5.70 | 1.000 near, 0.855 anywhere | 0.0534 |

The file is 4 bytes a group longer: 390542128 bytes where it was
390540928, and 393468312 where it was 393463360 in 16 segments. The
exact search reads no spread, and its two rows differ by what two
runs differ.

### The groups of a segment that is appended

Since 2026-12-09 a segment that is appended has as many groups as
the index it joins asks for: the square root of the records of the
index with it, where it was that of its own records, but groups of
16 records at the least; and a search ranks the groups of each
segment on a thread of its own. The rows of 16 segments of `make
bench` are written so, each segment after those before it, so the
first has 79 groups and the last 316. `make bench` and `make bench
MEASURE=l2` before and after, both on 2026-12-09 on the machine of
the subsection above. *Before* is the revision `9a46fc6`, *after* is
that revision with the benchmark, the groups and the search of this
commit.

| measure | search | | build s | bytes | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| cosine | exact | before | 2.2 | 393523896 | 4.00 | 5.20 | all | 0.0055 |
| cosine | exact | after | 5.4 | 399582888 | 4.10 | 5.61 | all | 0.0078 |
| cosine | recall 0.95 | before | 2.2 | 393523896 | 1.44 | 2.87 | 1.000 near, 0.515 anywhere | 0.0614 |
| cosine | recall 0.95 | after | 5.4 | 399582888 | 0.91 | 2.08 | 1.000 near, 0.837 anywhere | 0.0914 |
| l2 | exact | before | 2.2 | 393468312 | 4.63 | 6.31 | all | 0.0117 |
| l2 | exact | after | 5.5 | 399990520 | 4.78 | 6.65 | all | 0.0124 |
| l2 | recall 0.95 | before | 2.2 | 393468312 | 2.25 | 5.01 | 1.000 near, 0.855 anywhere | 0.0534 |
| l2 | recall 0.95 | after | 5.5 | 399990520 | 1.86 | 3.59 | 1.000 near, 0.925 anywhere | 0.0979 |

`make bench MEASURE=dot` after: 4.33 ms and 6.78 ms for the exact
search, and with `recall 0.95` 1.16 ms and 2.46 ms, 0.990 near and
0.836 anywhere, where the same records and queries had 0.981 and
0.694 in the tables above.

Every segment with the 316 groups of the whole index, in a run that
was not kept, found 0.933 of the ten nearest with `cosine`, which is
what one segment finds, for 3.03 ms at the median of a search with
`recall` and 5.88 ms of an exact one before the groups were ranked on
several threads, and a build of 7.5 s; 158 groups each found 0.782
and 632 found 0.984.

### On a machine that is no virtual one

The rows of the last subsections that are of the threads, of the
command and of the segments were of two systems that are guests of
another. On 2026-12-09 every run of this page was made again on the
machine of the first tables, which is none: the 12th Gen Intel Core
i7-12700H with 20 threads and 61 GB of memory, Linux 7.0, rustc
1.99.0, at the revision `90797f9`, no other program computing. Its
index of several segments is written as the subsection above says,
and its groups part has the spread, so its rows are of the search as
it is now.

`make bench`, 100,000 records, the measure `cosine`:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 0.4 | 312815520 | 0.08 | exact | 7.76 | 8.41 | all | 1.0000 |
| plain | 0.4 | 312815520 | 0.08 | exact, language=l3 | 1.94 | 2.42 | all | 1.0000 |
| plain | 0.4 | 312815520 | 0.08 | exact, path^=dir5/ | 1.32 | 1.55 | all | 1.0000 |
| int8 | 1.0 | 389615552 | 0.28 | exact | 4.27 | 4.68 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.28 | exact, 1 thread | 24.90 | 35.04 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.28 | exact, 2 threads | 15.80 | 20.21 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.28 | exact, 4 threads | 9.53 | 11.56 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.28 | exact, 8 threads | 5.68 | 7.04 | all | 0.0047 |
| int8, groups | 3.0 | 390464928 | 0.33 | exact | 3.44 | 4.36 | all | 0.0124 |
| int8, groups | 3.0 | 390464928 | 0.33 | recall 0.95 | 0.50 | 1.42 | 1.000 near, 0.934 anywhere | 0.2820 |
| int8, groups | 3.0 | 390464928 | 0.33 | exact, language=l3 | 1.40 | 2.23 | all | 0.0223 |
| int8, groups | 3.0 | 390464928 | 0.33 | exact, path^=dir5/ | 1.16 | 1.94 | all | 0.0295 |
| int8, groups, 16 segments | 5.4 | 399582888 | 0.32 | exact | 4.04 | 5.44 | all | 0.0078 |
| int8, groups, 16 segments | 5.4 | 399582888 | 0.32 | recall 0.95 | 0.92 | 2.06 | 1.000 near, 0.837 anywhere | 0.0914 |
| int8, groups, of language=l3 alone | 0.3 | 49049752 | 0.04 | exact | 0.55 | 0.78 | all | 0.0166 |

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| build --int8 | 1.0 | 2.7 | | |
| build --int8 -g | 3.0 | 5.8 | | |
| search, exact | | | 6.55 | 10.63 |
| search, exact, cold | | | 8.33 | 8.62 |
| compact, 16 segments | 3.0 | 5.8 | | |

`make bench N=1000000 D=768 CENTRES=1024`:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 3.9 | 3130153024 | 0.89 | exact | 85.73 | 90.96 | all | 1.0000 |
| plain | 3.9 | 3130153024 | 0.89 | exact, language=l3 | 17.79 | 19.25 | all | 1.0000 |
| plain | 3.9 | 3130153024 | 0.89 | exact, path^=dir5/ | 11.17 | 12.38 | all | 1.0000 |
| int8 | 10.3 | 3898153056 | 2.97 | exact | 31.12 | 33.07 | all | 0.0010 |
| int8 | 10.3 | 3898153056 | 2.97 | exact, 1 thread | 247.31 | 261.82 | all | 0.0010 |
| int8 | 10.3 | 3898153056 | 2.97 | exact, 2 threads | 129.58 | 139.13 | all | 0.0010 |
| int8 | 10.3 | 3898153056 | 2.97 | exact, 4 threads | 72.87 | 86.67 | all | 0.0010 |
| int8 | 10.3 | 3898153056 | 2.97 | exact, 8 threads | 47.08 | 57.35 | all | 0.0010 |
| int8, groups | 48.1 | 3900913928 | 3.49 | exact | 30.46 | 34.63 | all | 0.0027 |
| int8, groups | 48.1 | 3900913928 | 3.49 | recall 0.95 | 1.87 | 5.10 | 1.000 near, 0.910 anywhere | 0.0965 |
| int8, groups | 48.1 | 3900913928 | 3.49 | exact, language=l3 | 12.80 | 14.87 | all | 0.0049 |
| int8, groups | 48.1 | 3900913928 | 3.49 | exact, path^=dir5/ | 9.96 | 12.22 | all | 0.0063 |
| int8, groups, 16 segments | 127.7 | 3930650848 | 3.51 | exact | 33.43 | 37.79 | all | 0.0018 |
| int8, groups, 16 segments | 127.7 | 3930650848 | 3.51 | recall 0.95 | 3.43 | 7.51 | 1.000 near, 0.698 anywhere | 0.0453 |
| int8, groups, of language=l3 alone | 4.0 | 488378328 | 0.45 | exact | 4.03 | 5.82 | all | 0.0034 |

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| build --int8 | 10.3 | 2.7 | | |
| build --int8 -g | 47.6 | 14.7 | | |
| search, exact | | | 42.65 | 51.30 |
| search, exact, cold | | | 44.86 | 47.75 |
| compact, 16 segments | 46.9 | 14.4 | | |

`make bench N=10000 D=768 CENTRES=64`:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 0.0 | 31261776 | 0.01 | exact | 1.28 | 1.53 | all | 1.0000 |
| plain | 0.0 | 31261776 | 0.01 | exact, language=l3 | 0.40 | 0.57 | all | 1.0000 |
| plain | 0.0 | 31261776 | 0.01 | exact, path^=dir5/ | 0.30 | 0.42 | all | 1.0000 |
| int8 | 0.1 | 38941808 | 0.03 | exact | 1.46 | 2.13 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 1 thread | 3.70 | 4.54 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 2 threads | 2.64 | 2.90 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 4 threads | 1.96 | 2.18 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 8 threads | 1.96 | 2.12 | all | 0.0205 |
| int8, groups | 0.3 | 39195168 | 0.03 | exact | 0.54 | 0.91 | all | 0.0508 |
| int8, groups | 0.3 | 39195168 | 0.03 | recall 0.95 | 0.19 | 0.47 | 1.000 near, 0.972 anywhere | 0.3724 |
| int8, groups | 0.3 | 39195168 | 0.03 | exact, language=l3 | 0.25 | 0.49 | all | 0.0908 |
| int8, groups | 0.3 | 39195168 | 0.03 | exact, path^=dir5/ | 0.23 | 0.39 | all | 0.1048 |
| int8, groups, 16 segments | 0.2 | 40796368 | 0.03 | exact | 0.57 | 0.87 | all | 0.0275 |
| int8, groups, 16 segments | 0.2 | 40796368 | 0.03 | recall 0.95 | 0.28 | 0.57 | 1.000 near, 0.865 anywhere | 0.1133 |
| int8, groups, of language=l3 alone | 0.0 | 4973240 | 0.00 | exact | 0.15 | 0.21 | all | 0.0764 |

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| build --int8 | 0.1 | 2.8 | | |
| build --int8 -g | 0.3 | 3.2 | | |
| search, exact | | | 4.35 | 4.45 |
| search, exact, cold | | | 4.34 | 4.39 |
| compact, 16 segments | 0.3 | 3.9 | | |

`make bench MEASURE=l2` and `make bench MEASURE=dot`, the rows that
are of the measure:

| measure | index | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|
| l2 | int8 | exact | 4.98 | 5.99 | all | 0.0082 |
| l2 | int8 | exact, 4 threads | 11.22 | 13.48 | all | 0.0082 |
| l2 | int8, groups | exact | 4.26 | 5.73 | all | 0.0254 |
| l2 | int8, groups | recall 0.95 | 0.92 | 2.68 | 1.000 near, 0.888 anywhere | 0.2557 |
| l2 | int8, groups, 16 segments | exact | 4.89 | 6.53 | all | 0.0124 |
| l2 | int8, groups, 16 segments | recall 0.95 | 1.81 | 3.70 | 1.000 near, 0.925 anywhere | 0.0979 |
| dot | int8 | exact | 4.27 | 4.67 | all | 0.0038 |
| dot | int8 | exact, 4 threads | 9.84 | 11.34 | all | 0.0038 |
| dot | int8, groups | exact | 3.39 | 4.60 | all | 0.0100 |
| dot | int8, groups | recall 0.95 | 0.55 | 1.53 | 1.000 near, 0.938 anywhere | 0.1390 |
| dot | int8, groups, 16 segments | exact | 4.19 | 6.06 | all | 0.0058 |
| dot | int8, groups, 16 segments | recall 0.95 | 1.10 | 2.30 | 0.990 near, 0.836 anywhere | 0.0360 |

| measure | by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|---|
| l2 | build --int8 | 0.6 | 1.8 |  |  |
| l2 | build --int8 -g | 2.8 | 5.8 |  |  |
| l2 | search, exact |  |  | 8.53 | 12.01 |
| l2 | search, exact, cold |  |  | 9.21 | 10.80 |
| l2 | compact, 16 segments | 3.0 | 5.7 |  |  |
| dot | build --int8 | 0.6 | 1.8 |  |  |
| dot | build --int8 -g | 2.8 | 5.7 |  |  |
| dot | search, exact |  |  | 7.11 | 10.97 |
| dot | search, exact, cold |  |  | 7.82 | 8.54 |
| dot | compact, 16 segments | 3.0 | 5.7 |  |  |

`make bench SEGMENTS=4`, `SEGMENTS=64` and `SEGMENTS=256`, the
measure `cosine`, with the rows of 16 segments from above; the one
segment is that of the run with 64:

| segments | build s | bytes | exact p50 ms | exact p99 ms | recall 0.95 p50 ms | p99 ms | found | compact s | memory MiB |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 3.0 | 390464928 | 3.41 | 4.59 | 0.47 | 1.38 | 1.000 near, 0.934 anywhere | | |
| 4 | 4.4 | 392269384 | 3.20 | 4.88 | 0.54 | 1.36 | 1.000 near, 0.844 anywhere | 3.0 | 5.7 |
| 16 | 5.4 | 399582888 | 4.04 | 5.44 | 0.92 | 2.06 | 1.000 near, 0.837 anywhere | 3.0 | 5.8 |
| 64 | 3.1 | 408291560 | 5.75 | 7.43 | 2.97 | 4.64 | 1.000 near, 0.915 anywhere | 3.0 | 5.7 |
| 256 | 1.7 | 408652320 | 6.12 | 7.58 | 5.35 | 7.12 | 1.000 near, 0.990 anywhere | 3.2 | 5.8 |

The files of those runs were in `/tmp`, which is memory on that
machine, so `dd` took no page of them out and the rows `cold` above
are of no disk. `TMPDIR=build/tmp make bench`, with the files on a
disk of NVMe, the same day:

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| search, exact | | | 6.46 | 8.68 |
| search, exact, cold | | | 46.17 | 50.20 |

### The originals compressed

`make originals DIR=DIRECTORY` (`examples/originals.rs`) attaches every
file of a directory to an index of version 1 and to one of version 2,
beside 5,000 records of 768 dimensions whose vectors are generated, and
compacts each. No model is asked, so the writing is that of the files
and the records alone. Run on 2027-01-01 at revision `4373735`, on a
12th Gen Intel(R) Core(TM) i7-12700H, for eight directories: files of
the repository, files that the system had installed, and a recording of
five minutes that ffmpeg put together from its sounds, as WAV and as
MP3.

The bytes that are stored. Version 1 stores the bytes of the files;
"distinct" is what sharing alone would leave of them:

| files | number | bytes | distinct | version 2 | and compacted |
|---|---|---|---|---|---|
| texts in Portuguese | 24 | 18,108 | 18,108 | 11,316 | 11,316 |
| sources and pages of this repository | 249 | 3,009,504 | 3,009,504 | 1,004,753 | 1,004,753 |
| `/usr/share/doc` | 6,000 | 99,484,887 | 76,691,519 | 24,821,419 | 19,064,840 |
| PDF and Office files | 12 | 1,029,737 | 1,029,737 | 574,161 | 574,161 |
| photographs of JPEG | 9 | 21,856,137 | 21,856,137 | 21,856,137 | 21,856,137 |
| short sounds | 157 | 9,424,495 | 9,178,307 | 8,126,115 | 7,884,835 |
| a recording, WAV and MP3 | 2 | 31,608,053 | 31,608,053 | 18,876,233 | 18,876,233 |
| pictures and videos of the tests | 40 | 299,769 | 296,417 | 152,260 | 150,654 |

The times in milliseconds, version 1 / version 2, before the
compaction, of files whose pages are in the memory of the system. The
last three are medians of 400; a file that is opened is
summed and read, and a read is of 64 KiB, or of less from a smaller
file, at any place of the largest file:

| files | written | `check` | every file summed | a file opened | a read | opened and searched |
|---|---|---|---|---|---|---|
| texts in Portuguese | 48.1 / 58.3 | 11.9 / 12.1 | 0.0 / 0.1 | 0.001 / 0.006 | 0.000 / 0.000 | 1.200 / 1.210 |
| sources and pages of this repository | 50.5 / 104.7 | 11.8 / 14.4 | 1.4 / 3.9 | 0.005 / 0.020 | 0.001 / 0.001 | 1.303 / 1.287 |
| `/usr/share/doc` | 166.9 / 336.3 | 17.6 / 75.1 | 46.6 / 105.2 | 0.003 / 0.012 | 0.001 / 0.077 | 3.433 / 2.771 |
| PDF and Office files | 53.4 / 50.7 | 12.3 / 12.2 | 0.5 / 0.8 | 0.001 / 0.009 | 0.001 / 0.001 | 1.237 / 1.234 |
| photographs of JPEG | 65.1 / 160.2 | 14.1 / 13.5 | 10.4 / 10.2 | 0.891 / 0.873 | 0.001 / 0.002 | 1.241 / 1.240 |
| short sounds | 57.9 / 86.3 | 12.3 / 16.7 | 4.3 / 7.9 | 0.017 / 0.034 | 0.001 / 0.193 | 1.337 / 1.296 |
| a recording, WAV and MP3 | 72.9 / 215.0 | 13.4 / 42.6 | 14.5 / 42.7 | 1.553 / 2.388 | 0.003 / 0.255 | 1.179 / 1.160 |
| pictures and videos of the tests | 60.0 / 62.0 | 12.1 / 11.8 | 0.1 / 0.3 | 0.002 / 0.011 | 0.001 / 0.001 | 1.215 / 1.213 |

- The sources of this repository are stored in a third of their bytes,
  the files of `/usr/share/doc` in a fourth, and in a fifth once equal
  ones are one block. Photographs are stored as they are.
- A search decodes no original, which a test counts
  (`tests/index_compressed.rs`). One of an index as it is, with
  `--stale` or of the file of an index, reads nothing of them but the
  headers of their blocks, as every opening of an index does.
- One of a directory refreshes its index first, and that run looks at
  the block and at the table of frames of every original, which is
  beside the header. At revision `87c1c8c`, on the same day and
  machine, `make originals` took 1.007 ms to look at the 6,000 of
  `/usr/share/doc` in version 2, and 0.607 in version 1, where opening
  the index took 2.049 and 3.294.
- What costs more is the writing, `check` and the reading of an
  original.
- A compaction writes the new file beside the old one, in either
  version, so the disk holds both until it ends.
- No real index of a person's documents was measured: what one saves
  depends on what is in it, and its vectors and the texts of its
  records are not compressed.

## What they say

**The target.** The target that was proposed, and still waits for
review, is a warm search of 1,000,000 records of 768 dimensions
within 50 ms at the 99th percentile, with 0.95 of the ten nearest
records. On this machine:

- the exact search with the integers of 8 bits meets it with every
  one of the ten nearest: 33.16 ms;
- the search with `recall 0.95` that read the groups of its table
  alone met it at 2.11 ms for queries that are like the records, of
  which it found 0.970, and did not for queries that are unlike
  every record, of which it found 0.548. The search that reads on
  found all of the first and 0.910 of the second, still short of
  0.95, at a 99th percentile twice that of the search before it on
  the system both were measured on, and a third of that of the exact
  search there;
- the exact search of a plain index does not: 75.54 ms;
- on 2026-12-09, with the search as it is now ("On a machine that is
  no virtual one"): 33.07 ms for the exact search with the integers,
  90.96 ms for a plain index, and 5.10 ms for the search with `recall
  0.95`, which found every one of the ten nearest of a query like
  the records and 0.910 of one unlike them.

**The integers of 8 bits** more than halve an exact search of a
million records, for a file a quarter longer, and change nothing of
its result: a thousandth of the vectors are read after them.

**The groups** do not make an exact search faster at 768 dimensions:
29.81 ms against 30.43 ms. The bound that lets a group be left out
is seldom met where every distance is nearly the same. Their gain is
the search that may miss records, twenty-six times faster at a
million.

**`recall` is a share measured on the records themselves** when the
index is built, and a search that read the groups of that table
alone found about half of the ten nearest for a query unlike every
record. A search now reads on by what the query itself finds, which
costs a query that is like the records little, 2.98 ms against 2.41
ms at the median of a million, and gives the others most of what
they missed: 0.910 against 0.548 at a million records, 0.934 against
0.624 at a hundred thousand. Their searches are the slow ones of the
99th percentile, 50.30 ms against 25.35 ms. It is still a search
that may miss; one that must not is made without `recall`.

**A filter** makes a search faster by the share of the records it
leaves, less the cost of reading the fields.

**The build with groups** takes 47.5 s for a million records, against
7.8 s without them.

**One thread** scores a million records in 244.08 ms at the 99th
percentile where twenty take 33.16 ms: the search of every record is
what the threads are for, and a machine of few processors does not
meet the target with it.

**Sixteen segments** cost an exact search little: 35.12 ms against
33.70 ms for one segment with groups. A search with `recall` loses
more. It takes the probes of the table of each segment, so it is
slower, and for queries that are unlike every record the search that
read those groups alone found 0.069 of the ten nearest where one
segment found 0.548: each segment gives the share of its own nearest
records, few of which are among the ten nearest of all. The search
that reads on found 0.332 where one segment found 0.910. A segment
of a sixteenth of the records has a quarter of the groups, here
fewer groups than the records have centres, so the mean of a group
says little of where its records are, and the share that a query
measures reaches fewer of the groups that hold a result. For queries
that are like the records it found 0.996. So `aildb index` compacts
an index that has more than 16 segments ([index.md](index.md)), and
an index that is searched with `recall` is better compacted before.

**The groups of a segment that is appended** are since 2026-12-09
as many as the index it joins asks for, and such an index of 16
segments gives a search with `recall` 0.837 of the ten nearest of a
query unlike the records where it gave 0.515, with `l2` 0.925 where
it gave 0.855, and no later: 0.91 ms against 1.44 ms at the median.
One segment finds 0.934, so a compaction still gains, and the
segments cost their build more, 5.4 s against 2.2 s, and the file
6 MB of means. An exact search costs what it cost. Of a million
records 16 segments give 0.698 where they gave 0.332, and one
segment 0.910; they take 127.7 s to build where they took 25.8 s.

**The command** adds to a search what a process costs: 49.94 ms at
the median where the library took 20.90 ms for the same index on the
same system, and 323.81 ms when the pages of the file of 390 MB are
not in memory, since the integers of every record are read from the
disk. On Windows a process costs more: 98.07 ms at the median where
the library took 6.47 ms. A program that searches often keeps the
index open, as the server of MCP does. On the machine that is no
virtual one a process costs less: 6.55 ms at the median of 100,000
records where the library took 3.44 ms, and of a million 42.65 ms where
the library took 30.46 ms. A search of a file whose pages are on a
disk of NVMe and not in memory took 46.17 ms at the median where the
warm one took 6.46 ms.

**The threads** make an exact search of the integers faster up to
all sixteen on Windows without WSL 2: 31.14 ms at the median on one,
17.18 ms on two, 12.20 ms on four, 9.51 ms on eight and 7.08 ms on
every one. That every thread was slower than four was of WSL 2 on
that machine and not of the search. On the machine that is no
virtual one it is 24.90 ms on one thread, 15.80 ms on two, 9.53 ms on four,
5.68 ms on eight and 4.27 ms on all twenty, and of a million records
247.31 ms, 129.58 ms, 72.87 ms, 47.08 ms and 31.12 ms.

**A build holds nothing of the records**: 2.7 MiB without groups and
5.5 MiB with them for 100,000 records of 768 dimensions, and a
compaction 5.5 MiB, of memory that is no page of a file. The pages
of the files it writes and maps are the system's to keep or to give
back.

**`l2` and `dot`** cost an exact search what `cosine` does, within
what that system tells apart. A search with `recall` was another
matter for `l2`: for queries unlike every record it found 0.115 of
the ten nearest where `cosine` found 0.934 and `dot` 0.938. The
search with `recall` had been measured with `cosine` alone. With
`l2` the groups differ much in how wide they are spread, and the
mean of a wide one is near many queries while its records are not,
so the groups that are read first are not those of the nearest
records. Since the search adds to the distance of a mean how far
apart the records of its group lie, and reads on in steps, it finds
0.895 of them, for a median of 4.52 ms where it was 0.98 ms and the
exact search takes 32.52 ms; the queries that are like the records
lost nothing. In 16 segments it finds 0.909 where it found 0.395,
but there it is no faster than the exact search: 133.71 ms against
86.61 ms at the median under WSL 2, and on Windows without it 12.37
ms against 12.22 ms at the median and 24.17 ms against 18.30 ms at
the 99th percentile. A segment of few records has groups that
say little, most of them are read, and a search with `recall` scores
more of what it reads than an exact one. An index of `l2` that is
searched with `recall` is compacted first, as one of the other
measures is; a search that must not miss is made without `recall`.
The measures `cosine` and `dot` find what they found.

**The spread as a number of the file**, where it was computed from 2
records of each group at every search, takes a third of a
millisecond off a search by `recall` with `l2` of one segment, 0.98
ms against 1.31 ms at the median, which finds what it found: 0.888
of the ten nearest of a query unlike the records against 0.895, and
every one of a query like them. In 16 segments such a search is now
faster than the exact one, 2.34 ms against 5.26 ms at the median
where it took 4.68 ms against 4.64 ms, and finds 0.855 where it
found 0.909.

**The number of segments** costs an exact search a step from one
segment to several, 20.58 ms to 44.11 ms at the median for four on
that system, and little from there on: 51.55 ms for 16, 56.66 ms for
64 and 60.78 ms for 256. The machine of the first tables had 35.12
ms against 33.70 ms for 16 segments of a million records, so the
step is of that system more than of the segments. Windows without
WSL 2 has no such step: 6.28 ms at the median for one segment and
6.03 ms for four, then 8.81 ms for 16, 12.21 ms for 64 and 16.48 ms
for 256, a cost that grows slowly with their number. A search with
`recall` finds least about 16 segments, 0.515 of the ten nearest of
a query unlike the records, and more again where the segments are so
small that they have few groups or none and are read whole, at the
time of an exact search. A compaction takes what a build with groups
takes, 12.0 s for 100,000 records whatever the number of segments,
and 10.0 s to 10.3 s on Windows. So nothing here asks for another
number than the 16 segments after which `aildb index` compacts
([index.md](index.md)): fewer would compact more often to make an
exact search of 100,000 records 3 ms faster, and more would leave
the search with `recall` where it finds least for longer. The
machine that is no virtual one says the same of the exact search,
3.41 ms at the median for one segment, 3.20 ms for four, 4.04 ms for 16,
5.75 ms for 64 and 6.12 ms for 256, and a compaction takes 3.0 s there.
With the groups that a segment has since 2026-12-09 a search with
`recall` finds 0.844 of the ten nearest of a query unlike the records
in four segments, 0.837 in 16, 0.915 in 64 and 0.990 in 256.

**The records of one language** as an index of their own were not
searched faster than the whole index with the filter under WSL 2:
35.86 ms against 10.25 ms at the median and 62.42 ms against 63.32
ms at the 99th percentile, which that system does not tell apart.
On Windows without it they are, in every one of the six runs: 1.86
ms against 3.44 ms at the median and 3.64 ms against 7.52 ms at the
99th percentile in the first. A filter reads the field of each
record and the integers of those that pass, and no vector of the
others; to keep the records of a language together in a segment
would save the reading of the fields, about 2 ms of a search of
100,000 records there, and is not done. That waits for review with
these figures. On the machine that is no virtual one it is 0.55 ms
against 1.40 ms at the median, and 4.03 ms against 12.80 ms of a million
records.

## What is not measured

A collection of real texts of the size of the target is not
measured by `make bench`; `make eval-text` is of one, a million
passages that this engine embedded, and
[evaluation.md](evaluation.md) has its times. The memory of a build and the cold searches are
asked of Linux and are measured there alone.
