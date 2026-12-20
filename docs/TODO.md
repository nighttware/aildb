# TODO

The work that is left, step by step, in the order it is taken. An item
is a checkbox under the section of its step. One item is one commit,
with its tests and its documents. When it is completed it is moved to
`BACKLOG.md`, under the same section; a step of which nothing is left
has no section here. The decisions behind the steps are in
`.agents/knowledge/architecture/`, and the questions still to be
decided in `.agents/knowledge/status/open-items.md`.

## Goals for v0.4.0

Search a directory in words and find a picture by what it shows, a
range of cells in an Excel workbook or a passage in a Word document,
alongside text files and the text of PDF pages. Start with PNG, JPEG,
`.xlsx` and `.docx`. Keep the originals of these four formats in the
same portable `.aildb` file so they can be recovered without the
source directory. All processing stays local, without a daemon.

The longer-term goal is to attach any file and add readers for more
kinds of content, including video. The items marked **v0.4.0** below
are the work for this release. The implementation suggestions are
open for review.

## 5. Embeddings in the process

- [ ] Metal on a card of Apple that is no virtual one: the feature
  was built and its test passed on a runner of GitHub, whose virtual
  card took three times what its processor took
  (`docs/embedding.md`).
- [ ] The variant of Vulkan on a card of less than 4 GiB, as the
  GeForce MX110 on which a person reported on 2026-12-15 that no
  model ran: `aildb devices` and the run of each model there, with
  what they print kept, and whether the error names the memory
  (`docs/embedding.md`).
- [ ] A text of Qwen3-VL-Embedding-2B embedded among others has the
  cosine 0.9964 with the same text alone, where nomic-embed-text has
  0.999999: find why (`docs/embedding.md`).
- [ ] A model of images on a card: the projector and a picture were
  run on the processor alone.

## 6. The index of a directory

- [ ] A file that has the head of a picture and that the engine
  cannot make one of ends the run, as a text the engine fails on
  does: say it among `skipped` and go on, once the engine tells a
  picture it cannot read from a failure of the model.
- [ ] An option for the most tokens of a picture, which is 576.

### After v0.4.0

- [ ] Allow any file to be attached and recovered by path even when
  no reader can produce a searchable record for it.
- [ ] Add readers for older Excel and Word files (`.xls` and `.doc`),
  PowerPoint and OpenDocument, reusing the chunk and location fields.
- [ ] Use local OCR to extract text from pictures and scanned PDF
  pages. Keep the image path or page number with the text.
- [ ] Transcribe audio locally and index passages with start and
  end times.
- [ ] Index representative video frames and the audio transcript
  with timestamps so a result identifies a scene.

## 7. The MCP server

- [ ] **v0.4.0** Return the same source locations from the MCP
  `search` tool and `aildb search --text`. Include the path and
  format, plus the sheet and cell range or the position in the
  document where applicable. Keep binary attachments out of text
  results.

## 8. The desktop interface

The window is the program `aildb-desktop`, in a repository of its
own since 2026-12-06; what is left of it is in its `docs/TODO.md`.

## 9. Measurements and evaluation

- [ ] **v0.4.0** Test a directory with text, PDF, PNG, JPEG, Excel
  and Word files on Linux, Windows and macOS with the test embedder.
  Check the returned paths and locations through the CLI and MCP.
- [ ] **v0.4.0** With a local multimodal model, measure the rank of
  the expected picture, cell range, paragraph and table for queries
  in words. Measure indexing time, peak memory, search latency and
  index size with and without stored originals.

- [ ] The latency target waits for review: a warm search of
  1,000,000 records of 768 dimensions at the 99th percentile within
  50 ms with 0.95 of the ten best records. The exact search with
  the integers of 8 bits met it on the machine of
  `docs/performance.md`, and on 2026-12-10 with a million passages
  of text that the engine embedded, 34.13 ms
  (`docs/evaluation.md`).

- [ ] A search by the words themselves, beside the vectors or in
  their place, for a query that is a code or an abbreviation: of the
  eight queries of `example/eval-pt` that are a code of a text, both
  models that were compared find five or six at the first place
  (`docs/evaluation.md`). To be tried against those labels, with the
  result of a search without it kept as it is.
- [ ] The corpus `ail` with Qwen3-Embedding, and a file of Qwen3 of
  4 bits, which the comparison of 2026-12-15 did not measure.
