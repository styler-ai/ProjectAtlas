import json
from pathlib import Path

from trace_accounting import public_trace

SECRET = "/private/absolute/token-fake"
shell = {"type": "command_execution", "id": "shell", "command": SECRET}
mcp = {"type": "mcp_tool_call", "id": "atlas", "server": "projectatlas", "tool": "atlas_search",
       "arguments": {"query": SECRET}}
result = {"content": [{"type": "text", "text": "é"}], "isError": False}
usage = {"input_tokens": 62, "cached_input_tokens": 4, "cache_write_input_tokens": 0, "output_tokens": 18}


def row(kind, item):
    return {"type": kind, "item": item}


def capture(*events):
    return "".join(json.dumps(event, ensure_ascii=False) + "\n" for event in events).encode()


base = [
    row("item.started", shell),
    row("item.updated", {**shell, "aggregated_output": "partial"}),
    row("item.completed", {**shell, "exit_code": 0, "aggregated_output": "é\n"}),
    row("item.completed", {**mcp, "result": result, "status": "completed"}),
    row("item.completed", {"id": "answer", "type": "agent_message", "text": SECRET}),
    {"type": "turn.completed", "usage": usage},
]
success = public_trace(capture(*base), output_was_capped=False, allowed_atlas_tools=frozenset({"atlas_search"}))
assert success["scope"] == "complete captured tool lifecycles"
assert success["tools"]["shell"] == {
    "initiated": 1, "observed_output_bytes": 3, "observed_output_records": 1, "succeeded": 1,
}
assert success["tools"]["mcp"]["succeeded"] == 1
assert success["tools"]["mcp"]["observed_output_bytes"] > len("é".encode())
assert success["provider_usage"] == usage
assert SECRET not in json.dumps(success)

failed_tool = {**mcp, "status": "completed", "result": {**result, "isError": True}}
failed = public_trace(capture(row("item.completed", failed_tool), base[-1]),
                      output_was_capped=False, allowed_atlas_tools=frozenset({"atlas_search"}))
assert failed["tools"]["mcp"]["failed"] == 1 and "succeeded" not in failed["tools"]["mcp"]

control = public_trace(capture(*base), output_was_capped=False, allowed_atlas_tools=frozenset())
assert control["trace_issues"]["nonadmitted_mcp_records"] == 1

partial = public_trace(capture(row("item.started", shell), base[3]) + b'{"type":',
                       output_was_capped=True, allowed_atlas_tools=frozenset({"atlas_search"}))
assert partial["scope"] == "trace coverage incomplete"
assert partial["tools"]["shell"] == {"initiated": 1, "without_terminal_record": 1}
assert partial["trace_issues"]["capture_capped"] == partial["trace_issues"]["invalid_events"] == 1
assert partial["provider_usage"] is None

conflict = public_trace(capture(*base[:-1], base[2], base[-1], base[2], base[-1]), output_was_capped=False,
                        allowed_atlas_tools=frozenset({"atlas_search"}))
assert conflict["trace_issues"]["conflicting_item_lifecycle"] == 1
assert conflict["trace_issues"]["items_after_completed_turn"] == 1
assert conflict["tools"]["shell"]["succeeded"] == 1 and conflict["provider_usage"] is None

missing_result = public_trace(capture(row("item.completed", {**shell, "exit_code": 7}),
                                      {"type": "turn.completed", "usage": {"input_tokens": -1}}),
                              output_was_capped=False, allowed_atlas_tools=frozenset())
assert missing_result["tools"]["shell"] == {"failed": 1, "initiated": 1, "without_output_observation": 1}
assert missing_result["provider_usage"] is None

malformed = public_trace(capture(
    {"type": "item.completed", "item": {"type": []}},
    row("item.started", {**mcp, "tool": []}),
    base[-1],
) + b'{"value":NaN}\n', output_was_capped=False, allowed_atlas_tools=frozenset())
assert malformed["trace_issues"]["invalid_items"] == 1
assert malformed["trace_issues"]["nonadmitted_mcp_records"] == 1
assert malformed["trace_issues"]["invalid_events"] == 1

invalid_unicode = json.dumps(
    row("item.completed", {**shell, "id": "malformed-unicode", "exit_code": 0, "aggregated_output": chr(0xd800)})
).encode() + b"\n"
unicode_result = public_trace(capture(*base[:-1]) + invalid_unicode + capture(base[-1]),
                              output_was_capped=False, allowed_atlas_tools=frozenset({"atlas_search"}))
assert unicode_result["scope"] == "trace coverage incomplete"
assert unicode_result["trace_issues"]["invalid_output_encoding"] == 1
assert unicode_result["tools"]["shell"]["observed_output_bytes"] == 3
assert unicode_result["tools"]["shell"]["without_output_observation"] == 1

private_keys = json.dumps([success, failed, control, partial, conflict, missing_result])
assert all(key not in private_keys for key in [SECRET, '"arguments"', '"command"', '"result"'])

print(json.dumps({
    "checks": ["UTF-8 terminal output and deduplication", "MCP error under transport completion",
               "control rejects an MCP call", "capped partial trace and missing counter",
               "conflicting lifecycle and duplicate terminal turn", "absent output and invalid usage",
               "malformed item and nonfinite data rejection", "invalid Unicode output is not counted", "no raw payload in public summary"],
    "model_trials": 0, "scope": "synthetic event controls",
}, indent=2))
