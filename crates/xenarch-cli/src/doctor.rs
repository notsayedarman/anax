use xenarch_core::budget::VramBudget;
use std::process::Command;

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

/// Everything `doctor` reports, in a form other commands can reuse.
pub(crate) struct Readiness {
    pub os: String,
    pub cpu: String,
    pub ram_gib: Option<f64>,
    pub gpu: Option<(String, u32)>,
    pub models: usize,
    pub runner: bool,
}

pub(crate) fn readiness() -> Readiness {
    let models = std::fs::read_dir("models")
        .map(|d| {
            d.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x == "gguf"))
                .count()
        })
        .unwrap_or(0);
    Readiness {
        os: os_name(),
        cpu: cpu_name(),
        ram_gib: ram_gib(),
        gpu: gpu(),
        models,
        runner: std::path::Path::new("tools/llama.cpp/build/bin/llama-cli").exists(),
    }
}

pub(crate) fn doctor() {
    let r = readiness();
    println!("XenArchy readiness");
    println!("  os      {}", r.os);
    println!("  cpu     {}", r.cpu);
    match r.ram_gib {
        Some(gib) if gib >= 8.0 => println!("  ram     {gib:.1} GiB  OK (contract minimum 8 GiB)"),
        Some(gib) => println!("  ram     {gib:.1} GiB  MISSING: contract minimum is 8 GiB"),
        None => println!("  ram     unknown  MISSING: /proc/meminfo unreadable"),
    }
    match r.gpu {
        Some((ref name, mib)) if mib >= VramBudget::MIN_TARGET_MIB => {
            println!("  gpu     {name} {mib} MiB  OK (contract minimum 2048 MiB)")
        }
        Some((ref name, mib)) => println!(
            "  gpu     {name} {mib} MiB  MISSING: need at least {} MiB",
            VramBudget::MIN_TARGET_MIB
        ),
        None => println!(
            "  gpu     none  MISSING: nvidia-smi unavailable; CPU-only until a GPU is reported"
        ),
    }
    if r.models > 0 {
        println!("  models  {} GGUF in models/  OK", r.models);
    } else {
        println!("  models  none in models/  MISSING: place a GGUF there or set a model path");
    }
    let llama = "tools/llama.cpp/build/bin/llama-cli";
    if r.runner {
        println!("  runner  {llama}  OK");
    } else {
        println!(
            "  runner  {llama} missing  MISSING: build llama.cpp or configure an OpenAI-compatible endpoint"
        );
    }
}

pub(crate) fn budget(args: &[String]) {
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

