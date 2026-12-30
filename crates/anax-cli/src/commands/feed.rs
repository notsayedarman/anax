use crate::flag;
use anax_core::image::MindImage;
use anax_core::assimilate::Example;
use std::path::Path;
use std::process::Command;

fn now_epoch() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// A save rewrites the whole image, so a long feed saves every this many
/// batches instead of every batch; a crash loses at most this many batches,
/// and re-feeding recovers them (duplicates are refused on adoption).
const FEED_SAVE_EVERY: usize = 20;

/// Write a small file atomically: temp file next to it, then rename.
fn write_atomic(path: &str, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = format!("{path}.tmp.{}", std::process::id());
    std::fs::write(&tmp, bytes)?;
    anax_core::image::replace_file(std::path::Path::new(&tmp), std::path::Path::new(path))
}

/// Dataset paths for one feed run: a single file or a manifest (one path per
/// line, `#` comments allowed).
fn dataset_list(dataset: Option<&str>, manifest: Option<&str>) -> Result<Vec<String>, String> {
    match (dataset, manifest) {
        (Some(_), Some(_)) => Err("use either --dataset or --manifest, not both".into()),
        (None, None) => Err("--dataset FILE or --manifest LIST required".into()),
        (Some(d), None) => Ok(vec![d.to_string()]),
        (None, Some(m)) => {
            let text = std::fs::read_to_string(m).map_err(|e| format!("read {m}: {e}"))?;
            let list: Vec<String> = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(str::to_string)
                .collect();
            if list.is_empty() {
                return Err(format!("no dataset paths in {m}"));
            }
            Ok(list)
        }
    }
}

/// The first `n` rows, trimmed and clipped to 120 characters, for a preview.
fn preview_rows(rows: &[String], n: usize) -> Vec<String> {
    rows.iter()
        .take(n)
        .map(|row| {
            let trimmed = row.trim();
            let clipped: String = trimmed.chars().take(120).collect();
            if trimmed.chars().count() > 120 {
                format!("{clipped}...")
            } else {
                clipped
            }
        })
        .collect()
}

fn save_due(batches_done: usize, every: usize) -> bool {
    batches_done.is_multiple_of(every.max(1))
}

pub(crate) fn feed_cmd(args: &[String]) {
    use anax_core::text::assimilate_text;
    use std::time::Instant;

    // `anax feed query --image .anax --inputs 1,2,3` answers from learned methods.
    if args.first().map(|a| a.as_str()) == Some("query") {
        query_cmd(args);
        return;
    }

    let datasets =
        dataset_list(flag(args, "--dataset"), flag(args, "--manifest")).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(2)
        });
    let image_path = flag(args, "--image").unwrap_or(".anax");
    let state_path = flag(args, "--state").unwrap_or("reports/feed-progress.json");
    let batch: usize = flag(args, "--batch")
        .and_then(|v| v.parse().ok())
        .unwrap_or(25);
    // A save rewrites the whole image. Fewer saves are faster and widen the
    // crash window (re-feeding recovers; duplicates are refused on adoption).
    let save_every: usize = flag(args, "--save-every")
        .and_then(|v| v.parse().ok())
        .unwrap_or(FEED_SAVE_EVERY);
    // Markdown headings start with '#', which is the comment marker by default.
    let keep_comments = args.iter().any(|a| a == "--keep-comments");
    let limit: usize = flag(args, "--limit")
        .and_then(|v| v.parse().ok())
        .unwrap_or(usize::MAX);
    let max_ops: usize = flag(args, "--max-ops")
        .and_then(|v| v.parse().ok())
        .unwrap_or(3);
    let use_llm = args.iter().any(|a| a == "--llm");
    let base_url: Option<String> = flag(args, "--base-url").map(|v| v.to_string());
    let model: String = flag(args, "--model")
        .unwrap_or("nvidia/nemotron-3.5-lightning-30b-a3b")
        .to_string();
    let minutes: f64 = flag(args, "--minutes")
        .and_then(|v| v.parse().ok())
        .unwrap_or(f64::MAX);
    let max_nodes: usize = flag(args, "--max-nodes")
        .and_then(|v| v.parse().ok())
        .unwrap_or(8);
    let min_held_out: f64 = flag(args, "--min-held-out")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.9);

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
    let mut batch_no = 0usize;
    let mut unsaved = 0usize;
    let mut files_done = 0usize;
    let mut previewed = false;
    let files_total = datasets.len();
    'outer: for dataset in &datasets {
        let text = match std::fs::read_to_string(dataset) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("read {dataset}: {e}");
                continue;
            }
        };
        // CSV rows are numeric (last column is the output); TSV rows are text pairs.
        let is_numeric = dataset.ends_with(".csv");
        let rows: Vec<String> = text
            .lines()
            .filter(|l| !l.trim().is_empty() && (keep_comments || !l.starts_with('#')))
            .take(limit)
            .map(|l| l.to_string())
            .collect();
        if rows.is_empty() {
            eprintln!("no rows in {dataset}");
            files_done += 1;
            continue;
        }
        if !previewed && !args.iter().any(|a| a == "--no-preview") && !crate::is_quiet() {
            println!("preview of {dataset} ({} rows):", rows.len());
            for line in preview_rows(&rows, 3) {
                println!("  {line}");
            }
            previewed = true;
        }
        let stem = Path::new(dataset)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("dataset");
        let batches = rows.chunks(batch).len();
        for (i, chunk) in rows.chunks(batch).enumerate() {
            if started.elapsed().as_secs_f64() > minutes * 60.0 {
                println!("time budget reached after {batch_no} batches");
                break 'outer;
            }
            rows_done += chunk.len();
            let name = format!("feed/{stem}/batch{i}");
            let (c, pass) = if use_llm {
                llm_propose_method(&mut image, &name, chunk, base_url.as_deref(), &model)
            } else if is_numeric {
                use anax_core::assimilate::{self, AdoptionOutcome};
                // Detect delimiter from the first line of this batch.
                let delim = chunk
                    .first()
                    .map(|l| detect_delimiter(l))
                    .unwrap_or(',');
                let raw: Vec<Example> = chunk
                    .iter()
                    .filter_map(|l| parse_numeric_line(l, delim))
                    .collect();
                let ds = assimilate::clean(&name, raw);
                let outcomes = assimilate::assimilate_with(&ds, max_nodes, min_held_out);
                let committed_here = outcomes
                    .iter()
                    .any(|o| matches!(o, AdoptionOutcome::Committed(_)));
                let pass = outcomes
                    .iter()
                    .filter_map(|o| match o {
                        AdoptionOutcome::Committed(m) => Some(m.held_out_pass),
                        _ => None,
                    })
                    .fold(0.0f64, f64::max);
                let _ = assimilate::adopt(&mut image, &name, &outcomes);
                (committed_here, pass)
            } else {
                assimilate_text(
                    &mut image,
                    &name,
                    &chunk
                        .iter()
                        .filter_map(|l| {
                            l.split_once('\t')
                                .map(|(a, b)| (a.to_string(), b.to_string()))
                        })
                        .collect::<Vec<_>>(),
                    max_ops,
                )
            };
            if c {
                committed += 1
            } else {
                quarantined += 1
            }
            batch_no += 1;
            let elapsed = started.elapsed().as_secs_f64();
            let rows_per_s = rows_done as f64 / elapsed.max(1e-9);
            let state = format!(
                r#"{{"file":"{}","file_batch":{},"file_batches":{},"files_done":{},"files_total":{},"rows_done":{rows_done},"batch":{batch_no},"committed":{committed},"quarantined":{quarantined},"last_pass":{pass:.2},"rows_per_s":{rows_per_s:.3},"elapsed_s":{elapsed:.3},"updated_epoch":{}}}"#,
                json_escape(dataset),
                i + 1,
                batches,
                files_done,
                files_total,
                now_epoch()
            );
            if let Err(e) = write_atomic(state_path, state.as_bytes()) {
                eprintln!("write {state_path}: {e}");
                std::process::exit(1)
            }
            image.identity.version += 1;
            image.append_ledger(
                "feed.batch",
                format!(
                    "dataset={stem} batch={} rows={} committed={c}",
                    i + 1,
                    chunk.len()
                ),
            );
            unsaved += 1;
            if save_due(batch_no, save_every) {
                if let Err(e) = image.save_atomic(Path::new(image_path)) {
                    eprintln!("save {image_path}: {e}");
                    std::process::exit(1)
                }
                unsaved = 0;
            }
        }
        files_done += 1;
    }
    // Flush when the time budget stopped the loop between two periodic saves.
    if unsaved > 0
        && let Err(e) = image.save_atomic(Path::new(image_path))
    {
        eprintln!("save {image_path}: {e}");
        std::process::exit(1)
    }
    println!(
        "fed {rows_done} rows from {files_done}/{files_total} datasets in {:.1}s: {committed} batches with a commit, {quarantined} quarantined",
        started.elapsed().as_secs_f64()
    );
}

/// Answer from learned methods: `anax feed query --image .anax --inputs 1,2,3`.
fn query_cmd(args: &[String]) {
    use anax_core::routing::route;

    let image_path = flag(args, "--image").unwrap_or(".anax");
    let inputs_str = flag(args, "--inputs").unwrap_or_else(|| {
        eprintln!("--inputs required (comma-separated numbers)");
        std::process::exit(2);
    });
    let inputs: Vec<f64> = inputs_str
        .split(',')
        .map(|v| v.trim().parse::<f64>())
        .collect::<Result<Vec<_>, _>>()
        .unwrap_or_else(|e| {
            eprintln!("parse --inputs: {e}");
            std::process::exit(2);
        });
    if inputs.is_empty() {
        eprintln!("--inputs must not be empty");
        std::process::exit(2);
    }

    let image = MindImage::load(Path::new(image_path)).unwrap_or_else(|e| {
        eprintln!("load {image_path}: {e}");
        std::process::exit(1);
    });
    match route(&image, &inputs) {
        Some(r) => {
            println!(
                "{} = {}  (method {} in {})",
                r.value, r.value, r.method, r.compartment
            );
        }
        None => {
            println!("no learned method applies to inputs {inputs:?}");
        }
    }
}

/// Detect the delimiter from a line: comma, tab, semicolon, or pipe.
fn detect_delimiter(line: &str) -> char {
    let mut counts = [(',', 0), ('\t', 0), (';', 0), ('|', 0)];
    for c in line.chars() {
        for (d, n) in &mut counts {
            if c == *d {
                *n += 1;
            }
        }
    }
    counts.into_iter().max_by_key(|(_, n)| *n).map(|(d, _)| d).unwrap_or(',')
}

/// Parse one numeric CSV-style line into (inputs, output) using `delim`.
/// Returns None if any field is non-numeric (e.g. a header row).
fn parse_numeric_line(line: &str, delim: char) -> Option<Example> {
    let vals: Option<Vec<f64>> = line
        .split(delim)
        .map(|v| v.trim().parse().ok())
        .collect();
    let vals = vals?;
    (vals.len() >= 2).then(|| Example {
        inputs: vals[..vals.len() - 1].to_vec(),
        output: *vals.last().unwrap(),
    })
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
    let pat = format!("\"{key}\":");
    let bytes = body.as_bytes();
    let mut pos = body.find(&pat)? + pat.len();
    // Some servers pretty-print: skip whitespace, then the opening quote.
    while bytes.get(pos).is_some_and(|b| b.is_ascii_whitespace()) {
        pos += 1;
    }
    if bytes.get(pos) != Some(&b'"') {
        return None;
    }
    pos += 1;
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
pub(crate) fn curl_config_header(key: &str) -> String {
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
        .args([
            "-s",
            "-m",
            "120",
            &url,
            "-H",
            "Content-Type: application/json",
            "-d",
            &body,
            "--config",
            "-",
        ])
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
fn llm_propose_method(
    image: &mut MindImage,
    name: &str,
    chunk: &[String],
    base_url: Option<&str>,
    model: &str,
) -> (bool, f64) {
    use anax_core::assimilate::Expr;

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
    let shown: String = rows
        .iter()
        .take(8)
        .map(|(i, o)| format!("{i:?} -> {o}\n"))
        .collect();
    let prompt = format!(
        "Examples (input list -> output):\n{shown}\nWrite one arithmetic expression that maps every input list to its output. Use variables v0, v1, ... and constants like c2, with operators add, sub, mul, div. Reply with only the expression, for example: (add v0 v1)\n"
    );
    let text = match base_url {
        Some(url) => match llm_complete(url, model, &prompt) {
            Some(t) => t,
            None => {
                image.append_ledger(
                    "feed.llm_reject",
                    format!("dataset={name} reason=endpoint failure"),
                );
                return (false, 0.0);
            }
        },
        None => {
            let out = Command::new("tools/llama.cpp/build/bin/llama-cli")
                .args([
                    "-m",
                    "models/granite-4.0-h-1b-Q4_K_M.gguf",
                    "-c",
                    "4096",
                    "-p",
                    &prompt,
                    "-n",
                    "48",
                    "--temp",
                    "0",
                    "--no-warmup",
                    "-t",
                    "4",
                ])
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
        image.append_ledger(
            "feed.llm_reject",
            format!("dataset={name} reason=no parseable expression"),
        );
        return (false, 0.0);
    };
    let pass = rows
        .iter()
        .filter(|(i, o)| matches!(expr.eval(i), Some(v) if (v - o).abs() < 1e-9))
        .count() as f64
        / rows.len() as f64;
    if pass >= 0.9 {
        // File by the method's own arity, and dedupe inside that compartment.
        let comp = format!("methods/arity{}", expr.arity());
        let duplicate = image
            .compartments
            .get(&comp)
            .map(|fs| fs.iter().any(|f| f.verified && f.content == expr.to_text()))
            .unwrap_or(false);
        if duplicate {
            image.append_ledger(
                "feed.llm_duplicate",
                format!("dataset={name} pass={pass:.2} method={}", expr.to_text()),
            );
            return (true, pass);
        }
        let id = image.ledger.len() as u64 + 1;
        image.add_facet(
            comp,
            anax_core::image::Facet {
                id,
                kind: anax_core::image::FacetKind::Procedure,
                name: format!("{name}/llm{id}"),
                content: expr.to_text(),
                verified: true,
            },
        );
        image.append_ledger(
            "feed.llm_commit",
            format!("dataset={name} pass={pass:.2} method={}", expr.to_text()),
        );
        (true, pass)
    } else {
        image.append_ledger(
            "feed.llm_quarantine",
            format!("dataset={name} pass={pass:.2} method={}", expr.to_text()),
        );
        (false, pass)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_atomic_replaces_the_file_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("anax-cli-test-{}", std::process::id()));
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
    fn curl_config_header_escapes_the_key() {
        assert_eq!(
            curl_config_header("k\"1\\2"),
            "header = \"Authorization: Bearer k\\\"1\\\\2\"\n"
        );
    }

    #[test]
    fn previews_three_clipped_rows() {
        let rows = vec![
            " a ".to_string(),
            "b".repeat(200),
            "c".to_string(),
            "d".to_string(),
        ];
        let shown = preview_rows(&rows, 3);
        assert_eq!(shown.len(), 3, "the fourth row is not shown");
        assert_eq!(shown[0], "a");
        assert_eq!(shown[1].chars().count(), 123, "120 chars plus ...");
        assert!(shown[1].ends_with("..."));
        assert_eq!(shown[2], "c");
        assert!(preview_rows(&[], 3).is_empty());
    }

    #[test]
    fn feed_saves_periodically() {
        assert!(!save_due(1, FEED_SAVE_EVERY));
        assert!(save_due(FEED_SAVE_EVERY, FEED_SAVE_EVERY));
        assert!(save_due(FEED_SAVE_EVERY * 3, FEED_SAVE_EVERY));
        assert!(save_due(100, 100));
        assert!(save_due(1, 0), "0 is clamped to 1, so every batch saves");
    }

    #[test]
    fn dataset_list_takes_one_file_or_a_manifest() {
        assert_eq!(dataset_list(Some("a.csv"), None).unwrap(), vec!["a.csv"]);
        assert!(dataset_list(None, None).is_err());
        assert!(dataset_list(Some("a"), Some("m")).is_err());
        let dir = std::env::temp_dir().join(format!("anax-manifest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("list.txt");
        std::fs::write(
            &path,
            "# corpus
 a.csv 

b.tsv
",
        )
        .unwrap();
        assert_eq!(
            dataset_list(None, path.to_str()).unwrap(),
            vec!["a.csv", "b.tsv"]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn json_extract_accepts_a_space_after_the_colon() {
        assert_eq!(
            json_extract_string(r#"{"content":"x"}"#, "content").as_deref(),
            Some("x")
        );
        assert_eq!(
            json_extract_string(r#"{"content": "x"}"#, "content").as_deref(),
            Some("x"),
            "servers that pretty-print JSON put a space after the colon"
        );
        assert_eq!(
            json_extract_string(r#"{"reasoning_content": "y"}"#, "content"),
            None,
            "a key suffix must not match"
        );
    }
}
