---
title: Distribution
last-verified: 2026-12-19
sources: tools/dist.sh, tools/dist-check.sh, tools/image.sh, Containerfile, .github/workflows/release.yml, docs/install.md, docs/container.md
status: current
---

# Distribution

What was chosen for step 10 on 2026-12-06. It waits for review.

- **The archive for Linux is built in a container.** An executable
  built on the development machine asked for `GLIBC_2.43`, the C
  library of that machine, and would not start on an older system.
  Built on Debian 12 it asked for `GLIBC_2.36`, and did not start on
  Debian 11, Ubuntu 20.04 and 22.04 and Rocky Linux 9, which were
  tried on 2026-12-07. Since that day the build stage is AlmaLinux
  8, with the GCC 13 that system has beside its own and the Rust of
  rustup: the executable asks for `GLIBC_2.28` and starts on all of
  those. Rejected: Debian 11, whose packages are no longer all on
  its servers, so its image did not install a compiler; and a static
  executable with musl, which llama.cpp was not tried with.
- **The C++ library is linked in** (`static-stdcxx`, a feature of
  the crate of llama.cpp), so the executable needs `libc`, `libm`
  and `libgcc_s`, which every system with that C library has.
- **One archive a system, built on that system.** llama.cpp is not
  cross-compiled. For a tag, `release.yml` runs `tools/dist.sh` on a
  machine of each system and keeps the archives as artifacts
  (2026-12-06); it makes no release, which is made by hand. Since
  2026-12-07 it runs too for a pull request that changes what builds
  an archive, so that it is tried before a tag needs it, and its
  machines are five: Linux and macOS for both processors, and
  Windows. Its first run, 47742854232, built the five archives.
  Since 2026-12-19 it runs for a merge into `main` in the place of
  a pull request: a branch that changed `tools/dist.sh` or
  `Containerfile` had the five machines build at each of its
  pushes, for hours of them. What a merge breaks is seen on `main`
  before the tag, and a branch is tried by hand before it.
- **An executable for macOS computes on the card without the
  feature `metal`**: llama.cpp is built with Metal there by itself,
  and the archives of that run listed the device `MTL0` beside the
  processor (2026-12-07).
- **One `Containerfile` for the archive and the image.** The build
  stage takes the features as an argument, and both are built with
  the same ones since the window left the executable (2026-12-06):
  the stage `export` is the archive's executable, the last stage
  the image.
- **The image has git**, which `aildb index` asks for the files of
  a work tree, and lets it read a tree of any owner, since a mounted
  directory is seldom the container's user's.
- **The expected scores of `dist-check` were computed apart**, in
  Python: 0.9 and 0.2 over the square root of 0.86, rounded to
  binary32.
- **The image is checked by `make image-check`** (2026-12-06), which
  is run under another name than `localhost/aildb` (`TAG=`) on the
  development machine, where that name is the image of the engine in
  AIL. Each step is a container of its own, as a user runs the
  image, and git is run by naming it as the entry point.
