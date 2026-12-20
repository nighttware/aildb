---
title: The embedding engine
last-verified: 2026-12-15
sources: docs/embedding.md, src/embed/, tests/cli_embed.rs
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
  page of text, and no option sets it yet. Waits for review.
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
