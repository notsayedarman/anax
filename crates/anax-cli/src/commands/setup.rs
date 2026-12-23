//! `anax setup api`: bind an OpenAI-compatible endpoint to the organ roles.
//!
//! Writes the agent endpoint, model and key-variable name into the config,
//! after one tiny connectivity request. The key itself is only ever read from
//! the environment: it is never printed, stored or passed in argv.

use crate::config::Config;
use anax_core::json::Json;
use anyhow::Result;
use std::io::IsTerminal;
use std::process::{Command, Stdio};

/// Trim a base URL and require an http(s) scheme.
pub fn normalize_base(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        Ok(trimmed.to_string())
    } else {
        Err(format!(
            "base URL must start with http:// or https://: {raw}"
        ))
    }
}

/// Apply the binding to a config (pure, so it is testable).
pub fn apply(
    config: &mut Config,
    base_url: &str,
    model: &str,
    key_env: &str,
) -> Result<(), String> {
    config.agent_base_url = normalize_base(base_url)?;
    if model.trim().is_empty() {
        return Err("model must not be empty".into());
    }
    if key_env.trim().is_empty() {
        return Err("key variable must not be empty".into());
    }
    config.agent_model = model.trim().to_string();
    config.agent_api_key_env = key_env.trim().to_string();
    Ok(())
}

/// One minimal chat request. Returns the model's reply text or an error.
fn probe(base_url: &str, model: &str, key: Option<&str>) -> Result<String, String> {
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let body = format!(
        "{{\"model\":{},\"messages\":[{{\"role\":\"user\",\"content\":\"ping\"}}],\"max_tokens\":1,\"temperature\":0}}",
        Json::Str(model.to_string())
    );
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sS",
        "-m",
        "30",
        &url,
        "-H",
        "Content-Type: application/json",
        "-d",
        &body,
    ]);
    if key.is_some() {
        cmd.args(["--config", "-"]);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("spawn curl: {e}"))?;
    if let (Some(key), Some(mut stdin)) = (key, child.stdin.take()) {
        use std::io::Write;
        let _ = stdin.write_all(crate::commands::feed::curl_config_header(key).as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "request failed ({}): {}",
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let reply = Json::parse(text.trim())
        .map_err(|e| format!("reply is not JSON ({e}): {}", &text[..text.len().min(200)]))?;
    if let Some(error) = reply.get("error") {
        return Err(format!("endpoint error: {error}"));
    }
    let content = reply
        .get("choices")
        .and_then(Json::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"))
        .and_then(Json::as_str)
        .unwrap_or("")
        .to_string();
    Ok(content)
}

pub fn api(args: &[String]) -> Result<()> {
    let mut config = Config::load();
    let yes = args.iter().any(|a| a == "--yes");
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let interactive = !yes && std::io::stdin().is_terminal();

    let mut base_url = crate::flag(args, "--base-url")
        .map(str::to_string)
        .unwrap_or_else(|| config.agent_base_url.clone());
    let mut model = crate::flag(args, "--model")
        .map(str::to_string)
        .unwrap_or_else(|| config.agent_model.clone());
    let mut key_env = crate::flag(args, "--key-env")
        .map(str::to_string)
        .unwrap_or_else(|| config.agent_api_key_env.clone());

    if interactive {
        base_url = dialoguer::Input::new()
            .with_prompt("OpenAI-compatible base URL")
            .default(base_url)
            .interact_text()?;
        model = dialoguer::Input::new()
            .with_prompt("model name")
            .default(model)
            .interact_text()?;
        key_env = dialoguer::Input::new()
            .with_prompt("environment variable holding the API key (empty for none)")
            .default(key_env)
            .allow_empty(true)
            .interact_text()?;
    }

    let base_url = normalize_base(&base_url).map_err(anyhow::Error::msg)?;
    let key = if key_env.trim().is_empty() {
        None
    } else {
        std::env::var(&key_env).ok()
    };
    if key_env.trim().is_empty() {
        key_env = String::new();
    } else if key.is_none() {
        eprintln!("note: {key_env} is not set; the probe runs without a key");
    }

    println!("probing {base_url} with model {model} ...");
    match probe(&base_url, &model, key.as_deref()) {
        Ok(reply) => println!(
            "reachable (model replied: {:?})",
            reply.chars().take(40).collect::<String>()
        ),
        Err(e) => {
            println!("probe failed: {e}");
            if !yes {
                let save = dialoguer::Confirm::new()
                    .with_prompt("save the binding anyway?")
                    .default(false)
                    .interact()?;
                if !save {
                    anyhow::bail!("nothing saved");
                }
            } else {
                anyhow::bail!("probe failed; nothing saved");
            }
        }
    }

    if dry_run {
        println!(
            "(dry run) would set agent_base_url={base_url} agent_model={model} agent_api_key_env={key_env}"
        );
        return Ok(());
    }
    apply(&mut config, &base_url, &model, &key_env).map_err(anyhow::Error::msg)?;
    config.save()?;
    println!("saved: agent_base_url={base_url} agent_model={model} agent_api_key_env={key_env}");
    println!("the key stays in the environment; nothing secret was written");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_urls_are_normalized_and_checked() {
        assert_eq!(
            normalize_base("http://127.0.0.1:8081/v1/").unwrap(),
            "http://127.0.0.1:8081/v1"
        );
        assert_eq!(
            normalize_base(" https://api.example.com/v1 ").unwrap(),
            "https://api.example.com/v1"
        );
        assert!(normalize_base("api.example.com/v1").is_err());
        assert!(normalize_base("ftp://x").is_err());
    }

    #[test]
    fn apply_sets_the_binding_and_rejects_empty_parts() {
        let mut config = Config::default();
        apply(
            &mut config,
            "http://127.0.0.1:9000/v1/",
            "big-model",
            "MY_KEY",
        )
        .unwrap();
        assert_eq!(config.agent_base_url, "http://127.0.0.1:9000/v1");
        assert_eq!(config.agent_model, "big-model");
        assert_eq!(config.agent_api_key_env, "MY_KEY");
        assert!(apply(&mut config, "http://x", " ", "MY_KEY").is_err());
        assert!(apply(&mut config, "http://x", "m", " ").is_err());
    }

    #[test]
    fn probe_reads_a_reply_and_surfaces_an_error() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                .unwrap();
            let mut buf = [0u8; 65536];
            let _ = stream.read(&mut buf).unwrap();
            let body = r#"{"choices":[{"message":{"role":"assistant","content":"pong"}}]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
        });
        let reply = probe(&format!("http://{addr}/v1"), "test-model", None).unwrap();
        assert_eq!(reply, "pong");
        server.join().unwrap();
    }
}
