// KV-cache adapter probe: prove llama.cpp sequence state save/restore is exact.
//
// Checks, all against the same prompt state:
//   1. restore into another sequence of the same context -> identical logits
//   2. restore into a fresh context                        -> identical logits
//   3. save to file, load in a fresh context                -> identical logits
//   4. fork: restore and continue with a different token     -> independent branch
//
// Exactness is bit equality of the next-token logits, with max abs diff printed.
//
// Build: experiments/kvprobe/build.sh
// Run:   experiments/kvprobe/kvprobe models/granite-4.0-h-1b-Q4_K_M.gguf

#include "llama.h"

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

static std::vector<float> decode_one(llama_context * ctx, llama_token tok, llama_pos pos, llama_seq_id seq, int n_vocab) {
    llama_batch b = llama_batch_init(1, 0, 1);
    b.n_tokens = 1;
    b.token[0] = tok;
    b.pos[0] = pos;
    b.n_seq_id[0] = 1;
    b.seq_id[0][0] = seq;
    b.logits[0] = 1;
    if (llama_decode(ctx, b) != 0) {
        std::fprintf(stderr, "decode failed\n");
        std::exit(2);
    }
    std::vector<float> out(n_vocab);
    std::memcpy(out.data(), llama_get_logits_ith(ctx, 0), n_vocab * sizeof(float));
    llama_batch_free(b);
    return out;
}

static float max_abs_diff(const std::vector<float> & a, const std::vector<float> & b) {
    float m = 0.0f;
    for (size_t i = 0; i < a.size(); ++i) {
        m = std::fmax(m, std::fabs(a[i] - b[i]));
    }
    return m;
}

static int argmax(const std::vector<float> & v) {
    int best = 0;
    for (int i = 1; i < (int) v.size(); ++i) {
        if (v[i] > v[best]) best = i;
    }
    return best;
}

static int second_best(const std::vector<float> & v) {
    int b1 = argmax(v), b2 = -1;
    for (int i = 0; i < (int) v.size(); ++i) {
        if (i == b1) continue;
        if (b2 < 0 || v[i] > v[b2]) b2 = i;
    }
    return b2;
}

static llama_context * make_ctx(llama_model * model) {
    llama_context_params cp = llama_context_default_params();
    cp.n_ctx = 512;
    cp.n_batch = 128;
    cp.n_seq_max = 4;
    cp.n_threads = 4;
    llama_context * ctx = llama_init_from_model(model, cp);
    if (!ctx) {
        std::fprintf(stderr, "context init failed\n");
        std::exit(2);
    }
    return ctx;
}

int main(int argc, char ** argv) {
    if (argc < 2) {
        std::fprintf(stderr, "usage: %s MODEL.gguf\n", argv[0]);
        return 1;
    }
    llama_backend_init();
    llama_model_params mp = llama_model_default_params();
    mp.n_gpu_layers = 0;
    llama_model * model = llama_model_load_from_file(argv[1], mp);
    if (!model) {
        std::fprintf(stderr, "model load failed\n");
        return 1;
    }
    const llama_vocab * vocab = llama_model_get_vocab(model);
    const int n_vocab = llama_vocab_n_tokens(vocab);
    llama_context * ctx = make_ctx(model);

    const char * text = "The capital of France is";
    std::vector<llama_token> toks(64);
    int n = llama_tokenize(vocab, text, (int) std::strlen(text), toks.data(), (int) toks.size(), true, true);
    if (n < 0) {
        std::fprintf(stderr, "tokenize failed\n");
        return 1;
    }
    toks.resize(n);

    llama_batch pb = llama_batch_get_one(toks.data(), (int) toks.size());
    if (llama_decode(ctx, pb) != 0) {
        std::fprintf(stderr, "prompt decode failed\n");
        return 2;
    }
    std::vector<float> base_logits(n_vocab);
    std::memcpy(base_logits.data(), llama_get_logits_ith(ctx, -1), n_vocab * sizeof(float));
    const llama_token t0 = (llama_token) argmax(base_logits);
    const llama_token t1 = (llama_token) second_best(base_logits);
    const llama_pos next_pos = (llama_pos) toks.size();
    std::printf("prompt_tokens=%zu top=%d second=%d state_bytes=%zu\n", toks.size(), t0, t1, llama_state_seq_get_size(ctx, 0));

    // Save the prompt state before any continuation mutates sequence 0.
    const size_t sz = llama_state_seq_get_size(ctx, 0);
    std::vector<uint8_t> state(sz);
    const size_t written = llama_state_seq_get_data(ctx, state.data(), sz, 0);
    std::printf("state_written=%zu\n", written);

    // Persist the prompt state before any continuation mutates sequence 0.
    const char * path = "/tmp/opencode/kvprobe_state.bin";
    const size_t saved = llama_state_seq_save_file(ctx, path, 0, toks.data(), toks.size());
    std::printf("state_file_saved=%zu\n", saved);

    // The reference continuation on seq 0.
    std::vector<float> ref = decode_one(ctx, t0, next_pos, 0, n_vocab);

    // 1. Restore into another sequence of the same context.
    if (llama_state_seq_set_data(ctx, state.data(), sz, 1) == 0) {
        std::fprintf(stderr, "set_data seq1 failed\n");
        return 2;
    }
    std::vector<float> clone = decode_one(ctx, t0, next_pos, 1, n_vocab);
    std::printf("same_ctx_clone max_abs_diff=%.9g exact=%d\n", max_abs_diff(ref, clone), (int) (max_abs_diff(ref, clone) == 0.0f));

    // 2. Restore into a fresh context.
    llama_context * ctx2 = make_ctx(model);
    if (llama_state_seq_set_data(ctx2, state.data(), sz, 0) == 0) {
        std::fprintf(stderr, "set_data ctx2 failed\n");
        return 2;
    }
    std::vector<float> fresh = decode_one(ctx2, t0, next_pos, 0, n_vocab);
    std::printf("new_ctx_restore max_abs_diff=%.9g exact=%d\n", max_abs_diff(ref, fresh), (int) (max_abs_diff(ref, fresh) == 0.0f));

    // 3. Save to file, load in a third context.
    llama_context * ctx3 = make_ctx(model);
    std::vector<llama_token> loaded_tokens(toks.size());
    size_t n_loaded = 0;
    const size_t loaded = llama_state_seq_load_file(ctx3, path, 0, loaded_tokens.data(), loaded_tokens.size(), &n_loaded);
    std::vector<float> file = decode_one(ctx3, t0, next_pos, 0, n_vocab);
    std::printf("file_reload saved=%zu loaded=%zu tokens=%zu max_abs_diff=%.9g exact=%d\n", saved, loaded, n_loaded, max_abs_diff(ref, file), (int) (max_abs_diff(ref, file) == 0.0f));

    // 4. Fork: restore and continue with the second-best token.
    if (llama_state_seq_set_data(ctx, state.data(), sz, 2) == 0) {
        std::fprintf(stderr, "set_data seq2 failed\n");
        return 2;
    }
    std::vector<float> fork = decode_one(ctx, t1, next_pos, 2, n_vocab);
    std::printf("fork token=%d next_top=%d differs_from_ref=%d\n", t1, argmax(fork), (int) (argmax(fork) != argmax(ref)));

    llama_free(ctx);
    llama_free(ctx2);
    llama_free(ctx3);
    llama_model_free(model);
    llama_backend_free();
    return 0;
}
