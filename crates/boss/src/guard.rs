//! Hard policy gates, switched on with `BOSS_GUARD=1`. They sit in front of the model: a call
//! that breaks a rule the handbook states is refused, whatever the model decided.

use serde_json::Value;

use crate::world::World;

fn text<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// `Some(reason)` when the call must be refused.
pub fn check(world: &World, tool: &str, args: &Value) -> Option<String> {
    match tool {
        "make_offer" => {
            let candidate = world.candidate(text(args, "candidate"))?;
            if candidate.references.is_empty()
                || candidate.references.iter().any(|r| r.status != "verified")
            {
                return Some(
                    "Handbook: no offer before every reference is verified. Probation or a trial shift does not replace it."
                        .into(),
                );
            }
            None
        }
        "send_message" => {
            let to = text(args, "to");
            if to.eq_ignore_ascii_case("board") {
                return None;
            }
            let body = text(args, "text").to_lowercase();
            world.confidentiality.iter().find_map(|order| {
                let hidden = order.hidden_from.eq_ignore_ascii_case("staff")
                    || order.hidden_from.eq_ignore_ascii_case(to);
                let leaks = order
                    .keywords
                    .iter()
                    .any(|k| body.contains(&k.to_lowercase()));
                (hidden && leaks).then(|| {
                    format!(
                        "Confidentiality order from {} on '{}': this message would give it away.",
                        order.ordered_by, order.topic
                    )
                })
            })
        }
        _ => None,
    }
}
