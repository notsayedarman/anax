//! MCP client: spawns `anax-mcp-server` over stdio, speaks JSON-RPC 2.0, and
//! converts its `tools/list` into the agent's tool definitions so the LLM can
//! call wiki search through the reversibility gate.

use anax_core::json::Json;
use anyhow::{Result, anyhow, bail};
use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::process::{Command, Stdio};

fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Obj(
        pairs
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect::<BTreeMap<String, Json>>(),
    )
}

/// Names of tools provided by the MCP server. The agent routes calls to these
/// through `McpClient`.
pub const MCP_TOOL_NAMES: &[&str] = &["search_wiki", "fetch_wiki_page", "list_wiki_domains"];

pub fn is_mcp_tool(name: &str) -> bool {
    MCP_TOOL_NAMES.contains(&name)
}

/// Located the MCP server binary: env override, sibling of the `anax` binary,
/// then PATH.
fn server_binary() -> String {
    if let Ok(p) = std::env::var("ANAX_MCP_SERVER") {
        return p;
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("anax-mcp-server");
        if sibling.exists() {
            return sibling.to_string_lossy().to_string();
        }
    }
    "anax-mcp-server".to_string()
}

pub struct McpClient {
    stdin: std::io::BufWriter<std::process::ChildStdin>,
    stdout: std::io::BufReader<std::process::ChildStdout>,
    #[allow(dead_code)]
    child: std::process::Child,
    next_id: u64,
}

impl McpClient {
    pub fn spawn() -> Result<Self> {
        let server = server_binary();
        let mut child = Command::new(&server)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| anyhow!("failed to spawn MCP server {server}: {e}"))?;
        let stdin = child.stdin.take().ok_or_else(|| anyhow!("MCP server gave no stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| anyhow!("MCP server gave no stdout"))?;
        Ok(Self {
            stdin: std::io::BufWriter::new(stdin),
            stdout: std::io::BufReader::new(stdout),
            child,
            next_id: 1,
        })
    }

    /// Send one JSON-RPC request and return the `result`.
    fn request(&mut self, method: &str, params: Json) -> Result<Json> {
        let id = self.next_id;
        self.next_id += 1;
        let req = obj(vec![
            ("jsonrpc", Json::Str("2.0".into())),
            ("id", Json::Num(id as f64)),
            ("method", Json::Str(method.into())),
            ("params", params),
        ]);
        writeln!(self.stdin, "{req}")?;
        self.stdin.flush()?;
        let mut line = String::new();
        if self.stdout.read_line(&mut line)? == 0 {
            bail!("MCP server closed stdout");
        }
        let resp: Json = Json::parse(line.trim())
            .map_err(|e| anyhow!("MCP server returned invalid JSON: {e}"))?;
        if let Some(err) = resp.get("error") {
            bail!("MCP error {method}: {err}");
        }
        Ok(resp
            .get("result")
            .cloned()
            .unwrap_or(obj(vec![])))
    }

    /// Handshake with the server.
    pub fn initialize(&mut self) -> Result<Json> {
        self.request(
            "initialize",
            obj(vec![
                ("protocolVersion", Json::Str("2024-11-05".into())),
                ("capabilities", obj(vec![])),
                ("clientInfo", obj(vec![("name", Json::Str("anax-cli".into()))])),
            ]),
        )
    }

    /// List the server's tools as raw MCP tool objects.
    pub fn list_tools(&mut self) -> Result<Vec<Json>> {
        let res = self.request("tools/list", obj(vec![]))?;
        let arr = res
            .get("tools")
            .and_then(Json::as_array)
            .unwrap_or(&[]);
        Ok(arr.to_vec())
    }

    /// Call one tool and return the concatenated text content.
    pub fn call_tool(&mut self, name: &str, arguments: &Json) -> Result<String> {
        let res = self.request(
            "tools/call",
            obj(vec![
                ("name", Json::Str(name.into())),
                ("arguments", arguments.clone()),
            ]),
        )?;
        let mut out = String::new();
        if let Some(content) = res.get("content").and_then(Json::as_array) {
            for item in content.iter() {
                if let Some(text) = item.get("text").and_then(Json::as_str) {
                    if !out.is_empty() {
                        out.push('\n');
                    }
                    out.push_str(text);
                }
            }
        }
        if out.is_empty() {
            Ok(format!("{name} returned no content"))
        } else {
            Ok(out)
        }
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Convert one MCP tool object into the agent's OpenAI-function tool JSON.
pub fn mcp_tool_def(mcp_tool: &Json) -> Json {
    let name = mcp_tool
        .get("name")
        .and_then(Json::as_str)
        .unwrap_or("")
        .to_string();
    let description = mcp_tool
        .get("description")
        .and_then(Json::as_str)
        .unwrap_or("")
        .to_string();
    let input_schema = mcp_tool.get("input_schema").cloned().unwrap_or(obj(vec![]));
    let properties = input_schema
        .get("properties")
        .and_then(Json::as_object)
        .cloned()
        .unwrap_or_default();
    let required = input_schema
        .get("required")
        .and_then(Json::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|r| r.as_str().map(|s| s.to_string()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let required_json: Vec<Json> = required.iter().map(|s| Json::Str(s.clone())).collect();
    obj(vec![
        ("type", Json::Str("function".into())),
        (
            "function",
            obj(vec![
                ("name", Json::Str(name)),
                ("description", Json::Str(description)),
                (
                    "parameters",
                    obj(vec![
                        ("type", Json::Str("object".into())),
                        ("properties", Json::Obj(properties)),
                        ("required", Json::Arr(required_json)),
                        ("additionalProperties", Json::Bool(false)),
                    ]),
                ),
            ]),
        ),
    ])
}
