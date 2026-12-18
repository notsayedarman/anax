//! Compact Mosaic local CLI. M1: readiness report and VRAM budget check.

use mosaic_core::assimilate::{self, Example};
use mosaic_core::budget::VramBudget;
use mosaic_core::image::MindImage;
use std::path::Path;
use std::process::Command;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("doctor") => doctor(),
        Some("budget") => budget(&args[1..]),
        Some("image") => image(&args[1..]),
        Some("assimilate") => assimilate_cmd(&args[1..]),
        Some("assimilate-text") => assimilate_text_cmd(&args[1..]),
        Some("apply-text") => apply_text_cmd(&args[1..]),
        Some("ask") => ask(&args[1..]),
        Some("draw") => draw_cmd(&args[1..]),
        Some("ablate") => ablate(&args[1..]),
        Some("ablate-image") => ablate_image_cmd(&args[1..]),
        Some("sense") => sense_cmd(&args[1..]),
        Some("plan") => plan_cmd(&args[1..]),
        Some("gguf") => gguf_cmd(&args[1..]),
        Some("feed") => feed_cmd(&args[1..]),
        Some("progress") => progress_cmd(&args[1..]),
        Some("jepa") => jepa_cmd(&args[1..]),
        Some("env") => env_cmd(&args[1..]),
        Some("discover") => discover_cmd(&args[1..]),
        Some("methods") => methods_cmd(&args[1..]),
        Some("learn") => learn_cmd(&args[1..]),
        Some("learn-options") => learn_options_cmd(&args[1..]),
        Some("learn-multi") => learn_multi_cmd(&args[1..]),
        Some("measure") => measure_cmd(&args[1..]),
        _ => {
            eprintln!(
                "usage: mosaic-cli doctor | budget [--required-mib N] [--reserve-mib N] | image init|show|verify PATH | assimilate --dataset CSV --image PATH [--max-nodes N] | ask --image PATH --inputs 1,2 | draw --image PATH --out FILE.svg | ablate [--methods N] [--queries N] [--repeats N] | sense --kind text|vision|hearing|speech --input INPUT [--output FILE] | plan --task TEXT [--dry-run] [--confirm] [--n N] [--base DIR]"
            );
            std::process::exit(2);
        }
    }
}

fn read_trim(path: &str) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
}

fn os_name() -> String {
    read_trim("/etc/os-release")
        .and_then(|s| {
            s.lines().find_map(|l| {
                l.strip_prefix("PRETTY_NAME=")
                    .map(|v| v.trim_matches('"').to_string())
            })
        })
        .unwrap_or_else(|| "unknown".into())
}

fn cpu_name() -> String {
    read_trim("/proc/cpuinfo")
        .and_then(|s| {
            s.lines().find_map(|l| {
                l.strip_prefix("model name")
                    .map(|v| v.trim_start_matches([' ', ':', '\t']).to_string())
            })
        })
        .unwrap_or_else(|| "unknown".into())
}

fn ram_gib() -> Option<f64> {
    read_trim("/proc/meminfo").and_then(|s| {
        s.lines()
            .find_map(|l| l.strip_prefix("MemTotal:"))
            .and_then(|v| v.split_whitespace().next())
            .and_then(|kib| kib.parse::<f64>().ok())
            .map(|kib| kib / 1024.0 / 1024.0)
    })
}

fn gpu() -> Option<(String, u32)> {
    let out = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()?
        .to_string();
    let (name, mib) = line.rsplit_once(',')?;
    Some((name.trim().to_string(), mib.trim().parse().ok()?))
}

fn doctor() {
    println!("Compact Mosaic readiness");
    println!("  os      {}", os_name());
    println!("  cpu     {}", cpu_name());
    match ram_gib() {
        Some(gib) if gib >= 8.0 => println!("  ram     {gib:.1} GiB  OK (contract minimum 8 GiB)"),
        Some(gib) => println!("  ram     {gib:.1} GiB  MISSING: contract minimum is 8 GiB"),
        None => println!("  ram     unknown  MISSING: /proc/meminfo unreadable"),
    }
    match gpu() {
        Some((name, mib)) if mib >= VramBudget::MIN_TARGET_MIB => {
            println!("  gpu     {name} {mib} MiB  OK (contract minimum 2048 MiB)")
        }
        Some((name, mib)) => println!(
            "  gpu     {name} {mib} MiB  MISSING: need at least {} MiB",
            VramBudget::MIN_TARGET_MIB
        ),
        None => println!(
            "  gpu     none  MISSING: nvidia-smi unavailable; CPU-only until a GPU is reported"
        ),
    }
    let models = std::fs::read_dir("models")
        .map(|d| {
            d.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x == "gguf"))
                .count()
        })
        .unwrap_or(0);
    if models > 0 {
        println!("  models  {models} GGUF in models/  OK");
    } else {
        println!("  models  none in models/  MISSING: place a GGUF there or set a model path");
    }
    let llama = "tools/llama.cpp/build/bin/llama-cli";
    if std::path::Path::new(llama).exists() {
        println!("  runner  {llama}  OK");
    } else {
        println!(
            "  runner  {llama} missing  MISSING: build llama.cpp or configure an OpenAI-compatible endpoint"
        );
    }
}

fn budget(args: &[String]) {
    let mut required = 0u32;
    let mut reserve = VramBudget::DEFAULT_RESERVE_MIB;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--required-mib" => required = it.next().and_then(|v| v.parse().ok()).unwrap_or(0),
            "--reserve-mib" => reserve = it.next().and_then(|v| v.parse().ok()).unwrap_or(reserve),
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }
    let total = gpu().map(|(_, mib)| mib).unwrap_or(0);
    let b = VramBudget {
        total_mib: total,
        reserve_mib: reserve,
    };
    println!(
        "vram total {total} MiB, reserve {reserve} MiB, available {} MiB, required {required} MiB",
        b.available_mib()
    );
    match b.admit(required) {
        Ok(()) => println!("ADMIT"),
        Err(e) => {
            println!("REFUSE {e:?}");
            std::process::exit(1);
        }
    }
}

fn image(args: &[String]) {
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
            println!("policy keep_old_images={}", img.policy.keep_old_images);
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
            let b = MindImage::decode(&a.encode()).unwrap();
            let probes = mosaic_core::routing::default_probes();
            let ra = mosaic_core::routing::routing_fingerprint(&a, &probes);
            let rb = mosaic_core::routing::routing_fingerprint(&b, &probes);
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
        }
        _ => {
            eprintln!("usage: image init|show|verify PATH");
            std::process::exit(2);
        }
    }
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

/// CSV rows: comma-separated numbers, last column is the observed output.
fn parse_rows(path: &str) -> Vec<Example> {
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

fn assimilate_cmd(args: &[String]) {
    let dataset = flag(args, "--dataset").unwrap_or_else(|| {
        eprintln!("--dataset required");
        std::process::exit(2)
    });
    let image_path = flag(args, "--image").unwrap_or(".mosaic");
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
}

fn ask(args: &[String]) {
    let image_path = flag(args, "--image").unwrap_or(".mosaic");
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

fn draw_cmd(args: &[String]) {
    let image_path = flag(args, "--image").unwrap_or(".mosaic");
    let out = flag(args, "--out").unwrap_or("drawing.svg");
    let image = MindImage::load(Path::new(image_path)).unwrap_or_else(|e| {
        eprintln!("load {image_path}: {e}");
        std::process::exit(1)
    });
    let drawn = mosaic_core::draw::methods(&image);
    let svg = mosaic_core::draw::render_svg(&drawn, 240, 140);
    if let Err(e) = std::fs::write(out, svg) {
        eprintln!("write {out}: {e}");
        std::process::exit(1);
    }
    println!("wrote {out} methods={}", drawn.len());
    for d in &drawn {
        println!("  {} = {}", d.name, d.expr.to_text());
    }
}

fn ablate(args: &[String]) {
    use mosaic_core::retrieval::{MethodSet, compare};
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

fn sense_cmd(args: &[String]) {
    use mosaic_core::senses::{SenseKind, SensePool, SenseSpec};
    let kind = match flag(args, "--kind").unwrap_or("text") {
        "text" => SenseKind::Text,
        "vision" => SenseKind::Vision,
        "hearing" => SenseKind::Hearing,
        "speech" => SenseKind::Speech,
        other => {
            eprintln!("unknown sense kind: {other}");
            std::process::exit(2);
        }
    };
    let input = flag(args, "--input").unwrap_or_else(|| {
        eprintln!("--input required");
        std::process::exit(2)
    });
    let output = flag(args, "--output");
    let (runner, model, aux): (&str, &str, Vec<&str>) = match kind {
        SenseKind::Text => (
            "tools/llama.cpp/build/bin/llama-cli",
            "models/granite-4.0-h-1b-Q4_K_M.gguf",
            vec![],
        ),
        SenseKind::Vision => (
            "tools/llama.cpp/build/bin/llama-mtmd-cli",
            "models/SmolVLM-256M-Instruct-Q8_0.gguf",
            vec!["models/mmproj-SmolVLM-256M-Instruct-Q8_0.gguf"],
        ),
        SenseKind::Hearing => (
            "tools/whisper.cpp/build/bin/whisper-cli",
            "tools/whisper.cpp/models/ggml-base.bin",
            vec![],
        ),
        SenseKind::Speech => (
            "tools/llama.cpp/build/bin/llama-tts",
            "models/Kokoro-82M-F32.gguf",
            vec!["models/mmproj-Kokoro-82M-F16.gguf"],
        ),
    };
    let mut pool = SensePool::new();
    pool.configure(
        kind,
        SenseSpec {
            runner: runner.into(),
            model: model.into(),
            aux: aux.iter().map(Into::into).collect(),
        },
    );
    pool.engage(kind).unwrap_or_else(|e| {
        eprintln!("engage: {e:?}");
        std::process::exit(1)
    });
    let cmd = pool.command(kind, input, output).unwrap_or_else(|e| {
        eprintln!("command: {e:?}");
        std::process::exit(1)
    });
    println!("running: {}", cmd.join(" "));
    let status = Command::new(&cmd[0])
        .args(&cmd[1..])
        .status()
        .unwrap_or_else(|e| {
            eprintln!("spawn {}: {e}", cmd[0]);
            std::process::exit(1)
        });
    pool.release();
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }
}

fn sandbox_path(base: &Path, rel: &str) -> Result<std::path::PathBuf, String> {
    let rel = rel.trim();
    if rel.is_empty() || rel.starts_with('/') || rel.split('/').any(|p| p == "..") {
        return Err(format!("path outside sandbox: {rel}"));
    }
    Ok(base.join(rel))
}

fn plan_cmd(args: &[String]) {
    use mosaic_core::action::ActionClass;
    use mosaic_core::agent::{FnTool, ToolRegistry};
    use mosaic_core::planner;

    let task = flag(args, "--task").unwrap_or_else(|| {
        eprintln!("--task required");
        std::process::exit(2)
    });
    let base = flag(args, "--base").unwrap_or("/tmp/opencode/mosaic-agent");
    let n: usize = flag(args, "--n").and_then(|v| v.parse().ok()).unwrap_or(64);
    let dry = args.iter().any(|a| a == "--dry-run");
    let confirm = args.iter().any(|a| a == "--confirm");
    let base_path = Path::new(base);
    if let Err(e) = std::fs::create_dir_all(base_path) {
        eprintln!("create {base}: {e}");
        std::process::exit(1);
    }

    let mut reg = ToolRegistry::new();
    {
        let b = base_path.to_path_buf();
        reg.register(FnTool::new("read", ActionClass::Read, move |i: &str| {
            let p = sandbox_path(&b, i)?;
            std::fs::read_to_string(&p).map_err(|e| format!("read {}: {e}", p.display()))
        }));
    }
    {
        let b = base_path.to_path_buf();
        reg.register(FnTool::new(
            "note",
            ActionClass::Reversible,
            move |i: &str| {
                use std::io::Write;
                let p = sandbox_path(&b, "NOTES.txt")?;
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&p)
                    .map_err(|e| format!("open {}: {e}", p.display()))?;
                writeln!(f, "{i}").map_err(|e| e.to_string())?;
                Ok(format!("noted: {i}"))
            },
        ));
    }
    {
        let b = base_path.to_path_buf();
        reg.register(FnTool::new(
            "purge",
            ActionClass::Irreversible,
            move |i: &str| {
                let p = sandbox_path(&b, i)?;
                std::fs::remove_file(&p).map_err(|e| format!("purge {}: {e}", p.display()))?;
                Ok(format!("purged {}", p.display()))
            },
        ));
    }

    let prompt = planner::prompt_for(task, &reg);
    let grammar_path = base_path.join("plan.gbnf");
    if let Err(e) = std::fs::write(&grammar_path, planner::grammar_for(&reg)) {
        eprintln!("write grammar: {e}");
        std::process::exit(1);
    }
    let out = Command::new("tools/llama.cpp/build/bin/llama-cli")
        .args([
            "-m",
            "models/granite-4.0-h-1b-Q4_K_M.gguf",
            "-c",
            "4096",
            "-p",
            &prompt,
            "-n",
            &n.to_string(),
            "--temp",
            "0",
            "--no-warmup",
            "-t",
            "4",
            "--grammar-file",
        ])
        .arg(&grammar_path)
        .output()
        .unwrap_or_else(|e| {
            eprintln!("spawn llama-cli: {e}");
            std::process::exit(1)
        });
    let text =
        String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    let plan_text: String = text
        .lines()
        .filter(|l| {
            l.split_once('|')
                .map(|(t, _)| reg.class(t.trim()).is_some())
                .unwrap_or(false)
        })
        .collect::<Vec<_>>()
        .join("\n");
    println!("model plan:\n{plan_text}");
    match planner::parse_plan(&plan_text, &reg) {
        Ok(steps) => {
            let report = planner::execute(&reg, &steps, confirm, dry);
            for (s, r) in report.steps.iter().zip(report.results.iter()) {
                println!("{}|{} -> {:?}", s.tool, s.input, r);
            }
        }
        Err(e) => {
            eprintln!("plan rejected: {e:?}");
            std::process::exit(1);
        }
    }
}

fn gguf_cmd(args: &[String]) {
    use mosaic_core::gguf::{Gguf, MetaValue};
    let path = flag(args, "--path").unwrap_or_else(|| {
        eprintln!("--path required");
        std::process::exit(2)
    });
    let bytes = std::fs::read(path).unwrap_or_else(|e| {
        eprintln!("read {path}: {e}");
        std::process::exit(1)
    });
    let g = Gguf::parse(bytes).unwrap_or_else(|e| {
        eprintln!("parse {path}: {e:?}");
        std::process::exit(1)
    });
    println!(
        "gguf v{} tensors={} metadata={}",
        g.version,
        g.tensors.len(),
        g.metadata.len()
    );
    for (k, v) in &g.metadata {
        let s = match v {
            MetaValue::Str(s) => s.clone(),
            other => format!("{other:?}"),
        };
        println!("  {k} = {}", &s[..s.len().min(120)]);
    }
    for t in &g.tensors {
        println!("  tensor {} {:?} {}", t.name, t.dims, t.type_name());
    }
}

fn jepa_cmd(args: &[String]) {
    use mosaic_core::gguf::Gguf;
    use mosaic_core::jepa::JepaEncoder;
    let path = flag(args, "--path").unwrap_or("models/lejepa-vits16-pretrain-in1k-f16.gguf");
    let seed: f32 = flag(args, "--seed")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    let out = flag(args, "--out");
    let g = Gguf::parse(std::fs::read(path).unwrap_or_else(|e| {
        eprintln!("read {path}: {e}");
        std::process::exit(1)
    }))
    .unwrap_or_else(|e| {
        eprintln!("parse {path}: {e:?}");
        std::process::exit(1)
    });
    let enc = JepaEncoder::from_gguf(&g).unwrap_or_else(|e| {
        eprintln!("load encoder: {e:?}");
        std::process::exit(1)
    });
    // Deterministic pseudo-image: no decoder dependency yet, documented as such.
    let img: Vec<f32> = (0..3 * enc.cfg.img * enc.cfg.img)
        .map(|i| ((i as f32 * 0.001 + seed).sin()) * 0.5)
        .collect();
    let t0 = std::time::Instant::now();
    let embed = enc.forward(&img);
    let ms = t0.elapsed().as_millis();
    let norm = embed.iter().map(|v| v * v).sum::<f32>().sqrt();
    let json = format!(
        "{{\"seed\":{seed},\"ms\":{ms},\"norm\":{norm},\"embed\":[{}]}}",
        embed
            .iter()
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    match out {
        Some(p) => {
            if let Err(e) = std::fs::write(p, &json) {
                eprintln!("write {p}: {e}");
                std::process::exit(1);
            }
            println!(
                "wrote {p} len={} norm={norm} first={:?}",
                embed.len(),
                &embed[..4.min(embed.len())]
            );
        }
        None => println!("{json}"),
    }
}

fn env_cmd(args: &[String]) {
    use mosaic_env::{LearningProgress, MiniGrid, Rng};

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

fn discover_cmd(args: &[String]) {
    use mosaic_env::MiniGrid;
    use mosaic_env::world_model::{Discovery, StateMemory, state_key};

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
    if flag(args, "--model") == Some("nn") {
        discover_nn(
            env_id,
            episodes,
            max_steps,
            flag(args, "--k").and_then(|v| v.parse().ok()).unwrap_or(5),
        );
        return;
    }
    if flag(args, "--model") == Some("hybrid") {
        discover_hybrid(
            env_id,
            episodes,
            max_steps,
            flag(args, "--k").and_then(|v| v.parse().ok()).unwrap_or(5),
            flag(args, "--descriptor") == Some("region"),
        );
        return;
    }
    let mut env = MiniGrid::launch(env_id).unwrap_or_else(|e| {
        eprintln!("launch {env_id}: {e}");
        std::process::exit(1)
    });
    let mut disc = Discovery::new(0xC0FFEE);
    const ACTIONS: usize = 7;
    let mut recent: Vec<bool> = Vec::new();
    let mut windows: Vec<f32> = Vec::new();
    for ep in 0..episodes {
        let mut obs = env.reset(ep as u64).unwrap_or_else(|e| {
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

fn discover_nn(env_id: &str, episodes: usize, max_steps: usize, k: usize) {
    use mosaic_env::MiniGrid;
    use mosaic_env::world_model::{NnDiscovery, region_descriptor};

    let mut env = MiniGrid::launch(env_id).unwrap_or_else(|e| {
        eprintln!("launch {env_id}: {e}");
        std::process::exit(1)
    });
    let mut disc = NnDiscovery::new(0xC0FFEE, k);
    const ACTIONS: usize = 7;
    let region = false;
    for ep in 0..episodes {
        let mut obs = env.reset(ep as u64).unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        });
        for _ in 0..max_steps {
            let state = if region {
                region_descriptor(obs.direction, &obs.image, 7, 7, 3)
            } else {
                let mut s = vec![obs.direction];
                s.extend_from_slice(&obs.image);
                s
            };
            let a = disc.choose(&state, ACTIONS);
            let step = env.step(a).unwrap_or_else(|e| {
                eprintln!("step: {e}");
                std::process::exit(1)
            });
            let next = if region {
                region_descriptor(step.observation.direction, &step.observation.image, 7, 7, 3)
            } else {
                let mut s = vec![step.observation.direction];
                s.extend_from_slice(&step.observation.image);
                s
            };
            disc.observe(&state, a, &next, step.reward);
            obs = step.observation;
            if step.done {
                break;
            }
        }
    }
    env.close().ok();
    println!(
        "model=nn k={k} entries={} predicted={} accuracy={:?} coverage={:.3}",
        disc.model.len(),
        disc.predicted(),
        disc.accuracy(),
        disc.coverage()
    );
}

fn discover_hybrid(env_id: &str, episodes: usize, max_steps: usize, k: usize, region: bool) {
    use mosaic_env::MiniGrid;
    use mosaic_env::world_model::{HybridDiscovery, region_descriptor};

    let mut env = MiniGrid::launch(env_id).unwrap_or_else(|e| {
        eprintln!("launch {env_id}: {e}");
        std::process::exit(1)
    });
    let mut disc = HybridDiscovery::new(0xC0FFEE, k);
    const ACTIONS: usize = 7;
    for ep in 0..episodes {
        let mut obs = env.reset(ep as u64).unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        });
        for _ in 0..max_steps {
            let state = if region {
                region_descriptor(obs.direction, &obs.image, 7, 7, 3)
            } else {
                let mut s = vec![obs.direction];
                s.extend_from_slice(&obs.image);
                s
            };
            let a = disc.choose(&state, ACTIONS);
            let step = env.step(a).unwrap_or_else(|e| {
                eprintln!("step: {e}");
                std::process::exit(1)
            });
            let next = if region {
                region_descriptor(step.observation.direction, &step.observation.image, 7, 7, 3)
            } else {
                let mut s = vec![step.observation.direction];
                s.extend_from_slice(&step.observation.image);
                s
            };
            disc.observe(&state, a, &next, step.reward);
            obs = step.observation;
            if step.done {
                break;
            }
        }
    }
    env.close().ok();
    println!(
        "model=hybrid k={k} predicted={} accuracy={:?} exact_n={} exact_acc={:?} nn_n={} nn_acc={:?}",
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

fn methods_cmd(args: &[String]) {
    use mosaic_env::world_model::{MethodMemory, NnModel, WorldModel, desc_hash};
    use mosaic_env::{MiniGrid, Rng};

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
    let mut nn = NnModel::default();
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
    let weights = mosaic_env::world_model::position_weights(&nn);
    let mem = if structural {
        // Region descriptor: 1 direction byte + 9 cells of 3 bytes.
        let mut groups: Vec<Vec<usize>> = vec![vec![0usize]];
        for cell in 0..9 {
            groups.push(vec![1 + cell * 3, 2 + cell * 3, 3 + cell * 3]);
        }
        MethodMemory::induce_with_groups(&nn, min_support, 10_000, &groups)
    } else {
        MethodMemory::induce(&nn, min_support, 10_000)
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
        "nn(k=1): n={kn} acc={:?} coverage={:.3}",
        ratio(kc, kn),
        kn as f32 / steps as f32
    );
    println!(
        "nn_weighted(k=1): n={wn} acc={:?} coverage={:.3}",
        ratio(wc, wn),
        wn as f32 / steps as f32
    );
}

fn learn_cmd(args: &[String]) {
    use mosaic_env::qlearning::{LinearQ, QTable};
    use mosaic_env::world_model::desc_hash;
    use mosaic_env::{LearningProgress, MiniGrid, Rng};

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

    let mut env = MiniGrid::launch(env_id).unwrap_or_else(|e| {
        eprintln!("launch {env_id}: {e}");
        std::process::exit(1)
    });
    let mut q = QTable::new(alpha, gamma);
    let desc_mode = flag(args, "--descriptor").unwrap_or("region").to_string();
    let shaping: f32 = flag(args, "--shaping").and_then(|v| v.parse().ok()).unwrap_or(0.0);
    // Potential from the object-centric descriptor: negative weighted distance
    // to the nearest key, door and goal. Potential-based shaping keeps the
    // optimal policy (Ng et al. 1999) when phi depends on state only.
    let potential = move |state: &[u8]| -> f32 {
        if shaping == 0.0 || state.len() != 10 {
            return 0.0;
        }
        let dist = |i: usize| -> f32 {
            let (bx, by) = (state[i], state[i + 1]);
            if bx == 255 { 6.0 } else { (bx as f32 - 3.0).abs() + (by as f32 - 3.0).abs() }
        };
        -shaping * (dist(1) + dist(4) + dist(7))
    };
    const ACTIONS: usize = 7;
    let linear = args.iter().any(|a| a == "--linear");
    let features = |state: &[u8]| -> Vec<f32> {
        let mut f: Vec<f32> = state.iter().map(|b| *b as f32 / 255.0).collect();
        f.push(1.0);
        f
    };
    // The descriptor decides the feature count: 29 for the region view, 149 for full.
    let n_features = features(&describe(&desc_mode, 0, &[0u8; 7 * 7 * 3])).len();
    let mut lq = LinearQ::new(n_features, ACTIONS, alpha, gamma);
    let mut rng = Rng::new(0xBEEF);
    let curiosity: f32 = flag(args, "--curiosity")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0);
    let mut wm = mosaic_env::world_model::WorldModel::default();
    let mut progress = LearningProgress::new(25);
    let mut successes = 0usize;
    for ep in 0..episodes {
        let mut obs = env.reset(ep as u64).unwrap_or_else(|e| {
            eprintln!("reset: {e}");
            std::process::exit(1)
        });
        let mut ret = 0.0f32;
        for _ in 0..max_steps {
            let state = describe(&desc_mode, obs.direction, &obs.image);
            let s = desc_hash(&state);
            let feats = features(&state);
            let explore = (rng.next_u64() as f64) / (u64::MAX as f64) < epsilon;
            let a = if explore {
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
            let next =
                describe(&desc_mode, step.observation.direction, &step.observation.image);
            let next_hash = desc_hash(&next);
            let next_state = if step.done { None } else { Some(next_hash) };
            let phi = potential(&state);
            let phi_next = if step.done { 0.0 } else { potential(&next) };
            let shaped = step.reward + gamma * phi_next - phi;
            let bonus = if curiosity > 0.0 {
                curiosity * wm.uncertainty(s, a)
            } else {
                0.0
            };
            if linear {
                let next_feats = features(&next);
                lq.update(&feats, a, shaped + bonus, next_state.map(|_| next_feats.as_slice()), ACTIONS);
            } else {
                q.update(s, a, shaped + bonus, next_state, ACTIONS);
            }
            wm.observe(s, a, next_hash, step.reward);
            ret += step.reward;
            obs = step.observation;
            if step.done {
                if step.reward > 0.0 {
                    successes += 1;
                }
                break;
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
    println!(
        "episodes={episodes} q_entries={} successes={successes} success_rate={:.3}",
        q.len(),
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

fn describe(mode: &str, direction: u8, image: &[u8]) -> Vec<u8> {
    use mosaic_env::world_model::{object_descriptor, region_descriptor, slot_descriptor};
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

/// PIDs of `root` and all its descendants, read from /proc.
fn process_tree(root: u32) -> std::collections::BTreeSet<u32> {
    let mut parent_of: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
    if let Ok(entries) = std::fs::read_dir("/proc") {
        for e in entries.flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok())
            else {
                continue;
            };
            let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
                continue;
            };
            // comm can contain spaces and parentheses: parse after the last ')'.
            let Some((_, rest)) = stat.rsplit_once(')') else {
                continue;
            };
            if let Some(ppid) = rest.split_whitespace().nth(1).and_then(|v| v.parse().ok()) {
                parent_of.insert(pid, ppid);
            }
        }
    }
    let mut tree = std::collections::BTreeSet::from([root]);
    loop {
        let before = tree.len();
        for (pid, ppid) in &parent_of {
            if tree.contains(ppid) {
                tree.insert(*pid);
            }
        }
        if tree.len() == before {
            return tree;
        }
    }
}

/// Sum the MiB of compute-app rows whose pid is in `tree`.
fn vram_in_tree(compute_apps_csv: &str, tree: &std::collections::BTreeSet<u32>) -> u32 {
    let mut sum = 0;
    for line in compute_apps_csv.lines() {
        let Some((pid, mib)) = line.split_once(',') else {
            continue;
        };
        let Ok(pid) = pid.trim().parse::<u32>() else {
            continue;
        };
        if tree.contains(&pid) {
            sum += mib.trim().parse::<u32>().unwrap_or(0);
        }
    }
    sum
}

fn measure_cmd(args: &[String]) {
    use mosaic_core::metrics::{BenchRecord, SixClocks};
    use std::time::{Duration, Instant};

    let cmd_args: Vec<&String> = match args.iter().position(|a| a == "--") {
        Some(i) => args[i + 1..].iter().collect(),
        None => args.iter().collect(),
    };
    if cmd_args.is_empty() {
        eprintln!("usage: mosaic-cli measure -- COMMAND [ARGS...]");
        std::process::exit(2);
    }
    let mut child = Command::new(cmd_args[0])
        .args(&cmd_args[1..])
        .spawn()
        .unwrap_or_else(|e| {
            eprintln!("spawn {}: {e}", cmd_args[0]);
            std::process::exit(1)
        });
    let pid = child.id();
    let t0 = Instant::now();
    let mut max_rss_kib = 0u64;
    let mut max_vram_mib = 0u32;
    loop {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        // Attribute memory to this command's process tree, not the whole machine.
        let tree = process_tree(pid);
        let mut rss_kib = 0u64;
        for p in &tree {
            if let Ok(status) = std::fs::read_to_string(format!("/proc/{p}/status"))
                && let Some(rss) = status
                    .lines()
                    .find(|l| l.starts_with("VmRSS:"))
                    .and_then(|l| l.split_whitespace().nth(1))
                    .and_then(|v| v.parse::<u64>().ok())
            {
                rss_kib += rss;
            }
        }
        max_rss_kib = max_rss_kib.max(rss_kib);
        if let Ok(out) = Command::new("nvidia-smi")
            .args([
                "--query-compute-apps=pid,used_memory",
                "--format=csv,noheader,nounits",
            ])
            .output()
        {
            let used = vram_in_tree(&String::from_utf8_lossy(&out.stdout), &tree);
            max_vram_mib = max_vram_mib.max(used);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let status = child.wait().unwrap();
    let wall = t0.elapsed();
    let rec = BenchRecord {
        name: cmd_args
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        clocks: SixClocks {
            inference: wall,
            ..Default::default()
        },
        rss_kib: max_rss_kib,
        vram_mib: max_vram_mib,
    };
    println!("{}", rec.to_json());
    println!(
        "exit={} wall_ms={}",
        status.code().unwrap_or(-1),
        wall.as_millis()
    );
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }
}

fn assimilate_text_cmd(args: &[String]) {
    use mosaic_core::text::assimilate_text;

    let dataset = flag(args, "--dataset").unwrap_or_else(|| {
        eprintln!("--dataset required");
        std::process::exit(2)
    });
    let image_path = flag(args, "--image").unwrap_or(".mosaic");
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
    let (committed, pass) = assimilate_text(&mut image, &name, &rows, max_ops);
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
        "dataset={name} rows={} committed={committed} held_out_pass={pass:.2} image={image_path} v{}",
        rows.len(),
        image.identity.version
    );
}

fn learn_multi_cmd(args: &[String]) {
    use mosaic_env::controller::Controller;
    use mosaic_env::qlearning::QTable;
    use mosaic_env::world_model::{desc_hash, region_descriptor};
    use mosaic_env::{MiniGrid, Rng};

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
        agents.push((id.clone(), env, QTable::new(alpha, gamma), 0));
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

fn ablate_image_cmd(args: &[String]) {
    use mosaic_core::retrieval::{compare, MethodSet};

    let image_path = flag(args, "--image").unwrap_or(".mosaic");
    let nq: usize = flag(args, "--queries").and_then(|v| v.parse().ok()).unwrap_or(100);
    let repeats: usize = flag(args, "--repeats").and_then(|v| v.parse().ok()).unwrap_or(20);
    let image = MindImage::load(Path::new(image_path)).unwrap_or_else(|e| {
        eprintln!("load {image_path}: {e}");
        std::process::exit(1)
    });
    let set = MethodSet::from_image(&image);
    if set.methods.is_empty() {
        eprintln!("no verified methods in {image_path}");
        std::process::exit(1);
    }
    let arities: Vec<usize> = set.methods.iter().map(|(a, _)| *a).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    let mut seed = 0x2545F4914F6CDD1Du64;
    let next = |s: &mut u64| {
        *s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *s
    };
    let queries: Vec<Vec<f64>> = (0..nq)
        .map(|i| {
            let arity = arities[i % arities.len()];
            (0..arity).map(|_| ((next(&mut seed) >> 40) % 1000) as f64 / 100.0).collect()
        })
        .collect();
    let c = compare(&set, &queries, repeats);
    println!("protocol: real methods from {image_path}, arities={arities:?}, queries={nq}, repeats={repeats}, interleaved A/B, medians");
    println!("methods={} queries={} agree={}", c.methods, c.queries, c.agree);
    println!("flat:         evals={} median_ns={}", c.flat_evals, c.flat_median_ns);
    println!("hierarchical: evals={} median_ns={}", c.hierarchical_evals, c.hierarchical_median_ns);
    println!("eval_ratio_flat_over_hier={:.3}", c.flat_evals as f64 / c.hierarchical_evals.max(1) as f64);
    println!("time_ratio_flat_over_hier={:.3}", c.flat_median_ns as f64 / c.hierarchical_median_ns.max(1) as f64);
}

fn apply_text_cmd(args: &[String]) {
    use mosaic_core::image::FacetKind;
    use mosaic_core::text::TextMethod;

    let image_path = flag(args, "--image").unwrap_or(".mosaic");
    let input = flag(args, "--input").unwrap_or_else(|| {
        eprintln!("--input required");
        std::process::exit(2)
    });
    let image = MindImage::load(Path::new(image_path)).unwrap_or_else(|e| {
        eprintln!("load {image_path}: {e}");
        std::process::exit(1)
    });
    let method = image
        .compartments
        .get("methods/text")
        .and_then(|facets| {
            facets.iter().find(|f| f.verified && f.kind == FacetKind::Skill).and_then(|f| TextMethod::parse(&f.content))
        });
    match method {
        Some(m) => println!("{}", m.apply(input)),
        None => {
            eprintln!("no verified text method in {image_path}");
            std::process::exit(1);
        }
    }
}

fn learn_options_cmd(args: &[String]) {
    use mosaic_env::options::{bfs_first_step, parse_objects, GO_DOOR, GO_GOAL, GO_KEY, OPTIONS};
    use mosaic_env::qlearning::QTable;
    use mosaic_env::world_model::{desc_hash, object_descriptor};
    use mosaic_env::{LearningProgress, MiniGrid, Rng};

    let env_id = flag(args, "--env-id").unwrap_or("MiniGrid-DoorKey-5x5-v0");
    let episodes: usize = flag(args, "--episodes").and_then(|v| v.parse().ok()).unwrap_or(300);
    let epsilon: f64 = flag(args, "--epsilon").and_then(|v| v.parse().ok()).unwrap_or(0.2);
    let gamma: f32 = 0.95;
    let max_option_steps = 20usize;
    let trace = args.iter().any(|a| a == "--trace");
    // Navigate around walls and closed doors using the view.
    let nav = |image: &[u8], dir: u8, target: Option<(i32, i32)>| -> u8 {
        let step = target.and_then(|t| bfs_first_step(image, 7, 7, 3, (3 + t.0, 3 + t.1)));
        if trace {
            eprintln!("nav target={target:?} step={step:?}");
        }
        let _ = dir;
        match step {
            Some((dx, dy)) => mosaic_env::options::primitive_egocentric(dx, dy),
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
                let row: String = (0..7).map(|x| format!("{:2} ", obs.image[(y * 7 + x) * 3])).collect();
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
                let tied: Vec<u8> = (0..OPTIONS as u8).filter(|a| (q.value(s, *a) - bestv).abs() < 1e-6).collect();
                tied[rng.below(tied.len())]
            };
            let mut disc_return = 0.0f32;
            let mut discount = 1.0f32;
            let mut done = false;
            for _ in 0..max_option_steps {
                let view = parse_objects(&object_descriptor(obs.direction, &obs.image, 7, 7, 3)).unwrap();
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
                let view2 = parse_objects(&object_descriptor(obs.direction, &obs.image, 7, 7, 3)).unwrap();
                let terminated = match o {
                    GO_KEY => view2.key.is_none(), // end only when picked up (or lost)
                    GO_DOOR => view2.door.map(|(x, y)| x.abs() + y.abs() <= 1 && view2.door_state == 0).unwrap_or(true),
                    GO_GOAL => view2.goal.map(|(x, y)| x.abs() + y.abs() <= 1).unwrap_or(true),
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
    println!("episodes={episodes} q_entries={} successes={successes} success_rate={:.3}", q.len(), successes as f32 / episodes as f32);
    println!("success_windows(50)={:?}", progress.windows());
}

fn now_epoch() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A save rewrites the whole image, so a long feed saves every this many
/// batches instead of every batch; a crash loses at most this many batches,
/// and re-feeding recovers them (duplicates are refused on adoption).
const FEED_SAVE_EVERY: usize = 20;

fn should_save(batch_done: usize, batches: usize) -> bool {
    batch_done % FEED_SAVE_EVERY == 0 || batch_done == batches
}

/// Write a small file atomically: temp file next to it, then rename.
fn write_atomic(path: &str, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = format!("{path}.tmp.{}", std::process::id());
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

fn feed_cmd(args: &[String]) {
    use mosaic_core::text::assimilate_text;
    use std::time::Instant;

    let dataset = flag(args, "--dataset").unwrap_or_else(|| {
        eprintln!("--dataset required (TSV: input<TAB>output)");
        std::process::exit(2)
    });
    let image_path = flag(args, "--image").unwrap_or(".mosaic");
    let state_path = flag(args, "--state").unwrap_or("reports/feed-progress.json");
    let batch: usize = flag(args, "--batch").and_then(|v| v.parse().ok()).unwrap_or(25);
    let limit: usize = flag(args, "--limit").and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);
    let max_ops: usize = flag(args, "--max-ops").and_then(|v| v.parse().ok()).unwrap_or(3);
    let use_llm = args.iter().any(|a| a == "--llm");
    let base_url: Option<String> = flag(args, "--base-url").map(|v| v.to_string());
    let model: String = flag(args, "--model").unwrap_or("nvidia/nemotron-3.5-lightning-30b-a3b").to_string();
    let minutes: f64 = flag(args, "--minutes").and_then(|v| v.parse().ok()).unwrap_or(f64::MAX);
    let max_nodes: usize = flag(args, "--max-nodes").and_then(|v| v.parse().ok()).unwrap_or(5);
    let min_held_out: f64 = flag(args, "--min-held-out").and_then(|v| v.parse().ok()).unwrap_or(0.9);

    let text = std::fs::read_to_string(dataset).unwrap_or_else(|e| {
        eprintln!("read {dataset}: {e}");
        std::process::exit(1)
    });
    // CSV rows are numeric (last column is the output); TSV rows are text pairs.
    let is_numeric = dataset.ends_with(".csv");
    let rows: Vec<String> = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .take(limit)
        .map(|l| l.to_string())
        .collect();
    let total = rows.len();
    if total == 0 {
        eprintln!("no rows in {dataset}");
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

    let started = Instant::now();
    let mut committed = 0usize;
    let mut quarantined = 0usize;
    let mut rows_done = 0usize;
    let mut unsaved = 0usize;
    let batches = rows.chunks(batch).len();
    for (i, chunk) in rows.chunks(batch).enumerate() {
        if started.elapsed().as_secs_f64() > minutes * 60.0 {
            println!("time budget reached after {} batches", i);
            break;
        }
        rows_done += chunk.len();
        let name = format!("feed/batch{i}");
        let (c, pass) = if use_llm {
            llm_propose_method(&mut image, &name, chunk, base_url.as_deref(), &model)
        } else if is_numeric {
            use mosaic_core::assimilate::{self, Example, Outcome};
            let raw: Vec<Example> = chunk
                .iter()
                .filter_map(|l| {
                    let vals: Option<Vec<f64>> = l.split(',').map(|v| v.trim().parse().ok()).collect();
                    let vals = vals?;
                    (vals.len() >= 2).then(|| Example { inputs: vals[..vals.len() - 1].to_vec(), output: *vals.last().unwrap() })
                })
                .collect();
            let ds = assimilate::clean(&name, raw);
            let outcomes = assimilate::assimilate_with(&ds, max_nodes, min_held_out);
            let committed_here = outcomes.iter().any(|o| matches!(o, Outcome::Committed(_)));
            let pass = outcomes
                .iter()
                .filter_map(|o| match o { Outcome::Committed(m) => Some(m.held_out_pass), _ => None })
                .fold(0.0f64, f64::max);
            let _ = assimilate::adopt(&mut image, &name, &outcomes);
            (committed_here, pass)
        } else {
            assimilate_text(&mut image, &name, &chunk.iter().filter_map(|l| l.split_once('\t').map(|(a, b)| (a.to_string(), b.to_string()))).collect::<Vec<_>>(), max_ops)
        };
        if c { committed += 1 } else { quarantined += 1 }
        let done = rows_done;
        let elapsed = started.elapsed().as_secs_f64();
        let rows_per_s = done as f64 / elapsed.max(1e-9);
        let eta = (total - done) as f64 / rows_per_s.max(1e-9);
        let state = format!(
            r#"{{"done":{done},"total":{total},"batch":{},"batches":{batches},"committed":{committed},"quarantined":{quarantined},"last_pass":{pass:.2},"rows_per_s":{rows_per_s:.3},"eta_s":{eta:.1},"elapsed_s":{elapsed:.3},"updated_epoch":{}}}"#,
            i + 1,
            now_epoch()
        );
        if let Err(e) = write_atomic(state_path, state.as_bytes()) {
            eprintln!("write {state_path}: {e}");
            std::process::exit(1)
        }
        image.identity.version += 1;
        image.append_ledger("feed.batch", format!("batch={} rows={} committed={c}", i + 1, chunk.len()));
        unsaved += 1;
        if should_save(i + 1, batches) {
            if let Err(e) = image.save_atomic(Path::new(image_path)) {
                eprintln!("save {image_path}: {e}");
                std::process::exit(1)
            }
            unsaved = 0;
        }
    }
    // Flush when the time budget stopped the loop between two periodic saves.
    if unsaved > 0 {
        if let Err(e) = image.save_atomic(Path::new(image_path)) {
            eprintln!("save {image_path}: {e}");
            std::process::exit(1)
        }
    }
    println!(
        "fed {rows_done}/{total} rows in {:.1}s: {committed} batches with a commit, {quarantined} quarantined",
        started.elapsed().as_secs_f64()
    );
}

const PROGRESS_HTML: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Compact Mosaic feed</title>
<style>
body{font-family:monospace;background:#111;color:#eee;margin:2rem;max-width:52rem}
.bar{height:1.6rem;background:#333;border-radius:.3rem;overflow:hidden;margin:.6rem 0}
.fill{height:100%;width:0;background:#4c9;transition:width .4s}
table{border-collapse:collapse;margin-top:1rem}td{padding:.15rem .8rem .15rem 0}
.k{color:#8ad}.bad{color:#e77}
</style></head><body>
<h2>Compact Mosaic - dataset feeding</h2>
<div class="bar"><div class="fill" id="fill"></div></div>
<table>
<tr><td class="k">rows</td><td id="rows">-</td></tr>
<tr><td class="k">batches</td><td id="batches">-</td></tr>
<tr><td class="k">methods committed</td><td id="committed">-</td></tr>
<tr><td class="k">quarantined batches</td><td class="bad" id="quarantined">-</td></tr>
<tr><td class="k">last held-out pass</td><td id="lastpass">-</td></tr>
<tr><td class="k">speed</td><td id="speed">-</td></tr>
<tr><td class="k">elapsed</td><td id="elapsed">-</td></tr>
<tr><td class="k">ETA</td><td id="eta">-</td></tr>
<tr><td class="k">updated</td><td id="updated">-</td></tr>
</table>
<h3>latest benchmark</h3>
<table>
<tr><td class="k">benchmark</td><td id="b_name">-</td></tr>
<tr><td class="k">items</td><td id="b_items">-</td></tr>
<tr><td class="k">accuracy so far</td><td id="b_acc">-</td></tr>
<tr><td class="k">mean latency</td><td id="b_lat">-</td></tr>
<tr><td class="k">ETA</td><td id="b_eta">-</td></tr>
<tr><td class="k">last item</td><td id="b_last">-</td></tr>
</table>
<script>
async function tick(){
  try{
    const s = await (await fetch('/state',{cache:'no-store'})).json();
    const pct = s.total ? 100*s.done/s.total : 0;
    document.getElementById('fill').style.width = pct.toFixed(1)+'%';
    document.getElementById('rows').textContent = s.done+' / '+s.total+' ('+pct.toFixed(1)+'%)';
    document.getElementById('batches').textContent = s.batch+' / '+s.batches;
    document.getElementById('committed').textContent = s.committed;
    document.getElementById('quarantined').textContent = s.quarantined;
    document.getElementById('lastpass').textContent = s.last_pass;
    document.getElementById('speed').textContent = s.rows_per_s+' rows/s';
    document.getElementById('elapsed').textContent = s.elapsed_s+' s';
    document.getElementById('eta').textContent = s.eta_s+' s';
    document.getElementById('updated').textContent = new Date(s.updated_epoch*1000).toLocaleTimeString();
  }catch(e){ document.getElementById('updated').textContent = 'waiting for feed...'; }
  try{
    const b = await (await fetch('/bench',{cache:'no-store'})).json();
    if(b.benchmark){
      document.getElementById('b_name').textContent = b.benchmark;
      document.getElementById('b_items').textContent = b.done + (b.total ? ' / '+b.total : '');
      document.getElementById('b_acc').textContent = b.accuracy + ' (' + b.correct + ' correct)';
      document.getElementById('b_lat').textContent = b.mean_s + ' s/item';
      document.getElementById('b_eta').textContent = b.eta_s === null ? '?' : b.eta_s + ' s';
      document.getElementById('b_last').textContent = 'gold '+b.last_gold+' / pred '+b.last_pred;
    }
  }catch(e){}
  setTimeout(tick, 1000);
}
tick();
</script></body></html>"#;

/// Live stats of the newest benchmark run found under reports/.
fn latest_bench(reports: &std::path::Path) -> String {
    let mut newest: Option<(std::time::SystemTime, std::path::PathBuf)> = None;
    if let Ok(entries) = std::fs::read_dir(reports) {
        for e in entries.flatten() {
            let p = e.path();
            let rows = p.join("rows.jsonl");
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.starts_with("eval-") || !rows.exists() {
                continue;
            }
            if let Ok(md) = std::fs::metadata(&rows).and_then(|m| m.modified()) {
                if newest.as_ref().map(|(t, _)| md > *t).unwrap_or(true) {
                    newest = Some((md, p));
                }
            }
        }
    }
    let Some((_, dir)) = newest else { return "{}".into() };
    let name = dir.file_name().unwrap().to_string_lossy().to_string();
    let bench = name.trim_start_matches("eval-").split('-').next().unwrap_or("bench").to_string();
    let text = std::fs::read_to_string(dir.join("rows.jsonl")).unwrap_or_default();
    let (mut done, mut correct, mut ms) = (0u64, 0u64, 0u64);
    let mut last = String::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        done += 1;
        if line.contains("\"correct\": true") {
            correct += 1;
        }
        if let Some(i) = line.find("\"elapsed_ms\": ") {
            let v: String = line[i + 14..].chars().take_while(|c| c.is_ascii_digit()).collect();
            ms += v.parse::<u64>().unwrap_or(0);
        }
        last = line.to_string();
    }
    let acc = if done > 0 { correct as f64 / done as f64 } else { 0.0 };
    let mean = if done > 0 { ms as f64 / done as f64 / 1000.0 } else { 0.0 };
    let total: Option<u64> = std::fs::read_to_string(dir.join("summary.json")).ok().and_then(|t| {
        let i = t.find("\"n\": ")?;
        t[i + 5..].chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().ok()
    });
    let eta = total.map(|t| ((t.saturating_sub(done)) as f64 * mean) as u64);
    let field = |key: &str| -> String {
        let pat = format!("\"{key}\": ");
        match last.find(&pat) {
            Some(i) => last[i + pat.len()..].split([',', '}']).next().unwrap_or("").trim().trim_matches('"').to_string(),
            None => String::new(),
        }
    };
    format!(
        "{{\"benchmark\":\"{bench}\",\"done\":{done},\"total\":{},\"correct\":{correct},\"accuracy\":{acc:.3},\"mean_s\":{mean:.1},\"eta_s\":{},\"last_gold\":\"{}\",\"last_pred\":\"{}\"}}",
        total.map(|t| t.to_string()).unwrap_or("null".into()),
        eta.map(|e| e.to_string()).unwrap_or("null".into()),
        field("gold"),
        field("pred")
    )
}

fn progress_cmd(args: &[String]) {
    use std::io::{Read, Write};
    let port: u16 = flag(args, "--port").and_then(|v| v.parse().ok()).unwrap_or(8643);
    let state = flag(args, "--state").unwrap_or("reports/feed-progress.json").to_string();
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|e| {
        eprintln!("bind 127.0.0.1:{port}: {e}");
        std::process::exit(1)
    });
    println!("feed progress: http://127.0.0.1:{port}/");
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        // Requests are tiny and local: handle them inline, no thread per connection.
        let mut buf = [0u8; 2048];
        let n = stream.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]);
        let path = req.split_whitespace().nth(1).unwrap_or("/");
        let (ctype, body) = match path {
            "/state" => ("application/json", std::fs::read_to_string(&state).unwrap_or_else(|_| "{}".into())),
            "/bench" => ("application/json", latest_bench(std::path::Path::new("reports"))),
            _ => ("text/html; charset=utf-8", PROGRESS_HTML.to_string()),
        };
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(resp.as_bytes());
    }
}

fn json_escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

/// Extract a JSON string field without a dependency. Handles escapes.
fn json_extract_string(body: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":\"");
    let mut pos = body.find(&pat)? + pat.len();
    let bytes = body.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    while pos < bytes.len() {
        match bytes[pos] {
            b'"' => return Some(String::from_utf8_lossy(&out).to_string()),
            b'\\' => {
                pos += 1;
                match bytes.get(pos)? {
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => out.push(b'\r'),
                    b'"' => out.push(b'"'),
                    b'\\' => out.push(b'\\'),
                    b'u' => {
                        let hex = body.get(pos + 1..pos + 5)?;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        let c = char::from_u32(code)?;
                        let mut buf = [0u8; 4];
                        out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                        pos += 4;
                    }
                    other => out.push(*other),
                }
            }
            b => out.push(b),
        }
        pos += 1;
    }
    None
}

/// Curl config line for the bearer header. Escaped so the key survives quotes
/// and backslashes in curl's double-quoted config syntax.
fn curl_config_header(key: &str) -> String {
    let escaped = key.replace('\\', "\\\\").replace('"', "\\\"");
    format!("header = \"Authorization: Bearer {escaped}\"\n")
}

/// One chat completion against an OpenAI-compatible endpoint. The key comes
/// from the environment (MOSAIC_API_KEY) and is never written to disk.
fn llm_complete(base_url: &str, model: &str, prompt: &str) -> Option<String> {
    use std::io::Write;

    let key = std::env::var("MOSAIC_API_KEY").ok()?;
    let body = format!(
        "{{\"model\":\"{}\",\"messages\":[{{\"role\":\"user\",\"content\":\"{}\"}}],\"temperature\":0,\"max_tokens\":512}}",
        json_escape(model),
        json_escape(prompt)
    );
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    // The key goes through curl's stdin config, never argv: argv is world-readable.
    let mut child = Command::new("curl")
        .args(["-s", "-m", "120", &url, "-H", "Content-Type: application/json", "-d", &body, "--config", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    {
        let mut stdin = child.stdin.take()?;
        let _ = stdin.write_all(curl_config_header(&key).as_bytes());
    }
    let out = child.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    json_extract_string(&text, "content")
        .filter(|c| !c.trim().is_empty())
        .or_else(|| json_extract_string(&text, "reasoning_content"))
}

/// Ask the generator to read a batch of numeric rows and write one method,
/// then verify it: the model proposes, the checker disposes.
fn llm_propose_method(image: &mut MindImage, name: &str, chunk: &[String], base_url: Option<&str>, model: &str) -> (bool, f64) {
    use mosaic_core::assimilate::Expr;

    let rows: Vec<(Vec<f64>, f64)> = chunk
        .iter()
        .filter_map(|l| {
            let vals: Option<Vec<f64>> = l.split(',').map(|v| v.trim().parse().ok()).collect();
            let vals = vals?;
            (vals.len() >= 2).then(|| (vals[..vals.len() - 1].to_vec(), *vals.last().unwrap()))
        })
        .collect();
    if rows.len() < 2 {
        return (false, 0.0);
    }
    let shown: String = rows.iter().take(8).map(|(i, o)| format!("{i:?} -> {o}\n")).collect();
    let prompt = format!(
        "Examples (input list -> output):\n{shown}\nWrite one arithmetic expression that maps every input list to its output. Use variables v0, v1, ... and constants like c2, with operators add, sub, mul, div. Reply with only the expression, for example: (add v0 v1)\n"
    );
    let text = match base_url {
        Some(url) => match llm_complete(url, model, &prompt) {
            Some(t) => t,
            None => {
                image.append_ledger("feed.llm_reject", format!("dataset={name} reason=endpoint failure"));
                return (false, 0.0);
            }
        },
        None => {
            let out = Command::new("tools/llama.cpp/build/bin/llama-cli")
                .args(["-m", "models/granite-4.0-h-1b-Q4_K_M.gguf", "-c", "4096", "-p", &prompt, "-n", "48", "--temp", "0", "--no-warmup", "-t", "4"])
                .output()
                .unwrap_or_else(|e| {
                    eprintln!("spawn llama-cli: {e}");
                    std::process::exit(1)
                });
            String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr)
        }
    };
    // Find the last parseable expression in the output.
    let candidate = text
        .lines()
        .rev()
        .filter_map(|l| {
            let t = l.trim();
            let start = t.find('(')?;
            let end = t.rfind(')')?;
            Expr::parse(&t[start..=end]).ok()
        })
        .next();
    let Some(expr) = candidate else {
        image.append_ledger("feed.llm_reject", format!("dataset={name} reason=no parseable expression"));
        return (false, 0.0);
    };
    let pass = rows.iter().filter(|(i, o)| matches!(expr.eval(i), Some(v) if (v - o).abs() < 1e-9)).count() as f64 / rows.len() as f64;
    if pass >= 0.9 {
        let duplicate = image
            .compartments
            .get("methods/arity2")
            .map(|fs| fs.iter().any(|f| f.verified && f.content == expr.to_text()))
            .unwrap_or(false);
        if duplicate {
            image.append_ledger("feed.llm_duplicate", format!("dataset={name} pass={pass:.2} method={}", expr.to_text()));
            return (true, pass);
        }
        let id = image.ledger.len() as u64 + 1;
        image.add_facet(
            "methods/arity2".to_string(),
            mosaic_core::image::Facet {
                id,
                kind: mosaic_core::image::FacetKind::Procedure,
                name: format!("{name}/llm{id}"),
                content: expr.to_text(),
                verified: true,
            },
        );
        image.append_ledger("feed.llm_commit", format!("dataset={name} pass={pass:.2} method={}", expr.to_text()));
        (true, pass)
    } else {
        image.append_ledger("feed.llm_quarantine", format!("dataset={name} pass={pass:.2} method={}", expr.to_text()));
        (false, pass)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn write_atomic_replaces_the_file_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("mosaic-cli-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        std::fs::write(&path, b"old").unwrap();
        write_atomic(path.to_str().unwrap(), b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            1,
            "no temp file left"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn vram_counts_only_processes_in_the_tree() {
        let apps = "100, 512\n200, 300\n300, 128\n";
        let tree = BTreeSet::from([100u32, 300u32]);
        assert_eq!(vram_in_tree(apps, &tree), 640);
        assert_eq!(vram_in_tree("", &tree), 0);
        assert_eq!(
            vram_in_tree("bad line\n42, 10\n", &BTreeSet::from([42u32])),
            10
        );
    }

    #[test]
    fn curl_config_header_escapes_the_key() {
        assert_eq!(
            curl_config_header("k\"1\\2"),
            "header = \"Authorization: Bearer k\\\"1\\\\2\"\n"
        );
    }

    #[test]
    fn feed_saves_periodically_and_at_the_end() {
        assert!(!should_save(1, 100));
        assert!(should_save(FEED_SAVE_EVERY, 100));
        assert!(should_save(100, 100), "the last batch always saves");
        assert!(should_save(1, 1));
    }
}
