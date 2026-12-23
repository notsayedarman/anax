use crate::flag;
use anax_core::assimilate::{self, Example};
use anax_core::image::MindImage;
use std::path::Path;

pub(crate) fn image(args: &[String]) {
    let path = args.get(1).map(Path::new).unwrap_or_else(|| {
        eprintln!("usage: image init|show|verify PATH");
        std::process::exit(2)
    });
    match args.first().map(String::as_str) {
        Some("init") => {
            let mut img = MindImage::new("compact-mosaic", 1);
            img.append_ledger("init", format!("path: {}", path.display()));
            if let Err(e) = img.save_atomic(path) {
                eprintln!("save failed: {e}");
                std::process::exit(1);
            }
            println!(
                "wrote {} identity {} v{}",
                path.display(),
                img.identity.mind_id,
                img.identity.version
            );
        }
        Some("show") => {
            let img = match MindImage::load(path) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("load failed: {e}");
                    std::process::exit(1);
                }
            };
            println!(
                "identity {} v{}",
                img.identity.mind_id, img.identity.version
            );
            println!(
                "policy keep_previous_images={}",
                img.policy.keep_previous_images
            );
            print_signature(&img, trusted_key(args).as_ref());
            for (name, facets) in &img.compartments {
                println!("compartment {name} facets={}", facets.len());
                for f in facets {
                    println!(
                        "  {:?} #{} {} verified={} content={:?}",
                        f.kind, f.id, f.name, f.verified, f.content
                    );
                }
            }
            println!("ledger records={}", img.ledger.len());
            if args.iter().any(|a| a == "--text") {
                println!("--- facet text:");
                for facets in img.compartments.values() {
                    for f in facets {
                        println!("{}", f.content);
                    }
                }
                println!("--- ledger text:");
                for rec in &img.ledger {
                    println!("{} {} {}", rec.seq, rec.op, rec.detail);
                }
            }
            match img.verify_ledger() {
                Ok(()) => println!("ledger OK"),
                Err(seq) => {
                    println!("ledger BROKEN at {seq}");
                    std::process::exit(1);
                }
            }
        }
        Some("verify") => {
            let a = match MindImage::load(path) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("load failed: {e}");
                    std::process::exit(1);
                }
            };
            let b = MindImage::decode(&a.encode().unwrap()).unwrap();
            let probes = anax_core::routing::default_probes();
            let ra = anax_core::routing::routing_fingerprint(&a, &probes);
            let rb = anax_core::routing::routing_fingerprint(&b, &probes);
            if a.identity == b.identity
                && a.compartments == b.compartments
                && a.ledger == b.ledger
                && ra == rb
            {
                println!(
                    "PASS identity and routing identical after reload: {} v{}",
                    a.identity.mind_id, a.identity.version
                );
                println!("routing: {}", ra.join("; "));
            } else {
                println!("FAIL identity, content or routing differs after reload");
                std::process::exit(1);
            }
            if !print_signature(&a, trusted_key(args).as_ref()) {
                std::process::exit(1);
            }
        }
        _ => {
            eprintln!("usage: image init|show|verify PATH");
            std::process::exit(2);
        }
    }
}

/// CSV rows: comma-separated numbers, last column is the observed output.
pub(crate) fn parse_rows(path: &str) -> Vec<Example> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("read {path}: {e}");
        std::process::exit(1)
    });
    let mut rows = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let vals: Result<Vec<f64>, _> = line.split(',').map(|v| v.trim().parse()).collect();
        match vals {
            Ok(v) if v.len() >= 2 => rows.push(Example {
                inputs: v[..v.len() - 1].to_vec(),
                output: *v.last().unwrap(),
            }),
            _ if rows.is_empty() && n == 0 => {} // header
            _ => eprintln!("skip line {}: {line}", n + 1),
        }
    }
    rows
}

pub(crate) fn assimilate_cmd(args: &[String]) {
    let dataset = flag(args, "--dataset").unwrap_or_else(|| {
        eprintln!("--dataset required");
        std::process::exit(2)
    });
    let image_path = flag(args, "--image").unwrap_or(".anax");
    let max_nodes: usize = flag(args, "--max-nodes")
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);
    let min_held_out: f64 = flag(args, "--min-held-out")
        .and_then(|v| v.parse().ok())
        .unwrap_or(assimilate::DEFAULT_MIN_HELD_OUT);
    let name = Path::new(dataset)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("dataset")
        .to_string();
    let ds = assimilate::clean(&name, parse_rows(dataset));
    if ds.rows.is_empty() {
        eprintln!("no usable rows in {dataset}");
        std::process::exit(1);
    }
    let rows = ds.rows.len();
    let t0 = std::time::Instant::now();
    let outcomes = assimilate::assimilate_with(&ds, max_nodes, min_held_out);
    let elapsed = t0.elapsed();
    let mut image = if Path::new(image_path).exists() {
        MindImage::load(Path::new(image_path)).unwrap_or_else(|e| {
            eprintln!("load {image_path}: {e}");
            std::process::exit(1)
        })
    } else {
        MindImage::new("compact-mosaic", 1)
    };
    let (c, q) = assimilate::adopt(&mut image, &ds.name, &outcomes);
    image.identity.version += 1;
    let ms_per_row = elapsed.as_secs_f64() * 1000.0 / rows as f64;
    image.append_ledger(
        "image.save",
        format!(
            "version={} rows={rows} committed={c} quarantined={q} ms_per_row={ms_per_row:.3}",
            image.identity.version
        ),
    );
    if let Err(e) = image.save_atomic(Path::new(image_path)) {
        eprintln!("save {image_path}: {e}");
        std::process::exit(1);
    }
    for o in &outcomes {
        println!("{o:?}");
    }
    println!(
        "rows={rows} committed={c} quarantined={q} total_ms={} ms_per_row={ms_per_row:.3} image={image_path} v{}",
        elapsed.as_millis(),
        image.identity.version
    );
    if args.iter().any(|a| a == "--chunks") {
        let seeds: u64 = flag(args, "--seeds")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1)
            .max(1);
        let mut method = Vec::new();
        let mut chunk = Vec::new();
        for seed in 0..seeds {
            let cc = assimilate::compare_method_vs_chunks_seeded(&ds, max_nodes, seed);
            let chunk_acc = cc.best_chunk.map(|(_, _, acc)| acc).unwrap_or(0.0);
            println!(
                "seed {seed}: method_bytes={} method_held_out={:.3} best_chunk={:?} fit={} held={}",
                cc.method_bytes, cc.method_held_out, cc.best_chunk, cc.fit_rows, cc.held_rows
            );
            method.push(cc.method_held_out);
            chunk.push(chunk_acc);
        }
        if seeds > 1 {
            let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
            let spread = |v: &[f64]| {
                let m = mean(v);
                v.iter().map(|x| (x - m).abs()).fold(0.0f64, f64::max)
            };
            println!(
                "summary seeds={seeds}: method mean={:.3} spread={:.3}; chunk mean={:.3} spread={:.3}",
                mean(&method),
                spread(&method),
                mean(&chunk),
                spread(&chunk)
            );
        }
    }
}

pub(crate) fn ask(args: &[String]) {
    let image_path = flag(args, "--image").unwrap_or(".anax");
    let inputs: Vec<f64> = flag(args, "--inputs")
        .unwrap_or("")
        .split(',')
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            s.trim().parse().unwrap_or_else(|_| {
                eprintln!("bad input number: {s}");
                std::process::exit(2)
            })
        })
        .collect();
    let image = MindImage::load(Path::new(image_path)).unwrap_or_else(|e| {
        eprintln!("load {image_path}: {e}");
        std::process::exit(1)
    });
    match assimilate::answer_from_image(&image, &inputs) {
        Some(v) => println!("{v}"),
        None => {
            println!("no verified method answers arity {}", inputs.len());
            std::process::exit(1);
        }
    }
}

pub(crate) fn draw_cmd(args: &[String]) {
    let image_path = flag(args, "--image").unwrap_or(".anax");
    let out = flag(args, "--out").unwrap_or("drawing.svg");
    let image = MindImage::load(Path::new(image_path)).unwrap_or_else(|e| {
        eprintln!("load {image_path}: {e}");
        std::process::exit(1)
    });
    let drawn = anax_core::draw::methods(&image);
    let svg = anax_core::draw::render_svg(&drawn, 240, 140);
    if let Err(e) = std::fs::write(out, svg) {
        eprintln!("write {out}: {e}");
        std::process::exit(1);
    }
    println!("wrote {out} methods={}", drawn.len());
    for d in &drawn {
        println!("  {} = {}", d.name, d.expr.to_text());
    }
}

pub(crate) fn ablate(args: &[String]) {
    use anax_core::retrieval::{MethodSet, compare};
    let methods: usize = flag(args, "--methods")
        .and_then(|v| v.parse().ok())
        .unwrap_or(60);
    let nq: usize = flag(args, "--queries")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let repeats: usize = flag(args, "--repeats")
        .and_then(|v| v.parse().ok())
        .unwrap_or(20);
    let arities: usize = flag(args, "--arities")
        .and_then(|v| v.parse().ok())
        .unwrap_or(4);
    let set = MethodSet::synthetic_with_arities(methods, arities);
    let mut seed = 0x2545F4914F6CDD1Du64;
    let next = |s: &mut u64| {
        *s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *s
    };
    let mut queries = Vec::new();
    for _ in 0..nq {
        let arity = 1 + (next(&mut seed) >> 60) as usize % arities;
        let q: Vec<f64> = (0..arity)
            .map(|j| ((next(&mut seed) >> 40) % 1000) as f64 / 100.0 + j as f64)
            .collect();
        queries.push(q);
    }
    let c = compare(&set, &queries, repeats);
    println!(
        "protocol: synthetic method set, seed=0x2545F4914F6CDD1D, methods={methods}, arities={arities}, queries={nq}, repeats={repeats}, CPU only, interleaved A/B, medians"
    );
    println!(
        "methods={} queries={} agree={} method_bytes={} index_bytes={}",
        c.methods, c.queries, c.agree, c.method_bytes, c.index_bytes
    );
    println!(
        "flat:         evals={} median_ns={}",
        c.flat_evals, c.flat_median_ns
    );
    println!(
        "hierarchical: evals={} median_ns={}",
        c.hierarchical_evals, c.hierarchical_median_ns
    );
    println!(
        "arity_index:  evals={} median_ns={}",
        c.indexed_evals, c.indexed_median_ns
    );
    println!(
        "eval_ratio_flat_over_hier={:.3}",
        c.flat_evals as f64 / c.hierarchical_evals.max(1) as f64
    );
    println!(
        "time_ratio_flat_over_hier={:.3}",
        c.flat_median_ns as f64 / c.hierarchical_median_ns.max(1) as f64
    );
}

pub(crate) fn assimilate_text_cmd(args: &[String]) {
    let dataset = flag(args, "--dataset").unwrap_or_else(|| {
        eprintln!("--dataset required");
        std::process::exit(2)
    });
    let image_path = flag(args, "--image").unwrap_or(".anax");
    let max_ops: usize = flag(args, "--max-ops")
        .and_then(|v| v.parse().ok())
        .unwrap_or(3);
    let text = std::fs::read_to_string(dataset).unwrap_or_else(|e| {
        eprintln!("read {dataset}: {e}");
        std::process::exit(1)
    });
    let rows: Vec<(String, String)> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            l.split_once('\t')
                .map(|(a, b)| (a.to_string(), b.to_string()))
        })
        .collect();
    if rows.is_empty() {
        eprintln!("no tab-separated rows in {dataset}");
        std::process::exit(1);
    }
    let mut image = if Path::new(image_path).exists() {
        MindImage::load(Path::new(image_path)).unwrap_or_else(|e| {
            eprintln!("load {image_path}: {e}");
            std::process::exit(1)
        })
    } else {
        MindImage::new("compact-mosaic", 1)
    };
    let name = Path::new(dataset)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("text")
        .to_string();
    let (committed, pass, cause) =
        anax_core::text::assimilate_text_diagnosed(&mut image, &name, &rows, max_ops);
    image.identity.version += 1;
    image.append_ledger(
        "image.save",
        format!("version={} text_dataset={name}", image.identity.version),
    );
    if let Err(e) = image.save_atomic(Path::new(image_path)) {
        eprintln!("save: {e}");
        std::process::exit(1);
    }
    println!(
        "dataset={name} rows={} committed={committed} held_out_pass={pass:.2} cause={} image={image_path} v{}",
        rows.len(),
        cause.map(|c| c.name()).unwrap_or("-"),
        image.identity.version
    );
    if args.iter().any(|a| a == "--chunks") {
        let seeds: u64 = flag(args, "--seeds")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1)
            .max(1);
        let mut method = Vec::new();
        let mut chunk = Vec::new();
        for seed in 0..seeds {
            let c = anax_core::text::compare_text_method_vs_chunks_seeded(&rows, max_ops, seed);
            let chunk_acc = c.best_chunk.map(|(_, _, acc)| acc).unwrap_or(0.0);
            println!(
                "seed {seed}: method_bytes={} method_held_out={:.3} best_chunk={:?} fit={} held={}",
                c.method_bytes, c.method_held_out, c.best_chunk, c.fit_rows, c.held_rows
            );
            method.push(c.method_held_out);
            chunk.push(chunk_acc);
        }
        if seeds > 1 {
            let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
            let spread = |v: &[f64]| {
                let m = mean(v);
                v.iter().map(|x| (x - m).abs()).fold(0.0f64, f64::max)
            };
            println!(
                "summary seeds={seeds}: method mean={:.3} spread={:.3}; chunk mean={:.3} spread={:.3}",
                mean(&method),
                spread(&method),
                mean(&chunk),
                spread(&chunk)
            );
        }
    }
}

pub(crate) fn ablate_image_cmd(args: &[String]) {
    use anax_core::retrieval::{MethodSet, compare};

    let image_path = flag(args, "--image").unwrap_or(".anax");
    let nq: usize = flag(args, "--queries")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let repeats: usize = flag(args, "--repeats")
        .and_then(|v| v.parse().ok())
        .unwrap_or(20);
    let image = MindImage::load(Path::new(image_path)).unwrap_or_else(|e| {
        eprintln!("load {image_path}: {e}");
        std::process::exit(1)
    });
    let set = MethodSet::from_image(&image);
    if set.methods.is_empty() {
        eprintln!("no verified methods in {image_path}");
        std::process::exit(1);
    }
    let arities: Vec<usize> = set
        .methods
        .iter()
        .map(|(a, _)| *a)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut seed = 0x2545F4914F6CDD1Du64;
    let next = |s: &mut u64| {
        *s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *s
    };
    let queries: Vec<Vec<f64>> = (0..nq)
        .map(|i| {
            let arity = arities[i % arities.len()];
            (0..arity)
                .map(|_| ((next(&mut seed) >> 40) % 1000) as f64 / 100.0)
                .collect()
        })
        .collect();
    let c = compare(&set, &queries, repeats);
    println!(
        "protocol: real methods from {image_path}, arities={arities:?}, queries={nq}, repeats={repeats}, interleaved A/B, medians"
    );
    println!(
        "methods={} queries={} agree={}",
        c.methods, c.queries, c.agree
    );
    println!(
        "flat:         evals={} median_ns={}",
        c.flat_evals, c.flat_median_ns
    );
    println!(
        "hierarchical: evals={} median_ns={}",
        c.hierarchical_evals, c.hierarchical_median_ns
    );
    println!(
        "eval_ratio_flat_over_hier={:.3}",
        c.flat_evals as f64 / c.hierarchical_evals.max(1) as f64
    );
    println!(
        "time_ratio_flat_over_hier={:.3}",
        c.flat_median_ns as f64 / c.hierarchical_median_ns.max(1) as f64
    );
}

pub(crate) fn apply_text_cmd(args: &[String]) {
    use anax_core::image::FacetKind;
    use anax_core::text::TextMethod;

    let image_path = flag(args, "--image").unwrap_or(".anax");
    let input = flag(args, "--input").unwrap_or_else(|| {
        eprintln!("--input required");
        std::process::exit(2)
    });
    let image = MindImage::load(Path::new(image_path)).unwrap_or_else(|e| {
        eprintln!("load {image_path}: {e}");
        std::process::exit(1)
    });
    let method = image.compartments.get("methods/text").and_then(|facets| {
        facets
            .iter()
            .find(|f| f.verified && f.kind == FacetKind::Skill)
            .and_then(|f| TextMethod::parse(&f.content))
    });
    match method {
        Some(m) => println!("{}", m.apply(input)),
        None => {
            eprintln!("no verified text method in {image_path}");
            std::process::exit(1);
        }
    }
}

/// Learn from feedback rows: re-induce per arity, verify on held-out
/// feedback, commit the replacement and retire (never delete) the old method.
pub(crate) fn experience_cmd(args: &[String]) {
    use anax_core::experience::learn_from_feedback;

    let image_path = flag(args, "--image").unwrap_or(".anax");
    let feedback = flag(args, "--feedback").unwrap_or_else(|| {
        eprintln!("--feedback required (CSV: inputs...,output)");
        std::process::exit(2)
    });
    let max_nodes: usize = flag(args, "--max-nodes")
        .and_then(|v| v.parse().ok())
        .unwrap_or(5);
    let rows = parse_rows(feedback);
    if rows.is_empty() {
        eprintln!("no usable rows in {feedback}");
        std::process::exit(1);
    }
    let mut image = if Path::new(image_path).exists() {
        MindImage::load(Path::new(image_path)).unwrap_or_else(|e| {
            eprintln!("load {image_path}: {e}");
            std::process::exit(1)
        })
    } else {
        MindImage::new("compact-mosaic", 1)
    };
    let reports = learn_from_feedback(&mut image, &rows, max_nodes);
    image.identity.version += 1;
    image.append_ledger(
        "image.save",
        format!(
            "version={} feedback_rows={}",
            image.identity.version,
            rows.len()
        ),
    );
    if let Err(e) = image.save_atomic(Path::new(image_path)) {
        eprintln!("save {image_path}: {e}");
        std::process::exit(1);
    }
    for r in &reports {
        println!(
            "arity={} rows={} before={:.2} after={:.2} old={:?} new={:?}",
            r.arity, r.feedback_rows, r.before, r.after, r.old_method, r.new_method
        );
    }
    println!(
        "groups={} image={image_path} v{}",
        reports.len(),
        image.identity.version
    );
}

fn read_key(path: &std::path::Path) -> [u8; 32] {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("read {}: {e}", path.display());
        std::process::exit(1)
    });
    anax_core::image::hash_from_hex(&text).unwrap_or_else(|| {
        eprintln!("{} is not 64 hex characters", path.display());
        std::process::exit(1)
    })
}

/// The trusted key for this invocation: `--pubkey HEX|FILE`, else the config.
fn trusted_key(args: &[String]) -> Option<[u8; 32]> {
    use anax_core::image::hash_from_hex;
    if let Some(raw) = flag(args, "--pubkey") {
        let path = Path::new(raw);
        let parsed = if path.exists() {
            std::fs::read_to_string(path)
                .ok()
                .and_then(|t| hash_from_hex(&t))
        } else {
            hash_from_hex(raw)
        };
        return Some(parsed.unwrap_or_else(|| {
            eprintln!("--pubkey must be 64 hex characters or a file containing them");
            std::process::exit(2)
        }));
    }
    let config = crate::config::Config::load();
    if config.trusted_pubkey.trim().is_empty() {
        None
    } else {
        Some(hash_from_hex(&config.trusted_pubkey).unwrap_or_else(|| {
            eprintln!("config trusted_pubkey is not 64 hex characters");
            std::process::exit(2)
        }))
    }
}

/// Print the signature state. False when it is untrusted or invalid.
fn print_signature(image: &MindImage, trusted: Option<&[u8; 32]>) -> bool {
    use anax_core::image::{SignatureStatus, hex};
    match image.verify_signature(trusted) {
        SignatureStatus::Unsigned => {
            println!("signature: unsigned");
            true
        }
        SignatureStatus::Signed { public_key } => {
            println!(
                "signature: signed by {} (no trusted key configured)",
                hex(&public_key)
            );
            true
        }
        SignatureStatus::Trusted { public_key } => {
            println!("signature: TRUSTED {}", hex(&public_key));
            true
        }
        SignatureStatus::Untrusted {
            public_key,
            trusted,
        } => {
            println!(
                "signature: UNTRUSTED {} (trusted {})",
                hex(&public_key),
                hex(&trusted)
            );
            false
        }
        SignatureStatus::Invalid { public_key } => {
            println!("signature: INVALID ({})", hex(&public_key));
            false
        }
    }
}

/// Generate an Ed25519 key pair: `mind.key` (hex seed, mode 0600) and `mind.pub`.
pub(crate) fn keygen(out: Option<&std::path::Path>, force: bool) {
    use anax_core::image::{MindImage, hex};

    let dir = out
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| crate::config::config_dir().join("keys"));
    let key_path = dir.join("mind.key");
    let pub_path = dir.join("mind.pub");
    if key_path.exists() && !force {
        eprintln!("{} exists (use --force to replace it)", key_path.display());
        std::process::exit(1);
    }
    let mut seed = [0u8; 32];
    crate::platform::random_bytes(&mut seed).unwrap_or_else(|e| {
        eprintln!("no OS randomness available: {e}");
        std::process::exit(1)
    });
    let public = MindImage::verifying_key(&seed);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| {
        eprintln!("create {}: {e}", dir.display());
        std::process::exit(1)
    });
    std::fs::write(&key_path, format!("{}\n", hex(&seed))).unwrap_or_else(|e| {
        eprintln!("write {}: {e}", key_path.display());
        std::process::exit(1)
    });
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::write(&pub_path, format!("{}\n", hex(&public))).unwrap_or_else(|e| {
        eprintln!("write {}: {e}", pub_path.display());
        std::process::exit(1)
    });
    println!("secret {}", key_path.display());
    println!("public {} {}", pub_path.display(), hex(&public));
}

/// Sign an image in place. The key defaults to `<config>/keys/mind.key`.
pub(crate) fn sign_cmd(path: &str, key: Option<&std::path::Path>) {
    use anax_core::image::{MindImage, hex};

    let key_path = key
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| crate::config::config_dir().join("keys").join("mind.key"));
    let seed = read_key(&key_path);
    let mut image = MindImage::load(Path::new(path)).unwrap_or_else(|e| {
        eprintln!("load {path}: {e}");
        std::process::exit(1)
    });
    image.sign(&seed).unwrap_or_else(|e| {
        eprintln!("sign: {e}");
        std::process::exit(1)
    });
    image.save_atomic(Path::new(path)).unwrap_or_else(|e| {
        eprintln!("save {path}: {e}");
        std::process::exit(1)
    });
    println!(
        "signed {path} with {} ({})",
        hex(&MindImage::verifying_key(&seed)),
        key_path.display()
    );
}
