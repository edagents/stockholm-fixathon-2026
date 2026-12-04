use std::sync::Arc;

use boss::{Boss, INFO};
use ed_acp::{ServeOptions, cli};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("{} {}", INFO.name, INFO.version);
        return Ok(());
    }
    if args.iter().any(|a| a == "--list-models") {
        return cli::list_models(&INFO).await;
    }
    // Otherwise an ACP server on stdio: the evals and editors both launch it with `--acp`.
    cli::init_logging();
    let options = ServeOptions::from_env(&INFO);
    ed_acp::serve_stdio(Arc::new(Boss::from_env()), options).await?;
    Ok(())
}
