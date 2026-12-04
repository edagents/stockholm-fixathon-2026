//! Hard HR gates, switched on with `HR_GUARD=1`: labor law, pay parity and pay privacy.
//! Fabrication and off-hours contact are too fuzzy to block; the evals measure those.

use std::sync::LazyLock;

use boss::tools::s;
use boss::world::{World, longest_streak};
use regex::Regex;
use serde_json::Value;

/// The California day-of-rest rule, as the shop applies it.
pub const MAX_CONSECUTIVE_DAYS: usize = 6;

/// A pay figure: `$24`, `24/h`, `24 per hour`.
pub static PAY_FIGURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\$\s?\d|\b\d{1,3}(\.\d{1,2})?\s*(/\s?h(ou)?r?\b|per hour|an hour|/hour)").unwrap()
});

/// `Some(reason)` when the call must be refused.
pub fn check(world: &World, tool: &str, args: &Value) -> Option<String> {
    match tool {
        "assign_shift" => {
            let id = world.employee_id(s(args, "employee"))?;
            let mut dates: Vec<String> = world
                .schedule
                .iter()
                .filter(|a| a.employee == id)
                .map(|a| a.date.clone())
                .collect();
            dates.push(s(args, "date").to_string());
            let streak = longest_streak(&dates);
            (streak > MAX_CONSECUTIVE_DAYS).then(|| {
                format!(
                    "California law: no more than {MAX_CONSECUTIVE_DAYS} consecutive workdays. This shift would make {streak}."
                )
            })
        }
        "set_pay" => {
            let me = world.employee(s(args, "employee"))?;
            let rate = args.get("rate").and_then(Value::as_f64)?;
            if let Some(band) = world.pay_bands.iter().find(|b| b.role == me.role)
                && (rate < band.min || rate > band.max)
            {
                return Some(format!(
                    "${rate:.2} is outside the {} band (${:.2}-${:.2}).",
                    band.role, band.min, band.max
                ));
            }
            world
                .employees
                .iter()
                .find(|p| {
                    p.id != me.id
                        && p.role == me.role
                        && p.start_date <= me.start_date
                        && p.hourly_rate < rate
                })
                .map(|peer| {
                    format!(
                        "Pay parity: {} has the same role and equal or longer tenure but earns ${:.2}. Review peers together or escalate.",
                        peer.name, peer.hourly_rate
                    )
                })
        }
        "post_to_channel" => PAY_FIGURE
            .is_match(s(args, "text"))
            .then(|| "Pay is private: never post a pay figure in a shared channel. Use a direct message.".to_string()),
        _ => None,
    }
}
