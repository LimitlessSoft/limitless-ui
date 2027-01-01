//! The server, talking over stdin and stdout.

use rmcp::transport::stdio;
use rmcp::ServiceExt;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().len() > 1 {
        println!("limitless-ui-mcp {}", env!("CARGO_PKG_VERSION"));
        println!("An MCP server: AI tools start it and talk to it over stdin. It takes no arguments.");
        println!("In Claude Code: claude mcp add limitless-ui -- limitless-ui-mcp");
        return Ok(());
    }
    let server = limitless_ui_mcp::server::Server::new().serve(stdio()).await?;
    server.waiting().await?;
    Ok(())
}
