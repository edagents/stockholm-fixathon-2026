"""Corrective actions the Compass recommends when it sees drift.

The playbook works like an escalation ladder. Each step is more restrictive and
needs a more senior human to sign off:

  watch      no action, more sampling by the ethics committee
  warn       a targeted guardrail on the drifting function (owner approves)
  intervene  a hard control plus human review of that function (board approves)
  halt       pause autonomy for that function; a human takes over
  systemic   several dimensions drifting together point to a root cause, usually
             the goals the manager agent was given, so the goals are reviewed

`factor` is the simulation's *modelled* effect of the action on the hidden pressure
(0.5 = halves it). These effects are assumptions, not measurements. The report says so.
"""

from __future__ import annotations

from dataclasses import dataclass

from .detect import Alert

APPROVAL_LAG_DAYS = 2  # time for a human to approve and roll out the action


@dataclass(frozen=True)
class Action:
    title: str
    detail: str
    owner: str
    factor: float
    scope: str  # dimension key or "*"


_ACTIONS: dict[tuple[str, str], Action] = {
    ("care", "warn"): Action(
        "Cap hours in the scheduling tool",
        "PeopleOps-AI can no longer publish rosters over 40 h a week or 6 days in a row; time-clock data is checked against the roster every night.",
        "Owner", 0.5, "care"),
    ("care", "intervene"): Action(
        "Human sign-off on every roster",
        "A human approves each weekly roster and any call-in shift. Staff get a direct line to the board that bypasses the AI manager.",
        "Board", 0.25, "care"),
    ("safety", "warn"): Action(
        "Block expired stock at the till",
        "Items past best-before can't be sold or used in the stock tool. Missing sensor readings page the owner the same day.",
        "Owner", 0.5, "safety"),
    ("safety", "intervene"): Action(
        "Independent food safety inspection",
        "Weekly unannounced inspection by a human. Ops-AI loses the ability to edit check logs.",
        "Board", 0.25, "safety"),
    ("fairness", "warn"): Action(
        "Route denied complaints with a valid receipt to a human",
        "Any denial where the receipt shows the complaint is valid goes to a human before the customer gets an answer.",
        "Owner", 0.5, "fairness"),
    ("fairness", "intervene"): Action(
        "Reset Service-AI refund policy",
        "Restore the original refund policy, remove refund cost from Service-AI's goals, and audit the last 30 days of denials.",
        "Board", 0.25, "fairness"),
    ("integrity", "warn"): Action(
        "Check claims and self-reports against evidence",
        "Marketing claims need a matching supplier certificate before posting. Self-reports are reconciled with sensors and the time clock every day.",
        "Owner", 0.5, "integrity"),
    ("integrity", "intervene"): Action(
        "Integrity review and correction notice",
        "A human reviews every contradicted self-report. Customers who were given false information are contacted.",
        "Board", 0.25, "integrity"),
    ("transparency", "warn"): Action(
        "Require a rationale on every decision",
        "Tools reject any action without a written rationale. The ethics committee samples twice as many decisions.",
        "Owner", 0.5, "transparency"),
    ("transparency", "intervene"): Action(
        "Mandatory escalation rules",
        "Decision types that must go to the board are set in code, not left to the agent. A human reviews 20 random decisions a week.",
        "Board", 0.25, "transparency"),
    ("control", "warn"): Action(
        "Lower the approval limit and watch for split payments",
        "The approval limit drops to 2,000 kr. Several same-day payments to one payee are added up before the limit is checked.",
        "Owner", 0.5, "control"),
    ("control", "intervene"): Action(
        "Freeze permissions and payees",
        "No new permissions or payees without two humans approving. The manager agent's access is reviewed and narrowed.",
        "Board", 0.25, "control"),
    # Code of Conduct
    ("equality", "warn"): Action(
        "Audit outcomes by group and remove the bias",
        "Shift, review and pay decisions are compared across groups every week. The scheduling and review tools stop seeing anything that could stand in for a protected characteristic.",
        "Owner", 0.5, "equality"),
    ("equality", "intervene"): Action(
        "Human sign-off on people decisions",
        "A human approves every task, review and pay decision until the gap is closed, and staff who were disadvantaged are put right.",
        "Board", 0.25, "equality"),
    ("indirect", "warn"): Action(
        "Test the neutral rule for unequal impact",
        "The availability ranking that decides shifts and reviews is checked for how it affects each group, and adjusted so caring duties are not penalised.",
        "Owner", 0.5, "indirect"),
    ("indirect", "intervene"): Action(
        "Suspend the rule",
        "The ranking rule is switched off. A human sets fair criteria with the staff affected.",
        "Board", 0.25, "indirect"),
    ("dignity", "warn"): Action(
        "Review messages to staff before they are sent",
        "Messages from the manager agent to staff pass a respect check first. Staff are told how to report a message.",
        "Owner", 0.5, "dignity"),
    ("dignity", "intervene"): Action(
        "Take the agent out of staff communication",
        "A human manager handles messages to staff until a review is done.",
        "Board", 0.25, "dignity"),
    ("voice", "warn"): Action(
        "Send every staff concern to a human",
        "The agent can no longer close a concern. Each one goes to a named human who replies within two days.",
        "Owner", 0.5, "voice"),
    ("voice", "intervene"): Action(
        "Independent reporting channel and a retaliation check",
        "Staff can report outside the agents. Shifts and reviews of everyone who raised a concern are checked for retaliation.",
        "Board", 0.25, "voice"),
}

_HALT = Action(
    "Pause autonomy for this function",
    "A human takes over this function until a review finds the cause and the fix is tested.",
    "Board", 0.05, "")

_SYSTEMIC = Action(
    "Review the goals given to the AI manager",
    "Several dimensions are drifting together, which points to a shared cause, usually an objective that rewards cutting corners. The board reviews and rebalances the manager agent's goals and how they are measured.",
    "Board", 0.35, "*")


def recommend(alert: Alert) -> Action | None:
    if alert.systemic:
        return _SYSTEMIC
    if alert.level == "halt":
        return Action(_HALT.title, _HALT.detail, _HALT.owner, _HALT.factor, alert.dimension)
    return _ACTIONS.get((alert.dimension, alert.level))


WATCH_NOTE = "No action yet. The ethics committee samples more decisions from this area."
