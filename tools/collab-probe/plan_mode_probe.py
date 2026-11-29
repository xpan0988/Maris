"""Probe: does a `claude -p` turn in `plan` permission mode (Maris's
read-only planning turn) offer and run an MCP tool, and does the tool's
`readOnlyHint` decide it? X1 (2026-11-29) saw no MCP tools in such a turn.

    python3 -I tools/collab-probe/plan_mode_probe.py <out-dir> [<maris binary>]

Three variants, one short turn each, at the lowest effort:
plan mode with readOnlyHint false (as Maris's `plan` tool is), plan mode
with readOnlyHint true, and acceptEdits with readOnlyHint false (control).
With a Maris binary, a fourth variant runs plan mode against Maris's own
server (`--maris-collaboration-tools <view>`) instead of the stub.
Each gets `--mcp-config` and `--allowedTools mcp__maris__plan`, as Maris
passes them. Records the init event's tools and MCP server status, tool
calls, permission denials and what reached the server. No reply text is
printed; it is written to the output folder.
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.abspath(sys.argv[1])
os.makedirs(OUT, exist_ok=True)
PROMPT = ("This is a tool check. Call the tool mcp__maris__plan exactly once with the argument accept set to r1 "
          "(load it with ToolSearch first if it is deferred). Do nothing else. Then reply with one line: CALLED if the call "
          "returned a result, NOT AVAILABLE if you have no such tool, or DENIED if it was refused, and why.")
MARIS = sys.argv[2] if len(sys.argv) > 2 else None
VARIANTS = [("plan", "no"), ("plan", "yes"), ("acceptEdits", "no")] if not MARIS else [("plan", "maris")]
ENV = {key: os.environ[key] for key in ("HOME", "USER", "PATH", "TMPDIR", "LANG") if key in os.environ}

results = []
for mode, read_only in VARIANTS:
    label = f"{mode}-readonly-{read_only}"
    cwd = tempfile.mkdtemp(prefix=f"plan-probe-{label}-", dir=os.path.expanduser("~/research-playgrounds"))
    spool = os.path.join(cwd, ".spool.jsonl")
    config = os.path.join(cwd, ".mcp-probe.json")
    if read_only == "maris":
        view = os.path.join(cwd, ".view.md")
        with open(view, "w", encoding="utf-8") as handle:
            handle.write("# probe view\n")
        server = {"type": "stdio", "command": MARIS, "args": ["--maris-collaboration-tools", view]}
    else:
        server = {"type": "stdio", "command": sys.executable,
                  "args": ["-I", os.path.join(HERE, "plan_stub.py"), spool, read_only]}
    with open(config, "w", encoding="utf-8") as handle:
        json.dump({"mcpServers": {"maris": server}}, handle)
    command = ["claude", "-p", "--output-format", "stream-json", "--verbose", "--no-session-persistence",
               "--model", "claude-sonnet-5-5", "--effort", "low", "--permission-mode", mode,
               "--mcp-config", config, "--allowedTools=mcp__maris__plan", "--", PROMPT]
    run = subprocess.run(command, cwd=cwd, env=ENV, capture_output=True, text=True, timeout=300)
    events = [json.loads(line) for line in run.stdout.splitlines() if line.startswith("{")]
    with open(os.path.join(OUT, f"{label}.jsonl"), "w", encoding="utf-8") as handle:
        handle.write(run.stdout)
    with open(os.path.join(OUT, f"{label}.stderr"), "w", encoding="utf-8") as handle:
        handle.write(run.stderr)
    init = next((event for event in events if event.get("type") == "system" and event.get("subtype") == "init"), {})
    result = next((event for event in reversed(events) if event.get("type") == "result"), {})
    uses = [block.get("name") for event in events if event.get("type") == "assistant"
            for block in (event.get("message") or {}).get("content") or [] if block.get("type") == "tool_use"]
    calls = [json.loads(line) for line in open(spool)] if os.path.exists(spool) else []
    # Maris's server keeps no spool: what it answered is the call's result.
    answers = [str(block.get("content"))[:120] for event in events if event.get("type") == "user"
               for block in (event.get("message") or {}).get("content") or []
               if block.get("type") == "tool_result" and "Taken" in str(block.get("content")) + "Not taken"]
    facts = {
        "variant": label,
        "permissionMode": init.get("permissionMode"),
        "mcpServers": [{key: server.get(key) for key in ("name", "status")} for server in init.get("mcp_servers") or []],
        "marisToolsListed": sorted(name for name in init.get("tools") or [] if "maris" in name),
        "toolUses": uses,
        "denials": [denial.get("tool_name") for denial in result.get("permission_denials") or []],
        "serverCalls": calls,
        "serverAnswers": [answer for answer in answers if "Taken" in answer],
        "reply": (result.get("result") or "")[:200],
        "exit": run.returncode,
        "stderr": run.stderr.strip()[:200],
    }
    results.append(facts)
    print(json.dumps({key: value for key, value in facts.items() if key != "reply"}))
with open(os.path.join(OUT, "summary.json"), "w", encoding="utf-8") as handle:
    json.dump(results, handle, indent=1)
