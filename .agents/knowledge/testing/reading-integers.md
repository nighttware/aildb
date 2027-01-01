---
title: What reading the integers takes
last-verified: 2026-12-31
sources: src/search/int8.rs, src/search/score.rs, tests/search_sums.rs, benches/recall.rs
status: current
---

# What reading the integers takes

Reading the integers was four fifths of a search at ten million records
([recall-width.md](recall-width.md)). It was not the memory: a thread
that reads the integers of a million records and does nothing with them
takes 27.89 ms, one that multiplies them took 206.80 ms, and twenty
took 28.15 ms where reading takes 18.01. The loop was compiled badly.

The figures are of 2026-12-31, on a 12th Gen Intel Core i7-12700H with
20 threads and 61 GB of memory, Linux 7.0, rustc 1.99.0.

## The decisions

- **The loop over whole runs of 16 elements is a function of its own**
  (2026-12-31), never put into its caller, that gives back the sixteen
  partial sums. Where the compiler sees the loop with what adds the
  sums together, it takes the four registers of sums apart and puts
  them together at each turn, as the instructions of the executable
  show. It is so with the instructions that every x86-64 has, and the
  scores are the same to the bit (`tests/search_sums.rs`).
- **AVX2 where the processor has it, chosen as the program runs**
  (2026-12-31). The four loops are compiled for AVX2 and for what every
  x86-64 has, and the first call of each chooses. The scores are the
  same to the bit, and so are the files that `build` writes. The crate
  `multiversion` does it, since a call that may only be made on some
  processors is `unsafe`, which no source has for that. On ARM there is
  one version, since what it needs is in every processor of 64 bits.
- Not FMA, which rounds once where two instructions round twice: a
  score would depend on the processor. Not AVX-512 and not the products
  of integers of AVX-VNNI: with every thread the memory is the limit.
- Tried and rejected: the elements after the last whole run in sums of
  their own, which changed nothing in the engine, and the sums added in
  pairs in the loop of the integers, which took 293.50 ms.
- **What was thought and is not so**: that the pages of the mapped file
  cost something. The same integers copied into memory of the process
  are read in the same time, 17.98 ms and 18.01.

## Before and after

`make bench-recall`, one segment, 768 dimensions, the seeds 0 and 1,
the versions in turns and in the other order for the second seed, in
`build/bench-recall-runs/integers`. Before is `39ee1e6`. What is found
and the records read are the same in all. The p50 in ms, of 200 queries
of each class at a million records and 100 at ten million:

| records | threads | search | queries | before | loops apart | with AVX2 |
|---|---|---|---|---|---|---|
| 1,000,000 | 20 | recall 0.95 | near | 0.97 | 0.59 | 0.51 |
| 1,000,000 | 20 | recall 0.95 | anywhere | 2.46 | 1.37 | 1.26 |
| 1,000,000 | 20 | recall 0.99 | anywhere | 3.76 | 2.12 | 2.02 |
| 1,000,000 | 20 | exact | anywhere | 30.99 | 20.01 | 19.62 |
| 1,000,000 | 4 | recall 0.95 | anywhere | 3.68 | 1.87 | 1.16 |
| 1,000,000 | 4 | exact | anywhere | 64.30 | 36.52 | 23.87 |
| 1,000,000 | 1 | recall 0.95 | anywhere | 7.26 | 3.15 | 2.99 |
| 1,000,000 | 1 | exact | anywhere | 224.42 | 115.96 | 69.91 |
| 10,000,000 | 20 | recall 0.95 | near | 2.72 | 1.94 | 1.44 |
| 10,000,000 | 20 | recall 0.95 | anywhere | 13.05 | 7.82 | 7.69 |
| 10,000,000 | 20 | recall 0.99 | anywhere | 29.13 | 19.23 | 18.30 |
| 10,000,000 | 20 | exact | anywhere | 301.94 | 180.95 | 180.19 |

With 1 and 4 threads there are 60 queries of each class. The p99 of a
recall of 0.95 at ten million, anywhere, went from 55.18 ms to 35.58, and to 35.73
with AVX2, which gives the more the fewer the threads.

The exact search at ten million now reads about 42 GB of integers a
second, and reading alone reads about 43: with every thread the memory
is what is left.

## A processor without AVX2

The executable was run on a Nehalem of 2008 that `qemu-x86_64` 10.2.1
simulates, with 3,000 records of 100 dimensions. For `cosine`, `dot`
and `l2` the file that `build --int8 -g` writes there is the one it
writes here, byte for byte, and the exact search and that with
`-r 0.95` print the same lines. How long it takes there was not
measured: a simulated processor says nothing of it. The column of the
loops apart is what this processor does without AVX2.

## `build` with the same loops

The groups are made with the same distance of vectors. `aildb build
--int8 -g` of the million passages of 768 dimensions of
[recall-width.md](recall-width.md), the two in turns: 72.04 and 58.47 s
before (`39ee1e6`), 32.77 and 24.15 s after with AVX2 (`12800cf`). The
two files are the same, byte for byte.

## Less memory than the index

The index of ten million records in one segment, 39 GB of which 7.7 are
integers, searched under `MemoryMax` of systemd, its file put out of
memory before each. The 200 queries of a recall of 0.95 and then 8 of
the exact search, both the second time they are searched, 2026-12-31, in
`build/bench-recall-runs/memory`; `anywhere`:

| memory | recall 0.95, p50 ms | p99 ms | read from the disk for a query | exact, p50 ms | read from the disk for a query |
|---|---|---|---|---|---|
| 4 GB | 52.07 | 203.17 | 94.7 MB | 2803.06 | 6371.3 MB |
| 8 GB | 23.96 | 79.56 | 18.6 MB | 185.78 | 12.4 MB |
| 16 GB | 6.33 | 35.27 | 0 | 181.10 | 0 |
| 32 GB | 6.27 | 35.40 | 0 | 181.30 | 0 |
| no limit | 7.17 | 42.78 | 0 | 220.19 | 0 |

- The process has 59 MB of its own at the most; the rest is the file,
  which the system takes out of memory and reads again.
- The queries together touched 13 GB of the 39. What an exact search
  needs in memory is the integers: with less, it reads nearly all of
  them from the disk each time.
- The first search of a group reads it from the disk: 100 queries on a
  file that is not in memory took 17.30 ms at the median near the
  records and 54.45 anywhere, with 16 GB.
