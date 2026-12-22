//! Bit-exactness of the Rust KV adapter: a restored sequence state must
//! reproduce the same next-token logits as the original continuation.
//!
//! Skipped when the model is absent. Set MOSAIC_MODEL to override the path.

use anax_core::budget::VramBudget;
use anax_kv::{BranchingKv, KvRuntime, device_memory};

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

/// Second-highest logit index, for a diverging fork.
fn second_best(v: &[f32]) -> i32 {
    let best = argmax(v);
    let mut second = if best == 0 { 1 } else { 0 };
    for (i, &value) in v.iter().enumerate() {
        if i != best as usize && value > v[second] {
            second = i;
        }
    }
    second as i32
}

/// One exactness battery over every prompt at a given context size:
/// clone into another sequence, restore into a context that never saw the
/// prompt, roll back, and diverge two forks. Returns the number of checks.
fn battery(model: &str, n_ctx: i32, prompts: &[&str]) -> usize {
    let mut checks = 0;
    let mut rt = KvRuntime::load(model, n_ctx, 128, 4, 4).expect("load model");
    let mut fresh = KvRuntime::load(model, n_ctx, 128, 4, 4).expect("load second context");
    for prompt in prompts {
        assert!(rt.remove_sequence(0));
        assert!(fresh.remove_sequence(0));
        let tokens = rt.tokenize(prompt).expect("tokenize");
        assert!(rt.decode_prompt(&tokens));
        let base = rt.last_logits().expect("prompt logits");
        let (t0, t1) = (argmax(&base), second_best(&base));
        let pos = tokens.len() as i32;
        let state = rt.save_state(0).expect("save state");
        assert!(!state.is_empty());

        let reference = rt.decode_one(t0, pos, 0).expect("reference");

        assert!(rt.remove_sequence(1));
        assert!(rt.restore_state(1, &state));
        assert_eq!(
            rt.decode_one(t0, pos, 1).unwrap(),
            reference,
            "clone into seq 1"
        );
        checks += 1;

        assert!(fresh.restore_state(0, &state));
        assert_eq!(
            fresh.decode_one(t0, pos, 0).unwrap(),
            reference,
            "restore into a context that never saw the prompt"
        );
        checks += 1;

        assert!(rt.remove_sequence(2));
        assert!(rt.restore_state(2, &state));
        let before = rt.decode_one(t0, pos, 2).expect("before rollback");
        assert!(rt.remove_sequence(2));
        assert!(rt.restore_state(2, &state));
        assert_eq!(rt.decode_one(t0, pos, 2).unwrap(), before, "rollback");
        checks += 1;

        assert!(rt.remove_sequence(2));
        assert!(rt.restore_state(2, &state));
        let other = rt.decode_one(t1, pos, 2).expect("diverging fork");
        assert_ne!(other, before, "a different token must change the logits");
        assert_ne!(argmax(&other), argmax(&before));
        checks += 1;
    }
    checks
}

#[test]
fn kv_exactness_battery_across_prompts_contexts_and_rollback() {
    let Some(model) = model_path() else {
        eprintln!("skip: model not found");
        return;
    };
    let prompts = [
        "The capital of France is",
        "def add(a, b): return",
        "Once upon a time",
    ];
    let mut checks = 0;
    for n_ctx in [512i32, 1024] {
        checks += battery(&model, n_ctx, &prompts);
    }
    println!("kv battery: {checks} exactness checks passed across 2 contexts x 3 prompts");
    assert_eq!(checks, 2 * prompts.len() * 4);
}

#[test]
fn device_memory_reports_the_linked_backends() {
    let devices = device_memory();
    assert!(!devices.is_empty(), "at least the CPU backend must exist");
    assert!(devices.iter().any(|d| d.total_bytes > 0));
    println!("devices: {devices:?}");
}

#[test]
fn branches_fork_snapshot_rollback_evict_and_budget() {
    let Some(model) = model_path() else {
        eprintln!("skip: model not found");
        return;
    };
    let mut kv = BranchingKv::load(&model, 512, 128, 4, 4).expect("load model");
    let tokens = kv.tokenize("The capital of France is").expect("tokenize");
    let logits = kv.prompt("The capital of France is").expect("prompt");
    let t0 = argmax(&logits);
    let pos = tokens.len() as i32;

    assert!(kv.fork("main", "a"));
    assert!(kv.fork("main", "b"));
    assert!(!kv.fork("main", "a"), "duplicate name refused");
    assert_ne!(kv.sequence("a"), kv.sequence("b"));

    // Both forks start from the parent's exact state.
    let a0 = kv.decode("a", t0, pos).expect("decode a");
    let b0 = kv.decode("b", t0, pos).expect("decode b");
    assert_eq!(a0, b0, "forks start identical");

    // Snapshot, continue, roll back, replay: exact.
    let v = kv.version("a").unwrap();
    assert!(kv.snapshot("a"));
    assert!(kv.version("a").unwrap() > v);
    let continued = kv.decode("a", t0, pos + 1).expect("continue a");
    assert!(kv.rollback("a"));
    let replayed = kv.decode("a", t0, pos + 1).expect("replay a");
    assert_eq!(continued, replayed, "rollback must restore the exact state");

    // Eviction frees the sequence; the root stays.
    assert!(kv.evict("b"));
    assert!(kv.decode("b", t0, pos).is_none());
    assert!(!kv.evict("main"), "the root branch is canonical");
    assert!(kv.names().contains(&"main".to_string()));

    // Real numbers into the real budget type: device total from the allocator,
    // resident bytes from the model plus live sequence state.
    let total_mib = device_memory()
        .iter()
        .map(|d| d.total_mib())
        .max()
        .unwrap_or(0);
    assert!(total_mib > 0, "a backend device must report memory");
    let budget = VramBudget {
        total_mib,
        reserve_mib: 64,
    };
    let resident_mib = (kv.resident_bytes() / (1024 * 1024)) as u32;
    assert!(resident_mib > 0);
    assert!(
        budget.admit(resident_mib).is_ok(),
        "resident {resident_mib} MiB must fit the measured {total_mib} MiB device"
    );
    assert!(
        budget.admit(budget.available_mib() + 1).is_err(),
        "the budget refuses with numbers"
    );
}
