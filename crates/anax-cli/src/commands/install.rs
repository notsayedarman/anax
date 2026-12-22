//! `anax install`: the guided setup.
//!
//! Shows an installation screen with the detected hardware, recommends models
//! from the catalog, lets the user customize the selection and directory, then
//! writes the configuration and - only with explicit consent - downloads the
//! chosen models from Hugging Face.
//!
//! Flags: `--yes` (no prompts), `--models` (download in `--yes` mode),
//! `--no-models`, `--dry-run` (print the plan, write nothing), `--model-dir DIR`.

use crate::commands::models::{self, ModelSpec};
use crate::config;
use crate::platform;
use anyhow::Result;
use std::io::IsTerminal;

pub fn install(args: &[String]) -> Result<()> {
    let yes = args.iter().any(|a| a == "--yes");
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let mut download =
        args.iter().any(|a| a == "--models") && !args.iter().any(|a| a == "--no-models");

    let mut cfg = config::Config::load();
    if let Some(dir) = crate::flag(args, "--model-dir") {
        cfg.model_dir = config::expand(dir);
    }

    let gpu = platform::gpu();
    let ram = platform::ram_gib();
    let vram = gpu.as_ref().map(|(_, mib)| *mib);
    let recommended = models::recommend(ram, vram);
    let recommended_mib: u32 = recommended.iter().map(|m| m.mib).sum();
    let (os, cpu, arch) = platform::host();

    // ---- the installation screen ----
    let mut screen = comfy_table::Table::new();
    screen.load_preset(comfy_table::presets::UTF8_FULL);
    screen.set_header(vec!["Anax installer", "detected"]);
    screen.add_row(vec!["version", env!("CARGO_PKG_VERSION")]);
    screen.add_row(vec!["platform", &format!("{os} · {arch}")]);
    screen.add_row(vec!["cpu", &cpu]);
    screen.add_row(vec![
        "ram",
        &ram.map(|v| format!("{v:.1} GiB"))
            .unwrap_or_else(|| "unknown".into()),
    ]);
    screen.add_row(vec![
        "gpu",
        &gpu.map(|(name, mib)| format!("{name} · {mib} MiB"))
            .unwrap_or_else(|| "none (CPU inference)".into()),
    ]);
    screen.add_row(vec![
        "recommended",
        &format!("{} files · {recommended_mib} MiB", recommended.len()),
    ]);
    screen.add_row(vec!["model dir", &cfg.model_dir.display().to_string()]);
    screen.add_row(vec!["config", &config::config_path().display().to_string()]);
    println!("{screen}");

    println!("\nrecommended for this machine:");
    for spec in &recommended {
        println!("  {:<18} {:>6} MiB  {}", spec.role, spec.mib, spec.file);
    }

    if dry_run {
        println!("\n(dry run: nothing written, nothing downloaded)");
        return Ok(());
    }

    // ---- customize ----
    let mut chosen: Vec<&ModelSpec> = recommended.clone();
    if !yes {
        if !std::io::stdin().is_terminal() {
            anyhow::bail!("not a terminal: pass --yes (optionally --models) or --dry-run");
        }
        let labels: Vec<String> = models::CATALOG
            .iter()
            .map(|m| format!("{:<18} {:>6} MiB  {}", m.role, m.mib, m.file))
            .collect();
        let defaults: Vec<bool> = models::CATALOG
            .iter()
            .map(|m| recommended.iter().any(|r| std::ptr::eq(*r, m)))
            .collect();
        let picked = dialoguer::MultiSelect::new()
            .with_prompt("models to keep locally (space toggles, enter confirms)")
            .items(&labels)
            .defaults(&defaults)
            .interact()?;
        chosen = picked.into_iter().map(|i| &models::CATALOG[i]).collect();

        let dir: String = dialoguer::Input::new()
            .with_prompt("model directory")
            .default(cfg.model_dir.display().to_string())
            .interact_text()?;
        cfg.model_dir = config::expand(&dir);

        download = dialoguer::Confirm::new()
            .with_prompt(format!(
                "download {} selected files from Hugging Face now? (network)",
                chosen.len()
            ))
            .default(false)
            .interact()?;
    }

    // ---- apply ----
    std::fs::create_dir_all(&cfg.model_dir)
        .map_err(|e| anyhow::anyhow!("create {}: {e}", cfg.model_dir.display()))?;
    cfg.save()?;
    println!("\nconfig   {}", config::config_path().display());
    println!("models   {}", cfg.model_dir.display());

    if download && !chosen.is_empty() {
        println!("\ndownloading from Hugging Face (set HF_TOKEN for gated repositories)");
        let mut failed = 0;
        for spec in &chosen {
            match models::pull(spec.repo, Some(spec.file), &cfg.model_dir, false) {
                Ok(path) => println!("ok   {}", path.display()),
                Err(e) => {
                    eprintln!("failed {}: {e}", spec.file);
                    failed += 1;
                }
            }
        }
        if failed > 0 {
            anyhow::bail!("{failed} download(s) failed");
        }
    } else {
        println!("\nno models downloaded. Fetch them later with:");
        for spec in &chosen {
            println!("  anax model pull {} --file {}", spec.repo, spec.file);
        }
    }

    println!("\nnext:");
    println!("  anax doctor");
    println!("  anax image init ~/mind.anax");
    println!("  anax tui");
    Ok(())
}
