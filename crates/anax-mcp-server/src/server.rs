//! Minimal MCP server over stdio (JSON-RPC 2.0, one message per line).
//!
//! Stdout carries only JSON-RPC responses. Logs go to stderr.

use crate::{fetch_page, search_wiki, WIKI_DOMAINS};
use anyhow::{Result, anyhow};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

const PROTOCOL_VERSION: &str = "2024-11-05";

pub fn run() -> Result<()> {
    let stdin = std::io::stdin();
    let mut lock = stdin.lock();
    let mut stdout = std::io::stdout();
    let mut line = String::new();
    loop {
        line.clear();
        if lock.read_line(&mut line)? == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(response) = handle(trimmed) {
            writeln!(stdout, "{response}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

/// Dispatch one JSON-RPC line. Returns None for notifications (no id) and
/// unparseable lines; callers must still respond to requests.
fn handle(line: &str) -> Option<String> {
    let req: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return None,
    };
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let id = req.get("id").cloned();
    let params = req.get("params").cloned().unwrap_or(json!({}));

    // Notifications have no id: MCP servers must not reply.
    let id = id?;

    let result: Result<Value, anyhow::Error> = match method {
        "initialize" => handle_initialize(),
        "initialized" => return None, // notification, no reply
        "tools/list" => handle_list_tools(),
        "tools/call" => handle_call_tools(&params),
        "ping" => Ok(json!({})),
        _ => Err(anyhow!("method not found: {method}")),
    };

    let msg = match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        Err(err) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32603, "message": err.to_string() }
        }),
    };
    Some(serde_json::to_string(&msg).unwrap())
}

fn handle_initialize() -> Result<Value> {
    Ok(json!({
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "anax-mcp-server", "version": "0.1.0" }
    }))
}

fn handle_list_tools() -> Result<Value> {
    Ok(json!({
        "tools": [
            {
                "name": "search_wiki",
                "description": "Search wiki and knowledge sites. Results limited to the allowed wiki domains; nothing else on the internet is reachable.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Search query" }
                    },
                    "required": ["query"],
                    "additionalProperties": false
                }
            },
            {
                "name": "fetch_wiki_page",
                "description": "Fetch and extract visible text from a single allowed wiki page URL.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "url": { "type": "string", "description": "Full http(s) URL on an allowed wiki domain" }
                    },
                    "required": ["url"],
                    "additionalProperties": false
                }
            },
            {
                "name": "list_wiki_domains",
                "description": "List the wiki domains the agent is allowed to access.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "required": [],
                    "additionalProperties": false
                }
            }
        ]
    }))
}

fn handle_call_tools(params: &Value) -> Result<Value> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let arguments = params
        .get("arguments")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let result = match name {
        "search_wiki" => {
            let query = arguments
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("");
            search_wiki(query)?
        }
        "fetch_wiki_page" => {
            let url = arguments.get("url").and_then(Value::as_str).unwrap_or("");
            fetch_page(url)?
        }
        "list_wiki_domains" => WIKI_DOMAINS.join("\n"),
        other => return Err(anyhow!("unknown tool {other}")),
    };
    Ok(json!({
        "content": [{ "type": "text", "text": result }]
    }))
}
