---
title: The embedding engine
last-verified: 2026-12-16
sources: docs/embedding.md, src/embed/, tests/cli_embed.rs, tests/embed_check.rs, tests/embed_image_tokens.rs, tests/index_image.rs
status: current
---

# The embedding engine

What was chosen for step 5 on 2026-12-06. It waits for review.

- **The crate `llama-cpp-2`, version 0.1.161.** It carries the
  sources of llama.cpp and compiles them with CMake. Its functions
  were read from its sources before they were called: the tokenizer
  is `model.vocab().tokenize`, the context is made with
  `with_embeddings(true)`, and a pooled embedding is
  `embeddings_seq_ith`.
- **Without OpenMP.** The default features of the crate link
  `libgomp`, a second file beside the executable. Without them
  llama.cpp uses its own threads.
- **A trait, `Embedder`, between the engine and everything else.**
  The index and the commands ask the trait, so the tests can give
  them an engine that needs no model, and a build without the feature
  `llama` still compiles.
- **A context for each call of `embed`.** A context of the crate
  borrows its model, so a struct cannot hold both without `unsafe`.
  The model is loaded once; a context is made for each call, which is
  cheap beside a load.
- **Texts together in a run of the model** (2026-12-06): each is a
  sequence of its own in one batch, at most 32 and no more tokens
  together than the model takes for one text, with one buffer for
  all sequences (`kv_unified`) so that a text alone may still fill
  the context. A vector then depends a little on the texts it was
  embedded with (`docs/embedding.md` has the difference that was
  measured), so two runs of `index` that cut their batches at other
  places give vectors that differ in their last digits. Taken for
  the time it saves; waits for review.
- **A context of the texts of a call, not of the model**
  (2026-12-14): the context was of as many tokens as a text may
  have, 8192 at most, whatever was embedded, and a card of 4 GB
  refused that of Qwen3-Embedding-0.6B, 4996 MiB. The texts are cut
  into tokens before a context is made, so it is made for the
  longest run of them, to the next multiple of 32: llama.cpp ends
  the process for a context of fewer tokens than its 32 sequences,
  and for one of a model that takes the mean of its tokens
  (nomic-embed-text) whose tokens the sequences do not divide. A
  context that is refused is asked again for runs of half its
  tokens, down to the longest text, and the engine keeps that limit:
  the memory of a card is found by asking, since what a context
  takes of it depends on the model and is not said before. Rejected:
  a fixed smaller limit, 2048, which would cut a long text short on
  a card that holds it, and a limit computed from the free memory
  of the device, which needs what each model takes for a token.
  Waits for review.
- **The backend is started once in a process** and its log is turned
  off: llama.cpp writes many lines to the standard error, which is
  where a command writes its one line of an error.
- **A file is checked for the bytes `GGUF` before llama.cpp gets
  it**, so a file that is no model has a message of aildb.
- **The prefixes are the caller's.** The engine adds nothing to a
  text; the command that embeds is given the prefix of a document and
  of a query, and step 6 keeps them with an index.
- **The engine of the tests, `fake:<dimension>`,** makes a vector
  from the words of a text by a hash, so texts that share words are
  near each other and a search by text has something to find. A text
  with the word `fail-embedding` makes it fail.

## What a build needs

CMake, a C++ compiler, and libclang with the C headers of a compiler,
which bindgen reads. On a machine where libclang is installed without
its headers, bindgen ends with `'stdbool.h' file not found`;
`BINDGEN_EXTRA_CLANG_ARGS=-I<the include directory of gcc>` gives it
them. The first build compiles llama.cpp and takes minutes.

The debug executable is about 118 MB with llama.cpp in it, and needs
`libstdc++`, `libgcc_s`, `libm` and `libc` of the system; with the
feature `static-stdcxx` the first is linked in
([distribution](distribution.md)).
- **The log is turned off before llama.cpp starts** (2026-12-06), by
  the two calls of the sys crate, which is a dependency for that:
  the crate turns off only the log of llama.cpp and only after the
  start, and a build for CUDA writes the devices it found to the
  log of the tensor library while it starts.
- **No layers on a card means no card** (2026-12-06). llama.cpp
  gives a card operations of a model whose layers are on the
  processor: `--gpu-layers 0` in a build for CUDA took 14 seconds
  and 382 MiB of the card where it now takes 78 seconds and none of
  it, which is what the option is asked for. Waits for review.
- **Two toolkits of CUDA on one machine** (the development machine:
  12.4 of the distribution in `/usr/bin`, 13.3 in `/usr/local/cuda`)
  give an executable that does not link, `undefined symbol:
  cudaGetDeviceProperties_v2`, unless `PATH`, `CUDACXX` and
  `CUDA_PATH` name one of them.
- **A device is named, and by its kind** (2026-12-06). A machine may
  have a card of its own and one in its processor, and llama.cpp
  then has a device for each; the option takes the name llama.cpp
  gives, which `aildb devices` lists, or a kind, so that a command
  line need not know that the card of a processor is `Vulkan1`
  there. The device is not kept with an index, as the threads and
  the layers are not: it is of the machine, not of the index. Waits
  for review.
- **The variable `AILDB_DEVICE` names the device of a machine**
  (2026-12-06), for the commands that take `--device`, which goes
  before it. An index that named a device would name one of the
  machine that made it, and the same name is another card, or none,
  where the file is carried; a variable is set once where the cards
  are, also in the configuration of a client of the MCP server.
  Rejected: the device as a part of the configuration of an indexed
  directory. Waits for review.
- **The card of a processor gains little, and a scan nothing**
  (2026-12-06, measured on an i7-12700H with Iris Xe). The model by
  Vulkan on it embeds a quarter faster than the processor. A scan of
  the vectors written for it with cubecl on wgpu was slower than the
  scan of the processor, since both read the same memory and the
  card must first be given a copy of the index; so the search stays
  on the processor and the card is for the model alone, by a
  feature that is off unless it is asked for. The figures of that
  experiment, whose program was not kept: a scan of 100,000 vectors
  of 768 dimensions took 12.1 ms at the median on the card of the
  processor and 8.0 ms on the other, after 0.39 seconds to give the
  card the vectors, where `make bench` had 7.75 ms on the processor
  and 4.27 ms with the integers of 8 bits.
- **The means of `build -g` are not computed on a card**
  (2026-12-09). It was the one thing of that item that was not
  tried, and it is not taken up: a build is run once for an index
  and takes 47.5 s for a million records, a search by text and a
  run of `index` compute no means, and a card would be a second
  toolkit in the executable, beside the one of the model, for the
  one command. The work of the processor that is not the model
  stays on the processor. Waits for review.
- **No build for a card is the one that is distributed.** The one
  for Vulkan is linked to `libvulkan.so.1` and does not start
  without it, and the one for CUDA is 729 MB. The archives for macOS
  are the exception that was not chosen: llama.cpp is built with
  Metal there without the feature, and they list the device `MTL0`
  (2026-12-07).
- **The feature `metal` is tried by the workflow, on a virtual
  card** (2026-12-07): no machine of Apple was at hand, and a runner
  of GitHub has one. Its step with a model file does not fail the
  run, since what a virtual card computes and how fast is read and
  not asked for. It fetches the model file of 16 bits: with the one
  of 4 bits a text alone is 0.997 of what it is among others, on the
  processor as on the card, and the test with a model file, which
  asks for 0.9999, fails.
- **The engine sets no least memory of a card** (2026-12-15). A
  person reported that the variant of Vulkan ran no model on a
  notebook with a GeForce MX110, for the memory of the card; what
  was printed there was not kept, so nothing is measured of it. The
  limit is in the installer of aildb-desktop, which takes a variant
  for a card without a choice only for one of 4 GiB or more: which
  executable and which model a machine gets is chosen there, and
  the engine is given a model and a device and says why it cannot
  load one. Rejected: the engine passing over a card by its memory,
  since what fits depends on the model file, which a small card may
  hold. The run is to be made again with its output kept
  (`docs/TODO.md`). Waits for review.
- **A model of images is a model with a projector, and the engine
  puts its inputs in the form of its chat** (2026-12-15). `Embedder`
  has `images` and `embed_images`, which by default refuse, so an
  engine of texts is as it was; `embed::Options` has the projector.
  The form is not a prefix, since it is also after the input, so
  the caller cannot give it as it gives a prefix: the engine takes
  the form of the chat from the model file (its template, applied
  by llama.cpp to a system line, an input that stands for the real
  one, and the beginning of an answer) and cuts it around that
  input. The system line, `Represent the user's input.`, and the
  vector of the last token are those of Qwen3-VL-Embedding, the one
  model of this kind that was run; another family may want another
  line, which would then be an option. A text of more tokens than
  the model takes loses its end, not the end of the form. `mtmd` is
  a part of the feature `llama` and not a feature of its own: an
  executable with the engine and without pictures is one more build
  to test and to distribute for nothing. The log of `mtmd` is taken
  as that of llama.cpp is. A picture is at most 576 tokens, a
  square of 672 points a side for this model: 1024 took 40 seconds
  of a picture of 2000 by 1500 points in a build that was not
  optimized and 256 took 15, with the same nearest text; the figure
  is a guess between a photograph, for which 256 is enough, and a
  page of text. Waits for review.
- **The most tokens of a picture are an option, 64 to 4096**
  (2026-12-16). `--image-tokens N` of `aildb embed` and `aildb
  index`, and `image_tokens` of `embed::Options`, `None` for 576.
  The name is that of the parameter of llama.cpp
  (`image_max_tokens`) without its `max`, as the other options say
  a limit (`--lines`, `--bytes`). The bounds are guesses and of no
  model: 64 is a picture of 224 points a side for
  Qwen3-VL-Embedding, below which a shape is still told from
  another and little else, and is no less than the least number that the
  projectors of the llama.cpp of the crate 0.1.161 set for
  themselves (1, 2, 8 and 64) but for two, of 70 and of 256; 4096
  is half of the most tokens that a text is embedded with.
  llama.cpp takes the number in the place of the greatest of the
  projector and keeps the least of the projector
  (`set_limit_image_tokens` of `clip-model.h`); what a number below
  that least gives was not run, and nothing reads the least of a
  projector to refuse it. The
  number is in `embed::Options` and not a member of
  `index::Options`: a program that makes an `index::Options` with
  every member, as aildb-desktop does, is changed in nothing, and
  one that makes an `embed::Options` with `..Default::default()`
  neither. The cost is that one member of the options of the engine
  is kept by a run where the others are not, which the comment of
  the member says. `Embedder::image_tokens` has a body, so an
  engine written elsewhere compiles. The engine of the tests embeds
  the first words of an image, as many as the number. Rejected: an
  option of the MCP server and of `search --text`, which embed no
  picture and load the model with what the index says. Waits for
  review.
- **An image that cannot be read is an error of its own kind**
  (2026-12-16). `Embedder::embed_images` gives `Error::Image` for
  bytes that the engine makes no picture of, and `Error::Embedding`
  for everything else, so a caller can leave the image and go on
  with the model. In `llama.rs` it is the reading of the points of
  the picture (`Points::read`), which is done before the model is
  asked for anything. What comes after it, the tokens and the
  evaluation, is of the model and stays `Error::Embedding`. Its
  exit status is 3, an
  input that is not valid, and not 7: `aildb embed --image` of a
  file that is no picture ended with 7 before. The engine of the
  tests takes an image whose bytes have `unreadable-picture` for one
  it cannot read and one whose bytes have `fail-embedding` for a
  failure of the model: the pictures of the tests are a head and
  words, so nothing of their bytes could say it otherwise. Rejected:
  a member of the error that is already there, which every caller
  would have to read a text for. Waits for review.
- **The tokens of a picture are counted before the model has them,
  and a picture of too many is made shorter** (2026-12-16). The
  number of `--image-tokens` is given to llama.cpp when the
  projector is loaded (`image_max_tokens`), and the engine took
  what came of it. For a projector that cuts a picture to its size
  (`mtmd_image_preprocessor_dyn_size`, which Qwen3-VL has),
  `calc_size_preserved_ratio` of `tools/mtmd/mtmd-image.cpp` makes
  both sides smaller by the square root of the points over the
  most points, each to a multiple of the side of a patch group
  below it, and no side less than one group: a picture of 3200 by
  32 points with 64 tokens, whose groups are 32 points a side, is
  made 2560 by 32, which is 80 tokens, and the model was given
  them. `Images::fitted` counts the tokens of the chunks of the
  kind of an image (`mtmd_input_chunk_get_n_tokens`) after
  `mtmd_tokenize`, which cuts the picture and asks the model for
  nothing. A picture of more is made shorter along its longer side
  alone and counted again, up to 8 times. The shorter side is
  already one row, so nothing is gained by it, and the tokens of
  one row go with the square root of the longer side, so the side
  is multiplied by the square of the number over the tokens
  (`points::shorter`): 3200 by 64² over 80² is 2048, which is 64
  tokens at the first try. The points are made fewer from the
  picture as it was read, each the mean of those it covers by
  sums of integers (`points::shrink`), in `points.rs`, which calls
  nothing of llama.cpp and is tested without a model. One that is
  still over is `Error::Image`: a run says it among `skipped`, and
  the model never has a picture of more tokens than the index
  says. It is of the bytes and the number alone, so the same file
  gives it again, and another number makes the index anew. Nothing
  is other for a picture that llama.cpp makes within the number:
  its points are given as they were read. The cost is that such a
  picture is no longer in the ratio of its sides, which llama.cpp
  had given up already when it kept the shorter side. Rejected: to
  refuse every picture that is over, which leaves a panorama out
  of an index for a few tokens; to cut the picture and not press
  it, which leaves part of it out; and to make the picture smaller
  before llama.cpp has it by the patch of the model, which the
  library gives no function to ask for. `Llama::tokens_of_image`
  is public for the test with a model
  (`tests/embed_image_tokens.rs`), which counted 64 for 3200 by
  32 and for 32 by 3200 points of 64, and 576 for 24000 by 32 and
  32 by 24000 of 576. Waits for review.
- **A picture that is not read for what the machine lacked is no
  image that cannot be read** (2026-12-16). `Error::Image` makes a
  run of the index take the record and the bytes of the file of
  before out, write its entry with the sum of the new bytes and no
  chunk, and say it among `skipped`: every run after it finds the
  sum and does not ask again. That is right only for what the
  bytes say. The engine gave it for every picture that the reader
  gave nothing for, and the reader gives nothing without memory
  too: a picture of 10000 by 10000 points written over one that
  was indexed, in a run under `ulimit -v 2990000`, left the index
  with no record and no bytes of the file, and a run with memory
  found it unchanged. `Points::read` now tells the two by the
  reason of `stbi_failure_reason`: `outofmem`, which stb_image
  says for memory that `malloc` did not give, is
  `Error::Embedding`, and so is a picture that was not read with
  no reason said. The second is found by a call before each
  picture with one byte that is no picture, whose reason, that the
  bytes are of no kind it knows, is a text at one place of the
  library: the reason is a variable that keeps what the last
  failure said, and `stbi_zlib_decode_malloc_guesssize_headerflag`
  gives nothing and says nothing when its first `malloc` fails, so
  a reason that is still that text after a picture of PNG or of
  JPEG was not read was said by nothing; no such file has it of
  its own, since the test of its kind passes by its first bytes,
  but when the memory for the test of JPEG is not given. A run
  ends with status 7 for both and publishes nothing of the file.
  What stb_image leaves unsaid for bytes that are no picture, and
  the `outofmem` that it says for a size that it does not compute
  in an `int`, are told from memory by the bytes, in the decision
  under this one. Memory that llama.cpp is not given after the
  points are read is `std::bad_alloc` in C++, which ends the
  process. Rejected: to say such a picture among `skipped` and
  name it in `stale`, so that the next run reads it: the run would
  go on, and would take the record of before out while it has
  none to put in its place. `tests/index_image.rs` has an engine
  that fails once on a picture and embeds the same bytes at the
  next run, with the record and the bytes of before kept between
  the two. Waits for review.
- **The bytes say whether a picture without a reason is none**
  (2026-12-16). A picture that stb_image did not read and gave no
  reason for was taken for one without memory, and a run ended
  with status 7. It gives up some files that are no picture
  without a reason too: `stbi__parse_zlib` returns 0 for a block
  of DEFLATE of the kind 3 and says nothing
  (`vendor/stb/stb_image.h` of the crate `llama-cpp-sys-2`
  0.1.161, line 4495). A file of PNG of 64 by 48 points with that
  block ended every run of its directory with status 7, and no
  index was published. The source was read for every return of
  the readers of PNG, of zlib and of JPEG that fails and calls no
  `stbi__err`. Of PNG and zlib: that block; the chunks `IDAT`
  that are 2 GiB together (`(int)(ioff + c.length) < (int)ioff`);
  and the two requests of memory of `stbi_zlib_decode_malloc*`,
  which are of the machine. Of JPEG: a scan that names a part
  that the frame has not (`return 0; // no match` of
  `stbi__process_scan_header`), and the tables of Huffman codes
  and of quantization that end at another byte than their length
  says (`return L==0` of `stbi__process_marker`); its five
  requests of memory all say `outofmem`. And `outofmem` is said
  for a size that `stbi__malloc_mad3` does not compute in an
  `int`, with no request: the points of a PNG of 16 bits, or with
  a colour that is clear, of 2 GiB or more as they are laid out.
  `embed::check::unread` is asked when stb_image says nothing or
  `outofmem`. For PNG it walks the chunks to `IEND`, unpacks the
  `IDAT` as a raw stream of DEFLATE with `flate2::Decompress`
  into one buffer of 64 KiB that is written over, without the
  two bytes that begin a stream of zlib unless the file has a
  chunk `CgBI`, as stb_image does, and says the three things
  above. What it says nothing of is taken for memory. It is no
  stricter than stb_image where that is known: the sums of the
  chunks and of the stream, a stream that ends early and a chunk
  that ends after the file are not looked at. `flate2` was in
  the executable already, for the packages of ZIP (the crate
  `zip`) and for `lopdf`; it is named in `Cargo.toml` now, with
  no feature of its own, and `Cargo.lock` names no crate more.
  For JPEG the rule is the other way: stb_image tries every file
  as PNG first, which leaves the reason `bad png sig`, and that
  reason still there after a file of JPEG was not read says that
  the reader of JPEG gave up without a word, which by its source
  it does for bytes alone; so it is `Error::Image`, with the
  words of `check::unread` when the scan is what it found. The
  call of one byte before each picture is still what tells
  nothing said, for PNG. The engine of the tests asks
  `check::unread` of every image, so a test of the index has the
  file without a model. Left: a stream of PNG that unpacks to 4
  GiB or more, for which stb_image says `outofmem` when it can
  count no further (`stbi__zexpand`), is a failure of the engine
  at the end of what the system gives; a stream that stb_image
  unpacks and `flate2` refuses, of which none is known, would be
  said as no picture when the cause was memory; and another
  version of stb_image may give up other files without a reason,
  so the source is read again when the crate is another.
  Rejected: to take everything without a reason for bytes, which
  is the loss of a record that the decision above closed; and a
  reader of PNG in Rust for the whole file, which is a
  dependency more for what the three checks say.
  `tests/embed_check.rs`, `tests/index_image.rs` and, with a
  model, `tests/cli_embed.rs`. Waits for review.
- **A file of JPEG is asked of its bytes before stb_image reads
  it** (2026-12-16). The reason was looked at only when stb_image
  gave no points. After the frame, `stbi__decode_jpeg_image`
  answers a segment that `stbi__process_marker` does not take with
  `return 1` (line 3440 of the source above), where before the
  frame `stbi__decode_jpeg_header` returns 0 (line 3376): the
  points come back, and before the first scan no scan was read
  into them. They are what `stbi__malloc` gave, so two such files
  had two vectors, and each was a record that a run kept. Every
  failure of `stbi__process_marker` goes that way, not the length
  of a table alone: no marker where one is to be, an interval of
  another length than 4, a table of quantization of a kind or a
  number that there is not, a table of Huffman codes of a kind
  that there is not, of more than 256 codes or of more codes of a
  length than fit (`stbi__build_huffman`), a segment of an
  application or a comment of a length below 2, and a marker it
  does not know, as a second frame; and the end of the picture
  (`EOI`) or of the file right after the frame leaves the loop
  with no scan too. `check::unread` walks the file as that code
  does, with a byte of zero after the last one as `stbi__get8`
  gives, and says any of them before the first scan, on either
  side of the frame, since before the frame stb_image surely gives
  no picture: one answer and one text for both. The engine asks
  it of every file of JPEG before it calls stb_image, which costs
  the head of the file. What is not said, so that no picture that
  stb_image reads rightly is refused: a frame that it refuses,
  which it says; a number of lines (`DNL`) of another height,
  which it says; and everything after the head of the first scan.
  After a scan the same `return 1` ends the reading with the scans
  read so far: for a file of one scan that is the whole picture,
  and what follows it is taken as stb_image means to take what
  follows a picture (`stbi__skip_jpeg_junk_at_end`, and a scan
  that ends early is read with zeros); for a file of several scans
  it is a part, the first passes of a progressive picture or one
  colour of three, the others as the memory was. That is left: to
  refuse it the scans would have to be walked, which is the
  reader written again, and a picture that was cut in a scan is a
  part in the same way and is meant to be read. On 2026-12-16 the
  walk said nothing against 160 files that Pillow wrote of three
  kinds of colours, with and without several scans, tables of
  their own, intervals, a profile of 70000 bytes and a comment,
  three that FFmpeg wrote, and the 55 files of JPEG of the system
  directories of the machine. The engine of the tests asks the
  same walk, so the pictures of JPEG of the tests have the head of
  a scan after their frame (`jpeg_begun`), and `jpeg_parts` of
  `tests/common/mod.rs` is a picture of 64 by 48 points that the
  test writes, which Pillow, FFmpeg and stb_image read. The
  reader of JPEG has the number 3 for it, since a change after
  this one of the same day (`index-directory.md`): an index that a
  build of the number 2 made of such a file would keep its record
  until the file is another. Waits for review.
- **The engine reads the points of a picture with stb_image
  itself** (2026-12-16). It called `MtmdBitmap::from_buffer`, which
  is `mtmd_helper_bitmap_init_from_buf` of llama.cpp
  (`tools/mtmd/mtmd-helper.cpp`): that function asks `stb_image`
  for the points, and when it gives none goes on, in a library
  compiled with `MTMD_VIDEO`, to `mtmd_helper_video_init_from_buf`,
  which starts `ffprobe` and `ffmpeg` from the `PATH` on the bytes
  and takes a frame of what they give. `MTMD_VIDEO` is `ON` in the
  `CMakeLists.txt` of `tools/mtmd` unless it is set, and the
  `build.rs` of the crate `llama-cpp-sys-2` 0.1.161 has no feature
  for it and gives CMake the variables of the environment whose
  names begin with `CMAKE_` or `GGML_` alone, so nothing sets it
  and the library of every build had it. A picture of PNG of 256 by 256 points without its chunk
  `IEND` ended `aildb embed` with status 3 on a `PATH` without the
  programs and was embedded with FFmpeg 8.0.1 on it; an index kept
  the one or the other answer, since a picture that is not read is
  one of `skipped` until its file is another. The engine now calls
  `stbi_load_from_memory` itself, for three bytes a point as that
  function did, and gives the points to `MtmdBitmap::from_image_data`
  (`mtmd_bitmap_init`): no program is started, and the points of a
  picture that was read are byte for byte those of before, so no
  vector of an index is another and no figure of an evaluation was
  run again for it. The three functions of stb_image are declared
  in `llama.rs`: `mtmd-helper.cpp` defines `STB_IMAGE_IMPLEMENTATION`
  without `STB_IMAGE_STATIC`, and the header declares them `extern
  "C"`, so the library `mtmd` that is linked has them (`nm` of
  `libmtmd.a` names the three as `T`). A crate that hid them would
  not link, which a build says. The engine takes only bytes that
  begin as a file of PNG or of JPEG: `stb_image` reads other
  formats, one of which has no head. The text of the error has the
  reason of `stbi_failure_reason` when it is letters, digits and
  blanks: the reason of a chunk of PNG that is not known begins
  with the four bytes of its name, which are of the file. The
  bitmap has no name (`mtmd_bitmap_set_id`), which llama.cpp has
  for a cache of its server and nothing of a vector. Rejected: to
  build the library without `MTMD_VIDEO`, which is a variable of
  CMake that the crate gives no way to set and that a program
  which names aildb as a dependency would have to set too; a
  decoder of PNG and of JPEG in Rust (the crates `png` and
  `zune-jpeg`), which are two more dependencies and give other
  points of a picture of JPEG than `stb_image`, so every vector of
  such a picture would be another. `tests/cli_embed.rs` has the
  test with a model, which is run by hand. Waits for review.
- **llama.cpp gives the embedding of an image in the space of the
  texts of a model** (2026-12-09). The experiment that step 5 began
  with was made on the development machine, with a program that is
  not kept: the crate `llama-cpp-2` 0.1.161 with its feature `mtmd`,
  the model Qwen3-VL-Embedding-2B as a GGUF of 4 bits and its
  projector of 16 bits (the repository
  `gorse-io/Qwen3-VL-Embedding-2B-GGUF`, Apache-2.0, two files of
  1.1 GB and 0.8 GB), on the processor. A text and an image are each
  put into the chat form the model was trained with, after the
  system line `Represent the user's input.`; the image is a bitmap
  that `mtmd` cuts into tokens and evaluates into the context, and
  the vector is that of the last token (the pooling `last`),
  normalized. Four pictures drawn for it, three shapes of one colour
  each and a page with the lines of an invoice, were each nearest by
  the cosine to the text that says what it shows among six texts,
  far from the next one, and the three shapes nearer to each other
  than to the page. So the item is no longer whether it can be done.
  What it asks of the engine, none of it built: a model that is two
  files, whose identity is both; `Embedder` given the bytes of an
  image as well as a text; a second library of llama.cpp in the
  executable (`mtmd`, with its readers of pictures); and a time for
  an image that is of seconds on a processor, where a text is of
  milliseconds. A model of that kind is not the model of an index of
  texts, so an index has one or the other. Waits for review.
