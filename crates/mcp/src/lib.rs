//! Read-only MCP server exposing the editor state to Claude.
//!
//! The editor serves MCP over streamable HTTP on 127.0.0.1 ([`serve_http`]); the
//! `lmueditor-mcp` binary is a stdio server for clients that start their own process, and
//! forwards to the editor (or answers `editor_not_running`).

pub mod render;
pub mod state;
pub mod tools;

use std::net::SocketAddr;

use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};

pub use state::{
    Command, Document, EditorState, ProjectState, Reply, ReplyReceiver, Shared, View, Waker,
    reply_channel, shared,
};
pub use tools::{Backend, LmuTools};
pub use tools::{
    AddRemarksArgs, BandArgs, CurveArgs, DrawArgs, DrawOpArgs, FillPieceArgs, FitLayerArgs,
    FolderArgs, GradientArgs, LayerArgs, LayerIdArgs, RemarkArgs, RemoveAnnotationsArgs,
    RemoveRemarksArgs, SetTemplateLayersArgs, StopArgs, UpdateLayerArgs, WarpArgs,
};

/// Port of the editor's MCP endpoint, overridable with `LMUEDITOR_MCP_PORT`.
pub fn port() -> u16 {
    std::env::var("LMUEDITOR_MCP_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(47821)
}

pub fn url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/mcp")
}

/// Running HTTP endpoint; dropping it does not stop the server (it lives as long as the app).
pub struct HttpServer {
    pub addr: SocketAddr,
}

/// Starts the MCP endpoint on 127.0.0.1 in a background thread with its own runtime.
/// Fails if the port is taken (another editor already running).
pub fn serve_http(shared: Shared, port: u16) -> std::io::Result<HttpServer> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", port))?;
    listener.set_nonblocking(true)?;
    let addr = listener.local_addr()?;
    std::thread::Builder::new()
        .name("mcp-http".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    tracing::error!(error = %e, "no runtime for the MCP server");
                    return;
                }
            };
            rt.block_on(async move {
                let service: StreamableHttpService<LmuTools, LocalSessionManager> =
                    StreamableHttpService::new(
                        move || Ok(LmuTools::new(Backend::Local(shared.clone()))),
                        Default::default(),
                        StreamableHttpServerConfig::default(),
                    );
                let router = axum::Router::new().nest_service("/mcp", service);
                let listener = match tokio::net::TcpListener::from_std(listener) {
                    Ok(l) => l,
                    Err(e) => {
                        tracing::error!(error = %e, "MCP listener");
                        return;
                    }
                };
                tracing::info!(%addr, "MCP server listening");
                if let Err(e) = axum::serve(listener, router).await {
                    tracing::error!(error = %e, "MCP server stopped");
                }
            });
        })?;
    Ok(HttpServer { addr })
}
