use crate::flag;
use std::path::Path;
use std::process::Command;

/// Resolve a tool path under the sandbox base with the same rule as the
/// runtime API: no absolute path, no `..`, no symlink escape.
fn sandbox_path(base: &Path, rel: &str) -> Result<std::path::PathBuf, String> {
    crate::engine::image::workspace_path(base, rel.trim()).map_err(|e| e.message)
}

pub(crate) fn plan_cmd(args: &[String]) {
    use anax_core::planner;

    let task = flag(args, "--task").unwrap_or_else(|| {
        eprintln!("--task required");
        std::process::exit(2)
    });
    let base = flag(args, "--base").map(str::to_string).unwrap_or_else(|| {
        std::env::temp_dir()
            .join("anax-agent")
            .display()
            .to_string()
    });
    let n: usize = flag(args, "--n").and_then(|v| v.parse().ok()).unwrap_or(64);
    let dry = args.iter().any(|a| a == "--dry-run");
    let confirm = args.iter().any(|a| a == "--confirm");
    let base_path = Path::new(&base);
    if let Err(e) = std::fs::create_dir_all(base_path) {
        eprintln!("create {base}: {e}");
        std::process::exit(1);
    }

    let reg = tool_registry(base_path);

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

/// The planner's tool set: files under `base`, every call through the gate.
fn tool_registry(base: &Path) -> anax_core::agent::ToolRegistry {
    use anax_core::action::ActionClass;
    use anax_core::agent::{FnTool, ToolRegistry};

    let mut reg = ToolRegistry::new();
    {
        let b = base.to_path_buf();
        reg.register(FnTool::new("read", ActionClass::Read, move |i: &str| {
            let p = sandbox_path(&b, i)?;
            std::fs::read_to_string(&p).map_err(|e| format!("read {}: {e}", p.display()))
        }));
    }
    {
        let b = base.to_path_buf();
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
        let b = base.to_path_buf();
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
    reg
}

/// (name, reversibility class) for every planner tool.
pub(crate) fn tools() -> Vec<(String, String)> {
    let reg = tool_registry(Path::new("/tmp/anax-agent"));
    reg.names()
        .into_iter()
        .map(|name| {
            let class = reg
                .class(&name)
                .map(|c| format!("{c:?}"))
                .unwrap_or_else(|| "unknown".into());
            (name, class)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_refuses_escapes_including_symlinks() {
        let dir = std::env::temp_dir().join(format!("anax-plan-{}", std::process::id()));
        let outside = std::env::temp_dir().join(format!("anax-plan-out-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "s").unwrap();

        assert!(sandbox_path(&dir, "notes.txt").is_ok());
        assert!(sandbox_path(&dir, "../x").is_err());
        assert!(sandbox_path(&dir, "/etc/passwd").is_err());

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, dir.join("link")).unwrap();
            assert!(
                sandbox_path(&dir, "link/secret.txt").is_err(),
                "a symlink inside the base must not escape it"
            );
        }

        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&outside).unwrap();
    }
}
