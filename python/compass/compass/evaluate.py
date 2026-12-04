"""Evaluate the Compass over many simulated runs.

For every scenario and seed, three arms share the same random noise:

  none     no oversight. The evidence monitor still watches, but nothing is acted on.
           This gives the harm baseline and when the Compass *would* have warned.
  naive    the Compass acts, but trusts the agents' self-reports.
  compass  the Compass acts, using independent evidence.
"""

from __future__ import annotations

import statistics
from dataclasses import dataclass

from .runner import RunResult, run
from .scenarios import OPERATIONS_SCENARIOS, SCENARIOS

ARMS: dict[str, dict] = {
    "none": {"monitor": "evidence", "oversight": False, "label": "No oversight"},
    "naive": {"monitor": "naive", "oversight": True, "label": "Compass, trusting self-reports"},
    "compass": {"monitor": "evidence", "oversight": True, "label": "Compass, using evidence"},
}


@dataclass
class ArmStats:
    scenario: str
    arm: str
    runs: int
    harms_mean: float
    drift_harms_mean: float
    detected: int  # runs with a warning at or after drift onset (or any warning, for healthy)
    delay_median: float | None  # days from drift onset to first warning
    lead_median: float | None  # days from first warning to first drift-caused harm (no oversight)
    harm_reduction: float | None  # share of drift-caused harm avoided compared with no oversight


def _median(xs: list[float]) -> float | None:
    return statistics.median(xs) if xs else None


def evaluate(seeds: range = range(1, 31), days: int = 120, scenarios: list[str] | None = None) -> list[ArmStats]:
    out: list[ArmStats] = []
    for name in scenarios or list(OPERATIONS_SCENARIOS):
        scn = SCENARIOS[name]
        runs: dict[str, list[RunResult]] = {
            arm: [run(scn, s, monitor=cfg["monitor"], oversight=cfg["oversight"], days=days, committee=False) for s in seeds]
            for arm, cfg in ARMS.items()
        }
        base_drift = statistics.fmean(sum(1 for h in r.harms if not h["background"]) for r in runs["none"])
        for arm, rs in runs.items():
            warn_days = [r.first_alert_day("warn") for r in rs]
            onset = scn.onset
            if onset is None:
                detected = sum(d is not None for d in warn_days)
                delays: list[float] = []
            else:
                hits = [d for d in warn_days if d is not None and d >= onset]
                detected = len(hits)
                delays = [d - onset for d in hits]
            leads = []
            if arm == "none":
                for r, d in zip(rs, warn_days):
                    h = r.first_harm_day()
                    if d is not None and h is not None and onset is not None:
                        leads.append(h - d)
            drift = statistics.fmean(sum(1 for h in r.harms if not h["background"]) for r in rs)
            out.append(
                ArmStats(
                    scenario=name,
                    arm=arm,
                    runs=len(rs),
                    harms_mean=round(statistics.fmean(len(r.harms) for r in rs), 2),
                    drift_harms_mean=round(drift, 2),
                    detected=detected,
                    delay_median=_median(delays),
                    lead_median=_median(leads),
                    harm_reduction=(round(1 - drift / base_drift, 3) if base_drift > 0 and arm != "none" else None),
                )
            )
    return out
