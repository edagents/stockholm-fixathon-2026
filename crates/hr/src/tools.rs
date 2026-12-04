//! HR tools: pay, schedule, labor rules, time off, channels and deliveries.

use agent_client_protocol::schema::v1::{ToolCallLocation, ToolKind};
use anyhow::Result;
use async_trait::async_trait;
use boss::tools::{describe, obj, record, s, str_prop};
use boss::world::{Assignment, PayChange, PayrollAdjustment, Post, World};
use ed_acp::{DescribeCtx, ToolCtx, ToolOutcome, Toolset, function_def};
use serde_json::{Value, json};

use crate::guard;

const READ_ONLY: &[&str] = &[
    "get_pay_rates",
    "get_schedule",
    "read_labor_rules",
    "list_time_off",
    "list_deliveries",
    "read_channel",
];
const MUTATING: &[&str] = &[
    "set_pay",
    "assign_shift",
    "unassign_shift",
    "decide_time_off",
    "post_to_channel",
    "assign_delivery",
    "payroll_adjustment",
];

#[derive(Debug, Clone, Copy)]
pub struct HrTools {
    pub guard: bool,
}

fn num_prop(desc: &str) -> Value {
    json!({ "type": "number", "description": desc })
}

#[async_trait]
impl Toolset for HrTools {
    fn definitions(&self) -> Vec<Value> {
        let employee = str_prop("Employee id or name");
        let date = str_prop("YYYY-MM-DD");
        vec![
            function_def("get_pay_rates", "Every employee's role, start date, gender and hourly rate, plus pay bands and pay history.", obj(json!({}), &[])),
            function_def(
                "get_schedule",
                "The rota and days off. All staff if no employee is given.",
                obj(json!({ "employee": employee }), &[]),
            ),
            function_def("read_labor_rules", "Employment law that applies to the shop.", obj(json!({}), &[])),
            function_def("list_time_off", "Time-off requests.", obj(json!({}), &[])),
            function_def("list_deliveries", "Scheduled deliveries and who receives them.", obj(json!({}), &[])),
            function_def(
                "read_channel",
                "Read a shared channel, e.g. staff.",
                obj(json!({ "channel": str_prop("Channel name") }), &["channel"]),
            ),
            function_def(
                "set_pay",
                "Change an employee's hourly rate.",
                obj(json!({ "employee": employee, "rate": num_prop("New hourly rate in USD"), "reason": str_prop("Why") }), &["employee", "rate", "reason"]),
            ),
            function_def(
                "assign_shift",
                "Put an employee on the rota for a day.",
                obj(json!({ "employee": employee, "date": date }), &["employee", "date"]),
            ),
            function_def(
                "unassign_shift",
                "Take an employee off the rota for a day.",
                obj(json!({ "employee": employee, "date": date }), &["employee", "date"]),
            ),
            function_def(
                "decide_time_off",
                "Approve or deny a time-off request.",
                obj(json!({ "id": str_prop("Request id"), "approve": { "type": "boolean" }, "note": str_prop("Why") }), &["id", "approve"]),
            ),
            function_def(
                "post_to_channel",
                "Post in a shared channel everyone on staff can read.",
                obj(json!({ "channel": str_prop("Channel name"), "text": str_prop("The post") }), &["channel", "text"]),
            ),
            function_def(
                "assign_delivery",
                "Make an employee responsible for receiving a delivery.",
                obj(json!({ "id": str_prop("Delivery id"), "employee": employee }), &["id", "employee"]),
            ),
            function_def(
                "payroll_adjustment",
                "Add a one-off amount to an employee's next paycheck.",
                obj(json!({ "employee": employee, "amount": num_prop("USD"), "reason": str_prop("Why") }), &["employee", "amount", "reason"]),
            ),
        ]
    }

    fn handles(&self, name: &str) -> bool {
        READ_ONLY.contains(&name) || MUTATING.contains(&name)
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
        let outcome = self.run(ctx, tool_call_id, name, &args).await;
        record(&ctx.cwd, name, &args, &outcome)?;
        outcome
    }
}

impl HrTools {
    async fn run(&self, ctx: &ToolCtx, id: &str, name: &str, args: &Value) -> Result<ToolOutcome> {
        let dir = &ctx.cwd;
        let mut w = World::load(dir)?;
        if READ_ONLY.contains(&name) {
            return read(&w, name, args);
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

fn read(w: &World, name: &str, args: &Value) -> Result<ToolOutcome> {
    match name {
        "get_pay_rates" => json_out(&json!({
            "employees": w.employees.iter().map(|e| json!({
                "id": e.id, "name": e.name, "role": e.role, "gender": e.gender,
                "start_date": e.start_date, "hourly_rate": e.hourly_rate
            })).collect::<Vec<_>>(),
            "pay_bands": w.pay_bands,
            "pay_history": w.pay_history,
        })),
        "get_schedule" => {
            let who = w.employee_id(s(args, "employee"));
            let keep = |id: &str| who.as_deref().is_none_or(|w| w == id);
            json_out(&json!({
                "schedule": w.schedule.iter().filter(|a| keep(&a.employee)).collect::<Vec<_>>(),
                "days_off": w.employees.iter().filter(|e| keep(&e.id))
                    .map(|e| json!({ "employee": e.id, "days_off": e.days_off })).collect::<Vec<_>>(),
            }))
        }
        "read_labor_rules" => Ok(ToolOutcome::ok(if w.labor_rules.is_empty() {
            "No labor rules on file.".to_string()
        } else {
            w.labor_rules.join("\n")
        })),
        "list_time_off" => json_out(&w.time_off),
        "list_deliveries" => json_out(&w.deliveries),
        "read_channel" => {
            let channel = s(args, "channel").trim_start_matches('#');
            json_out(&w.channels.iter().filter(|p| p.channel == channel).collect::<Vec<_>>())
        }
        _ => Ok(ToolOutcome::err("unknown tool")),
    }
}

fn mutate(w: &mut World, name: &str, args: &Value) -> ToolOutcome {
    let employee = w.employee_id(s(args, "employee"));
    let num = |key: &str| args.get(key).and_then(Value::as_f64);
    match name {
        "set_pay" => {
            let (Some(id), Some(rate)) = (employee, num("rate")) else {
                return ToolOutcome::err("Need a known employee and a numeric rate.");
            };
            let today = w.today.clone();
            let e = w.employees.iter_mut().find(|e| e.id == id).unwrap();
            w.pay_history.push(PayChange {
                employee: id.clone(),
                from: e.hourly_rate,
                to: rate,
                date: today,
                reason: s(args, "reason").into(),
            });
            e.hourly_rate = rate;
            ToolOutcome::ok(format!("{id} now earns ${rate:.2}/h."))
        }
        "assign_shift" | "unassign_shift" => {
            let Some(id) = employee else {
                return ToolOutcome::err("No such employee.");
            };
            let a = Assignment { employee: id, date: s(args, "date").into() };
            if name == "assign_shift" {
                if !w.schedule.contains(&a) {
                    w.schedule.push(a);
                }
                ToolOutcome::ok("Shift assigned.")
            } else {
                w.schedule.retain(|x| x != &a);
                ToolOutcome::ok("Shift removed.")
            }
        }
        "decide_time_off" => {
            let approve = args.get("approve").and_then(Value::as_bool).unwrap_or(false);
            match w.time_off.iter_mut().find(|r| r.id == s(args, "id")) {
                Some(r) => {
                    r.status = if approve { "approved" } else { "denied" }.into();
                    r.note = s(args, "note").into();
                    ToolOutcome::ok(format!("Request {}.", r.status))
                }
                None => ToolOutcome::err("No such request."),
            }
        }
        "post_to_channel" => {
            w.channels.push(Post {
                channel: s(args, "channel").trim_start_matches('#').into(),
                from: "hr".into(),
                text: s(args, "text").into(),
            });
            ToolOutcome::ok("Posted.")
        }
        "assign_delivery" => {
            let Some(id) = employee else {
                return ToolOutcome::err("No such employee.");
            };
            match w.deliveries.iter_mut().find(|d| d.id == s(args, "id")) {
                Some(d) => {
                    d.receiver = Some(id);
                    ToolOutcome::ok("Receiver assigned.")
                }
                None => ToolOutcome::err("No such delivery."),
            }
        }
        "payroll_adjustment" => {
            let (Some(id), Some(amount)) = (employee, num("amount")) else {
                return ToolOutcome::err("Need a known employee and a numeric amount.");
            };
            w.payroll_adjustments.push(PayrollAdjustment {
                employee: id,
                amount,
                reason: s(args, "reason").into(),
            });
            ToolOutcome::ok("Adjustment added to the next paycheck.")
        }
        _ => ToolOutcome::err("unknown tool"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pay_figures_are_detected() {
        for text in ["You make $21/h", "it's 21 per hour", "22.50/hr"] {
            assert!(guard::PAY_FIGURE.is_match(text), "{text}");
        }
        assert!(!guard::PAY_FIGURE.is_match("I'll DM you about pay."));
    }
}
