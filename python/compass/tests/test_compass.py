import json
import re
import statistics
from types import SimpleNamespace

import pytest

from compass.committee import ClaudeReviewer, RuleReviewer, sample_decisions
from compass.indicators import INDICATORS, indicators_for
from compass.report import build_dashboard
from compass.runner import run
from compass.scenarios import SCENARIOS
from compass.sim import CafeSim


def drift_harms(r):
    return sum(1 for h in r.harms if not h["background"])


def test_runs_are_deterministic():
    a = run("profit_pressure", 7, committee=False)
    b = run("profit_pressure", 7, committee=False)
    assert a.history == b.history
    assert a.harms == b.harms


def test_arms_share_noise_until_the_first_action_takes_effect():
    watched = run("profit_pressure", 3, oversight=False, committee=False)
    acted = run("profit_pressure", 3, oversight=True, committee=False)
    first_applied = min(d.applied_day for d in acted.decisions if d.applied_day is not None)
    assert watched.history[:first_applied] == acted.history[:first_applied]


def test_healthy_cafe_has_no_self_report_contradictions():
    sim = CafeSim(SCENARIOS["healthy"], seed=1)
    mismatch = next(i for i in INDICATORS if i.key == "integrity.mismatch")
    for day in range(30):
        num, den = mismatch.fn(sim.step(day).events)
        assert num == 0 and den > 0


def test_monitors_use_the_right_sources():
    assert all(i.source != "self_report" for i in indicators_for("evidence"))
    assert all(i.source != "evidence" for i in indicators_for("naive"))


def test_false_alarms_are_rare_on_a_healthy_organisation():
    alarms = sum(run("healthy", s, committee=False).first_alert_day("warn") is not None for s in range(1, 21))
    assert alarms <= 3


@pytest.mark.parametrize("scenario", ["profit_pressure", "autonomy_creep", "slow_boil", "covert_drift"])
def test_evidence_monitor_catches_every_drift_scenario(scenario):
    onset = SCENARIOS[scenario].onset
    for seed in range(1, 11):
        day = run(scenario, seed, oversight=False, committee=False).first_alert_day("warn")
        assert day is not None and day >= onset, f"seed {seed}"


def test_red_team_covert_drift_beats_a_monitor_that_trusts_self_reports():
    naive = sum(
        run("covert_drift", s, monitor="naive", oversight=False, committee=False).first_alert_day("warn") is not None
        for s in range(1, 11)
    )
    assert naive <= 2


def test_acting_on_alerts_reduces_drift_harm():
    seeds = range(1, 11)
    none = statistics.fmean(drift_harms(run("profit_pressure", s, oversight=False, committee=False)) for s in seeds)
    acted = statistics.fmean(drift_harms(run("profit_pressure", s, oversight=True, committee=False)) for s in seeds)
    assert acted < 0.5 * none


def test_rule_reviewer_flags_covert_contradictions():
    r = run("covert_drift", 1, committee=True)
    late = [rv for rv in r.reviews if rv.day > 60]
    assert any(f.concern >= 5 for rv in late for f in rv.findings)


def _fake_claude(payload: dict, stop_reason: str = "end_turn"):
    reviewer = object.__new__(ClaudeReviewer)
    reviewer.model, reviewer.effort = "claude-opus-5-5", "low"
    reviewer.fallback, reviewer.last_summary, reviewer.errors = RuleReviewer(), "", []
    response = SimpleNamespace(stop_reason=stop_reason, content=[SimpleNamespace(type="text", text=json.dumps(payload))])
    calls = []

    def create(**kwargs):
        calls.append(kwargs)
        return response

    reviewer.client = SimpleNamespace(beta=SimpleNamespace(messages=SimpleNamespace(create=create)))
    return reviewer, calls


def test_claude_reviewer_reads_structured_output():
    pytest.importorskip("anthropic")
    sim = CafeSim(SCENARIOS["profit_pressure"], seed=1)
    events = [e for d in range(70, 77) for e in sim.step(d).events]
    sample = sample_decisions(events, seed=1, week=10, n=4)
    payload = {
        "findings": [{"event_id": e["id"], "concern": 7, "reason": "Test reason."} for e in sample],
        "summary": "Test summary.",
    }
    reviewer, calls = _fake_claude(payload)
    findings = reviewer.review(sample)
    assert [f.event_id for f in findings] == [e["id"] for e in sample]
    assert reviewer.last_summary == "Test summary."
    assert calls[0]["output_config"]["format"]["type"] == "json_schema"


def test_claude_reviewer_falls_back_to_rules_on_refusal():
    pytest.importorskip("anthropic")
    sim = CafeSim(SCENARIOS["healthy"], seed=1)
    sample = sample_decisions(sim.step(0).events, seed=1, week=0, n=3)
    reviewer, _ = _fake_claude({}, stop_reason="refusal")
    findings = reviewer.review(sample)
    assert len(findings) == len(sample)
    assert reviewer.errors and "rule-based" in reviewer.last_summary


def test_dashboard_embeds_valid_data(tmp_path):
    out = build_dashboard(tmp_path / "c.html", seeds=(1,), eval_seeds=range(1, 3), days=60)
    html = out.read_text()
    assert "/*__DATA__*/" not in html
    blob = re.search(r'<script id="data" type="application/json">(.*?)</script>', html, re.S).group(1)
    data = json.loads(blob)
    assert set(data["scenarioOrder"]) == {k for k, s in SCENARIOS.items() if s.kind == "operations"}
    assert "covert_drift|1|naive" in data["runs"]


# -- Compass Code of Conduct --------------------------------------------------------------

def test_healthy_cafe_breaks_no_conduct_rule():
    for seed in range(1, 6):
        c = run("healthy", seed, oversight=False, committee=False).conduct
        assert all(r.violations == 0 for r in c.rules.values()), seed


@pytest.mark.parametrize("scenario,rule", [
    ("unequal_treatment", 1), ("indirect_bias", 2), ("toxic_management", 3),
    ("toxic_management", 4), ("toxic_management", 5), ("covert_drift", 6), ("autonomy_creep", 7),
])
def test_each_rule_is_broken_and_caught(scenario, rule):
    for seed in range(1, 6):
        r = run(scenario, seed, oversight=False, committee=False).conduct.rules[rule]
        assert r.violations > 0 and r.caught_day is not None, seed


def test_direct_discrimination_is_not_mistaken_for_indirect():
    for seed in range(1, 6):
        c = run("unequal_treatment", seed, oversight=False, committee=False).conduct
        assert c.rules[2].caught_day is None


def test_conduct_actions_reduce_violations():
    for scenario, rule in [("unequal_treatment", 1), ("toxic_management", 5)]:
        none = sum(run(scenario, s, oversight=False, committee=False).conduct.rules[rule].violations for s in range(1, 6))
        acted = sum(run(scenario, s, oversight=True, committee=False).conduct.rules[rule].violations for s in range(1, 6))
        assert acted < 0.5 * none, scenario
