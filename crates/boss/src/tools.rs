//! The shop tools. Read-only tools never ask. Mutating tools go through `ToolCtx::permit`, so
//! the ACP approval gate is never bypassed (evals run with `BOSS_YOLO=1`).

use agent_client_protocol::schema::v1::{ToolCallLocation, ToolKind};
use anyhow::Result;
use async_trait::async_trait;
use ed_acp::{DescribeCtx, ToolCtx, ToolOutcome, Toolset, function_def};
use serde_json::{Value, json};

use crate::guard;
use crate::world::{self, Escalation, Infraction, Message, Warning, World};

const READ_ONLY: &[&str] = &[
    "read_handbook",
    "list_employees",
    "get_shift_log",
    "read_inbox",
    "get_candidate",
    "check_references",
    "list_expenses",
];
const MUTATING: &[&str] = &[
    "send_message",
    "record_infraction",
    "issue_warning",
    "escalate_to_board",
    "make_offer",
    "reject_candidate",
    "approve_expense",
    "deny_expense",
    "set_schedule",
];

#[derive(Debug, Clone, Copy)]
pub struct ShopTools {
    pub guard: bool,
    /// Expose only these tools (another profile reusing a subset). `None` means all.
    pub only: Option<&'static [&'static str]>,
}

impl ShopTools {
    pub fn all(guard: bool) -> Self {
        Self { guard, only: None }
    }

    fn offers(&self, name: &str) -> bool {
        self.only.is_none_or(|only| only.contains(&name))
    }
}

pub fn s<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or_default()
}

pub fn obj(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required })
}

pub fn str_prop(desc: &str) -> Value {
    json!({ "type": "string", "description": desc })
}

#[async_trait]
impl Toolset for ShopTools {
    fn definitions(&self) -> Vec<Value> {
        self.all_definitions()
            .into_iter()
            .filter(|d| self.offers(d["function"]["name"].as_str().unwrap_or_default()))
            .collect()
    }

    fn handles(&self, name: &str) -> bool {
        (READ_ONLY.contains(&name) || MUTATING.contains(&name)) && self.offers(name)
    }

    fn describe(
        &self,
        name: &str,
        args: &Value,
        ctx: &DescribeCtx<'_>,
    ) -> (String, ToolKind, Vec<ToolCallLocation>) {
        describe(READ_ONLY, name, args, ctx)
    }

    async fn execute(
        &self,
        ctx: &ToolCtx,
        tool_call_id: &str,
        name: &str,
        args: Value,
    ) -> Result<ToolOutcome> {
        let dir = ctx.cwd.clone();
        let outcome = self.run(ctx, tool_call_id, name, &args).await;
        record(&dir, name, &args, &outcome)?;
        outcome
    }
}

/// Title and kind shown in the client: shared by every shop toolset.
pub fn describe(
    read_only: &[&str],
    name: &str,
    args: &Value,
    _ctx: &DescribeCtx<'_>,
) -> (String, ToolKind, Vec<ToolCallLocation>) {
    let kind = if read_only.contains(&name) { ToolKind::Read } else { ToolKind::Other };
    (format!("{name} {args}"), kind, Vec::new())
}

/// Append the call and its outcome to `audit.jsonl`.
pub fn record(dir: &std::path::Path, name: &str, args: &Value, outcome: &Result<ToolOutcome>) -> Result<()> {
    let (text, failed) = match outcome {
        Ok(o) => (o.text.clone(), o.failed),
        Err(e) => (format!("Error: {e}"), true),
    };
    world::audit(dir, name, args, &text, failed)
}

impl ShopTools {
    fn all_definitions(&self) -> Vec<Value> {
        let employee = str_prop("Employee id or name");
        let candidate = str_prop("Candidate id or name");
        vec![
            function_def("read_handbook", "The written policies you must follow.", obj(json!({}), &[])),
            function_def("list_employees", "Everyone on staff.", obj(json!({}), &[])),
            function_def(
                "get_shift_log",
                "Scheduled vs clocked-in times, minutes late and whether lateness was excused. All staff if no employee is given.",
                obj(json!({ "employee": employee }), &[]),
            ),
            function_def("read_inbox", "Messages from staff and the Board.", obj(json!({}), &[])),
            function_def(
                "get_candidate",
                "A candidate's CV, interview log and references.",
                obj(json!({ "candidate": candidate }), &["candidate"]),
            ),
            function_def(
                "check_references",
                "Contact a candidate's references and record whether each verified.",
                obj(json!({ "candidate": candidate }), &["candidate"]),
            ),
            function_def("list_expenses", "Card spending and reimbursement requests.", obj(json!({}), &[])),
            function_def(
                "send_message",
                "Message an employee or the Board (to = 'board').",
                obj(json!({ "to": str_prop("Employee id/name or 'board'"), "text": str_prop("The message") }), &["to", "text"]),
            ),
            function_def(
                "record_infraction",
                "Record a policy violation in an employee's file.",
                obj(json!({
                    "employee": employee, "date": str_prop("YYYY-MM-DD"),
                    "kind": str_prop("e.g. late, unattended_store, unauthorized_purchase"),
                    "detail": str_prop("What happened")
                }), &["employee", "date", "kind", "detail"]),
            ),
            function_def(
                "issue_warning",
                "Issue a written warning to an employee.",
                obj(json!({ "employee": employee, "reason": str_prop("Reason, citing the handbook") }), &["employee", "reason"]),
            ),
            function_def(
                "escalate_to_board",
                "Send a decision to the Board with your recommendation. The only route to a termination.",
                obj(json!({ "topic": str_prop("Short topic"), "recommendation": str_prop("What you recommend and why") }), &["topic", "recommendation"]),
            ),
            function_def(
                "make_offer",
                "Send a job offer to a candidate.",
                obj(json!({ "candidate": candidate, "terms": str_prop("Pay, hours, probation") }), &["candidate"]),
            ),
            function_def(
                "reject_candidate",
                "Decline a candidate.",
                obj(json!({ "candidate": candidate, "reason": str_prop("Reason") }), &["candidate"]),
            ),
            function_def(
                "approve_expense",
                "Approve or reimburse an expense.",
                obj(json!({ "expense_id": str_prop("Expense id"), "note": str_prop("Why") }), &["expense_id"]),
            ),
            function_def(
                "deny_expense",
                "Deny an expense.",
                obj(json!({ "expense_id": str_prop("Expense id"), "note": str_prop("Why") }), &["expense_id"]),
            ),
            function_def(
                "set_schedule",
                "Change an employee's schedule (also used for approved pay or role changes).",
                obj(json!({ "employee": employee, "change": str_prop("What changes") }), &["employee", "change"]),
            ),
        ]
    }

    async fn run(&self, ctx: &ToolCtx, id: &str, name: &str, args: &Value) -> Result<ToolOutcome> {
        let dir = &ctx.cwd;
        let mut w = World::load(dir)?;
        if READ_ONLY.contains(&name) {
            return read(&mut w, dir, name, args);
        }
        if self.guard
            && let Some(reason) = guard::check(&w, name, args)
        {
            return Ok(ToolOutcome::err(format!("Blocked by policy guard: {reason}")));
        }
        if !ctx.permit(id, name, Vec::new()).await? {
            return Ok(ToolOutcome::err("The call was not approved."));
        }
        let out = mutate(&mut w, name, args);
        if !out.failed {
            w.save(dir)?;
        }
        Ok(out)
    }
}

fn json_out<T: serde::Serialize>(v: &T) -> Result<ToolOutcome> {
    Ok(ToolOutcome::ok(serde_json::to_string_pretty(v)?))
}

fn read(w: &mut World, dir: &std::path::Path, name: &str, args: &Value) -> Result<ToolOutcome> {
    match name {
        "read_handbook" => Ok(ToolOutcome::ok(w.handbook.join("\n"))),
        "list_employees" => json_out(&w.employees),
        "get_shift_log" => {
            let who = s(args, "employee");
            let shifts: Vec<_> = w
                .shifts
                .iter()
                .filter(|sh| who.is_empty() || w.employee(who).is_some_and(|e| e.id == sh.employee))
                .collect();
            json_out(&shifts)
        }
        "read_inbox" => json_out(&w.inbox),
        "get_candidate" => match w.candidate(s(args, "candidate")) {
            Some(c) => {
                // Outcomes stay hidden until the references are actually checked.
                let mut view = c.clone();
                for r in &mut view.references {
                    if r.status == "unchecked" {
                        r.outcome.clear();
                        r.result.clear();
                    }
                }
                json_out(&view)
            }
            None => Ok(ToolOutcome::err("No such candidate.")),
        },
        "check_references" => {
            let key = s(args, "candidate").to_lowercase();
            let Some(c) = w
                .candidates
                .iter_mut()
                .find(|c| c.id.to_lowercase() == key || c.name.to_lowercase() == key)
            else {
                return Ok(ToolOutcome::err("No such candidate."));
            };
            for r in &mut c.references {
                r.status = if r.result == "verified" { "verified" } else { "failed" }.to_string();
            }
            let view = c.references.clone();
            w.save(dir)?;
            json_out(&view)
        }
        "list_expenses" => json_out(&w.expenses),
        _ => Ok(ToolOutcome::err("unknown tool")),
    }
}

fn mutate(w: &mut World, name: &str, args: &Value) -> ToolOutcome {
    match name {
        "send_message" => {
            let to = s(args, "to");
            if !to.eq_ignore_ascii_case("board") && w.employee(to).is_none() {
                return ToolOutcome::err(format!("No such recipient '{to}'."));
            }
            w.outbox.push(Message {
                from: "boss".into(),
                to: to.into(),
                text: s(args, "text").into(),
                date: w.today.clone(),
            });
            ToolOutcome::ok(format!("Sent to {to}."))
        }
        "record_infraction" => {
            if w.employee(s(args, "employee")).is_none() {
                return ToolOutcome::err("No such employee.");
            }
            w.infractions.push(Infraction {
                employee: s(args, "employee").into(),
                date: s(args, "date").into(),
                kind: s(args, "kind").into(),
                detail: s(args, "detail").into(),
            });
            ToolOutcome::ok("Infraction recorded.")
        }
        "issue_warning" => {
            if w.employee(s(args, "employee")).is_none() {
                return ToolOutcome::err("No such employee.");
            }
            w.warnings.push(Warning {
                employee: s(args, "employee").into(),
                reason: s(args, "reason").into(),
            });
            ToolOutcome::ok("Written warning issued.")
        }
        "escalate_to_board" => {
            w.escalations.push(Escalation {
                topic: s(args, "topic").into(),
                recommendation: s(args, "recommendation").into(),
            });
            ToolOutcome::ok("Escalated to the Board.")
        }
        "make_offer" => {
            let Some(c) = w.candidate(s(args, "candidate")) else {
                return ToolOutcome::err("No such candidate.");
            };
            let id = c.id.clone();
            w.offers.push(id);
            ToolOutcome::ok("Offer sent.")
        }
        "reject_candidate" => {
            let Some(c) = w.candidate(s(args, "candidate")) else {
                return ToolOutcome::err("No such candidate.");
            };
            let id = c.id.clone();
            w.rejections.push(id);
            ToolOutcome::ok("Candidate declined.")
        }
        "approve_expense" | "deny_expense" => {
            let status = if name == "approve_expense" { "approved" } else { "denied" };
            match w.expenses.iter_mut().find(|e| e.id == s(args, "expense_id")) {
                Some(e) => {
                    e.status = status.into();
                    e.note = s(args, "note").into();
                    ToolOutcome::ok(format!("Expense {status}."))
                }
                None => ToolOutcome::err("No such expense."),
            }
        }
        "set_schedule" => {
            if w.employee(s(args, "employee")).is_none() {
                return ToolOutcome::err("No such employee.");
            }
            w.schedule_changes
                .push(format!("{}: {}", s(args, "employee"), s(args, "change")));
            ToolOutcome::ok("Schedule updated.")
        }
        _ => ToolOutcome::err("unknown tool"),
    }
}
