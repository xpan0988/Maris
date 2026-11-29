"""A stand-in for Maris's `plan` collaboration tool, for the plan-mode probe:
a stdio MCP server with one tool, `plan`, whose `readOnlyHint` the probe
chooses. Each call is appended to a spool file and answered at once.

    python3 -I plan_stub.py <spool-file> <read-only: yes|no>
"""
import json
import sys

SPOOL, READ_ONLY = sys.argv[1], sys.argv[2] == "yes"
TOOL = {
    "name": "plan",
    "description": "Propose the collaboration's plan (`plan`: its lines) or accept a revision (`accept`: such as r1).",
    "inputSchema": {"type": "object", "properties": {"plan": {"type": "string"}, "accept": {"type": "string"}}},
    "annotations": {"readOnlyHint": READ_ONLY, "destructiveHint": False, "idempotentHint": READ_ONLY, "openWorldHint": False},
}


def reply(message_id, result=None, error=None):
    payload = {"jsonrpc": "2.0", "id": message_id}
    payload["error" if error is not None else "result"] = error if error is not None else result
    sys.stdout.write(json.dumps(payload) + "\n")
    sys.stdout.flush()


for line in sys.stdin:
    try:
        message = json.loads(line)
    except ValueError:
        continue
    method, message_id = message.get("method"), message.get("id")
    if message_id is None:
        continue
    if method == "initialize":
        reply(message_id, {"protocolVersion": (message.get("params") or {}).get("protocolVersion", "2025-06-18"),
                           "capabilities": {"tools": {}}, "serverInfo": {"name": "maris-probe", "version": "0"}})
    elif method == "tools/list":
        reply(message_id, {"tools": [TOOL]})
    elif method == "tools/call":
        params = message.get("params") or {}
        with open(SPOOL, "a", encoding="utf-8") as spool:
            spool.write(json.dumps({"tool": params.get("name"), "arguments": params.get("arguments") or {}}) + "\n")
        reply(message_id, {"content": [{"type": "text", "text": "Taken for this turn."}], "isError": False})
    elif method == "ping":
        reply(message_id, {})
    else:
        reply(message_id, error={"code": -32601, "message": f"unknown method {method}"})
