use crate::flag;
use std::process::Command;

/// Cut to at most `max_chars` characters, never inside a UTF-8 sequence.
fn clip(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

pub(crate) fn gguf_cmd(args: &[String]) {
    use xenarch_core::gguf::{Gguf, MetaValue};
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
        println!("  {k} = {}", clip(&s, 120));
    }
    for t in &g.tensors {
        println!("  tensor {} {:?} {}", t.name, t.dims, t.type_name());
    }
}

pub(crate) fn jepa_cmd(args: &[String]) {
    use xenarch_core::gguf::Gguf;
    use xenarch_core::jepa::JepaEncoder;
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

pub(crate) fn measure_cmd(args: &[String]) {
    use xenarch_core::metrics::{BenchRecord, SixClocks};
    use std::time::{Duration, Instant};

    let cmd_args: Vec<&String> = match args.iter().position(|a| a == "--") {
        Some(i) => args[i + 1..].iter().collect(),
        None => args.iter().collect(),
    };
    if cmd_args.is_empty() {
        eprintln!("usage: xenarch measure -- COMMAND [ARGS...]");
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

/// List GGUF models in a directory as a table or JSON.
pub(crate) fn list_models(dir: &std::path::Path, json: bool) {
    use xenarch_core::json::Json;
    let mut rows: Vec<(String, u64)> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x == "gguf"))
                .filter_map(|e| {
                    let path = e.path();
                    let name = path.file_name()?.to_str()?.to_string();
                    let size = std::fs::metadata(&path).ok()?.len();
                    Some((name, size))
                })
                .collect()
        })
        .unwrap_or_default();
    rows.sort();
    if json {
        let models: Vec<Json> = rows
            .iter()
            .map(|(name, bytes)| {
                Json::Obj(
                    [
                        ("name".to_string(), Json::Str(name.clone())),
                        ("bytes".to_string(), Json::Num(*bytes as f64)),
                    ]
                    .into_iter()
                    .collect(),
                )
            })
            .collect();
        let body = Json::Obj(
            [
                ("dir".to_string(), Json::Str(dir.display().to_string())),
                ("models".to_string(), Json::Arr(models)),
            ]
            .into_iter()
            .collect(),
        );
        println!("{body}");
        return;
    }
    if rows.is_empty() {
        println!("no GGUF models in {}", dir.display());
        return;
    }
    let mut table = comfy_table::Table::new();
    table.set_header(vec!["model", "MiB"]);
    for (name, bytes) in rows {
        table.add_row(vec![
            name,
            format!("{:.1}", bytes as f64 / (1024.0 * 1024.0)),
        ]);
    }
    println!("{table}");
}

/// Parse a GGUF file and print (or emit as JSON) its metadata and tensor table.
pub(crate) fn inspect(path: &str, json: bool) {
    use xenarch_core::gguf::MetaValue;
    use xenarch_core::json::Json;
    let g = load_gguf(path);
    let meta_value = |v: &MetaValue| match v {
        MetaValue::Str(s) => Json::Str(s.clone()),
        other => Json::Str(format!("{other:?}")),
    };
    if json {
        let metadata = Json::Obj(
            g.metadata
                .iter()
                .map(|(k, v)| (k.clone(), meta_value(v)))
                .collect(),
        );
        let tensors: Vec<Json> = g
            .tensors
            .iter()
            .map(|t| {
                Json::Obj(
                    [
                        ("name".to_string(), Json::Str(t.name.clone())),
                        (
                            "dims".to_string(),
                            Json::Arr(t.dims.iter().map(|d| Json::Num(*d as f64)).collect()),
                        ),
                        ("type".to_string(), Json::Str(t.type_name().into())),
                    ]
                    .into_iter()
                    .collect(),
                )
            })
            .collect();
        let body = Json::Obj(
            [
                ("version".to_string(), Json::Num(g.version as f64)),
                ("metadata".to_string(), metadata),
                ("tensors".to_string(), Json::Arr(tensors)),
            ]
            .into_iter()
            .collect(),
        );
        println!("{body}");
        return;
    }
    println!(
        "gguf v{} tensors={} metadata={}",
        g.version,
        g.tensors.len(),
        g.metadata.len()
    );
    for (k, v) in &g.metadata {
        println!("  {k} = {}", clip(&meta_value(v).to_string(), 120));
    }
    for t in &g.tensors {
        println!("  tensor {} {:?} {}", t.name, t.dims, t.type_name());
    }
}

/// Smoke test: the file parses as GGUF v3 with a coherent tensor table.
pub(crate) fn test_model(path: &str) {
    let g = load_gguf(path);
    let dims_ok = g.tensors.iter().all(|t| t.elements().is_some());
    if !dims_ok {
        eprintln!("FAIL: a tensor's dimensions overflow");
        std::process::exit(1);
    }
    println!(
        "PASS: {} parses as GGUF v{} with {} tensors and {} metadata entries",
        path,
        g.version,
        g.tensors.len(),
        g.metadata.len()
    );
}

fn load_gguf(path: &str) -> xenarch_core::gguf::Gguf {
    let bytes = std::fs::read(path).unwrap_or_else(|e| {
        eprintln!("read {path}: {e}");
        std::process::exit(1)
    });
    xenarch_core::gguf::Gguf::parse(bytes).unwrap_or_else(|e| {
        eprintln!("parse {path}: {e:?}");
        std::process::exit(1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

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
    fn clip_cuts_on_a_char_boundary() {
        // Regression: byte slicing at 120 panicked inside a multibyte char.
        let s = format!("a{}", "é".repeat(60)); // 121 bytes, 61 chars
        let cut = clip(&s, 60); // 119 bytes: byte index 120 is inside 'é'
        assert_eq!(cut.chars().count(), 60);
        assert_eq!(clip(&s, 120), s, "under the cap: unchanged");
        assert_eq!(clip("short", 120), "short");
    }
}
