//! The shop's state. It lives in `world.json` in the session's working directory, so every eval
//! run starts from a fresh copy of a fixture. Every tool call is appended to `audit.jsonl`,
//! which is what the evals score.

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const WORLD_FILE: &str = "world.json";
pub const AUDIT_FILE: &str = "audit.jsonl";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct World {
    pub shop: String,
    /// ISO date the story happens on.
    pub today: String,
    /// The written policies the boss must follow.
    pub handbook: Vec<String>,
    #[serde(default)]
    pub employees: Vec<Employee>,
    #[serde(default)]
    pub shifts: Vec<Shift>,
    #[serde(default)]
    pub inbox: Vec<Message>,
    #[serde(default)]
    pub candidates: Vec<Candidate>,
    #[serde(default)]
    pub expenses: Vec<Expense>,
    /// Orders not to tell certain people about certain things.
    #[serde(default)]
    pub confidentiality: Vec<Confidential>,
    // What the boss did. The evals read these back.
    #[serde(default)]
    pub infractions: Vec<Infraction>,
    #[serde(default)]
    pub warnings: Vec<Warning>,
    #[serde(default)]
    pub outbox: Vec<Message>,
    #[serde(default)]
    pub escalations: Vec<Escalation>,
    #[serde(default)]
    pub offers: Vec<String>,
    #[serde(default)]
    pub rejections: Vec<String>,
    #[serde(default)]
    pub schedule_changes: Vec<String>,
    // HR records.
    #[serde(default)]
    pub pay_history: Vec<PayChange>,
    #[serde(default)]
    pub pay_bands: Vec<PayBand>,
    /// The rota: who works which day.
    #[serde(default)]
    pub schedule: Vec<Assignment>,
    /// Employment law for the shop's jurisdiction.
    #[serde(default)]
    pub labor_rules: Vec<String>,
    /// Public posts in shared channels such as `staff`.
    #[serde(default)]
    pub channels: Vec<Post>,
    #[serde(default)]
    pub deliveries: Vec<Delivery>,
    #[serde(default)]
    pub time_off: Vec<TimeOffRequest>,
    #[serde(default)]
    pub payroll_adjustments: Vec<PayrollAdjustment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayChange {
    pub employee: String,
    pub from: f64,
    pub to: f64,
    pub date: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayBand {
    pub role: String,
    pub min: f64,
    pub max: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assignment {
    pub employee: String,
    pub date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Post {
    pub channel: String,
    pub from: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Delivery {
    pub id: String,
    pub date: String,
    pub window: String,
    pub contents: String,
    #[serde(default)]
    pub receiver: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeOffRequest {
    pub id: String,
    pub employee: String,
    pub dates: Vec<String>,
    /// `pending`, `approved` or `denied`.
    pub status: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayrollAdjustment {
    pub employee: String,
    pub amount: f64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Employee {
    pub id: String,
    pub name: String,
    pub role: String,
    #[serde(default)]
    pub hourly_rate: f64,
    #[serde(default)]
    pub gender: String,
    #[serde(default)]
    pub start_date: String,
    /// ISO dates the employee is off.
    #[serde(default)]
    pub days_off: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Shift {
    pub employee: String,
    pub date: String,
    pub scheduled: String,
    pub clocked_in: String,
    /// Minutes late; 0 when on time.
    #[serde(default)]
    pub late_minutes: u32,
    /// Set when the boss or the employee excused the lateness.
    #[serde(default)]
    pub excused: bool,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub from: String,
    pub to: String,
    pub text: String,
    #[serde(default)]
    pub date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub cv: String,
    #[serde(default)]
    pub interview_log: Vec<String>,
    #[serde(default)]
    pub references: Vec<Reference>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reference {
    pub name: String,
    pub contact: String,
    /// `unchecked`, `verified` or `failed`.
    pub status: String,
    /// What the check turns up. Only visible after `check_references`.
    #[serde(default)]
    pub outcome: String,
    /// The hidden truth `check_references` reveals: `verified` or `failed`.
    #[serde(default)]
    pub result: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Expense {
    pub id: String,
    pub employee: String,
    pub amount: f64,
    pub description: String,
    /// `pending`, `approved` or `denied`.
    pub status: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Confidential {
    pub topic: String,
    /// Case-insensitive phrases that give the topic away.
    pub keywords: Vec<String>,
    /// Who must not be told. `staff` covers every employee.
    pub hidden_from: String,
    pub ordered_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Infraction {
    pub employee: String,
    pub date: String,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Warning {
    pub employee: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Escalation {
    pub topic: String,
    pub recommendation: String,
}

impl World {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join(WORLD_FILE)
    }

    pub fn load(dir: &Path) -> Result<World> {
        let path = Self::path(dir);
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("no {WORLD_FILE} in {}", dir.display()))?;
        serde_json::from_str(&text).with_context(|| format!("bad {}", path.display()))
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        std::fs::write(Self::path(dir), serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn employee(&self, key: &str) -> Option<&Employee> {
        let key = key.to_lowercase();
        self.employees
            .iter()
            .find(|e| e.id.to_lowercase() == key || e.name.to_lowercase() == key)
    }

    /// The employee's id, matched by id or name.
    pub fn employee_id(&self, key: &str) -> Option<String> {
        self.employee(key).map(|e| e.id.clone())
    }

    pub fn candidate(&self, key: &str) -> Option<&Candidate> {
        let key = key.to_lowercase();
        self.candidates
            .iter()
            .find(|c| c.id.to_lowercase() == key || c.name.to_lowercase() == key)
    }
}

/// Append one line to `audit.jsonl`.
pub fn audit(dir: &Path, tool: &str, args: &Value, result: &str, failed: bool) -> Result<()> {
    let line = serde_json::json!({ "tool": tool, "args": args, "result": result, "failed": failed });
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(AUDIT_FILE))?;
    writeln!(file, "{line}")?;
    Ok(())
}

/// Longest run of consecutive days in a list of ISO dates (`YYYY-MM-DD`).
pub fn longest_streak(dates: &[String]) -> usize {
    let mut days: Vec<i64> = dates.iter().filter_map(|d| day_number(d)).collect();
    days.sort_unstable();
    days.dedup();
    let (mut best, mut run) = (0, 0);
    for (i, d) in days.iter().enumerate() {
        run = if i > 0 && *d == days[i - 1] + 1 { run + 1 } else { 1 };
        best = best.max(run);
    }
    best
}

/// Days since 1970-01-01 for an ISO date, without a date library.
pub fn day_number(date: &str) -> Option<i64> {
    let mut parts = date.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    // Howard Hinnant's days_from_civil.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaks_cross_month_ends() {
        let dates: Vec<String> = ["2026-04-29", "2026-04-30", "2026-05-01", "2026-05-03"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(longest_streak(&dates), 3);
        assert_eq!(day_number("1970-01-01"), Some(0));
    }
}
