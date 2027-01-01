---
title: The search
last-verified: 2027-01-01
sources: docs/format.md, src/search/, tests/oracle_search.rs, tests/search_int8.rs
status: current
---

# The search

What was chosen for the exact search on 2026-12-06, and why. All of it
waits for review.

- **A score is binary32, in 16 partial sums.** aildb in AIL added the
  products of a score one after another, which no compiler may turn
  into vector instructions, since it changes the sum. Sixteen partial
  sums that are added in fixed pairs are a definition that a loop on
  vector registers computes as it stands, so the score has the same
  bits in a debug build, a release build and on another processor,
  and `tests/oracle_search.rs` can compute it apart. Binary32 because
  the vectors are binary32 and LanceDB computes so; the difference
  from binary64 is about 1e-7.
- **The distance, not its square, is the score of `l2`.** The order
  is that of the sums before the root, so two records whose roots
  round to one number are still in the order of their sums.
- **Two scales of `l2` are in one search, and were mixed once**
  (2027-01-01). Records are ordered by the square of the distance and
  the integers bound the distance itself. From 0.3.0 to 0.4.1 what the
  groups read first had found bounded the integers of the others by the
  square: below 1 the square is the lesser, and a nearest record could
  be left out of an exact search. No test had seen it, since their
  distances were more than 1, where the square only lets more be
  scored. `groups_with_integers_find_the_nearest_at_every_distance`
  scales its records from 0.05 to 30 and scores every one by hand.
- **A zero of either sign is one score.** A product of -0 would
  otherwise be ordered before one of +0 by the bits alone.
- **The integers of 8 bits give bounds, not an approximation.** The
  open item of aildb in AIL was to scan integers and score the best
  again, and to measure what is lost. Here the error of an integer is
  bounded, half a step, so the search knows which records cannot be
  in the result and scores every other one from its vector: nothing
  is lost and the result has the same bits. What it costs is that a
  query whose nearest records are many and close reads many vectors;
  step 9 measures it. One scale for a segment, the largest magnitude,
  is the simplest that is sound; a scale for each dimension, or one
  that cuts off a few large elements, would make the bounds tighter
  and is not tried.
- **The integers are asked for, `build --int8`.** They make the file
  a quarter larger, and what they gain is not measured yet.
- **A filter reads the record.** Records are rows, so a filter costs
  a read of every record it tests; the scan reads no record when
  there is no filter.
- **Tasks of 4096 records.** Each thread keeps its nearest and the
  threads' are merged; the order by score and then by place makes the
  result that of one thread.
- **The key of a filter ends at the first of `=`, `<`, `>`, `^`.** A
  key with one of them cannot be asked for; no quoting was added.
- **`--data` prints `null` for data that are not UTF-8.** Data that
  are not text, an image for one, come with step 5, which is to say
  how they are given back.

## Groups (2026-12-06)

- **A flat list of groups, not a tree.** aildb in AIL had a tree of
  groups. With the square root of the records as the number of groups
  a search ranks them all, which at 1,000,000 records is 1,000 means,
  less than one group of records; a tree is not needed for that.
- **The records are written in the order of their groups.** A group
  is then one run of the file, which a cold search reads in one
  piece, and the part needs no list of records.
- **The bound holds for the three measures.** A product with a record
  is at most the product with the mean and the length of the query
  times the radius, so the product and the cosine have a bound as the
  distance has. For the product it seldom leaves a group out, since a
  long vector far away can win.
- **`--recall` reads a table that `build` measured.** A number of
  groups means another share of the result in every index; the table
  is the share that each number found for 64 records of the segment
  as queries and their ten nearest. It says nothing certain of a
  query unlike the records, which the documents say.
- **`--recall` reads on by what the query found** (2026-12-06). The
  table is measured with records as queries, so it gives the fewest
  probes that serve such a query, and a query unlike the records, as
  one in a person's words is, found less: 0.82 of the ten nearest of
  the corpus `ail`. After the groups of the table a search now reads
  every group in which a record as far before its mean, by the share
  of the radius, as the records found are before theirs would be
  among the nearest (`docs/format.md`, "What a search may leave
  out"). The share is measured in the query itself, so nothing is
  added to the file and no number is chosen. The groups of the table
  are read whole first, which makes the choice the same on every
  thread. `--probes` stays a number of groups and nothing more.
  Rejected: the mean itself as the bound of a group, which read no
  group more, since the nearest records of a group lie well before
  its mean; the share of the nearest record alone, which found less
  than the greatest share of the `k` found (0.445 against 0.515 of
  the queries anywhere of `make bench N=100000` in 16 segments); a
  table measured with queries made of two records, which asks for
  two probes where such a query needs many; and a share kept in the
  file for each value of `recall`, which a measurement with records
  as queries would again set to the least. What it leaves: where the
  groups of a segment are fewer than the clusters of its records, as
  in the 16 segments of `make bench`, the means say little and the
  search still misses records, though fewer. Waits for review.
- **With `l2` the order of the means misleads** (2026-12-07). A
  product with the mean of a group is the mean of the products with
  its records; a squared distance to it is not the mean of theirs,
  which has the squared distance of each record from its mean added.
  So a group that is spread wide, as the groups of the vectors of
  `make bench` are with `l2`, has a mean that is near queries its
  records are far from, and a search by `recall` of queries unlike
  the records found 0.115 of the ten nearest at 100,000 records.
  Rejected after a trial: the order by the squared distance of the
  mean and the squared radius, which found more with few probes and
  less with many, since the wide groups hold most of the nearest
  and came last: the radius is of the farthest record, which a few
  strays make large.
- **With `l2` a search by `recall` adds the spread of a group**
  (2026-12-07). What is missing from the mean is the mean squared
  distance of the records of the group from it. The file does not
  have it, so the search computes it from 2 records of each group,
  the same for every query, and expects a record at the squared
  distance of the mean plus that (`docs/format.md`). The groups of
  the table are still those of the nearest means, as the table was
  measured, so what they give bounds little; the others are read in
  the order of what is expected of them, in steps of 8, 16, 32 groups
  and so on, each chosen by the records found before it. Found:
  0.895 of the ten nearest where it was 0.115, reading 0.065 of the
  records where it read 0.021 (`docs/performance.md`; the shares
  read are of a run that counted them and was not kept). Rejected
  after trials on that bench: the least a record can have for any
  distance from its mean up to the radius, which found all and read
  0.38 of the records; that with the least distance taken from the
  records found, 0.956 for 0.155; the order of what is expected for
  the groups of the table too, which lost queries like the records
  in 16 segments (0.889 from 1.000), where a group has the records
  of many centres and those of one are far nearer than the others;
  steps of 8 groups each, which took 648 ms a search in 16 segments;
  the steps for `cosine` too, which found less there (0.430 from
  0.515). 4 records for the spread cost a query like the records
  1.7 ms where 2 cost 1.3 ms and none 0.8 ms. What it leaves: in 16
  segments it finds 0.909 and is slower than the exact search under
  WSL 2 and as slow on Windows without it (2026-12-09), since most
  groups are read; and the spread would be exact, and free for
  a search, as a number of the groups part, which it is since
  2026-12-09 (below). Waits for review.
  Changed 2026-12-31: the steps are those of `cosine` and `dot`, and
  the share is taken wider and measured again before each
  ([page](../testing/recall-width.md)); the spread stays.
- **The spread is a number of the groups part** (2026-12-09), the
  mean of the squared distances of every record of a group from its
  mean, which `build` has when it computes the radius. A search
  reads it where it computed one from 2 records: 0.98 ms against
  1.31 ms at the median of `make bench MEASURE=l2` on a machine that
  is no virtual one, and in 16 segments 2.34 ms against 4.68 ms,
  faster than the exact search there (5.26 ms), for 0.855 of the ten
  nearest where the spread of 2 records found 0.909
  (`docs/performance.md`). The format is not fixed before the first
  release, so the part was changed and the version was not: a file
  with groups that was written before is refused, and is built
  again. `check` computes the spread again and accepts a thousandth
  of difference, since the sum is taken in runs whose order a
  reader need not know. Rejected after a trial that day: the groups
  of `--probes` and of the table in the order of the squared
  distance of the mean plus the spread, with the table measured so.
  It found 0.861 of the ten nearest where the order of the means
  finds 0.888, and in 16 segments 0.481 where that finds 0.855, with
  0.984 of the queries like the records where that finds all: the
  groups of the table are read whole, and those whose records are
  expected nearest on the whole are not those that hold the nearest
  few. So `--probes` and the table stay in the order of the means.
- **A segment that is appended has the groups of the index**
  (2026-12-09): `count_within`, the square root of the records of
  the index with it, groups of 16 records at the least, never fewer
  than its own square root. A segment of a sixteenth of the records
  had a quarter of the groups, fewer than its records have clusters,
  and a search by `recall` of queries unlike the records found 0.515
  of the ten nearest in 16 segments where one segment finds 0.934;
  it finds 0.837, with `l2` 0.925 from 0.855 and with `dot` 0.836
  from 0.694 (`docs/performance.md`). `aildb index` and the bench
  ask it; `build -g` and a compaction write one segment and are as
  they were. The groups of the segments are ranked on the threads
  of rayon, one segment a task, without which the means of 16
  segments cost an exact search 1.9 ms of 100,000 records. Tried
  and not taken: 316 groups in every segment, which found 0.933 but
  is not what an append can know of the records to come; means that
  the segments share were not tried, since a part has the means of
  its own records and the format has no place for others.
- **`check` computes every distance to a mean.** A radius that is too
  small makes an exact search wrong without any sum being wrong, so
  it is checked from the vectors.
- **The means are found on a sample** of 64 records a group, in 8
  rounds, with numbers that are the same on every run: the same input
  gives the same file. Not tried: more rounds, another start.
- **A compaction makes the groups again**, with the square root of
  the records that are left, whatever number the index was built
  with.
- **A least score is asked for, and is no part of a search**
  (2026-12-14): `search::at_least` leaves out of what a search found
  the records below a score, `--min-score` of `aildb search` and
  `min_score` of the MCP tool. A search gives the nearest records
  whatever their scores, and a question that nothing answers has a
  result too. It is applied to the records that were found, so the
  result is the nearest `k` of at least that score, the same as a
  search that scored only those; `Query` keeps its fields, which
  programs build by name. No score is the default: what a score
  means differs from model to model and from collection to
  collection, and the validation of 0.3.1 found questions without
  an answer whose first score was above that of right answers. It
  is refused for `l2`, whose scores are distances: a most distance
  would be another option, which nothing asked for. Waits for
  review.
