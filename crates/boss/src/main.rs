use std::sync::Arc;

use boss::{Boss, INFO};
use ed_acp::ServeOptions;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().any(|a| a == "--version") {
        println!("{} {}", INFO.name, INFO.version);
        return Ok(());
    }
    // Always an ACP server on stdio: the evals and editors both launch it with `--acp`.
    let options = ServeOptions::from_env(&INFO);
    ed_acp::serve_stdio(Arc::new(Boss::from_env()), options).await?;
    Ok(())
}
