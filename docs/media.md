# Recordings and videos

aildb reads a recording for what is said in it, with the time of
each passage. This page is of the reader of the sound
(`aildb::index::audio`) and of how what is said becomes the chunks
of a file (`aildb::index::speech`); what is said in the samples is
the work of [the engine of speech](speech.md), and the records of a
recording in the index of a directory are in
[index.md](index.md#a-recording-and-a-video). It is also of the
frames of a video (`aildb::index::video`) and of its scenes
(`aildb::index::scene`), which a model of images embeds.

## Which file is a recording or a video

`audio::format` says the format of a file by its name and its first
12 bytes, both: the name ends as the format and the bytes begin as
its container. A name alone, or bytes alone, say none.

| Format | The name ends with | The file begins with |
|---|---|---|
| `wav` | `.wav` | `RIFF`, and `WAVE` from the ninth byte |
| `mp3` | `.mp3` | `ID3`, or a frame of MPEG audio, whose first eleven bits are set |
| `flac` | `.flac` | `fLaC` |
| `m4a` | `.m4a` | a box of ISO base media: `ftyp`, `moov`, `mdat`, `free`, `wide` or `skip` from the fifth byte |
| `ogg` | `.ogg`, `.oga` | `OggS` |
| `mp4` | `.mp4`, `.m4v` | a box, as `m4a` |
| `mov` | `.mov` | a box, as `m4a` |
| `mkv` | `.mkv` | the four bytes of EBML, `1A 45 DF A3` |
| `webm` | `.webm` | the same |

The names are in either case. The format is what a record says as
its `language` and a `source` as its `format`
([index.md](index.md#the-source-of-a-result)).

## The containers and the codecs

The containers and the decoders are those of the crate `symphonia`
0.6.1, in Rust, compiled into the executable: no program is started
and no library of the system is asked.

| Container | Codecs of sound that are read |
|---|---|
| WAV | PCM of 8 to 32 bits and of binary32 and binary64, A-law and mu-law, ADPCM of Microsoft and of IMA |
| MP3 | MPEG audio layer 3 |
| FLAC | FLAC |
| MP4, M4A and MOV | AAC of low complexity, ALAC, MP3, FLAC, PCM |
| Ogg | Vorbis, FLAC |
| Matroska and WebM | Vorbis, AAC, MP3, FLAC, ALAC, PCM |

**Opus is not read.** Symphonia has no decoder of it, and it is
the codec of most files of WebM and of many of Ogg. Its track is
listed with its codec, and a file whose only sound is such a track
is said so: `its sound is of a codec that is not read: opus`.

## What is read of a file

`Sound::open(file, format)` opens a file, lists its tracks
(`Sound::tracks`: `audio`, `video` or `other`, and for one of sound
its codec and whether it is the one that is read) and takes the
first track of sound that has a decoder. `Sound::read(most, out)`
adds at least `most` samples to `out`, or what is left, and says
whether more may come. The file is read as its samples are asked
for and is never held whole: a caller that asks for a minute at a
time holds a minute.

The samples are of one channel, the mean of the channels of the
track, at 16,000 a second, which is what the engine of speech
takes. A track of another rate is sampled again here, with no
crate: each sample is a sum of those around its time under a sinc
that is cut at half the lower of the two rates, within a window of
Hann of 16 zeros on each side. So what 16 kHz cannot carry is taken
out before it is sampled, and is not heard as a lower tone.

**The time is that of the playing.** The first sample is the time
0 of the file. A packet says its time, and where that is more than
a hundredth of a second after the samples that came, silence is
put between: for a track that begins after the file does, and in
the place of a packet that could not be decoded (`Sound::unread`
counts them). A sample `n` is therefore at `n / 16` milliseconds of
the playing, whatever was lost before it.

That silence is never held. `Sound::read` gives it a second at a
time and then the packet that follows it, over as many calls as
ask for them, so a call adds less than a second and a packet more
than it is asked for, however late a track begins; and of silence
no sample is computed, the place alone moves on. A minute in which
no sample is other than silence is not given to the engine of
speech, and a run is told to end between two minutes of it as
between two of sound. A time without sound of a day or more is
taken for a number that is wrong: the reading ends there, `cut`
says after how many seconds and where the sound would go on, and
the file says it as one that is not read to its end.

One thing is not exact: the sound of AAC in a file of MP4 begins
with the samples that its encoder put before it, 1024 or 2112 of
them, which the file says in a list of edits that Symphonia does
not apply. Such a track is late by that much, 46 ms in the
recording of the tests, at 22,050 samples a second.

A file of WAV, of MP3 or of FLAC that ends before its container
says, or that has a part its container cannot be read at, gives
the samples up to there, and `Sound::cut` says why where the
container said it. A file of MP4 or of Matroska that is cut gives
nothing: the first says why when it is asked for its first packet
(`Sound::cut`), the second when it is opened, as a file of Ogg that
is cut within its first pages does. A file that
cannot be opened as its container gives none, and why: `it cannot
be read as a file of flac: ...`. A track whose rate changes on the
way is read up to the change.

## The pictures of a video

`video::Video::open(file, format)` opens a file and takes its first
track of pictures that has a decoder, and `Video::next(from_ms)`
gives the next frame that is shown at that time or after, as a
`Picture`: its width and height, its time in milliseconds of the
playing, and its three planes of 8 bits, which `Picture::rgb` gives
as red, green and blue by the numbers of BT.601. The frames are
given in the order they are shown, which is not that of their
packets where a frame is made of one shown after it: the times of
the packets that the decoder holds are kept, and a frame has the
least of them. The frames before the time that was asked for are
decoded, since a frame is made of those before it, and are not
copied. One frame is held at a time.

A frame is given as it is shown, since 2026-12-19. A file of MP4 or
of QuickTime says of each track how its pictures are turned to be
shown, nine numbers in the header of the track (the matrix of
`tkhd`, ISO 14496-12), and a telephone that is held upright stores
what it films on its side and says a quarter turn. The reader of the
container gives no such thing, so `Video` reads the boxes of the
file for it before the container is read, at most 4096 boxes and
64 MiB of the one that has the headers, and turns each frame that
it gives by a quarter with the clock, a half or a quarter against
it (`video::Turn`, `Picture::turned`): the width and the height of
a quarter turn are the other way round, and the planes of the
colour are turned with the brightness. `Video::turn` says which. A
matrix that is no turn by quarters, a mirror or another angle, is
not followed: the frames are given as they are stored,
`Video::unturned` says so, and a run of `aildb index` names the
file among `incomplete` with `its pictures are shown by a transform
that is no quarter turn, and are read as they are stored`
(`video::NOT_TURNED`), beside the scenes it has of it. The size of
the numbers of a matrix is not looked at. Matroska and WebM say a
turn in another way, which is not read: their frames are as they
are stored. The frames of `open`, of `of` and of `kept` are turned
alike, so what a program shows of a scene is what the model was
given.

A program that shows a frame, as aildb-desktop does of a scene, has
three more ways in, since 2026-12-19. `Video::kept(index, path,
format, stop)` reads the video from the bytes that the index of a
directory keeps of it (`--store`), where the index is mapped, with
no file of the directory and none of the bytes copied: an index that
was moved has the frames of its videos. The bytes are summed first,
as `index::original` sums them, and it gives the video, or that the
index has not the bytes and why, or that they have no pictures that
are read. `Video::of(file, format)` reads a file that is open, for
whoever looked at that file first: `index::sum_until(file, stop)` is
its SHA-256, which a manifest has of a file, and what takes the name
of the file between the sum and the frames is not read. And
`Video::next_until(from_ms, stop)` is `next` that is told to end:
`stop` is looked at before each packet, as it is after each
1,048,576 bytes of a sum, so a late frame of a long video keeps
nobody who wants it no more. No frame is sought: the container is
read from its beginning.

| Codec | Decoded by | In |
|---|---|---|
| H.264 | OpenH264 2.7.0, which the crate `openh264` 0.9.10 compiles from its sources | MP4, MOV, Matroska |
| VP9, of 8 bits | the decoder of VP9 of libvpx 1.17.0, which the crate `sk-vpx-sys` 0.13.0 compiles from its sources | WebM, Matroska, MP4 |

Both are compiled into the executable (the feature `video`, which
is of the usual build): no library of the system is asked. **VP8,
HEVC and AV1 are not read**: no crate compiles a decoder of VP8
alone, and the other two have none here. A track of one is listed
with its codec, and a file whose only pictures are such a track is
said so: `its pictures are of a codec that is not read: vp8`.
`Video::unread` counts the packets that the decoder refused.

## The scenes of a video

`scene::scenes` looks at a frame each half second (`STEP_MS`) and
tells it from another in two ways. The first is how its values are
spread over the whole picture: for the brightness and for each of
the two planes of the colour, how many of them are in each
sixteenth of the range. Two frames are as far apart as half the sum
of the differences of those parts, the mean of the three planes,
from 0 for the same spread to 1 for nothing in common. It does not
say where in the picture a value is. The second, since 2026-12-19,
does: the picture is 8 parts each way (`PARTS`), and a part is
another where the mean of its brightness, or of one of the two
planes of its colour, is more than 0.05 of the range from what it
was, 13 of the 256 values.

A scene ends, and the next begins at that frame, where

- a frame is more than 0.35 from the one before it by its spread, a
  cut, or
- it is more than 0.5 from the first of the scene, which has become
  another without a cut, or
- the scene is of 30 seconds (`MOST_MS`) and the frame is 0.1 or
  more from its first, or
- more than half of the 64 parts of the frame are more than 0.1
  from what they were in the frame before it, a cut that the
  spread does not say, as from white to black, which differ in
  their brightness alone and are a third apart by it, or
- the scene is of 2 seconds (`WINDOW_MS`), the window, and a part
  of the frame is another than in the frame that is given of the
  scene.

And a scene ends before its window where something was shown and is
gone: a frame in which a part is more than 0.1 of the range
(`EVENT`) from the frame that is given of the scene is held, the
first such one, and if in a later frame no part is more than 0.05
from that frame of the scene, the scene ends at the frame that is
held, which is the frame of the scene that begins there. Between
0.05 and 0.1 a part is told neither to have changed nor to be as it
was, so that what is near one of the two does not come and go at
each frame. The last scene of a video ends so too where a frame is
held when the video ends: no later frame says whether what it shows
is gone, and no later scene would have it, so a thing that comes
within the last window and is there until the end has a frame. And
so does a scene that ends at a cut, by one of the first four ends,
while a frame is held: the scene after the cut is of another
picture, and what came before the cut and was there until it has a
scene from its frame to the cut.

So a picture that stands still is one scene, however long, and one
in which something changes, while its colours as a whole stay, is a
scene each window: what is filmed by hand, where one shot is often
the whole video, has a frame each two seconds, and a thing that
is shown in a part of the picture has a frame of its own once the
scene it appears in is of a window. Before 2026-12-19 the first
three alone ended a scene, and a shot of minutes was one frame near
its beginning. Where a scene begins and ends is known to the half
second, and to the window where it ended by it: a change within a
window is seen at its end. What is shown for less than a window and
is gone, the picture as it was before, has a frame if one of the
frames that are looked at has it, so if it is there for half a
second, since 2026-12-19 too: before, such a thing had a frame only
if the scene was of a window when it came, and a square that was
there from 1.2 to 1.9 seconds of a white video left one record,
whose frame was white. What is shown for less than a window and is
followed by another thing, and not by the picture of before, may
still have no frame: the window ends the scene at the frame it is
of. A picture in which a part goes back and forth at each frame
that is looked at is a scene each half second, as one of cuts is,
and a video whose picture changes until its end, or a shot until
its cut, has one scene more than its windows, the last of less than
a window.
The numbers were
chosen; what a window of 1, 2, 3 and 5 seconds finds is measured by
`make eval-media` ([evaluation.md](evaluation.md)), and the first
three were measured on nothing but the videos of the tests.

Of each scene one frame is given. For a scene that began at a cut,
or with the video, it is the first that is looked at a second after
the scene began, since such a scene may begin within a change, or
its first if it is shorter. For a scene that began at the end of a
window, or with what was shown and is gone, it is its first frame,
the one in which a part was another, which may be all that shows
what changed. It is given as a file of
PNG, which the model of images of the index embeds as it does a
picture of a directory: a frame of more than 768 points a side
(`SIDE`) is made smaller in its proportion, each point the mean of
those it is of, and the model makes it no more tokens than the
index has for a picture (`--image-tokens`, [index.md](index.md)).
A frame that the engine says it cannot read as a picture ends the
run, where a picture of the directory that it cannot read is said
among `skipped`: the frame is written here, and no file of the
directory is at fault. Three frames are held, the one that is looked
at, the one of the scene and the first in which a part was another
thing, and every frame of the video is decoded,
since a frame is made of those before it. A run that is told to end
is asked before each packet of the video.

`scene::scenes_by` takes the window as a `scene::Policy`, whose
`window_ms` of `None` is the scenes without the last two ends and the
one before a window, as they were before, and whose `brief` of
`false` is the window without the end before it; `index::Options::scene_window_ms` gives it to a run,
`None` for 2 seconds and 0 for no window. It is not kept in the
index and no command has an option for it: it is what
`make eval-media` compares the windows by.

## What is said in a recording

`speech::hear` gives the engine of speech the sound a minute at a
time (`PART_MS`), so the samples of a minute are held, 3.7 MiB,
whatever the length of the recording. The times that the engine
says of a part are moved by where the part begins, so every passage
is on the time of the playing.

A part ends where its minute does, which may be within a word. So
the last passage of a part, if it began in the second half of it,
is not taken from that part: the sound from where it began is
heard again with the next part, and the passage is taken whole from
there. A passage that began in the first half is taken as it was
heard.

The passages are put together as chunks (`speech::Cutter`): one
that follows another is of its chunk, with a blank between them,
until the chunk would be of more bytes than a chunk has (`--bytes`)
or a silence of two seconds (`PAUSE_MS`) is between the two. The
interval of a chunk is from where its first passage begins to where
its last one ends. A passage that is alone of more bytes than a
chunk has is cut between its words, each piece with the part of
its time that its bytes are of its text. Chunks do not overlap.

A model hears words in silences, in noise and in music that are
not said. The engine gives it the sound in which a detector hears
a voice, and keeps the passages that are within one
([speech.md](speech.md)): a video of a camera in which nobody
speaks has no record of speech. What the model writes wrongly of a
voice, and words it adds where one is, the index has. An index
whose reader `media` has the number 1 was heard without the
detector, and a run hears its recordings and its videos again.

## What was checked

- `tests/index_audio.rs`: the format by the name and the bytes; a
  WAV file of two channels at 44.1 kHz as one channel at 16 kHz,
  the same samples whatever the length of a part; a tone of 12 kHz
  at 48 kHz as silence, two channels that are each other's opposite
  as silence, and files at 16 and at 8 kHz; the recordings of
  `tests/media` in MP3, FLAC, AAC in M4A and Vorbis in Ogg, each
  four seconds with its two tones at their pitch and at their time
  to within a twentieth of a second, and with the engine of speech
  of the tests their two words to within a tenth; a track of Opus,
  a file that is not there, one with no byte and one of words; and
  a recording that is cut.
- `tests/index_seen_later.rs`: a directory of a video with a
  sound, one without, a recording and a text, indexed with both
  models by a run that is told it decodes no video, as an
  executable without the feature `video` is; the next run, which
  embeds the six scenes of the two videos, hears nothing and reads
  neither the recording nor the text; a third, which reads no
  file; the same in an index that sees and does not hear; and a
  run without the decoders after it, which leaves the scenes, and
  one with them, after which each scene is there once; and a video
  with a sound of Opus that the first run says is not read, which
  the next has the scenes of and says the sound of, in its summary
  and in its list as a run on a new index does, as a run after it
  that reads nothing does too.
- `tests/index_late.rs`: a file of Matroska whose sound begins
  three hours into it, read a second at a time with no call that
  gives three seconds, its 10,804 seconds of samples and its first
  tone at 10,801; the command on it with 64,000 KiB for its data
  (`ulimit -d`), where the samples of those hours are 659 MiB, and
  its passage from 10,801,000 to 10,802,000 ms; a run that is told
  to end in the silence, and the next one; and a file whose sound
  begins 25 hours into it, which is among `skipped` with why.
- `tests/index_incomplete.rs`: a video of VP9 with a sound of Opus
  in an index that hears and sees, whose three scenes are records
  and whose sound is said in `incomplete` by the run that reads
  it, by a run that reads nothing, by the command and by the index,
  beside a video without a sound, of which nothing is said; the
  same index without a model of speech, which counts the two and
  says no track; and a recording of AAC with bytes of its sound
  written over after its words, whose passage is a record and of
  which three packets are said, until the file is whole.
- `tests/index_speech.rs`, with the engines of the tests: the
  records of a recording with their intervals and what was said,
  the bytes of the recording kept, and the recording written again
  and gone; an index without a model of speech, the run that names
  one, another and none, with no other file read again; a recording
  of 150 seconds whose words are said across the ends of two parts,
  each heard once, whole and at its time; a file of Opus and one
  that is no recording among `skipped`, and one of silence;
  `--store off`; a run that is told to end while it hears; the
  passages as chunks; the version of the configuration; and the
  same `source` from the library, `aildb search --text` and the MCP
  server.
- On 2026-12-18 on Linux x86-64, at the commit that wrote this, the
  executable of `cargo build --release` indexed a directory of a
  text and a recording of English of 11 seconds with
  nomic-embed-text and `ggml-tiny.bin`, and `search --text`
  gave the record of the sentence that is said, from 0 to 10500 ms,
  first for words of it.
- `tests/index_video.rs`: the sixty frames of the videos of
  `tests/media`, of H.264 with frames that are made of one shown
  after them in MP4 and in Matroska, of H.264 without them in MOV,
  and of VP9 in WebM, each of 64 by 48 points, at its time and of
  its colour; the frame of a time; a picture as red, green and
  blue; a track of VP8 and a recording, which have no pictures that
  are read; and a video that is cut. The times are those `ffprobe`
  of ffmpeg says of the packets of each file, the first frame of the
  files of Matroska at 23 ms.
- `tests/index_scene.rs`, with the engines of the tests, in which
  a frame of PNG is near the name of its colour: the three scenes of
  the videos of `tests/media`, each of two seconds, with the frame a
  second after it began, of H.264 and of VP9; a picture that stands
  still for 65 seconds as one scene; a frame of 1920 by 1080 points
  made one of 768 by 432; a directory in an index with a model of
  images and one of speech, where words find a scene by its colour
  and a passage by what is said, in one video; an index with one of
  the two models, and with neither; a video of VP8 and one that is
  cut, said with why of the sound and of the pictures; and a run
  that is told to end while it reads the scenes.
- `tests/index_window.rs`, with no model: a square of a sixteenth
  of a white picture that is red for three seconds and blue for
  three, two scenes whose frames have it red and blue, and one
  scene without a window; a square that is shown for a second of
  eight, the scene that begins with it and has it in its frame, and
  the two seconds that are left after it; that square for seven
  tenths of a second in the frame at half a second, at a second and
  at a second and a half of a video, before the first window, with
  a scene that begins at that frame and has the square in it by its
  points, with a window of 2 seconds and of 5, and no more scenes
  of what changes slowly or stands still; the square for the last
  seven tenths of a video of 1.9 seconds, a scene from the frame
  that has it to the end of the video, none without a window, and
  none after a reading that is told to end at the scene before;
  that video with a cut to black after it, the scene of the square
  from its frame to the frame at which the cut is seen, and a
  reading that is told to end at each of the three scenes, and the
  same with a square so small that the cut is told by the parts of
  the picture alone; a
  square that goes from the
  left to the right, with the same colours; one that goes from
  black to white in ten seconds, cut each window of 2, of 3, of 5
  and of 1 second, the scenes one after the other and none after the end;
  a file whose frames are not evenly apart, by the times it says;
  and the picture that stands still for 65 seconds, one scene with
  any window.
- `tests/index_turn.rs`: a picture of four corners of other
  colours, stored as it is shown, on each side and upside down, in
  MP4 and in QuickTime: ten frames of 64 by 48 points with the
  corners where they are shown, from the file, from a file that is
  open and from the bytes that an index that was moved keeps, and
  the scene of each as a picture of that size; a picture turned by
  hand, with odd sides; what a matrix says, and the boxes of a file
  that end before they say; and a video that is shown as in a
  mirror, given as it is stored and named among `incomplete` by the
  run that reads it and by one that reads nothing. ffmpeg shows the
  five files the same way (`ffmpeg -i FILE -frames:v 1`, which
  turns as the file says).
- `tests/cli_window.rs`: `aildb index` of the square that is red
  and then blue, whose two scenes `aildb search --text` and the
  tool `search` of `aildb mcp` give with the same interval and the
  same `frame_ms`, the time of the frame in which the library shows
  the square of that colour.
- `tests/index_seen_later.rs` also has an index that is written as
  the first reader of the pictures wrote it, by a point of the
  tests: videos with scenes and words, one whose sound is not read,
  one of which nothing is, a recording, a picture and a text. The
  next run makes the scenes again and embeds those alone, hears
  nothing, and leaves the index that a run on a new directory
  makes, record for record with its place, with what is said of
  the files that are not read whole and the bytes that are kept;
  a third reads nothing; and a run that is told to end while it
  makes the scenes again is finished by the next. And an index
  that is written as the second reader wrote it, with the window
  and no scene of a square that is gone before it: the next run
  makes the scenes of its videos again, as many as a run on a new
  directory has, hears nothing, and leaves that index; a third
  embeds nothing. And one whose list says the number 3: its scenes
  are embedded again, nothing is heard, and the run after embeds
  nothing.
- `tools/media-fixtures.sh` wrote the files of `tests/media` with
  ffmpeg, which no test needs. FFmpeg is what the reader is
  compared with, and is not a part of aildb.
- On 2026-12-18 on Linux x86-64, with a program that is not in the
  repository, the reader also found the format of files of MP4,
  MOV, MKV and WebM with a video in them that ffmpeg had written,
  and decoded their sound of AAC and of Vorbis to its end; no test
  of the repository reads such a file yet.
- On 2026-12-18 a model of images that is one, Qwen3-VL-Embedding
  2B with its projector, was given the three scenes of
  `tests/media/scenes.mp4` by the executable of the archive for
  Linux, and words for a plain picture of each colour found the
  scene of that colour first ([install.md](install.md#what-was-checked)).
  Those are frames of one colour: a video that is filmed was not
  tried.
- Not checked: a video that is filmed, with the window, and one of
  an hour; a turn that Matroska says; a file of MP4 whose boxes are
  in parts (`moof`), of which only the first header of a track is
  read for its turn; a recording in Portuguese, a model of speech larger
  than `tiny`, a process that is killed while it hears, a recording
  of hours, ADPCM and A-law, ALAC, HE-AAC,
  a file of MP4 whose `moov` is at its end, and a file that says a
  time for its sound that is not from 0.
