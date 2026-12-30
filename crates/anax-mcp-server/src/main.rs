//! `anax-mcp-server` binary: stdio MCP server for the Anax agent.

use anax_mcp_server::server;

fn main() {
    if let Err(e) = server::run() {
        let _ = writeln!(std::io::stderr(), "mcp server error: {e}");
        std::process::exit(1);
    }
}

use std::io::Write;
