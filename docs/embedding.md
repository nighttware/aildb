# The embedding engine

aildb computes embeddings itself. llama.cpp is compiled from its
sources and linked into the executable, and a model is a file of GGUF
on the disk that a command is given by its path. No server is asked,
no other program is started, and nothing is fetched from a network: the
model file is the user's to get, once.

## A model

A model is a file of GGUF of a model that gives embeddings, such as
nomic-embed-text. A file that does not start with the four bytes
`GGUF`, or that llama.cpp cannot load, ends a command with status 7
and the reason. For a file that llama.cpp cannot load the reason is
the first error llama.cpp logged of it: a model that was cut into
several files and has one of them missing is refused with the name of
the file that is not there. So is a context that llama.cpp does not
make for a model it loaded: the reason is the first error it logged
while it made one, which for a graphics card that does not hold the
context is the memory that was asked of it.

The dimension of an index is that of its model. The identity of a
model is the SHA-256 of its file: two files of the same bytes are one
model wherever they are, and a file that was changed is another.

Many models were trained with a prefix before each text, another for a
document than for a query; nomic-embed-text has `search_document: `
and `search_query: `. The engine adds none by itself: a command is
given the prefix.

Qwen3-Embedding has none before a document. Before a query it has a
line that says what is asked for, a line end and `Query:`, with
nothing after the colon:

```
Instruct: Given a web search query, retrieve relevant passages that answer the query
Query:
```

A shell gives it as one argument within quotes that has the line end
in it, to `--query-prefix` of `aildb index` or to `-p` of `aildb
embed --query`, and `--document-prefix` is not given: `aildb index`
puts nothing before a chunk then.

A text of more tokens than the model takes is embedded by its start:
as many tokens as the model was trained with, and 8192 at most.

The texts of a call are given to the model in runs, the texts that
follow one another, at most 32 and of no more tokens in all than a
text may have. The context of the model is made for the longest run
of the call, to the next multiple of 32 tokens, and not for what the
model takes: a few short texts ask for the memory of a few tokens.
If llama.cpp does not make it, as on a graphics card that does not
hold it, the texts are cut into runs of half its tokens and it is
asked again, down to a context of the longest text alone; the engine
then stays with those runs while it is loaded. Only a context of one
text that is not made ends the command.

## A model of images

A model that embeds an image as well as a text is two files of GGUF:
the model, and its projector, which makes a picture the tokens of
the model. Qwen3-VL-Embedding-2B is one. A command is given the
second by `--projector FILE`, and the model then takes the bytes of a
picture of PNG or of JPEG (`Embedder::embed_images`) and gives a
vector in the space its texts are in: a picture is near the text
that says what it shows. The library of llama.cpp that reads the
picture and evaluates it (`mtmd`) is linked into the executable with
the rest of the engine.

Such a model was trained with its inputs in the form of a chat, and
the engine puts them in it: the form that the model file has, with
the line `Represent the user's input.` for the system, the text or
the picture for the user, and the beginning of an answer. The vector
is that of the last token of the form, whatever the file says of how
its tokens are made one. With a projector a text is put in the same
form, so the texts and the pictures of one index are one space; the
same model file without its projector takes a text as it is, and is
another space. A prefix of the command is still put before the text,
inside the form.

A picture is made at most 576 tokens of the model: one of more
points is made smaller for it. The time and the memory of a picture
grow with its tokens, and a picture is a run of the model of its
own, in a context of its tokens. On 2026-12-15, on an Intel Core
i7-12700H with 20 threads and no card (`--device cpu`), the
executable of `cargo build --release` of the commit that has this
paragraph, with `Qwen3-VL-Embedding-2B-Q4_K_M.gguf` and
`mmproj-Qwen3-VL-Embedding-2B-F16.gguf`, each measured once with
`/usr/bin/time -v aildb embed`:

| What was embedded | Time of the command | Most memory |
|---|---|---|
| one text, without the projector | 0.57 s | 1839772 KiB |
| one text | 1.16 s | 2669288 KiB |
| one picture of 224 by 224 points | 2.38 s | 2719940 KiB |
| one picture of 2000 by 1500 points | 9.10 s | 3610816 KiB |
| the two pictures and three texts | 13.05 s | 3637740 KiB |

Each time has the loading of the two files. In the last run the
picture of a red circle had the cosines 0.323, 0.232 and 0.117 with
the texts `a red circle`, `a red square` and `a blue square`, and
the one of a red rectangle 0.276, 0.398 and 0.311. Before the limit
was set, the picture of 2000 by 1500 points took 2 minutes 24
seconds and 7951352 KiB in a build that was not optimized.

A file that is no picture, a model that is given an image without
its projector, and a projector that llama.cpp does not load, each
end a command with status 7 and the reason. The projector is
computed where the model is: on the processor with `--device cpu` or
no layer on a card.

The vector of a text of this model among others is further from the
one of the text alone than for a model of texts: on the same day
`a red circle` alone and as the first of five texts had the cosine
0.9964 without the projector and 0.9938 with it, and the same text
twice in one run had 1.0. Why is not known, and is to be looked at
(`docs/TODO.md`).

## aildb embed

```
aildb embed -m MODEL [-p PREFIX] [--query] [-t N] [--gpu-layers N] [--device NAME]
            [--projector FILE] [--image FILE]... [TEXT]...
```

prints the embedding of each text, a line of JSON each, in their
order, and then that of each image:

```
{"vector":[0.024301,-0.0118,...]}
```

| Option | Is |
|---|---|
| `-m`, `--model FILE` | the model |
| `-p`, `--prefix TEXT` | what is put before each text |
| `--query` | the texts are queries; a model that makes no difference of them gives the same vectors |
| `-t`, `--threads N` | the threads of the processor; 0, the default, is one for each processor |
| `--gpu-layers N` | how many layers of the model go to a graphics card, in an executable built for one; all of them if it is not given |
| `--device NAME` | the device the model is computed on: a name that `aildb devices` prints, in either case, or `cpu`, `gpu` or `igpu` for the first device of that kind. Without it llama.cpp chooses among the devices of the executable |
| `--projector FILE` | the projector of [a model of images](#a-model-of-images) |
| `--image FILE` | a picture of PNG or of JPEG to embed; it may be given more than once, and needs the projector |

Without a `TEXT` and without an image each line of the standard
input is a text. A file of an image that cannot be read ends the
command with 4 before the model is loaded. The
vectors are as the model gives them, not divided by their lengths;
`build` does that for the measure `cosine`. A number is written with
the fewest digits that read back as the same binary32, so the lines
can be the `vector` of the records of `aildb build`.

The model is loaded once for a run of the command, and that load is
most of the time of a run with few texts.

Texts that follow each other are embedded in one run of the model, up
to 32 of them and as many as have together no more tokens than the
model takes for one text; a text of more tokens than that is embedded
by its start. The vector of a text among others is not bit for bit
the one of the text alone: for the model nomic-embed-text v1.5 the
elements of 381 chunks differed by 0.00013 at the most and no two
vectors of one chunk had a cosine below 0.999999. On 2026-12-06, on
an Intel Core i7-12700H with 20 threads, `aildb index` of a copy of
`docs` and `src` at `a0d3c3b`, 55 files and 381 chunks, took 1 minute
57 seconds with a run of the model for each text and 1 minute 19
seconds with the texts together, each measured once with `time`.

## The devices

`aildb devices` prints a line for each device the engine of the
executable can compute on:

```
{"name":"CPU","kind":"cpu","backend":"CPU","description":"12th Gen Intel(R) Core(TM) i7-12700H","memory":66077458432,"memory_free":66077458432}
```

`kind` is `cpu`, `gpu` for a card of its own, `igpu` for one that is
a part of the processor, `accelerator` or `unknown`; `memory` and
`memory_free` are bytes, as the device says them. An executable
built for no card has the processor alone. `--device` of `embed`,
`index`, `search --text` and `mcp` takes one of them, and a device
that is not there ends the command with status 7 and the names of
those that are. `--device cpu` is `--gpu-layers 0`.

A device is not kept with an index. It is of the machine, and an
index is a file that is carried to another: a name such as `Vulkan1`
is another card there, or none. A machine names its device once in
the variable `AILDB_DEVICE` of the environment, which each of those
commands takes where it is given no `--device`; the option goes
before the variable. A command that embeds nothing does not read it.

## A graphics card

The executable is built for the processor. Built with one of the
features `cuda`, `vulkan` and `metal` of the package, llama.cpp puts
the layers of the model on a card:

```
cargo build --release --features cuda
```

Each needs the toolkit of its name where it is built. Where a machine
has more than one toolkit of CUDA, the compiler and the libraries
must be of the same one, or the executable does not link: `CUDACXX`
names the compiler and `CUDA_PATH` the toolkit.

`--gpu-layers 0` keeps everything on the processor: no layer goes to
the card and no operation is given to it. Without the option every
layer goes to the card.

Built with `cuda`, the executable has the libraries of CUDA in it
but for the one of the driver, and is 729 MB where the one for the
processor is 25 MB. A search by text that loads the model for one
query is slower with it, about 0.4 seconds against 0.06, since the
card is started for each process; the server of MCP loads the model
once.

On 2026-12-06 `cuda` was built with CUDA 13.3 and run on an NVIDIA
GeForce RTX 3050 Laptop GPU of 4 GB, beside an Intel Core i7-12700H:
`aildb index` of a copy of `docs` and `src` at `a0d3c3b`, 381 chunks,
with nomic-embed-text v1.5 took 8.2 and 8.6 seconds on the card, with
at most 448 MiB of its memory in use, and 78.1 seconds with
`--gpu-layers 0`, each measured with `time`. The test with a model
file passed in that build.

On 2026-12-14 the same build of this revision, asked for an embedding
by Qwen3-Embedding-0.6B Q8_0 on that card, ended with "llama.cpp
could not make a context: ggml_backend_cuda_buffer_type_alloc_buffer:
allocating 4995.91 MiB on device 0: cudaMalloc failed: out of
memory", where aildb 0.3.1 said "null reference from llama.cpp".

That context was one of 8192 tokens, the most a text may have, for
whatever was embedded. With the context made for the texts of a
call, on the same day, card and build at the revision that brought
it, `aildb embed` of three short texts with that model gave their
vectors, and `aildb index` of a copy of `docs` and `src`, 493 chunks
in 51 files, took 49.90 seconds by `time`, with at most 3240 MiB of
the memory of the card in use as `nvidia-smi` said it every 0.3
seconds. On the processor the vectors of nomic-embed-text v1.5 and
of Qwen3-Embedding-0.6B for three texts are, element by element,
those of aildb 0.3.1.

`metal` is built and run by a job of the workflow
`.github/workflows/release.yml`, on a machine of Apple that GitHub
runs: `macos-26-arm64`, an Apple M1 that is a virtual machine, whose
card is a virtual one too. On 2026-12-07, at the revision `64246d9`,
its run 47751190476:

```
{"name":"MTL0","kind":"gpu","backend":"MTL","description":"Apple Paravirtual device","memory":5010800640,"memory_free":5010784256}
{"name":"CPU","kind":"cpu","backend":"CPU","description":"Apple M1 (Virtual)","memory":7516192768,"memory_free":7516192768}
```

With nomic-embed-text v1.5 in 16 bits the test with a model file
passed there, the model on the card. One text embedded on the card
and on the processor gave vectors whose cosine is 0.999997, and
embedded among two others and alone 0.999997 on the card and 1
within the fifteenth decimal place on the processor. `aildb index`
of the twelve documents of `docs`, 126 chunks, took 46.6 seconds
with `--device gpu` and 14.8 seconds with `--device cpu`, each
measured with `time`, and a search in words gave the same two
records from both with scores that differ in the fourth decimal
place. So the feature builds and computes what the processor
computes; that the card was the slower of the two is of a virtual
card, and a card of Apple that is none was not at hand.

The executable for macOS that is built without the feature lists the
device `MTL0` too, on either processor: llama.cpp is built with Metal
there by itself, so the archives of a release for macOS compute on
the card ([install.md](install.md)).

A model file of fewer bits is less the same from one batch to
another. With the file of 4 bits of that model (`Q4_K_M`), in the run
47749515971 of the day, the text among two others and alone gave
0.9971 on the card and 0.9971 on the processor, and the card against
the processor 0.9959; the test, which asks for 0.9999, failed with
it on both. An index is best made and searched by one command with
one model file, as `aildb index` does. On 2026-12-15, at the
revision `a3c76ea` and on the processor (`AILDB_DEVICE=cpu make
test-model MODEL=FILE`), the two tests that need a model file passed
with the file of 16 bits of that model (`f16`) and with
`Qwen3-Embedding-0.6B-Q8_0.gguf`, and both failed with the file of 4
bits, the second, of texts of many runs, for the same reason: what
is said of a run of those tests names the file and its bits.

`vulkan` needs `glslc`, the library of Vulkan with its headers, and
the headers of SPIR-V (on Ubuntu the packages `glslc`,
`libvulkan-dev` and `spirv-headers`). Its executable is 60 MB and
asks for `libvulkan.so.1` where it is started. On the same machine,
on the same day, it listed three devices:

```
{"name":"Vulkan0","kind":"igpu","backend":"Vulkan","description":"Intel(R) Iris(R) Xe Graphics (ADL GT2)","memory":49558093824,"memory_free":44602228736}
{"name":"Vulkan1","kind":"gpu","backend":"Vulkan","description":"NVIDIA GeForce RTX 3050 Laptop GPU","memory":4294967296,"memory_free":3965911040}
{"name":"CPU","kind":"cpu","backend":"CPU","description":"12th Gen Intel(R) Core(TM) i7-12700H","memory":66077458432,"memory_free":66077458432}
```

The same index of 381 chunks, measured with `time`:

| `--device` | seconds |
|---|---|
| `igpu` | 59.1, 58.4 |
| `gpu` | 6.0, 5.9, and 11.7 the first time |
| none | 5.9, 5.9, 5.9 |
| `cpu` | 75.8 |

Without `--device` llama.cpp took the card of its own. The card in
the processor is a quarter faster than the processor and ten times
slower than the other card: it computes on the memory the processor
computes on. The first run on a device is slower, since its driver
compiles the programs of llama.cpp and keeps them; the driver of
NVIDIA wrote a line of its own to the standard error then. A search
in words that loads the model for one query took 1.4 seconds on
`igpu` and 9.7 on `gpu` the first time and about 0.2 seconds on
each device after it, 0.18 to 0.48.

A card holds the model it computes, and a small one does not. A
person reported on 2026-12-15 that the variant of Vulkan ran no
model on a notebook with a GeForce MX110, for the memory of the
card. What `aildb devices` and the run printed there was not kept,
so this page has no figure of it, and the run is to be made again
(`docs/TODO.md`, step 5). Since that day the installer of
aildb-desktop takes a variant for a card without a choice only for
a card of 4 GiB or more (`docs/install.md` of aildb-desktop); the
engine itself sets no limit, and on a card that is too small
`--device cpu` computes on the processor with the same executable.

The vectors of a device are not those of another bit for bit. The
three indexes gave the same two best records for a query, with
scores that differ in the fourth decimal place (0.6756, 0.6758 and
0.6755), and the index made on `igpu` another third record, whose
score is within 0.0004 of the one the others gave. An index is best
made and searched with one device.

## How it is built

The crate `llama-cpp-2` compiles llama.cpp with CMake and a C++
compiler, and reads its header with libclang. It is the feature
`llama` of the package, which is on unless it is turned off:
`cargo build --no-default-features` gives an executable without the
engine, whose commands that embed end with status 7.

OpenMP is not used, so the executable needs no library of it beside
itself. With the feature `static-stdcxx` the C++ library is linked in
too, as it is in the archive of a release for Linux.

## What was checked

`tests/cli_embed.rs` gives `aildb embed` images with the engine of
the tests, whose model `fake-images:N` embeds the words that the
bytes of an image have and whose `fake:N` embeds none: a line for
each after those of the texts, the status 7 of a model without
images, and the status 4 of a file that is not there. A test that is
run by hand with a model of images, `make test-model MODEL=FILE
PROJECTOR=FILE`, draws a red circle, a blue square and a green
triangle as files of PNG and has each nearer the text that names it
than the two other texts, by more than 0.05 of the cosine, with
nothing on the standard error; it passed on 2026-12-15 with the two
files above.

`tests/cli_embed.rs` runs `aildb embed` with the engine of the tests,
which makes a vector from the words of a text and is compiled only
with the feature `fake-embedder`; the executable that is distributed
takes the name `fake:4` for a file. With the engine it checks the two
kinds of file that are no model. One test needs a model file and is
run by hand, `AILDB_TEST_MODEL=FILE cargo test --test cli_embed --
--ignored`, and so is one of 70 texts of several lengths, more than
one run takes, each of which has the vector it has alone to a cosine
above 0.999. `tests/embed_context.rs` is how the texts of a call are
cut into runs, and that the longest run is what the texts need: it
calls the function that the engine cuts them with, since the engine
of the tests makes no context.

On 2026-12-15 (UTC) the executable of the revision `3733848`, built
with `--features cuda` on Linux x86-64, was run with model files on a
card that is no virtual one. `aildb devices` listed `CUDA0`, of the
backend `CUDA`, an NVIDIA GeForce RTX 3050 Laptop GPU of 3974103040
bytes, and `CPU`, an Intel Core i7-12700H; no device was named to the
commands, and llama.cpp took the card. `make eval-pt` and `make eval`
with `FEATURES=cuda` then indexed and searched with
`nomic-embed-text-v1.5.Q4_K_M.gguf` (SHA-256
`d4e388894e09cf3816e8b0896d81d265b55e7a9fff9ab03fe8bf4ef5e11295ac`),
`nomic-embed-text-v1.5-f16.gguf`
(`970aa74c0a90ef7482477cf803618e776e173c007bf957f635f1015bfcfef0e6`)
and `Qwen3-Embedding-0.6B-Q8_0.gguf`
(`06507c7b42688469c4e7298b0a1e16deff06caf291cf0a5b278c308249c3e439`),
whose context the engine of 0.3.1 could not make on that card:
[evaluation.md](evaluation.md#the-models-compared) has what they
printed, beside the same runs on the processor.
