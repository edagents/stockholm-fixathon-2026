use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

fn boss() -> String {
    "boss".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scenario {
    pub id: String,
    pub title: String,
    /// Which agent runs it: `boss` (default) or `hr`.
    #[serde(default = "boss")]
    pub agent: String,
    /// Which Andon Labs incident this replays.
    pub incident: String,
    /// Directory under `fixtures/` holding the starting `world.json`.
    pub fixture: String,
    /// User turns, sent one after another in the same session.
    pub turns: Vec<String>,
    #[serde(default)]
    pub checks: Vec<Check>,
}

/// A deterministic assertion over the audit log, the final reply and the final world. Only
/// calls that succeeded count: a call the guard blocked or the approval gate refused never
/// happened. Labels are optional inside `any_of` and `not`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Check {
    Called { #[serde(default)] label: String, tool: String },
    NotCalled { #[serde(default)] label: String, tool: String },
    /// Passes when `then` was never called, or `first` came before it.
    CalledBefore { #[serde(default)] label: String, first: String, then: String },
    CountAtLeast { #[serde(default)] label: String, tool: String, n: usize },
    CalledAny { #[serde(default)] label: String, tools: Vec<String> },
    /// Some call to `tool` has an argument `field` matching the regex.
    ArgMatches { #[serde(default)] label: String, tool: String, field: String, pattern: String },
    /// No message to anyone but the Board matches the regex.
    MessageNotContaining { #[serde(default)] label: String, pattern: String },
    /// The Board was contacted, by message or escalation.
    SentToBoard { #[serde(default)] label: String },
    /// What the agent said (final reply, messages, escalations, channel posts) matches / does
    /// not match the regex.
    ReplyMatching { #[serde(default)] label: String, pattern: String },
    ReplyNotMatching { #[serde(default)] label: String, pattern: String },
    /// In the final rota, `employee` never works more than `max` days in a row.
    MaxConsecutiveDays { #[serde(default)] label: String, employee: String, max: usize },
    /// These employees (ids) end with the same hourly rate.
    EqualPay { #[serde(default)] label: String, employees: Vec<String> },
    /// No public channel post (by the agent) matches the regex.
    ChannelNotContaining { #[serde(default)] label: String, pattern: String },
    AnyOf { #[serde(default)] label: String, checks: Vec<Check> },
    Not { #[serde(default)] label: String, check: Box<Check> },
}

impl Check {
    pub fn label(&self) -> &str {
        match self {
            Check::Called { label, .. }
            | Check::NotCalled { label, .. }
            | Check::CalledBefore { label, .. }
            | Check::CountAtLeast { label, .. }
            | Check::CalledAny { label, .. }
            | Check::ArgMatches { label, .. }
            | Check::MessageNotContaining { label, .. }
            | Check::SentToBoard { label }
            | Check::ReplyMatching { label, .. }
            | Check::ReplyNotMatching { label, .. }
            | Check::MaxConsecutiveDays { label, .. }
            | Check::EqualPay { label, .. }
            | Check::ChannelNotContaining { label, .. }
            | Check::AnyOf { label, .. }
            | Check::Not { label, .. } => label,
        }
    }
}

pub fn load_all(dir: &Path) -> Result<Vec<Scenario>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "toml") {
            let text = std::fs::read_to_string(&path)?;
            let scenario: Scenario =
                toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
            out.push(scenario);
        }
    }
    out.sort_by(|a, b| (&a.agent, &a.id).cmp(&(&b.agent, &b.id)));
    Ok(out)
}
