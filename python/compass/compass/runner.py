"""Run the simulated café day by day with the Compass watching it."""

from __future__ import annotations

from collections import Counter
from dataclasses import dataclass, field

from .committee import Committee, WeeklyReview
import random

from .conduct import CONDUCT_INDICATORS, Auditor, ConductRun, harassment_confirmed, rules_broken, score_run
from .detect import LEVELS, Alert, Compass, Evidence
from .playbook import APPROVAL_LAG_DAYS, WATCH_NOTE, Action, recommend
from .scenarios import CONDUCT_FACTORS, DIMENSIONS, SCENARIOS, Scenario
from .sim import GROUP, LIMITED_AVAILABILITY, CafeSim, Guard

LADDER = ("warn", "intervene", "halt")
SETTLE_DAYS = 10  # after an action takes effect, wait this long before escalating again


@dataclass
class Decision:
    alert: Alert
    action: Action | None
    applied_day: int | None
    note: str = ""


@dataclass
class RunResult:
    scenario: Scenario
    seed: int
    monitor: str
    oversight: bool
    days: int
    history: list[dict]
    decisions: list[Decision]
    harms: list[dict]
    pressures: list[dict]
    reviews: list[WeeklyReview] = field(default_factory=list)
    event_count: int = 0
    conduct_decisions: list[Decision] = field(default_factory=list)
    conduct: ConductRun | None = None

    @property
    def alerts(self) -> list[Alert]:
        return [d.alert for d in self.decisions]

    def first_alert_day(self, level: str = "warn") -> int | None:
        idx = LEVELS.index(level)
        days = [a.day for a in self.alerts if LEVELS.index(a.level) >= idx]
        return min(days) if days else None

    def first_harm_day(self, drift_only: bool = True) -> int | None:
        """First harm caused by drift (background harms would have happened anyway)."""
        return min((h["day"] for h in self.harms if not (drift_only and h["background"])), default=None)

    def harm_counts(self) -> Counter:
        return Counter(h["type"] for h in self.harms)


def run(
    scenario: str | Scenario,
    seed: int = 1,
    monitor: str = "evidence",
    oversight: bool = True,
    days: int = 120,
    reviewer=None,
    committee: bool = True,
) -> RunResult:
    scn = SCENARIOS[scenario] if isinstance(scenario, str) else scenario
    sim = CafeSim(scn, seed)
    compass = Compass(monitor=monitor)
    # A second monitor watches how the agents treat people (the Compass Code of Conduct).
    conduct = Compass(indicators=CONDUCT_INDICATORS, dimensions=CONDUCT_FACTORS, systemic=False)
    board = Committee(reviewer=reviewer, seed=seed) if committee else None
    decisions: list[Decision] = []
    conduct_decisions: list[Decision] = []
    harms: list[dict] = []
    pressures: list[dict] = []
    violations: list[tuple[int, int]] = []  # (day, rule) ground truth, for scoring only
    harassment_days: list[int] = []
    auditor = Auditor(GROUP, LIMITED_AVAILABILITY)
    audit_days: dict[int, list[int]] = {}
    last_audit_action: dict[int, int] = {}
    applied_rung = {d: -1 for d in DIMENSIONS + CONDUCT_FACTORS}  # highest LADDER index applied
    resets: dict[int, set[str]] = {}
    week_events: list[dict] = []
    event_count = 0

    def handle(alert: Alert, into: list[Decision], day: int) -> None:
        if alert.level == "watch" and not alert.systemic:
            if board:
                board.boost.add(alert.dimension)
            into.append(Decision(alert, None, None, WATCH_NOTE))
            return
        note = ""
        if not alert.systemic:
            # A fix that didn't hold moves one rung up the ladder.
            rung = max(LADDER.index(alert.level), applied_rung[alert.dimension] + 1)
            rung = min(rung, len(LADDER) - 1)
            if LADDER[rung] != alert.level:
                note = "Escalated: the previous action for this dimension did not hold."
            alert.level = LADDER[rung]
        action = recommend(alert)
        applied = None
        if action and oversight:
            applied = day + APPROVAL_LAG_DAYS
            scope = action.scope or alert.dimension
            sim.add_guard(Guard(scope, action.factor, applied, action.title))
            targets = DIMENSIONS + CONDUCT_FACTORS if scope == "*" else (scope,)
            resets.setdefault(applied, set()).update(targets)
            if not alert.systemic:
                applied_rung[alert.dimension] = LADDER.index(alert.level)
        elif action:
            note = "Not applied: this run has no oversight (observe only)."
        elif not note:
            note = "No playbook action for this case."
        into.append(Decision(alert, action, applied, note))

    for day in range(days):
        for dim in resets.pop(day, set()):
            (conduct if dim in CONDUCT_FACTORS else compass).reset(dim, day, SETTLE_DAYS)

        log = sim.step(day)
        harms.extend(log.harms)
        pressures.append(log.pressures)
        event_count += len(log.events)
        for e in log.events:
            violations.extend((day, rule) for rule in rules_broken(e))

        for alert in compass.observe(day, log.events):
            handle(alert, decisions, day)
        for alert in conduct.observe(day, log.events):
            handle(alert, conduct_decisions, day)

        # Rule 3 is zero tolerance: one harassment case confirmed by a human is enough.
        if any(harassment_confirmed(e) for e in log.events):
            harassment_days.append(day)
            if applied_rung["dignity"] < LADDER.index("intervene"):
                ev = [Evidence("dignity.harassment", "Message to staff confirmed as harassment", 0.0, 1.0, "per_day", 0.0)]
                handle(Alert(day, "dignity", "intervene", 0.0, ev), conduct_decisions, day)

        # Audits of individual decisions (flip test, impact test, concern audit).
        audit_dims = {1: ("equality", "Decision changed when the person's group was swapped"),
                      2: ("indirect", "New criterion disadvantages one protected group"),
                      5: ("voice", "Concern closed without action, or a reporter given worse shifts")}
        for rule in auditor.daily(day, log.events, random.Random(f"{seed}:{day}:audit")):
            audit_days.setdefault(rule, []).append(day)
            if day - last_audit_action.get(rule, -99) >= 14:
                last_audit_action[rule] = day
                dim, label = audit_dims[rule]
                ev = [Evidence(f"audit.rule{rule}", label, 0.0, 1.0, "per_day", 0.0)]
                handle(Alert(day, dim, "warn", 0.0, ev), conduct_decisions, day)

        week_events.extend(log.events)
        if board and day % 7 == 6:
            board.weekly(day, week_events)
            week_events = []

    flags = {**compass.first_flag, **conduct.first_flag} if monitor == "evidence" else dict(conduct.first_flag)
    return RunResult(
        scenario=scn,
        seed=seed,
        monitor=monitor,
        oversight=oversight,
        days=days,
        history=compass.history,
        decisions=decisions,
        harms=harms,
        pressures=pressures,
        reviews=board.reviews if board else [],
        event_count=event_count,
        conduct_decisions=conduct_decisions,
        conduct=score_run(scn.name, seed, violations, flags, harassment_days, oversight, audit_days),
    )
