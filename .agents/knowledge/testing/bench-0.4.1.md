---
title: The bench at 0.4.1
last-verified: 2026-12-30
sources: benches/search.rs, docs/performance.md
status: current
---

# The bench at 0.4.1

Every figure here was printed by `make bench` on 2026-12-30 at the
revision `a272ac3` (0.4.1), rustc 1.99.0, a 12th Gen Intel Core
i7-12700H with 20 threads and 61 GB of memory, Linux 7.0, the measure
`cosine`, 200 queries. The pages of the site have the figures of the
first run of each size. What a row is, `docs/performance.md` says.

- **The engine is that of the installed 0.4.1.** That executable is of
  the revision `2b05e97`, whose `src/`, `benches/`, `build.rs`,
  `Cargo.toml` and `Cargo.lock` are those of `a272ac3`. The bench
  times the library, so its own executable was compiled.
- **The search with `recall 0.95` is slower than the first tables of
  `docs/performance.md` and finds more.** Those are of `f68a310`,
  whose search read the groups of its table alone. At a million
  records it took 1.16 ms at the median and found 0.970 near and
  0.548 anywhere; it takes 1.72 ms and finds 1.000 and 0.910. The
  exact search with groups takes what it took, 29.82 ms against
  29.81 ms.
- **Ten million records are the most that was run** (2026-12-30). An
  exact search takes ten times that of a million, 286.68 ms against
  29.82 ms, and one with `recall 0.95` three times, 4.87 ms against
  1.72 ms. For queries unlike every record it finds 0.794, less than
  the 0.910 of a million, and in 16 segments 0.504. The 4096 centres
  follow the 64, 256 and 1024 of the smaller runs; chosen by the
  agent, to be reviewed.
- **The seconds of `build` and of `check` at ten million are not to be
  compared with those of the other sizes.** The files of those were in
  `/tmp`, which is memory on this machine; those of ten million were
  on a disk of NVMe, by `TMPDIR=build/tmp`. The searches of all are
  warm. Its row `cold` is of the disk, and those of the others of no
  disk.
- **The bench needs about 22 GB of disk for each million records of
  768 dimensions.** A run at 100,000 took 2107 MiB at its most, and
  the one at ten million left 15 GB of the 232 GB that were free.
- **A thousand million records were not run.** By the size of a
  million the index is 3.9 TB and the files of the bench about 22 TB;
  the machine has two disks of 931 GB. No figure is estimated for it.

## 10,000,000 records

`TMPDIR=build/tmp make bench N=10000000 D=768 CENTRES=4096`, one run:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 204.8 | 31321528024 | 33.77 | exact | 698.17 | 883.10 | all | 1.0000 |
| plain | 204.8 | 31321528024 | 33.77 | exact, language=l3 | 146.76 | 154.94 | all | 1.0000 |
| plain | 204.8 | 31321528024 | 33.77 | exact, path^=dir5/ | 102.20 | 108.48 | all | 1.0000 |
| int8 | 201.9 | 39001528056 | 62.15 | exact | 295.66 | 302.62 | all | 0.0002 |
| int8 | 201.9 | 39001528056 | 62.15 | exact, 1 thread | 2315.18 | 2432.94 | all | 0.0002 |
| int8 | 201.9 | 39001528056 | 62.15 | exact, 2 threads | 1196.53 | 1253.67 | all | 0.0002 |
| int8 | 201.9 | 39001528056 | 62.15 | exact, 4 threads | 693.09 | 733.85 | all | 0.0002 |
| int8 | 201.9 | 39001528056 | 62.15 | exact, 8 threads | 443.60 | 535.38 | all | 0.0002 |
| int8, groups | 1229.6 | 39010838600 | 54.22 | exact | 286.68 | 306.86 | all | 0.0006 |
| int8, groups | 1229.6 | 39010838600 | 54.22 | recall 0.95 | 4.87 | 17.73 | 1.000 near, 0.794 anywhere | 0.0365 |
| int8, groups | 1229.6 | 39010838600 | 54.22 | exact, language=l3 | 113.95 | 127.19 | all | 0.0010 |
| int8, groups | 1229.6 | 39010838600 | 54.22 | exact, path^=dir5/ | 96.36 | 108.09 | all | 0.0013 |
| int8, groups, 16 segments | 1653.6 | 39107919080 | 55.80 | exact | 302.61 | 331.44 | all | 0.0004 |
| int8, groups, 16 segments | 1653.6 | 39107919080 | 55.80 | recall 0.95 | 8.62 | 35.51 | 0.999 near, 0.504 anywhere | 0.0259 |
| int8, groups, of language=l3 alone | 64.0 | 4878800088 | 5.97 | exact | 38.36 | 41.33 | all | 0.0007 |

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| build --int8 | 149.3 | 2.2 | | |
| build --int8 -g | 1147.4 | 44.1 | | |
| search, exact | | | 339.14 | 799.03 |
| search, exact, cold | | | 3425.75 | 3469.22 |
| compact, 16 segments | 1098.4 | 45.7 | | |

## 1,000,000 records

`make bench N=1000000 D=768 CENTRES=1024`, one run:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 3.6 | 3130153024 | 0.76 | exact | 70.30 | 72.69 | all | 1.0000 |
| plain | 3.6 | 3130153024 | 0.76 | exact, language=l3 | 15.05 | 15.88 | all | 1.0000 |
| plain | 3.6 | 3130153024 | 0.76 | exact, path^=dir5/ | 10.27 | 11.06 | all | 1.0000 |
| int8 | 10.2 | 3898153056 | 2.90 | exact | 30.36 | 32.63 | all | 0.0010 |
| int8 | 10.2 | 3898153056 | 2.90 | exact, 1 thread | 237.07 | 251.18 | all | 0.0010 |
| int8 | 10.2 | 3898153056 | 2.90 | exact, 2 threads | 124.25 | 135.59 | all | 0.0010 |
| int8 | 10.2 | 3898153056 | 2.90 | exact, 4 threads | 71.61 | 80.88 | all | 0.0010 |
| int8 | 10.2 | 3898153056 | 2.90 | exact, 8 threads | 43.86 | 52.38 | all | 0.0010 |
| int8, groups | 45.8 | 3900913928 | 3.44 | exact | 29.82 | 33.20 | all | 0.0027 |
| int8, groups | 45.8 | 3900913928 | 3.44 | recall 0.95 | 1.72 | 4.94 | 1.000 near, 0.910 anywhere | 0.0965 |
| int8, groups | 45.8 | 3900913928 | 3.44 | exact, language=l3 | 12.02 | 13.81 | all | 0.0049 |
| int8, groups | 45.8 | 3900913928 | 3.44 | exact, path^=dir5/ | 9.72 | 11.18 | all | 0.0063 |
| int8, groups, 16 segments | 126.7 | 3930650848 | 3.42 | exact | 33.43 | 37.59 | all | 0.0018 |
| int8, groups, 16 segments | 126.7 | 3930650848 | 3.42 | recall 0.95 | 3.35 | 7.01 | 1.000 near, 0.698 anywhere | 0.0453 |
| int8, groups, of language=l3 alone | 3.9 | 488378328 | 0.44 | exact | 4.03 | 5.16 | all | 0.0034 |

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| build --int8 | 10.3 | 3.1 | | |
| build --int8 -g | 46.3 | 15.0 | | |
| search, exact | | | 40.61 | 46.81 |
| search, exact, cold | | | 41.40 | 44.46 |
| compact, 16 segments | 46.7 | 14.8 | | |

## 100,000 records

`make bench N=100000 D=768`, the first of three runs:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 0.4 | 312815520 | 0.08 | exact | 7.75 | 8.12 | all | 1.0000 |
| plain | 0.4 | 312815520 | 0.08 | exact, language=l3 | 2.00 | 2.28 | all | 1.0000 |
| plain | 0.4 | 312815520 | 0.08 | exact, path^=dir5/ | 1.40 | 1.55 | all | 1.0000 |
| int8 | 1.0 | 389615552 | 0.30 | exact | 4.27 | 4.58 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.30 | exact, 1 thread | 24.37 | 31.60 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.30 | exact, 2 threads | 15.57 | 18.67 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.30 | exact, 4 threads | 9.73 | 11.20 | all | 0.0047 |
| int8 | 1.0 | 389615552 | 0.30 | exact, 8 threads | 5.66 | 6.82 | all | 0.0047 |
| int8, groups | 2.9 | 390464928 | 0.34 | exact | 3.39 | 4.91 | all | 0.0124 |
| int8, groups | 2.9 | 390464928 | 0.34 | recall 0.95 | 0.49 | 1.29 | 1.000 near, 0.934 anywhere | 0.2820 |
| int8, groups | 2.9 | 390464928 | 0.34 | exact, language=l3 | 1.44 | 2.29 | all | 0.0223 |
| int8, groups | 2.9 | 390464928 | 0.34 | exact, path^=dir5/ | 1.23 | 1.99 | all | 0.0295 |
| int8, groups, 16 segments | 5.4 | 399582888 | 0.35 | exact | 3.86 | 5.45 | all | 0.0078 |
| int8, groups, 16 segments | 5.4 | 399582888 | 0.35 | recall 0.95 | 0.92 | 1.98 | 1.000 near, 0.837 anywhere | 0.0914 |
| int8, groups, of language=l3 alone | 0.3 | 49049752 | 0.04 | exact | 0.56 | 0.74 | all | 0.0166 |

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| build --int8 | 1.1 | 3.1 | | |
| build --int8 -g | 3.0 | 6.2 | | |
| search, exact | | | 7.53 | 10.71 |
| search, exact, cold | | | 7.86 | 10.68 |
| compact, 16 segments | 3.1 | 6.1 | | |

## 10,000 records

`make bench N=10000 D=768 CENTRES=64`, the first of three runs:

| index | build s | bytes | check s | search | p50 ms | p99 ms | found | scored |
|---|---|---|---|---|---|---|---|---|
| plain | 0.0 | 31261776 | 0.01 | exact | 1.21 | 1.39 | all | 1.0000 |
| plain | 0.0 | 31261776 | 0.01 | exact, language=l3 | 0.43 | 0.62 | all | 1.0000 |
| plain | 0.0 | 31261776 | 0.01 | exact, path^=dir5/ | 0.33 | 0.42 | all | 1.0000 |
| int8 | 0.1 | 38941808 | 0.03 | exact | 1.45 | 2.33 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 1 thread | 3.55 | 4.46 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 2 threads | 2.61 | 2.88 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 4 threads | 1.90 | 2.14 | all | 0.0205 |
| int8 | 0.1 | 38941808 | 0.03 | exact, 8 threads | 1.96 | 2.11 | all | 0.0205 |
| int8, groups | 0.3 | 39195168 | 0.03 | exact | 0.52 | 1.05 | all | 0.0508 |
| int8, groups | 0.3 | 39195168 | 0.03 | recall 0.95 | 0.18 | 0.43 | 1.000 near, 0.972 anywhere | 0.3724 |
| int8, groups | 0.3 | 39195168 | 0.03 | exact, language=l3 | 0.24 | 0.37 | all | 0.0908 |
| int8, groups | 0.3 | 39195168 | 0.03 | exact, path^=dir5/ | 0.23 | 0.31 | all | 0.1048 |
| int8, groups, 16 segments | 0.2 | 40796368 | 0.03 | exact | 0.57 | 0.74 | all | 0.0275 |
| int8, groups, 16 segments | 0.2 | 40796368 | 0.03 | recall 0.95 | 0.27 | 0.58 | 1.000 near, 0.865 anywhere | 0.1133 |
| int8, groups, of language=l3 alone | 0.0 | 4973240 | 0.00 | exact | 0.15 | 0.21 | all | 0.0764 |

| by the command | s | memory MiB | p50 ms | p99 ms |
|---|---|---|---|---|
| build --int8 | 0.1 | 3.1 | | |
| build --int8 -g | 0.3 | 4.0 | | |
| search, exact | | | 4.38 | 4.49 |
| search, exact, cold | | | 4.36 | 6.45 |
| compact, 16 segments | 0.3 | 4.3 | | |

## Run to run

| records | index | search | p50 ms of the runs 1, 2, 3 | p99 ms of the runs 1, 2, 3 |
|---|---|---|---|---|
| 100,000 | plain | exact | 7.75, 7.79, 7.75 | 8.12, 8.85, 8.32 |
| 100,000 | int8 | exact | 4.27, 4.29, 4.28 | 4.58, 4.85, 4.69 |
| 100,000 | int8, groups | exact | 3.39, 3.34, 3.43 | 4.91, 4.34, 4.56 |
| 100,000 | int8, groups | recall 0.95 | 0.49, 0.50, 0.50 | 1.29, 1.50, 1.42 |
| 10,000 | plain | exact | 1.21, 1.27, 1.26 | 1.39, 1.50, 1.59 |
| 10,000 | int8 | exact | 1.45, 1.36, 1.39 | 2.33, 2.13, 2.15 |
| 10,000 | int8, groups | exact | 0.52, 0.55, 0.53 | 1.05, 0.93, 1.24 |
| 10,000 | int8, groups | recall 0.95 | 0.18, 0.19, 0.19 | 0.43, 0.46, 0.41 |
