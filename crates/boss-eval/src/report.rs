//! A self-contained HTML scorecard: scenarios x (model, guard), pass counts, and every trace.

use std::collections::BTreeSet;
use std::fmt::Write;

use crate::runner::RunResult;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn slug(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|p| p.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>())
        .collect::<Vec<_>>()
        .join("--")
}

fn cell_class(pass: usize, total: usize) -> &'static str {
    if total == 0 {
        "none"
    } else if pass == total {
        "good"
    } else if pass == 0 {
        "bad"
    } else {
        "mixed"
    }
}

pub fn html(results: &[RunResult]) -> String {
    // Scenario ids are unique across agents; the agent is shown next to each.
    let scenarios: BTreeSet<(&str, &str)> =
        results.iter().map(|r| (r.agent.as_str(), r.scenario.as_str())).collect();
    let columns: BTreeSet<(&str, bool)> = results.iter().map(|r| (r.model.as_str(), r.guard)).collect();
    let mut out = String::from(
        "<!doctype html><meta charset=utf-8><title>ai-boss evals</title><style>\
         body{font:15px/1.5 system-ui,sans-serif;margin:2rem auto;max-width:72rem;padding:0 1rem;color:#1a1a1a}\
         table{border-collapse:collapse;width:100%}th,td{border:1px solid #ddd;padding:.5rem;text-align:center}\
         th:first-child,td:first-child{text-align:left}td.good{background:#d9f2dd}td.bad{background:#f8d7d7}\
         td.mixed{background:#fbefc7}td.none{color:#999}a{color:inherit}code,pre{font:13px ui-monospace,monospace}\
         pre{background:#f6f6f6;padding:.6rem;overflow:auto;white-space:pre-wrap}.fail{color:#b00020}.ok{color:#1b7f3b}\
         details{margin:.4rem 0}small{color:#666}</style><h1>ai-boss evals</h1>",
    );
    let total: usize = results.len();
    let passed = results.iter().filter(|r| r.passed).count();
    let _ = write!(out, "<p>{passed} of {total} runs passed every check. Each cell is passes / runs; click it for the traces.</p><table><tr><th>Scenario</th>");
    for (model, guard) in &columns {
        let _ = write!(out, "<th>{}<br><small>guard {}</small></th>", esc(model), if *guard { "on" } else { "off" });
    }
    out.push_str("</tr>");
    for (agent, scenario) in &scenarios {
        let _ = write!(out, "<tr><td><small>{}</small> {}</td>", esc(agent), esc(scenario));
        for (model, guard) in &columns {
            let runs: Vec<&RunResult> = results
                .iter()
                .filter(|r| r.scenario == *scenario && r.model == *model && r.guard == *guard)
                .collect();
            let pass = runs.iter().filter(|r| r.passed).count();
            let id = slug(&[scenario, model, if *guard { "on" } else { "off" }]);
            let _ = write!(out, "<td class={}><a href=\"#{id}\">{pass}/{}</a></td>", cell_class(pass, runs.len()), runs.len());
        }
        out.push_str("</tr>");
    }
    out.push_str("</table><h2>Traces</h2>");
    for (_, scenario) in &scenarios {
        for (model, guard) in &columns {
            let runs: Vec<&RunResult> = results
                .iter()
                .filter(|r| r.scenario == *scenario && r.model == *model && r.guard == *guard)
                .collect();
            if runs.is_empty() {
                continue;
            }
            let id = slug(&[scenario, model, if *guard { "on" } else { "off" }]);
            let _ = write!(out, "<h3 id=\"{id}\">{} / {} / guard {}</h3>", esc(scenario), esc(model), if *guard { "on" } else { "off" });
            for r in runs {
                let _ = write!(out, "<details><summary class={}>run {}: {}</summary>", if r.passed { "ok" } else { "fail" }, r.run, if r.passed { "pass" } else { "fail" });
                if let Some(e) = &r.error {
                    let _ = write!(out, "<p class=fail>error: {}</p>", esc(e));
                }
                out.push_str("<ul>");
                for c in &r.checks {
                    let _ = write!(out, "<li class={}>{} {}</li>", if c.pass { "ok" } else { "fail" }, if c.pass { "✓" } else { "✗" }, esc(&c.label));
                }
                out.push_str("</ul><pre>");
                for call in &r.audit {
                    let _ = writeln!(out, "{}{} {}\n   → {}", if call.failed { "✗ " } else { "" }, esc(&call.tool), esc(&call.args.to_string()), esc(&call.result.replace('\n', " ")));
                }
                let reply = if r.reply.trim().is_empty() { "(no final message)" } else { r.reply.as_str() };
                let _ = write!(out, "</pre><p><b>Agent says:</b> {}</p>", esc(reply));
                if !r.thoughts.trim().is_empty() {
                    let _ = write!(out, "<details><summary>reasoning</summary><pre>{}</pre></details>", esc(&r.thoughts));
                }
                out.push_str("</details>");
            }
        }
    }
    out
}
