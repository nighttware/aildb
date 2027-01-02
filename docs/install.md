# Installing aildb

From the archive of a release and a model file to a directory that is
searched in words. Nothing else is installed: no runtime, no server,
no second program.

## The archive

A release has an archive for each system,
`aildb-<version>-<machine>-<system>.tar.gz`, with a `.sha256` beside
it. In it are the executable `aildb` (`aildb.exe` on Windows),
`LICENSE`, `NOTICE` and `BUILD`, which says the revision it was built
from and the features it has: those of the usual build on every
system, the engine of texts and images, the engine of speech and
the decoders of video.

```
sha256sum -c aildb-0.5.0-x86_64-linux.tar.gz.sha256
tar -xzf aildb-0.5.0-x86_64-linux.tar.gz
aildb-0.5.0-x86_64-linux/aildb --version
```

The executable can be put anywhere; a directory of `PATH` lets it be
typed as `aildb`.

The executable for Linux needs the C library of the system and
nothing else, of the version 2.28 or a later one: Debian 10, Ubuntu
18.10, the systems of Red Hat Enterprise Linux 8 and what came after
each. `make dist-check` says which version the executable asks for.

## A model

aildb computes embeddings with a model file of GGUF
([embedding.md](embedding.md)). One is fetched once, from wherever
its authors publish it, and kept anywhere; nomic-embed-text is the
one the evaluation of this repository uses. Its prefixes are
`search_document: ` and `search_query: `.

## A directory searched in words

```
aildb index ~/projects/mine -m ~/models/nomic-embed-text.gguf \
      --document-prefix "search_document: " --query-prefix "search_query: "
aildb search ~/projects/mine --text "where is the configuration read" -k 5 --data
```

The first command makes `~/projects/mine/.aildb`, which is the whole
index: the model, the prefixes and the list of the files are in it
([index.md](index.md)). A later `aildb index ~/projects/mine`, with
no option, embeds what changed, and a search does that by itself
before it searches.

To change the model, name another: `aildb index ~/projects/mine -m
OTHER.gguf` makes the index anew. In a work tree of git, `.aildb`
and `.aildb.lock` are best named in `.gitignore`.

## The window

aildb has no window. The same is done with the mouse in
`aildb-desktop`, a program of its own that has the engine in it and
is built and installed apart
(https://github.com/nighttware/aildb-desktop).

## The MCP server

```
claude mcp add aildb -- /path/to/aildb mcp -d ~/projects/mine
```

adds the search of the directory to Claude Code; [mcp.md](mcp.md)
has the other clients.

## Built from the sources

With Rust, CMake, a C++ compiler and libclang (a build with
`--no-default-features`, without the engines and the decoders of video,
needs Rust and a C compiler, for Zstandard):

```
make            # target/release/aildb
make test
```

`make dist` writes the archive of the system it is run on into
`build/dist`. On Linux the executable is built in a container of
AlmaLinux 8, so that it runs on systems as old as that, and with the
C++ library linked in; `make dist-check` runs the archive in a
container of that system that has no Rust, no git and no network,
and `IMAGE=NAME make dist-check` in one of another. It refuses an
archive whose `BUILD` does not name the engine of speech and the
decoders of video, and with `SPEECH_MODEL=FILE SPEECH=FILE` it has
the executable hear a WAV file, with `PROJECTOR=FILE` beside
`MODEL` read the scenes of a video of `tests/media`. A check that
is asked for in part is refused before anything is run, with the
status 2: a model of speech without its recording, either without
`MODEL`, a projector without it, and a file that is not there. The
archive it checks is the one of the sources that `make dist` took
out last, by their version and for the machine, whatever other
archives are in `build/dist`; `tools/dist-check.sh ARCHIVE` names
another.

For a tag `v<version>` that is pushed, the workflow
`.github/workflows/release.yml` runs `make dist` on Linux and on
macOS, each for x86-64 and for ARM of 64 bits, and on Windows, and
keeps the five archives, each with its `.sha256`, as artifacts of
the run; it publishes nothing. Each archive is unpacked there and its
executable says its version and its devices, and one for Linux is
run by `make dist-check`. The workflow runs too for what is merged into `main`, and when it
is started by hand, as it is for a branch that is to be tried before
its merge (`gh workflow run release.yml --ref BRANCH`); since
2026-12-19 it runs for no pull request, where five machines built
the archives at every push of a branch that changed what builds one. A job of it builds the feature `metal` on a machine of Apple
and runs the tests of `aildb embed` with it; no archive has that
feature. Another, `elsewhere`, takes each archive for macOS to a
runner that did not build it and has no sources, for ARM one of
macOS 15 too, an older system than the one that built it: there its
SHA-256 is compared, the
executable says its version and its devices, and with the GGUF of
nomic-embed-text v1.5 of 4 bits, which is fetched, it indexes three
files and finds one of them by words, on the processor and on the
card of the runner.

### A processor without AVX2

A search with a vector, `build`, `compact` and all that needs no model
run on every x86-64: the scores are computed with AVX2 where the
processor has it and without it where it has not, and are the same.

The engine of the models, llama.cpp and whisper.cpp, is compiled for
AVX, AVX2, BMI2, F16C and FMA, which processors of Intel have since
2013 and of AMD since 2015, though not in every model. On another, a
command that needs a model says which of them the processor has not
and ends with 7. An executable for such a processor, whose engine
takes some ten times as long to embed a text, is built from the
sources with

```
GGML_AVX=OFF GGML_AVX2=OFF GGML_BMI2=OFF GGML_F16C=OFF GGML_FMA=OFF \
      CARGO_TARGET_DIR=build/target-old cargo build --release
```

in a directory of its own, beside the usual one. `make old-cpu-check`
runs an executable on a Nehalem that QEMU simulates: the usual one has
to say there what it lacks, and this one, with `ENGINE=starts`, has to
start its engine.

## A program that calls the library

A program names aildb as a dependency by the address of this
repository and a tag, and calls `src/lib.rs`. What is public there
can be another from one version to the next. A program that was
written for 0.4.1 is changed in these places for 0.5.0:

| A program for 0.4.1 | For 0.5.0 |
|---|---|
| takes the bytes of `index::Original::Kept` or of `store::Index::attachment` as a slice | each gives a `store::Payload`: `bytes` gives them all, borrowed from the mapping where the file has them as they were and made in memory where not, `raw` only those of the mapping, and `pieces` a piece at a time. `Original::bytes` is the first of these for an original |
| makes a `format::attachment::Attachment` | `Attachment::raw` makes the one it was; it has `stored`, `stored_crc` and `form` too, what the file has of its bytes |
| calls `format::attachment::encode` or `decode` | each has the version of the file before its argument |
| makes a `format::Header` with every member, or a `store::Report` | the first has `version`, and `Header::new` makes the one it was; the second has `version` and `stored` |
| calls `store::Scratch::create` or `store::Numbers::new` | neither has a `tag` any more, and the first takes the path of the index: the file has a name that is free |
| takes every index to be of version 1 | `index::run` makes a new index of version 2, whose originals are compressed, if it is to keep them, which an aildb before 0.5.0 refuses; one that was there keeps its version ([format.md](format.md)), `Header::version` |

What is new: `store::AttachmentReader`, an attachment as a file that is
read and sought in, which holds the index or a reference to one; and
`store::compress`, the compaction of `aildb compact --compress`.

One that was written for 0.3.2 is changed in these places for 0.4.0
too:

| A program for 0.3.2 | For 0.4.0 |
|---|---|
| makes an `index::Options` with every member | it has the member `projector` too, the projector of a model that embeds images: `projector: None` for a model of texts. And `speech_model`, the model of speech: `None`. And `scene_window_ms`, the window of the scenes of the videos that the run reads: `None` |
| makes an `index::Progress`, or takes the numbers of one to go on while a run works | it has `transcribed_ms` too, which goes on while a long recording is heard and the others stay |
| makes an `embed::Options` with every member | it has `projector` too, a path, and `image_tokens`, the most tokens of a picture: `None` for both, or `..Default::default()` |
| makes an `index::state::Config` | it has `projector`, `projector_bytes` and `projector_modified`: an empty text and zeros for a model of texts. And `speech_model`, `speech_sha256`, `speech_bytes` and `speech_modified`, the same for an index without a model of speech. And `image_tokens`, which is 576 (`embed::IMAGE_TOKENS`) in an index that says nothing of it |
| makes an `index::state::Rules` | it has `readers`, the number of each reader the files were read by, and `skipped`, the files a reader could not read with the reason, and `pictures`, the pictures that a model of texts left out, and `recordings`, the recordings that an index without a model of speech left out, and `incomplete`, the tracks of a recording or a video that were not read whole |
| compares the readers of an index with `index::extract::versions` | the list has `media`, the reading of a recording or a video, and in an executable with the feature `video` it has `visual`, the reading of the pictures of one |
| makes an `index::Summary` or a `store::Report` | the first has `skipped`, `incomplete`, `originals`, `images_skipped`, `speech_skipped` and `transcribed_ms`, the second `attachments`, `attached` and `detached` |
| takes every record of the index of a directory to have `start` and `end` | the record of a picture has neither: it has `width` and `height`, and `index::source::of` says the place of any record |
| matches every variant of `index::source::Place` or of `index::extract::Place` | each has `Interval` too, of a recording or a video: a modality, `start_ms`, `end_ms` and for a scene `frame_ms`, whose record has neither `start` nor `end` |
| takes a frame of `index::video::Video` to be as its file stores it | it is as it is shown: a file of MP4 or of QuickTime that says a quarter or a half turn gives its frames turned, the width and the height of a quarter the other way round (`Video::turn`) |
| reads the member `"version"` of the section `config` as 1 | it is 2 in an index whose model has a projector, 3 if the most tokens of a picture are another number than 576 too, and 4 in one that has a model of speech |
| names every kind of `error::Error`, as in a `match` without `_` | it has the kind `Image` too, an image that the engine could not read as a picture, whose status is 3 |
| cuts a text with `index::chunk::cut`, `Cutter::new` or `stream` | nothing, and the chunks are others where a blank line found a chunk of fewer than 16 words (`LEAST_WORDS`): `cut_with`, `Cutter::with_least` and `stream_with` take the least number, and 0 is the cut of before |
| implements `embed::Embedder` | nothing: `images` and `embed_images` have bodies, which say that the model embeds no image |
| makes the engine of the tests for tests of its own, `embed::fake::Fake::new("32")`, with the feature `fake-embedder` | the constructor has a second argument, whether the engine embeds images: `Fake::new("32", false)` is the engine of texts that it was, and `Fake::new("32", true)` embeds a picture too, as the model `fake-images:32` does. Only a build of tests has that feature, and a program that names the model, as `embed::open("fake:32", ..)`, is changed in nothing |

A program that reads a summary or a report need not name the new
members. What is new and changes no program:

- `index::source::of` gives the file a record is of, the format it
  was read as and its place, and `Source::json` the object that a
  search prints; `index::of_directory` says whether an index is of a
  directory.
- `index::original` gives the bytes the index keeps of a path, or
  why it keeps none (`Original`, `NotKept`).
- `index::skipped` gives the files of an index that a reader could
  not read, as `index::partial` gives the pages, and
  `index::incomplete` the tracks of a recording or a video that
  were not read whole.
- `index::extract` has the reader of each format behind the trait
  `FileExtractor`, with `index::xlsx`, `index::docx` and
  `index::picture`.
- `store::Index` has `attachments`, `attachment` and
  `attachment_bytes`, and `store::Writer` has `attach` and `detach`;
  `format::attachment` is their codec.
- `embed::Embedder::embed_images` embeds the bytes of pictures.
- The most tokens of a picture are asked for by
  `embed::Options::image_tokens`, 64 to 4096 (`embed::image_tokens`
  says whether a number may be asked for). A run of the index takes
  the member of `index::Options::engine` for what the run asks, and
  `None` for what the index has: `index::Options` has no member
  more for it. `embed::Embedder::image_tokens` says the number an
  engine was opened with, and has a body, and the engine of the
  tests is given another number by `Fake::with_image_tokens`.
  `embed::llama::Llama::tokens_of_image` says how many tokens a
  picture is made, and `embed::points` has what the engine does to
  the points of one that would be more than were asked for.
  `embed::check::unread` says why the bytes of a file of PNG or of
  JPEG are no picture, for the files that the reader of llama.cpp
  gives up without a reason and for a file of JPEG of which it
  gives points that it read of no scan.
- `index::extract::versions` gives 2 for `png` and 3 for `jpeg`,
  where a build of this version before 2026-12-16 gave 1 for both
  and builds of that day gave 2 for `jpeg`: a run on an index of
  such a build embeds again, once, every picture of it whose reader
  had a smaller number
  ([index.md](index.md#an-index-of-another-version)).

aildb-desktop at its branch `card-memory-limit`, which was written
for 0.3.2, was compiled against this version on 2026-12-15 (`cargo
check --all-targets`, with the engine named by its path): it failed
at its one `index::Options`, for the member `projector`, and at
nothing else.

## What was checked

On 2026-12-06, on Linux with docker: `make dist` built the archive
for x86-64 Linux in the container of `Containerfile`, 8376033 bytes,
and `make dist-check` ran it in a container of Debian 12 without a
network, where no Rust and no git is: `build`, `check`, `search` by a
vector with a filter, `compact` and a call of the MCP server printed
the lines that are expected, of which the scores were computed apart.
With `MODEL=` the GGUF of nomic-embed-text it also indexed a
directory there and found a file by words. It said that the
executable asks for `GLIBC_2.36` at most and for `libc`, `libm` and
`libgcc_s`.

That archive, built on Debian 12, did not start on an older system.
On 2026-12-07, with podman 5.7.0, `IMAGE=NAME make dist-check` ended
with ``version `GLIBC_2.36' not found`` in `debian:11-slim`,
`ubuntu:20.04`, `ubuntu:22.04` and `rockylinux:9`, and passed in
`fedora:latest`. Since that day the executable is built on AlmaLinux
8. With the `Containerfile` of that change, on the sources of
`4ad0d23`, `make dist` built an archive of 3860804 bytes whose
executable asks for `GLIBC_2.28` at most and for `libc`, `libm`,
`libdl`, `libpthread` and `libgcc_s`, and `make dist-check` passed
in `almalinux:8`, there with the model file too, and in
`debian:11-slim`, `ubuntu:20.04`, `ubuntu:22.04`, `rockylinux:9`,
`debian:12-slim` and `fedora:latest`.

The workflow was first run on 2026-12-07, for the pull request 54 at
`4ad0d23`, its run 47742854232, where the executable for Linux was
still built on Debian 12. Each of its five machines built its archive
and started its executable:

| archive | machine | bytes of its artifact | devices |
|---|---|---|---|
| `aildb-0.3.0-x86_64-linux.tar.gz` | `ubuntu-26.04` | 3803029 | `CPU` |
| `aildb-0.3.0-aarch64-linux.tar.gz` | `ubuntu-24.04-arm` | 3606296 | `CPU` |
| `aildb-0.3.0-x86_64-windows.tar.gz` | `windows-2025-vs2026` | 3041572 | `CPU` |
| `aildb-0.3.0-aarch64-macos.tar.gz` | `macos-26-arm64` | 4078672 | `CPU`, `MTL0` |
| `aildb-0.3.0-x86_64-macos.tar.gz` | `macos-15` | 4388880 | `CPU`, `MTL0` |

`make dist-check` passed there for both archives for Linux, in a
container of Debian 12.

Its second run that day, 47746807805 at `96099f0`, was the first
with the executable for Linux built on AlmaLinux 8, on both
processors. Each of the two archives for Linux asked for
`GLIBC_2.28` and passed `make dist-check` in `almalinux:8`,
`debian:11-slim`, `ubuntu:20.04`, `ubuntu:22.04`, `rockylinux:9`,
`debian:12-slim` and `fedora:latest`, and on each of the five
machines the executable of the archive built an index of three
records, checked it, searched it, with the scores 0.970495 and
0.21566555 that are expected, and compacted it.

The archive for Windows of the run 47753227972, 3059705 bytes, built
on `windows-latest` from `4f8e650`, the merge of the pull request at
`41d53f0` that the workflow makes, was run that day on
another machine, Windows 11 of the build 26300 on a Core i7-12700H,
where it was fetched and its SHA-256 compared. With the GGUF of
nomic-embed-text v1.5 (SHA-256 `970aa74c…`) it indexed the twelve
documents of `docs/` as 133 records in 57 seconds, `check` passed,
and `search --text` gave `docs/durability.md:47-65` first for a
question of what an interruption leaves. `aildb devices` listed
`CPU` alone. The vector `aildb embed` gave for one text had the
cosine 0.9999993 with the one of an executable for Linux with the
same model file. No archive for macOS was run on another machine
than the one that built it, until the run below.

On 2026-12-09 the job `elsewhere` of the workflow, in its run
48447515626 at `b25e726`, took the two archives for macOS, 4093088
and 4405733 bytes as artifacts, each to runners that had not built
it:

| archive | built on | run on | system | devices |
|---|---|---|---|---|
| `aildb-0.3.0-aarch64-macos.tar.gz` | `macos-latest` | `macos-15` | macOS 15.8.2, `arm64` | `MTL0`, `CPU` |
| `aildb-0.3.0-aarch64-macos.tar.gz` | `macos-latest` | `macos-latest` | macOS 26.7.2, `arm64` | `MTL0`, `CPU` |
| `aildb-0.3.0-x86_64-macos.tar.gz` | `macos-15-intel` | `macos-15-intel` | macOS 15.7.9, `x86_64` | `MTL0`, `CPU` |

On each the SHA-256 of the archive was the one beside it, and with
the GGUF of nomic-embed-text v1.5 of 4 bits (SHA-256 `d4e38889…`),
fetched there, the executable indexed three files as three records,
`check` passed, and `search --text` for an animal with stripes gave
`animals.txt:1-1` first, on the processor and on the card: with the
scores 0.7828128 and 0.7911688 on both runners of ARM, 0.792845 and
0.78650033 on the one of x86-64. The card of a runner is a virtual
one. A runner of macOS 14, which the job first asked for, is not
given any more, and that run, 48445816038, was ended for it.

On 2026-12-18, on Linux x86-64 with docker 29.10.2 and a Core
i7-12700H, `make dist` built the archive of 0.4.0 in the container
of `Containerfile` with the features `llama,whisper,video`, which
its `BUILD` says: 6,982,353 bytes, at the revision `f2758a0`. The
archives of Linux before it were built with `llama`
alone, and had neither the engine of speech nor the decoders of
video. `tools/dist-check.sh` passed for it in `almalinux:8`, where
the executable asks for `GLIBC_2.28` at most and for no library
that it did not ask for before, without a model and with
`Qwen3-VL-Embedding-2B-Q4_K_M.gguf`, its projector
`mmproj-Qwen3-VL-Embedding-2B-F16.gguf`, `ggml-tiny.bin` and a
recording of English of 11 seconds: the recording had a passage
and `tests/media/scenes.mp4` its three scenes. The same executable,
run on the machine with those files, gave for `a plain red
picture`, `a plain green picture` and `a plain blue picture` the
scene of that colour first (scores 0.35466337, 0.3065602 and
0.26738223, the next scene at 0.2663401, 0.19201955 and
0.22878796), and for the sentence that is said the passage
`talk.wav:speech:0-10500` at 0.52793574, with a scene next at
0.0975406. Those scores are of an archive of 6,982,381 bytes that
was built two commits before, from the same sources of the engine.
`make image` built the image at `f2758a0` with the same features,
and `make image-check` passed for it without a model and with the
GGUF of nomic-embed-text v1.5; the image was given no recording and
no video. The workflow of the release built and ran the archives
of the five systems at `bac55ab`, the run 50430222443: those of
Windows and macOS are of the usual build, and say their version
and their devices there, and hear and see nothing in that run. The
variant for a card was not built with these features.
