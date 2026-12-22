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
