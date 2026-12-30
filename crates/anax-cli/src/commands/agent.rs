//! The CLI agent: an OpenAI-compatible chat loop with tool calls, permission
//! gating and JSONL sessions. It is the CLI successor of the removed Gantry
//! harness, and the engine stays the source of truth: runtime tools go through
//! the engine daemon.
//!
//! Every tool call declares a reversibility class and passes the same gate as
//! the planner: reads run, reversible calls need approval (or `--yes`),
//! irreversible calls always ask, and a dry run executes nothing.

use crate::config::{self, Config};
use crate::engine;
use crate::engine::state::EngineConfig;
use crate::mcp;
use anax_core::action::ActionClass;
use anax_core::json::Json;
use anyhow::{Result, anyhow, bail};
use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const SYSTEM: &str = "You are Anax's CLI agent. The Anax engine keeps learned methods, identity and evidence in a Mind Image; a local engine daemon exposes it over a Unix socket. Use runtime_call for engine operations (GET /api/health, /api/state, /api/image, /api/methods, /api/ledger, /api/branch, /api/resource; POST /api/ask, /api/assimilate, /api/image/create, /api/image/save, /api/image/verify, /api/branch, /api/resource/admit, ...). Use file tools only inside the workspace. Mutating calls are gated; explain briefly what you did and cite ledger numbers.";

fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn msg(role: &str, content: &str) -> Json {
    obj(vec![
        ("role", Json::Str(role.into())),
        ("content", Json::Str(content.into())),
    ])
}

fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

// ---------------------------------------------------------------- sessions

fn sessions_dir() -> PathBuf {
    config::data_dir().join("sessions")
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn session_path(dir: &Path, id: &str) -> Result<PathBuf> {
    if !valid_id(id) {
        bail!("invalid session id: {id}");
    }
    Ok(dir.join(format!("{id}.jsonl")))
}

fn new_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("ses_{:x}", nanos ^ ((std::process::id() as u128) << 40))
}

fn create_session(dir: &Path, title: &str) -> Result<String> {
    let id = new_id();
    std::fs::create_dir_all(dir)?;
    let meta = obj(vec![
        ("type", Json::Str("meta".into())),
        ("id", Json::Str(id.clone())),
        ("title", Json::Str(title.into())),
        (
            "created",
            Json::Num(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as f64)
                    .unwrap_or(0.0),
            ),
        ),
    ]);
    std::fs::write(session_path(dir, &id)?, format!("{meta}\n"))?;
    Ok(id)
}

fn session_meta(dir: &Path, id: &str) -> Option<Json> {
    let text = std::fs::read_to_string(session_path(dir, id).ok()?).ok()?;
    let first = text.lines().next()?;
    Json::parse(first).ok()
}

fn append_message(dir: &Path, id: &str, message: &Json) -> Result<()> {
    use std::io::Write as _;
    let path = session_path(dir, id)?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(
        file,
        "{}",
        obj(vec![
            ("type", Json::Str("message".into())),
            ("message", message.clone())
        ])
    )?;
    Ok(())
}

fn load_messages(dir: &Path, id: &str) -> Result<Vec<Json>> {
    let path = session_path(dir, id)?;
    if !path.exists() {
        bail!("unknown session {id}");
    }
    let text = std::fs::read_to_string(path)?;
    let mut out = Vec::new();
    for line in text.lines().skip(1) {
        if let Ok(Json::Obj(map)) = Json::parse(line)
            && let Some(Json::Str(kind)) = map.get("type")
            && kind == "message"
            && let Some(message) = map.get("message")
        {
            out.push(message.clone());
        }
    }
    Ok(out)
}

fn list_sessions(dir: &Path) -> Vec<(String, String, usize)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(id) = name.strip_suffix(".jsonl") else {
            continue;
        };
        let count = std::fs::read_to_string(entry.path())
            .map(|t| t.lines().count().saturating_sub(1))
            .unwrap_or(0);
        let title = session_meta(dir, id)
            .and_then(|m| m.get("title").and_then(Json::as_str).map(str::to_string))
            .unwrap_or_else(|| "untitled".into());
        out.push((id.to_string(), title, count));
    }
    out.sort();
    out
}

fn fork_session(dir: &Path, id: &str, at: Option<usize>) -> Result<String> {
    let messages = load_messages(dir, id)?;
    let title = session_meta(dir, id)
        .and_then(|m| m.get("title").and_then(Json::as_str).map(str::to_string))
        .unwrap_or_else(|| "session".into());
    let new = create_session(dir, &format!("{title} (fork)"))?;
    for message in messages.iter().take(at.unwrap_or(usize::MAX)) {
        append_message(dir, &new, message)?;
    }
    Ok(new)
}

fn delete_session(dir: &Path, id: &str) -> Result<()> {
    let path = session_path(dir, id)?;
    std::fs::remove_file(path)?;
    Ok(())
}

// ------------------------------------------------------------------ tools

struct ToolCtx {
    engine: EngineConfig,
    workspace: PathBuf,
    dry_run: bool,
    yes: bool,
    mcp: Option<mcp::McpClient>,
}

fn tool(name: &str, description: &str, properties: Json, required: &[&str]) -> Json {
    obj(vec![
        ("type", Json::Str("function".into())),
        (
            "function",
            obj(vec![
                ("name", Json::Str(name.into())),
                ("description", Json::Str(description.into())),
                (
                    "parameters",
                    obj(vec![
                        ("type", Json::Str("object".into())),
                        ("properties", properties),
                        (
                            "required",
                            Json::Arr(required.iter().map(|r| Json::Str(r.to_string())).collect()),
                        ),
                        ("additionalProperties", Json::Bool(false)),
                    ]),
                ),
            ]),
        ),
    ])
}

fn str_prop() -> Json {
    obj(vec![("type", Json::Str("string".into()))])
}

fn tool_defs(mcp_tools: &[Json]) -> Vec<Json> {
    let mut out = vec![
        tool(
            "runtime_call",
            "Call the Anax engine API. Reads: GET /api/health, /api/state, /api/image, /api/methods, /api/ledger, /api/branch, /api/resource. Writes: POST /api/ask, /api/assimilate, /api/image/create, /api/image/save, /api/image/verify, /api/branch, /api/resource/admit.",
            obj(vec![
                (
                    "method",
                    obj(vec![
                        ("type", Json::Str("string".into())),
                        (
                            "enum",
                            Json::Arr(vec![Json::Str("GET".into()), Json::Str("POST".into())]),
                        ),
                    ]),
                ),
                ("path", str_prop()),
                ("body", obj(vec![("type", Json::Str("object".into()))])),
            ]),
            &["method", "path"],
        ),
        tool(
            "read_file",
            "Read a text file inside the workspace.",
            obj(vec![("path", str_prop())]),
            &["path"],
        ),
        tool(
            "list_files",
            "List files in the workspace, recursively and bounded.",
            obj(vec![("path", str_prop())]),
            &[],
        ),
        tool(
            "search_files",
            "Find files containing a literal (case-insensitive) pattern.",
            obj(vec![("pattern", str_prop()), ("path", str_prop())]),
            &["pattern"],
        ),
        tool(
            "write_file",
            "Write a text file inside the workspace (overwrites).",
            obj(vec![("path", str_prop()), ("content", str_prop())]),
            &["path", "content"],
        ),
        tool(
            "run_shell",
            "Run a shell command in the workspace (30 s limit).",
            obj(vec![("command", str_prop())]),
            &["command"],
        ),
        tool(
            "self_edit_file",
            "Edit a tracked, clean Rust source file in a git workspace: applies the edit, runs cargo test, and reverts via git checkout on failure. Refused unless the file is git-tracked and clean.",
            obj(vec![("path", str_prop()), ("content", str_prop())]),
            &["path", "content"],
        ),
    ];
    // MCP-provided tools (wiki search, fetch, domain list) appended last.
    for mt in mcp_tools {
        out.push(mcp::mcp_tool_def(mt));
    }
    out
}

fn classify(name: &str, args: &Json) -> ActionClass {
    match name {
        "read_file" | "list_files" | "search_files" => ActionClass::Read,
        "write_file" | "run_shell" | "self_edit_file" => ActionClass::Irreversible,
        "runtime_call" => {
            let method = args.get("method").and_then(Json::as_str).unwrap_or("GET");
            if method == "GET" {
                ActionClass::Read
            } else {
                let path = args.get("path").and_then(Json::as_str).unwrap_or("");
                let evict = path == "/api/branch"
                    && args
                        .get("body")
                        .and_then(|b| b.get("op"))
                        .and_then(Json::as_str)
                        == Some("evict");
                if path == "/api/image/open" || evict {
                    ActionClass::Irreversible
                } else {
                    ActionClass::Reversible
                }
            }
        }
        _ => {
            if mcp::is_mcp_tool(name) {
                ActionClass::Read
            } else {
                ActionClass::Irreversible
            }
        }
    }
}

fn approve(name: &str, args: &Json, class: ActionClass) -> bool {
    if !std::io::stdin().is_terminal() {
        eprintln!(
            "denied {class:?} tool {name}: no terminal to confirm (use --yes for reversible tools)"
        );
        return false;
    }
    dialoguer::Confirm::new()
        .with_prompt(format!("Run {class:?} tool {name}({args})?"))
        .default(false)
        .interact()
        .unwrap_or(false)
}

fn execute(name: &str, args: &Json, ctx: &mut ToolCtx) -> Result<String> {
    let class = classify(name, args);
    if ctx.dry_run {
        return Ok(format!("dry run: {name}({args}) not executed"));
    }
    // MCP-provided tools run through the stdio MCP server.
    if mcp::is_mcp_tool(name) {
        let mcp = ctx
            .mcp
            .as_mut()
            .ok_or_else(|| anyhow!("MCP client not available for {name}"))?;
        return mcp.call_tool(name, args);
    }
    match class {
        ActionClass::Read => {}
        ActionClass::Reversible if ctx.yes => {}
        ActionClass::Irreversible => {
            // --yes never covers irreversible tools.
            if !approve(name, args, class) {
                return Ok(format!("permission denied for {name}"));
            }
        }
        ActionClass::Reversible => {
            if !approve(name, args, class) {
                return Ok(format!("permission denied for {name}"));
            }
        }
    }
    run_tool(name, args, ctx)
}

/// The tool bodies, after the permission gate.
fn run_tool(name: &str, args: &Json, ctx: &mut ToolCtx) -> Result<String> {
    match name {
        "runtime_call" => {
            let method = args.get("method").and_then(Json::as_str).unwrap_or("GET");
            let path = args
                .get("path")
                .and_then(Json::as_str)
                .unwrap_or("/api/health");
            let body = args.get("body").cloned().unwrap_or(Json::Null);
            engine::request(&ctx.engine.socket, method, path, &body)
                .map(|v| v.to_string())
                .map_err(anyhow::Error::msg)
        }
        "read_file" => {
            let path = workspace_path(
                &ctx.workspace,
                args.get("path").and_then(Json::as_str).unwrap_or(""),
            )?;
            Ok(clip(&std::fs::read_to_string(path)?, 256 * 1024))
        }
        "list_files" => {
            let root = workspace_path(
                &ctx.workspace,
                args.get("path").and_then(Json::as_str).unwrap_or("."),
            )?;
            let mut out = Vec::new();
            walk(&root, &ctx.workspace, &mut out, 500, &|_| true)?;
            Ok(out.join("\n"))
        }
        "search_files" => {
            let pattern = args
                .get("pattern")
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_lowercase();
            if pattern.is_empty() {
                bail!("pattern is required");
            }
            let root = workspace_path(
                &ctx.workspace,
                args.get("path").and_then(Json::as_str).unwrap_or("."),
            )?;
            let mut files = Vec::new();
            walk(&root, &ctx.workspace, &mut files, 5000, &|_| true)?;
            let mut hits = Vec::new();
            for file in files {
                let path = ctx.workspace.join(&file);
                if std::fs::metadata(&path)
                    .map(|m| m.len())
                    .unwrap_or(u64::MAX)
                    > 512 * 1024
                {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                for (i, line) in text.lines().enumerate() {
                    if line.to_lowercase().contains(&pattern) {
                        hits.push(format!("{file}:{}: {}", i + 1, clip(line, 200)));
                        if hits.len() >= 100 {
                            return Ok(hits.join("\n"));
                        }
                    }
                }
            }
            Ok(hits.join("\n"))
        }
        "write_file" => {
            let path = workspace_path(
                &ctx.workspace,
                args.get("path").and_then(Json::as_str).unwrap_or(""),
            )?;
            let content = args.get("content").and_then(Json::as_str).unwrap_or("");
            std::fs::write(&path, content)?;
            Ok(format!(
                "wrote {} bytes to {}",
                content.len(),
                path.display()
            ))
        }
        "run_shell" => {
            let command = args.get("command").and_then(Json::as_str).unwrap_or("");
            let mut cmd = crate::platform::shell_command(command);
            let out = cmd.current_dir(&ctx.workspace).output()?;
            Ok(format!(
                "exit={} stdout={} stderr={}",
                out.status.code().unwrap_or(-1),
                clip(&String::from_utf8_lossy(&out.stdout), 64 * 1024),
                clip(&String::from_utf8_lossy(&out.stderr), 64 * 1024)
            ))
        }
        "self_edit_file" => {
            let rel = args.get("path").and_then(Json::as_str).unwrap_or("");
            let content = args.get("content").and_then(Json::as_str).unwrap_or("");
            self_edit_file(&ctx.workspace, rel, content)
        }
        other => Ok(format!("unknown tool {other}")),
    }
}

fn workspace_path(workspace: &Path, raw: &str) -> Result<PathBuf> {
    crate::engine::image::workspace_path(workspace, raw).map_err(|e| anyhow!("{}", e.message))
}

/// Git state of one workspace-relative path: (inside a work tree, tracked,
/// clean). Any git failure reads as `false` for that component.
fn git_path_state(workspace: &Path, rel: &str) -> (bool, bool, bool) {
    let git = |args: &[&str]| {
        Command::new("git")
            .arg("-C")
            .arg(workspace)
            .args(args)
            .output()
    };
    let inside = git(&["rev-parse", "--is-inside-work-tree"]).is_ok_and(|o| {
        o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "true"
    });
    if !inside {
        return (false, false, false);
    }
    let tracked = git(&["ls-files", "--error-unmatch", "--", rel])
        .is_ok_and(|o| o.status.success());
    let clean = git(&["status", "--porcelain", "--", rel])
        .is_ok_and(|o| o.status.success() && o.stdout.is_empty());
    (inside, tracked, clean)
}

fn git_revert(workspace: &Path, rel: &str) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(workspace)
        .args(["checkout", "--", rel])
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Gated self-edit loop (idea #17): edit a Rust source file only when git
/// can reverse it (tracked + clean, mirroring the engine's self-edit-check
/// `gitReversible` verdict), run `cargo test`, and revert via
/// `git checkout -- <path>` when the tests fail (or cannot run).
fn self_edit_file(workspace: &Path, rel_raw: &str, content: &str) -> Result<String> {
    let path = workspace_path(workspace, rel_raw)?;
    if path.extension().is_none_or(|e| e != "rs") {
        bail!("self_edit_file only edits Rust source (.rs): {rel_raw}");
    }
    let rel = path
        .strip_prefix(workspace)
        .unwrap_or(&path)
        .display()
        .to_string();
    let (inside, tracked, clean) = git_path_state(workspace, &rel);
    if !inside || !tracked || !clean {
        bail!(
            "self-edit refused for {rel}: gitReversible=false \
             (inside_work_tree={inside} tracked={tracked} clean={clean}); \
             commit the file in a git repo first"
        );
    }
    let original = std::fs::read_to_string(&path)?;
    if original == content {
        return Ok(format!(
            "self-edit no-op: {rel} already has the proposed content (tests not run)"
        ));
    }
    std::fs::write(&path, content)?;
    match Command::new("cargo")
        .arg("test")
        .current_dir(workspace)
        .output()
    {
        Ok(out) if out.status.success() => {
            Ok(format!("self-edit applied to {rel}; cargo test passed"))
        }
        Ok(out) => {
            let reverted = git_revert(workspace, &rel);
            let restored = std::fs::read_to_string(&path)
                .map(|s| s == original)
                .unwrap_or(false);
            bail!(
                "self-edit to {rel} FAILED cargo test (exit {}); \
                 reverted via git checkout (git_ok={reverted} restored={restored}):\n{}",
                out.status.code().unwrap_or(-1),
                clip(&String::from_utf8_lossy(&out.stderr), 4096)
            );
        }
        Err(e) => {
            let reverted = git_revert(workspace, &rel);
            bail!(
                "self-edit to {rel}: could not run cargo test ({e}); \
                 reverted via git checkout (git_ok={reverted})"
            );
        }
    }
}

fn walk(
    dir: &Path,
    root: &Path,
    out: &mut Vec<String>,
    limit: usize,
    keep: &dyn Fn(&Path) -> bool,
) -> Result<()> {
    if out.len() >= limit {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)?.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if matches!(name.as_str(), "node_modules" | ".git" | "target") {
            continue;
        }
        if path.is_dir() {
            walk(&path, root, out, limit, keep)?;
        } else if keep(&path) {
            out.push(
                path.strip_prefix(root)
                    .unwrap_or(&path)
                    .display()
                    .to_string(),
            );
        }
        if out.len() >= limit {
            return Ok(());
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ model

/// One streamed chat completion against an OpenAI-compatible endpoint.
/// `on_delta` receives assistant text as it arrives; tool-call fragments are
/// accumulated across chunks. curl is the HTTP client (the project's existing
/// pattern): the bearer key travels through curl's stdin config, never argv or
/// disk, and the request body goes through a private temp file.
fn complete_streaming(
    config: &Config,
    messages: &[Json],
    tools: &[Json],
    on_delta: &mut dyn FnMut(&str),
) -> Result<Json> {
    let url = format!(
        "{}/chat/completions",
        config.agent_base_url.trim_end_matches('/')
    );
    let body = obj(vec![
        ("model", Json::Str(config.agent_model.clone())),
        ("messages", Json::Arr(messages.to_vec())),
        ("tools", Json::Arr(tools.to_vec())),
        ("temperature", Json::Num(0.0)),
        ("stream", Json::Bool(true)),
    ]);
    let body_path = std::env::temp_dir().join(format!(
        "anax-agent-body-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&body_path, body.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&body_path, std::fs::Permissions::from_mode(0o600));
    }
    let mut child = Command::new("curl")
        .args([
            "-s",
            "-N",
            "-m",
            "180",
            &url,
            "-H",
            "Content-Type: application/json",
            "--data-binary",
            &format!("@{}", body_path.display()),
            "--config",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        let key = std::env::var(&config.agent_api_key_env).unwrap_or_default();
        if !key.is_empty() {
            let _ = stdin.write_all(crate::commands::feed::curl_config_header(&key).as_bytes());
        }
    }
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("curl gave no stdout"))?;
    let mut reader = std::io::BufReader::new(stdout);
    let mut line = String::new();
    let mut content = String::new();
    // index -> (id, name, arguments); fragments concatenate in arrival order.
    let mut calls: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
    loop {
        line.clear();
        if std::io::BufRead::read_line(&mut reader, &mut line)? == 0 {
            break;
        }
        let trimmed = line.trim();
        let Some(data) = trimmed.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data.is_empty() {
            continue;
        }
        if data == "[DONE]" {
            break;
        }
        let Ok(chunk) = Json::parse(data) else {
            continue;
        };
        if let Some(error) = chunk.get("error") {
            let _ = std::fs::remove_file(&body_path);
            bail!("provider error: {error}");
        }
        let Some(delta) = chunk
            .get("choices")
            .and_then(Json::as_array)
            .and_then(|choices| choices.first())
            .and_then(|choice| choice.get("delta"))
        else {
            continue;
        };
        if let Some(text) = delta.get("content").and_then(Json::as_str) {
            content.push_str(text);
            on_delta(text);
        }
        if let Some(tool_calls) = delta.get("tool_calls").and_then(Json::as_array) {
            for call in tool_calls {
                let index = call.get("index").and_then(Json::as_f64).unwrap_or(0.0) as usize;
                let entry =
                    calls
                        .entry(index)
                        .or_insert((String::new(), String::new(), String::new()));
                if let Some(id) = call.get("id").and_then(Json::as_str) {
                    entry.0 = id.to_string();
                }
                if let Some(function) = call.get("function") {
                    if let Some(name) = function.get("name").and_then(Json::as_str) {
                        entry.1.push_str(name);
                    }
                    if let Some(fragment) = function.get("arguments").and_then(Json::as_str) {
                        entry.2.push_str(fragment);
                    }
                }
            }
        }
    }
    let status = child.wait()?;
    let _ = std::fs::remove_file(&body_path);
    if !status.success() {
        bail!("curl exited {:?}", status.code());
    }
    let mut message = BTreeMap::new();
    message.insert("role".to_string(), Json::Str("assistant".into()));
    message.insert(
        "content".to_string(),
        if content.is_empty() {
            Json::Null
        } else {
            Json::Str(content)
        },
    );
    if !calls.is_empty() {
        message.insert(
            "tool_calls".to_string(),
            Json::Arr(
                calls
                    .into_iter()
                    .map(|(index, (id, name, arguments))| {
                        obj(vec![
                            (
                                "id",
                                Json::Str(if id.is_empty() {
                                    format!("call_{index}")
                                } else {
                                    id
                                }),
                            ),
                            ("type", Json::Str("function".into())),
                            (
                                "function",
                                obj(vec![
                                    ("name", Json::Str(name)),
                                    ("arguments", Json::Str(arguments)),
                                ]),
                            ),
                        ])
                    })
                    .collect(),
            ),
        );
    }
    Ok(Json::Obj(message))
}

// ---------------------------------------------------------------- commands

fn positional(args: &[String]) -> Vec<String> {
    const WITH_VALUE: [&str; 4] = ["--session", "--title", "--max-steps", "--socket"];
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        if WITH_VALUE.contains(&arg.as_str()) {
            i += 2;
            continue;
        }
        if arg.starts_with("--") {
            i += 1;
            continue;
        }
        out.push(arg.clone());
        i += 1;
    }
    out
}

pub fn chat(args: &[String]) -> Result<()> {
    let config = Config::load();
    let mut engine = config.engine();
    if let Some(socket) = crate::flag(args, "--socket") {
        engine.socket = PathBuf::from(socket);
    }
    let yes = args.iter().any(|a| a == "--yes");
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let max_steps: usize = crate::flag(args, "--max-steps")
        .and_then(|v| v.parse().ok())
        .unwrap_or(6);
    let mcp_enabled = args.iter().any(|a| a == "--mcp");
    let mut mcp_client: Option<mcp::McpClient> = None;
    let mut mcp_tool_defs: Vec<Json> = Vec::new();
    if mcp_enabled {
        match mcp::McpClient::spawn() {
            Ok(mut client) => {
                if client.initialize().is_ok() {
                    match client.list_tools() {
                        Ok(tools) => {
                            mcp_tool_defs = tools.iter().map(mcp::mcp_tool_def).collect();
                            mcp_client = Some(client);
                        }
                        Err(e) => eprintln!("mcp tools/list failed: {e}"),
                    }
                } else {
                    eprintln!("mcp initialize failed");
                }
            }
            Err(e) => eprintln!("mcp server unavailable (wiki tools disabled): {e}"),
        }
    }
    let all_tools = tool_defs(&mcp_tool_defs);
    let dir = sessions_dir();
    let title = crate::flag(args, "--title").unwrap_or("New session");
    let mut session = crate::flag(args, "--session").map(str::to_string);
    if session.is_none() || args.iter().any(|a| a == "--new") {
        session = Some(create_session(&dir, title)?);
    }
    let session = session.expect("session created above");
    let mut messages: Vec<Json> = vec![msg("system", SYSTEM)];
    messages.extend(load_messages(&dir, &session)?);
    let text = positional(args).join(" ");
    let mut ctx = ToolCtx {
        engine: engine.clone(),
        workspace: engine.workspace.clone(),
        dry_run,
        yes,
        mcp: mcp_client,
    };

    let turn = |messages: &mut Vec<Json>, text: &str, ctx: &mut ToolCtx| -> Result<()> {
        let user = msg("user", text);
        messages.push(user.clone());
        append_message(&dir, &session, &user)?;
        for _ in 0..max_steps {
            let mut printed = false;
            let reply = complete_streaming(&config, messages, &all_tools, &mut |delta| {
                print!("{delta}");
                let _ = std::io::stdout().flush();
                printed = true;
            })?;
            if printed {
                println!();
            }
            messages.push(reply.clone());
            append_message(&dir, &session, &reply)?;
            if let Some(content) = reply.get("content").and_then(Json::as_str)
                && !content.trim().is_empty()
            {
                println!("{content}");
            }
            let calls: Vec<Json> = reply
                .get("tool_calls")
                .and_then(Json::as_array)
                .map(|a| a.to_vec())
                .unwrap_or_default();
            if calls.is_empty() {
                return Ok(());
            }
            for call in calls {
                let name = call
                    .get("function")
                    .and_then(|f| f.get("name"))
                    .and_then(Json::as_str)
                    .unwrap_or("");
                let raw = call
                    .get("function")
                    .and_then(|f| f.get("arguments"))
                    .and_then(Json::as_str)
                    .unwrap_or("{}");
                let args_json = Json::parse(raw).unwrap_or(Json::Obj(BTreeMap::new()));
                println!("-> {name}({args_json})");
                let result =
                    execute(name, &args_json, ctx).unwrap_or_else(|e| format!("error: {e}"));
                println!("   {}", clip(&result.replace('\n', " "), 300));
                let tool_message = obj(vec![
                    ("role", Json::Str("tool".into())),
                    (
                        "tool_call_id",
                        call.get("id").cloned().unwrap_or(Json::Str("call".into())),
                    ),
                    ("content", Json::Str(result)),
                ]);
                messages.push(tool_message.clone());
                append_message(&dir, &session, &tool_message)?;
            }
        }
        eprintln!("stopped after {max_steps} steps");
        Ok(())
    };

    if !text.is_empty() {
        turn(&mut messages, &text, &mut ctx)?;
    } else {
        let stdin = std::io::stdin();
        loop {
            print!("you> ");
            std::io::stdout().flush()?;
            let mut line = String::new();
            if stdin.read_line(&mut line)? == 0 {
                break;
            }
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if matches!(line, "exit" | "quit") {
                break;
            }
            if let Err(e) = turn(&mut messages, line, &mut ctx) {
                eprintln!("error: {e}");
            }
        }
    }
    println!("session {session}");
    Ok(())
}

pub fn sessions(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str).unwrap_or("list") {
        "list" => {
            let dir = sessions_dir();
            let sessions = list_sessions(&dir);
            if sessions.is_empty() {
                println!("no sessions in {}", sessions_dir().display());
                return Ok(());
            }
            let mut table = comfy_table::Table::new();
            table.set_header(vec!["session", "messages", "title"]);
            for (id, title, count) in sessions {
                table.add_row(vec![id, count.to_string(), title]);
            }
            println!("{table}");
        }
        "show" => {
            let id = crate::flag(args, "--session").ok_or_else(|| anyhow!("--session required"))?;
            for message in load_messages(&sessions_dir(), id)? {
                let role = message.get("role").and_then(Json::as_str).unwrap_or("?");
                let content = message.get("content").and_then(Json::as_str).unwrap_or("");
                println!("[{role}] {content}");
                if let Some(calls) = message.get("tool_calls").and_then(Json::as_array) {
                    for call in calls {
                        println!(
                            "  -> {}",
                            call.get("function").cloned().unwrap_or(Json::Null)
                        );
                    }
                }
            }
        }
        "fork" => {
            let id = crate::flag(args, "--session").ok_or_else(|| anyhow!("--session required"))?;
            let at = crate::flag(args, "--at").and_then(|v| v.parse().ok());
            println!("{}", fork_session(&sessions_dir(), id, at)?);
        }
        "delete" => {
            let id = crate::flag(args, "--session").ok_or_else(|| anyhow!("--session required"))?;
            delete_session(&sessions_dir(), id)?;
            println!("deleted {id}");
        }
        other => bail!("unknown sessions command {other} (list|show|fork|delete)"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "anax-agent-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn session_create_append_fork_delete_roundtrip() {
        let dir = temp_dir("sessions");
        let id = create_session(&dir, "t").unwrap();
        append_message(&dir, &id, &msg("user", "hi")).unwrap();
        append_message(&dir, &id, &msg("assistant", "hello")).unwrap();
        assert_eq!(load_messages(&dir, &id).unwrap().len(), 2);
        let fork = fork_session(&dir, &id, Some(1)).unwrap();
        assert_eq!(load_messages(&dir, &fork).unwrap().len(), 1);
        assert!(list_sessions(&dir).iter().any(|(sid, _, _)| *sid == id));
        delete_session(&dir, &id).unwrap();
        assert!(load_messages(&dir, &id).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn classes_follow_the_gate() {
        assert_eq!(classify("read_file", &Json::Null), ActionClass::Read);
        assert_eq!(
            classify("write_file", &Json::Null),
            ActionClass::Irreversible
        );
        let get = Json::parse(r#"{"method":"GET","path":"/api/state"}"#).unwrap();
        assert_eq!(classify("runtime_call", &get), ActionClass::Read);
        let post = Json::parse(r#"{"method":"POST","path":"/api/ask"}"#).unwrap();
        assert_eq!(classify("runtime_call", &post), ActionClass::Reversible);
        let open = Json::parse(r#"{"method":"POST","path":"/api/image/open"}"#).unwrap();
        assert_eq!(classify("runtime_call", &open), ActionClass::Irreversible);
        let evict =
            Json::parse(r#"{"method":"POST","path":"/api/branch","body":{"op":"evict"}}"#).unwrap();
        assert_eq!(classify("runtime_call", &evict), ActionClass::Irreversible);
    }

    #[test]
    fn dry_run_executes_nothing() {
        let dir = temp_dir("dry");
        let mut ctx = ToolCtx {
            engine: EngineConfig::for_test(dir.clone()),
            workspace: dir.clone(),
            dry_run: true,
            yes: true,
            mcp: None,
        };
        let args = Json::parse(r#"{"path":"x.txt","content":"data"}"#).unwrap();
        let result = execute("write_file", &args, &mut ctx).unwrap();
        assert!(result.starts_with("dry run"));
        assert!(!dir.join("x.txt").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn file_tools_stay_inside_the_workspace() {
        let dir = temp_dir("sandbox");
        std::fs::create_dir_all(dir.join("a")).unwrap();
        let mut ctx = ToolCtx {
            engine: EngineConfig::for_test(dir.clone()),
            workspace: dir.clone(),
            dry_run: false,
            yes: true,
            mcp: None,
        };
        let ok = Json::parse(r#"{"path":"a/note.txt","content":"hi"}"#).unwrap();
        assert!(run_tool("write_file", &ok, &mut ctx).unwrap().contains("wrote"));
        let read = Json::parse(r#"{"path":"a/note.txt"}"#).unwrap();
        assert_eq!(run_tool("read_file", &read, &mut ctx).unwrap(), "hi");
        let escape = Json::parse(r#"{"path":"../outside.txt","content":"x"}"#).unwrap();
        assert!(run_tool("write_file", &escape, &mut ctx).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn fake_provider(chunks: Vec<&'static str>) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                .unwrap();
            let mut buf = [0u8; 65536];
            let n = stream.read(&mut buf).unwrap();
            let request = String::from_utf8_lossy(&buf[..n]).to_string();
            assert!(request.contains("POST /v1/chat/completions"), "{request}");
            let mut body = String::new();
            for chunk in chunks {
                body.push_str(&format!("data: {chunk}\n\n"));
            }
            body.push_str("data: [DONE]\n\n");
            let response = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
        });
        (format!("http://{addr}/v1"), handle)
    }

    fn config_for(url: String) -> Config {
        Config {
            agent_base_url: url,
            agent_api_key_env: "ANAX_TEST_UNSET_KEY".into(),
            ..Config::default()
        }
    }

    #[test]
    fn streams_content_deltas() {
        let (url, server) = fake_provider(vec![
            r#"{"choices":[{"delta":{"content":"hel"}}]}"#,
            r#"{"choices":[{"delta":{"content":"lo"}}]}"#,
        ]);
        let config = config_for(url);
        let mut seen = String::new();
        let reply = complete_streaming(&config, &[msg("user", "hi")], &[], &mut |delta| {
            seen.push_str(delta)
        })
        .unwrap();
        assert_eq!(seen, "hello", "deltas arrive as they stream");
        assert_eq!(reply.get("content").and_then(Json::as_str), Some("hello"));
        server.join().unwrap();
    }

    #[test]
    fn accumulates_tool_call_fragments() {
        let (url, server) = fake_provider(vec![
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"runtime_call","arguments":"{\"method\":\"GET\","}}]}}]}"#,
            r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"path\":\"/api/health\"}"}}]}}]}"#,
        ]);
        let config = config_for(url);
        let reply = complete_streaming(&config, &[msg("user", "go")], &[], &mut |_| {}).unwrap();
        let calls = reply.get("tool_calls").and_then(Json::as_array).unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].get("id").and_then(Json::as_str), Some("call_1"));
        assert_eq!(
            calls[0]
                .get("function")
                .and_then(|f| f.get("name"))
                .and_then(Json::as_str),
            Some("runtime_call")
        );
        let arguments = calls[0]
            .get("function")
            .and_then(|f| f.get("arguments"))
            .and_then(Json::as_str)
            .unwrap();
        let parsed = Json::parse(arguments).unwrap();
        assert_eq!(
            parsed.get("path").and_then(Json::as_str),
            Some("/api/health")
        );
        server.join().unwrap();
    }

    #[test]
    fn positional_skips_flag_values() {
        let args: Vec<String> = [
            "--session",
            "ses_1",
            "--yes",
            "hello",
            "world",
            "--max-steps",
            "3",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(positional(&args), vec!["hello", "world"]);
    }

    fn git_ok(dir: &Path, args: &[&str]) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .status()
            .is_ok_and(|s| s.success())
    }

    fn tooling_available() -> bool {
        Command::new("git")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
            && Command::new("cargo")
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
    }

    const FIXTURE_BEFORE: &str = "pub fn answer() -> u32 { 41 }\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn it_works() { assert_eq!(super::answer(), 41); }\n}\n";

    fn selfedit_repo(tag: &str) -> PathBuf {
        let dir = temp_dir(tag);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"selfedit-fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/lib.rs"), FIXTURE_BEFORE).unwrap();
        assert!(git_ok(&dir, &["init", "-q"]));
        assert!(git_ok(&dir, &["add", "-A"]));
        assert!(git_ok(
            &dir,
            &["-c", "user.email=a@b.c", "-c", "user.name=t", "commit", "-qm", "init"]
        ));
        dir
    }

    fn selfedit_ctx(dir: PathBuf) -> ToolCtx {
        ToolCtx {
            engine: EngineConfig::for_test(dir.clone()),
            workspace: dir,
            dry_run: false,
            yes: true,
            mcp: None,
        }
    }

    fn edit_args(content: &str) -> Json {
        obj(vec![
            ("path", Json::Str("src/lib.rs".into())),
            ("content", Json::Str(content.into())),
        ])
    }

    #[test]
    fn self_edit_applies_when_tests_pass() {
        if !tooling_available() {
            eprintln!("skip: git/cargo not found");
            return;
        }
        assert_eq!(
            classify("self_edit_file", &Json::Null),
            ActionClass::Irreversible
        );
        let dir = selfedit_repo("ok");
        let mut ctx = selfedit_ctx(dir.clone());
        let after = FIXTURE_BEFORE.replace("41", "42");
        let result = run_tool("self_edit_file", &edit_args(&after), &mut ctx).unwrap();
        assert!(result.contains("cargo test passed"), "{result}");
        let now = std::fs::read_to_string(dir.join("src/lib.rs")).unwrap();
        assert!(now.contains("42"), "edit kept: {now}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn self_edit_reverts_via_git_when_tests_fail() {
        if !tooling_available() {
            eprintln!("skip: git/cargo not found");
            return;
        }
        let dir = selfedit_repo("bad");
        let mut ctx = selfedit_ctx(dir.clone());
        // Breaks the fixture's own test (still expects 41).
        let broken = FIXTURE_BEFORE.replace(
            "pub fn answer() -> u32 { 41 }",
            "pub fn answer() -> u32 { 99 }",
        );
        let err = run_tool("self_edit_file", &edit_args(&broken), &mut ctx).unwrap_err();
        assert!(
            err.to_string().contains("reverted via git checkout"),
            "{err}"
        );
        let now = std::fs::read_to_string(dir.join("src/lib.rs")).unwrap();
        assert_eq!(now, FIXTURE_BEFORE, "git revert restored the original");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn self_edit_refused_without_git_or_for_non_source() {
        if !tooling_available() {
            eprintln!("skip: git/cargo not found");
            return;
        }
        // No git repo: gitReversible=false, file untouched.
        let dir = temp_dir("nogit");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), FIXTURE_BEFORE).unwrap();
        let mut ctx = selfedit_ctx(dir.clone());
        let err = run_tool(
            "self_edit_file",
            &edit_args(&FIXTURE_BEFORE.replace("41", "42")),
            &mut ctx,
        )
        .unwrap_err();
        assert!(err.to_string().contains("gitReversible=false"), "{err}");
        assert_eq!(
            std::fs::read_to_string(dir.join("src/lib.rs")).unwrap(),
            FIXTURE_BEFORE
        );
        // Non-.rs paths are refused even inside a repo.
        let repo = selfedit_repo("nonsource");
        let mut ctx = selfedit_ctx(repo.clone());
        let args = obj(vec![
            ("path", Json::Str("Cargo.toml".into())),
            ("content", Json::Str("x".into())),
        ]);
        let err = run_tool("self_edit_file", &args, &mut ctx).unwrap_err();
        assert!(err.to_string().contains(".rs"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&repo).unwrap();
    }
}
