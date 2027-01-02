---
title: The bench at 0.5.0
last-verified: 2027-01-01
sources: benches/search.rs, benches/recall.rs, docs/performance.md
status: current
---

# The bench at 0.5.0

`docs/performance.md` has every table that `make bench` printed on
2027-01-01 at the revision `b68dc99`, rustc 1.101.0, a 12th Gen Intel
Core i7-12700H with 20 threads and 61 GB of memory, Linux 7.0, from
10,000 to 10,000,000 records. This page has what they are against those
of 0.4.1 ([bench-0.4.1.md](bench-0.4.1.md)), on the same machine, and
what `make bench-recall` printed after them at the same revision.

- **The tables of 0.5.0 took the place of the first ones and of those of
  2026-12-09** in `docs/performance.md` (2027-01-01), so that what it
  says of this machine is of the engine as it is. What was measured
  before and after a change, and on Windows and under WSL 2, stays with
  its day. Chosen by the agent, to be reviewed.
- **An exact search with groups takes three quarters of the time at a
  million records and less at the other sizes**: 22.65 ms where it took
  29.82, and 179.09 where it took 286.68 at ten million. It is the loop over the integers
  ([reading-integers.md](reading-integers.md)).
- **`recall 0.95` finds 0.95 or more at each size**, for queries unlike
  every record too: 0.998 at a million and 0.953 at ten million, where
  0.4.1 found 0.910 and 0.794. At ten million the median is 2.70 ms
  where it was 4.87 and the 99th percentile 37.67 where it was 17.73:
  the queries that missed records are the ones that now read more. In
  16 segments of ten million the median is 15.59 ms where it was 8.62.
- **A build with groups takes half the time**, 23.1 s where it took
  45.8 at a million records and 562.7 s where it took 1229.6 at ten
  million.
- **A median of `make bench` is of two kinds of queries.** Half of them
  are near a centre, and the search ends early for those, the exact one
  too where there are groups. The table below has the two apart.
- **The exact search of a plain index is not told apart from before.**
  At a million records it took 84.96 ms, where it took 70.30 at 0.4.1
  and 85.73 on 2026-12-09; at 100,000 two runs had 7.68 and 7.69 ms and
  the third 9.16. Why was not looked for.
- **In `make bench-recall` at ten million the index of one segment took
  216.28 ms for an exact search and the compacted one 179.85**, of the
  same records; `make bench` had 179.09. Why was not looked for, so a
  difference of a fifth between two files of that size says nothing.
- **The bench keeps the plain index no longer than it needs it**
  (2027-01-01, `b68dc99`), 31 GB at ten million records, of the 220 GB
  that were free. `make bench-recall` of ten million leaves 139 GB in
  `build/bench-recall`.

## Against 0.4.1

Of the first run of each size; int8 and groups, one segment:

| records | search | p50 ms, 0.4.1 | 0.5.0 | p99 ms, 0.4.1 | 0.5.0 | found anywhere, 0.4.1 | 0.5.0 |
|---|---|---|---|---|---|---|---|
| 10,000 | exact | 0.52 | 0.22 | 1.05 | 0.35 | all | all |
| 10,000 | recall 0.95 | 0.18 | 0.13 | 0.43 | 0.24 | 0.972 | 0.999 |
| 100,000 | exact | 3.39 | 1.96 | 4.91 | 3.02 | all | all |
| 100,000 | recall 0.95 | 0.49 | 0.31 | 1.29 | 0.71 | 0.934 | 1.000 |
| 1,000,000 | exact | 29.82 | 22.65 | 33.20 | 24.59 | all | all |
| 1,000,000 | recall 0.95 | 1.72 | 0.98 | 4.94 | 4.40 | 0.910 | 0.998 |
| 10,000,000 | exact | 286.68 | 179.09 | 306.86 | 185.22 | all | all |
| 10,000,000 | recall 0.95 | 4.87 | 2.70 | 17.73 | 37.67 | 0.794 | 0.953 |

## The two kinds of queries apart

`make bench-recall N=1000000 CENTRES=1024 QUERIES=200` and
`make bench-recall N=10000000 CENTRES=4096 QUERIES=200`, the seed 0. The
times are computed from the lines of each query that the run wrote, 200
of each kind, two of each query; in
`build/bench-recall-runs/1000000-768-1024-cosine-1798841116-s0` and
`10000000-768-4096-cosine-1798843500-s0`:

| records | index | search | near, p50 ms | p99 ms | found | anywhere, p50 ms | p99 ms | found |
|---|---|---|---|---|---|---|---|---|
| 1,000,000 | 1 segment | exact | 0.94 | 1.92 | 1.000 | 19.51 | 21.06 | 1.000 |
| 1,000,000 | 1 segment | recall 0.95 | 0.59 | 0.87 | 1.000 | 2.01 | 3.81 | 0.998 |
| 1,000,000 | 1 segment | recall 0.99 | 0.62 | 0.86 | 1.000 | 3.34 | 6.14 | 1.000 |
| 1,000,000 | 16 segments | exact | 6.09 | 7.15 | 1.000 | 22.37 | 23.71 | 1.000 |
| 1,000,000 | 16 segments | recall 0.95 | 2.63 | 3.47 | 1.000 | 7.89 | 12.20 | 0.984 |
| 1,000,000 | 16 segments | recall 0.99 | 3.29 | 6.14 | 1.000 | 11.96 | 16.88 | 1.000 |
| 1,000,000 | 16 compacted | exact | 0.80 | 1.70 | 1.000 | 19.48 | 20.49 | 1.000 |
| 1,000,000 | 16 compacted | recall 0.95 | 0.57 | 0.78 | 1.000 | 2.04 | 4.66 | 0.998 |
| 1,000,000 | 16 compacted | recall 0.99 | 0.61 | 0.98 | 1.000 | 3.27 | 6.71 | 1.000 |
| 10,000,000 | 1 segment | exact | 6.04 | 8.53 | 1.000 | 218.57 | 225.06 | 1.000 |
| 10,000,000 | 1 segment | recall 0.95 | 2.21 | 2.84 | 1.000 | 11.76 | 52.65 | 0.953 |
| 10,000,000 | 1 segment | recall 0.99 | 2.26 | 3.10 | 1.000 | 41.44 | 90.73 | 1.000 |
| 10,000,000 | 16 segments | exact | 55.56 | 65.66 | 1.000 | 232.24 | 238.93 | 1.000 |
| 10,000,000 | 16 segments | recall 0.95 | 9.45 | 12.07 | 1.000 | 64.13 | 116.44 | 0.973 |
| 10,000,000 | 16 segments | recall 0.99 | 20.13 | 59.79 | 1.000 | 123.64 | 177.59 | 0.999 |
| 10,000,000 | 16 compacted | exact | 4.78 | 7.41 | 1.000 | 181.33 | 186.30 | 1.000 |
| 10,000,000 | 16 compacted | recall 0.95 | 2.05 | 2.78 | 1.000 | 12.76 | 36.16 | 0.983 |
| 10,000,000 | 16 compacted | recall 0.99 | 2.16 | 2.82 | 1.000 | 33.20 | 73.74 | 0.999 |

## What `make bench-recall` printed

At a million records:

| index | search | p50 ms | p99 ms | found near | found anywhere | records read | scored |
|---|---|---|---|---|---|---|---|
| 1 segment | exact | 18.63 | 20.96 | 1.000 (1.000 to 1.000) | 1.000 (1.000 to 1.000) | 502295 | 1332 |
| 1 segment | recall 0.95 | 0.84 | 3.70 | 1.000 (1.000 to 1.000) | 0.998 (0.995 to 1.000) | 41763 | 1010 |
| 1 segment | recall 0.9 | 0.73 | 2.70 | 1.000 (1.000 to 1.000) | 0.991 (0.975 to 1.000) | 25774 | 1008 |
| 1 segment | recall 0.97 | 0.90 | 4.62 | 1.000 (1.000 to 1.000) | 1.000 (1.000 to 1.000) | 56848 | 1010 |
| 1 segment | recall 0.99 | 0.98 | 5.92 | 1.000 (1.000 to 1.000) | 1.000 (1.000 to 1.000) | 73603 | 1010 |
| 16 segments | exact | 21.52 | 23.60 | 1.000 (1.000 to 1.000) | 1.000 (1.000 to 1.000) | 574198 | 1008 |
| 16 segments | recall 0.95 | 3.51 | 11.62 | 1.000 (1.000 to 1.000) | 0.984 (0.972 to 0.994) | 118336 | 858 |
| 16 segments | recall 0.9 | 3.04 | 9.08 | 1.000 (1.000 to 1.000) | 0.935 (0.915 to 0.955) | 61405 | 854 |
| 16 segments | recall 0.97 | 4.78 | 15.07 | 1.000 (1.000 to 1.000) | 0.996 (0.990 to 1.000) | 163497 | 859 |
| 16 segments | recall 0.99 | 6.15 | 15.76 | 1.000 (1.000 to 1.000) | 1.000 (1.000 to 1.000) | 217481 | 860 |
| 16 compacted | exact | 18.86 | 20.41 | 1.000 (1.000 to 1.000) | 1.000 (1.000 to 1.000) | 501577 | 1336 |
| 16 compacted | recall 0.95 | 0.79 | 3.82 | 1.000 (1.000 to 1.000) | 0.998 (0.995 to 1.000) | 42280 | 1029 |
| 16 compacted | recall 0.9 | 0.76 | 3.13 | 1.000 (1.000 to 1.000) | 0.982 (0.956 to 0.996) | 25235 | 1026 |
| 16 compacted | recall 0.97 | 0.87 | 5.75 | 1.000 (1.000 to 1.000) | 1.000 (1.000 to 1.000) | 58413 | 1029 |
| 16 compacted | recall 0.99 | 1.07 | 6.66 | 1.000 (1.000 to 1.000) | 1.000 (1.000 to 1.000) | 76949 | 1029 |

At ten million:

| index | search | p50 ms | p99 ms | found near | found anywhere | records read | scored |
|---|---|---|---|---|---|---|---|
| 1 segment | exact | 216.28 | 223.57 | 1.000 (1.000 to 1.000) | 1.000 (1.000 to 1.000) | 5079641 | 2839 |
| 1 segment | recall 0.95 | 2.84 | 44.66 | 1.000 (1.000 to 1.000) | 0.953 (0.912 to 0.985) | 338405 | 2304 |
| 1 segment | recall 0.9 | 2.64 | 19.67 | 1.000 (1.000 to 1.000) | 0.929 (0.884 to 0.967) | 172692 | 2299 |
| 1 segment | recall 0.97 | 3.91 | 59.49 | 1.000 (1.000 to 1.000) | 0.959 (0.925 to 0.988) | 447452 | 2305 |
| 1 segment | recall 0.99 | 6.44 | 88.34 | 1.000 (1.000 to 1.000) | 1.000 (1.000 to 1.000) | 925690 | 2316 |
| 16 segments | exact | 229.18 | 238.86 | 1.000 (1.000 to 1.000) | 1.000 (1.000 to 1.000) | 6027248 | 2114 |
| 16 segments | recall 0.95 | 19.28 | 115.57 | 1.000 (1.000 to 1.000) | 0.973 (0.959 to 0.984) | 1092758 | 1847 |
| 16 segments | recall 0.9 | 10.76 | 52.28 | 1.000 (1.000 to 1.000) | 0.891 (0.866 to 0.915) | 375783 | 1834 |
| 16 segments | recall 0.97 | 31.48 | 127.26 | 1.000 (1.000 to 1.000) | 0.983 (0.973 to 0.991) | 1420534 | 1848 |
| 16 segments | recall 0.99 | 57.29 | 176.25 | 1.000 (1.000 to 1.000) | 0.999 (0.997 to 1.000) | 2736459 | 1872 |
| 16 compacted | exact | 179.85 | 185.68 | 1.000 (1.000 to 1.000) | 1.000 (1.000 to 1.000) | 5060138 | 2807 |
| 16 compacted | recall 0.95 | 2.78 | 32.06 | 1.000 (1.000 to 1.000) | 0.983 (0.965 to 0.996) | 328802 | 2261 |
| 16 compacted | recall 0.9 | 2.43 | 17.64 | 1.000 (1.000 to 1.000) | 0.975 (0.954 to 0.991) | 178346 | 2260 |
| 16 compacted | recall 0.97 | 3.41 | 48.24 | 1.000 (1.000 to 1.000) | 0.986 (0.969 to 0.999) | 450578 | 2261 |
| 16 compacted | recall 0.99 | 6.10 | 69.28 | 1.000 (1.000 to 1.000) | 0.999 (0.997 to 1.000) | 879928 | 2264 |
