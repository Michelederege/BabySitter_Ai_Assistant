/* A small bridge to sherpa-onnx (Apache-2.0, https://github.com/k2-fsa/sherpa-onnx).
 * The official header gives the exact struct layout; the library itself is loaded
 * at run time from the path Rust passes in, so nothing is linked at build time. */
#include <windows.h>
#include <string.h>
#include <stdlib.h>
#include "sherpa-c-api.h"

typedef const SherpaOnnxOfflineRecognizer *(*create_rec_t)(const SherpaOnnxOfflineRecognizerConfig *);
typedef void (*destroy_rec_t)(const SherpaOnnxOfflineRecognizer *);
typedef const SherpaOnnxOfflineStream *(*create_stream_t)(const SherpaOnnxOfflineRecognizer *);
typedef void (*destroy_stream_t)(const SherpaOnnxOfflineStream *);
typedef void (*accept_t)(const SherpaOnnxOfflineStream *, int32_t, const float *, int32_t);
typedef void (*decode_t)(const SherpaOnnxOfflineRecognizer *, const SherpaOnnxOfflineStream *);
typedef const SherpaOnnxOfflineRecognizerResult *(*result_t)(const SherpaOnnxOfflineStream *);
typedef void (*destroy_result_t)(const SherpaOnnxOfflineRecognizerResult *);

static HMODULE lib;
static create_rec_t p_create_rec;
static destroy_rec_t p_destroy_rec;
static create_stream_t p_create_stream;
static destroy_stream_t p_destroy_stream;
static accept_t p_accept;
static decode_t p_decode;
static result_t p_result;
static destroy_result_t p_destroy_result;

/* Take the already loaded sherpa-onnx-c-api.dll (Rust loads it by full path). 0 on success. */
int bs_hear_load(void *module) {
    if (lib) return 0;
    if (!module) return 1;
    lib = (HMODULE)module;
    p_create_rec = (create_rec_t)GetProcAddress(lib, "SherpaOnnxCreateOfflineRecognizer");
    p_destroy_rec = (destroy_rec_t)GetProcAddress(lib, "SherpaOnnxDestroyOfflineRecognizer");
    p_create_stream = (create_stream_t)GetProcAddress(lib, "SherpaOnnxCreateOfflineStream");
    p_destroy_stream = (destroy_stream_t)GetProcAddress(lib, "SherpaOnnxDestroyOfflineStream");
    p_accept = (accept_t)GetProcAddress(lib, "SherpaOnnxAcceptWaveformOffline");
    p_decode = (decode_t)GetProcAddress(lib, "SherpaOnnxDecodeOfflineStream");
    p_result = (result_t)GetProcAddress(lib, "SherpaOnnxGetOfflineStreamResult");
    p_destroy_result = (destroy_result_t)GetProcAddress(lib, "SherpaOnnxDestroyOfflineRecognizerResult");
    if (!p_create_rec || !p_destroy_rec || !p_create_stream || !p_destroy_stream || !p_accept || !p_decode || !p_result || !p_destroy_result) {
        FreeLibrary(lib); lib = NULL; return 2;
    }
    return 0;
}

/* A Parakeet (NeMo transducer) recognizer. NULL when it could not be made. Paths are UTF-8. */
const void *bs_parakeet_create(const char *encoder, const char *decoder, const char *joiner, const char *tokens, int threads) {
    if (!lib) return NULL;
    SherpaOnnxOfflineRecognizerConfig c;
    memset(&c, 0, sizeof c);
    c.feat_config.sample_rate = 16000;
    c.feat_config.feature_dim = 80;
    c.model_config.transducer.encoder = encoder;
    c.model_config.transducer.decoder = decoder;
    c.model_config.transducer.joiner = joiner;
    c.model_config.tokens = tokens;
    c.model_config.num_threads = threads;
    c.model_config.provider = "cpu";
    c.model_config.model_type = "nemo_transducer";
    c.decoding_method = "greedy_search";
    return p_create_rec(&c);
}

/* The words in 16 kHz mono samples, as a UTF-8 string to free with bs_free. */
char *bs_recognize(const void *rec, const float *samples, int n) {
    if (!lib || !rec) return NULL;
    const SherpaOnnxOfflineStream *s = p_create_stream((const SherpaOnnxOfflineRecognizer *)rec);
    if (!s) return NULL;
    p_accept(s, 16000, samples, n);
    p_decode((const SherpaOnnxOfflineRecognizer *)rec, s);
    const SherpaOnnxOfflineRecognizerResult *r = p_result(s);
    char *out = NULL;
    if (r && r->text) out = _strdup(r->text);
    if (r) p_destroy_result(r);
    p_destroy_stream(s);
    return out;
}

void bs_recognizer_free(const void *rec) { if (lib && rec) p_destroy_rec((const SherpaOnnxOfflineRecognizer *)rec); }
void bs_free(char *p) { free(p); }
