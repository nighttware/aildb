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

| records | threads | search | queries | before | after |
|---|---|---|---|---|---|
| 1,000,000 | 20 | recall 0.95 | near | 0.97 | 0.59 |
| 1,000,000 | 20 | recall 0.95 | anywhere | 2.46 | 1.37 |
| 1,000,000 | 20 | recall 0.99 | anywhere | 3.76 | 2.12 |
| 1,000,000 | 20 | exact | anywhere | 30.99 | 20.01 |
| 1,000,000 | 4 | recall 0.95 | anywhere | 3.68 | 1.87 |
| 1,000,000 | 4 | exact | anywhere | 64.30 | 36.52 |
| 1,000,000 | 1 | recall 0.95 | anywhere | 7.26 | 3.15 |
| 1,000,000 | 1 | exact | anywhere | 224.42 | 115.96 |
| 10,000,000 | 20 | recall 0.95 | near | 2.72 | 1.94 |
| 10,000,000 | 20 | recall 0.95 | anywhere | 13.05 | 7.82 |
| 10,000,000 | 20 | recall 0.99 | anywhere | 29.13 | 19.23 |
| 10,000,000 | 20 | exact | anywhere | 301.94 | 180.95 |

With 1 and 4 threads there are 60 queries of each class. The p99 of a
recall of 0.95 at ten million, anywhere, went from 55.18 ms to 35.58.

The exact search at ten million now reads about 42 GB of integers a
second, and reading alone reads about 43: with every thread the memory
is what is left.
