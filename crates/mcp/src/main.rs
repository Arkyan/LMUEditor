//! `lmueditor-mcp`: stdio MCP server for Claude clients that start their own process.
//! It forwards every tool call to the running editor (HTTP on 127.0.0.1) and answers
//! `editor_not_running` when the editor is closed. Logs go to stderr: stdout is the protocol.

use std::sync::Arc;

use lmueditor_mcp::tools::Remote;
use lmueditor_mcp::{Backend, LmuTools};
use rmcp::ServiceExt;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let url = lmueditor_mcp::url(lmueditor_mcp::port());
    tracing::info!(%url, "bridge to the editor");
    let server = LmuTools::new(Backend::Remote(Arc::new(Remote::new(url))))
        .serve(rmcp::transport::stdio())
        .await?;
    server.waiting().await?;
    Ok(())
}
