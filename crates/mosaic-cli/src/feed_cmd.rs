use crate::flag;
use mosaic_core::image::MindImage;
use std::path::Path;
use std::process::Command;

fn now_epoch() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A save rewrites the whole image, so a long feed saves every this many
/// batches instead of every batch; a crash loses at most this many batches,
/// and re-feeding recovers them (duplicates are refused on adoption).
const FEED_SAVE_EVERY: usize = 20;

fn should_save(batch_done: usize, batches: usize) -> bool {
    batch_done.is_multiple_of(FEED_SAVE_EVERY) || batch_done == batches
}

/// Write a small file atomically: temp file next to it, then rename.
fn write_atomic(path: &str, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = format!("{path}.tmp.{}", std::process::id());
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

pub(crate) fn feed_cmd(args: &[String]) {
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
    if unsaved > 0
        && let Err(e) = image.save_atomic(Path::new(image_path))
    {
        eprintln!("save {image_path}: {e}");
        std::process::exit(1)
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
            if let Ok(md) = std::fs::metadata(&rows).and_then(|m| m.modified())
                && newest.as_ref().map(|(t, _)| md > *t).unwrap_or(true)
            {
                newest = Some((md, p));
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

pub(crate) fn progress_cmd(args: &[String]) {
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
        // Inline handling: a silent client must not block the server forever.
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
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
        // File by the method's own arity, and dedupe inside that compartment.
        let comp = format!("methods/arity{}", expr.arity());
        let duplicate = image
            .compartments
            .get(&comp)
            .map(|fs| fs.iter().any(|f| f.verified && f.content == expr.to_text()))
            .unwrap_or(false);
        if duplicate {
            image.append_ledger("feed.llm_duplicate", format!("dataset={name} pass={pass:.2} method={}", expr.to_text()));
            return (true, pass);
        }
        let id = image.ledger.len() as u64 + 1;
        image.add_facet(
            comp,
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
