---
title: What a search by recall misses
last-verified: 2026-12-31
sources: benches/recall.rs, src/search/mod.rs, tests/search_groups.rs, docs/format.md
status: current
---

# What a search by recall misses

A search with `--recall` reads the groups of the table of a segment
and then those that the share it measured says may hold a record
(`docs/format.md`). For a query unlike every record it stopped too
early. In an index of one segment with `cosine` or `dot` that share is
now taken wider, the more the more is asked for: 1.1 times for 0.95,
1.25 times for 0.99. It waits for review.

The figures are of 2026-12-30 and 2026-12-31, on a 12th Gen Intel Core
i7-12700H with 20 threads and 61 GB of memory, Linux 7.0, rustc 1.99.0,
the engine of `5b66f97` before and the same with the width after.

## The decisions

- **A bench of its own** (`make bench-recall`, 2026-12-30). It keeps
  its indexes in `build/bench-recall`, searches the same queries in a
  row with no exact search between them, and says which groups held
  what was missed. It also computes, from the groups, what another
  width would find; the run ends if its own rule does not read as many
  records as the engine did for each query.
- **The share is widened, and the table is not made to take more**
  (2026-12-30). Half of the records missed at a million needed a share
  1.09 to 1.11 times as great. Twice the groups of the table gained
  less: with 100,000 records 0.944 were found with 1,658 records read,
  where a width of 1.1 found 0.963 with 1,825.
- **The width follows what is asked for** (2026-12-31). The table is
  measured with records as queries, so it took one group for 0.90 and
  for 0.95 at a million, and `--recall` changed little. Rejected: 1.25
  for every share, which made a search of word vectors with 0.95 take
  2.07 ms where it took 1.40 ms, for 0.994 found where 0.981 were.
- **Several segments are read as before** (2026-12-30). In 16 segments
  a width of 1.25 would read about 29,000 records for a query like the
  records, which reads 2,100 and finds all, and would still find less
  than 0.95 for the others. A compaction gives back what they lose:
  0.698 in 16 segments, 0.866 after `compact`, before the width.
- **`l2` is as it was**: its rule is another and was not measured.

## A million records, 768 dimensions

`make bench-recall N=1000000 CENTRES=1024 QUERIES=300`, `RECALLS=0.95,0.99`,
one segment, the seeds 0, 1 and 2 together, from the lines of each query:

| recall | queries | | p50 ms | p99 ms | found | records read |
|---|---|---|---|---|---|---|
| 0.95 | near | before | 0.96 | 1.88 | 1.0000 | 1350 |
| 0.95 | near | after | 1.04 | 1.91 | 1.0000 | 1350 |
| 0.95 | anywhere | before | 2.13 | 4.72 | 0.9013 | 14981 |
| 0.95 | anywhere | after | 2.55 | 6.26 | 0.9489 | 26696 |
| 0.99 | near | before | 1.30 | 2.06 | 1.0000 | 2236 |
| 0.99 | near | after | 1.40 | 2.30 | 1.0000 | 2236 |
| 0.99 | anywhere | before | 2.15 | 4.27 | 0.9242 | 17569 |
| 0.99 | anywhere | after | 3.34 | 8.23 | 0.9916 | 64825 |

## Word vectors, 998,995 records, 300 dimensions

`eval_large search` of `make eval-large`, 999 queries, one index, each
engine run twice, the first run of each:

| recall | | p50 ms | p99 ms | found | read |
|---|---|---|---|---|---|
| 0.95 | before | 1.39 | 12.24 | 0.9806 | 0.1007 |
| 0.95 | after | 1.56 | 13.17 | 0.9876 | 0.1451 |
| 0.99 | before | 4.23 | 13.10 | 0.9965 | 0.3060 |
| 0.99 | after | 4.51 | 14.08 | 0.9990 | 0.4138 |

The exact search takes 13.51 ms and 15.01 ms: a hard query reads much
of the index, before and after.

## Ten million records, 768 dimensions

`N=10000000 CENTRES=4096 QUERIES=200 SEGMENTS=1`, the seed 0, one run
each:

| recall | queries | | p50 ms | p99 ms | found | records read |
|---|---|---|---|---|---|---|
| 0.95 | near | before | 3.48 | 4.57 | 1.0000 | 4169 |
| 0.95 | near | after | 3.60 | 5.06 | 1.0000 | 4169 |
| 0.95 | anywhere | before | 5.26 | 40.12 | 0.7940 | 100092 |
| 0.95 | anywhere | after | 7.17 | 66.58 | 0.8490 | 211741 |
| 0.99 | near | before | 3.48 | 4.63 | 1.0000 | 4169 |
| 0.99 | near | after | 3.95 | 5.49 | 1.0000 | 4169 |
| 0.99 | anywhere | before | 5.08 | 37.06 | 0.7940 | 100092 |
| 0.99 | anywhere | after | 13.43 | 107.43 | 0.9350 | 540256 |

**The width does not reach the share that is asked for at ten million**
for a query unlike every record. Half of what was missed needed a share
1.14 times as great and a tenth more than 1.41 times: the width that is
enough grows with the index, and a number in the source does not. A
width measured by `build` for each index, with queries unlike its
records, was not tried.

## What was not measured

Passages of text with the width, more than one seed at ten million, and
`dot` but for the records that a test counts.
