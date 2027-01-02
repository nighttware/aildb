---
title: Many searches at once
last-verified: 2027-01-01
sources: src/search/mod.rs, src/search/groups.rs
status: current
---

# Many searches at once

Threads of one process that each search as soon as their last search
ended, on one pool of workers: 400 queries, half near a mean of a group
and half unlike every record, `recall` 0.95, `cosine`, 768 dimensions,
one segment. A program outside the repository, 2026-12-31, on a 12th Gen
Intel Core i7-12700H with 20 threads; 1.2 s for each cell at a million
records and 1.5 s at ten million, the file in memory. The results are in
`build/bench-recall-runs/readers`.

- **With 20 workers a million records give 963 searches a second to one
  reader and 1,815 to eight.** More readers give no more: 1,884 with 32,
  and the p99 goes from 31.68 ms to 341.54. A program that serves many
  should let about eight search at once and have the others wait.
- **A pool of one worker gives 459 and one of four 1,015** to one reader.
- **The groups ranked by all the threads cost nothing under load**: with
  8 and with 20 workers and any number of readers there are up to 11 of
  100 more searches a second than with one thread for each segment, and
  never fewer. With one reader they are 963 against 895. At ten million,
  the two in turns with the file in memory, 191 against 182 with one
  reader and 234 against 232 with eight. So `cd33574` stays.
- **The loops of [reading-integers.md](reading-integers.md) give 1.7 to
  3.2 times as many searches a second** at a million records: 1,815
  against 1,046 for eight readers and 20 workers, 459 against 171 for
  one reader and one worker.

At ten million, 20 workers, a file in memory: 191 searches a second for
one reader, 234 for eight, 238 for 32, with a p99 of 35.99, 363.38 and
1604.57 ms.

## Queries that arrive at a rate

The readers above ask again as soon as they are answered, so that they
slow down with the engine. Here queries arrive at random at a rate, and
at most so many are searched at once, the others waiting in their order;
the same arrivals for each limit of a rate, 10 s at a million records and
20 s at ten million. `92a5b56`, one segment, `recall` 0.95, 20 workers,
2026-12-31, in `build/bench-recall-runs/readers/arrive`; the total is
from the arrival to the answer:

| records | a second | at once | waits, p50 ms | searched, p99 ms | total p50 ms | total p99 ms | answered a second | processor |
|---|---|---|---|---|---|---|---|---|
| 1M | 1,000 | 1 | 1403.57 | 5.14 | 1405.69 | 2714.69 | 775 | 835% |
| 1M | 1,000 | 8 | 0.07 | 16.03 | 2.29 | 18.66 | 986 | 1055% |
| 1M | 1,000 | no limit | 0.06 | 13.49 | 1.54 | 13.90 | 986 | 895% |
| 1M | 1,700 | 8 | 2.68 | 15.89 | 7.16 | 35.18 | 1693 | 1531% |
| 1M | 1,700 | 16 | 0.22 | 35.25 | 5.29 | 43.06 | 1693 | 1535% |
| 1M | 1,700 | no limit | 0.07 | 141.84 | 3.71 | 141.98 | 1692 | 1544% |
| 1M | 1,850 | 8 | 183.00 | 16.74 | 186.99 | 262.02 | 1816 | 1654% |
| 1M | 1,850 | 16 | 50.72 | 40.44 | 60.45 | 195.97 | 1849 | 1692% |
| 1M | 1,850 | no limit | 0.08 | 3985.02 | 6.61 | 3985.14 | 1846 | 1701% |
| 10M | 120 | 8 | 0.14 | 83.97 | 7.89 | 84.07 | 119 | 924% |
| 10M | 120 | no limit | 0.13 | 90.22 | 8.05 | 90.33 | 119 | 936% |
| 10M | 160 | 8 | 0.25 | 144.33 | 19.07 | 179.30 | 163 | 1351% |
| 10M | 160 | no limit | 0.11 | 889.01 | 15.80 | 890.51 | 163 | 1384% |
| 10M | 200 | 8 | 76.63 | 163.35 | 117.36 | 520.94 | 193 | 1658% |
| 10M | 200 | no limit | 0.12 | 9967.00 | 28.21 | 9967.08 | 189 | 1692% |

- **A limit is of use from eight or nine tenths of what the machine can
  answer.** Below that no query waits long and no limit is as good.
- **Without a limit some searches do not end while others come**, it
  seems since the workers take the tasks of the newer ones first: the p99
  at ten million is 890 ms at 160 a second, 718 at 180, 9,967 at 200 and
  12,609 at 220. With eight at once it is 179, 721, 521 and 615 ms, and
  the median is 19 to 444 ms where it is 16 to 31.
- **Eight to sixteen at once**: one or two leave a part of the processor
  unused, and four answer fewer at a million records.
- The engine has no such limit and a program that serves many sets its
  own; `aildb mcp` answers one request at a time.

**Since the share has a least value the machine answers fewer such
queries** (`188a9d7`, 2027-01-01, in `build/bench-recall-runs/apart`).
Half of the queries of this test are unlike every record, and those read
about twice as much. One segment, as above:

| records | a second | at once | total p50 ms | total p99 ms | answered a second |
|---|---|---|---|---|---|
| 10M | 120 | 8 | 849.07 | 2211.78 | 107 |
| 10M | 120 | 16 | 440.54 | 1949.90 | 109 |
| 10M | 120 | no limit | 44.39 | 11501.44 | 111 |
| 10M | 200 | 8 | 5738.42 | 12291.35 | 121 |
| 10M | 200 | no limit | 5049.60 | 31860.35 | 121 |
| 1M | 1,000 | 8 | 127.80 | 212.26 | 975 |
| 1M | 1,000 | 16 | 63.44 | 129.46 | 986 |
| 1M | 1,000 | no limit | 12.36 | 3255.56 | 985 |
| 1M | 1,500 | 8 | 2485.41 | 5140.92 | 987 |
| 1M | 1,500 | no limit | 2311.51 | 14641.12 | 1005 |

- **About 121 a second at ten million where it was 193, and 1,000 at a
  million where it was 1,849.** Where more arrive than that, the queue
  grows for as long as they do, with any limit.
- What a limit is for is as before: near what the machine can answer, 8
  to 16 at once make the p99 a fifth or less, and the median longer.

Not measured: readers that are processes, each with a pool of its own,
as several `aildb search` are.
