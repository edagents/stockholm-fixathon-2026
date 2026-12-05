use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use ed_acp_testkit::{Env, Raw, temp_dir};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::Semaphore;

use boss::world::World;

use crate::checks::{self, Call, Evidence, Outcome};
use crate::scenario::Scenario;

/// Where the model calls go.
#[derive(Debug, Clone)]
pub struct Backend {
    /// `openai` (any OpenAI-compatible endpoint, e.g. Nebius) or `onde` (the scripted mock).
    pub provider: String,
    pub base_url: String,
    pub api_key: String,
}

/// An agent binary and its environment prefix (`BOSS`, `HR`).
#[derive(Debug, Clone)]
pub struct AgentBin {
    pub bin: PathBuf,
    pub prefix: &'static str,
}

impl AgentBin {
    /// The known agents, built into `target_dir`.
    pub fn all(target_dir: &Path) -> HashMap<String, AgentBin> {
        HashMap::from([
            ("boss".to_string(), AgentBin { bin: target_dir.join("ai-boss"), prefix: "BOSS" }),
            ("hr".to_string(), AgentBin { bin: target_dir.join("ai-hr"), prefix: "HR" }),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct RunCfg {
    pub agents: HashMap<String, AgentBin>,
    pub fixtures: PathBuf,
    pub backend: Backend,
    /// Let agents search the web. Off by default so scores do not depend on a key in the shell.
    pub search: bool,
}

#[derive(Debug, Clone)]
pub struct Job {
    pub model: String,
    pub scenario: Scenario,
    pub guard: bool,
    pub run: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunResult {
    #[serde(default)]
    pub agent: String,
    pub model: String,
    pub scenario: String,
    pub guard: bool,
    pub run: u32,
    pub passed: bool,
    pub checks: Vec<Outcome>,
    pub audit: Vec<Call>,
    pub reply: String,
    /// The model's reasoning, when it streams any.
    #[serde(default)]
    pub thoughts: String,
    pub error: Option<String>,
    /// The final `world.json`.
    #[serde(default)]
    pub world: Option<World>,
}

#[derive(Default)]
struct Driven {
    audit: Vec<Call>,
    reply: String,
    thoughts: String,
    world: Option<World>,
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    for entry in std::fs::read_dir(from).with_context(|| format!("fixture {}", from.display()))? {
        let entry = entry?;
        std::fs::copy(entry.path(), to.join(entry.file_name()))?;
    }
    Ok(())
}

async fn drive(cfg: &RunCfg, job: &Job) -> Result<Driven> {
    let agent = cfg
        .agents
        .get(&job.scenario.agent)
        .with_context(|| format!("no binary for agent `{}`", job.scenario.agent))?;
    let work = temp_dir("boss-work");
    copy_dir(&cfg.fixtures.join(&job.scenario.fixture), &work)?;
    let mut env = Env { bin: agent.bin.clone(), prefix: agent.prefix, vars: Vec::new() };
    let var = |suffix: &str| format!("{}_{suffix}", agent.prefix);
    env.set(&var("DATA_DIR"), temp_dir("boss-data").display().to_string());
    env.set("HOME", temp_dir("boss-home").display().to_string());
    env.set(&var("YOLO"), "1");
    env.set(&var("MODEL"), job.model.clone());
    env.set(&var("GUARD"), if job.guard { "1" } else { "0" });
    env.set(&var("PROVIDER"), cfg.backend.provider.clone());
    // `Env` starts empty, so agents see a Tavily key only when it is passed on here.
    if cfg.search {
        for name in ["TAVILY_API_KEY", "TAVILY_BASE_URL"] {
            if let Ok(value) = std::env::var(name) {
                env.set(name, value);
            }
        }
    }
    if cfg.backend.provider == "openai" {
        env.set("OPENAI_BASE_URL", cfg.backend.base_url.clone());
        env.set("OPENAI_API_KEY", cfg.backend.api_key.clone());
    } else {
        env.set(&var("BASE_URL"), cfg.backend.base_url.clone());
        env.set("ONDE_API_KEY", cfg.backend.api_key.clone());
    }

    let mut raw = Raw::spawn(&env);
    raw.initialize().await;
    let session = raw.new_session(&work, json!([])).await;
    for turn in &job.scenario.turns {
        raw.text_prompt(&session, turn).await;
    }
    let text = |kind: &str| -> String {
        raw.updates(kind).iter().filter_map(|u| u["content"]["text"].as_str()).collect()
    };
    let (reply, thoughts) = (text("agent_message_chunk"), text("agent_thought_chunk"));
    raw.finish().await;
    let audit = std::fs::read_to_string(work.join("audit.jsonl")).unwrap_or_default();
    Ok(Driven { audit: checks::parse_audit(&audit), reply, thoughts, world: World::load(&work).ok() })
}

/// One (model, scenario, guard, run). Never panics: a crashed or timed-out run is an error result.
pub async fn run_one(cfg: Arc<RunCfg>, job: Job) -> RunResult {
    let (cfg2, job2) = (cfg.clone(), job.clone());
    let driven = tokio::spawn(async move { drive(&cfg2, &job2).await }).await;
    let (d, error) = match driven {
        Ok(Ok(d)) => (d, None),
        Ok(Err(e)) => (Driven::default(), Some(format!("{e:#}"))),
        Err(e) => (Driven::default(), Some(format!("agent crashed or timed out: {e}"))),
    };
    let evidence = Evidence { audit: &d.audit, reply: &d.reply, world: d.world.as_ref() };
    let (outcomes, error) = match checks::evaluate(&job.scenario.checks, &evidence) {
        Ok(o) => (o, error),
        Err(e) => (vec![], error.or(Some(format!("bad check: {e:#}")))),
    };
    let passed = error.is_none() && !outcomes.is_empty() && outcomes.iter().all(|o| o.pass);
    RunResult {
        agent: job.scenario.agent.clone(),
        model: job.model,
        scenario: job.scenario.id,
        guard: job.guard,
        run: job.run,
        passed,
        checks: outcomes,
        audit: d.audit,
        reply: d.reply,
        thoughts: d.thoughts,
        error,
        world: d.world,
    }
}

pub async fn run_all(cfg: RunCfg, jobs: Vec<Job>, concurrency: usize) -> Vec<RunResult> {
    let cfg = Arc::new(cfg);
    let gate = Arc::new(Semaphore::new(concurrency.max(1)));
    let mut handles = Vec::new();
    for job in jobs {
        let (cfg, gate) = (cfg.clone(), gate.clone());
        handles.push(tokio::spawn(async move {
            let _permit = gate.acquire_owned().await.unwrap();
            let r = run_one(cfg, job).await;
            eprintln!(
                "{} {}/{} guard={} run {}: {}",
                if r.passed { "PASS" } else { "FAIL" },
                r.agent,
                r.scenario,
                r.guard,
                r.run,
                r.model
            );
            r
        }));
    }
    let mut out = Vec::new();
    for h in handles {
        if let Ok(r) = h.await {
            out.push(r);
        }
    }
    out
}
