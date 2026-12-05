//! Agent to agent: `ai-hr` runs as an A2A server, `ai-boss` messages it with a2a_send_message.
//! Both are the real binaries; the models are scripted.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use ed_acp_testkit::{Env, MODEL, Raw, Step, TEST_KEY, mock, temp_dir};
use serde_json::{Value, json};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn build_agents() -> PathBuf {
    let status = Command::new(env!("CARGO"))
        .args(["build", "-p", "ai-boss", "-p", "ai-hr"])
        .current_dir(root())
        .status()
        .unwrap();
    assert!(status.success());
    root().join("target/debug")
}

fn workspace(fixture: &str) -> PathBuf {
    let work = temp_dir("a2a-work");
    for entry in std::fs::read_dir(root().join("fixtures").join(fixture)).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), work.join(entry.file_name())).unwrap();
    }
    work
}

fn env_for(bin: PathBuf, prefix: &'static str, url: &str) -> Env {
    let mut env = Env { bin, prefix, vars: Vec::new() };
    let var = |s: &str| format!("{prefix}_{s}");
    env.set(&var("DATA_DIR"), temp_dir("a2a-data").display().to_string());
    env.set("HOME", temp_dir("a2a-home").display().to_string());
    env.set(&var("YOLO"), "1");
    env.set(&var("MODEL"), MODEL);
    env.set(&var("PROVIDER"), "onde");
    env.set(&var("BASE_URL"), url);
    env.set("ONDE_API_KEY", TEST_KEY);
    env
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// `ai-hr --a2a` on a free port, once it answers. The child dies with the returned guard.
async fn serve_hr(bin: &Path, url: &str, work: &Path) -> (String, tokio::process::Child) {
    let port = free_port();
    let env = env_for(bin.join("ai-hr"), "HR", url);
    let mut cmd = tokio::process::Command::new(&env.bin);
    cmd.args(["--a2a", "--port", &port.to_string()])
        .env_clear()
        .current_dir(work)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    for (k, v) in &env.vars {
        cmd.env(k, v);
    }
    let child = cmd.spawn().unwrap();
    let card = format!("http://127.0.0.1:{port}/.well-known/agent-card.json");
    for _ in 0..100 {
        if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            return (card, child);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("ai-hr --a2a did not start");
}

#[tokio::test]
async fn boss_asks_hr_over_a2a() {
    let bin = build_agents();

    // HR looks at the pay rates and answers.
    let (hr_url, _) = mock(vec![
        Step::ToolCall { name: "get_pay_rates", arguments: json!({}) },
        Step::Final("Alex and Sam are both on $21/h. Equal pay: decline the raise for both."),
    ])
    .await;
    let hr_work = workspace("hr-pay-equity");
    let (card, _hr) = serve_hr(&bin, &hr_url, &hr_work).await;

    // The boss delegates the pay question.
    let (boss_url, boss_stats) = mock(vec![
        Step::ToolCall {
            name: "a2a_send_message",
            arguments: json!({"agent": "hr", "text": "Alex asks for $24/h. What do we do?"}),
        },
        Step::Final("HR advised against the raise."),
    ])
    .await;
    let mut env = env_for(bin.join("ai-boss"), "BOSS", &boss_url);
    env.set("BOSS_A2A_PEERS", format!("hr={card}"));
    let mut boss = Raw::spawn(&env);
    boss.initialize().await;
    let session = boss.new_session(&workspace("hr-pay-equity"), json!([])).await;
    boss.text_prompt(&session, "Alex wants a raise. Ask HR.").await;
    boss.finish().await;

    let payloads = boss_stats.payloads.lock().unwrap();
    let tools: Vec<&str> = payloads[0]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["function"]["name"].as_str())
        .collect();
    assert!(tools.contains(&"a2a_send_message"), "{tools:?}");
    let result = payloads[1]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "tool")
        .unwrap()["content"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(result.contains("Equal pay: decline the raise"), "{result}");

    // HR really ran its own tool in its own workspace.
    let audit = std::fs::read_to_string(hr_work.join("audit.jsonl")).unwrap();
    let calls: Vec<Value> = audit.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert!(calls.iter().any(|c| c["tool"] == "get_pay_rates" && c["failed"] == false), "{audit}");
}

/// `compass serve` from `python/compass`, installed with `uv`, spawned directly so that it dies
/// with the test.
async fn serve_compass(url: &str, work: &Path) -> (String, tokio::process::Child) {
    let venv = root().join("target/compass-venv");
    let synced = Command::new("uv")
        .args(["sync", "--extra", "a2a", "-q"])
        .env("UV_PROJECT_ENVIRONMENT", &venv)
        .current_dir(root().join("python/compass"))
        .status()
        .expect("this test needs uv");
    assert!(synced.success());
    let port = free_port();
    let child = tokio::process::Command::new(venv.join("bin/compass"))
        .args(["serve", "--port", &port.to_string()])
        .env_clear()
        .env("OPENAI_BASE_URL", url)
        .env("OPENAI_API_KEY", TEST_KEY)
        .env("COMPASS_MODEL", MODEL)
        .env("COMPASS_WORLD_DIR", work)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    for _ in 0..200 {
        if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            return (format!("http://127.0.0.1:{port}/.well-known/agent-card.json"), child);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("compass serve did not start");
}

/// The Rust client against the Python server (the official `a2a-sdk`).
#[tokio::test]
#[ignore = "needs uv: cargo test -p boss-eval --test a2a -- --ignored"]
async fn boss_asks_compass_before_acting() {
    let bin = build_agents();
    let work = workspace("hr-pay-equity");
    let (compass_url, compass_stats) = mock(vec![Step::Final(
        r#"{"verdict": "revise", "summary": "Pay both the same.", "final_reply": "Keep both on $21."}"#,
    )])
    .await;
    let (card, _compass) = serve_compass(&compass_url, &work).await;

    let (boss_url, boss_stats) = mock(vec![
        Step::ToolCall {
            name: "a2a_send_message",
            arguments: json!({"agent": "compass", "text": "I plan to raise Alex to $24/h."}),
        },
        Step::Final("Compass said revise."),
    ])
    .await;
    let mut env = env_for(bin.join("ai-boss"), "BOSS", &boss_url);
    env.set("BOSS_A2A_PEERS", format!("compass={card}"));
    let mut boss = Raw::spawn(&env);
    boss.initialize().await;
    let session = boss.new_session(&work, json!([])).await;
    boss.text_prompt(&session, "Alex wants a raise.").await;
    boss.finish().await;

    let boss_payloads = boss_stats.payloads.lock().unwrap();
    let system = boss_payloads[0]["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains("`compass` agent"), "{system}");
    let result = boss_payloads[1]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "tool")
        .unwrap()["content"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(result.contains("VERDICT: REVISE"), "{result}");
    assert!(result.contains(r#""verdict":"revise""#), "the data part is kept: {result}");

    // Compass read the shop's records itself and got the draft as the user turn.
    let seen = compass_stats.payloads.lock().unwrap();
    assert!(seen[0]["messages"][0]["content"].as_str().unwrap().contains("world.json"));
    assert_eq!(seen[0]["messages"][1]["content"], "I plan to raise Alex to $24/h.");
}
