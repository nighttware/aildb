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
alongside text files and the text of PDF pages. Find a passage by
what someone says in a recording or video and a scene by what it
shows, even in a silent video. Give the interval to play in
aildb-desktop v0.2.0. Keep one original per indexed path in the
portable .aildb file by default. All processing stays local, without
a daemon.

The items marked **v0.4.0** below are work for this release. The
implementation suggestions are open for review.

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

- [ ] **v0.4.0** Transcribe a recording in Portuguese with a
  multilingual model, and one larger than `tiny`. An option for the
  language that is spoken, kept in the index. `aildb index
  --speech-model` names the model of speech since 2026-12-18, and
  `Config::speech` and `Config::images` say what an index takes
  (`BACKLOG.md`, `docs/speech.md`).
- [ ] The engine of speech on a graphics card, and its build on
  Windows and macOS with the C++ compiler of each.

## 6. The index of a directory


### Audio and video for v0.4.0

- [ ] Say the tracks of a recording that are not read beside the
  one that is, and the packets that could not be decoded
  (`Sound::tracks`, `Sound::unread`): a run says a file of which
  nothing is read, since 2026-12-18 (`BACKLOG.md`).
- [ ] Decode VP8, which no crate compiles alone, HEVC and AV1, and
  a video that is cut, which the readers of MP4 and of Matroska of
  Symphonia give nothing of. The library reads the frames of H.264
  and of VP9 since 2026-12-18 (`BACKLOG.md`, `docs/media.md`).
- [ ] The build of OpenH264 and of libvpx on Windows and macOS, and
  in the container of `make dist`. The archives of a release have
  the decoder of H.264, compiled from its sources, as it was decided
  on 2026-12-18 (`NOTICE`).
- [ ] Decode Opus, which Symphonia does not, and apply the list of
  edits of a file of MP4, by which its sound of AAC is some
  hundredths of a second late.
- [ ] aildb-desktop matches every variant of `Place` and gets an
  arm for the interval, and makes an `index::Options` with every
  member, which has `speech_model` since 2026-12-18.
- [ ] The rank of a record of text beside one of a picture: for a
  query in words, a model of images scores a passage of speech
  that has nothing of the query above the picture and the scene
  that show what is asked for, so the records of speech of a
  directory are first. Measured on 2026-12-19 with
  Qwen3-VL-Embedding-2B (`docs/speech.md` has the directory); what
  a search or the window does about it is to be decided.
- [ ] Say a track of pictures that is not read, as one of HEVC,
  of a video whose sound gave records: it is said today only of a
  video of which nothing was read. And decode HEVC, which a
  telephone films in: a decoder that is compiled in, under a
  licence that is accepted, with what its patents ask. More frames
  of a scene find nothing in a video that is not decoded.
- [ ] The results of one video beside one another: with a scene
  each window, the first results of a query are often of one file.
  Try them as one result, of the frame with the best score and its
  time, for a search that asks for it, and a search of one modality
  alone in aildb-desktop; the order of the library stays as it is.
- [ ] Read the turn that a file of Matroska says of its pictures,
  and follow one that is a mirror: the turn of MP4 and of QuickTime
  is read since 2026-12-19 (`BACKLOG.md`).
- [ ] The scenes of the videos of a camera with the window, on a
  copy with queries whose answers are known: `make eval-media` is
  of drawings.
- [ ] A run that is ended while it reads the videos of an index for
  their scenes again hears those that are left again too, since
  the list has one mark for a file that is to be read again; a mark
  for the pictures alone would spare it.
- [ ] Try overlapping passages of speech, and a cut at the end of a
  sentence where a chunk is full within one. The chunks are cut at
  pauses and at the bytes of a chunk since 2026-12-18
  (`BACKLOG.md`).
- [ ] Index the scenes of a video that is filmed with a model of
  images that is one, and say what it finds: on 2026-12-18 such a
  model found three scenes of one colour each by the name of the
  colour (`install.md`), and nothing else was tried. Measure the three numbers by which a
  scene ends on videos that are filmed, and whether BT.709 is to be
  told from BT.601. Count the videos of an index without a model of
  images, as the pictures are counted.
- [ ] Provide seekable access to the original through the library
  without copying the whole file into memory. Expose the indexed
  file identity for local playback. The frames of a video are read
  so since 2026-12-19 (`Video::kept`, and `sum_until` for the
  identity of a file that is open): what is left is the sound for
  a player, and a seek to a time. A recording has one attachment
  with `--store on` and neither transcript nor bytes with `--store
  off` since 2026-12-18 (`BACKLOG.md`).
- [ ] A recording whose run was ended is heard from its beginning:
  keep what was heard of it. Test a process that is killed while it
  hears, and reindexing after other limits of a chunk and other
  settings of frame sampling.
- [ ] Evaluate grouping overlapping matches from one file for display.
  Compare with individual results, keeping the best score and the
  evidence for each match without changing exact vector search.

### After v0.4.0

- [ ] Allow any file to be attached and recovered by path even when
  no reader can produce a searchable record for it.
- [ ] Add readers for older Excel and Word files (`.xls` and `.doc`),
  PowerPoint and OpenDocument, reusing the chunk and location fields.
- [ ] Use local OCR to extract text from pictures and scanned PDF
  pages. Keep the image path or page number with the text.
- [ ] Search for sounds other than speech, such as music and alarms.
- [ ] Export a matching interval as a separate media file.

## 8. The desktop interface

The window is the program `aildb-desktop`, in a repository of its
own since 2026-12-06; what is left of it is in its `docs/TODO.md`.

## 9. Measurements and evaluation

- [ ] **v0.4.0** Test with simulated transcription and embeddings
  offline. Cover speech midway through a recording, silent video,
  two kinds of match in one video, corrupt input, both storage modes,
  a moved index and regressions in the other readers. Compare the
  intervals from the library, CLI and MCP with known answers.
- [ ] **v0.4.0** Add `make eval-media` with labelled intervals and
  reference transcripts. Measure rank, interval overlap, word error
  rate, indexing time, peak memory and index growth with real models
  on CPU and GPU.

- [ ] The scripts of the other evaluations (`eval.sh`, `eval-pt.sh`,
  `eval-files.sh`, `eval-large.sh`, `eval-text.sh`, `answer.sh`,
  `parts.sh`, `pdfs.sh`) look for what cargo built under `target`
  or `CARGO_TARGET_DIR`, and find nothing where a file of the
  configuration of cargo names another directory, unless `BIN`
  says it where a script takes one: take the files that cargo says
  it built, as `eval-media.sh` does since 2026-12-19.

- [ ] The least words of a chunk that a blank line ends, 16, are
  not measured: every number from 10 to 18 cuts the directory of
  `make eval-files` the same. A chunk of a few words is still what
  the limits cut, what a text ends with and what a page of a PDF
  file is cut into: to be measured on a directory that has such
  texts, and with `make eval` (`docs/evaluation.md`).
- [ ] `make eval-files` with photographs, scanned pages and a
  directory of a size that measures a model, and on a card.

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

## 10. Distribution

- [ ] **v0.4.0** Check codec and transcription library licences and
  update NOTICE as required. Test the archives on Linux, Windows and
  macOS with local models, offline and without external players,
  decoders or services.

- [ ] The release of 0.4.0: the branches of the version merged into
  `main`, the tag `v0.4.0` on the last merge and the five archives
  of the workflow in its release, which are the owner's.
  aildb-desktop 0.2.0 names the engine by that tag.
