use crate::flag;
use std::process::Command;

pub(crate) fn sense_cmd(args: &[String]) {
    use xenarch_core::senses::{SenseKind, SensePool, SenseSpec};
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

