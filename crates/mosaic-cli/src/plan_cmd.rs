use crate::flag;
use std::path::Path;
use std::process::Command;

fn sandbox_path(base: &Path, rel: &str) -> Result<std::path::PathBuf, String> {
    let rel = rel.trim();
    if rel.is_empty() || rel.starts_with('/') || rel.split('/').any(|p| p == "..") {
        return Err(format!("path outside sandbox: {rel}"));
    }
    Ok(base.join(rel))
}

pub(crate) fn plan_cmd(args: &[String]) {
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

