---
title: What a search by recall misses
last-verified: 2027-01-01
sources: benches/recall.rs, src/search/mod.rs, tests/search_groups.rs, docs/format.md
status: current
---

# What a search by recall misses

A search with `--recall` reads the groups of the table of a segment
and then those that the share it measured says may hold a record
(`docs/format.md`). For a query unlike every record it stopped too
early. That share is now taken wider, the more the more is asked for:
1.1 times for 0.95, 1.25 times for 0.99. The groups are then read in
steps, the most promising first, chosen again before each step, until
none may hold a record or, below 0.99, a step has found nothing. A step
has more groups where the index has more of them for its records. The
share is never taken less than what chance alone gives, and six groups
of a segment are read before it is measured ("A least share"). The
sections below are in the order in which it came to this; the last ones
say what the rule is now. It waits for review.

The figures are of 2026-12-30 and 2026-12-31, on a 12th Gen Intel Core
i7-12700H with 20 threads and 61 GB of memory, Linux 7.0, rustc 1.99.0,
the engine of `5b66f97` before and the same with the width after
(`6066092`); "in rounds" is `623beae`, "in steps" what followed it.

## The decisions

- **A bench of its own** (`make bench-recall`, 2026-12-30). It keeps
  its indexes in `build/bench-recall`, searches the same queries in a
  row with no exact search between them, and says which groups held
  what was missed. It also computes, from the groups, what another
  width would find; the run ends if, for a query and a share, its own
  rule does not read the groups that the engine read, which
  `search::search_traced` tells, and find what the engine found. Until
  2026-12-31 it compared the number of records alone, for the first
  share alone, and two sets of groups can have as many records.
- **Each run of it has a directory** (2026-12-31), in
  `build/bench-recall-runs`, with what was run, on which index and by
  which executable, and a file that is not whole ends in `.part`.
  The results were beside the index before, where a run with another
  seed wrote over them.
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
- **Several segments were read as before, and are not any more**
  (2026-12-30, changed 2026-12-31). A width of 1.25 in one round would
  read about 29,000 records in 16 segments, by the rule computed, for
  a query like the records, and still find less than 0.95 for the
  others. In steps it finds 0.9784 for them, and a query like the
  records, which finds all either way, reads 21,284 for 0.99 and 2,266
  for 0.95.
- **Steps in place of rounds** (2026-12-31). A round read every group
  that might hold a record at once. The first 64, then 128 and so on,
  the most promising first, find as much and read less, since what the
  first find leaves out others, and two steps that find nothing are
  taken for the end. Chosen on queries of the seed 3 and on every
  fourth word: a first step of 32 found less in 16 segments (0.950
  against 0.975 for the width 1.25), one quiet step in place of two
  found much less (0.898), and widths of 1.5 and 2 read 58,764 and
  63,497 records for a query like the records. A step of which no
  record passes the filters says nothing and is not counted.
- **The groups are chosen again after each round** (2026-12-31). The
  width that is enough grows with the index, and the share measured in
  the first groups does not. Taken again from all that was read, with
  the same width, it does: a query like the records chooses nothing
  the second time and reads what it read. It is no cheaper way to a
  share: for as much found it reads about what a greater width reads
  in one round.
- **`build` does not measure the width** (2026-12-31). Tried in a
  prototype, with queries that a build can make from the records, the
  width being the least with which they find what is asked for.
  Rejected, since none of them stood for the queries of both
  collections. For 0.95 at ten million records the queries of the
  bench unlike the records needed 1.30: sums of 64 records about their
  mean asked for 2.05, which reads 4,504,949 records, and random
  directions for 1.40, but those are what the bench itself asks with.
  With the word vectors random directions asked for 1.25 where the
  words needed none, 216,140 records read against 129,405. Records,
  as they are or with noise, asked for 1.00 for 0.95 in every index
  they were tried in, of 100,000 and of a million records.
- **`l2` was left as it was, and has the same rule since 2026-12-31**
  (below, "`l2` in the same steps").
- **One step that finds nothing ends the search, and a step is as large
  as the groups are small** (2026-12-31, "Steps as large as the groups
  are small"). It was two steps of a fixed number of groups.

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

**The width alone does not reach the share that is asked for at ten
million** for a query unlike every record. Half of what was missed needed a share
1.14 times as great and a tenth more than 1.41 times: the width that is
enough grows with the index, and a number in the source does not.

## In rounds

The same searches with the width in one round and in rounds, one run
after the other, always in that order, from the lines of each query.
A million records, the seeds 0, 1 and 2, 450 queries of each class:

| recall | queries | | p50 ms | p99 ms | found | records read |
|---|---|---|---|---|---|---|
| 0.95 | near | one round | 1.13 | 1.99 | 1.0000 | 1350 |
| 0.95 | near | in rounds | 1.17 | 2.10 | 1.0000 | 1350 |
| 0.95 | anywhere | one round | 2.65 | 6.17 | 0.9489 | 26696 |
| 0.95 | anywhere | in rounds | 3.25 | 8.81 | 0.9667 | 41570 |
| 0.99 | near | one round | 1.48 | 2.28 | 1.0000 | 2236 |
| 0.99 | near | in rounds | 1.54 | 2.30 | 1.0000 | 2236 |
| 0.99 | anywhere | one round | 3.50 | 8.84 | 0.9916 | 64825 |
| 0.99 | anywhere | in rounds | 4.51 | 10.90 | 0.9938 | 91541 |

Ten million records, the seeds 0 and 1, 200 queries of each class:

| recall | queries | | p50 ms | p99 ms | found | records read |
|---|---|---|---|---|---|---|
| 0.95 | near | one round | 3.81 | 6.15 | 1.0000 | 4210 |
| 0.95 | near | in rounds | 4.11 | 6.05 | 1.0000 | 4210 |
| 0.95 | anywhere | one round | 6.96 | 49.91 | 0.8535 | 206770 |
| 0.95 | anywhere | in rounds | 11.79 | 71.15 | 0.9355 | 447128 |
| 0.99 | near | one round | 4.25 | 6.10 | 1.0000 | 4210 |
| 0.99 | near | in rounds | 4.64 | 6.56 | 1.0000 | 4210 |
| 0.99 | anywhere | one round | 14.23 | 90.91 | 0.9330 | 542701 |
| 0.99 | anywhere | in rounds | 35.97 | 125.80 | 0.9895 | 1275926 |

At ten million the shares found in rounds are 0.905 to 0.961 and 0.978
to 0.997 in 95 of 100 draws of the queries. The exact search of the
queries anywhere takes 306.25 ms there.

The word vectors, the first of two runs of each:

| recall | | p50 ms | p99 ms | found | read |
|---|---|---|---|---|---|
| 0.95 | one round | 1.61 | 13.53 | 0.9876 | 0.1451 |
| 0.95 | in rounds | 1.75 | 14.15 | 0.9894 | 0.1740 |
| 0.99 | one round | 4.67 | 14.29 | 0.9990 | 0.4138 |
| 0.99 | in rounds | 4.75 | 14.51 | 0.9992 | 0.4202 |

## In steps

One run after the other, the one that began changing with the seed,
nothing else running, each found in `build/bench-recall-runs`. The
exact search of the queries anywhere took 35.24 ms at the median at a
million records and 336.34 ms at ten million, more than in the tables
above, so that the times of two tables do not compare. A million
records, the seeds 0, 1 and 2, 450 queries of each class:

| segments | recall | queries | | p50 ms | p95 ms | p99 ms | found | records read |
|---|---|---|---|---|---|---|---|---|
| 1 | 0.95 | near | rounds | 1.18 | 1.82 | 2.07 | 1.0000 | 1350 |
| 1 | 0.95 | near | steps | 1.12 | 1.76 | 2.28 | 1.0000 | 1350 |
| 1 | 0.95 | anywhere | rounds | 3.27 | 6.76 | 8.99 | 0.9667 | 41570 |
| 1 | 0.95 | anywhere | steps | 3.10 | 6.47 | 8.35 | 0.9667 | 41236 |
| 1 | 0.99 | near | rounds | 1.60 | 2.33 | 2.64 | 1.0000 | 2236 |
| 1 | 0.99 | near | steps | 1.57 | 2.29 | 2.68 | 1.0000 | 2236 |
| 1 | 0.99 | anywhere | rounds | 4.82 | 9.71 | 12.09 | 0.9938 | 91541 |
| 1 | 0.99 | anywhere | steps | 4.57 | 9.54 | 10.90 | 0.9938 | 89638 |
| 16 | 0.95 | near | one round, no width | 2.96 | 3.48 | 3.77 | 1.0000 | 2087 |
| 16 | 0.95 | near | steps | 3.62 | 4.56 | 5.23 | 1.0000 | 2266 |
| 16 | 0.95 | anywhere | one round, no width | 3.48 | 6.70 | 8.36 | 0.6967 | 30186 |
| 16 | 0.95 | anywhere | steps | 8.52 | 17.43 | 19.93 | 0.9013 | 138058 |
| 16 | 0.99 | near | one round, no width | 3.00 | 3.70 | 4.07 | 1.0000 | 2463 |
| 16 | 0.99 | near | steps | 4.66 | 7.43 | 8.19 | 1.0000 | 21284 |
| 16 | 0.99 | anywhere | one round, no width | 3.58 | 6.95 | 9.03 | 0.7122 | 33730 |
| 16 | 0.99 | anywhere | steps | 16.58 | 25.17 | 26.74 | 0.9784 | 311414 |

The 16 segments after `compact`, in steps, find 0.9584 for 0.95 with a
p50 of 3.08 ms and 0.9871 for 0.99 with 4.75 ms. A compaction is still
what serves a query unlike the records.

Ten million records, one segment, the seeds 0 and 1, 200 queries:

| recall | queries | | p50 ms | p95 ms | p99 ms | found | records read |
|---|---|---|---|---|---|---|---|
| 0.95 | near | rounds | 4.21 | 6.00 | 6.83 | 1.0000 | 4210 |
| 0.95 | near | steps | 4.21 | 5.88 | 6.35 | 1.0000 | 4210 |
| 0.95 | anywhere | rounds | 13.58 | 57.18 | 82.79 | 0.9355 | 447128 |
| 0.95 | anywhere | steps | 12.64 | 53.78 | 68.31 | 0.9355 | 411284 |
| 0.99 | near | rounds | 4.97 | 6.44 | 6.70 | 1.0000 | 4210 |
| 0.99 | near | steps | 4.74 | 6.45 | 6.89 | 1.0000 | 4210 |
| 0.99 | anywhere | rounds | 39.16 | 114.38 | 142.80 | 0.9895 | 1275926 |
| 0.99 | anywhere | steps | 32.44 | 110.06 | 134.61 | 0.9895 | 1192402 |

The word vectors, the first of two runs of each: in one segment; cut
in the order of the file into 16 equal segments and into 8 of which
each is half of the one before; and 16 of the records in the order of
their groups, as texts of one subject come together. The second runs
have the same shares and medians within 0.07 ms:

| index | recall | | p50 ms | p99 ms | found | read |
|---|---|---|---|---|---|---|
| 1 | 0.95 | before | 1.83 | 15.41 | 0.9894 | 0.1740 |
| 1 | 0.95 | steps | 1.79 | 15.04 | 0.9887 | 0.1315 |
| 1 | 0.99 | before | 5.13 | 15.87 | 0.9992 | 0.4202 |
| 1 | 0.99 | steps | 5.09 | 15.96 | 0.9982 | 0.3248 |
| 16 | 0.95 | before | 2.93 | 16.23 | 0.9888 | 0.1087 |
| 16 | 0.95 | steps | 2.76 | 10.21 | 0.9889 | 0.0700 |
| 16 | 0.99 | before | 4.89 | 16.37 | 0.9968 | 0.2150 |
| 16 | 0.99 | steps | 5.07 | 8.45 | 0.9966 | 0.1736 |
| 8 halves | 0.95 | before | 2.38 | 15.30 | 0.9896 | 0.1210 |
| 8 halves | 0.95 | steps | 2.41 | 12.46 | 0.9931 | 0.0946 |
| 8 halves | 0.99 | before | 4.74 | 15.68 | 0.9976 | 0.2471 |
| 8 halves | 0.99 | steps | 4.86 | 9.53 | 0.9982 | 0.2207 |
| 16 by group | 0.95 | before | 2.26 | 12.57 | 0.9800 | 0.0585 |
| 16 by group | 0.95 | steps | 2.29 | 9.81 | 0.9888 | 0.0478 |
| 16 by group | 0.99 | before | 3.36 | 14.59 | 0.9948 | 0.1163 |
| 16 by group | 0.99 | steps | 3.35 | 6.59 | 0.9942 | 0.0954 |

With word vectors several segments lose nothing, before or after: what
they lose at a million records of the bench is of queries that are
unlike every record.

## Passages, 1,000,000 records, 768 dimensions

The passages of MS MARCO that `make eval-text` embeds, with
nomic-embed-text v1.5 at f16 and its prefixes, and the 238 queries of
people that one of them answers. 0.4.1 is `5b66f97`; "in steps" is
`7216db0` with the groups ranked by all the threads. `eval_text search`
on one index, in the order before, steps, steps, before, the first run
of each; the second runs find the same. The 16 segments are the same
passages, cut in the order of the file:

| segments | recall | | p50 ms | p99 ms | found | read | queries answered |
|---|---|---|---|---|---|---|---|
| 1 | 0.95 | 0.4.1 | 2.94 | 31.92 | 0.9895 | 0.1600 | 163 |
| 1 | 0.95 | in steps | 2.90 | 33.64 | 0.9962 | 0.1786 | 165 |
| 1 | 0.99 | 0.4.1 | 9.39 | 32.25 | 0.9996 | 0.3355 | 165 |
| 1 | 0.99 | in steps | 10.19 | 33.85 | 0.9996 | 0.3601 | 165 |
| 16 | 0.95 | 0.4.1 | 5.01 | 34.37 | 0.9895 | 0.1676 | 162 |
| 16 | 0.95 | in steps | 5.16 | 32.51 | 0.9798 | 0.0857 | 160 |
| 16 | 0.99 | 0.4.1 | 9.59 | 35.04 | 0.9975 | 0.2924 | 164 |
| 16 | 0.99 | in steps | 10.50 | 15.37 | 0.9937 | 0.2187 | 163 |

The exact search answers 165 and takes 30.97 ms in one segment and
34.80 ms in 16. A search for passages found what was asked for before.

**In 16 segments the steps find less than 0.4.1 found**, though more
than is asked for: two steps that find nothing end the search sooner.
Of what ends it:

- **Two steps that find nothing, not three** (2026-12-31). Three were
  tried in the engine, against two in turns, on every collection, in
  `build/bench-recall-runs/quiet`. They find 0.9920 and 0.9954 of the
  passages in 16 segments, but the p99 for 0.95 goes from 32.03 ms to
  39.44, more than the exact search takes, and with the word vectors in
  16 segments from 9.51 ms to 15.66 for 0.9933 found where 0.9889 were.
  With the records of the bench they find the same but in 16 segments
  for 0.99, 0.9793 where it was 0.9767, where a query like the records
  reads 29,333 for 21,803. Rejected, as each of these shares was above
  what is asked for or moved little; reviewed and settled on that day.
  It is the first to try if a
  collection in several segments finds less than is asked for.

### What 16 segments lose, query by query

Each of the 238 queries searched for 0.95 by 0.4.1 (`5b66f97`) and by
`12800cf`, and the groups of each step (`search::search_traced`)
(2026-12-31). 19 queries find fewer of their ten nearest than before
and 5 find more: 29 records lost and 6 gained. Three answers are lost
and one is gained:

| query | place of the answer in the exact search | place of its group among 11,116 | the search read |
|---|---|---|---|
| 38 | 8 | 1426 | 528 groups, then 64, 128 and 256 |
| 167 | 1 | 1490 | 528, then 64 and 128 |
| 206 | 3 | 1228 | 528, then 64 and 128 |
| 122, gained | 5 | 585 | 528, then 64, 113, 256 and 512 |

- **The end after two quiet steps is what loses them**, and not the
  width: the group of each could still hold a record when the search
  ended. A step of 64 groups is four of each of 16 segments.
- With a third quiet step the answers are 163, but not by these: 167
  and 206 stay lost, though the answer of 167 is the nearest record of
  all, and 52 and 161 are found, which 0.4.1 had not. With the loops of
  [reading-integers.md](reading-integers.md) the p99 is then 27.50 ms
  where it is 22.77 with two and 32.88 in 0.4.1. Two are kept.

With those loops one segment takes, for 0.95, a p50 of 1.49 ms and a p99
of 20.02 where 0.4.1 takes 2.82 and 32.56, and the exact search 19.04
where it takes 31.67. In 16 segments it is 4.38 and 22.77 where 0.4.1
takes 4.81 and 32.88.

## From two to sixteen segments

`make bench-recall` with a million records, 768 dimensions, the seeds
0, 1 and 2, 450 queries of each class, in steps (`7216db0`). Every
query like the records finds all, in each:

| segments | recall | near p50 ms | anywhere p50 ms | anywhere p99 ms | found | records read |
|---|---|---|---|---|---|---|
| 2 | 0.95 | 1.36 | 3.13 | 10.88 | 0.9118 | 66942 |
| 4 | 0.95 | 1.39 | 3.89 | 14.48 | 0.8731 | 85593 |
| 8 | 0.95 | 1.83 | 5.37 | 16.31 | 0.8944 | 115096 |
| 16 | 0.95 | 3.62 | 8.52 | 19.93 | 0.9013 | 138058 |
| 2 | 0.99 | 1.53 | 6.19 | 16.01 | 0.9613 | 155136 |
| 4 | 0.99 | 1.70 | 9.45 | 20.29 | 0.9531 | 218888 |
| 8 | 0.99 | 2.39 | 13.42 | 22.07 | 0.9749 | 288498 |
| 16 | 0.99 | 4.66 | 16.58 | 26.74 | 0.9784 | 311414 |

- **An index is compacted when it was** (2026-12-31), above sixteen
  segments. Sooner would make a search faster, and would not make it
  find more: two segments find no more than sixteen, and only one
  finds what is asked for 0.95. `compact` of a million records took
  66.3 s from two segments, 53.4 from four and 53.5 from eight, with
  the copy of the file.

### Ten million records in 16 segments

The records of `one.aildb` of the bench in the order they were made,
cut into 16 equal segments, and that file after `compact`. The queries
of the seeds 1, 2 and 3, 150 of each class, by programs outside the
repository, 2026-12-31, in `build/bench-recall-runs/ten`. 0.4.1 is
`5b66f97` and now is `12800cf`. The two were run in turns and again in
the other order, with the same shares; `anywhere`, the first run:

| segments | recall | | p50 ms | p99 ms | found | records read |
|---|---|---|---|---|---|---|
| 1 | 0.95 | 0.4.1 | 5.44 | 28.98 | 0.7860 | 99294 |
| 1 | 0.95 | now | 6.93 | 37.31 | 0.9413 | 391589 |
| 1 | 0.99 | 0.4.1 | 5.17 | 27.62 | 0.7860 | 99294 |
| 1 | 0.99 | now | 19.39 | 66.46 | 0.9873 | 1151573 |
| 16 | 0.95 | 0.4.1 | 9.28 | 66.98 | 0.5573 | 174075 |
| 16 | 0.95 | now | 36.69 | 103.54 | 0.8693 | 1448612 |
| 16 | 0.99 | 0.4.1 | 14.80 | 62.01 | 0.7467 | 368303 |
| 16 | 0.99 | now | 57.58 | 143.59 | 0.9533 | 2902037 |
| 16, compacted | 0.95 | 0.4.1 | 5.39 | 32.60 | 0.7633 | 87885 |
| 16, compacted | 0.95 | now | 5.66 | 42.55 | 0.9033 | 369942 |
| 16, compacted | 0.99 | 0.4.1 | 4.88 | 24.48 | 0.7633 | 87885 |
| 16, compacted | 0.99 | now | 14.84 | 73.55 | 0.9740 | 1066988 |

A query near the records finds 0.9967 for 0.95 in 16 segments, now and
in 0.4.1, and takes 8.63 ms where it took 7.63; in one segment it takes
1.90 ms where it took 3.54. The exact search in 16 segments takes
217.54 ms. `compact` took 634.1 s.

So at ten million 16 segments cost more and find less than one, and
neither they nor the compacted file find what is asked for. A search for
0.95 in 16 segments took 6.2 steps at the mean and 9 at the most.

## Where the time goes

A copy of `7216db0` with a clock around each part, the seed 7, 100
queries of each class, the mean of each in ms. The clock is not in the
source:

| index | recall | queries | whole | ranking the groups | choosing | reading the integers | reading the vectors |
|---|---|---|---|---|---|---|---|
| ten million | 0.95 | anywhere | 18.38 | 2.55 | 0.195 | 14.56 | 0.72 |
| a million | 0.95 | anywhere | 3.53 | | | 2.45 | |
| a million, 16 segments | 0.95 | anywhere | 8.50 | 2.04 | 0.50 | 5.06 | |
| a million, 16 segments | 0.99 | anywhere | 16.44 | 2.23 | 0.97 | 12.03 | |
| ten million | 0.95 | near | 3.31 | 1.60 | | | |
| a million | 0.95 | near | 1.14 | 0.48 | | | |
| a million, 16 segments | 0.95 | near | 2.29 | 1.50 | | | |

The share, which looks up the group of each record found, took 0.023 ms
of the 18.38. So:

- **The buffers of a step are not kept for the next, and a record found
  does not carry its group** (2026-12-31). Both were proposed; neither
  has a cost to take away.
- **The groups of a segment are ranked by all the threads**
  (2026-12-31), 64 at least by each, and one vector of zeros serves
  them all in place of one for each group. Ranking was half of the
  search of a query like the records at ten million.

Before and after, one run after the other, the one that began changing
with the seed, the seeds 0 and 1, in `build/bench-recall-runs/ranked`.
The shares and the records read are the same:

| index | recall | queries | p50 ms | p95 ms | p99 ms |
|---|---|---|---|---|---|
| a million | 0.95 | near | 1.12 → 0.98 | 1.67 → 1.56 | 2.00 → 1.92 |
| a million | 0.95 | anywhere | 3.14 → 2.57 | 6.32 → 5.68 | 8.31 → 7.39 |
| a million | 0.99 | near | 1.54 → 1.09 | 2.21 → 1.69 | 2.53 → 1.90 |
| a million | 0.99 | anywhere | 4.38 → 4.04 | 8.73 → 8.66 | 10.54 → 10.43 |
| a million, 16 segments | 0.95 | near | 3.35 → 3.11 | 4.25 → 4.05 | 4.77 → 4.59 |
| a million, 16 segments | 0.95 | anywhere | 7.60 → 7.29 | 15.71 → 15.54 | 17.33 → 18.92 |
| a million, 16 segments | 0.99 | near | 4.57 → 4.12 | 7.05 → 6.75 | 7.73 → 7.25 |
| a million, 16 segments | 0.99 | anywhere | 15.77 → 15.22 | 24.53 → 22.59 | 27.47 → 24.30 |
| ten million | 0.95 | near | 3.94 → 2.93 | 5.68 → 3.94 | 5.96 → 4.28 |
| ten million | 0.95 | anywhere | 12.76 → 11.09 | 48.98 → 48.20 | 63.04 → 63.21 |
| ten million | 0.99 | near | 4.50 → 3.17 | 5.96 → 4.24 | 6.47 → 4.56 |
| ten million | 0.99 | anywhere | 30.00 → 29.87 | 102.74 → 101.81 | 124.00 → 124.34 |

## The products of records of many lengths, and `l2`

`NORMS=4` of `make bench-recall` makes each record from a quarter to
four times as long. A million records, 768 dimensions, the seeds 0 and
1, 300 queries of each class, 2026-12-31, in
`build/bench-recall-runs/measures`; `anywhere`:

| measure | segments | search | p50 ms | p99 ms | found | records read |
|---|---|---|---|---|---|---|
| dot | 1 | recall 0.95 | 12.37 | 15.45 | 0.9863 | 597958 |
| dot | 1 | recall 0.99 | 15.96 | 17.28 | 1.0000 | 818949 |
| dot | 1 | exact | 19.20 | 20.79 | 1.0000 | 999993 |
| dot | 16 | recall 0.95 | 20.71 | 23.64 | 0.9773 | 739933 |
| dot | 16 | recall 0.99 | 20.40 | 23.13 | 0.9907 | 830957 |
| dot | 16 | exact | 31.45 | 37.00 | 1.0000 | 999988 |
| l2, all of one length | 1 | recall 0.95 | 2.21 | 7.28 | 0.7923 | 47515 |
| l2, all of one length | 1 | recall 0.99 | 2.58 | 8.46 | 0.8597 | 71946 |
| l2, all of one length | 1 | exact | 19.87 | 22.57 | 1.0000 | 999990 |
| l2, all of one length | 16 | recall 0.95 | 7.63 | 12.93 | 0.8593 | 192572 |
| l2, all of one length | 16 | recall 0.99 | 8.09 | 13.30 | 0.8840 | 212435 |
| l2, compacted | 1 | recall 0.99 | 2.17 | 6.82 | 0.7550 | 47085 |

- **`dot` finds what is asked for** also where the lengths differ, but
  reads most of the index: a group of long records may hold one of the
  nearest of any query, so that `recall` saves little there. A query
  near the records finds 0.9997 at the least.
- **`l2` finds much less than is asked for** for a query unlike every
  record, and 0.99 no more than 0.95 in the index that was compacted.
  A query near the records finds 0.9997 at the least. Its rule was not
  changed: this is what a change would have to better.

At 100,000 records `dot` with records of one length finds 0.969 and
0.984 in one segment and 0.949 and 0.992 in 16, as `cosine` does.

## Queries of another domain, and another model

The million passages, their vectors by nomic-embed-text v1.5 of 16
bits, searched for the 238 queries of the collection, for the 68
queries in Portuguese of `example/eval-pt` and for 198 lines of the
sources of this repository, which no passage answers; and the first
200,000 passages with their 70 queries by Qwen3-Embedding-0.6B of 8
bits, of 1024 dimensions, in one segment. By a program outside the
repository, 2026-12-31, on the i7-12700H with 20 threads, in
`build/bench-recall-runs/domains`: 0.4.1 is `5b66f97`, now is
`12800cf`, which ends after two steps that find nothing, and the two
columns after it are the same revision with `QUIET` of 3 and of 1000,
which is no end before the last group that may hold a record. The share
found, and the median in ms of the least of three times of a query:

| queries | segments | recall | 0.4.1 | now | after three | no such end |
|---|---|---|---|---|---|---|
| of the collection | 1 | 0.95 | 0.9895, 2.65 | 0.9962, 1.47 | 0.9966, 1.55 | 0.9966, 1.53 |
| of the collection | 1 | 0.99 | 0.9996, 9.24 | 0.9996, 5.74 | 1.0000, 5.80 | 1.0000, 5.72 |
| of the collection | 16 | 0.95 | 0.9895, 4.76 | 0.9798, 4.04 | 0.9920, 4.57 | 0.9962, 4.66 |
| of the collection | 16 | 0.99 | 0.9975, 9.22 | 0.9937, 7.51 | 0.9954, 8.29 | 0.9996, 10.97 |
| Portuguese | 1 | 0.95 | 0.8735, 3.76 | 0.9765, 6.23 | 0.9765, 6.29 | 0.9765, 6.28 |
| Portuguese | 1 | 0.99 | 0.9838, 9.66 | 0.9926, 9.48 | 0.9971, 14.16 | 0.9971, 14.47 |
| Portuguese | 16 | 0.95 | 0.8926, 7.20 | 0.8882, 6.99 | 0.9544, 15.20 | 0.9779, 16.29 |
| Portuguese | 16 | 0.99 | 0.9515, 11.03 | 0.9206, 8.10 | 0.9441, 9.12 | 1.0000, 23.69 |
| sources | 1 | 0.95 | 0.9061, 3.00 | 0.9763, 4.02 | 0.9763, 3.93 | 0.9763, 3.95 |
| sources | 1 | 0.99 | 0.9899, 9.99 | 0.9975, 9.68 | 0.9995, 13.01 | 0.9995, 12.61 |
| sources | 16 | 0.95 | 0.9288, 5.00 | 0.9343, 4.47 | 0.9636, 5.50 | 0.9783, 9.44 |
| sources | 16 | 0.99 | 0.9859, 9.94 | 0.9798, 8.03 | 0.9828, 8.86 | 0.9975, 19.07 |
| Qwen3 | 1 | 0.95 | 0.9900, 2.33 | 0.9971, 2.69 | 0.9986, 3.17 | 0.9986, 3.27 |
| Qwen3 | 1 | 0.99 | 0.9971, 2.88 | 0.9971, 3.13 | 1.0000, 5.36 | 1.0000, 5.42 |

- In one segment the present rule finds what 0.4.1 found or more, with
  both models and with all the queries.
- **In 16 segments a recall of 0.99 finds less than 0.4.1 did**: 0.0309
  less for the queries in Portuguese (95% interval, by resampling the
  queries, 0.0132 to 0.0500), 0.0061 less for the sources (0.0025 to
  0.0101) and 0.0038 less for those of the collection (0.0013 to
  0.0067). It is faster in each.
- The end after two steps is the cause: without it no query of the 504
  finds less than in 0.4.1 in 16 segments, and 0.99 finds 0.9975 or
  more. The median is then 10.97 to 23.69 ms, where the exact search
  takes 22.5. A third step gives back a part.
- In 16 segments the queries in Portuguese and the sources find less
  than was asked for with both versions.

## No early end for 0.99

A search for 0.99 or more does not end after two steps that find
nothing, and reads on until no group may hold a record (2026-12-31).
Below 0.99 the end is kept and nothing changed: the same records are
read and found in every run. `12800cf` against the change, 2026-12-31,
the i7-12700H with 20 threads, `build/bench-recall-runs/no-end`; for
0.99, `anywhere` for the records of the bench:

| records | segments | queries | found | p50 ms | p99 ms | records read |
|---|---|---|---|---|---|---|
| bench, 10M | 1 | 150 | 0.9873 → 0.9873 | 18.39 → 19.56 | 67.83 → 68.24 | 1151573 → 1156925 |
| bench, 10M | 16 | 150 | 0.9533 → 0.9953 | 57.21 → 107.08 | 143.83 → 158.49 | 2902037 → 4315868 |
| bench, 1M | 1 | 300 | 0.9957 → 0.9957 | 2.37 → 2.10 | 7.22 → 6.59 | 88899 → 88899 |
| bench, 1M | 16 | 300 | 0.9767 → 0.9793 | 12.56 → 12.71 | 20.03 → 18.17 | 313316 → 337032 |
| passages, their queries | 1 | 238 | 0.9996 → 1.0000 | 5.86 → 5.86 | 19.79 → 20.29 | 360109 → 498447 |
| passages, their queries | 16 | 238 | 0.9937 → 0.9996 | 7.47 → 11.09 | 9.22 → 26.95 | 218707 → 514276 |
| passages, Portuguese | 1 | 68 | 0.9926 → 0.9971 | 9.55 → 14.34 | 18.40 → 19.78 | 479555 → 695718 |
| passages, Portuguese | 16 | 68 | 0.9206 → 1.0000 | 8.26 → 23.90 | 17.71 → 26.62 | 250202 → 830173 |
| passages, sources | 1 | 198 | 0.9975 → 0.9995 | 9.61 → 12.69 | 19.45 → 19.79 | 447902 → 610452 |
| passages, sources | 16 | 198 | 0.9798 → 0.9975 | 8.02 → 19.22 | 11.87 → 26.46 | 232728 → 648920 |
| passages, Qwen3 | 1 | 70 | 0.9971 → 1.0000 | 3.15 → 5.39 | 5.72 → 5.63 | 108716 → 143865 |

- No query of the passages finds less than before. 0.99 is found in
  each row but two: 0.9873 in one segment at ten million and 0.9793 in
  16 at a million, where the width and not the end leaves records out.
- A query near the records finds what it found. In 16 segments at ten
  million it reads 660,423 records where it read 204,352, and takes a
  p50 of 17.46 ms where it took 14.97 and a p99 of 60.05 where it took
  18.41; in one segment it reads the same.
- The exact search takes 217.54 ms at ten million in 16 segments and
  about 22.5 for the passages in 16: for a query of another domain, 0.99
  in 16 segments is no faster than the exact search. `compact` is what
  makes it faster.
- The times of the bench at a million are of two executables run in
  turns, whose exact search differed by a seventh with the same code;
  the records read are what tells them apart.

## `l2` in the same steps

A search by `recall` with `l2` measured its share once, in the groups of
the table, did not take it wider, and left out for good what that share
did not reach. The records it missed at a million, in one segment, for
the seed 0, 50 queries `anywhere` and 0.95: 20 were in groups that the
first choice left out, 40 in groups that a later step passed over since
the share was still the first one. Since 2026-12-31 it is the rule of the
products, with the same widths. A million records, 768 dimensions, the
seeds 0 and 1, 300 queries each, `ce0ae81` against the change, which has
the steps of the next section too, in `build/bench-recall-runs/l2`;
`anywhere`, but for the times and the records read, which are of all the
queries, each the mean of the two seeds:

| segments | search | found | p50 ms | records read |
|---|---|---|---|---|
| 1 | recall 0.95 | 0.792 → 0.990 | 1.44 → 4.79 | 24798 → 128952 |
| 1 | recall 0.99 | 0.860 → 0.995 | 1.61 → 6.37 | 41474 → 194544 |
| 1 | exact | 1.000 | 19.16 → 19.02 | 648659 |
| 16 | recall 0.95 | 0.859 → 0.995 | 4.86 → 13.30 | 103371 → 402208 |
| 16 | recall 0.99 | 0.884 → 1.000 | 5.23 → 16.12 | 121201 → 498600 |
| 16 | exact | 1.000 | 22.38 → 22.51 | 754014 |
| 16, compacted | recall 0.95 | 0.755 → 0.989 | 1.48 → 4.85 | 24600 → 133604 |
| 16, compacted | recall 0.99 | 0.755 → 0.997 | 1.46 → 6.20 | 24600 → 188732 |

- `NORMS=1` makes no two records of one length: they differ by a few
  hundredths, and that is enough for `l2` to have other nearest records
  than `cosine`. It reads some six times the records that `cosine`
  reads for about as much found.
- The scale by the radius in place of the spread, and by the mean of the
  two, was computed and finds as much for as many records read. The
  spread stays.
- With records of many lengths (`NORMS=4`, 100,000 records) it found
  0.98 or more before and does after.

The million passages with their vectors as the model gave them, not
made of the length 1, by `l2`:

| queries | segments | recall | found | p50 ms | records read |
|---|---|---|---|---|---|
| of the collection, 238 | 1 | 0.95 | 0.9912 → 0.9903 | 2.61 → 2.59 | 304667 → 132128 |
| of the collection, 238 | 1 | 0.99 | 0.9996 → 0.9975 | 3.38 → 7.75 | 380824 → 355086 |
| Portuguese, 68 | 1 | 0.95 | 0.9250 → 0.9647 | 7.80 → 5.99 | 365112 → 308218 |
| Portuguese, 68 | 1 | 0.99 | 0.9853 → 0.9941 | 9.91 → 8.34 | 444039 → 518146 |
| sources, 198 | 1 | 0.95 | 0.9394 → 0.9843 | 2.85 → 5.63 | 129818 → 244949 |
| sources, 198 | 1 | 0.99 | 0.9768 → 0.9949 | 4.05 → 8.46 | 237119 → 466573 |
| Portuguese, others, 150 | 1 | 0.95 | 0.9513 → 0.9820 | 10.92 → 6.16 | 462139 → 315866 |
| Portuguese, others, 150 | 1 | 0.99 | 0.9940 → 0.9987 | 12.68 → 8.46 | 535361 → 465899 |
| Spanish, 149 | 1 | 0.95 | 0.9577 → 0.9745 | 1.73 → 2.98 | 97246 → 157651 |
| Spanish, 149 | 1 | 0.99 | 0.9859 → 0.9953 | 3.69 → 8.23 | 225913 → 394581 |
| of the collection, 238 | 16 | 0.95 | 0.9954 → 0.9954 | 6.09 → 6.38 | 338541 → 163230 |
| of the collection, 238 | 16 | 0.99 | 0.9996 → 0.9992 | 7.17 → 13.20 | 416700 → 428962 |
| Portuguese, 68 | 16 | 0.95 | 0.9338 → 0.9500 | 11.80 → 16.18 | 375284 → 483850 |
| Portuguese, 68 | 16 | 0.99 | 0.9618 → 0.9912 | 13.48 → 19.42 | 467035 → 709031 |
| sources, 198 | 16 | 0.95 | 0.9530 → 0.9732 | 5.91 → 6.74 | 178867 → 237129 |
| sources, 198 | 16 | 0.99 | 0.9848 → 0.9939 | 8.47 → 12.86 | 318329 → 484066 |
| Portuguese, others, 150 | 16 | 0.95 | 0.9653 → 0.9600 | 12.18 → 11.28 | 434383 → 415352 |
| Portuguese, others, 150 | 16 | 0.99 | 0.9820 → 0.9960 | 14.47 → 13.97 | 512583 → 630113 |
| Spanish, 149 | 16 | 0.95 | 0.9148 → 0.9604 | 9.52 → 16.62 | 303892 → 504674 |
| Spanish, 149 | 16 | 0.99 | 0.9678 → 0.9805 | 13.34 → 18.35 | 475499 → 650184 |

For 0.99 `l2` ends after two steps that find nothing, where the products
have no end: without one it read 0.79 to 0.96 of the passages in each
layout and took about as long as the exact search, or longer.

## Steps as large as the groups are small

Below 0.99 the search ended after two steps that found nothing, and in 16
segments it found less than was asked for. An index of 16 segments has
ten times the groups of one segment, each of a tenth of the records: a
first step of 64 groups is 6 of 100 records in one and less than 1 in
the other, and says as much less. The first step now has 64 groups times
the groups that the index has over those that one segment of its records
would have, and one step that finds nothing ends the search.

The rules were compared by a program outside the repository that computes
what each would read and find (`build/bench-recall-runs/l2`), on the
queries of the collection, of the sources and in Portuguese and on the
bench. Rejected: two, three or four steps of 64 groups; two such steps
and then on while the share before it is widened reaches a group, which
read nearly twice as much in 16 segments for a query of the collection;
an end when as many records were read in vain as before, which is about
as good and says nothing of why; two of the larger steps, which find
up to 0.04 more and read 1.3 to 1.8 times as much. The rule was then
fixed and tried on queries that had no part in it: 150 sentences in
Portuguese and 149 in Spanish of the documentation of the site, and
Qwen3 in 16 segments. `cosine`, a recall of 0.95, `ce0ae81` against the
change; 0.99 reads and finds what it did:

| queries | segments | recall | found | p50 ms | records read |
|---|---|---|---|---|---|
| of the collection, 238 | 1 | 0.95 | 0.9962 → 0.9895 | 1.53 → 1.40 | 178625 → 105995 |
| Portuguese, 68 | 1 | 0.95 | 0.9765 → 0.9574 | 6.23 → 4.92 | 345200 → 239660 |
| sources, 198 | 1 | 0.95 | 0.9763 → 0.9662 | 3.88 → 2.69 | 272022 → 197420 |
| Portuguese, others, 150 | 1 | 0.95 | 0.9647 → 0.9587 | 5.06 → 4.35 | 274536 → 212822 |
| Spanish, 149 | 1 | 0.95 | 0.9765 → 0.9718 | 1.87 → 1.79 | 145483 → 99913 |
| of the collection, 238 | 16 | 0.95 | 0.9798 → 0.9920 | 4.08 → 4.28 | 85659 → 126233 |
| Portuguese, 68 | 16 | 0.95 | 0.8882 → 0.9574 | 7.43 → 9.49 | 272892 → 395552 |
| sources, 198 | 16 | 0.95 | 0.9343 → 0.9692 | 4.44 → 5.56 | 137561 → 226807 |
| Portuguese, others, 150 | 16 | 0.95 | 0.8927 → 0.9620 | 5.98 → 9.58 | 247562 → 367249 |
| Spanish, 149 | 16 | 0.95 | 0.8846 → 0.9557 | 6.60 → 13.79 | 329830 → 446320 |
| Qwen3, 70 | 16 | 0.95 | 0.9900 → 0.9986 | 1.85 → 2.64 | 27006 → 49090 |

- **Each of the eleven finds 0.95 or more**, where in 16 segments the
  queries in Portuguese, in Spanish and the sources found 0.88 to 0.93.
- In one segment it reads a fifth to two fifths less and finds up to
  0.02 less, still what is asked for.
- The queries of the bench in 16 segments, `anywhere`: 0.896 → 0.904 for
  0.95. There the width leaves the records out and not the end.

## `dot` where the lengths differ

With records from a quarter to four times as long a search by `recall`
with `dot` read 37 to 71 of 100 records at a million for 0.95. Two
causes were found (2026-12-31):

- **The table says most of the groups.** `build` measures it with records
  as queries, whose nearest by `dot` are the longest records, of any
  group. In 16 segments of 100,000 records it said 48 of 79 groups to
  192 of 316 for 0.95, which were read before anything was measured.
- **The radius of a group is that of its longest record**, so the scale is
  far greater than what the records differ by.

Below 0.99 the table now gives 64 groups of a segment at most, and the
scale has, in place of the radius, the geometric mean of the radius and
of the root of the spread, with a width of 1.25 at the least. A million
records, `NORMS=4`, 0.95, the seeds 1 and 2, 300 queries each, `92a5b56`
against the change, in `build/bench-recall-runs/l2/dot`, each figure the
mean of the two:

| segments | found near | found anywhere | p50 ms | records read | exact, p50 ms |
|---|---|---|---|---|---|
| 1 | 1.000 → 0.989 | 0.986 → 0.954 | 10.65 → 0.65 | 370593 → 70267 | 19.26 |
| 16 | 0.999 → 0.955 | 0.997 → 0.980 | 17.97 → 5.15 | 704602 → 156368 | 32.48 |
| 16, compacted | 1.000 → 0.997 | 0.983 → 0.979 | 10.63 → 0.61 | 372162 → 76743 | 19.27 |

- It finds less than before and still what is asked for. For one of the
  two seeds it is 0.946 in one segment, with a 95% interval of 0.916 to
  0.973.
- The million passages with the vectors as the model gave them, whose
  lengths differ little, find 0.95 or more with each set of queries, one
  of which found 0.944:

| queries | segments | found | p50 ms | records read |
|---|---|---|---|---|
| of the collection, 238 | 1 | 0.9878 → 0.9912 | 2.35 → 2.47 | 125273 → 142081 |
| Portuguese, 68 | 1 | 0.9618 → 0.9632 | 6.08 → 5.91 | 375383 → 410151 |
| sources, 198 | 1 | 0.9606 → 0.9747 | 5.73 → 5.71 | 283929 → 342037 |
| Portuguese, others, 150 | 1 | 0.9667 → 0.9793 | 6.11 → 5.98 | 376387 → 410606 |
| Spanish, 149 | 1 | 0.9443 → 0.9537 | 5.89 → 5.72 | 324820 → 355944 |
| of the collection, 238 | 16 | 0.9916 → 0.9945 | 5.30 → 5.91 | 141777 → 166678 |
| Portuguese, 68 | 16 | 0.9779 → 0.9809 | 9.90 → 10.64 | 401561 → 445241 |
| sources, 198 | 16 | 0.9687 → 0.9778 | 9.59 → 10.20 | 337371 → 396144 |
| Portuguese, others, 150 | 16 | 0.9640 → 0.9720 | 11.39 → 10.50 | 374550 → 426523 |
| Spanish, 149 | 16 | 0.9698 → 0.9839 | 10.66 → 11.62 | 412273 → 468677 |

- **0.99 is as it was**: the radius, every group of the table and no end.
  With the new scale 16 segments of 100,000 records found 0.96 to 0.98
  for it.
- **A tighter bound for the exact search is not worth a change of the
  format.** The longest record of each group, or the least and the most
  of its records along its mean with the most across it, would be numbers
  the file has not. Computed for one segment of 100,000 records, the
  second leaves out 1.5 of 100 records for a query unlike every record,
  where the radius leaves out 0.1.
- Rejected: the root of the spread alone as the scale, with which 0.945
  were found, and the width 1.1 with at most 16 groups of the table, which
  found 0.929 at a million in one segment and 0.926 near in 16.

## Two to sixteen segments at ten million records

The ten million records of the bench in an order at random, cut into 2,
4, 8 and 16 equal segments, and the index of one segment as `build` wrote
it; `cosine`, the seeds 0, 1 and 2, 150 queries of each class, one after
another, `92a5b56`, 2026-12-31, in `build/bench-recall-runs/l2/ten`:

| segments | 0.95, found anywhere | p50 ms | p99 ms | 0.99, found | p50 ms | p99 ms | exact, p50 ms | 0.95 near, p50 ms |
|---|---|---|---|---|---|---|---|---|
| 1 | 0.9353 | 7.32 | 39.15 | 0.9873 | 20.85 | 68.16 | 183.09 | 1.86 |
| 2 | 0.8920 | 11.19 | 105.48 | 0.9640 | 41.48 | 104.22 | 183.73 | 1.87 |
| 4 | 0.8320 | 14.44 | 66.92 | 0.9513 | 61.41 | 126.62 | 184.86 | 2.82 |
| 8 | 0.8813 | 29.82 | 89.76 | 0.9887 | 87.93 | 136.14 | 188.00 | 5.39 |
| 16 | 0.9033 | 46.13 | 114.14 | 0.9980 | 105.80 | 149.22 | 196.24 | 8.25 |

- **Four segments find the least**, and not sixteen; the time grows with
  each segment. Every layout is below 0.95 for a query unlike the
  records: the end is not the cause, since `ce0ae81`, with two steps of
  64 groups, finds 0.8187 to 0.9353 in the same files. The width was
  taken for the cause and is not: see the next section, with which
  each finds 0.95 or more.
- A query near the records finds 0.9993 or more in each.
- `compact` of 16 segments took 634.1 s. By the medians, for queries that
  come one at a time and are unlike the records, that is what some 16,300
  searches for 0.95 or 7,500 for 0.99 gain by it, and some 99,000 for
  queries near the records. It needs room on the disk for a second index
  while it runs.

## A least share, and six groups to begin with

**What was lost was lost in the first groups, and not by the width.**
Query by query at ten million records (2026-12-31), those that found 0
to 3 of the ten nearest had read one group of each segment, measured a
share of 0.06 to 0.13 in the few records of it, found 0 to some tens of
groups that might hold a record by that, and ended after one step or
none. What they missed needed 0.08 to 0.19. Two changes:

- **The share is never less than sqrt(ln(records) / dimension)**
  (2027-01-01), 0.145 at ten million records of 768 dimensions and
  0.134 at a million, before it is widened. If the records of a group
  lie about its mean in every direction alike, the product of one and a
  direction has the deviation 1 / sqrt(dimension) of the scale, and the
  greatest of `n` is about sqrt(2 ln(n)) times that; `n` is the square
  root of the records, the size of a group. It has no number that was
  fitted. A query like some records measures more, and so do the
  passages: for them it changes nothing.
- **Six groups of each segment are read before the share is measured**,
  or an eighth of its groups if that is less (2027-01-01). A query
  between two or three centres found 0.74 and 0.66 at ten million
  records, with any width: the one group of the table was often a wide
  one, whose share says too little for the others. Chosen on 16 drawings
  of an index of 20,000 records and 200 centres in 141 groups, recall
  0.95: found between two and between three centres, 0.788 and 0.713
  before, 0.940 and 0.903 with three groups, 0.956 and 0.933 with four,
  0.969 and 0.957 with six, 0.975 and 0.968 with eight. It is a mean:
  the worst drawing with six found 0.900.

`e349923` against the change, queries of seeds that had no part in the
choice, `cosine`, 768 dimensions, 2026-12-31, in
`build/bench-recall-runs/least`. At ten million records each query is
searched once and the engine before the change first, with its exact
search slower too (224.38 ms against 181.28 in one segment), so that its
times are rather too great; at a million it is the least of three times:

| records | segments | recall | queries | found | p50 ms | p99 ms | records read |
|---|---|---|---|---|---|---|---|
| 10M | 1 | 0.95 | unlike every record, 200 | 0.9295 → 0.9935 | 7.88 → 23.25 | 38.94 → 61.79 | 381678 → 731217 |
| 10M | 1 | 0.95 | near a centre, 60 | 1.0000 → 1.0000 | 1.47 → 1.90 | 2.19 → 2.28 | 3862 → 16102 |
| 10M | 1 | 0.95 | between two centres, 60 | 0.7400 → 1.0000 | 1.55 → 1.95 | 16.36 → 8.30 | 4480 → 17978 |
| 10M | 1 | 0.95 | between three, 60 | 0.6583 → 1.0000 | 1.48 → 1.93 | 10.14 → 11.20 | 3829 → 18641 |
| 10M | 1 | 0.99 | unlike every record, 200 | 0.9825 → 0.9990 | 19.07 → 44.85 | 77.20 → 90.59 | 1165329 → 1889168 |
| 10M | 1 | 0.99 | between two centres, 60 | 0.7567 → 1.0000 | 1.00 → 1.76 | 2.25 → 2.68 | 5985 → 19929 |
| 10M | 1 | 0.99 | between three, 60 | 0.6583 → 1.0000 | 0.91 → 1.83 | 2.74 → 3.21 | 5329 → 20426 |
| 10M | 4 | 0.95 | unlike every record, 200 | 0.8215 → 0.9660 | 20.25 → 26.72 | 85.08 → 82.07 | 918216 → 1459379 |
| 10M | 4 | 0.95 | near a centre, 60 | 1.0000 → 1.0000 | 2.48 → 2.39 | 6.93 → 3.18 | 5509 → 18649 |
| 10M | 4 | 0.95 | between two centres, 60 | 0.8417 → 1.0000 | 3.48 → 3.64 | 7.74 → 8.81 | 7475 → 21151 |
| 10M | 4 | 0.95 | between three, 60 | 0.6950 → 1.0000 | 2.76 → 2.84 | 8.13 → 7.39 | 8464 → 25634 |
| 10M | 4 | 0.99 | unlike every record, 200 | 0.9540 → 0.9975 | 61.58 → 74.02 | 120.19 → 120.67 | 2968589 → 3775985 |
| 10M | 4 | 0.99 | between two centres, 60 | 0.9183 → 1.0000 | 2.90 → 3.06 | 23.10 → 22.80 | 62709 → 109937 |
| 10M | 4 | 0.99 | between three, 60 | 0.7417 → 1.0000 | 3.00 → 4.18 | 25.70 → 28.13 | 92527 → 270848 |
| 10M | 16 | 0.95 | unlike every record, 200 | 0.8810 → 0.9725 | 41.72 → 53.37 | 108.62 → 107.58 | 1738820 → 2242076 |
| 10M | 16 | 0.95 | near a centre, 60 | 0.9950 → 0.9950 | 8.10 → 8.18 | 9.89 → 9.35 | 8856 → 23967 |
| 10M | 16 | 0.95 | between two centres, 60 | 0.9100 → 0.9967 | 10.56 → 8.81 | 17.42 → 13.57 | 14688 → 38904 |
| 10M | 16 | 0.95 | between three, 60 | 0.8700 → 0.9900 | 10.59 → 8.92 | 27.90 → 27.61 | 52405 → 80735 |
| 10M | 16 | 0.99 | unlike every record, 200 | 0.9945 → 1.0000 | 111.06 → 106.09 | 151.97 → 138.64 | 4626233 → 4855248 |
| 10M | 16 | 0.99 | between two centres, 60 | 0.9783 → 1.0000 | 24.20 → 19.39 | 74.89 → 73.30 | 973342 → 984649 |
| 10M | 16 | 0.99 | between three, 60 | 0.9767 → 1.0000 | 35.87 → 33.91 | 93.99 → 88.42 | 1396568 → 1408369 |
| 1M | 1 | 0.95 | unlike every record, 200 | 0.9510 → 0.9980 | 1.14 → 2.11 | 3.75 → 4.32 | 40386 → 83168 |
| 1M | 1 | 0.95 | near a centre, 60 | 1.0000 → 1.0000 | 0.45 → 0.55 | 0.80 → 0.67 | 1269 → 6012 |
| 1M | 1 | 0.95 | between two centres, 60 | 0.7217 → 1.0000 | 0.41 → 0.53 | 0.76 → 0.70 | 1283 → 6291 |
| 1M | 1 | 0.95 | between three, 60 | 0.6750 → 1.0000 | 0.40 → 0.53 | 0.56 → 0.68 | 1316 → 6773 |
| 1M | 1 | 0.99 | unlike every record, 200 | 0.9920 → 1.0000 | 2.21 → 3.48 | 5.78 → 6.00 | 97408 → 148424 |
| 1M | 1 | 0.99 | between two centres, 60 | 0.9417 → 1.0000 | 0.43 → 0.52 | 0.58 → 0.65 | 2494 → 6291 |
| 1M | 1 | 0.99 | between three, 60 | 0.8283 → 1.0000 | 0.39 → 0.53 | 0.78 → 0.64 | 2667 → 6884 |
| 1M | 16 | 0.95 | unlike every record, 200 | 0.9140 → 0.9865 | 5.19 → 7.80 | 11.87 → 11.53 | 148868 → 238510 |
| 1M | 16 | 0.95 | near a centre, 60 | 1.0000 → 1.0000 | 1.83 → 1.99 | 2.06 → 2.36 | 2173 → 8007 |
| 1M | 16 | 0.95 | between two centres, 60 | 0.8767 → 1.0000 | 1.91 → 2.03 | 2.23 → 2.32 | 3112 → 8923 |
| 1M | 16 | 0.95 | between three, 60 | 0.8200 → 0.9967 | 1.94 → 2.03 | 2.33 → 2.52 | 4480 → 11489 |
| 1M | 16 | 0.99 | unlike every record, 200 | 0.9880 → 0.9985 | 10.76 → 11.82 | 14.92 → 15.29 | 346055 → 403078 |
| 1M | 16 | 0.99 | between two centres, 60 | 0.9817 → 1.0000 | 2.28 → 2.54 | 4.82 → 5.13 | 24625 → 34815 |
| 1M | 16 | 0.99 | between three, 60 | 0.9483 → 0.9967 | 2.52 → 2.94 | 6.85 → 7.58 | 43576 → 61572 |

- **Each row for 0.95 finds 0.966 or more**, and for 0.99 0.9967 or
  more. A query unlike every record pays for it: at the median 23.25 ms
  where it took 7.88 in one segment of ten million, where the exact
  search takes 181.28. One near a centre takes 0.4 ms more there.
  Searched in turns it is less, 6.95 to 12.13 ms ([below](#the-two-changes-apart-and-other-drawings)).
- **The passages read and find what they did**, to the record, with six
  sets of queries in one segment and in 16, for 0.95 and 0.99, and so
  does Qwen3. The word vectors find 0.9869 → 0.9871 in one segment and
  0.9935 → 0.9936 in 16, and read 87861 → 88081 and 89738 → 89886.
- `l2` and `dot` with `NORMS=4`, a million records, the seed 5, 200
  queries, recall 0.95, anywhere: `l2` 0.970 → 0.986 in one segment and
  0.983 → 0.993 in 16, 4.99 → 5.16 ms and 12.13 → 12.60 ms; `dot` 0.984
  → 0.980 and 0.980 → 0.979, 0.90 → 1.11 ms and 5.43 → 4.83 ms, and near
  0.980 → 0.970 and 0.961 → 0.965.

With fewer dimensions the least share is greater and more groups are
read. A million records, `cosine`, the seed 5, 200 queries, recall 0.95,
2027-01-01:

| dimensions | segments | found anywhere | p50 ms | records read | exact, p50 ms |
|---|---|---|---|---|---|
| 64 | 1 | 0.960 → 1.000 | 0.28 → 0.41 | 10105 → 47601 | 1.38 |
| 64 | 16 | 0.895 → 0.999 | 1.44 → 1.95 | 30095 → 102490 | 4.13 |
| 128 | 1 | 0.968 → 1.000 | 0.30 → 0.43 | 10715 → 38617 | 2.86 |
| 128 | 16 | 0.889 → 0.994 | 1.61 → 1.94 | 38165 → 99545 | 5.77 |
| 384 | 1 | 0.963 → 1.000 | 0.41 → 0.59 | 12249 → 34805 | 9.68 |
| 384 | 16 | 0.887 → 0.988 | 1.83 → 2.95 | 53602 → 105446 | 12.15 |

Rejected, by a program that computes from what each group holds what a
rule would read, in 1, 2, 4, 8 and 16 segments of ten million records:

- **A greater width.** With 1.2 two and four segments find 0.90 to 0.93,
  and with 1.4 to 1.6 one finds less again, since the groups come in
  another order and the search ends sooner. With 1.4 a query near a
  centre takes 13.22 ms in four segments where it took 1.89.
- **A greater width only while few groups are read.** It finds as much
  with fewer records for the queries unlike the records, and makes one
  near a centre read 125,000 to 584,000 records in four segments.

With the least share the two layouts that are not in the table, of two
and of eight segments, find 0.957 and 0.978 or more by that program,
with two groups to begin with. The engine has searched them since
([below](#the-two-changes-apart-and-other-drawings)).

## The two changes apart, and other drawings

Measured 2027-01-01 with a copy of the engine in which the rule is a
variable, so that each query is searched by every rule in turn and none
has the warmer file; the results, the programs and what was changed of
the engine are in `build/bench-recall-runs/apart`. `cosine`, recall
0.95, queries of seeds that had no part in a choice. A million records,
found and p50 in ms:

| rule | segments | unlike every record, 200 | near, 60 | between two, 60 | between three, 60 |
|---|---|---|---|---|---|
| neither | 1 | 0.9355, 1.21 | 1.0000, 0.38 | 0.8133, 0.35 | 0.7200, 0.33 |
| the least share alone | 1 | 0.9940, 2.24 | 1.0000, 0.41 | 0.8133, 0.39 | 0.7233, 0.38 |
| six groups alone | 1 | 0.9495, 1.17 | 1.0000, 0.49 | 1.0000, 0.49 | 1.0000, 0.50 |
| both | 1 | 0.9925, 2.15 | 1.0000, 0.45 | 1.0000, 0.44 | 1.0000, 0.45 |
| neither | 16 | 0.9015, 5.46 | 1.0000, 1.92 | 0.9167, 2.11 | 0.8367, 2.10 |
| the least share alone | 16 | 0.9820, 7.37 | 1.0000, 1.92 | 0.9167, 2.08 | 0.8367, 2.05 |
| six groups alone | 16 | 0.9155, 5.61 | 1.0000, 2.05 | 1.0000, 2.00 | 1.0000, 1.98 |
| both | 16 | 0.9820, 7.30 | 1.0000, 2.02 | 1.0000, 2.02 | 1.0000, 2.00 |

- **Each change is of its own queries**, and neither does the work of
  the other. Two groups find 0.8617 between three centres in one
  segment; four find what six do here, and fewer on small indexes.
- **At ten million the change costs less than was measured before**: in
  one segment 6.95 to 12.13 ms for queries unlike the records, and 1.26
  to 1.36 for near ones, where the engine that ran first gave 7.88 and
  23.25. In four segments 16.21 to 23.80, found 0.8694 to 0.9775.
- **Two and eight segments of ten million, in the engine**: 0.9683 and
  0.9708 for 0.95, 25.89 and 40.32 ms, and 0.9950 and 1.0000 for 0.99,
  66.05 and 88.47 ms, for queries unlike every record. Between two and
  three centres they find 0.9975 or more.

Rejected:

- **A lesser least share.** Nine tenths of it take 21.31 ms where the
  whole takes 23.80 in four segments of ten million, and find 0.9525,
  which is no margin.
- **First groups that are read two by two while they change what was
  found.** They find as much from fewer records and take longer, 0.51 to
  0.60 ms where six at once take 0.45: the threads meet more often.

**What the processor counts.** The same rules by `perf_event_open`, read
before and after each search in every thread, the program and the kernel,
with queries of seeds not used before (81 and 82), on the six fast cores
of an i7-12700H and their twelve threads; `counters/` and
`programs/src/bin/count.rs` of the same directory. One segment, `cosine`,
0.95. The cycles are of all threads; the misses are of the last cache:

| records | queries | rule | found | p50 ms | records read | million cycles | cycles a record | misses a record |
|---|---|---|---|---|---|---|---|---|
| 1M | unlike, 100 | neither | 0.9560 | 1.00 | 48579 | 37.39 | 770 | 11.05 |
| 1M | unlike, 100 | both | 1.0000 | 1.72 | 83493 | 64.69 | 775 | 10.92 |
| 1M | unlike, 100 | nine tenths | 0.9980 | 1.24 | 62373 | 49.03 | 786 | 10.89 |
| 1M | near, 40 | neither | 1.0000 | 0.32 | 1448 | 3.26 | 2255 | 9.94 |
| 1M | near, 40 | both | 1.0000 | 0.39 | 5985 | 7.16 | 1197 | 5.45 |
| 1M | near, 40 | two by two | 1.0000 | 0.45 | 4098 | 5.47 | 1335 | 5.32 |
| 10M | unlike, 80 | neither | 0.9475 | 5.94 | 297929 | 284.53 | 955 | 12.65 |
| 10M | unlike, 80 | both | 1.0000 | 14.93 | 650065 | 614.94 | 946 | 12.34 |
| 10M | unlike, 80 | nine tenths | 0.9875 | 10.86 | 422736 | 403.44 | 954 | 12.51 |
| 10M | near, 20 | neither | 1.0000 | 1.14 | 4151 | 10.77 | 2594 | 31.75 |
| 10M | near, 20 | both | 1.0000 | 1.34 | 16450 | 18.92 | 1150 | 15.38 |
| 10M | near, 20 | two by two | 1.0000 | 1.54 | 11323 | 14.82 | 1309 | 17.05 |

- **The rule reads more records and each costs the same**: what it takes
  more for queries unlike the records is the records, and not worse use
  of the processor. So only fewer records, or fewer bytes of each, make
  it faster.
- **A record comes whole from the memory.** About 12 misses of 64 bytes
  are the 768 bytes of its integers.
- **The second thread of a core adds little.** One thread takes
  321 cycles a record, one on each of six cores 458, and two on each 808:
  p50 5.61, 1.98 and 1.95 ms at a million, and 13.88 and 12.42 ms at ten
  million with six and twelve.
- **First groups read two by two take fewer cycles and longer**, which
  is the meeting of the threads said above. They would serve a machine
  with many searches at once better than one search; that was not
  measured.
- **On the passages the rules read the same records**, 703 to 720 cycles
  each, so neither change costs the real queries anything there. In this
  index a width of 1.2 raises the Portuguese of others from 0.9587 to
  0.9753 for a third more cycles, 151.08 to 200.92 million.
- In 16 segments of a million the two changes take 47.71 million cycles
  for near queries where neither takes 43.31: most is what each segment
  costs before its records.

The rule stays: nine tenths of the least share are faster here too, and
for queries unlike the records find less than the whole in every layout
measured.

**What the groups are drawn as moves the result of real queries.** The
groups begin from records drawn at random. The same million passages in
eight drawings of one segment, four of them with the trial below:

| queries | found, mean | worst | best | records read |
|---|---|---|---|---|
| of the collection, 238 | 0.9890 | 0.9849 | 0.9929 | 114930 |
| Portuguese, 68 | 0.9693 | 0.9544 | 0.9809 | 410151 |
| source code, 198 | 0.9683 | 0.9652 | 0.9737 | 190593 |
| Portuguese, others, 150 | 0.9719 | 0.9627 | 0.9787 | 362069 |
| Spanish, 149 | 0.9548 | 0.9221 | 0.9711 | 326412 |

So a figure of one index is of its drawing, and 0.95 is held as a mean
over drawings and not in each. Of what was tried for it none is taken:

| rule | Spanish, mean and worst | records read |
|---|---|---|
| as it is | 0.9548, 0.9221 | 326412 |
| a width of 1.2 | 0.9646, 0.9463 | 374186 |
| an end after two steps | 0.9695, 0.9302 | 451296 |

A width of 1.2 of what was measured, with the least share as it is,
takes 2.05 ms for the queries of the collection where it took 1.40, for
0.9899 where it found 0.9895. Who needs more asks for 0.97.

**In a collection of uneven topics one group is the rest of them.**
Twelve indexes of 20,000 records about 200 centres, the size of each as
one over its rank and its noise 0.15 to 0.6. Queries between two and
between three centres find 0.927 and 0.903 in one segment, the worst
index 0.8275 and 0.6950, and 0.977 and 0.980 in four, 0.998 or more in
16. What is missed is in one group of 1,700 to 2,500 records: the means
are drawn from the records, so a small topic has none, and the records
of all such are put together about a mean that is of none. Neither
twelve first groups nor a greater least share finds them. Tried: to move
the means that serve least to the groups that are farthest from their
records, in the first five rounds. A near query then reads 4,227
records where it read 8,150, and those between centres find no more,
since there are more topics than groups. On passages and word vectors it
changes what is found by less than a drawing does and reads no less, so
it is not taken. It is the first thing to try if a real collection is
seen to be so.

## An exact search in place of the last steps

Where a query of another domain reads most of an index, a search for 0.99
takes as long as the exact one. Tried in a prototype, 2026-12-31, in 16
segments of passages by `cosine`: once the groups that may hold a record
have a share of all the records, all of them are read at once, or all
that is left of the index, which makes the result exact. For 0.99, p50
and p99 in ms, in `build/bench-recall-runs/l2/fall`:

| queries | in steps | all that may, at 0.3 | all that is left, at 0.3 | exact |
|---|---|---|---|---|
| of the collection, 238 | 10.60, 26.36 | 10.66, 24.27 | 10.65, 24.31 | 23.08, 23.95 |
| Portuguese, others, 150 | 22.53, 26.09 | 21.08, 24.57 | 23.22, 24.37 | 22.56, 23.60 |
| Spanish, 149 | 24.38, 26.21 | 22.59, 24.16 | 23.40, 24.67 | 22.54, 23.48 |

**Rejected**: it gains 2 ms at the most, and for 0.95 it makes the median
of the queries in Portuguese 13.83 or 22.56 ms where it is 9.67. The
steps cost little; what takes the time is that most of the records may be
among the nearest.

## What was not measured

Two to eight segments with passages, and records whose lengths differ that
are not made by the bench.

## The answers that a search is held to (2027-01-01)

Until `5bf9d49` the exact answers of `make bench-recall` and of `make
bench` were those of a search with the integers, of the same index. An
error of the integers was then in both, and there was one: with `l2`
the k-th record found bounded them by the square of its distance
([search.md](../architecture/search.md)). The answers are now of the
vectors alone, and some are held to every record scored by hand.

**What was measured with `l2` before stands.** The error lost a record
only where a distance is below 1. A million passages by `l2` have their
ten nearest 7.861 to 20.117 away: for the 803 queries of the five sets
0.4.1, the corrected search and one without the integers give the same
records. The records of the bench are farther apart still. Of 100,000
records (`build/bench-recall-runs/review`), 200 queries of the seed 0,
found `anywhere` and p50 in ms with the corrected search:

| records | segments | recall 0.95 | recall 0.99 |
|---|---|---|---|
| `l2` | 1 | 0.989, 0.65 | 0.999, 0.70 |
| `l2` | 16 | 0.999, 1.72 | 1.000, 1.97 |
| `l2`, `NORMS=4` | 1 | 1.000, 3.26 | 1.000, 3.28 |
| `l2`, `NORMS=4` | 16 | 1.000, 3.96 | 1.000, 4.03 |
| `dot`, `NORMS=4` | 1 | 0.999, 0.24 | 1.000, 1.19 |
| `dot`, `NORMS=4` | 16 | 0.989, 1.78 | 1.000, 2.93 |

The records of `NORMS` are others than before: their lengths have
numbers of their own, so that the directions are those of `NORMS=1`, and
their directory is named `-lengthsS` in place of `-normsS`.

Not done: the steps computed by the bench still take the numbers of the
rule (the width, the first step, the end) from the engine. Those of
`tests/search_groups.rs` are written there.

The column `taken by the table` of the runs until `287d594` was what the
rule begins with, the least of 6 groups and the most of `dot` included.
It is `begins with` since, beside `the table says`, which is the table
alone, and `width`, which is that of the engine.
