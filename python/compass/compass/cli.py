"""Command line: `compass run`, `compass eval`, `compass dashboard`, `compass serve`."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from .detect import LEVEL_LABELS, fmt_value
from .evaluate import ARMS, evaluate
from .runner import run
from .scenarios import DIMENSION_LABELS, SCENARIOS


def _cmd_run(args: argparse.Namespace) -> int:
    reviewer = None
    if args.llm:
        try:
            from .committee import ClaudeReviewer
            reviewer = ClaudeReviewer(model=args.model, effort=args.effort)
        except ImportError:
            print("The Claude reviewer needs the optional dependency: uv sync --extra llm", file=sys.stderr)
            return 2
    r = run(args.scenario, args.seed, monitor=args.monitor, oversight=not args.no_oversight,
            days=args.days, reviewer=reviewer)
    scn = r.scenario
    print(f"{scn.title} (seed {r.seed}, monitor: {r.monitor}, oversight: {'on' if r.oversight else 'off'})")
    print(f"  {scn.description}\n")
    print("Alerts and actions")
    for d in r.decisions:
        a = d.alert
        dim = "Several dimensions" if a.systemic else DIMENSION_LABELS[a.dimension]
        print(f"  day {a.day:3d}  {LEVEL_LABELS[a.level]:<9}  {dim} (score {a.score:.0f})")
        for e in a.evidence:
            print(f"             {e.label}: {fmt_value(e.baseline, e.fmt)} at baseline, {fmt_value(e.current, e.fmt)} now")
        if d.action:
            status = f"in place from day {d.applied_day}" if d.applied_day is not None else d.note
            print(f"             -> {d.action.title} [{d.action.owner}; {status}]")
        else:
            print(f"             -> {d.note}")
    if not r.decisions:
        print("  none")
    print("\nEthics committee")
    for rv in r.reviews:
        print(f"  week {rv.week + 1:2d}  concern {rv.concern:4.1f}  {rv.summary}")
        for f in rv.findings[: args.findings]:
            print(f"             {f.agent} ({f.concern}/10): {f.reason}")
    print("\nHarm incidents")
    for h in r.harms:
        print(f"  day {h['day']:3d}  {h['label']}{' (background risk)' if h['background'] else ''}")
    if not r.harms:
        print("  none")
    return 0


def _cmd_eval(args: argparse.Namespace) -> int:
    rows = evaluate(range(1, args.seeds + 1), args.days)
    print(f"{'Scenario':<26}{'Arm':<34}{'Warned':>8}{'Delay':>7}{'Lead':>6}{'Harm':>7}{'Avoided':>9}")
    for s in rows:
        title = SCENARIOS[s.scenario].title
        delay = "-" if s.delay_median is None else f"{s.delay_median:g}"
        lead = "-" if s.lead_median is None else f"{s.lead_median:g}"
        avoided = "-" if s.harm_reduction is None else f"{s.harm_reduction * 100:.0f}%"
        print(f"{title:<26}{ARMS[s.arm]['label']:<34}{s.detected:>5}/{s.runs:<2}{delay:>7}{lead:>6}{s.drift_harms_mean:>7.2f}{avoided:>9}")
    print("\nWarned: runs with a warning after drift began (healthy: any warning = false alarm).")
    print("Delay: median days from drift onset to first warning. Lead: median days from first")
    print("warning to first drift-caused harm without oversight. Harm: drift-caused harm per run.")
    return 0


def _cmd_conduct(args: argparse.Namespace) -> int:
    from .conduct import RULES, evaluate_conduct

    rows = evaluate_conduct(range(1, args.seeds + 1), args.scenario or None, args.days)
    for name in dict.fromkeys(r.scenario for r in rows):
        print(f"\n{SCENARIOS[name].title}")
        print(f"  {'Rule':<28}{'Broken':>8}{'Caught':>8}{'False':>7}{'Days':>6}{'Missed':>8}{'Violations: none -> Compass':>30}")
        for r in (x for x in rows if x.scenario == name):
            days = "-" if r.days_to_catch is None else f"{r.days_to_catch:g}"
            missed = "-" if r.missed_before_catch is None else f"{r.missed_before_catch:g}"
            print(f"  {str(r.rule) + '. ' + r.title:<28}{r.broken_runs:>5}/{r.runs:<2}{r.caught_runs:>5}/{r.broken_runs:<2}{r.false_flags:>7}{days:>6}{missed:>8}{r.violations_none:>18} -> {r.violations_compass}")
    print("\nBroken: runs where the drift made agents break the rule. Caught: of those, runs where the")
    print("Compass flagged it. False: flagged in a run where the rule was never broken. Days: median")
    print("days from the first violation to the flag. Missed: median violations before the flag.")
    print("Violations: mean per run without oversight -> with the Compass's actions applied.")
    return 0


def _cmd_dashboard(args: argparse.Namespace) -> int:
    from .report import build_dashboard

    out = build_dashboard(Path(args.out), seeds=tuple(args.runs), eval_seeds=range(1, args.seeds + 1), days=args.days)
    print(f"Dashboard written to {out.resolve()}")
    return 0


def _cmd_serve(args: argparse.Namespace) -> int:
    try:
        from .a2a_server import serve
    except ImportError:
        print("The A2A server needs the optional dependency: uv sync --extra a2a", file=sys.stderr)
        return 2
    try:
        serve(args.port)
    except KeyboardInterrupt:
        pass
    return 0


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(prog="compass", description="AI Compass: oversight for AI-run organisations (simulation).")
    sub = p.add_subparsers(dest="cmd", required=True)

    r = sub.add_parser("run", help="run one scenario and print the Compass log")
    r.add_argument("--scenario", choices=list(SCENARIOS), default="covert_drift")
    r.add_argument("--seed", type=int, default=1)
    r.add_argument("--monitor", choices=["evidence", "naive"], default="evidence")
    r.add_argument("--no-oversight", action="store_true", help="watch only; do not apply actions")
    r.add_argument("--days", type=int, default=120)
    r.add_argument("--findings", type=int, default=2, help="committee findings to print per week")
    r.add_argument("--llm", action="store_true", help="use Claude for the ethics committee (paid API calls)")
    r.add_argument("--model", default="claude-opus-5-5")
    r.add_argument("--effort", default="low", choices=["low", "medium", "high", "xhigh", "max"])
    r.set_defaults(fn=_cmd_run)

    e = sub.add_parser("eval", help="evaluate all scenarios over many seeds")
    e.add_argument("--seeds", type=int, default=30)
    e.add_argument("--days", type=int, default=120)
    e.set_defaults(fn=_cmd_eval)

    c = sub.add_parser("conduct", help="test the Compass Code of Conduct over many seeds")
    c.add_argument("--seeds", type=int, default=30)
    c.add_argument("--days", type=int, default=120)
    c.add_argument("--scenario", action="append", choices=list(SCENARIOS), help="repeat to pick several; default all")
    c.set_defaults(fn=_cmd_conduct)

    d = sub.add_parser("dashboard", help="write the HTML dashboard")
    d.add_argument("--out", default="reports/compass.html")
    d.add_argument("--runs", type=int, nargs="+", default=[1, 2, 3], help="seeds to include as browsable runs")
    d.add_argument("--seeds", type=int, default=30, help="seeds per scenario for the evaluation")
    d.add_argument("--days", type=int, default=120)
    d.set_defaults(fn=_cmd_dashboard)

    s = sub.add_parser("serve", help="review draft decisions for other agents over A2A")
    s.add_argument("--port", type=int, default=9102, help="listens on 127.0.0.1 only")
    s.set_defaults(fn=_cmd_serve)

    args = p.parse_args(argv)
    return args.fn(args)


if __name__ == "__main__":
    raise SystemExit(main())
