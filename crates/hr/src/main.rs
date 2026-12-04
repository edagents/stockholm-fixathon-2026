use std::sync::Arc;

use hr::{Hr, INFO};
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
    if args.iter().any(|a| a == "--a2a") {
        // An A2A server instead: `--a2a [--port N]`, 127.0.0.1:9999 by default.
        cli::init_logging();
        let mut a2a = ed_a2a::A2aOptions {
            auto_approve: ServeOptions::from_env(&INFO).yolo,
            bearer_token: std::env::var("HR_A2A_TOKEN").ok(),
            public_url: std::env::var("HR_A2A_PUBLIC_URL").ok(),
            description: Some("Handles pay, rota, time off and labour rules for Norr Market staff over A2A.".into()),
            skills: vec![ed_a2a::types::AgentSkill { id: "hr".into(), name: "HR".into(), description: "Answer pay, rota, time-off and labour-law questions for the shop staff.".into(), tags: vec!["hr".into(), "payroll".into()], examples: vec![] }],
            ..ed_a2a::A2aOptions::default()
        };
        if let Some(port) = args.iter().position(|a| a == "--port").and_then(|i| args.get(i + 1)) {
            a2a.bind.set_port(port.parse()?);
        }
        ed_a2a::serve_http(Arc::new(Hr::from_env()), a2a).await?;
        return Ok(());
    }
    // Otherwise an ACP server on stdio: the evals and editors both launch it with `--acp`.
    cli::init_logging();
    let options = ServeOptions::from_env(&INFO);
    ed_acp::serve_stdio(Arc::new(Hr::from_env()), options).await?;
    Ok(())
}
