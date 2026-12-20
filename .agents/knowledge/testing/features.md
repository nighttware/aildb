---
title: The two builds of the tests
last-verified: 2026-12-18
sources: Makefile, Cargo.toml, tests/cli_embed.rs, tests/kill_compact.rs, tests/cli_compact.rs
status: current
---

# The two builds of the tests

A test in `tests/` starts the executable that Cargo built for that run
of the tests, with the features of that run. So `make test` runs every
test twice.

- **As it is distributed**, `cargo test`. The executable has no
  engine of the tests and no stop point, and two tests show it:
  `no_fake_engine_without_the_feature` and
  `no_stop_point_without_the_feature`.
- **With `--features fake-embedder,failpoints`.** `fake-embedder`
  compiles `src/embed/fake.rs`, and a model named `fake:<dimension>`
  is that engine; since 2026-12-18 it compiles
  `src/transcribe/fake.rs` too, the engine of speech that a model
  named `fake-speech:` is. `failpoints` compiles `hook::stop`, which ends the
  process where the variable `AILDB_STOP` names a point.

A test that needs a feature is compiled only with it, by
`#[cfg(feature = "...")]`, so it is not counted as passed where it
cannot run.

A test that needs a model file is marked `ignore` and reads
`AILDB_TEST_MODEL`; `make test-model MODEL=FILE` runs those.

The scores and the bounds of a search are also run in a release build,
since the compiler turns their loops into vector instructions there.
