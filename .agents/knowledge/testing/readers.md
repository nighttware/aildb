---
title: Many searches at once
last-verified: 2026-12-31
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

Not measured: readers that are processes, each with a pool of its own,
as several `aildb search` are.
