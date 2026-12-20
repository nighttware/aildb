# The engine of speech

aildb writes down what is said in a recording itself. whisper.cpp is
compiled from its sources and linked into the executable, and a
model is a file on the disk that is given by its path. No server is
asked, no other program is started, and nothing is fetched from a
network: the model file is the user's to get, once.

This page is of the engine alone (`aildb::transcribe`). `aildb
index --speech-model FILE` starts it for the recordings and the
videos of a directory
([index.md](index.md#a-recording-and-a-video)).

## A model

A model is a file of whisper.cpp, as the files `ggml-tiny.bin`,
`ggml-base.bin` and `ggml-large-v3-turbo.bin` that its project
publishes; one whose name has `.en` hears English alone, and the
others hear the languages Whisper was trained on, Portuguese among
them. A file that is not there is an error of the file (status 4),
and a file that whisper.cpp cannot load is one of the engine
(status 7), with the name of the file.

## What the engine is given and gives

`transcribe::open(model, &Options)` loads a model and gives a
`Transcriber`, whose `transcribe` takes samples of one channel at
16,000 a second (`transcribe::RATE`), each from -1 to 1, and gives
the passages that are said in them, in their order: the words of
each and its time in milliseconds from the first sample, `start_ms`
of it and `end_ms` the first that is not. whisper.cpp says a time
in hundredths of a second, so each is a multiple of 10.

`Options` has the threads of the processor (0 is one for each
processor), whether the model is computed on the processor alone
in an executable that was built for a graphics card, and the
language that is spoken, as `pt`; without one the model takes the
language it hears in the first half minute.

A passage is what whisper.cpp gives as a segment, with the spaces
around it taken away. The tokens that are no speech are not
written (`suppress_nst`), and a segment that is nothing but a note
between brackets or parentheses, as `[BLANK_AUDIO]` and `(music)`,
or that has no letter and no digit, as `. . .`, is no passage:
samples in which nothing is said give none.

A model of Whisper writes words for sound in which nobody speaks,
as `Thank you.` for the wind and `The End` for music, and is as
sure of them as of what is said: what it says of a segment does
not tell the two apart (see what was checked). So the samples are
first given to a detector of a voice, Silero VAD, which whisper.cpp
computes too (`whisper::Voice`). It gives the intervals in which
someone speaks. Samples that have none are not given to the model,
and of what the model writes of the others the passages are kept
that are within such an interval, at least in a part. The detector
is computed on the processor, on four threads at most, with the
parameters of whisper.cpp:
a voice of a quarter of a second at least, at a probability of a
half.

Each
call is on its own: the words of the call before are not given to
the model (`no_context`), so the same samples give the same
passages whatever was transcribed before them. Fewer samples than
a tenth of a second give no passage.

The engine prints nothing: the log of whisper.cpp is turned off.

## How whisper.cpp is built in

The feature `whisper`, which is on unless it is turned off, has
`build.rs` compile `vendor/whisper.cpp/whisper.cpp` with the C++
compiler (the crate `cc`), and with it `src/transcribe/shim.cpp`,
the few functions of C that `src/transcribe/whisper.rs` calls. They
fill the parameters of whisper.cpp from its own defaults, so that
no structure of whisper.cpp is laid out in Rust and no bindings are
generated, and they catch an exception of C++, which cannot pass
through Rust: a model that throws while it is loaded is one that
cannot be loaded, and a run that throws is a run that failed.

whisper.cpp computes with ggml, the tensor library that llama.cpp
computes with too, and each project carries a copy of its own. An
executable has room for one: the crate `whisper-rs` 0.16.0, which
compiles whisper.cpp with the ggml 0.9.5 it carries, does not link
beside `llama-cpp-2` 0.1.161, whose llama.cpp has ggml 0.26.0, the
linker naming every function of ggml twice. So `vendor/whisper.cpp`
has of whisper.cpp only what is no ggml, three files of the tag
`v1.8.3` and its licence, and `build.rs` compiles them with the
headers of the ggml that `llama-cpp-sys-2` built, which that crate
names for this (`DEP_LLAMA_GGML_CMAKE_DIR`), and links them with
it. The feature needs the feature `llama` for that reason. A card
that the executable was built for (`cuda`, `vulkan`, `metal`) is
the card of the ggml they share.

| File of `vendor/whisper.cpp` | In whisper.cpp `v1.8.3` | SHA-256 |
|---|---|---|
| `whisper.cpp` | `src/whisper.cpp` | `d1e041704c12e20b8eb9596632db3b3b31046348dbb0e493f8a5ab8edd5f4376` |
| `whisper-arch.h` | `src/whisper-arch.h` | `f35cf51d54c4df7e1c504ba8ef3f06012ba483459ddf2a5cba533deb7b85c239` |
| `whisper.h` | `include/whisper.h` | `0525b758571ab71c00ddd8ea2845f74af7c62dfa5100c5586655f75bdc5ef4be` |
| `LICENSE` | `LICENSE` | `e562a2ddfaf8280537795ac5ecd34e3012b6582a147ef69ba6a6a5c08c84757d` |

The files are as that tag has them, byte for byte
(`sha256sum vendor/whisper.cpp/*`). A newer whisper.cpp, or a
llama.cpp with a ggml that whisper.cpp 1.8.3 does not compile with,
is a change of these files: the tag `v1.9.6` has more files of its
own, and was not taken.

The model of the detector is a file of 885,098 bytes,
`vendor/silero-vad/ggml-silero-v5.1.2.bin`, beside the licence of
Silero VAD, the MIT License: the model of Silero VAD 5.1.2 as
whisper.cpp reads one, which its project publishes as
`ggml-silero-v5.1.2.bin` at
<https://huggingface.co/ggml-org/whisper-vad>, with the SHA-256
`29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf`.
Its bytes are a part of the executable (`include_bytes!`) and are
read from memory, so no second file is installed and none is named
beside a model of speech.

`cargo build --no-default-features` leaves both engines out, and
`--no-default-features --features llama` the engine of speech
alone.

## The engine of the tests

With the feature `fake-embedder` a model named `fake-speech:` is
an engine that needs no file (`src/transcribe/fake.rs`): a tone of
`n` times 100 Hz is the word `n` of 24 (`fake::WORDS`), a tone that
lasts is one word, and 300 ms of silence end a passage, which is
its words with a full stop. It hears in tenths of a second, so a
test writes samples in which known words are said at known times.
The executable that is distributed has no such engine.

## What was checked

- `tests/transcribe_fake.rs`: the passages and the times of tones
  and pauses, speech that begins in the middle of the samples, and
  what gives no passage.
- `tests/transcribe_model.rs`: a model file that is not there and
  a file that is no model; and, marked `ignore`, a recording
  transcribed with a model file. `make test-model MODEL=FILE
  SPEECH_MODEL=FILE SPEECH=FILE` runs it, with a WAV file of
  16 kHz, one channel and 16 bits in which someone speaks. On
  2026-12-18, on Linux x86-64 with an Intel Core i7-12700H, with
  `ggml-tiny.bin` and the sample `jfk.wav` of whisper.cpp, it gave
  one passage, the sentence of the sample, from 0 to 10500 ms, the
  same twice, and none for three seconds of silence.
- `tests/transcribe_voice.rs`: silence, a tone, noise and a hum
  have no interval of a voice, and a passage without a letter or a
  digit is no words; and, marked `ignore`, the intervals of a
  recording in which someone speaks, which `make test-model` runs
  with `SPEECH=FILE`. On 2026-12-19, on the same machine, the
  sample `jfk.wav` gave five intervals between 290 and 10590 ms of
  its 11000, and with `ggml-tiny.bin` the passage that it gave
  before, and a tone of five seconds gave none.
- On 2026-12-19, on that machine, on the processor, with
  `ggml-large-v3-turbo-q5_0.bin` and fifty videos of the camera of
  a telephone, in most of which nobody speaks and in the others
  Portuguese is spoken: `aildb index` heard 1,822,381 ms and wrote
  20 records of speech, where an index of the same files that was
  made before the detector had 60, as `aildb search -k 400` lists
  them. Those that are gone were full stops, `The`, `Thank you.`
  and the like, each in a video without a voice. Some of the 20
  are still words that nobody says, in a part where a voice is. With a
  program that is not in the repository, the probability that
  whisper.cpp gives of a segment being no speech was 0 for every
  segment of twenty of those videos, and the mean of the
  probabilities of its tokens was as high for those words as for
  what is said.
- Not checked: a model of speech on a graphics card, a recording
  of hours with the detector, and the build on Windows and macOS,
  which the workflow of a pull request runs.
