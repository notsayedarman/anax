// C shim: llama.h stays on the C++ side; Rust sees only opaque pointers and
// plain C types. No Rust struct mirrors a llama.cpp struct.

#include "llama.h"
#include "ggml-backend.h"

#include <cstdio>
#include <cstring>

static bool g_inited = false;

static void ensure_init() {
    if (!g_inited) {
        llama_backend_init();
        g_inited = true;
    }
}

extern "C" {

void * kv_load_model(const char * path) {
    ensure_init();
    llama_model_params mp = llama_model_default_params();
    mp.n_gpu_layers = 0;
    return llama_model_load_from_file(path, mp);
}

void kv_free_model(void * m) {
    llama_model_free((llama_model *) m);
}

int kv_vocab_size(void * m) {
    return (int) llama_vocab_n_tokens(llama_model_get_vocab((llama_model *) m));
}

void * kv_new_ctx(void * m, int n_ctx, int n_batch, int n_seq_max, int threads) {
    llama_context_params cp = llama_context_default_params();
    cp.n_ctx = (uint32_t) n_ctx;
    cp.n_batch = (uint32_t) n_batch;
    cp.n_seq_max = (uint32_t) n_seq_max;
    cp.n_threads = (uint32_t) threads;
    return llama_init_from_model((llama_model *) m, cp);
}

void kv_free_ctx(void * c) {
    llama_free((llama_context *) c);
}

// Returns the token count, or the negative needed capacity.
int kv_tokenize(void * m, const char * text, int * out, int cap) {
    const llama_vocab * v = llama_model_get_vocab((llama_model *) m);
    return llama_tokenize(v, text, (int) std::strlen(text), out, cap, true, true);
}

int kv_decode_prompt(void * c, const int * toks, int n) {
    llama_batch b = llama_batch_get_one((llama_token *) toks, n);
    return llama_decode((llama_context *) c, b) == 0;
}

int kv_decode_one(void * c, int tok, int pos, int seq, float * out, int n_vocab) {
    llama_context * ctx = (llama_context *) c;
    llama_batch b = llama_batch_init(1, 0, 1);
    b.n_tokens = 1;
    b.token[0] = tok;
    b.pos[0] = pos;
    b.n_seq_id[0] = 1;
    b.seq_id[0][0] = seq;
    b.logits[0] = 1;
    const int rc = llama_decode(ctx, b);
    if (rc == 0) {
        std::memcpy(out, llama_get_logits_ith(ctx, 0), (size_t) n_vocab * sizeof(float));
    }
    llama_batch_free(b);
    return rc == 0;
}

// Logits of the last decoded token, copied into out.
int kv_last_logits(void * c, float * out, int n_vocab) {
    const float * src = llama_get_logits_ith((llama_context *) c, -1);
    if (!src) {
        return 0;
    }
    std::memcpy(out, src, (size_t) n_vocab * sizeof(float));
    return 1;
}

unsigned long long kv_state_size(void * c, int seq) {
    return (unsigned long long) llama_state_seq_get_size((llama_context *) c, seq);
}

unsigned long long kv_state_save(void * c, int seq, void * dst, unsigned long long cap) {
    return (unsigned long long) llama_state_seq_get_data((llama_context *) c, (uint8_t *) dst, (size_t) cap, seq);
}

unsigned long long kv_state_restore(void * c, int seq, const void * src, unsigned long long size) {
    return (unsigned long long) llama_state_seq_set_data((llama_context *) c, (const uint8_t *) src, (size_t) size, seq);
}

// Bytes held by the context: the KV cache and runtime state allocated at load.
unsigned long long kv_ctx_state_size(void * c) {
    return (unsigned long long) llama_state_get_size((llama_context *) c);
}

// Bytes held by the loaded model weights.
unsigned long long kv_model_size(void * m) {
    return (unsigned long long) llama_model_size((llama_model *) m);
}

// Drop every token of one sequence from the KV cache.
int kv_seq_rm(void * c, int seq) {
    llama_memory_t mem = llama_get_memory((llama_context *) c);
    return llama_memory_seq_rm(mem, seq, -1, -1) ? 1 : 0;
}

// Real memory of the linked ggml backend devices.
int kv_device_count() {
    ensure_init();
    return (int) ggml_backend_dev_count();
}

int kv_device_info(int index, char * name, int name_cap, unsigned long long * free_bytes, unsigned long long * total_bytes) {
    ggml_backend_dev_t dev = ggml_backend_dev_get((size_t) index);
    if (!dev) {
        return 0;
    }
    const char * dev_name = ggml_backend_dev_name(dev);
    if (name && name_cap > 0) {
        std::snprintf(name, (size_t) name_cap, "%s", dev_name ? dev_name : "unknown");
    }
    size_t free_b = 0;
    size_t total_b = 0;
    ggml_backend_dev_memory(dev, &free_b, &total_b);
    if (free_bytes) {
        *free_bytes = (unsigned long long) free_b;
    }
    if (total_bytes) {
        *total_bytes = (unsigned long long) total_b;
    }
    return 1;
}

}
