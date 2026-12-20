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
points is made smaller for it. `--image-tokens N` asks for another
number, 64 to 4096, of `aildb embed` and of `aildb index`
(`Options::image_tokens` for a program that calls the library): a
picture of fewer points than the number is as it was, and one of
more has another vector for another number, so the pictures of one
index are all embedded with one number, which the index keeps
([index.md](index.md#another-configuration)). A number that is not
within the two bounds is refused with status 2. The bounds are not
those of a model: llama.cpp takes the number in the place of the
greatest that the projector of a model has of its own, and the
projector has a least number too, which is 8 for the one that was
run; what a number below the least of a projector gives was not
looked at.

llama.cpp makes a picture of too many points smaller with its sides
in the ratio they had, and keeps each side at one row of the patches
of the model at least. A picture that is much longer than it is
high, or the other way, is then more tokens than the number: one of
3200 by 32 points was 80 tokens of Qwen3-VL-Embedding-2B with
`--image-tokens 64`, and was embedded so before 2026-12-16. The
engine counts the tokens of a picture after llama.cpp made them and
before the model is asked. A picture of more than the number is made
shorter along its longer side alone, by the square of the number
over its tokens, each point of the result the mean of the points it
covers, and counted again, at most eight times; the shorter side is
as it was, so the picture is no longer in the ratio of its sides.
One that is still more tokens is not embedded: it is an image that
the engine cannot read (`Error::Image`, status 3), with its size and
its tokens, and the model is given no picture of more tokens than
were asked for. A picture that llama.cpp makes within the number is
given to the model as before, and has the vector it had. The
picture of 3200 by 32 points is made 2048 by 32 and 64 tokens.

The time and the memory of a picture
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

A model that is given an image without its projector, and a
projector that llama.cpp does not load, each end a command with
status 7 and the reason. The projector is computed where the model
is: on the processor with `--device cpu` or no layer on a card.

An image that the engine cannot read is no failure of the model,
and the engine says it as an error of its own kind (`Error::Image`):
bytes that begin as no picture of PNG or of JPEG, and a file that
begins as one and has not its points. The points are read by
stb_image, the reader of pictures that llama.cpp has in its sources,
before the model is asked for anything, and the text of the error
has the few words that it says of why, as `outofdata`, when they are
letters and digits. The engine calls that reader itself and gives
the points to llama.cpp: the function of llama.cpp that takes the
bytes of a file starts the programs `ffprobe` and `ffmpeg` for
bytes that stb_image makes no picture of, if the machine has them,
and takes what they make of the bytes, so a picture of PNG without
its last chunk was embedded on a machine with FFmpeg and refused on
one without. Nothing is started for a picture now, and the same
bytes are the same picture, or none, on every machine; the points of
a picture that was read before are the same, and so is its vector.
The model is as it was, and embeds the next image.

`Error::Image` is of the bytes alone: the same bytes give it on any
machine and at any time, and a run of the index keeps no record of
such a file and does not ask again until the file is another. What
the machine lacked is no such error. stb_image says `outofmem` when
the system gives it no memory for the points, and for one of its
requests it gives no picture and says nothing: the engine gives it
a byte that is no picture before each picture, so that the reason
of before is a known one, and takes a picture that was not read
with `outofmem`, or with nothing said, for a failure of the engine
(`Error::Embedding`, status 7), which ends a run and leaves the
index as it was. On 2026-12-16, on the machine above and with the executable
of `cargo build` of the commit that has this paragraph, a directory
with a picture of PNG of 256 by 256 points was indexed with
`--image-tokens 64 -t 2 --device cpu`, the picture was written
again as one of 10000 by 10000 points, and `aildb index` was run
with `MALLOC_ARENA_MAX=1 RAYON_NUM_THREADS=1` under `ulimit -v` of
2800000, 2900000 and 2990000 KiB, which ended with status 7 and
`its reader gave no picture and no reason`, of 3100000 and 3300000,
which ended with status 7 and `there was no memory for its points`,
and of 3600000, which embedded it; after the run of 2990000 the
index was byte for byte the one of before, and a run without a
limit embedded the picture and kept its bytes. The executable of
before the change ended the runs of 2990000 and 3300000 with status
0, no record and the picture in `skipped`. Memory that llama.cpp
itself is not given, for the bitmap or the tokens of a picture, is
an exception of C++ that ends the process, which publishes nothing
either.

stb_image gives no picture and no reason for a few files that are no
picture whatever the machine has, too, and such a file ended every
run of its directory with status 7 until the change after that one,
of the same day. The engine now asks the bytes which of the two it
was (`embed::check::unread`, which calls nothing of llama.cpp).
For a file of PNG it unpacks the packed points, the chunks `IDAT`,
a piece at a time with the DEFLATE of the crate `flate2`, which the
executable has for its packages of ZIP, and keeps nothing of what
comes of them: a stream that cannot be unpacked, as one with a
block of the kind 3, which there is not, is an image that cannot be
read, and so is one whose packed points are 2 GiB or more, and one
whose points are 2 GiB or more as stb_image lays them out, for
which it says `outofmem` without asking the system. When nothing of
the kind is found the bytes are taken to be a picture and the
failure one of memory, as before. A file of JPEG is first tried as
one of PNG, which leaves the reason `bad png sig`, and the reader of
JPEG says `outofmem` for each of its requests of memory, by its
source: a file of JPEG that is not read with that reason left is an
image that cannot be read, as one whose tables end at another byte
than their length says, and the text says that its first scan names
a part of the picture that its frame has not when that is so. What
is left: a file of PNG whose packed points unpack to 4 GiB or more
is said as memory, at the end of what the system gives; and a
stream that stb_image unpacks and `flate2` refuses, of which none
is known, would be an image that cannot be read when it is not read
for memory. On 2026-12-16, with the two files above and the
executable of `cargo build` of the commit that has this paragraph,
a picture of PNG of 64 by 48 points whose stream was given the kind
3 for its first block (the third byte of the chunk `IDAT` with its
bits 1 and 2 set, and the sum of the chunk computed again) ended
`aildb embed --device cpu -t 4 --image` with status 3 and `its
packed points are no stream of DEFLATE that can be unpacked`, where
the picture before the change of that byte had a vector; `aildb
index` of a directory with it and a text of one line ended with
status 0, one record and the picture in `skipped`, twice. The runs
of 2990000 and 3300000 KiB above ended with status 7 as before and
left the index byte for byte. A picture of JPEG of 64 by 48 points
that FFmpeg made, with the name of the first part of its scan
changed to 9, ended the command with status 3 and the words of the
scan; its first 200 bytes ended it with 3 too; and a picture of PNG
of 16384 by 16384 points of four samples of 16 bits ended it with 3
and `its points are more bytes than a reader lays out`.

A file of JPEG is asked of its bytes before stb_image has it, since
a later change of the same day, and not only when no picture came
of it. stb_image takes the segments of a file one after the other.
Before the frame, a segment that it does not take gives no picture:
with a reason, or without one for tables of quantization or of
Huffman codes that are longer or shorter than their segment says,
which the reason `bad png sig` left over told, as above. After the
frame the same segment ends the reading without a failure
(`if (!stbi__process_marker(j, m)) return 1;` of
`stbi__decode_jpeg_image`), and stb_image gives the points it has:
when that is before the first scan they are of no scan, whatever
the memory it was given had in it, and a vector was made of them.
So did a file that ends after its frame, and one that ends in it:
stb_image reads a byte after the last one as 0 and fails at
nothing, and 0 is what the last byte of a frame, the table of
quantization of its last part, may be. A file that ends in the head
of its first scan is read so too, as a scan of no bytes. Both are
no picture: no scan of them is in the file. `embed::check::unread`
walks a file of JPEG to the head of its first scan as stb_image
does, by its source: the bytes of 0xFF before a marker, the tables
of quantization of one byte a number or of two and several in a
segment, the tables of Huffman codes with the count of their codes,
the interval of a scan, the segments of an application and a
comment, the number of lines, and the three kinds of frame that it
reads. A segment that it does not take before the first scan, on
either side of the frame, and the end of the file there, are an
image that cannot be read, with the same words for both sides.
Nothing after the head of the first scan is looked at: a file
whose first scan has its whole head and not one byte after it, at
the end of the file or before the marker that ends a picture, is
taken, and stb_image gives points for it, of a scan of no bytes, so
it has a vector and `aildb index` a record of it
(`tests/embed_check.rs`); with one byte less of that head it is no
picture. What
stb_image does there is left as it is: it gives the picture of a
scan that ends early and of a file without its end, which is meant
(`stbi__skip_jpeg_junk_at_end` and the zeros it reads after the
last byte); and a segment that it does not take after a scan ends
the reading with the scans it has, which is the whole picture when
the file has one scan and a part of it, the first of the passes or
one colour, when it has several. Such a part is embedded as a file
that was cut is. On 2026-12-16, with the two files above and the
executable of `cargo build` of the commit that has this paragraph,
a picture of 64 by 48 points that FFmpeg 8.0.1 made
(`-f lavfi -i testsrc=size=64x48 -frames:v 1 -c:v mjpeg -threads
1`) was written a second time with its two segments of tables after
the frame, and each of the two files twice more, with the length
that the segment of quantization says made 66 where it is 67 and
the one of the Huffman codes 181 where it is 182, no other byte
changed. `aildb embed --device cpu -t 4 --image` gave the two
whole files the same vector and ended with status 3 and `a table of
it has another length than its segment says` for the other four;
`aildb index` of each three ended with status 0, one record and the
two others in `skipped`, and embedded nothing at the next run. The
executable of the commit before ended with status 0 and a vector,
another for each, for the two files with the tables after the
frame.

`aildb embed` ends with
status 3, as for an input that is not valid, and `aildb index` says
the file and goes on ([index.md](index.md#a-picture)).

The vector of a text of this model among others is further from the
one of the text alone than for a model of texts: on the same day
`a red circle` alone and as the first of five texts had the cosine
0.9964 without the projector and 0.9938 with it, and the same text
twice in one run had 1.0. Why is not known, and is to be looked at
(`docs/TODO.md`).

## aildb embed

```
aildb embed -m MODEL [-p PREFIX] [--query] [-t N] [--gpu-layers N] [--device NAME]
            [--projector FILE] [--image-tokens N] [--image FILE]... [TEXT]...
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
| `--image-tokens N` | the most tokens of the model that an image is made, 64 to 4096; 576 without it |
| `--image FILE` | a picture of PNG or of JPEG to embed; it may be given more than once, and needs the projector |

Without a `TEXT` and without an image each line of the standard
input is a text. A file of an image that the system does not give
ends the command with 4 before the model is loaded. An image that
the engine cannot read as a picture ends it with 3 and the name of
the file, after the lines of the texts and of the images before it;
any other failure of the engine is 7. The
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
the tests, whose model `fake-images:N` embeds, with the name of the
colour of a file of PNG whose points it can read, the words that the
bytes of an image have and whose `fake:N` embeds none: a line for
each after those of the texts, the status 7 of a model without
images, the status 4 of a file that is not there, the status 3 and
the name of an image that the engine cannot read, after the line of
the image before it, and the status 7 of one that the model fails
on: the engine of the tests takes an image whose bytes have
`unreadable-picture` for the first and one whose bytes have
`fail-embedding` for the second. It embeds of the words of an image
the first, as many as the most tokens of an image, so the test has
an image of 80 words with another line for `--image-tokens 64` than
for 576 and for no option, one of two words with the same line, and
status 2 for 63, 4097, 0 and a word. A test that is
run by hand with a model of images, `make test-model MODEL=FILE
PROJECTOR=FILE`, draws a red circle, a blue square and a green
triangle as files of PNG and has each nearer the text that names it
than the two other texts, by more than 0.05 of the cosine, with
nothing on the standard error; it passed on 2026-12-15 with the two
files above. On 2026-12-16 it passed with them again, and with a
file of the words `no picture` and a file that is the head of a
picture of PNG and nothing after it, each of which ends the command
with status 3, the name of the file and `could not read an image`.
On the same day it passed with a picture of 448 by 448 points too,
which had the same vector without the option and with
`--image-tokens 576`, and with `--image-tokens 64` another one, of
a cosine with the first between 0.5 and 0.9999. A second test that
is run so, on Unix, gives the command a picture of PNG of 256 by 256
points and the same file without its last 12 bytes, each once with a
`PATH` that has two programs named `ffmpeg` and `ffprobe` which
write a line when they are started, and once with a `PATH` that has
nothing: the whole picture has the same line both times, the other
ends the command with status 3 and the same words both times, and
neither program was started. It passed on 2026-12-16 with the two
files above, on a processor. `tests/embed_check.rs` has what the
bytes of a file say where the reader says nothing, with no model:
the block of the kind 3 in one chunk and in several, the files that
end early, a stream of another sum, the points that are not laid
out, the scan of a part that the frame has not, and a picture of
JPEG that the test writes, with its tables before the frame and
after it: whole, with a length of one byte less or more, with every
segment that a reader takes between the frame and the scan, and
with those that it does not. `tests/index_image.rs` indexes the two
whole pictures and the four of a byte less, of which the first have
a record and the others are said. A third test of
`tests/cli_embed.rs` that is run with a model of images gives the
command the picture of the kind 3 and indexes a directory with it
twice; it passed on 2026-12-16 with the two files above. A fourth
gives it those pictures of JPEG, and one with other segments
between the frame and the scan, which has the vector of the two
whole ones, and indexes them; it passed on the same day.
`tests/embed_image_tokens.rs` has the
points of a picture made fewer and the side made shorter, with no
model, and a test that is run so with a model of images: it loads
the engine with 64 tokens, counts those of a picture of 3200 by 32
points, of the same one upright and of one of 256 by 256
(`Llama::tokens_of_image`), embeds the three, and loads it again
with no number for pictures of 24000 by 32 and of 32 by 24000
points. On 2026-12-16, with the two files above on a processor, it
counted 64, 64 and 64, and then 576, 576 and 64 for the square.
With the engine made to count once and make nothing shorter,
`aildb embed --image-tokens 64` said 80 tokens for each of the two
long pictures of that test's sizes and ended with status 3; as it
is, it gave each a vector, and the square picture the line that the
executable of before the change gave it, byte for byte. By hand on that day, with FFmpeg 8 of
the machine on the `PATH`, the file without its last bytes ended
the command with status 3 where the engine of before gave it a
vector, and the whole picture had the line it had before, byte for
byte.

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
