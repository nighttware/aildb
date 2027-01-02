# make             the executable, target/release/aildb. The embedding
#                  engine is llama.cpp, which is compiled from its
#                  sources: it needs CMake, a C++ compiler and libclang
# make test        what a pull request must pass: the format of the
#                  sources, the lints and every test, once as the
#                  executable is distributed and once with the engine
#                  and the stop points of the tests, and the scores in a
#                  release build; no model file and no network
# make test-model MODEL=FILE [PROJECTOR=FILE] [SPEECH_MODEL=FILE SPEECH=FILE]
#                  the tests that need a model file of GGUF; with the
#                  projector of a model of images, those of an image
#                  too, which without it do nothing; with a model
#                  file of whisper.cpp and a WAV file of 16 kHz, one
#                  channel and 16 bits in which someone speaks, the
#                  test of the engine of speech too
# make bench [N=100000] [D=768] [CENTRES=256] [QUERIES=200] [MEASURE=cosine] [RECALL=0.95] [SEGMENTS=16]
#                  the measurements of docs/performance.md, on
#                  vectors that are generated
# make bench-recall [N=100000] [CENTRES=256] [QUERIES=200] [SEGMENTS=16]
#                  what a search by recall misses, in one segment, in
#                  several and after compact; the indexes stay in
#                  build/bench-recall and the results of each run in a
#                  directory of build/bench-recall-runs. Of the
#                  environment: SEED, K, RECALLS, PROBES, MARGINS,
#                  MORE, NORMS, PASSES, DIR, RUNS
# make eval MODEL=FILE [CORPORA="ail aildb hiredis"] [FEATURES=cuda]
#                  the retrieval evaluation of docs/evaluation.md; it
#                  needs git, the network the first time, and a
#                  model file
# make eval-pt MODEL=FILE [FEATURES=cuda]
#                  the evaluation in Portuguese of docs/evaluation.md:
#                  texts of example/eval-pt and queries in their words,
#                  in other words, by a code and without an answer; it
#                  needs a model file and no network
# make eval-files MODEL=FILE PROJECTOR=FILE [FEATURES=cuda]
#                  the evaluation of a directory of several formats of
#                  docs/evaluation.md: the files of example/eval-files,
#                  a text, a PDF file, a workbook, a document of Word
#                  and pictures, indexed with a model that embeds
#                  images and searched in words; it needs the two
#                  files of such a model and no network
# make eval-media MODEL=FILE PROJECTOR=FILE [FEATURES=cuda]
#                  the evaluation of the scenes of a video of
#                  docs/evaluation.md: the videos and pictures of
#                  example/eval-media indexed with a model that
#                  embeds images, once for each window of the
#                  scenes, and searched for the queries that name
#                  what a part of a video shows; it needs the two
#                  files of such a model and no network
# make answer MODEL=FILE GENERATOR=FILE LLAMA=PROGRAM [FEATURES=cuda]
#                  from a search to an answer, of docs/evaluation.md:
#                  the texts of example/eval-pt searched for the
#                  questions of example/answer, and the passages given
#                  to llama-completion of llama.cpp with a model that
#                  generates; it needs the two model files, a llama.cpp
#                  that is built, and no network
# make eval-large   the evaluation of a large collection of
#                  docs/evaluation.md, a million word vectors that are
#                  fetched: it needs curl, unzip and the network the
#                  first time, and no model file
# make eval-text MODEL=FILE [PASSAGES=1000000] [FEATURES=cuda]
#                  the evaluation of a large collection of texts of
#                  docs/evaluation.md, passages that are fetched and
#                  that the model embeds: hours on a processor
# make parts INDEX=FILE
#                  the bytes of an index by the kind of their part, and
#                  its data compressed
# make originals DIR=DIRECTORY
#                  what it saves and costs to compress the files of a
#                  directory as an index keeps them, in both versions
#                  of the format; no model file and no network
# make dist [REV=]  the archive of a release for this system, in
#                  build/dist; on Linux built in a container
# make dist-check [MODEL=FILE] [SPEECH_MODEL=FILE SPEECH=FILE] [PROJECTOR=FILE]
#                  that archive run in a container without Rust, git
#                  and network; with a model of speech and a WAV file
#                  it hears one, and with the projector of MODEL it
#                  reads the scenes of a video
# make image [FEATURES=] [BASE=]
#                  the image localhost/aildb:<version> of Containerfile;
#                  for a graphics card, the features of the usual
#                  build with the one of the card, and an image with
#                  its toolkit
# make image-check [MODEL=FILE] [GPU=1]
#                  containers of that image without a network, with
#                  GPU=1 given the graphics cards of the host
# make old-cpu-check [EXECUTABLE=FILE] [MODEL=FILE] [ENGINE=starts]
#                  the executable on a processor without AVX, which
#                  qemu-x86_64 simulates
# make pdfs DIR=DIRECTORY
#                  what the reader of an index takes of the PDF files
#                  of a directory, beside pdftotext
CARGO ?= cargo
N ?= 100000
D ?= 768
CENTRES ?= 256
QUERIES ?= 200
MEASURE ?= cosine
RECALL ?= 0.95
PASSAGES ?= 1000000
TESTING = --features fake-embedder,failpoints

all:
	$(CARGO) build --release

test:
	$(CARGO) fmt --check
	$(CARGO) clippy --all-targets -- -D warnings
	$(CARGO) clippy --all-targets $(TESTING) -- -D warnings
	$(CARGO) test
	$(CARGO) test $(TESTING)
	$(CARGO) test --release --test oracle_search --test search_threads --test search_int8 --test search_groups --test search_sums

test-model:
	AILDB_TEST_MODEL=$(abspath $(MODEL)) $(if $(PROJECTOR),AILDB_TEST_PROJECTOR=$(abspath $(PROJECTOR))) $(if $(SPEECH_MODEL),AILDB_TEST_SPEECH_MODEL=$(abspath $(SPEECH_MODEL)) AILDB_TEST_SPEECH=$(abspath $(SPEECH))) $(CARGO) test -- --ignored

bench:
	N=$(N) D=$(D) CENTRES=$(CENTRES) QUERIES=$(QUERIES) MEASURE=$(MEASURE) RECALL=$(RECALL) $(if $(SEGMENTS),SEGMENTS=$(SEGMENTS)) $(CARGO) bench --bench search

bench-recall:
	N=$(N) D=$(D) CENTRES=$(CENTRES) QUERIES=$(QUERIES) MEASURE=$(MEASURE) $(if $(SEGMENTS),SEGMENTS=$(SEGMENTS)) $(CARGO) bench --bench recall

eval:
	tools/eval.sh $(MODEL) $(CORPORA)

eval-pt:
	tools/eval-pt.sh $(MODEL)

eval-files:
	tools/eval-files.sh $(MODEL) $(PROJECTOR)

eval-media:
	tools/eval-media.sh $(MODEL) $(PROJECTOR)

answer:
	tools/answer.sh $(MODEL) $(GENERATOR) $(LLAMA)

eval-large:
	tools/eval-large.sh

eval-text:
	N=$(PASSAGES) tools/eval-text.sh $(MODEL)

parts:
	tools/parts.sh $(INDEX)

originals:
	tools/originals.sh $(DIR)

pdfs:
	tools/pdfs.sh $(DIR)

dist:
	tools/dist.sh

dist-check:
	MODEL=$(MODEL) SPEECH_MODEL=$(SPEECH_MODEL) SPEECH=$(SPEECH) PROJECTOR=$(PROJECTOR) tools/dist-check.sh

image:
	tools/image.sh

image-check:
	MODEL=$(MODEL) tools/image-check.sh

old-cpu-check:
	MODEL=$(MODEL) ENGINE=$(ENGINE) tools/old-cpu-check.sh $(EXECUTABLE)

.PHONY: all test test-model bench bench-recall eval eval-pt eval-files eval-media answer eval-large eval-text parts originals pdfs dist dist-check image image-check old-cpu-check
