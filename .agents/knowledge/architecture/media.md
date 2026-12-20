---
title: Recordings and videos
last-verified: 2026-12-19
sources: docs/index.md, docs/media.md, docs/speech.md, src/index/scene.rs, tests/index_scene.rs, src/embed/fake.rs, src/index/video.rs, tests/index_video.rs, src/index/speech.rs, src/index/mod.rs, src/index/state.rs, tests/index_speech.rs, src/index/audio.rs, tests/index_audio.rs, tools/media-fixtures.sh, docs/TODO.md, src/index/source.rs, src/index/extract.rs, src/transcribe/, build.rs, vendor/whisper.cpp, tests/index_interval.rs, tests/transcribe_fake.rs, tests/transcribe_model.rs, tests/transcribe_voice.rs, vendor/silero-vad
status: current
---

# Recordings and videos

What was chosen for the recordings and the videos of version 0.4.0,
from 2026-12-18. It waits for review. The work is the items of
`docs/TODO.md` under "Audio and video for v0.4.0"; this page has
the decisions and what was tried before them.

- **The place of a record is an interval in milliseconds**
  (2026-12-18). `extract::Place::Interval` and
  `source::Place::Interval` have a modality, `speech` or `visual`,
  `start_ms`, which is of the interval, `end_ms`, the first
  millisecond that is not, and for a scene `frame_ms`, the time of
  the frame that was embedded. They are from where the file begins
  to play, so that a player seeks to `start_ms` as it is. The
  record has them as fields of those names with `modality`, and
  neither `start` nor `end`: a line and a block are counted, a time
  is not, and a filter `start_ms>60000` reads as what it is. Its
  name is `<path>:<modality>:<start_ms>-<end_ms>`, so that what is
  said and what is shown in one interval of one file are two names.
  `source::of` takes a record for an interval when its `language`
  is one of `extract::MEDIA` and it says a modality; a record of
  another language that has such a field is what its other fields
  say. Rejected: seconds as a fraction, which a binary64 does not
  keep as it was written; the interval in `start` and `end`, which
  every other format has as numbers that are counted from 1; an end
  that is of the interval, which makes the length `end - start + 1`
  and two intervals that follow one another differ by one.
- **`Place` has a variant more, and a program that matches every
  variant is changed** (2026-12-18). aildb-desktop does, in
  `src/work.rs`: it is changed when it names a revision of the
  engine that has the variant, which its `docs/TODO.md` plans for
  0.2.0. `docs/install.md` says it among what a program changes.

- **The engine of speech is whisper.cpp, compiled here with the
  ggml of llama.cpp** (2026-12-18). What the trial below found is
  what `build.rs` does: the three files of whisper.cpp 1.8.3 that
  are no ggml are in `vendor/whisper.cpp`, as their tag has them,
  and are compiled with `cc` against the headers that
  `llama-cpp-sys-2` installs. The feature `whisper` is on by
  default, since the engine links and runs in the executable that
  has llama.cpp, and it needs `llama`, whose ggml it computes with.
  The version is the one that `whisper-rs` 0.16.0 carries, which
  compiled with ggml 0.26.0 as it is; `v1.9.6` includes headers of
  other files of its own and was not taken. Rejected: the crate
  `whisper-rs`, which does not link beside llama.cpp;
  `llama-cpp-sys-2` with `system-ggml` and the ggml of whisper.cpp,
  which is 0.9.5 where llama.cpp is written for 0.26.0; a second executable for speech, which is a program
  that is started, where aildb is one executable; and a library
  that is loaded, which an archive would carry beside the
  executable.
- **Rust calls functions of C that are written here, and no
  structure of whisper.cpp** (2026-12-18). `shim.cpp` fills
  `whisper_full_params` from `whisper_full_default_params` and
  gives the segments back as numbers and a text. The parameters of
  whisper.cpp are a structure of some forty members that changes
  between versions: laid out in Rust by hand it would be wrong
  silently after a change of the files, and generated bindings
  need `bindgen` for one header. Rejected: the bindings that
  `whisper-rs-sys` generates, which come with its build of ggml.
- **A trait between the engine and everything else, and an engine
  of the tests in which a tone is a word** (2026-12-18).
  `Transcriber::transcribe` takes samples of 16 kHz and gives
  passages with their times, as `Embedder` is between llama.cpp and
  the rest. The engine of the tests, `fake-speech:`, hears a tone
  of `n` times 100 Hz as the word `n` and 300 ms of silence as the
  end of a passage, in tenths of a second: a test writes a sine and
  knows the words and the times, through any reader and any
  change of the rate that keeps the pitch. Rejected: an engine that
  reads the words from a file beside the recording, which tests
  nothing of the samples a reader gives. It is behind the feature
  `fake-embedder`, with the engine of the embeddings.
- **What is no speech is no passage** (2026-12-18). The tokens
  that are no speech are suppressed, and a segment that is one note
  between brackets or parentheses is dropped, so that silence gives
  nothing to embed. Each call has no context of the one before, so
  that what a file gives does not depend on which file was read
  before it.

- **Symphonia reads the containers and decodes the sound**
  (2026-12-18). It is in Rust and compiled into the executable, on
  every platform, with nothing of the system: `symphonia` 0.6.1,
  with the features of the nine formats and no other. It is under
  the MPL 2.0, which asks that the source of its files be at hand:
  `NOTICE` says where. Rejected for the sound: FFmpeg linked in,
  which is a build of C for five archives and a licence that
  depends on how it was configured, where Symphonia covers all but
  Opus.
- **The samples are sampled again here, with no crate**
  (2026-12-18). A sinc under a window of Hann, cut at half the lower
  rate, in `audio.rs`: some sixty lines, which feed on parts of any
  length and give the same samples whatever the parts are, as a
  test shows. Rejected: the crate `rubato`, a dependency with its
  own for one function; and taking every nth sample, which makes a
  tone above 8 kHz one that was never there.
- **A sample is at its time of the playing whatever was lost**
  (2026-12-18). Silence is put where a packet says a time after the
  samples that came, so that the place of a sample is its time and
  an interval of a record needs no table. The time of a packet with
  what its decoder trims from its start is taken, since a decoder
  of Vorbis and of MP3 drops what the encoder put before the sound.
- **The format is the name and the bytes, both** (2026-12-18), as
  for every other reader: a text named `.mp3` is a text, and a
  recording with another name is passed over. Twelve bytes are
  asked for, where the other readers ask for eight, since a WAV
  file says what it is at the ninth.
- **The recordings of the tests are kept, and a script wrote them**
  (2026-12-18). No test can write MP3, AAC or Vorbis without an
  encoder: `tests/media` has five files of a few kilobytes, and
  `tools/media-fixtures.sh` is how ffmpeg wrote them. A WAV file is
  written by the test that reads it.
- **The engine of speech of the tests hears by quarters of a
  window** (2026-12-18). A codec leaves a little sound around a
  tone and may move it by some hundredths of a second: a window is
  a word where three of its four quarters are that tone, counted
  between samples that are loud, and a window that is loud and no
  one tone is of the passage and adds no word.

- **A recording is read outside the readers of `extract.rs`**
  (2026-12-18). A reader there is given the bytes of a file and
  gives its chunks; a recording is not to be held, and its chunks
  are known when a model has heard it, which takes minutes. So the
  run knows it by `audio::of`, sums it as it reads it, and hears it
  when its turn comes, alone in its batch, as a text that is read
  in parts is. It is named among the readers of a manifest
  (`media`), so that an index written before is read again for such
  files.
- **The model of speech is no part of what makes an index anew**
  (2026-12-18). The vectors are those of the model of texts
  whatever heard the words: another model of speech makes the
  recordings stale and nothing else. Only the files that are a
  recording by their bytes too are put among `stale`, at the scan
  and so before the first root, since the configuration of that
  root already names the new model. Rejected: the model of speech
  in `same_records`, which would embed every text again for a
  change that is not of them.
- **The configuration with a model of speech is the version 4**
  (2026-12-18), as the one with a projector is the version 2: an
  older aildb refuses it, where it would read a changed recording
  as a text and take its records out. It was the version 3 while
  this branch stood beside the one that gives that number to the
  most tokens of a picture, and no released aildb wrote it so: the
  number of the tokens came first, so it keeps 3, and a
  configuration of the version 4 has the number of the tokens too
  where it is not 576.
- **A minute at a time, and the last passage again** (2026-12-18).
  whisper.cpp works on windows of 30 seconds and its passages are
  no longer, so a passage that began in the first half of a minute
  has ended within it; one that began in the second half may be cut
  by the end of the part, and is heard again from its beginning. A
  test has words across two such ends. Rejected: the whole
  recording at once, which is 230 MiB of samples an hour; and
  overlapping windows whose passages are then matched by their
  text, which is no exact thing.
- **Chunks by the bytes of a chunk and a pause of two seconds**
  (2026-12-18), with no overlap: the passages of whisper.cpp end
  mostly where a clause does, so a chunk ends between two of them.
  The two seconds are a guess and were measured on nothing.
- **A recording without a model of speech is not summed**
  (2026-12-18): it may be of gigabytes, and nothing is made of it.
  It has an entry without a sum, as a file that is too long for
  its reader has.
- **A run that is ended hears the recording again from its
  beginning** (2026-12-18), since its records are of the index
  together. For a recording of hours that is hours lost: to keep
  what was heard is in `docs/TODO.md`.

- **OpenH264 and libvpx by their crates, in the usual build**
  (2026-12-18). `openh264` 0.9.10 compiles OpenH264 2.7.0 with the
  crate `cc`, and `sk-vpx-sys` 0.13.0 the decoder of VP9 of libvpx
  1.17.0: neither asks the system for a library, and the feature
  `video` is of the default ones, as `whisper` is. Rejected: FFmpeg
  linked in, as for the sound; the decoders as libraries of the
  system, which an archive of a release cannot count on.
- **A frame has the least of the times the decoder holds**
  (2026-12-18). OpenH264 is asked for a frame when those shown
  before it were given (`Flush::NoFlush`, and what it holds at the
  end), since asked otherwise it gave 9 of 100 frames of a video
  whose frames are made of later ones. It gives the frames in the
  order they are shown and says no time of them: the times of the
  packets it was given are kept in a set, and each frame takes the
  least. A packet it refuses takes its own time out. `ffprobe` says
  the same times of the videos of the tests.
- **A picture is its planes, and the colours are made here**
  (2026-12-18), by the numbers of BT.601 in integers, for values of
  16 to 235 and of 0 to 255: some thirty lines, where a crate of
  images would be a dependency for them. BT.709, which a video of
  high definition says, is not told apart: the colours of such a
  video are a little off, which a model of images is not known to
  mind and was not measured.
- **A video that is cut gives nothing** (2026-12-18). The readers of
  MP4 and of Matroska of Symphonia refuse a file whose data end
  before its container says, the second when it opens it. It is
  said, tested and left: a reader of one's own for a cut file is
  much work for a file that is broken.

- **A scene by how the values of a frame are spread**
  (2026-12-18): sixteen parts of the range for each of the three
  planes, compared by the sum of their differences, at a frame each
  half second. It needs nothing but the planes the decoder gives,
  costs a pass over the frame, and tells a cut from a picture that
  moves, which changes where its values are and not how many are of
  each. Rejected: the difference of two frames point by point,
  which a camera that moves makes large; and a model of images
  asked for every frame that is looked at, which is a second or
  more each. The numbers 0.35, 0.5 and 0.1 were chosen on the
  videos of the tests alone.
- **A picture that stands still is one scene** (2026-12-18). A
  scene of half a minute is cut only if its picture is no longer
  the one it began with: a slide that is shown for ten minutes is
  one record and not twenty of the same vector.
- **The frame a second into the scene, as a file of PNG**
  (2026-12-18). The engine takes the bytes of a picture file
  (`embed_images`), so a frame is written as one, by
  `picture::written` with the crate `flate2`, which the reader of
  a workbook has in the executable already; no crate of images is
  added. A side of at most 768 points, since a model of images
  makes its own picture smaller than that, and a frame of 4K is 24
  MiB of points for nothing.
- **A video has the records its index has the models for**
  (2026-12-18), speech and scenes apart under one path and one
  original. A video without a sound is among `skipped` only in an
  index that could have nothing else of it. It is counted as
  `speech_skipped` in an index without a model of speech also when
  it has its scenes, since the count says what was not heard.
- **The engine of the tests names the colour of a PNG**
  (2026-12-18). It embedded the words in the bytes of an image,
  and a frame that a codec made has none: for a file of PNG whose
  points it can read it adds the name of the nearest of nine
  colours, so that a test finds the red scene by the word.

- **Silence is a number, not samples** (2026-12-18). The time
  between the samples that came and a packet that says a later
  time was made as one vector of silence and sampled again in one
  call: a track that began three hours into its file had those hours
  made before the first minute was heard, 908 MiB of them at
  22,050 samples a second, and a time of a day or more
  was dropped, which moved everything after it. The reader now
  holds how much silence is left and the packet that follows it,
  gives a second of it in a turn, and the sampler moves its place
  on without a sum once what it holds is silence. A part of silence
  alone is not given to the engine of speech. A day or more ends
  the reading with why. Rejected: seeking past the silence, which
  a container does not always allow and which would leave the time
  of what follows to the reader of each container.

- **A track that was not read whole is said beside the records
  of the file** (2026-12-18). A file was among `skipped` only if
  nothing of it was written, so a video whose scenes were records
  and whose sound was of Opus looked as one that was indexed whole
  in an index that hears, and packets that could not be decoded
  were counted by the reader and said by no one. The list of the
  index has `incomplete`: the path, the track and why, for a file
  that has records. A track the file has not is not one of them,
  and neither is one the index has no model for, which is counted.
  Rejected: such a file among `skipped`, which says that the index
  has no record of a file, and is read so by whoever lists them.

- **The reading of the pictures of a video has a number of its
  own among the readers** (2026-12-18), `visual`, which an
  executable without the decoders does not write. The list named
  `media` alone, the same with and without them, so a video that an
  executable without them had read was passed over by one with
  them for its length and its time, and had no scene until its
  bytes changed. A run that finds the list without `visual`, in an
  index with a model of images, reads the files named as a video
  for their scenes. One whose bytes are those the index has keeps
  what is said in it: the records of its scenes alone leave and
  come, by their field `modality`, and its sound is not opened.
  A video that the index says is not read at all is read whole, in
  an index that hears: its reason was one of both tracks, and the
  sound is to be said beside the scenes as a first run says it.
  Rejected: reading every such video whole, which hears hours again
  for nothing; and a number of `media` that depends on the build,
  which would have every recording heard again too. The test says
  that a run decodes no video by the point `no-video` of
  `src/hook.rs`, since one test cannot be of two builds.

- **The licences of the decoders** (2026-12-18, the review of the
  pull request 69). MIT and Apache-2.0 are preferred; the MPL 2.0
  of Symphonia, whose copyleft is of its own files, and the
  BSD-2-Clause of OpenH264 and BSD-3-Clause of libvpx are taken
  with their notices, and no decoder is to be put in the place of
  another on their account. The patents of H.264 are another
  question than the licence of the source.
- **The archives of a release have the decoder of H.264**
  (2026-12-18). OpenH264 stays compiled from its sources in every
  archive and in the image, as `NOTICE` says, without the licence
  of patents that Cisco has for the binary it distributes; what
  those patents may ask of who distributes an archive is taken by
  the owner of the project. Rejected: archives with VP9 alone,
  which leave most files of MP4 without their scenes; the binary
  of Cisco loaded when it is there, which is another thing to
  install; the decoders of the system, which Linux has not.
- **The engine of speech stays as it is** (2026-12-18, the same
  review): the trait, one ggml, the files of whisper.cpp as their
  project published them, built against each llama.cpp that is
  taken. A port to Rust and a second tensor library are put off.

- **One set of features for what is released** (2026-12-18). The
  archive of Linux and the image were built with `llama` alone,
  named in `tools/dist.sh` and in `Containerfile`, while the usual
  build, which the archives of Windows and macOS are, had the
  engine of speech and the decoders of video: a release for Linux
  heard nothing and saw no scene. `Containerfile` names
  `llama,whisper,video` and `tools/dist.sh` names nothing, the file
  `BUILD` says the features, and `tools/dist-check.sh` refuses an
  archive without them. A variant for a card names the three with
  its own. Whether an archive is released with the decoder of
  H.264 is still open, and is then one change of that line.

## What was tried on 2026-12-18

On Linux x86-64, with programs that are not in the repository, on
files that `ffmpeg` wrote. Nothing of it is a dependency yet: each
is added by the commit that first uses it.

- **whisper.cpp and llama.cpp in one executable.** The crate
  `whisper-rs` 0.16.0 compiles whisper.cpp with the ggml it
  carries, 0.9.5, and `llama-cpp-2` 0.1.161 compiles llama.cpp
  with ggml 0.26.0: the two do not link, the linker names every
  function of ggml twice. A program with two ggml of different
  versions under one set of names would not be sound if it linked.
  `llama-cpp-sys-2` installs the headers of its ggml and says
  where, `DEP_LLAMA_GGML_CMAKE_DIR`, for this. The source of
  whisper.cpp 1.8.3 that is no ggml is three files
  (`src/whisper.cpp`, `src/whisper-arch.h`, `include/whisper.h`):
  compiled with those headers and linked with the ggml of
  llama.cpp, with a few functions of C written beside them so that
  no structure of whisper.cpp is laid out in Rust, it transcribed
  the sample `jfk.wav` of whisper.cpp with the model `ggml-tiny`
  in a program that had started llama.cpp too. So the engine of
  speech can be in the executable that is distributed, with one
  ggml. What it costs: the three files are kept in the repository
  and are of a version of whisper.cpp that compiles with the ggml
  of the llama.cpp in use, which a change of either may end.
- **Symphonia 0.6.1 reads the containers, with the packets of a
  video.** It found the format of WAV, MP3, FLAC, M4A, OGG, MP4,
  MOV, MKV and WebM, and decoded PCM, MP3, FLAC, AAC and Vorbis to
  the end of each file. It has no decoder of Opus: a track of Opus,
  which most files of WebM have, is listed with its codec and
  gives no sample. Since 0.6 a track of a video is listed too,
  with its codec (H.264, VP8, VP9), its size and the configuration
  of the decoder (`avcC`), and its packets come with their time,
  so no second reader of MP4 or of Matroska is needed.
- **OpenH264 decodes H.264, compiled from its source.** The crate
  `openh264` 0.9.10 (BSD-2-Clause) compiles the library with `cc`
  and needs no assembler. With the flush after each packet that is
  its default it decoded only a stream without B-frames; with
  `Flush::NoFlush` and one flush at the end it decoded every frame
  of streams of the profiles Baseline, Main and High that `libx264`
  wrote. A packet of MP4 and of Matroska has each NAL unit after
  its length and is rewritten with start codes, after the SPS and
  the PPS of `avcC`.
- **libvpx: VP9 compiles alone, VP8 has no crate that does.** The
  crates that bind libvpx (`env-libvpx-sys`, `vpx-sys`,
  `media-codec-vpx-sys`) link a library of the system, which an
  archive of aildb cannot count on. `sk-vpx-sys` 0.13.0 carries the
  VP9 decoder of libvpx 1.17.0 and compiles it with `cc`, without
  `configure`, `make` or an assembler, and decoded every frame of a
  stream that `libvpx-vp9` wrote; it leaves VP8 out. `vp9-src`
  builds VP9 alone too, with the build of libvpx. So VP9 can be in
  the executable, and VP8 waits for a build of libvpx that is
  written here or for another decoder.
- **FFmpeg is what the others are compared with.** It wrote the
  samples and counted their frames (`ffprobe -count_frames`). It
  is not linked and not started by aildb.
- **A frame for a program that shows it** (2026-12-19). The preview
  of a scene in aildb-desktop read the video of the directory by
  its path after it summed it by its path, which two files can
  answer, had nothing of an index that was moved, and could not be
  told to end. The library gives the three: `Video::kept` reads the
  bytes that the index keeps through a reader that holds the index
  and asks it for them at each reading, so nothing is copied and no
  `unsafe` is written for a borrow of the mapping; `Video::of`
  takes a file that is open, which was summed by `sum_until`; and
  `next_until`, `sum_until` and `original_until` look at a flag.
  Rejected: a copy of the kept bytes in a file beside the index,
  the whole video on the disk once more; a seek to the frame, which
  needs the key frame before it and is the work of the player
  (`docs/TODO.md`). Waits for review.
- **A detector of a voice before the model of speech** (2026-12-19).
  An index of fifty videos of a camera had 60 records of speech,
  most of them words that nobody said (`Thank you.`, `The`, full
  stops), and for every query in words they were above the
  pictures and the scenes; with the detector it has 20. whisper.cpp does not tell them apart:
  the probability of no speech it gives was 0 for every segment,
  and it was as sure of the tokens of those words. So
  `transcribe::whisper::Voice` computes Silero VAD 5.1.2 with
  whisper.cpp first, samples without a voice are not given to the
  model, and a passage is kept that overlaps an interval of a
  voice and has a letter or a digit. The model of the detector,
  885,098 bytes under the MIT License, is a part of the executable
  and is read from memory, so nothing more is installed or named.
  The reader `media` has the number 2 and an older index is heard
  again. Rejected: a limit on the loudness, since the wind and
  music are loud; a list of the sentences a model invents, which
  is of one model and one language; the detector of whisper.cpp
  through `whisper_full`, which takes the model as a file by its
  name; a second model file beside the model of speech, which the
  installer would have to fetch. What it leaves: words invented in
  a part where a voice is too, and a voice the detector does not
  hear, as a shout. Waits for review.
- **A frame as it is shown** (2026-12-19). A telephone that is held
  upright stores what it films on its side and says a quarter
  turn, and such frames were embedded and shown on their side.
  Symphonia reads the header of a track
  and does not give its matrix, so `video.rs` reads the boxes of
  MP4 and of QuickTime itself, before the container is probed, for
  the nine numbers of each `tkhd`, and turns each frame it gives
  by a quarter or a half. The turn is in `Video`, and not in the
  scenes, so that `open`, `of` and `kept` give the same frame and a
  program shows what the model saw. A matrix that is no quarter
  turn is not followed and is said among `incomplete`, the place a
  run has for what was not read whole of a video that has records.
  Rejected: a change of Symphonia, which is used as it is
  published; turning the picture of PNG after the scene is chosen,
  which leaves the frame that the desktop shows the other way;
  following a mirror, which no file that was seen
  says. Waits for review.
- **A window of two seconds** (2026-12-19). A scene was cut by the
  spread of the values of the whole picture, which does not say
  where a value is: of 39 videos of a camera that were decoded,
  22 were one scene, with one frame near its beginning, and a
  square of a sixteenth of the picture that went from red to blue
  gave no frame in which it is blue. A frame is now also looked at
  as 8 parts each way, by the mean of each plane, and a scene of
  the window ends where a part is 0.05 of the range from what the
  frame that is given of the scene has there: what is shown for as
  long as a window has a frame. The comparison is with the frame
  that is given, and not the one before, so a slow change adds up,
  and a scene that begins at a window keeps its first frame, where
  the one that begins at a cut takes the frame a second in. A
  picture that stands still is one scene still. The window is a
  member of `scene::Policy` and of `index::Options`, not kept and
  with no option of a command: `make eval-media` indexes drawings
  with a model of images for windows of none, 1, 2, 3 and 5
  seconds, and two seconds is the longest of them at which every
  scene that its queries name has a frame: its drawings are shown
  for two seconds or more, but one that is shown for a second in a
  picture that stood still (`docs/evaluation.md`). The reader `visual` has the
  number 2: the scenes of an older index are made again by the
  path that reads the videos of an index written without the
  decoders, which hears nothing. Rejected: a split at every change
  of a part, which makes a record each half second of what is
  filmed by hand; a frame each fixed time, which makes records of
  a picture that stands still; more than one frame of a scene in
  one record, which a vector cannot hold. What it leaves: what is
  shown for less than a window within one, the cost of a model of
  images for several times the records, and the results of
  one video beside one another. The 0.05 and the 8 parts were
  chosen and measured on drawings alone. Waits for review.
- **What is gone before the window has a frame** (2026-12-19). A
  part was compared with the frame of the scene only once the
  scene was of a window, so a thing that came and went before that
  was in a frame that was looked at and in no record: a square
  from 1.2 to 1.9 seconds of a white video of seven left one
  scene, whose frame was white. The first frame in which a part is
  0.1 of the range from the frame of the scene is now held, and
  where a later frame has no part 0.05 from that frame, the scene
  ends at the frame that is held and the next begins with it as
  its frame. The two numbers are apart so that a part that is near
  one does not end a scene at each frame; the frame of a scene
  that is made the one a second in drops what was held, which is
  before it. A third frame is held. Rejected: to end the scene
  where what was held is followed by anything else than itself,
  which ends one each half second of what moves; and to compare
  the parts at each frame without a window, the same. What it
  leaves: a thing of less than a window that is followed by
  another thing and not by the picture of before, and a part that
  goes back and forth, a scene each half second. Measured on the
  drawings of the tests alone. Waits for review.
- **What is held when a video ends is its last scene**
  (2026-12-19). A frame that was held was given only where a
  later frame showed the picture as before, so a square that came
  1.2 seconds into a video of 1.9 and stayed was in no record: the
  video ended before a frame could say that it was gone, or a
  window that it stayed. The last scene now ends at the frame
  that is held, and one from there to the end of the video has
  it. A video whose picture changes until its end has one scene
  more for it, of less than a window, at the first frame that was
  0.1 from the frame of the scene, which for a slow change is not
  where anything happened. Waits for review.
- **And so is what is held at a cut** (2026-12-20). The same at a
  cut was rejected on 2026-12-19 for the scene more of each shot
  whose picture changes: a person who comes into a shot a second
  before its cut was then in no record, the frames of the two
  scenes being of before them and of the next shot. A scene that
  ends at a cut ends where the frame that is held is, and one from
  there to the cut has it. A shot that moves until its cut has a
  scene more, of less than a window. A scene that ends at a window
  drops what it held still: the frame at the window is of the
  same shot. And a cut is also where more than half of the parts
  of a frame are 0.1 from the frame before it: from a white
  picture to a black one the spread of the values is a third apart,
  under the 0.35 of a cut, since two of its three planes are the
  same, and the scene ended at its window, with what it held
  dropped. Not with the scenes of the first reader. A camera that
  turns fast may make such a cut each half second, which was not
  measured. Waits for review.
- **The reader of the pictures has the number 3, then 4** (2026-12-19).
  The window and the scene of what is gone before it were written
  under the number 2, the second after builds of the first had
  made indexes: such an index kept its scenes, with no frame of
  what was shown briefly, since a run reads the videos again only
  for a lower number. The number is 3 for the scenes as they are
  cut now, and a point of the tests, `visual-2`, writes the index
  of the second reader as `visual-1` does that of the first. No
  release wrote the number 2. The number is 4 since 2026-12-20,
  for the scene of what is shown until a cut: builds of the number
  3 had made indexes within the day. The reader has a number more
  each time the scenes of a video are cut otherwise, also between
  two releases, since an index of a build is not told from one of
  a release. `visual-3` writes the number alone, with the scenes
  of now.
