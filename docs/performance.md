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

Every run of this section: 2027-01-01, the revision `b68dc99`, rustc
1.101.0, a 12th Gen Intel Core i7-12700H with 20 threads and 61 GB of
memory, Linux 7.0, the machine doing nothing else, the measure `cosine`
where no other is named, 200 queries. The rows of 16 segments are of
the same records, each segment with integers and groups of its own.
The files were in `/tmp`, which is memory on that machine, but for
those of ten million records, which were on a disk of NVMe: their
seconds of `build` and of `check` are not to be compared with those of
the other sizes, and the rows `cold` of the others are of no disk.

`TMPDIR=build/tmp make bench N=10000000 D=768 CENTRES=4096`:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 201.7 | 31321528024 | 28.64 | exact | 702.27 | 707.58 | all | 1.0000 |
| plain | 201.7 | 31321528024 | 28.64 | exact, language=l3 | 129.23 | 137.29 | all | 1.0000 |
| plain | 201.7 | 31321528024 | 28.64 | exact, path^=dir5/ | 95.18 | 118.19 | all | 1.0000 |
| int8 | 182.0 | 39001528056 | 53.95 | exact | 184.27 | 190.13 | all | 0.0002 |
| int8 | 182.0 | 39001528056 | 53.95 | exact, 1 thread | 723.65 | 827.00 | all | 0.0002 |
| int8 | 182.0 | 39001528056 | 53.95 | exact, 1 thread kept | 714.41 | 732.75 | all | 0.0002 |
| int8 | 182.0 | 39001528056 | 53.95 | exact, 2 threads | 384.64 | 429.00 | all | 0.0002 |
| int8 | 182.0 | 39001528056 | 53.95 | exact, 2 threads kept | 375.23 | 440.98 | all | 0.0002 |
| int8 | 182.0 | 39001528056 | 53.95 | exact, 4 threads | 255.88 | 274.20 | all | 0.0002 |
| int8 | 182.0 | 39001528056 | 53.95 | exact, 4 threads kept | 250.41 | 269.09 | all | 0.0002 |
| int8 | 182.0 | 39001528056 | 53.95 | exact, 8 threads | 194.92 | 228.63 | all | 0.0002 |
| int8 | 182.0 | 39001528056 | 53.95 | exact, 8 threads kept | 191.99 | 233.47 | all | 0.0002 |
| int8, groups | 562.7 | 39010838600 | 49.96 | exact | 179.09 | 185.22 | all | 0.0006 |
| int8, groups | 562.7 | 39010838600 | 49.96 | recall 0.95 | 2.70 | 37.67 | 1.000 near, 0.953 anywhere | 0.0068 |
| int8, groups | 562.7 | 39010838600 | 49.96 | exact, language=l3 | 101.40 | 127.49 | all | 0.0010 |
| int8, groups | 562.7 | 39010838600 | 49.96 | exact, path^=dir5/ | 87.75 | 95.88 | all | 0.0013 |
| int8, groups, 16 segments | 658.2 | 39107919080 | 58.87 | exact | 190.42 | 209.71 | all | 0.0004 |
| int8, groups, 16 segments | 658.2 | 39107919080 | 58.87 | recall 0.95 | 15.59 | 96.59 | 1.000 near, 0.973 anywhere | 0.0017 |
| int8, groups, of language=l3 alone | 38.3 | 4878800088 | 3.97 | exact | 23.36 | 27.17 | all | 0.0007 |

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| build --int8 | 183.3 | 3.2 | | |
| build --int8 -g | 599.0 | 44.1 | | |
| search, exact | | | 249.72 | 622.08 |
| search, exact, cold | | | 3372.42 | 3409.24 |
| compact, 16 segments | 638.2 | 44.6 | | |

`make bench N=1000000 D=768 CENTRES=1024`:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 3.8 | 3130153024 | 0.90 | exact | 84.96 | 87.87 | all | 1.0000 |
| plain | 3.8 | 3130153024 | 0.90 | exact, language=l3 | 15.48 | 16.45 | all | 1.0000 |
| plain | 3.8 | 3130153024 | 0.90 | exact, path^=dir5/ | 10.47 | 11.52 | all | 1.0000 |
| int8 | 10.2 | 3898153056 | 2.96 | exact | 22.25 | 23.63 | all | 0.0010 |
| int8 | 10.2 | 3898153056 | 2.96 | exact, 1 thread | 91.35 | 104.41 | all | 0.0010 |
| int8 | 10.2 | 3898153056 | 2.96 | exact, 1 thread kept | 83.98 | 87.41 | all | 0.0010 |
| int8 | 10.2 | 3898153056 | 2.96 | exact, 2 threads | 50.47 | 59.72 | all | 0.0010 |
| int8 | 10.2 | 3898153056 | 2.96 | exact, 2 threads kept | 44.91 | 49.63 | all | 0.0010 |
| int8 | 10.2 | 3898153056 | 2.96 | exact, 4 threads | 32.52 | 42.36 | all | 0.0010 |
| int8 | 10.2 | 3898153056 | 2.96 | exact, 4 threads kept | 29.37 | 32.51 | all | 0.0010 |
| int8 | 10.2 | 3898153056 | 2.96 | exact, 8 threads | 24.98 | 28.92 | all | 0.0010 |
| int8 | 10.2 | 3898153056 | 2.96 | exact, 8 threads kept | 23.73 | 26.78 | all | 0.0010 |
| int8, groups | 23.1 | 3900913928 | 3.62 | exact | 22.65 | 24.59 | all | 0.0027 |
| int8, groups | 23.1 | 3900913928 | 3.62 | recall 0.95 | 0.98 | 4.40 | 1.000 near, 0.998 anywhere | 0.0242 |
| int8, groups | 23.1 | 3900913928 | 3.62 | exact, language=l3 | 11.25 | 13.09 | all | 0.0049 |
| int8, groups | 23.1 | 3900913928 | 3.62 | exact, path^=dir5/ | 9.12 | 10.69 | all | 0.0063 |
| int8, groups, 16 segments | 49.7 | 3930650848 | 3.70 | exact | 25.67 | 28.56 | all | 0.0018 |
| int8, groups, 16 segments | 49.7 | 3930650848 | 3.70 | recall 0.95 | 3.94 | 14.19 | 1.000 near, 0.984 anywhere | 0.0073 |
| int8, groups, of language=l3 alone | 2.2 | 488378328 | 0.46 | exact | 2.92 | 3.80 | all | 0.0034 |

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| build --int8 | 10.2 | 3.2 | | |
| build --int8 -g | 22.6 | 15.1 | | |
| search, exact | | | 35.00 | 39.77 |
| search, exact, cold | | | 34.80 | 38.17 |
| compact, 16 segments | 22.8 | 14.9 | | |

`make bench`, 100,000 records, the first of three runs:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 0.4 | 312815520 | 0.08 | exact | 7.68 | 8.40 | all | 1.0000 |
| plain | 0.4 | 312815520 | 0.08 | exact, language=l3 | 1.75 | 2.18 | all | 1.0000 |
| plain | 0.4 | 312815520 | 0.08 | exact, path^=dir5/ | 1.33 | 1.52 | all | 1.0000 |
| int8 | 1.0 | 389615552 | 0.29 | exact | 2.23 | 2.65 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.29 | exact, 1 thread | 10.23 | 15.60 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.29 | exact, 1 thread kept | 7.23 | 8.32 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.29 | exact, 2 threads | 6.70 | 8.48 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.29 | exact, 2 threads kept | 4.09 | 4.77 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.29 | exact, 4 threads | 4.29 | 5.08 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.29 | exact, 4 threads kept | 2.75 | 3.49 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.29 | exact, 8 threads | 2.68 | 3.27 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.29 | exact, 8 threads kept | 2.03 | 2.84 | all | 0.0047 |
| int8, groups | 1.6 | 390464928 | 0.34 | exact | 1.96 | 3.02 | all | 0.0124 |
| int8, groups | 1.6 | 390464928 | 0.34 | recall 0.95 | 0.31 | 0.71 | 1.000 near, 1.000 anywhere | 0.0998 |
| int8, groups | 1.6 | 390464928 | 0.34 | exact, language=l3 | 1.20 | 1.80 | all | 0.0223 |
| int8, groups | 1.6 | 390464928 | 0.34 | exact, path^=dir5/ | 1.02 | 1.56 | all | 0.0295 |
| int8, groups, 16 segments | 2.2 | 399582888 | 0.32 | exact | 2.73 | 4.29 | all | 0.0078 |
| int8, groups, 16 segments | 2.2 | 399582888 | 0.32 | recall 0.95 | 0.75 | 1.71 | 1.000 near, 0.987 anywhere | 0.0289 |
| int8, groups, of language=l3 alone | 0.2 | 49049752 | 0.04 | exact | 0.24 | 0.38 | all | 0.0166 |

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| build --int8 | 1.0 | 3.2 | | |
| build --int8 -g | 1.5 | 6.2 | | |
| search, exact | | | 6.04 | 7.88 |
| search, exact, cold | | | 6.79 | 7.54 |
| compact, 16 segments | 1.6 | 6.2 | | |

`make bench N=10000 D=768 CENTRES=64`, the first of three runs:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 0.0 | 31261776 | 0.01 | exact | 0.53 | 0.95 | all | 1.0000 |
| plain | 0.0 | 31261776 | 0.01 | exact, language=l3 | 0.32 | 0.52 | all | 1.0000 |
| plain | 0.0 | 31261776 | 0.01 | exact, path^=dir5/ | 0.28 | 0.41 | all | 1.0000 |
| int8 | 0.1 | 38941808 | 0.03 | exact | 0.46 | 0.93 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 1 thread | 1.79 | 1.98 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 1 thread kept | 0.69 | 0.78 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 2 threads | 1.07 | 1.22 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 2 threads kept | 0.41 | 0.57 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 4 threads | 0.79 | 0.93 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 4 threads kept | 0.31 | 0.69 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 8 threads | 0.87 | 1.00 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 8 threads kept | 0.36 | 0.85 | all | 0.0205 |
| int8, groups | 0.2 | 39195168 | 0.03 | exact | 0.22 | 0.35 | all | 0.0508 |
| int8, groups | 0.2 | 39195168 | 0.03 | recall 0.95 | 0.13 | 0.24 | 1.000 near, 0.999 anywhere | 0.1979 |
| int8, groups | 0.2 | 39195168 | 0.03 | exact, language=l3 | 0.20 | 0.36 | all | 0.0908 |
| int8, groups | 0.2 | 39195168 | 0.03 | exact, path^=dir5/ | 0.21 | 0.30 | all | 0.1048 |
| int8, groups, 16 segments | 0.1 | 40796368 | 0.03 | exact | 0.40 | 0.54 | all | 0.0275 |
| int8, groups, 16 segments | 0.1 | 40796368 | 0.03 | recall 0.95 | 0.28 | 0.53 | 1.000 near, 0.987 anywhere | 0.0577 |
| int8, groups, of language=l3 alone | 0.0 | 4973240 | 0.00 | exact | 0.09 | 0.13 | all | 0.0764 |

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| build --int8 | 0.1 | 3.2 | | |
| build --int8 -g | 0.1 | 4.1 | | |
| search, exact | | | 3.78 | 5.91 |
| search, exact, cold | | | 3.86 | 4.31 |
| compact, 16 segments | 0.2 | 4.3 | | |

The three runs of the last two sizes:

| records | index | search | p50 ms of the runs 1, 2, 3 | p99 ms of the runs 1, 2, 3 |
|---|---|---|---|---|
| 100,000 | plain | exact | 7.68, 7.69, 9.16 | 8.40, 8.39, 9.60 |
| 100,000 | int8 | exact | 2.23, 2.17, 2.57 | 2.65, 2.80, 3.01 |
| 100,000 | int8, groups | exact | 1.96, 1.95, 2.37 | 3.02, 2.88, 3.65 |
| 100,000 | int8, groups | recall 0.95 | 0.31, 0.31, 0.34 | 0.71, 0.68, 0.73 |
| 10,000 | plain | exact | 0.53, 0.57, 0.55 | 0.95, 0.87, 0.93 |
| 10,000 | int8 | exact | 0.46, 0.46, 0.40 | 0.93, 0.87, 0.90 |
| 10,000 | int8, groups | exact | 0.22, 0.23, 0.22 | 0.35, 0.49, 0.36 |
| 10,000 | int8, groups | recall 0.95 | 0.13, 0.14, 0.14 | 0.24, 0.26, 0.25 |

`make bench MEASURE=l2` and `make bench MEASURE=dot`, 100,000 records,
the rows that are of the measure:

| measure | index | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|
| l2 | int8 | exact | 2.63 | 3.35 | all | 0.0082 |
| l2 | int8 | exact, 4 threads | 5.46 | 6.49 | all | 0.0082 |
| l2 | int8 | exact, 4 threads kept | 3.48 | 4.36 | all | 0.0082 |
| l2 | int8, groups | exact | 2.54 | 3.45 | all | 0.0166 |
| l2 | int8, groups | recall 0.95 | 0.69 | 1.45 | 1.000 near, 0.989 anywhere | 0.0611 |
| l2 | int8, groups, 16 segments | exact | 3.28 | 4.39 | all | 0.0088 |
| l2 | int8, groups, 16 segments | recall 0.95 | 1.68 | 2.55 | 1.000 near, 0.999 anywhere | 0.0157 |
| dot | int8 | exact | 2.69 | 3.11 | all | 0.0038 |
| dot | int8 | exact, 4 threads | 4.91 | 5.62 | all | 0.0038 |
| dot | int8 | exact, 4 threads kept | 3.20 | 3.99 | all | 0.0038 |
| dot | int8, groups | exact | 2.35 | 3.22 | all | 0.0100 |
| dot | int8, groups | recall 0.95 | 0.36 | 0.91 | 1.000 near, 0.998 anywhere | 0.0401 |
| dot | int8, groups, 16 segments | exact | 3.18 | 4.50 | all | 0.0058 |
| dot | int8, groups, 16 segments | recall 0.95 | 1.33 | 2.20 | 1.000 near, 1.000 anywhere | 0.0110 |

| measure | by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|---|
| l2 | build --int8 | 0.6 | 2.2 |  |  |
| l2 | build --int8 -g | 1.5 | 6.2 |  |  |
| l2 | search, exact |  |  | 7.20 | 9.18 |
| l2 | search, exact, cold |  |  | 7.52 | 9.16 |
| l2 | compact, 16 segments | 1.6 | 6.2 |  |  |
| dot | build --int8 | 0.6 | 2.2 |  |  |
| dot | build --int8 -g | 1.5 | 6.2 |  |  |
| dot | search, exact |  |  | 6.55 | 8.05 |
| dot | search, exact, cold |  |  | 6.81 | 7.99 |
| dot | compact, 16 segments | 1.6 | 6.2 |  |  |

`make bench SEGMENTS=4`, `SEGMENTS=64` and `SEGMENTS=256`, 100,000
records, with the rows of 16 segments from above; the one segment is
that of the run with 64:

| segments | build s | bytes | exact p50 ms | exact p99 ms | recall 0.95 p50 ms | p99 ms | found | compact s | memory MiB |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 1.6 | 390464928 | 1.97 | 2.75 | 0.29 | 0.68 | 1.000 near, 1.000 anywhere |  |  |
| 4 | 1.9 | 392269384 | 2.04 | 2.46 | 0.38 | 0.92 | 1.000 near, 0.987 anywhere | 1.6 | 6.2 |
| 16 | 2.2 | 399582888 | 2.73 | 4.29 | 0.75 | 1.71 | 1.000 near, 0.987 anywhere | 1.6 | 6.2 |
| 64 | 1.5 | 408291560 | 4.17 | 5.34 | 2.77 | 4.66 | 1.000 near, 0.987 anywhere | 1.6 | 6.2 |
| 256 | 1.2 | 408652320 | 4.34 | 5.55 | 4.19 | 5.33 | 1.000 near, 0.999 anywhere | 1.7 | 6.3 |

`TMPDIR=build/tmp make bench`, 100,000 records with the files on the
disk of NVMe:

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| search, exact |  |  | 5.46 | 6.84 |
| search, exact, cold |  |  | 46.03 | 50.86 |

### The search with `recall` that reads on

A search with `recall` read the groups its table names and no other
until 2026-12-06. Since then it reads on where the
query asks for it
([format.md](format.md#what-a-search-may-leave-out)). The rows below
are of `make bench` before and after that change, both run on
2026-12-06 on one system, which is another than that of the tables
above: the same processor with 16 threads and 15 GB of memory, Linux
6.18 under WSL 2, in a container, rustc 1.100.1, the machine doing
nothing else. Its times are to be compared with each other and not
with those above; the shares that were found are of the records and
the queries alone.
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
ended, and its memory is of a run of its own. The tables of this
subsection and of the next are from before. With an index of 2,000
records of 768 dimensions the median of `search, exact` was 4.45 and 4.35 ms asked and 4.04 and 3.91 ms waited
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
the first tables, which is no virtual one: a 12th Gen Intel Core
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

### The originals compressed

`make originals DIR=DIRECTORY` (`examples/originals.rs`) attaches every
file of a directory to an index of version 1 and to one of version 2,
beside 5,000 records of 768 dimensions whose vectors are generated, and
compacts each. No model is asked, so the writing is that of the files
and the records alone. Run on 2027-01-01 at revision `b68dc99`, on a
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
| `/usr/share/doc` | 6,000 | 95,705,127 | 69,066,581 | 22,902,479 | 16,033,262 |
| PDF files | 12 | 1,029,737 | 1,029,737 | 574,161 | 574,161 |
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
| texts in Portuguese | 46.8 / 57.5 | 12.3 / 12.7 | 0.0 / 0.1 | 0.001 / 0.006 | 0.000 / 0.000 | 1.234 / 1.197 |
| sources and pages of this repository | 48.5 / 68.7 | 12.6 / 14.9 | 1.4 / 3.9 | 0.005 / 0.019 | 0.001 / 0.001 | 1.320 / 1.228 |
| `/usr/share/doc` | 148.1 / 336.6 | 18.1 / 72.9 | 45.1 / 102.3 | 0.002 / 0.012 | 0.001 / 0.080 | 3.315 / 2.713 |
| PDF files | 50.1 / 61.1 | 11.8 / 11.8 | 0.5 / 0.8 | 0.001 / 0.009 | 0.001 / 0.001 | 1.203 / 1.203 |
| photographs of JPEG | 62.6 / 88.1 | 13.0 / 13.4 | 10.2 / 10.1 | 0.886 / 0.888 | 0.001 / 0.002 | 1.210 / 1.210 |
| short sounds | 52.9 / 73.6 | 12.1 / 16.6 | 4.3 / 7.9 | 0.017 / 0.035 | 0.001 / 0.194 | 1.297 / 1.291 |
| a recording, WAV and MP3 | 82.3 / 213.6 | 14.7 / 41.9 | 15.7 / 42.7 | 1.601 / 2.362 | 0.003 / 0.264 | 1.197 / 1.199 |
| pictures and videos of the tests | 48.9 / 59.5 | 11.6 / 12.0 | 0.1 / 0.3 | 0.002 / 0.011 | 0.001 / 0.001 | 1.204 / 1.155 |

- The sources of this repository are stored in a third of their bytes,
  the files of `/usr/share/doc` in a fourth, and in a sixth once equal
  ones are one block. Photographs are stored as they are.
- A search decodes no original, which a test counts
  (`tests/index_compressed.rs`). One of an index as it is, with
  `--stale` or of the file of an index, reads nothing of them but the
  headers of their blocks, as every opening of an index does.
- One of a directory refreshes its index first, and that run looks at
  the block and at the table of frames of every original, which is
  beside the header. In the same run it took 0.654 ms to look at the
  6,000 of `/usr/share/doc` in version 2, and 0.596 in version 1, where
  opening the index took 1.774 and 2.627.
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
  one of the ten nearest: 23.63 ms;
- the search with `recall 0.95` meets it at 4.40 ms, with every one of
  the ten nearest of a query like the records and 0.998 of one unlike
  every record;
- the exact search of a plain index does not: 87.87 ms.

Of ten million records no exact search of them all is within 50 ms,
185.22 ms at the least, and the search with `recall 0.95` is: 37.67 ms,
with every one of the ten nearest of a query like the records and 0.953
of one unlike them.

**The integers of 8 bits** take an exact search of a million records
from 84.96 ms to 22.25 ms at the median, for a file a quarter longer,
and change nothing of its result: a thousandth of the vectors are read
after them.

**The groups** do not make an exact search of a query unlike every
record faster at 768 dimensions, and the median of the two kinds of
queries says so: 22.65 ms against 22.25 ms. The bound that lets a group
be left out is seldom met where every distance is nearly the same. For
a query near a centre it is, and such a search took 0.94 ms at the
median of a million records by `make bench-recall`
([bench-0.5.0.md](../.agents/knowledge/testing/bench-0.5.0.md)). Their
greater gain is
the search that may miss records, twenty-three times faster at a
million and sixty-six times at ten million.

**`recall` is a share measured on the records themselves** when the
index is built, and a search that read the groups of that table
alone found about half of the ten nearest for a query unlike every
record. A search now reads on by what the query itself finds, which
costs a query that is like the records little, 2.98 ms against 2.41
ms at the median of a million, and gives the others most of what
they missed: 0.910 against 0.548 at a million records, 0.934 against
0.624 at a hundred thousand. Their searches are the slow ones of the
99th percentile, 50.30 ms against 25.35 ms. Since 2026-12-31 it reads
wider and in steps, and since 2027-01-01 six groups of a segment at
the least, and it finds 0.998 at a million records and every one at a
hundred thousand. It is still a search that may miss; one that must
not is made without `recall`.

**A filter** makes a search faster by the share of the records it
leaves, less the cost of reading the fields.

**The build with groups** takes 23.1 s for a million records, against
10.2 s without them.

**One thread** scores a million records in 104.41 ms at the 99th
percentile where twenty take 23.63 ms: the search of every record is
what the threads are for, and a machine of few processors does not
meet the target with it.

**Sixteen segments** cost an exact search of a million records little:
28.56 ms against 24.59 ms at the 99th percentile for one segment with
groups. A search with `recall` loses more: it reads groups of each
segment, so it takes 3.94 ms at the median where one segment takes
0.98 ms, and for queries that are unlike every record it finds 0.984
of the ten nearest where one segment gives 0.998. So `aildb index`
compacts an index that has more than 16 segments
([index.md](index.md)), and an index that is searched with `recall` is
better compacted before.

**The groups of a segment that is appended** are since 2026-12-09
as many as the index it joins asks for, and such an index of 16
segments gives a search with `recall` 0.837 of the ten nearest of a
query unlike the records where it gave 0.515, with `l2` 0.925 where
it gave 0.855, and no later: 0.91 ms against 1.44 ms at the median.
One segment found 0.934 then, and the segments cost their build more,
5.4 s against 2.2 s, and the file 6 MB of means. An exact search costs
what it cost. With the search of 2027-01-01 the 16 segments give 0.987
and one segment every one.

**The command** adds to a search what a process costs: 49.94 ms at
the median where the library took 20.90 ms for the same index on the
same system, and 323.81 ms when the pages of the file of 390 MB are
not in memory, since the integers of every record are read from the
disk. On Windows a process costs more: 98.07 ms at the median where
the library took 6.47 ms. A program that searches often keeps the
index open, as the server of MCP does. On the machine of the first
tables a process costs less: 6.04 ms at the median of 100,000 records
where the library took 1.96 ms, and of a million 35.00 ms where the
library took 22.65 ms. A search of a file whose pages are on a disk of
NVMe and not in memory took 46.03 ms at the median where the warm one
took 5.46 ms, and of ten million records 3372.42 ms and 249.72 ms.

**The threads** make an exact search of the integers faster up to
all sixteen on Windows without WSL 2: 31.14 ms at the median on one,
17.18 ms on two, 12.20 ms on four, 9.51 ms on eight and 7.08 ms on
every one. That every thread was slower than four was of WSL 2 on
that machine and not of the search. On the machine of the
first tables it is 10.23 ms on one thread, 6.70 ms on two, 4.29 ms on
four, 2.68 ms on eight and 2.23 ms on all twenty, and of a million
records 91.35 ms, 50.47 ms, 32.52 ms, 24.98 ms and 22.25 ms.

**A build holds nothing of the records**: 3.2 MiB without groups and
6.2 MiB with them for 100,000 records of 768 dimensions, and a
compaction 6.2 MiB, of memory that is no page of a file. For ten
million the means of the groups make it 44.1 MiB. The pages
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
found 0.909. With the search of 2027-01-01 it finds 0.989 in one
segment, 0.69 ms against 2.54 ms of the exact one, and 0.999 in 16,
1.68 ms against 3.28 ms.

**The number of segments** costs an exact search a step from one
segment to several, 20.58 ms to 44.11 ms at the median for four on
that system, and little from there on: 51.55 ms for 16, 56.66 ms for
64 and 60.78 ms for 256. The machine of the first tables has 28.56
ms against 24.59 ms for 16 segments of a million records, so the
step is of that system more than of the segments. Windows without
WSL 2 has no such step: 6.28 ms at the median for one segment and
6.03 ms for four, then 8.81 ms for 16, 12.21 ms for 64 and 16.48 ms
for 256, a cost that grows slowly with their number. A search with
`recall` found least about 16 segments there, 0.515 of the ten nearest
of a query unlike the records, and more again where the segments are so
small that they have few groups or none and are read whole, at the
time of an exact search. A compaction takes what a build with groups
takes, 12.0 s for 100,000 records whatever the number of segments,
and 10.0 s to 10.3 s on Windows. So nothing here asks for another
number than the 16 segments after which `aildb index` compacts
([index.md](index.md)): fewer would compact more often to make an
exact search of 100,000 records 3 ms faster, and more would leave
the search with `recall` where it finds least for longer. On the
machine of the first tables an exact search takes 1.97 ms at the median
for one segment, 2.04 ms for four, 2.73 ms for 16, 4.17 ms for 64 and
4.34 ms for 256, and a compaction 1.6 s. A search with `recall` finds
0.987 of the ten nearest of a query unlike the records in four, in 16
and in 64 segments there, and 0.999 in 256.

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
these figures. On the machine of the first tables it is 0.24 ms
against 1.20 ms at the median, and 2.92 ms against 11.25 ms of a million
records.

## What is not measured

A collection of real texts of the size of the target is not
measured by `make bench`; `make eval-text` is of one, a million
passages that this engine embedded, and
[evaluation.md](evaluation.md) has its times. The memory of a build and the cold searches are
asked of Linux and are measured there alone.
