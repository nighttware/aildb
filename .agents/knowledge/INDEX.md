# Knowledge index

The pages here are about aildb in Rust. The decisions of aildb in AIL, which this engine follows, are in the knowledge base of that repository (https://github.com/nighttware/aildb, `.agents/knowledge/`).

## architecture
- [Starting point](architecture/starting-point.md) — why a new engine in Rust; one executable, embeddings in the process, no provider that is a command, a new file that is appended to; where each open item of aildb in AIL went; what waits for review
- [The file format](architecture/format.md) — a header and blocks, a head that is checked and parts that only `check` sums, records as a name and typed fields with the keys of a segment, sections for what a command keeps, no schema of the whole file, a part made twice by a writer that holds no vector; chosen by the agent, to be reviewed
- [The search](architecture/search.md) — scores of binary32 in 16 partial sums so that they are the same bits everywhere and the loop is vectorized; ties by place; integers of 8 bits as bounds, not as an approximation; filters on rows
- [The embedding engine](architecture/embedding.md) — llama.cpp by the crate `llama-cpp-2` without OpenMP, a trait between it and everything else, a context for each call, the fake engine behind a feature, the prefixes left to the caller; what the build needs
- [The index of a directory](architecture/index-directory.md) — one file with the configuration and the manifest in its root, no cache of vectors, records found by their field `path`, batches that are published, what makes an index anew, the refresh before a search by text
- [The MCP server](architecture/mcp.md) — the protocol written here and no SDK, one process of the client with the model loaded, the file mapped again by its length, time and number, a failed search as a result
- [Recordings and videos](architecture/media.md) — an interval in milliseconds as the place of a record, `speech` and `visual`; whisper.cpp compiled here with the ggml of llama.cpp behind a trait, Symphonia for the containers and the sound, a resampler written here, samples on the time of the playing; what was tried of OpenH264 and of VP9, FFmpeg only to compare with
- [Distribution](architecture/distribution.md) — the archive for Linux built in a container of AlmaLinux 8 with the C++ library linked in, one archive a system and a processor built on such a machine, the image without the window

## testing
- [Measurements and evaluation](testing/measurements.md) — what the bench times and what it leaves out, queries near and anywhere, a run on an idle machine, the corpora taken as they were
- [What a search by recall misses](testing/recall-width.md) — why a query unlike the records found less than was asked for, the share widened by what is asked for, the groups read in steps and chosen again before each, in one segment and in several, why `build` does not measure the width, where the time goes, and what it costs at one and at ten million records, with word vectors and with passages, and in two to sixteen segments, what is lost query by query, `dot` with records of many lengths, `l2` by the same rule, `dot` with less of the table and a lesser scale, why a step has more groups in an index of many segments, two to sixteen segments at ten million records, why the share has a least value and six groups are read before it is measured, what each of these two does alone, how much the drawing of the groups moves the result, what is missed in a collection of uneven topics, and why no exact search takes the place of the last steps
- [Many searches at once](testing/readers.md) — how many searches a second one process gives to one and to 32 readers, that eight are enough, what a limit of searches at once does for queries that arrive at a rate, how many fewer are answered since the share has a least value, and that ranking the groups by all the threads costs nothing under load
- [What reading the integers takes](testing/reading-integers.md) — the loop over the integers that the compiler took apart, why it is a function of its own, AVX2 chosen as the program runs, a processor without it, and what each gives at one and at ten million records and with fewer threads; what `build` gains, and a search with 4 to 32 GB of memory
- [The two builds of the tests](testing/features.md) — every test once as the executable is distributed and once with `fake-embedder` and `failpoints`; what each feature adds and how a test shows that the usual build has neither

## status
- [Open items](status/open-items.md) — the decisions still to be taken or reviewed
