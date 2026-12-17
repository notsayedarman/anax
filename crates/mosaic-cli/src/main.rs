//! Compact Mosaic local CLI. M1: readiness report and VRAM budget check.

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
        _ => {
            eprintln!("usage: mosaic-cli doctor | budget [--required-mib N] [--reserve-mib N] | image init|show|verify PATH");
            std::process::exit(2);
        }
    }
}

fn read_trim(path: &str) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn os_name() -> String {
    read_trim("/etc/os-release")
        .and_then(|s| s.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|v| v.trim_matches('"').to_string())))
        .unwrap_or_else(|| "unknown".into())
}

fn cpu_name() -> String {
    read_trim("/proc/cpuinfo")
        .and_then(|s| s.lines().find_map(|l| l.strip_prefix("model name").map(|v| v.trim_start_matches([' ', ':', '\t']).to_string())))
        .unwrap_or_else(|| "unknown".into())
}

fn ram_gib() -> Option<f64> {
    read_trim("/proc/meminfo").and_then(|s| {
        s.lines().find_map(|l| l.strip_prefix("MemTotal:")).and_then(|v| v.split_whitespace().next()).and_then(|kib| kib.parse::<f64>().ok()).map(|kib| kib / 1024.0 / 1024.0)
    })
}

fn gpu() -> Option<(String, u32)> {
    let out = Command::new("nvidia-smi").args(["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"]).output().ok()?;
    let line = String::from_utf8_lossy(&out.stdout).lines().next()?.to_string();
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
        Some((name, mib)) if mib >= VramBudget::MIN_TARGET_MIB => println!("  gpu     {name} {mib} MiB  OK (contract minimum 2048 MiB)"),
        Some((name, mib)) => println!("  gpu     {name} {mib} MiB  MISSING: need at least {} MiB", VramBudget::MIN_TARGET_MIB),
        None => println!("  gpu     none  MISSING: nvidia-smi unavailable; CPU-only until a GPU is reported"),
    }
    let models = std::fs::read_dir("models")
        .map(|d| d.filter_map(|e| e.ok()).filter(|e| e.path().extension().is_some_and(|x| x == "gguf")).count())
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
        println!("  runner  {llama} missing  MISSING: build llama.cpp or configure an OpenAI-compatible endpoint");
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
    let b = VramBudget { total_mib: total, reserve_mib: reserve };
    println!("vram total {total} MiB, reserve {reserve} MiB, available {} MiB, required {required} MiB", b.available_mib());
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
            println!("wrote {} identity {} v{}", path.display(), img.identity.mind_id, img.identity.version);
        }
        Some("show") => {
            let img = match MindImage::load(path) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("load failed: {e}");
                    std::process::exit(1);
                }
            };
            println!("identity {} v{}", img.identity.mind_id, img.identity.version);
            println!("policy keep_old_images={}", img.policy.keep_old_images);
            for (name, facets) in &img.compartments {
                println!("compartment {name} facets={}", facets.len());
                for f in facets {
                    println!("  {:?} #{} {} verified={} content={:?}", f.kind, f.id, f.name, f.verified, f.content);
                }
            }
            println!("ledger records={}", img.ledger.len());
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
            if a.identity == b.identity && a.compartments == b.compartments && a.ledger == b.ledger {
                println!("PASS identity identical after reload: {} v{}", a.identity.mind_id, a.identity.version);
            } else {
                println!("FAIL identity or content differs after reload");
                std::process::exit(1);
            }
        }
        _ => {
            eprintln!("usage: image init|show|verify PATH");
            std::process::exit(2);
        }
    }
}
