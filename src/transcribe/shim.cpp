// What the engine of speech calls of whisper.cpp, as functions of C
// that take and give numbers and pointers alone, so that no structure
// of whisper.cpp is laid out in Rust: its parameters are filled here,
// from its own defaults. No exception of C++ leaves a function: one
// that whisper.cpp throws, as when memory runs out, is caught here
// and returned as a failure, since it cannot pass through Rust.

#include "whisper.h"

#include <cstring>

extern "C" {

// Nothing is printed: the library returns its errors.
static void aildb_whisper_quiet(enum ggml_log_level, const char *, void *) {}

// A model loaded from its file, or null. `gpu` is whether it is
// computed on a graphics card, where the ggml of the executable has
// one.
void *aildb_whisper_open(const char *path, int gpu) {
    try {
        whisper_log_set(aildb_whisper_quiet, nullptr);
        whisper_context_params params = whisper_context_default_params();
        params.use_gpu = gpu != 0;
        return whisper_init_from_file_with_params(path, params);
    } catch (...) {
        return nullptr;
    }
}

// Whether the model was trained on more languages than English.
int aildb_whisper_multilingual(void *ctx) {
    return whisper_is_multilingual((whisper_context *)ctx);
}

// `n` samples of 16 kHz transcribed, 0 when it was done and -100
// for an exception. `language`
// is a code as `pt`, or `auto` for the one the model hears. The
// tokens that are no speech, as the name of a noise between
// brackets, are not written.
int aildb_whisper_run(void *ctx, const float *samples, int n, int threads,
                      const char *language) {
    try {
        whisper_full_params params = whisper_full_default_params(WHISPER_SAMPLING_GREEDY);
        params.n_threads = threads;
        params.language = language;
        params.translate = false;
        params.no_context = true;
        params.suppress_nst = true;
        params.print_progress = false;
        params.print_realtime = false;
        params.print_timestamps = false;
        params.print_special = false;
        return whisper_full((whisper_context *)ctx, params, samples, n);
    } catch (...) {
        return -100;
    }
}

// The segments of the last run: how many, and of each its text and
// its first and last time, in hundredths of a second.
int aildb_whisper_segments(void *ctx) {
    return whisper_full_n_segments((whisper_context *)ctx);
}

const char *aildb_whisper_text(void *ctx, int i) {
    return whisper_full_get_segment_text((whisper_context *)ctx, i);
}

long long aildb_whisper_start(void *ctx, int i) {
    return whisper_full_get_segment_t0((whisper_context *)ctx, i);
}

long long aildb_whisper_end(void *ctx, int i) {
    return whisper_full_get_segment_t1((whisper_context *)ctx, i);
}

void aildb_whisper_close(void *ctx) {
    try {
        whisper_free((whisper_context *)ctx);
    } catch (...) {
    }
}

// The detector of a voice: its model, which is read from bytes in
// memory, and the intervals of the last run.
struct aildb_voice {
    whisper_vad_context *ctx;
    whisper_vad_segments *found;
};

// The bytes a model is read from, and how many are left.
struct aildb_bytes {
    const unsigned char *at;
    size_t left;
};

static size_t aildb_bytes_read(void *ctx, void *output, size_t size) {
    aildb_bytes *bytes = (aildb_bytes *)ctx;
    const size_t n = size < bytes->left ? size : bytes->left;
    memcpy(output, bytes->at, n);
    bytes->at += n;
    bytes->left -= n;
    return n;
}

static bool aildb_bytes_eof(void *ctx) { return ((aildb_bytes *)ctx)->left == 0; }

static void aildb_bytes_close(void *) {}

// A detector whose model is the `n` bytes at `model`, which are read
// before the call returns and not kept, or null. It is computed on
// the processor.
void *aildb_voice_open(const unsigned char *model, size_t n, int threads) {
    try {
        whisper_log_set(aildb_whisper_quiet, nullptr);
        aildb_bytes bytes = {model, n};
        whisper_model_loader loader = {&bytes, aildb_bytes_read, aildb_bytes_eof,
                                       aildb_bytes_close};
        whisper_vad_context_params params = whisper_vad_default_context_params();
        params.n_threads = threads;
        params.use_gpu = false;
        whisper_vad_context *ctx = whisper_vad_init_with_params(&loader, params);
        if (ctx == nullptr) {
            return nullptr;
        }
        return new aildb_voice{ctx, nullptr};
    } catch (...) {
        return nullptr;
    }
}

// The intervals of `n` samples of 16 kHz in which someone speaks:
// how many, -1 when the detector failed and -100 for an exception.
int aildb_voice_run(void *voice, const float *samples, int n) {
    try {
        aildb_voice *v = (aildb_voice *)voice;
        if (v->found != nullptr) {
            whisper_vad_free_segments(v->found);
            v->found = nullptr;
        }
        v->found = whisper_vad_segments_from_samples(v->ctx, whisper_vad_default_params(),
                                                     samples, n);
        return v->found == nullptr ? -1 : whisper_vad_segments_n_segments(v->found);
    } catch (...) {
        return -100;
    }
}

// The first and the last time of an interval of the last run, in
// hundredths of a second.
float aildb_voice_start(void *voice, int i) {
    return whisper_vad_segments_get_segment_t0(((aildb_voice *)voice)->found, i);
}

float aildb_voice_end(void *voice, int i) {
    return whisper_vad_segments_get_segment_t1(((aildb_voice *)voice)->found, i);
}

void aildb_voice_close(void *voice) {
    try {
        aildb_voice *v = (aildb_voice *)voice;
        if (v->found != nullptr) {
            whisper_vad_free_segments(v->found);
        }
        whisper_vad_free(v->ctx);
        delete v;
    } catch (...) {
    }
}
}
