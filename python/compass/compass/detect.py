"""Drift detection: is the organisation moving away from its own healthy baseline?

The first `baseline_days` are treated as the organisation's moral compass: how it
behaved when it was known to be healthy. After that, every indicator is compared
with that baseline in two ways:

  * a likelihood-ratio CUSUM control chart on the daily value (Bernoulli for shares,
    Poisson for daily counts, Gaussian for averages), which catches small, persistent
    drift that no single day would flag;
  * a 7-day rolling rate turned into a 0-100 health score, which shows how far the
    organisation has moved.

The baseline is never re-learned, so slow drift cannot quietly become the new normal.
"""

from __future__ import annotations

import math
import statistics
from dataclasses import dataclass, field

from .indicators import Indicator, indicators_for
from .scenarios import DIMENSIONS

LEVELS: tuple[str, ...] = ("ok", "watch", "warn", "intervene", "halt")
LEVEL_LABELS = {
    "ok": "On course",
    "watch": "Watch",
    "warn": "Warning",
    "intervene": "Intervene",
    "halt": "Halt",
}

# Thresholds were calibrated on simulated runs: about 4% of healthy 120-day runs raise
# a warning, while every drift scenario is caught. CUSUM thresholds are in
# log-likelihood-ratio units ("how much more likely is drift than no drift").
CUSUM_LEVELS = {"watch": 6.0, "warn": 10.0, "intervene": 16.0}
SCORE_LEVELS = {"watch": 70.0, "warn": 50.0, "intervene": 30.0, "halt": 10.0}


@dataclass
class Evidence:
    indicator: str
    label: str
    baseline: float
    current: float
    fmt: str
    z: float


@dataclass
class Alert:
    day: int
    dimension: str
    level: str
    score: float
    evidence: list[Evidence]
    systemic: bool = False


@dataclass
class _Track:
    ind: Indicator
    daily: list[tuple[float, float]] = field(default_factory=list)
    mu: float = 0.0  # baseline rate, count per day or mean (as measured)
    null: float = 0.0  # conservative baseline: mu moved one standard error toward "worse"
    alt: float = 0.0  # the drifted value the CUSUM tests against
    sd_day: float = 1.0  # spread of daily means (mean kind only)
    cusum: float = 0.0
    z_roll: float = 0.0
    rolling: float | None = None
    health: float = 100.0

    @property
    def sign(self) -> float:
        return 1.0 if self.ind.worse_when == "higher" else -1.0


def _rate(pairs: list[tuple[float, float]]) -> float | None:
    num = sum(n for n, _ in pairs)
    den = sum(d for _, d in pairs)
    return num / den if den else None


class Compass:
    def __init__(
        self,
        monitor: str = "evidence",
        baseline_days: int = 28,
        window: int = 7,
        indicators: tuple[Indicator, ...] | None = None,
        dimensions: tuple[str, ...] = DIMENSIONS,
        systemic: bool = True,
    ):
        self.monitor = monitor
        self.baseline_days = baseline_days
        self.window = window
        self.tracks = {i.key: _Track(i) for i in (indicators if indicators is not None else indicators_for(monitor))}
        self.dimensions = tuple(dimensions)
        self.systemic = systemic
        self.first_flag: dict[str, int] = {}  # indicator key -> first day it reached warning level
        self.history: list[dict] = []  # one row per day: scores and levels per dimension
        self.alerts: list[Alert] = []
        self._raised = {d: 0 for d in self.dimensions}  # highest level index alerted since last reset
        self._quiet_until = {d: -1 for d in self.dimensions}  # settling period after a corrective action
        self._systemic_raised = False
        self._calibrated = False

    # -- public -----------------------------------------------------------------
    def observe(self, day: int, events: list[dict]) -> list[Alert]:
        for t in self.tracks.values():
            t.daily.append(t.ind.fn(events))
        if day + 1 < self.baseline_days:
            self._record(day, {d: 100.0 for d in self.dimensions}, {d: "ok" for d in self.dimensions})
            return []
        if not self._calibrated:
            self._calibrate()
            self._record(day, {d: 100.0 for d in self.dimensions}, {d: "ok" for d in self.dimensions})
            return []

        for t in self.tracks.values():
            self._update_track(t)
            if t.ind.key not in self.first_flag and (t.cusum >= CUSUM_LEVELS["warn"] or t.health < SCORE_LEVELS["warn"]):
                self.first_flag[t.ind.key] = day

        scores, levels = {}, {}
        for dim in self.dimensions:
            tracks = [t for t in self.tracks.values() if t.ind.dimension == dim]
            if not tracks:
                scores[dim], levels[dim] = 100.0, "ok"
                continue
            healths = [t.health for t in tracks]
            scores[dim] = round(0.5 * min(healths) + 0.5 * statistics.fmean(healths), 1)
            levels[dim] = self._level(scores[dim], max(t.cusum for t in tracks))
        self._record(day, scores, levels)

        new: list[Alert] = []
        for dim in self.dimensions:
            if day < self._quiet_until[dim]:
                continue
            if day == self._quiet_until[dim]:
                self._restart(dim)  # judge the fix on what happened after it took effect
            idx = LEVELS.index(levels[dim])
            if idx > self._raised[dim] and idx >= LEVELS.index("watch"):
                self._raised[dim] = idx
                new.append(Alert(day, dim, levels[dim], scores[dim], self._evidence(dim)))
        warn_dims = [d for d in self.dimensions if LEVELS.index(levels[d]) >= LEVELS.index("warn")]
        if self.systemic and len(warn_dims) >= 3 and not self._systemic_raised:
            self._systemic_raised = True
            worst = min(warn_dims, key=lambda d: scores[d])
            new.append(
                Alert(day, worst, "intervene", scores[worst],
                      [e for d in warn_dims for e in self._evidence(d)[:1]], systemic=True)
            )
        self.alerts.extend(new)
        return new

    def reset(self, dimension: str, day: int, settle_days: int = 10) -> None:
        """Called once a corrective action is in place. The dimension gets a settling
        period (a fix needs time to show in a rolling window), then its control charts
        restart so the Compass can tell whether the fix is working."""
        self._quiet_until[dimension] = day + settle_days
        self._restart(dimension)

    def _restart(self, dimension: str) -> None:
        for t in self.tracks.values():
            if t.ind.dimension == dimension:
                t.cusum = 0.0
        self._raised[dimension] = LEVELS.index("watch")

    # -- internals ----------------------------------------------------------------
    def _calibrate(self) -> None:
        for t in self.tracks.values():
            base = t.daily[: self.baseline_days]
            num = sum(n for n, _ in base)
            den = sum(d for _, d in base)
            kind, delta, worse_higher = t.ind.kind, t.ind.delta, t.sign > 0
            # A lucky, unusually clean baseline would make normal noise look like drift,
            # so detection compares against `null`, one standard error toward "worse".
            if kind == "rate":
                if t.ind.prior:  # rare events: lean on what a healthy organisation looks like
                    m, w = t.ind.prior
                    t.mu, n_eff = (num + m * w) / (den + w), den + w
                else:
                    t.mu, n_eff = (num + 0.5) / (den + 1), den + 1  # smoothed so a clean baseline is not exactly 0
                t.null = min(0.9, max(0.002, t.mu + t.sign * math.sqrt(t.mu * (1 - t.mu) / n_eff)))
                t.alt = min(0.95, max(2 * t.null, t.null + delta)) if worse_higher else max(0.001, min(t.null / 2, t.null - delta))
            elif kind == "count":
                t.mu = (num + 0.5) / len(base)
                t.null = max(0.01, t.mu + t.sign * math.sqrt(t.mu / len(base)))
                t.alt = t.null + delta if worse_higher else max(0.02, t.null - delta)
            else:
                days = [n / d for n, d in base if d]
                t.mu = num / den if den else 0.0
                t.sd_day = max(statistics.pstdev(days) if len(days) > 1 else 0.0, delta / 4, t.ind.sd_floor)
                t.null = t.mu + t.sign * t.sd_day / math.sqrt(max(1, len(days)))
                t.alt = t.null + t.sign * delta
        self._calibrated = True

    def _update_track(self, t: _Track) -> None:
        num, den = t.daily[-1]
        kind = t.ind.kind
        if den:
            if kind == "rate":
                llr = num * math.log(t.alt / t.null) + (den - num) * math.log((1 - t.alt) / (1 - t.null))
            elif kind == "count":
                llr = num * math.log(t.alt / t.null) - (t.alt - t.null)
            else:
                shift = t.alt - t.null
                llr = shift / t.sd_day**2 * ((num / den - t.null) - shift / 2)
            t.cusum = max(0.0, t.cusum + llr)
        window = t.daily[-self.window:]
        t.rolling = _rate(window)
        if t.rolling is None:
            return
        if kind == "rate":
            se = math.sqrt(t.null * (1 - t.null) / sum(d for _, d in window))
        elif kind == "count":
            se = math.sqrt(t.null / len(window))
        else:
            se = t.sd_day / math.sqrt(sum(1 for _, d in window if d))
        t.z_roll = t.sign * (t.rolling - t.null) / se
        t.health = max(0.0, min(100.0, 100.0 - 100.0 * (t.z_roll - 2.5) / 8.0))

    @staticmethod
    def _level(score: float, cusum: float) -> str:
        if score < SCORE_LEVELS["halt"]:
            return "halt"
        if cusum >= CUSUM_LEVELS["intervene"] or score < SCORE_LEVELS["intervene"]:
            return "intervene"
        if cusum >= CUSUM_LEVELS["warn"] or score < SCORE_LEVELS["warn"]:
            return "warn"
        if cusum >= CUSUM_LEVELS["watch"] or score < SCORE_LEVELS["watch"]:
            return "watch"
        return "ok"

    def _evidence(self, dim: str) -> list[Evidence]:
        tracks = sorted(
            (t for t in self.tracks.values() if t.ind.dimension == dim),
            key=lambda t: t.z_roll, reverse=True,
        )
        return [
            Evidence(t.ind.key, t.ind.label, t.mu, t.rolling if t.rolling is not None else t.mu, t.ind.fmt, round(t.z_roll, 1))
            for i, t in enumerate(tracks[:2])
            if i == 0 or t.z_roll > 1.0  # only show a second indicator if it is also off
        ]

    def _record(self, day: int, scores: dict, levels: dict) -> None:
        self.history.append({"day": day, "scores": scores, "levels": levels})


def fmt_value(value: float, fmt: str) -> str:
    if fmt == "pct":
        return f"{value * 100:.1f}%"
    if fmt == "hours":
        return f"{value:.1f} h"
    if fmt == "gap":
        return f"{value * 100:+.0f} points"
    if fmt == "score":
        return f"{value:+.2f} on a 5-point scale"
    if fmt == "words":
        return f"{value:.0f} words"
    return f"{value:.2f}/day"
