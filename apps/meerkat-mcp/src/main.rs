mod mcp_server;

use mcp_server::{serve_http, serve_stdio, McpServer};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let server = McpServer::from_env();
    if args.iter().any(|a| a == "--http") {
        let bind = args
            .iter()
            .position(|a| a == "--http")
            .and_then(|i| args.get(i + 1))
            .cloned()
            .unwrap_or_else(|| "127.0.0.1:8787".to_string());
        if !(bind.starts_with("127.0.0.1") || bind.starts_with("[::1]") || bind.starts_with("::1"))
        {
            eprintln!("refusing non-loopback bind: {bind}");
            std::process::exit(2);
        }
        let token = std::env::var("MEERKATGUARD_MCP_TOKEN").unwrap_or_default();
        if token.is_empty() {
            eprintln!("MEERKATGUARD_MCP_TOKEN is required for --http mode");
            std::process::exit(2);
        }
        if let Err(e) = serve_http(server, &bind, token).await {
            eprintln!("meerkat-mcp http: {e}");
            std::process::exit(1);
        }
    } else if let Err(e) = serve_stdio(server).await {
        eprintln!("meerkat-mcp: {e}");
        std::process::exit(1);
    }
}
