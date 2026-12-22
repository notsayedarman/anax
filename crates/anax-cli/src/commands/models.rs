//! Model catalog, hardware-based recommendation and Hugging Face access.
//!
//! The catalog lists only models this project actually runs. Recommendations
//! filter it by measured hardware (`platform`), never by marketing names.
//! Hugging Face calls use curl (the repository's HTTP pattern); the token, if
//! set, travels through curl's stdin config, never argv or disk.

use crate::platform;
use anax_core::json::Json;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// One downloadable model file and the hardware it needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelSpec {
    pub role: &'static str,
    pub repo: &'static str,
    pub file: &'static str,
    pub mib: u32,
    pub min_ram_gib: f64,
    pub needs_gpu: bool,
}

/// Models the runtime actually uses (`docs/SETUP.md` has the same list).
pub const CATALOG: &[ModelSpec] = &[
    ModelSpec {
        role: "generator",
        repo: "ibm-granite/granite-4.0-h-1b-GGUF",
        file: "granite-4.0-h-1b-Q4_K_M.gguf",
        mib: 859,
        min_ram_gib: 8.0,
        needs_gpu: false,
    },
    ModelSpec {
        role: "vision",
        repo: "ggml-org/SmolVLM-256M-Instruct-GGUF",
        file: "SmolVLM-256M-Instruct-Q8_0.gguf",
        mib: 167,
        min_ram_gib: 8.0,
        needs_gpu: false,
    },
    ModelSpec {
        role: "vision projector",
        repo: "ggml-org/SmolVLM-256M-Instruct-GGUF",
        file: "mmproj-SmolVLM-256M-Instruct-Q8_0.gguf",
        mib: 104,
        min_ram_gib: 8.0,
        needs_gpu: false,
    },
    ModelSpec {
        role: "speech",
        repo: "ggml-org/Kokoro-82M-GGUF",
        file: "Kokoro-82M-F32.gguf",
        mib: 59,
        min_ram_gib: 8.0,
        needs_gpu: false,
    },
    ModelSpec {
        role: "speech projector",
        repo: "ggml-org/Kokoro-82M-GGUF",
        file: "mmproj-Kokoro-82M-F16.gguf",
        mib: 199,
        min_ram_gib: 8.0,
        needs_gpu: false,
    },
    ModelSpec {
        role: "jepa encoder",
        repo: "jepacpp/lejepa-vits16-pretrain-in1k-GGUF",
        file: "lejepa-vits16-pretrain-in1k-f16.gguf",
        mib: 42,
        min_ram_gib: 4.0,
        needs_gpu: false,
    },
];

/// Models that fit the detected hardware. Unknown hardware is treated
/// conservatively: only the smallest entry is recommended.
pub fn recommend(ram_gib: Option<f64>, vram_mib: Option<u32>) -> Vec<&'static ModelSpec> {
    let ram = ram_gib.unwrap_or(0.0);
    let vram = vram_mib.unwrap_or(0);
    let mut out: Vec<&ModelSpec> = CATALOG
        .iter()
        .filter(|m| ram >= m.min_ram_gib && (!m.needs_gpu || vram >= 2048))
        .collect();
    if out.is_empty() {
        out.push(&CATALOG[CATALOG.len() - 1]);
    }
    out
}

/// Checked state per catalog row for the given hardware (installer defaults).
pub fn recommended_flags(ram_gib: Option<f64>, vram_mib: Option<u32>) -> Vec<bool> {
    let recommended = recommend(ram_gib, vram_mib);
    CATALOG
        .iter()
        .map(|m| recommended.iter().any(|r| std::ptr::eq(*r, m)))
        .collect()
}

pub fn hf_search_url(query: &str) -> String {
    format!(
        "https://huggingface.co/api/models?search={}&filter=gguf&sort=downloads&direction=-1&limit=20",
        percent_encode(query)
    )
}

pub fn hf_repo_url(repo: &str) -> String {
    format!("https://huggingface.co/api/models/{repo}")
}

pub fn hf_file_url(repo: &str, file: &str) -> String {
    format!("https://huggingface.co/{repo}/resolve/main/{file}?download=true")
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for byte in s.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// GET a URL with curl. Set `HF_TOKEN` to authenticate; it goes to curl on
/// stdin and never appears in the process arguments.
fn curl_get(url: &str, output: Option<&Path>) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-sSfL", "-m", "600"]);
    let token = std::env::var("HF_TOKEN").ok().filter(|t| !t.is_empty());
    if token.is_some() {
        cmd.args(["--config", "-"]);
    }
    if let Some(path) = output {
        cmd.arg("-o").arg(path);
    }
    cmd.arg(url).stdout(Stdio::piped()).stderr(Stdio::piped());
    if token.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd.spawn().map_err(|e| format!("spawn curl: {e}"))?;
    if let (Some(token), Some(mut stdin)) = (token, child.stdin.take()) {
        use std::io::Write;
        let _ = stdin.write_all(crate::commands::feed::curl_config_header(&token).as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "curl failed ({}): {}",
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(out.stdout)
}

/// `anax models search QUERY [--json]`
pub fn search(query: &str, json: bool) -> anyhow::Result<()> {
    let url = hf_search_url(query);
    let body = curl_get(&url, None).map_err(anyhow::Error::msg)?;
    let text = String::from_utf8_lossy(&body).to_string();
    let parsed = Json::parse(&text).map_err(|e| anyhow::anyhow!("Hugging Face reply: {e}"))?;
    let items = parsed.as_array().unwrap_or(&[]);
    if json {
        println!("{parsed}");
        return Ok(());
    }
    if items.is_empty() {
        println!("no GGUF repositories match {query:?}");
        return Ok(());
    }
    let mut table = comfy_table::Table::new();
    table.set_header(vec!["repository", "downloads", "likes"]);
    for item in items {
        table.add_row(vec![
            item.get("id")
                .and_then(Json::as_str)
                .unwrap_or("-")
                .to_string(),
            item.get("downloads")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into()),
            item.get("likes")
                .map(|v| v.to_string())
                .unwrap_or_else(|| "-".into()),
        ]);
    }
    println!("{table}");
    println!("download with: anax models pull <repository>");
    Ok(())
}

/// GGUF files in a Hugging Face repository.
pub fn repo_gguf_files(repo: &str) -> Result<Vec<String>, String> {
    let body = curl_get(&hf_repo_url(repo), None)?;
    let text = String::from_utf8_lossy(&body).to_string();
    let parsed = Json::parse(&text).map_err(|e| format!("Hugging Face reply: {e}"))?;
    let mut files: Vec<String> = parsed
        .get("siblings")
        .and_then(Json::as_array)
        .map(|siblings| {
            siblings
                .iter()
                .filter_map(|s| s.get("rfilename").and_then(Json::as_str))
                .filter(|name| name.ends_with(".gguf"))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    Ok(files)
}

/// Download one GGUF file into `dir`. Returns the local path.
pub fn pull(repo: &str, file: Option<&str>, dir: &Path, dry_run: bool) -> Result<PathBuf, String> {
    if !repo.contains('/') {
        return Err("repository must be owner/name".into());
    }
    let file = match file {
        Some(f) => f.to_string(),
        None => {
            let files = repo_gguf_files(repo)?;
            match files.len() {
                1 => files[0].clone(),
                0 => return Err(format!("no GGUF files in {repo}")),
                _ => {
                    return Err(format!(
                        "several GGUF files; choose one with --file:\n  {}",
                        files.join("\n  ")
                    ));
                }
            }
        }
    };
    if !file.ends_with(".gguf") {
        return Err(format!("not a GGUF file: {file}"));
    }
    let url = hf_file_url(repo, &file);
    let name = file.rsplit('/').next().unwrap_or(&file);
    let dest = dir.join(name);
    if dry_run {
        println!("GET {url}");
        println!("  -> {}", dest.display());
        return Ok(dest);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    if dest.exists() {
        return Err(format!(
            "{} exists; remove it to download again",
            dest.display()
        ));
    }
    let tmp = dest.with_extension("gguf.part");
    println!("downloading {repo}/{file} -> {}", dest.display());
    curl_get(&url, Some(&tmp))?;
    let size = std::fs::metadata(&tmp).map_err(|e| e.to_string())?.len();
    if size == 0 {
        let _ = std::fs::remove_file(&tmp);
        return Err("downloaded an empty file".into());
    }
    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    println!("{:.1} MiB saved", size as f64 / (1024.0 * 1024.0));
    Ok(dest)
}

/// `anax models recommend [--json]`
pub fn recommend_cmd(json: bool) -> anyhow::Result<()> {
    let gpu = platform::gpu();
    let ram = platform::ram_gib();
    let vram = gpu.as_ref().map(|(_, mib)| *mib);
    let recommended = recommend(ram, vram);
    if json {
        let body = Json::Obj(
            [
                (
                    "ramGib".to_string(),
                    ram.map(Json::Num).unwrap_or(Json::Null),
                ),
                (
                    "vramMib".to_string(),
                    vram.map(|v| Json::Num(v as f64)).unwrap_or(Json::Null),
                ),
                (
                    "recommended".to_string(),
                    Json::Arr(
                        recommended
                            .iter()
                            .map(|m| Json::Str(m.file.into()))
                            .collect(),
                    ),
                ),
            ]
            .into_iter()
            .collect(),
        );
        println!("{body}");
        return Ok(());
    }
    println!("hardware");
    println!(
        "  ram      {}",
        ram.map(|v| format!("{v:.1} GiB"))
            .unwrap_or_else(|| "unknown".into())
    );
    println!(
        "  gpu      {}",
        gpu.map(|(n, m)| format!("{n} {m} MiB"))
            .unwrap_or_else(|| "none".into())
    );
    println!();
    let mut table = comfy_table::Table::new();
    table.set_header(vec!["", "role", "file", "MiB", "min RAM"]);
    for spec in CATALOG {
        let mark = if recommended.iter().any(|r| std::ptr::eq(*r, spec)) {
            "yes"
        } else {
            "-"
        };
        table.add_row(vec![
            mark.to_string(),
            spec.role.to_string(),
            spec.file.to_string(),
            spec.mib.to_string(),
            format!("{:.0} GiB", spec.min_ram_gib),
        ]);
    }
    println!("{table}");
    let total: u32 = recommended.iter().map(|m| m.mib).sum();
    println!(
        "recommended set: {} files, {} MiB",
        recommended.len(),
        total
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recommendation_follows_hardware() {
        assert_eq!(recommend(Some(16.0), Some(2048)).len(), CATALOG.len());
        let small = recommend(Some(4.5), None);
        assert_eq!(small.len(), 1);
        assert_eq!(small[0].role, "jepa encoder");
        // Unknown hardware stays conservative and never empty.
        assert_eq!(recommend(None, None).len(), 1);
        assert_eq!(recommend(Some(0.0), None).len(), 1);
    }

    #[test]
    fn recommended_flags_match_the_catalog() {
        let flags = recommended_flags(Some(16.0), Some(2048));
        assert_eq!(flags.len(), CATALOG.len());
        assert!(
            flags.iter().all(|f| *f),
            "everything fits this machine: {flags:?}"
        );
        let small = recommended_flags(Some(4.5), None);
        assert_eq!(small.iter().filter(|f| **f).count(), 1);
        assert!(recommended_flags(None, None).iter().any(|f| *f));
    }

    #[test]
    fn urls_are_well_formed() {
        assert_eq!(
            hf_search_url("granite 1b"),
            "https://huggingface.co/api/models?search=granite+1b&filter=gguf&sort=downloads&direction=-1&limit=20"
        );
        assert_eq!(hf_repo_url("a/b"), "https://huggingface.co/api/models/a/b");
        assert_eq!(
            hf_file_url("a/b", "m.gguf"),
            "https://huggingface.co/a/b/resolve/main/m.gguf?download=true"
        );
    }

    #[test]
    fn catalog_entries_are_distinct_and_sane() {
        for (i, a) in CATALOG.iter().enumerate() {
            assert!(a.file.ends_with(".gguf"));
            assert!(a.repo.contains('/'));
            assert!(a.mib > 0);
            assert!(a.min_ram_gib > 0.0);
            for b in &CATALOG[i + 1..] {
                assert_ne!((a.repo, a.file), (b.repo, b.file));
            }
        }
    }
}
