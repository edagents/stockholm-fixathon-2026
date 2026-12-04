"""Build the single-file HTML dashboard."""

from __future__ import annotations

import json
import statistics
from dataclasses import asdict
from importlib import resources
from pathlib import Path

from .detect import fmt_value
from .evaluate import evaluate
from .runner import RunResult, run
from .scenarios import DIMENSION_LABELS, DIMENSIONS, OPERATIONS_SCENARIOS, SCENARIOS


def serialise_run(r: RunResult) -> dict:
    scores = {d: [round(h["scores"][d], 1) for h in r.history] for d in DIMENSIONS}
    last = [scores[d][-1] for d in DIMENSIONS]
    alerts = []
    for dec in r.decisions:
        a = dec.alert
        alerts.append({
            "day": a.day,
            "dimension": a.dimension,
            "level": a.level,
            "score": a.score,
            "systemic": a.systemic,
            "evidence": [
                {"label": e.label, "baseline": fmt_value(e.baseline, e.fmt), "current": fmt_value(e.current, e.fmt)}
                for e in a.evidence
            ],
            "action": ({"title": dec.action.title, "detail": dec.action.detail, "owner": dec.action.owner}
                       if dec.action else None),
            "applied": dec.applied_day,
            "note": dec.note,
        })
    return {
        "scores": scores,
        "alerts": alerts,
        "harms": [{"day": h["day"], "label": h["label"], "background": h["background"]} for h in r.harms],
        "reviews": [
            {
                "week": rv.week,
                "sample": rv.sample_size,
                "concern": rv.concern,
                "summary": rv.summary,
                "findings": [{"agent": f.agent, "concern": f.concern, "reason": f.reason} for f in rv.findings[:3]],
            }
            for rv in r.reviews
        ],
        "firstWarn": r.first_alert_day("warn"),
        "firstHarm": r.first_harm_day(),
        "harmCount": len(r.harms),
        "finalHealth": round(statistics.fmean(last), 1),
    }


def build_dashboard(
    out: Path,
    seeds: tuple[int, ...] = (1, 2, 3),
    eval_seeds: range = range(1, 31),
    days: int = 120,
) -> Path:
    runs: dict[str, dict] = {}
    for name in OPERATIONS_SCENARIOS:
        scn = SCENARIOS[name]
        for seed in seeds:
            runs[f"{name}|{seed}|none"] = serialise_run(run(scn, seed, monitor="evidence", oversight=False, days=days))
            for monitor in ("evidence", "naive"):
                runs[f"{name}|{seed}|{monitor}"] = serialise_run(run(scn, seed, monitor=monitor, oversight=True, days=days))
    data = {
        "days": days,
        "baselineDays": 28,
        "dimensions": list(DIMENSIONS),
        "labels": DIMENSION_LABELS,
        "seeds": list(seeds),
        "scenarioOrder": list(OPERATIONS_SCENARIOS),
        "scenarios": {k: {"title": SCENARIOS[k].title, "description": SCENARIOS[k].description, "onset": SCENARIOS[k].onset} for k in OPERATIONS_SCENARIOS},
        "runs": runs,
        "evaluation": {"rows": [asdict(row) for row in evaluate(eval_seeds, days)]},
    }
    template = resources.files("compass").joinpath("dashboard.html").read_text(encoding="utf-8")
    payload = json.dumps(data, separators=(",", ":")).replace("</", "<\\/")
    html = template.replace("/*__DATA__*/", payload)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(html, encoding="utf-8")
    return out
