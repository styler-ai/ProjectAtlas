"""Build the exact Codex launch arguments for the private paired-runner proof."""

from __future__ import annotations

from dataclasses import dataclass
import json
from pathlib import Path
import re

from agent_navigation import toml_string

DISABLED_FEATURES = (
    "apps", "plugins", "remote_plugin", "goals", "multi_agent", "multi_agent_v2",
    "skill_mcp_dependency_install",
)
READ_ONLY_ATLAS_TOOLS = frozenset({
    "atlas_session_brief", "atlas_next", "atlas_overview", "atlas_folders", "atlas_files", "atlas_search",
    "atlas_file_summary", "atlas_outline", "atlas_symbols", "atlas_symbol_relations", "atlas_slice",
})


@dataclass(frozen=True)
class BenchmarkHost:
    """The preregistered executable and complete common shell-tool surface."""

    codex: Path
    model: str
    effort: str
    search_tool: Path


@dataclass(frozen=True)
class AtlasTreatment:
    """The installed release and surfaced read-only MCP tools in the Atlas arm."""

    binary: Path
    version: str
    skill_root: Path
    tools: tuple[str, ...]


def inline_filesystem_permissions(fixture: Path, readable_paths: tuple[Path, ...]) -> str:
    entries = {":root": "deny", ":minimal": "read", ":workspace_roots": "read",
               str(fixture / ".projectatlas"): "deny"}
    entries.update({str(path): "read" for path in readable_paths})
    return '{' + ', '.join(f'{toml_string(path)}={toml_string(access)}' for path, access in entries.items()) + '}'


def build_trial_command(
    host: BenchmarkHost,
    fixture: Path,
    prompt: str,
    *, arm: str,
    treatment: AtlasTreatment | None,
) -> list[str]:
    if arm not in {"atlas", "plain"} or bool(treatment is not None) != (arm == "atlas"):
        raise ValueError("treatment parameters must exist only in the Atlas arm")
    codex = host.codex.resolve(strict=True)
    search = host.search_tool.resolve(strict=True)
    fixture = fixture.resolve(strict=True)
    if not fixture.is_dir() or not all(path.is_file() for path in (codex, search)):
        raise ValueError("the locked host executables and exact fixture must exist")
    if search.name != "rg":
        raise ValueError("the isolated search-tool path must provide rg")

    args = [str(codex), "exec", "--json", "--ephemeral", "--ignore-user-config", "--ignore-rules",
            "--skip-git-repo-check", "--color", "never", "--strict-config", "--cd", str(fixture),
            "--model", host.model]
    config = {
        "default_permissions": "benchmark-source",
        "permissions.benchmark-source.network.enabled": False,
        "approval_policy": "never",
        "model_reasoning_effort": host.effort,
        "allow_login_shell": False,
        "web_search": "disabled",
        "shell_environment_policy.inherit": "none",
        "shell_environment_policy.set.PATH": f"{search.parent}:/usr/bin:/bin",
        "features.skip_host_skill_discovery": True,
        "suppress_unstable_features_warning": True,
    }
    config.update({f"features.{feature}": False for feature in DISABLED_FEATURES})
    readable = (codex, search)
    if treatment is not None:
        binary = treatment.binary.resolve(strict=True)
        skill = treatment.skill_root.resolve(strict=True)
        if not binary.is_file() or not (skill / 'SKILL.md').is_file():
            raise ValueError("Atlas release binary and packaged skill must exist")
        if binary.is_relative_to(fixture) or binary.is_relative_to(skill):
            raise ValueError("Atlas runtime overlaps the source shell's readable roots")
        if not re.fullmatch(r"\d+\.\d+\.\d+(?:-rc[0-9]+)?", treatment.version):
            raise ValueError("invalid locked ProjectAtlas release version")
        if (not treatment.tools or len(set(treatment.tools)) != len(treatment.tools)
                or not set(treatment.tools) <= READ_ONLY_ATLAS_TOOLS):
            raise ValueError("Atlas treatment requires a unique read-only tool inventory")
        readable = (*readable, skill)
        config.update({
            "mcp_servers.projectatlas.command": str(binary),
            "mcp_servers.projectatlas.args": ["--require-version", treatment.version, "mcp"],
            "mcp_servers.projectatlas.cwd": str(fixture),
            "mcp_servers.projectatlas.env.PROJECTATLAS_NO_TELEMETRY": "1",
            "mcp_servers.projectatlas.required": True,
            "mcp_servers.projectatlas.default_tools_approval_mode": "prompt",
            "mcp_servers.projectatlas.enabled_tools": list(treatment.tools),
        })
        for tool in treatment.tools:
            config[f"mcp_servers.projectatlas.tools.{tool}.approval_mode"] = "approve"
        prompt += (f"\n\nRead the packaged ProjectAtlas skill at {skill / 'SKILL.md'}. "
                   "Use the available ProjectAtlas MCP tools for Atlas navigation.")

    args.extend(("-c", "permissions.benchmark-source.filesystem=" + inline_filesystem_permissions(fixture, readable)))
    for key, value in config.items():
        args.extend(('-c', f'{key}={json.dumps(value, ensure_ascii=False)}'))
    args.append(prompt)
    return args
