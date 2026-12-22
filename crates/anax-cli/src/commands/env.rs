use crate::flag;

pub(crate) fn env_cmd(args: &[String]) {
    use anax_env::{LearningProgress, MiniGrid, Rng};

    let env_id = flag(args, "--env-id").unwrap_or("MiniGrid-Empty-5x5-v0");
    let episodes: usize = flag(args, "--episodes")
        .and_then(|v| v.parse().ok())
        .unwrap_or(20);
    let max_steps: usize = flag(args, "--max-steps")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let mut env = MiniGrid::launch(env_id).unwrap_or_else(|e| {
        eprintln!("launch {env_id}: {e}");
        std::process::exit(1)
    });
    let mut rng = Rng::new(0xC0FFEE);
    let mut progress = LearningProgress::new(5);
    // MiniGrid's action space is Discrete(7): turn left/right, move, pickup,
    // drop, toggle, done.
    const ACTIONS: usize = 7;
    for ep in 0..episodes {
        env.reset(ep as u64).unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        });
        let mut ret = 0.0f32;
        let mut steps = 0;
        loop {
            let action = rng.below(ACTIONS) as u8;
            let step = env.step(action).unwrap_or_else(|e| {
                eprintln!("step: {e}");
                std::process::exit(1)
            });
            ret += step.reward;
            steps += 1;
            if step.done || steps >= max_steps {
                break;
            }
        }
        progress.push(ret);
        println!("episode {ep}: return={ret:.2} steps={steps}");
    }
    env.close().ok();
    println!(
        "learning_progress: windows={:?} first={:?} last={:?} delta={:?}",
        progress.windows(),
        progress.first(),
        progress.last(),
        progress.delta()
    );
    println!("note: random policy - delta is a baseline, not learning");
}

pub(crate) fn discover_cmd(args: &[String]) {
    use anax_env::MiniGrid;
    use anax_env::world_model::{DiscoveryRun, StateMemory, state_key};

    let env_id = flag(args, "--env-id").unwrap_or("MiniGrid-Empty-5x5-v0");
    let episodes: usize = flag(args, "--episodes")
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);
    let max_steps: usize = flag(args, "--max-steps")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let memory: u8 = flag(args, "--memory")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let seed: u64 = flag(args, "--seed")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0xC0FFEE);
    let descriptor = flag(args, "--descriptor").unwrap_or("full");
    if flag(args, "--model") == Some("nn") {
        discover_nn(
            env_id,
            episodes,
            max_steps,
            flag(args, "--k").and_then(|v| v.parse().ok()).unwrap_or(5),
            seed,
            descriptor,
        );
        return;
    }
    if flag(args, "--model") == Some("hybrid") {
        discover_hybrid(
            env_id,
            episodes,
            max_steps,
            flag(args, "--k").and_then(|v| v.parse().ok()).unwrap_or(5),
            seed,
            descriptor,
        );
        return;
    }
    let mut env = MiniGrid::launch(env_id).unwrap_or_else(|e| {
        eprintln!("launch {env_id}: {e}");
        std::process::exit(1)
    });
    let mut disc = DiscoveryRun::new(seed);
    const ACTIONS: usize = 7;
    let mut recent: Vec<bool> = Vec::new();
    let mut windows: Vec<f32> = Vec::new();
    for ep in 0..episodes {
        let mut obs = env.reset(seed.wrapping_add(ep as u64)).unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        });
        let mut mem = StateMemory::new(memory);
        for _ in 0..max_steps {
            let s = mem.key(state_key(obs.direction, &obs.image));
            let a = disc.choose(s, ACTIONS);
            let step = env.step(a).unwrap_or_else(|e| {
                eprintln!("step: {e}");
                std::process::exit(1)
            });
            mem.push(a);
            let ns = mem.key(state_key(
                step.observation.direction,
                &step.observation.image,
            ));
            if let Some(hit) = disc.observe(s, a, ns, step.reward) {
                recent.push(hit);
                if recent.len() == 20 {
                    windows.push(recent.iter().filter(|h| **h).count() as f32 / 20.0);
                    recent.clear();
                }
            }
            obs = step.observation;
            if step.done {
                break;
            }
        }
    }
    env.close().ok();
    println!(
        "transitions={} total_visits={} predicted={} accuracy={:?}",
        disc.model.transitions(),
        disc.model.total_visits(),
        disc.predicted(),
        disc.accuracy()
    );
    println!("accuracy_windows(20 repeats each)={windows:?}");
    println!(
        "bucket_accuracy(prior_visits, accuracy, n)={:?}",
        disc.bucket_accuracy()
    );
}

/// State descriptor for the discovery loops: `memory` reads the 2D map,
/// `object` is the 10-byte view descriptor (same layout as memory), `region`
/// the 3x3 neighbourhood, `full` the whole frame.
fn descriptor_state(
    mode: &str,
    mem: &mut anax_env::spatial::SpatialMemory,
    direction: u8,
    pos: (u8, u8),
    image: &[u8],
) -> Vec<u8> {
    use anax_env::world_model::{object_descriptor, object_descriptor_for, region_descriptor};
    match mode {
        "memory" => {
            mem.observe(direction, pos, image, 7, 7, 3);
            mem.descriptor(direction)
        }
        "memory5" => {
            mem.observe(direction, pos, image, 7, 7, 3);
            mem.descriptor_ext(direction)
        }
        "memory-all" => {
            mem.observe(direction, pos, image, 7, 7, 3);
            mem.descriptor_all(direction)
        }
        "memory-occ" => {
            mem.observe(direction, pos, image, 7, 7, 3);
            mem.descriptor_occupancy(direction)
        }
        "object" => object_descriptor(direction, image, 7, 7, 3),
        "object5" => object_descriptor_for(direction, image, 7, 7, 3, &[5, 4, 8, 6, 7]),
        "region" => region_descriptor(direction, image, 7, 7, 3),
        _ => {
            let mut s = vec![direction];
            s.extend_from_slice(image);
            s
        }
    }
}

fn discover_nn(
    env_id: &str,
    episodes: usize,
    max_steps: usize,
    k: usize,
    seed: u64,
    descriptor: &str,
) {
    use anax_env::MiniGrid;
    use anax_env::spatial::SpatialMemory;
    use anax_env::world_model::NearestNeighborDiscovery;

    let mut env = MiniGrid::launch(env_id).unwrap_or_else(|e| {
        eprintln!("launch {env_id}: {e}");
        std::process::exit(1)
    });
    let mut disc = NearestNeighborDiscovery::new(seed, k);
    const ACTIONS: usize = 7;
    for ep in 0..episodes {
        let mut obs = env.reset(seed.wrapping_add(ep as u64)).unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        });
        let mut mem = SpatialMemory::new(32, 32);
        for _ in 0..max_steps {
            let state = descriptor_state(descriptor, &mut mem, obs.direction, obs.pos, &obs.image);
            let a = disc.choose(&state, ACTIONS);
            let step = env.step(a).unwrap_or_else(|e| {
                eprintln!("step: {e}");
                std::process::exit(1)
            });
            let next = descriptor_state(
                descriptor,
                &mut mem,
                step.observation.direction,
                step.observation.pos,
                &step.observation.image,
            );
            disc.observe(&state, a, &next, step.reward);
            obs = step.observation;
            if step.done {
                break;
            }
        }
    }
    env.close().ok();
    println!(
        "model=nn seed={seed} descriptor={descriptor} k={k} entries={} predicted={} accuracy={:?} coverage={:.3}",
        disc.model.len(),
        disc.predicted(),
        disc.accuracy(),
        disc.coverage()
    );
}

fn discover_hybrid(
    env_id: &str,
    episodes: usize,
    max_steps: usize,
    k: usize,
    seed: u64,
    descriptor: &str,
) {
    use anax_env::MiniGrid;
    use anax_env::spatial::SpatialMemory;
    use anax_env::world_model::HybridDiscovery;

    let mut env = MiniGrid::launch(env_id).unwrap_or_else(|e| {
        eprintln!("launch {env_id}: {e}");
        std::process::exit(1)
    });
    let mut disc = HybridDiscovery::new(seed, k);
    const ACTIONS: usize = 7;
    for ep in 0..episodes {
        let mut obs = env.reset(seed.wrapping_add(ep as u64)).unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        });
        let mut mem = SpatialMemory::new(32, 32);
        for _ in 0..max_steps {
            let state = descriptor_state(descriptor, &mut mem, obs.direction, obs.pos, &obs.image);
            let a = disc.choose(&state, ACTIONS);
            let step = env.step(a).unwrap_or_else(|e| {
                eprintln!("step: {e}");
                std::process::exit(1)
            });
            let next = descriptor_state(
                descriptor,
                &mut mem,
                step.observation.direction,
                step.observation.pos,
                &step.observation.image,
            );
            disc.observe(&state, a, &next, step.reward);
            obs = step.observation;
            if step.done {
                break;
            }
        }
    }
    env.close().ok();
    println!(
        "model=hybrid seed={seed} descriptor={descriptor} k={k} predicted={} accuracy={:?} exact_n={} exact_acc={:?} nn_n={} nn_acc={:?}",
        disc.predicted(),
        disc.accuracy(),
        disc.exact_predictions(),
        disc.exact_accuracy(),
        disc.nn_predictions(),
        disc.nn_accuracy()
    );
    println!(
        "bucket_accuracy(prior_exact_visits, accuracy, n)={:?}",
        disc.bucket_accuracy()
    );
}

fn ratio(c: u64, n: u64) -> Option<f32> {
    (n > 0).then(|| c as f32 / n as f32)
}

pub(crate) fn methods_cmd(args: &[String]) {
    use anax_env::world_model::{
        NearestNeighborModel, TransitionRuleMemory, WorldModel, desc_hash,
    };
    use anax_env::{MiniGrid, Rng};

    let env_id = flag(args, "--env-id").unwrap_or("MiniGrid-DoorKey-5x5-v0");
    let train: usize = flag(args, "--train-episodes")
        .and_then(|v| v.parse().ok())
        .unwrap_or(20);
    let eval: usize = flag(args, "--eval-episodes")
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);
    let max_steps: usize = flag(args, "--max-steps")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let min_support: u32 = flag(args, "--min-support")
        .and_then(|v| v.parse().ok())
        .unwrap_or(3);
    let desc_mode = flag(args, "--descriptor").unwrap_or("region").to_string();
    let eval_env_id = flag(args, "--eval-env-id").unwrap_or(env_id);

    let mut env = MiniGrid::launch(env_id).unwrap_or_else(|e| {
        eprintln!("launch {env_id}: {e}");
        std::process::exit(1)
    });
    let mut nn = NearestNeighborModel::default();
    let mut exact = WorldModel::default();
    let mut rng = Rng::new(0xC0FFEE);
    const ACTIONS: usize = 7;

    for ep in 0..train {
        let mut obs = env.reset(ep as u64).unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        });
        for _ in 0..max_steps {
            let state = describe(&desc_mode, obs.direction, &obs.image);
            let a = rng.below(ACTIONS) as u8;
            let step = env.step(a).unwrap_or_else(|e| {
                eprintln!("step: {e}");
                std::process::exit(1)
            });
            let next = describe(
                &desc_mode,
                step.observation.direction,
                &step.observation.image,
            );
            nn.observe(&state, a, &next, step.reward);
            exact.observe(desc_hash(&state), a, desc_hash(&next), step.reward);
            obs = step.observation;
            if step.done {
                break;
            }
        }
    }
    let structural = args.iter().any(|a| a == "--structural");
    let weights = anax_env::world_model::position_weights(&nn);
    let mem = if structural {
        // Region descriptor: 1 direction byte + 9 cells of 3 bytes.
        let mut groups: Vec<Vec<usize>> = vec![vec![0usize]];
        for cell in 0..9 {
            groups.push(vec![1 + cell * 3, 2 + cell * 3, 3 + cell * 3]);
        }
        TransitionRuleMemory::induce_with_groups(&nn, min_support, 10_000, &groups)
    } else {
        TransitionRuleMemory::induce(&nn, min_support, 10_000)
    };

    let (mut en, mut ec) = (0u64, 0u64);
    let (mut mn, mut mc) = (0u64, 0u64);
    let (mut kn, mut kc) = (0u64, 0u64);
    let (mut wn, mut wc) = (0u64, 0u64);
    let nn_k: usize = flag(args, "--nn-k")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let mut steps = 0u64;
    let mut eval_env = if eval_env_id == env_id {
        None
    } else {
        Some(MiniGrid::launch(eval_env_id).unwrap_or_else(|e| {
            eprintln!("launch {eval_env_id}: {e}");
            std::process::exit(1)
        }))
    };
    for ep in train..train + eval {
        let mut obs = match eval_env.as_mut() {
            Some(e) => e.reset(ep as u64),
            None => env.reset(ep as u64),
        }
        .unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        });
        for _ in 0..max_steps {
            let state = describe(&desc_mode, obs.direction, &obs.image);
            let a = rng.below(ACTIONS) as u8;
            let step = match eval_env.as_mut() {
                Some(e) => e.step(a),
                None => env.step(a),
            }
            .unwrap_or_else(|e| {
                eprintln!("step: {e}");
                std::process::exit(1)
            });
            let next = describe(
                &desc_mode,
                step.observation.direction,
                &step.observation.image,
            );
            steps += 1;
            let key = desc_hash(&state);
            let nkey = desc_hash(&next);
            if exact.known(key, a) {
                en += 1;
                if exact.predict(key, a).next_state == Some(nkey) {
                    ec += 1;
                }
            }
            if let Some(m) = mem.predict(&state, a) {
                mn += 1;
                if m.next == next {
                    mc += 1;
                }
            }
            if let Some(p) = nn.predict(&state, a, nn_k).next {
                kn += 1;
                if p == next {
                    kc += 1;
                }
            }
            if let Some(p) = nn.predict_weighted(&state, a, nn_k, &weights).next {
                wn += 1;
                if p == next {
                    wc += 1;
                }
            }
            obs = step.observation;
            if step.done {
                break;
            }
        }
    }
    env.close().ok();
    println!(
        "train_episodes={train} eval_episodes={eval} eval_steps={steps} methods={}",
        mem.len()
    );
    println!(
        "exact:   n={en} acc={:?} coverage={:.3}",
        ratio(ec, en),
        en as f32 / steps as f32
    );
    println!(
        "methods: n={mn} acc={:?} coverage={:.3}",
        ratio(mc, mn),
        mn as f32 / steps as f32
    );
    println!(
        "nn(k={nn_k}): n={kn} acc={:?} coverage={:.3}",
        ratio(kc, kn),
        kn as f32 / steps as f32
    );
    println!(
        "nn_weighted(k={nn_k}): n={wn} acc={:?} coverage={:.3}",
        ratio(wc, wn),
        wn as f32 / steps as f32
    );
}

pub(crate) fn learn_cmd(args: &[String]) {
    use anax_env::qlearning::{LinearQ, QTable};
    use anax_env::world_model::desc_hash;
    use anax_env::{LearningProgress, MiniGrid, Rng};

    let env_id = flag(args, "--env-id").unwrap_or("MiniGrid-DoorKey-5x5-v0");
    let episodes: usize = flag(args, "--episodes")
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let max_steps: usize = flag(args, "--max-steps")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let alpha: f32 = flag(args, "--alpha")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.2);
    let gamma: f32 = flag(args, "--gamma")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.95);
    let epsilon: f64 = flag(args, "--epsilon")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.2);
    let seed: u64 = flag(args, "--seed")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0xBEEF);

    let mut env = MiniGrid::launch(env_id).unwrap_or_else(|e| {
        eprintln!("launch {env_id}: {e}");
        std::process::exit(1)
    });
    let mut q = QTable::new(alpha, gamma);
    let desc_mode = flag(args, "--descriptor").unwrap_or("region").to_string();
    // `--shaping map` uses the remembered-map distance to the goal as the
    // potential (memory modes only); a number keeps the descriptor potential.
    let shaping_arg = flag(args, "--shaping").unwrap_or("0");
    let map_shaping = shaping_arg == "map";
    let shaping: f32 = shaping_arg.parse().unwrap_or(0.0);
    // Potential from the object-centric descriptor: negative weighted distance
    // to the nearest key, door and goal. Potential-based shaping keeps the
    // optimal policy (Ng et al. 1999) when phi depends on state only.
    let potential = move |state: &[u8]| -> f32 {
        if shaping == 0.0 || state.len() != 10 {
            return 0.0;
        }
        let dist = |i: usize| -> f32 {
            let (bx, by) = (state[i], state[i + 1]);
            if bx == 255 {
                6.0
            } else {
                (bx as f32 - 3.0).abs() + (by as f32 - 3.0).abs()
            }
        };
        -shaping * (dist(1) + dist(4) + dist(7))
    };
    const ACTIONS: usize = 7;
    let linear = args.iter().any(|a| a == "--linear");
    let pg = args.iter().any(|a| a == "--pg");
    let use_rmax = args.iter().any(|a| a == "--rmax");
    let mut rmax = anax_env::rmax::RMax::new(ACTIONS, gamma);
    let features = |state: &[u8]| -> Vec<f32> {
        let mut f: Vec<f32> = state.iter().map(|b| *b as f32 / 255.0).collect();
        f.push(1.0);
        f
    };
    // The descriptor decides the feature count: 17 for memory, 29 for the
    // region view, 149 for full.
    let n_features = features(&describe_with_memory(
        &desc_mode,
        &mut anax_env::spatial::SpatialMemory::new(7, 7),
        0,
        (3, 3),
        &[0u8; 7 * 7 * 3],
    ))
    .len();
    let mut lq = LinearQ::new(n_features, ACTIONS, alpha, gamma);
    let mut policy = anax_env::policy_gradient::SoftmaxPolicy::new(n_features, ACTIONS, 0.01);
    // (features, action, shaped reward) of the current episode.
    let mut trajectory: Vec<(Vec<f32>, u8, f32)> = Vec::new();
    let mut rng = Rng::new(seed);
    let curiosity: f32 = flag(args, "--curiosity")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    let mut wm = anax_env::world_model::WorldModel::default();
    let mut progress = LearningProgress::new(25);
    let mut successes = 0usize;
    for ep in 0..episodes {
        let mut obs = env.reset(seed.wrapping_add(ep as u64)).unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        });
        let mut smem = anax_env::spatial::SpatialMemory::new(32, 32);
        let mut ret = 0.0f32;
        let mut steps = 0usize;
        for _ in 0..max_steps {
            steps += 1;
            let state =
                describe_with_memory(&desc_mode, &mut smem, obs.direction, obs.pos, &obs.image);
            let map_potential = |mem: &anax_env::spatial::SpatialMemory| -> f32 {
                if !map_shaping {
                    return 0.0;
                }
                -mem.path_to_object(anax_env::spatial::OBJ_GOAL)
                    .map(|p| p.len() as f32)
                    .unwrap_or(0.0)
            };
            let phi = if map_shaping {
                map_potential(&smem)
            } else {
                potential(&state)
            };
            let s = desc_hash(&state);
            let feats = features(&state);
            let explore = (rng.next_u64() as f64) / (u64::MAX as f64) < epsilon;
            let a = if use_rmax {
                rmax.best_action(s)
            } else if pg {
                policy.sample(&feats, &mut rng)
            } else if explore {
                rng.below(ACTIONS) as u8
            } else if linear {
                lq.best_action(&feats, ACTIONS)
            } else {
                q.best_action(s, ACTIONS)
            };
            let step = env.step(a).unwrap_or_else(|e| {
                eprintln!("step: {e}");
                std::process::exit(1)
            });
            let next = describe_with_memory(
                &desc_mode,
                &mut smem,
                step.observation.direction,
                step.observation.pos,
                &step.observation.image,
            );
            let next_hash = desc_hash(&next);
            let next_state = if step.done { None } else { Some(next_hash) };
            let phi_next = if step.done {
                0.0
            } else if map_shaping {
                map_potential(&smem)
            } else {
                potential(&next)
            };
            let shaped = step.reward + gamma * phi_next - phi;
            let bonus = if curiosity > 0.0 {
                curiosity * wm.uncertainty(s, a)
            } else {
                0.0
            };
            if pg {
                trajectory.push((feats.clone(), a, shaped + bonus));
            } else if use_rmax {
                rmax.observe(
                    s,
                    a,
                    if step.done { s } else { next_hash },
                    step.reward,
                    step.done,
                );
            } else if linear {
                let next_feats = features(&next);
                lq.update(
                    &feats,
                    a,
                    shaped + bonus,
                    next_state.map(|_| next_feats.as_slice()),
                    ACTIONS,
                );
            } else {
                q.update(s, a, shaped + bonus, next_state, ACTIONS);
            }
            wm.observe(s, a, next_hash, step.reward);
            ret += step.reward;
            obs = step.observation;
            if use_rmax && (step.done || steps.is_multiple_of(25)) {
                rmax.replan(20);
            }
            if step.done {
                if step.reward > 0.0 {
                    successes += 1;
                }
                break;
            }
        }
        if pg {
            // REINFORCE: discounted return to go, newest first.
            let mut g = 0.0f32;
            for (feats, a, r) in trajectory.drain(..).rev() {
                g = r + gamma * g;
                policy.update(&feats, a, g);
            }
        }
        progress.push(ret);
        if (ep + 1) % 25 == 0 {
            let w = progress.windows();
            println!(
                "episode {}/{} window_mean={:.3} successes={successes}",
                ep + 1,
                episodes,
                w.last().copied().unwrap_or(0.0)
            );
        }
    }
    env.close().ok();
    let q_entries = if use_rmax {
        rmax.known_pairs()
    } else {
        q.len()
    };
    println!(
        "episodes={episodes} q_entries={} successes={successes} success_rate={:.3}",
        q_entries,
        successes as f32 / episodes as f32
    );
    println!("return_windows(25)={:?}", progress.windows());
    println!(
        "first={:?} last={:?} delta={:?}",
        progress.first(),
        progress.last(),
        progress.delta()
    );
}

/// `describe`, plus a `memory` mode sourced from the 2D map instead of the
/// current frame.
fn describe_with_memory(
    mode: &str,
    mem: &mut anax_env::spatial::SpatialMemory,
    direction: u8,
    pos: (u8, u8),
    image: &[u8],
) -> Vec<u8> {
    if mode == "memory" {
        mem.observe(direction, pos, image, 7, 7, 3);
        mem.descriptor_ext(direction)
    } else {
        describe(mode, direction, image)
    }
}

fn describe(mode: &str, direction: u8, image: &[u8]) -> Vec<u8> {
    use anax_env::world_model::{object_descriptor, region_descriptor, slot_descriptor};
    match mode {
        "slot" => slot_descriptor(direction, image, 7, 7, 3),
        "object" => object_descriptor(direction, image, 7, 7, 3),
        "full" => {
            let mut s = vec![direction];
            s.extend_from_slice(image);
            s
        }
        _ => region_descriptor(direction, image, 7, 7, 3),
    }
}

pub(crate) fn learn_multi_cmd(args: &[String]) {
    use anax_env::controller::Controller;
    use anax_env::qlearning::QTable;
    use anax_env::world_model::{desc_hash, region_descriptor};
    use anax_env::{MiniGrid, Rng};

    let ids: Vec<String> = flag(args, "--env-ids")
        .unwrap_or("MiniGrid-Empty-5x5-v0,MiniGrid-DoorKey-5x5-v0")
        .split(',')
        .map(|s| s.trim().to_string())
        .collect();
    let episodes: usize = flag(args, "--episodes")
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let max_steps: usize = flag(args, "--max-steps")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let (alpha, gamma, epsilon) = (0.2f32, 0.95f32, 0.2f64);
    const ACTIONS: usize = 7;

    let mut ctrl = Controller::new(25);
    let mut rng = Rng::new(42);
    let mut agents: Vec<(String, MiniGrid, QTable, u64)> = Vec::new();
    for id in &ids {
        ctrl.register(id);
        let env = MiniGrid::launch(id).unwrap_or_else(|e| {
            eprintln!("launch {id}: {e}");
            std::process::exit(1)
        });
        agents.push((id.to_string(), env, QTable::new(alpha, gamma), 0));
    }

    for ep in 0..episodes {
        let name = ctrl.choose().unwrap();
        let idx = agents.iter().position(|a| a.0 == name).unwrap();
        let (_, env, q, chosen) = &mut agents[idx];
        *chosen += 1;
        let mut obs = env.reset(ep as u64).unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        });
        let mut ret = 0.0f32;
        for _ in 0..max_steps {
            let state = region_descriptor(obs.direction, &obs.image, 7, 7, 3);
            let s = desc_hash(&state);
            let explore = (rng.next_u64() as f64) / (u64::MAX as f64) < epsilon;
            let a = if explore {
                rng.below(ACTIONS) as u8
            } else {
                q.best_action(s, ACTIONS)
            };
            let step = env.step(a).unwrap_or_else(|e| {
                eprintln!("step: {e}");
                std::process::exit(1)
            });
            let next =
                region_descriptor(step.observation.direction, &step.observation.image, 7, 7, 3);
            let next_state = if step.done {
                None
            } else {
                Some(desc_hash(&next))
            };
            q.update(s, a, step.reward, next_state, ACTIONS);
            ret += step.reward;
            obs = step.observation;
            if step.done {
                break;
            }
        }
        ctrl.record(&name, ret);
    }

    for (name, env, _, chosen) in agents {
        env.close().ok();
        println!("{name}: chosen={chosen}");
    }
    for (name, first, last) in ctrl.report() {
        println!("{name}: first_window={first:?} last_window={last:?}");
    }
}

pub(crate) fn learn_options_cmd(args: &[String]) {
    use anax_env::options::{GO_DOOR, GO_GOAL, GO_KEY, OPTIONS, bfs_first_step, parse_objects};
    use anax_env::qlearning::QTable;
    use anax_env::world_model::{desc_hash, object_descriptor};
    use anax_env::{LearningProgress, MiniGrid, Rng};

    let env_id = flag(args, "--env-id").unwrap_or("MiniGrid-DoorKey-5x5-v0");
    let episodes: usize = flag(args, "--episodes")
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let epsilon: f64 = flag(args, "--epsilon")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.2);
    let gamma: f32 = 0.95;
    let max_option_steps = 20usize;
    let trace = args.iter().any(|a| a == "--trace");
    // Navigate around walls and closed doors using the view. Object offsets
    // are agent-relative: dx right, dy backwards (the agent is at (3, 6)).
    let nav = |image: &[u8], dir: u8, target: Option<(i32, i32)>| -> u8 {
        let step = target.and_then(|t| bfs_first_step(image, 7, 7, 3, (3 + t.0, 6 + t.1)));
        if trace {
            eprintln!("nav target={target:?} step={step:?}");
        }
        let _ = dir;
        match step {
            Some((dx, dy)) => anax_env::options::primitive_egocentric(dx, dy),
            None => 2,
        }
    };
    let max_episode_steps = 200usize;

    let mut env = MiniGrid::launch(env_id).unwrap_or_else(|e| {
        eprintln!("launch {env_id}: {e}");
        std::process::exit(1)
    });
    let mut q = QTable::new(0.2, gamma);
    let mut rng = Rng::new(0xD00D);
    let mut progress = LearningProgress::new(50);
    let mut successes = 0usize;

    for ep in 0..episodes {
        let mut obs = env.reset(ep as u64).unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        });
        if trace && ep == 0 {
            for y in 0..7 {
                let row: String = (0..7)
                    .map(|x| format!("{:2} ", obs.image[(y * 7 + x) * 3]))
                    .collect();
                eprintln!("grid {row}");
            }
        }
        let mut total_steps = 0usize;
        let mut success = false;
        loop {
            let desc = object_descriptor(obs.direction, &obs.image, 7, 7, 3);
            let s = desc_hash(&desc);
            let explore = (rng.next_u64() as f64) / (u64::MAX as f64) < epsilon;
            let o = if explore {
                rng.below(OPTIONS) as u8
            } else {
                // Random tie-break: with all values zero, always picking option 0
                // would starve the door and goal options.
                let best = q.best_action(s, OPTIONS);
                let bestv = q.value(s, best);
                let tied: Vec<u8> = (0..OPTIONS as u8)
                    .filter(|a| (q.value(s, *a) - bestv).abs() < 1e-6)
                    .collect();
                tied[rng.below(tied.len())]
            };
            let mut disc_return = 0.0f32;
            let mut discount = 1.0f32;
            let mut done = false;
            for _ in 0..max_option_steps {
                let view =
                    parse_objects(&object_descriptor(obs.direction, &obs.image, 7, 7, 3)).unwrap();
                let a = match o {
                    GO_KEY => match view.key {
                        Some((dx, dy)) if dx.abs() + dy.abs() <= 1 => 3, // pickup
                        other => nav(&obs.image, view.direction, other),
                    },
                    GO_DOOR => match view.door {
                        Some((dx, dy)) if dx.abs() + dy.abs() <= 1 => {
                            if view.door_state == 0 { 2 } else { 5 } // move in : toggle
                        }
                        other => nav(&obs.image, view.direction, other),
                    },
                    GO_GOAL => nav(&obs.image, view.direction, view.goal),
                    _ => rng.below(3) as u8,
                };
                if trace && ep == 0 {
                    eprintln!("opt={o} a={a} view={view:?}");
                }
                let step = env.step(a).unwrap_or_else(|e| {
                    eprintln!("step: {e}");
                    std::process::exit(1)
                });
                total_steps += 1;
                disc_return += discount * step.reward;
                discount *= gamma;
                obs = step.observation;
                if step.reward > 0.0 {
                    success = true;
                }
                done = step.done;
                let view2 =
                    parse_objects(&object_descriptor(obs.direction, &obs.image, 7, 7, 3)).unwrap();
                let terminated = match o {
                    GO_KEY => view2.key.is_none(), // end only when picked up (or lost)
                    GO_DOOR => view2
                        .door
                        .map(|(x, y)| x.abs() + y.abs() <= 1 && view2.door_state == 0)
                        .unwrap_or(true),
                    GO_GOAL => view2
                        .goal
                        .map(|(x, y)| x.abs() + y.abs() <= 1)
                        .unwrap_or(true),
                    _ => true,
                };
                if done || terminated || total_steps >= max_episode_steps {
                    break;
                }
            }
            let desc2 = object_descriptor(obs.direction, &obs.image, 7, 7, 3);
            let s2 = desc_hash(&desc2);
            let target = if done || total_steps >= max_episode_steps {
                disc_return
            } else {
                disc_return + discount * q.max_value(s2, OPTIONS)
            };
            q.update_target(s, o, target);
            if success || done || total_steps >= max_episode_steps {
                break;
            }
        }
        if success {
            successes += 1;
        }
        progress.push(if success { 1.0 } else { 0.0 });
    }
    env.close().ok();
    println!(
        "episodes={episodes} q_entries={} successes={successes} success_rate={:.3}",
        q.len(),
        successes as f32 / episodes as f32
    );
    println!("success_windows(50)={:?}", progress.windows());
}

/// Memory-driven exploration and navigation: build a 2D map from views, plan
/// on it, and follow the path. No learning, no weights: the map is the policy.
pub(crate) fn map_cmd(args: &[String]) {
    use anax_core::agent_loop;
    use anax_env::{MiniGrid, Rng};

    let env_id = flag(args, "--env-id").unwrap_or("MiniGrid-Empty-5x5-v0");
    let episodes: usize = flag(args, "--episodes")
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);
    let max_steps: usize = flag(args, "--max-steps")
        .and_then(|v| v.parse().ok())
        .unwrap_or(200);
    let size: usize = flag(args, "--map-size")
        .and_then(|v| v.parse().ok())
        .unwrap_or(32);
    let seed: u64 = flag(args, "--seed")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0xC0FFEE);
    let show = args.iter().any(|a| a == "--show");
    let trace = args.iter().any(|a| a == "--trace");

    let mut env = MiniGridEnv(MiniGrid::launch(env_id).unwrap_or_else(|e| {
        eprintln!("launch {env_id}: {e}");
        std::process::exit(1)
    }));
    let mut policy = MapPolicy::new(size, trace, Rng::new(seed));
    policy.rollouts = flag(args, "--rollouts")
        .and_then(|v| v.parse().ok())
        .unwrap_or(policy.rollouts);
    policy.depth = flag(args, "--depth")
        .and_then(|v| v.parse().ok())
        .unwrap_or(policy.depth);
    policy.frontier_gain = args.iter().any(|a| a == "--frontier-gain");
    let outcome = agent_loop::run(&mut env, &mut policy, episodes, max_steps, seed);
    env.0.close().ok();
    for (ep, (success, steps, known, seen)) in policy.log.iter().enumerate() {
        println!(
            "episode {ep}: success={success} steps={steps} known_cells={known} target_seen={seen}"
        );
    }
    if show {
        render_map(&policy.mem);
    }
    let successes = outcome.iter().filter(|e| e.success).count();
    let total_steps: usize = outcome.iter().map(|e| e.steps).sum();
    println!(
        "episodes={episodes} successes={successes} success_rate={:.3} mean_steps={:.1}",
        successes as f32 / episodes as f32,
        total_steps as f32 / episodes.max(1) as f32
    );
}

/// The MiniGrid bridge as a core loop environment.
struct MiniGridEnv(anax_env::MiniGrid);

impl anax_core::agent_loop::Environment for MiniGridEnv {
    type Observation = anax_env::Observation;
    type Action = u8;
    fn reset(&mut self, seed: u64) -> anax_env::Observation {
        self.0.reset(seed).unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        })
    }
    fn step(&mut self, action: u8) -> anax_core::agent_loop::LoopStep<anax_env::Observation> {
        let step = self.0.step(action).unwrap_or_else(|e| {
            eprintln!("step: {e}");
            std::process::exit(1)
        });
        anax_core::agent_loop::LoopStep {
            observation: step.observation,
            reward: step.reward,
            done: step.done,
        }
    }
}

/// The 2D-map policy as a core loop policy: frontier exploration, goal
/// planning and key/door unblocking on the remembered map.
struct MapPolicy {
    mem: anax_env::spatial::SpatialMemory,
    rng: anax_env::Rng,
    size: usize,
    trace: bool,
    /// Monte Carlo budget: rollouts per step and rollout depth.
    rollouts: usize,
    depth: usize,
    /// Explore toward the frontier with the most unseen neighbours.
    frontier_gain: bool,
    /// Map to load at the next episode start (resume from the Mind Image).
    pending_start: Option<anax_env::spatial::SpatialMemory>,
    // Per-episode state, reset in `begin`.
    started: bool,
    matching: bool,
    start_y: isize,
    reference: Option<(u8, u8, (isize, isize))>,
    pre_steps: usize,
    idle: usize,
    last_known: usize,
    focus: Option<Focus>,
    door_focus: Option<(isize, isize)>,
    relocate: Option<(isize, isize)>,
    moved_balls: Vec<(isize, isize)>,
    moved_keys: Vec<(isize, isize)>,
    drop_pending: bool,
    drop_avoid: bool,
    pickup: Option<(u8, u8)>,
    saw_target: bool,
    steps: usize,
    /// (success, steps, known cells, target seen) per finished episode.
    log: Vec<(bool, usize, usize, bool)>,
}

impl MapPolicy {
    fn new(size: usize, trace: bool, rng: anax_env::Rng) -> Self {
        MapPolicy {
            mem: anax_env::spatial::SpatialMemory::new(size, size),
            rng,
            size,
            trace,
            rollouts: 60,
            depth: 20,
            frontier_gain: false,
            pending_start: None,
            started: false,
            matching: false,
            start_y: 0,
            reference: None,
            pre_steps: 0,
            idle: 0,
            last_known: 0,
            focus: None,
            door_focus: None,
            relocate: None,
            moved_balls: Vec::new(),
            moved_keys: Vec::new(),
            drop_pending: false,
            drop_avoid: false,
            pickup: None,
            saw_target: false,
            steps: 0,
            log: Vec::new(),
        }
    }
}

impl anax_core::agent_loop::Policy<MiniGridEnv> for MapPolicy {
    fn begin(&mut self, _seed: u64) {
        use anax_env::spatial::SpatialMemory;
        self.mem = self
            .pending_start
            .take()
            .unwrap_or_else(|| SpatialMemory::new(self.size, self.size));
        self.started = false;
        self.matching = false;
        self.start_y = 0;
        self.reference = None;
        self.pre_steps = 0;
        self.idle = 0;
        self.last_known = 0;
        self.focus = None;
        self.door_focus = None;
        self.relocate = None;
        self.moved_balls.clear();
        self.moved_keys.clear();
        self.drop_pending = false;
        self.drop_avoid = false;
        self.pickup = None;
        self.saw_target = false;
        self.steps = 0;
    }

    fn act(&mut self, obs: &anax_env::Observation, _env: &MiniGridEnv) -> u8 {
        use anax_env::spatial::{
            MapCell, OBJ_BALL, OBJ_BOX, OBJ_DOOR, OBJ_EMPTY, OBJ_FLOOR, OBJ_GOAL, OBJ_KEY,
        };
        if !self.started {
            self.started = true;
            self.matching = obs.mission.contains("matching object");
            self.start_y = obs.pos.1 as isize;
            self.pickup = anax_env::options::mission_target(&obs.mission);
        }
        self.mem
            .observe(obs.direction, obs.pos, &obs.image, 7, 7, 3);
        if self.mem.known() == self.last_known {
            self.idle += 1;
        } else {
            self.idle = 0;
            self.last_known = self.mem.known();
        }
        // MiniGrid draws the carried object in the agent's own view cell:
        // the inventory is observed, not inferred from intended pickups.
        let carried = carried_from_view(&obs.image, 7, 7, 3);
        let carrying = carried.map(|(o, _)| o);
        let key_color = match carried {
            Some((OBJ_KEY, c)) => Some(c),
            _ => None,
        };
        if self.matching && self.reference.is_none() {
            let mut best: Option<(u8, u8, (isize, isize), isize)> = None;
            for x in 0..self.mem.width() as isize {
                for y in 0..self.mem.height() as isize {
                    let c = self.mem.cell(x, y).unwrap();
                    if !matches!(c.obj, OBJ_KEY | OBJ_BALL) {
                        continue;
                    }
                    let d = (y - self.start_y).abs();
                    // The reference object sits one row from the start row;
                    // the split objects sit two rows away. Ignore the latter
                    // until the start room has been looked at.
                    if d != 1 {
                        continue;
                    }
                    if best.map(|(_, _, _, bd)| d < bd).unwrap_or(true) {
                        best = Some((c.obj, c.color, (x, y), d));
                    }
                }
            }
            self.reference = best.map(|(o, col, p, _)| (o, col, p));
        }
        let target = if self.mem.nearest_where(&|c| c.obj == OBJ_GOAL).is_some() {
            None
        } else {
            self.pickup
        };
        self.saw_target |= self
            .mem
            .nearest_where(&|c| match target {
                Some((o, col)) => c.obj == o && c.color == col,
                None => c.obj == OBJ_GOAL,
            })
            .is_some();
        let is_target = |c: MapCell| match target {
            Some((obj, color)) => c.obj == obj && c.color == color,
            None => c.obj == OBJ_GOAL,
        };
        let on_arrival = if target.is_some() { 3 } else { 2 };
        // Navigate to a cell next to a cell matching `pred`; on arrival
        // face it and act. Closed doors on the path are toggled by
        // next_action; only locked doors are ever targeted here.
        let go_adjacent = |mem: &anax_env::spatial::SpatialMemory,
                           pred: &dyn Fn(isize, isize, MapCell) -> bool,
                           on_arrival: u8|
         -> Option<u8> {
            let path = mem.path_to_adjacent_where(pred)?;
            Some(match path.first() {
                Some(&step) => mem.next_action(Some(step)),
                None => {
                    let (x, y) = mem.pos();
                    let target = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .map(|(dx, dy)| (x + dx, y + dy))
                        .find(|(nx, ny)| mem.cell(*nx, *ny).is_some_and(|c| pred(*nx, *ny, c)));
                    match target {
                        Some(t) => {
                            let (fx, fy) = anax_env::spatial::forward(mem.dir());
                            if (x + fx, y + fy) == t {
                                on_arrival
                            } else {
                                mem.next_action(Some(t))
                            }
                        }
                        None => 2,
                    }
                }
            })
        };
        if self.focus.map(|f| !f.alive(&self.mem)).unwrap_or(true) {
            self.focus = choose_focus(&self.mem, key_color, &self.moved_keys);
        }
        if self.relocate.is_none()
            && let Some(f) = self.focus
        {
            let blocked = f.obj == OBJ_DOOR
                || self
                    .mem
                    .path_to_adjacent_where(&|x, y, c| f.matches(x, y, c))
                    .is_none();
            if blocked {
                self.relocate = adjacent_ball(&self.mem, f.cell, &self.moved_balls);
            }
        }
        // What the chosen action would pick up, if it is a pickup.
        let mut want: Option<u8> = None;
        let mut why = "explore";
        let mut action = if self.matching && self.reference.is_none() && self.pre_steps < 150 {
            why = "memory-pre";
            self.pre_steps += 1;
            explore(&self.mem, &mut self.rng, self.frontier_gain)
        } else if self.matching {
            match self.reference {
                Some((o, col, rp)) => {
                    why = "match";
                    match go_adjacent(
                        &self.mem,
                        &|x, y, c| c.obj == o && c.color == col && (x, y) != rp,
                        2,
                    ) {
                        Some(a) => a,
                        None => explore(&self.mem, &mut self.rng, self.frontier_gain),
                    }
                }
                None => explore(&self.mem, &mut self.rng, self.frontier_gain),
            }
        } else if self.drop_pending {
            why = "drop";
            let spot = if carrying.is_none() {
                None
            } else if self.drop_avoid {
                drop_action_where(&self.mem, &|x, y, c| {
                    matches!(c.obj, OBJ_EMPTY | OBJ_FLOOR) && !adjacent_door(&self.mem, x, y)
                })
            } else {
                drop_action(&self.mem)
            };
            match spot {
                Some(4) => {
                    if carrying == Some(OBJ_KEY) {
                        let (fx, fy) = anax_env::spatial::forward(self.mem.dir());
                        if self.moved_keys.len() >= 16 {
                            self.moved_keys.remove(0);
                        }
                        self.moved_keys
                            .push((self.mem.pos().0 + fx, self.mem.pos().1 + fy));
                    }
                    self.drop_pending = false;
                    self.drop_avoid = false;
                    4
                }
                Some(a) => a,
                // Nothing to drop or nowhere to put it: stop trying and let
                // the policy move on (it was pressing forward forever).
                None => {
                    self.drop_pending = false;
                    self.drop_avoid = false;
                    explore(&self.mem, &mut self.rng, self.frontier_gain)
                }
            }
        } else if let Some(a) = go_adjacent(&self.mem, &|_, _, c| is_target(c), on_arrival) {
            why = "target";
            if a == 3 {
                want = target.map(|t| t.0);
            }
            a
        } else if self.relocate.is_some() {
            why = "relocate";
            if carrying.is_some() {
                self.drop_pending = true;
                drop_action(&self.mem).unwrap_or(2)
            } else {
                match go_adjacent(
                    &self.mem,
                    &|x, y, c| c.obj == OBJ_BALL && !self.moved_balls.contains(&(x, y)),
                    3,
                ) {
                    Some(a) => {
                        want = Some(OBJ_BALL);
                        a
                    }
                    None => {
                        self.relocate = None;
                        explore(&self.mem, &mut self.rng, self.frontier_gain)
                    }
                }
            }
        } else {
            match self.focus {
                Some(f) => {
                    why = "focus";
                    match go_adjacent(&self.mem, &|x, y, c| f.matches(x, y, c), f.on_arrival) {
                        Some(a) => {
                            if a == f.on_arrival {
                                self.focus = None;
                                if f.obj == OBJ_KEY {
                                    // Let the pickup go through the carry check:
                                    // pressing pickup while carrying another
                                    // object fails silently and loops forever.
                                    want = Some(OBJ_KEY);
                                }
                            }
                            a
                        }
                        None => {
                            // The subgoal is not reachable: expand the
                            // reachable component instead of wandering.
                            // Toggling a box can reveal a key; relocating a
                            // ball can reopen a passage. Locked doors are the
                            // only real boundary and need their key.
                            self.focus = None;
                            match go_adjacent(&self.mem, &|_, _, c| c.obj == OBJ_BOX, 5) {
                                Some(a) => a,
                                None => {
                                    match go_adjacent(&self.mem, &|_, _, c| c.obj == OBJ_BALL, 3) {
                                        Some(a) => {
                                            want = Some(OBJ_BALL);
                                            a
                                        }
                                        None => {
                                            explore(&self.mem, &mut self.rng, self.frontier_gain)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                None => match door_explore(&self.mem, &mut self.rng, &mut self.door_focus) {
                    Some(a) => {
                        why = "door-explore";
                        a
                    }
                    None => explore(&self.mem, &mut self.rng, self.frontier_gain),
                },
            }
        };
        if want.is_some() && action == 3 {
            if carrying.is_some() {
                self.drop_pending = true;
                action = drop_action(&self.mem).unwrap_or(action);
            } else if want == Some(OBJ_BALL) {
                if let Some(p) = self.relocate {
                    if self.moved_balls.len() >= 16 {
                        self.moved_balls.remove(0);
                    }
                    self.moved_balls.push(p);
                }
                self.relocate = None;
                self.drop_pending = true;
                self.drop_avoid = true;
            }
        }
        // Stuck with nothing new learned: let the Monte Carlo approximation
        // choose instead of a random action.
        if self.idle > 20 {
            self.idle = 0;
            if let Some(a) = self.mem.mcts_action(
                &|_, _, c| is_target(c),
                key_color,
                &mut self.rng,
                self.rollouts,
                self.depth,
            ) {
                action = a;
                why = "mcts";
            }
        }
        if self.trace {
            let tgt_step = self
                .mem
                .path_to_adjacent_where(&|_, _, c| is_target(c))
                .and_then(|p| p.first().copied());
            let frontier = self.mem.path_to_frontier().and_then(|p| p.first().copied());
            let (fx, fy) = anax_env::spatial::forward(self.mem.dir());
            let front = self.mem.cell(self.mem.pos().0 + fx, self.mem.pos().1 + fy);
            eprintln!(
                "step={} idle={} pos={:?} dir={} target={target:?} key={key_color:?} carry={carrying:?} drop={} reloc={:?} tgt_step={tgt_step:?} frontier={frontier:?} focus={:?} front={front:?} want={want:?} why={why} action={action}",
                self.steps,
                self.idle,
                self.mem.pos(),
                self.mem.dir(),
                self.drop_pending,
                self.relocate,
                self.focus,
            );
        }
        action
    }

    fn record(&mut self, obs: &anax_env::Observation, action: u8, reward: f32, done: bool) {
        use anax_env::spatial::{OBJ_BALL, SpatialMemory};
        let _ = SpatialMemory::new(0, 0);
        self.steps += 1;
        if action == 2 {
            // Same check as before the loop refactor: the map's front cell at
            // the pre-step position. A ball there cannot be entered.
            let (fx, fy) = anax_env::spatial::forward(obs.direction);
            let front = (self.mem.pos().0 + fx, self.mem.pos().1 + fy);
            if self
                .mem
                .cell(front.0, front.1)
                .is_some_and(|c| c.obj == OBJ_BALL)
                && !self.moved_balls.contains(&front)
            {
                self.relocate = Some(front);
            }
        }
        if done {
            // The terminal frame is part of the episode: remember it too.
            self.mem
                .observe(obs.direction, obs.pos, &obs.image, 7, 7, 3);
            self.log
                .push((reward > 0.0, self.steps, self.mem.known(), self.saw_target));
        }
    }
}

/// Frontier-directed exploration: follow the path to the edge of the known
/// map, or step into a random unknown neighbour when already at the edge.
/// With `frontier_gain`, the target is the reachable frontier with the most
/// unseen neighbours instead of the nearest one.
fn explore(
    mem: &anax_env::spatial::SpatialMemory,
    rng: &mut anax_env::Rng,
    frontier_gain: bool,
) -> u8 {
    use anax_env::spatial::OBJ_UNSEEN;
    let path = if frontier_gain {
        mem.path_to_frontier_gain()
    } else {
        mem.path_to_frontier()
    };
    match path {
        Some(path) => match path.first() {
            Some(&step) => mem.next_action(Some(step)),
            None => {
                let (x, y) = mem.pos();
                let unknown: Vec<(isize, isize)> = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .map(|(dx, dy)| (x + dx, y + dy))
                    .filter(|(nx, ny)| mem.cell(*nx, *ny).is_some_and(|c| c.obj == OBJ_UNSEEN))
                    .collect();
                if unknown.is_empty() {
                    rng.below(7) as u8
                } else {
                    mem.next_action(Some(unknown[rng.below(unknown.len())]))
                }
            }
        },
        None => rng.below(7) as u8,
    }
}

/// The object the agent carries, read from its own cell in the view. Empty and
/// unseen both mean nothing (MiniGrid draws the agent's cell as empty then).
fn carried_from_view(image: &[u8], vw: usize, vh: usize, channels: usize) -> Option<(u8, u8)> {
    let i = ((vw / 2) * vh + (vh - 1)) * channels;
    match image.get(i).copied().unwrap_or(0) {
        0 | 1 => None,
        obj => Some((obj, image.get(i + 1).copied().unwrap_or(0))),
    }
}

/// A ball cell adjacent to `cell`, if any: it can block passage there.
fn adjacent_ball(
    mem: &anax_env::spatial::SpatialMemory,
    cell: (isize, isize),
    moved: &[(isize, isize)],
) -> Option<(isize, isize)> {
    use anax_env::spatial::OBJ_BALL;
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .iter()
        .map(|(dx, dy)| (cell.0 + dx, cell.1 + dy))
        .find(|(x, y)| {
            mem.cell(*x, *y).is_some_and(|c| c.obj == OBJ_BALL) && !moved.contains(&(*x, *y))
        })
}

/// Prefer unexplored space behind a known unlocked door over a plain
/// frontier: in a rooms maze the nearest frontier is often inside the current
/// room, and crossing a door is what discovers a new room.
fn door_explore(
    mem: &anax_env::spatial::SpatialMemory,
    rng: &mut anax_env::Rng,
    focus: &mut Option<(isize, isize)>,
) -> Option<u8> {
    use anax_env::spatial::{OBJ_DOOR, OBJ_UNSEEN};
    // One door at a time: keep it until it is open, unreachable, or crossed.
    if !focus.is_some_and(|p| {
        mem.cell(p.0, p.1)
            .is_some_and(|c| c.obj == OBJ_DOOR && c.state <= 1)
    }) {
        *focus = None;
    }
    if focus.is_none() {
        *focus = mem
            .path_to_where(&|x, y, c| {
                c.obj == OBJ_DOOR
                    && c.state <= 1
                    && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                        mem.cell(x + dx, y + dy)
                            .is_some_and(|n| n.obj == OBJ_UNSEEN)
                    })
            })
            .and_then(|p| p.last().copied());
    }
    let door = (*focus)?;
    match mem.path_to_where(&|x, y, _| (x, y) == door) {
        Some(path) => match path.first() {
            Some(&step) => Some(mem.next_action(Some(step))),
            None => {
                // Standing on the door: enter the unexplored side, then let
                // the next door be chosen.
                *focus = None;
                let (x, y) = mem.pos();
                let unknown: Vec<(isize, isize)> = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .map(|(dx, dy)| (x + dx, y + dy))
                    .filter(|(nx, ny)| mem.cell(*nx, *ny).is_some_and(|c| c.obj == OBJ_UNSEEN))
                    .collect();
                if unknown.is_empty() {
                    Some(rng.below(7) as u8)
                } else {
                    Some(mem.next_action(Some(unknown[rng.below(unknown.len())])))
                }
            }
        },
        None => {
            *focus = None;
            Some(rng.below(7) as u8)
        }
    }
}

/// Face a neighbour accepted by `ok` and drop the carried object there (4).
/// None when no neighbour is acceptable: the caller must not keep retrying.
fn drop_action_where(
    mem: &anax_env::spatial::SpatialMemory,
    ok: &dyn Fn(isize, isize, anax_env::spatial::MapCell) -> bool,
) -> Option<u8> {
    let (x, y) = mem.pos();
    let t = [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .iter()
        .map(|(dx, dy)| (x + dx, y + dy))
        .find(|(nx, ny)| mem.cell(*nx, *ny).is_some_and(|c| ok(*nx, *ny, c)))?;
    let (fx, fy) = anax_env::spatial::forward(mem.dir());
    Some(if (x + fx, y + fy) == t {
        4
    } else {
        mem.next_action(Some(t))
    })
}

/// Face an empty neighbour and drop the carried object there (action 4).
fn drop_action(mem: &anax_env::spatial::SpatialMemory) -> Option<u8> {
    use anax_env::spatial::{OBJ_EMPTY, OBJ_FLOOR};
    drop_action_where(mem, &|_, _, c| matches!(c.obj, OBJ_EMPTY | OBJ_FLOOR))
}

/// A committed subgoal: keep navigating to one cell until it is reached or
/// no longer matches the map.
#[derive(Debug, Clone, Copy)]
struct Focus {
    obj: u8,
    color: u8,
    cell: (isize, isize),
    on_arrival: u8,
}

impl Focus {
    fn alive(self, mem: &anax_env::spatial::SpatialMemory) -> bool {
        use anax_env::spatial::OBJ_DOOR;
        mem.cell(self.cell.0, self.cell.1).is_some_and(|c| {
            c.obj == self.obj
                && (self.obj != OBJ_DOOR || c.state == 2)
                && (self.color == u8::MAX || c.color == self.color)
        })
    }

    fn matches(self, x: isize, y: isize, c: anax_env::spatial::MapCell) -> bool {
        (x, y) == self.cell && c.obj == self.obj && (self.color == u8::MAX || c.color == self.color)
    }
}

/// Next committed subgoal: the locked-door chain. Open the door when its key
/// is carried, else fetch that key, else open a box that may hide it.
fn choose_focus(
    mem: &anax_env::spatial::SpatialMemory,
    key_color: Option<u8>,
    moved_keys: &[(isize, isize)],
) -> Option<Focus> {
    use anax_env::spatial::{OBJ_BOX, OBJ_DOOR, OBJ_KEY};
    let color = locked_door(mem, key_color)?;
    if key_color == Some(color) {
        let cell = mem.nearest_where(&|c| c.obj == OBJ_DOOR && c.state == 2 && c.color == color)?;
        return Some(Focus {
            obj: OBJ_DOOR,
            color,
            cell,
            on_arrival: 5,
        });
    }
    if let Some(cell) = mem.nearest_where_xy(&|x, y, c| {
        c.obj == OBJ_KEY && c.color == color && !moved_keys.contains(&(x, y))
    }) {
        return Some(Focus {
            obj: OBJ_KEY,
            color,
            cell,
            on_arrival: 3,
        });
    }
    let cell = mem.nearest_where(&|c| c.obj == OBJ_BOX)?;
    Some(Focus {
        obj: OBJ_BOX,
        color: u8::MAX,
        cell,
        on_arrival: 5,
    })
}

/// Color of the locked door to pursue. A carried key wins; otherwise the
/// nearest door whose key is remembered; otherwise the nearest locked door.
/// Picking per step by raw distance flips between two doors and oscillates.
fn locked_door(mem: &anax_env::spatial::SpatialMemory, key_color: Option<u8>) -> Option<u8> {
    use anax_env::spatial::{OBJ_DOOR, OBJ_KEY};
    if let Some(k) = key_color
        && mem
            .nearest_where(&|c| c.obj == OBJ_DOOR && c.state == 2 && c.color == k)
            .is_some()
    {
        return Some(k);
    }
    let mut best: Option<(u8, isize)> = None;
    for x in 0..mem.width() as isize {
        for y in 0..mem.height() as isize {
            let c = mem.cell(x, y).unwrap();
            if c.obj != OBJ_DOOR || c.state != 2 {
                continue;
            }
            let has_key = mem
                .nearest_where(&|k| k.obj == OBJ_KEY && k.color == c.color)
                .is_some();
            let d =
                (x - mem.pos().0).abs() + (y - mem.pos().1).abs() + if has_key { 0 } else { 1000 };
            if best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((c.color, d));
            }
        }
    }
    best.map(|(color, _)| color)
}

/// True when a door is one of the four neighbours of (x, y).
fn adjacent_door(mem: &anax_env::spatial::SpatialMemory, x: isize, y: isize) -> bool {
    use anax_env::spatial::OBJ_DOOR;
    [(1, 0), (-1, 0), (0, 1), (0, -1)]
        .iter()
        .any(|(dx, dy)| mem.cell(x + dx, y + dy).is_some_and(|c| c.obj == OBJ_DOOR))
}

/// ASCII dump of the remembered map, cropped to the known region.
fn render_map(mem: &anax_env::spatial::SpatialMemory) {
    use anax_env::spatial::{
        OBJ_BALL, OBJ_BOX, OBJ_DOOR, OBJ_EMPTY, OBJ_FLOOR, OBJ_GOAL, OBJ_KEY, OBJ_LAVA, OBJ_UNSEEN,
        OBJ_WALL,
    };
    let (mut min, mut max) = ((isize::MAX, isize::MAX), (isize::MIN, isize::MIN));
    for x in 0..mem.width() as isize {
        for y in 0..mem.height() as isize {
            if mem.cell(x, y).unwrap().obj != OBJ_UNSEEN {
                min = (min.0.min(x), min.1.min(y));
                max = (max.0.max(x), max.1.max(y));
            }
        }
    }
    if min.0 > max.0 {
        return;
    }
    for y in min.1..=max.1 {
        let row: String = (min.0..=max.0)
            .map(|x| {
                if (x, y) == mem.pos() {
                    return '@';
                }
                match mem.cell(x, y).unwrap().obj {
                    OBJ_UNSEEN => ' ',
                    OBJ_WALL => '#',
                    OBJ_DOOR => {
                        if mem.cell(x, y).unwrap().state == 0 {
                            'd'
                        } else {
                            'D'
                        }
                    }
                    OBJ_KEY => 'K',
                    OBJ_BOX => 'B',
                    OBJ_BALL => 'o',
                    OBJ_GOAL => 'G',
                    OBJ_LAVA => 'L',
                    OBJ_EMPTY | OBJ_FLOOR => '.',
                    _ => '?',
                }
            })
            .collect();
        println!("{row}");
    }
}

/// Latest minigrid/map facet in a compartment, decoded.
fn load_map(image: &std::path::Path, compartment: &str) -> anax_env::spatial::SpatialMemory {
    use anax_core::image::MindImage;
    use anax_env::spatial::SpatialMemory;
    let img = MindImage::load(image).unwrap_or_else(|e| {
        eprintln!("load {}: {e}", image.display());
        std::process::exit(1)
    });
    let facet = img.compartments.get(compartment).and_then(|fs| {
        fs.iter()
            .filter(|f| f.name == "minigrid/map")
            .max_by_key(|f| f.id)
    });
    let facet = match facet {
        Some(f) => f,
        None => {
            eprintln!("no minigrid/map facet in compartment {compartment}");
            std::process::exit(1)
        }
    };
    SpatialMemory::decode(&facet.content).unwrap_or_else(|e| {
        eprintln!("decode map: {e}");
        std::process::exit(1)
    })
}

/// One comparable line for save/load equality checks.
fn map_signature(mem: &anax_env::spatial::SpatialMemory) -> String {
    use anax_env::spatial::OBJ_GOAL;
    format!(
        "map known_cells={} views={} dropped={} pos=({},{}) dir={} goal_path={:?} descriptor={:02x?}",
        mem.known(),
        mem.views(),
        mem.dropped(),
        mem.pos().0,
        mem.pos().1,
        mem.dir(),
        mem.path_to_object(OBJ_GOAL),
        mem.descriptor(mem.dir())
    )
}

/// Spatial compartment round trip: run one map episode, store the map as a
/// Mind Image facet, then reload it and print the same signature. The load
/// side needs no environment: the map alone is enough to plan again.
pub(crate) fn map_image_cmd(args: &[String]) {
    use anax_core::image::{Facet, FacetKind, MindImage};
    use anax_env::{MiniGrid, Rng};
    use std::path::Path;

    let image = match flag(args, "--image") {
        Some(p) => Path::new(p).to_path_buf(),
        None => {
            eprintln!(
                "usage: map-image save|load --image PATH [--compartment C] [--env-id ID] [--seed N] [--map-size N] [--max-steps N]"
            );
            std::process::exit(2);
        }
    };
    let compartment = flag(args, "--compartment").unwrap_or("spatial");
    match args.first().map(String::as_str) {
        Some("save") => {
            let env_id = flag(args, "--env-id").unwrap_or("MiniGrid-Empty-5x5-v0");
            let seed: u64 = flag(args, "--seed")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0xC0FFEE);
            let size: usize = flag(args, "--map-size")
                .and_then(|v| v.parse().ok())
                .unwrap_or(32);
            let max_steps: usize = flag(args, "--max-steps")
                .and_then(|v| v.parse().ok())
                .unwrap_or(300);
            let mut env = MiniGridEnv(MiniGrid::launch(env_id).unwrap_or_else(|e| {
                eprintln!("launch {env_id}: {e}");
                std::process::exit(1)
            }));
            let mut policy = MapPolicy::new(size, false, Rng::new(seed));
            let outcome = anax_core::agent_loop::run(&mut env, &mut policy, 1, max_steps, seed);
            env.0.close().ok();
            let (success, steps) = (outcome[0].success, outcome[0].steps);
            let mem = &policy.mem;
            let mut img = if image.exists() {
                MindImage::load(&image).unwrap_or_else(|e| {
                    eprintln!("load {}: {e}", image.display());
                    std::process::exit(1)
                })
            } else {
                MindImage::new("compact-mosaic", 1)
            };
            let id = img.ledger.len() as u64 + 1;
            img.add_facet(
                compartment,
                Facet {
                    id,
                    kind: FacetKind::Belief,
                    name: "minigrid/map".into(),
                    content: mem.encode(),
                    verified: false,
                },
            );
            img.append_ledger(
                "spatial.save",
                format!(
                    "env={env_id} seed={seed} success={success} steps={steps} {}",
                    map_signature(mem)
                ),
            );
            img.save_atomic(&image).unwrap_or_else(|e| {
                eprintln!("save {}: {e}", image.display());
                std::process::exit(1)
            });
            println!(
                "saved minigrid/map to {} compartment={compartment}",
                image.display()
            );
            println!("{}", map_signature(mem));
        }
        Some("load") => {
            let mem = load_map(&image, compartment);
            println!(
                "loaded minigrid/map from {} compartment={compartment}",
                image.display()
            );
            println!("{}", map_signature(&mem));
        }
        Some("resume") => {
            // Load the persisted map, then keep acting from it in a fresh
            // process: the Mind Image is the agent's memory across restarts.
            let env_id = flag(args, "--env-id").unwrap_or("MiniGrid-Empty-5x5-v0");
            let seed: u64 = flag(args, "--seed")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0xC0FFEE);
            let size: usize = flag(args, "--map-size")
                .and_then(|v| v.parse().ok())
                .unwrap_or(32);
            let max_steps: usize = flag(args, "--max-steps")
                .and_then(|v| v.parse().ok())
                .unwrap_or(300);
            let start = load_map(&image, compartment);
            let known_before = start.known();
            let mut env = MiniGridEnv(MiniGrid::launch(env_id).unwrap_or_else(|e| {
                eprintln!("launch {env_id}: {e}");
                std::process::exit(1)
            }));
            let mut policy = MapPolicy::new(size, false, Rng::new(seed));
            policy.pending_start = Some(start);
            let outcome = anax_core::agent_loop::run(&mut env, &mut policy, 1, max_steps, seed);
            env.0.close().ok();
            println!(
                "resumed known_before={known_before} success={} steps={} known_after={}",
                outcome[0].success,
                outcome[0].steps,
                policy.mem.known()
            );
        }
        _ => {
            eprintln!(
                "usage: map-image save|load --image PATH [--compartment C] [--env-id ID] [--seed N] [--map-size N] [--max-steps N]"
            );
            std::process::exit(2);
        }
    }
}
