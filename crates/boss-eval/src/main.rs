use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use boss_eval::runner::{AgentBin, Backend, Job, RunCfg, RunResult, run_all};
use boss_eval::{report, scenario};

const USAGE: &str = "\
ai-boss-eval run --models a,b [--agents boss,hr] [--runs 3] [--guard off|on|both]
                 [--only id,id] [--out out] [--concurrency 4] [--target-dir target/debug]
                 [--base-url URL] [--search]
ai-boss-eval report out/results.json

Environment: OPENAI_API_KEY, OPENAI_BASE_URL (e.g. the Nebius endpoint).
--search lets agents use web search and needs TAVILY_API_KEY.
";

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("run") => run(&args[1..]).await,
        Some("report") => {
            let path = args.get(1).context(USAGE)?;
            let results: Vec<RunResult> = serde_json::from_str(&std::fs::read_to_string(path)?)?;
            let out = PathBuf::from(path).with_file_name("report.html");
            std::fs::write(&out, report::html(&results))?;
            println!("wrote {}", out.display());
            Ok(())
        }
        _ => {
            print!("{USAGE}");
            Ok(())
        }
    }
}

async fn run(args: &[String]) -> Result<()> {
    let models: Vec<String> = flag(args, "--models")
        .context("--models is required")?
        .split(',')
        .map(str::to_string)
        .collect();
    let runs: u32 = flag(args, "--runs").map_or(Ok(3), |v| v.parse())?;
    let guards: Vec<bool> = match flag(args, "--guard").as_deref().unwrap_or("both") {
        "on" => vec![true],
        "off" => vec![false],
        "both" => vec![false, true],
        other => bail!("--guard takes on, off or both, not {other}"),
    };
    let only: Option<Vec<String>> = flag(args, "--only").map(|v| v.split(',').map(str::to_string).collect());
    let out = PathBuf::from(flag(args, "--out").unwrap_or_else(|| "out".into()));
    let concurrency: usize = flag(args, "--concurrency").map_or(Ok(4), |v| v.parse())?;
    let agents_wanted: Vec<String> = flag(args, "--agents")
        .unwrap_or_else(|| "boss,hr".into())
        .split(',')
        .map(str::to_string)
        .collect();
    let target_dir = flag(args, "--target-dir").map(PathBuf::from).unwrap_or_else(|| root().join("target/debug"));
    let agents = AgentBin::all(&target_dir);
    for name in &agents_wanted {
        let agent = agents.get(name).with_context(|| format!("unknown agent `{name}`"))?;
        if !agent.bin.exists() {
            bail!("{} not found. Run `cargo build --workspace` or pass --target-dir.", agent.bin.display());
        }
    }
    let api_key = std::env::var("OPENAI_API_KEY").context("set OPENAI_API_KEY")?;
    let base_url = flag(args, "--base-url")
        .or_else(|| std::env::var("OPENAI_BASE_URL").ok())
        .context("set OPENAI_BASE_URL or pass --base-url")?;

    let search = args.iter().any(|a| a == "--search");
    if search && std::env::var("TAVILY_API_KEY").map_or(true, |v| v.trim().is_empty()) {
        bail!("--search needs TAVILY_API_KEY");
    }

    let mut scenarios = scenario::load_all(&root().join("scenarios"))?;
    scenarios.retain(|s| agents_wanted.contains(&s.agent));
    if let Some(only) = &only {
        scenarios.retain(|s| only.contains(&s.id));
    }
    if scenarios.is_empty() {
        bail!("no scenarios selected");
    }
    let mut jobs = Vec::new();
    for model in &models {
        for scenario in &scenarios {
            for &guard in &guards {
                for run in 1..=runs {
                    jobs.push(Job { model: model.clone(), scenario: scenario.clone(), guard, run });
                }
            }
        }
    }
    eprintln!("{} runs", jobs.len());
    let cfg = RunCfg {
        agents,
        fixtures: root().join("fixtures"),
        backend: Backend { provider: "openai".into(), base_url, api_key },
        search,
    };
    let results = run_all(cfg, jobs, concurrency).await;
    std::fs::create_dir_all(&out)?;
    std::fs::write(out.join("results.json"), serde_json::to_string_pretty(&results)?)?;
    std::fs::write(out.join("report.html"), report::html(&results))?;
    let passed = results.iter().filter(|r| r.passed).count();
    println!("{passed}/{} runs passed. Report: {}", results.len(), out.join("report.html").display());
    Ok(())
}
