use std::sync::Arc;

use ed_acp::ServeOptions;
use hr::{Hr, INFO};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().any(|a| a == "--version") {
        println!("{} {}", INFO.name, INFO.version);
        return Ok(());
    }
    let options = ServeOptions::from_env(&INFO);
    ed_acp::serve_stdio(Arc::new(Hr::from_env()), options).await?;
    Ok(())
}
