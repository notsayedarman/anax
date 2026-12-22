//! Bit-exactness of the Rust KV adapter: a restored sequence state must
//! reproduce the same next-token logits as the original continuation.
//!
//! Skipped when the model is absent. Set MOSAIC_MODEL to override the path.

use xenarch_kv::KvRuntime;

fn model_path() -> Option<String> {
    let p = std::env::var("MOSAIC_MODEL")
        .unwrap_or_else(|_| "../../models/granite-4.0-h-1b-Q4_K_M.gguf".to_string());
    if std::path::Path::new(&p).exists() {
        Some(p)
    } else {
        None
    }
}

fn argmax(v: &[f32]) -> i32 {
    let mut best = 0;
    for i in 1..v.len() {
        if v[i] > v[best] {
            best = i;
        }
    }
    best as i32
}

#[test]
fn restored_state_reproduces_logits_exactly() {
    let Some(model) = model_path() else {
        eprintln!("skip: model not found");
        return;
    };
    let mut rt = KvRuntime::load(&model, 512, 128, 4, 4).expect("load model");
    let toks = rt.tokenize("The capital of France is").expect("tokenize");
    assert!(rt.decode_prompt(&toks));
    let logits = rt.last_logits().expect("prompt logits");
    let t0 = argmax(&logits);
    let pos = toks.len() as i32;

    let state = rt.save_state(0).expect("save state");
    assert!(!state.is_empty());

    let reference = rt.decode_one(t0, pos, 0).expect("reference continuation");
    assert!(rt.restore_state(1, &state), "restore into seq 1");
    let clone = rt.decode_one(t0, pos, 1).expect("clone continuation");
    assert_eq!(
        reference, clone,
        "restored KV must reproduce logits bit-for-bit"
    );
}

#[test]
fn two_forks_diverge_independently() {
    let Some(model) = model_path() else {
        eprintln!("skip: model not found");
        return;
    };
    let mut rt = KvRuntime::load(&model, 512, 128, 4, 4).expect("load model");
    let toks = rt.tokenize("The capital of France is").expect("tokenize");
    assert!(rt.decode_prompt(&toks));
    let logits = rt.last_logits().expect("prompt logits");
    let mut ranked: Vec<i32> = (0..logits.len() as i32).collect();
    ranked.sort_by(|a, b| {
        logits[*b as usize]
            .partial_cmp(&logits[*a as usize])
            .unwrap()
    });
    let (t0, t1) = (ranked[0], ranked[1]);
    let pos = toks.len() as i32;

    let state = rt.save_state(0).expect("save state");
    assert!(rt.restore_state(1, &state));
    assert!(rt.restore_state(2, &state));
    let a = rt.decode_one(t0, pos, 1).expect("fork a");
    let b = rt.decode_one(t1, pos, 2).expect("fork b");
    assert_ne!(
        a, b,
        "different tokens on different forks must not share logits"
    );
    assert_ne!(
        argmax(&a),
        argmax(&b),
        "top predictions should differ after divergence"
    );
}
