"""Private integration of the bounded Codex capture and paired journal contract."""

from __future__ import annotations

from typing import Any

from agent_navigation import parse_trace
from trace_accounting import public_trace


def evaluate_trial(
    capture: dict[str, Any],
    *, arm: str,
    allowed_atlas_tools: frozenset[str],
    source_unchanged: bool,
    audit_marker: str,
) -> tuple[str, dict[str, Any] | None, str | None]:
    """Return the terminal state, observed tool metrics, and private answer for grading."""
    if arm not in {"atlas", "plain"} or bool(allowed_atlas_tools) != (arm == "atlas"):
        raise ValueError("navigation permissions must match the locked experimental arm")
    if capture["outcome"] != "completed":
        return capture["outcome"], None, None
    if not source_unchanged:
        return "isolation_failure", None, None

    raw = capture["stdout"]
    observed = public_trace(raw, output_was_capped=False, allowed_atlas_tools=allowed_atlas_tools)
    issues = observed["trace_issues"]
    if issues.get("nonadmitted_mcp_records"):
        return "isolation_failure", observed, None
    if issues.keys() - {"provider_usage_unavailable", "invalid_output_encoding"} or any(
        category.get("without_terminal_record") for category in observed["tools"].values()
    ):
        return "audit_failure", observed, None

    try:
        response = parse_trace(raw.decode("utf-8"), audit_marker)
    except (UnicodeError, RecursionError, ValueError):
        return "audit_failure", observed, None
    if response["self_audit_error"] or not response["answer"]:
        return "audit_failure", observed, None
    return "completed", observed, response["answer"]
