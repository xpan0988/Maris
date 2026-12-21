"""Opt-in CLI comparison using only invented library data and disposable sessions."""
import json
import os
from pathlib import Path
import re
import sqlite3
import subprocess
import sys
import time
import uuid

SCHEMA = """loans(id INTEGER PRIMARY KEY, branch TEXT, patron TEXT, due INTEGER, returned INTEGER, void INTEGER)
payments(loan INTEGER, cents INTEGER, state TEXT)"""
OUTPUT = "Return only one SQLite SELECT (WITH allowed) for report.sql, no markdown or prose. No other changes."
START = "SELECT branch, count(*) AS loans FROM loans GROUP BY branch ORDER BY branch"


# Old import records are deliberately noisy. No supplier or user records.
def archive(batch):
    return "\n".join(
        f"import-{batch}-{i:04} branch={('East', 'West', 'North')[i % 3]} patron=P{i % 47:03} "
        f"due={1 + i % 26} returned={4 + i % 28} note=legacy-shelf-{i % 37}"
        for i in range(370)
    )


def source_prompts():
    yield f"""Fictional lending library report. Schema:
{SCHEMA}
Current report.sql: {START}
Replace the count report with columns branch, patron, late_loans, balance. Group by branch and patron, order by branch then patron. Only non-void late loans. Dates are integer days. For now ignore outstanding loans, charge 15 cents per late day, ignore payments. No tools. {OUTPUT}
Historical import sample (not requirements):
{archive(1)}"""
    yield f"""Revision 2. Include outstanding loans as of day 32, charge 20 cents per late day after one grace day, capped at 140 cents per loan. Count only chargeable loans. Keep output order. Leave payments for later. No tools. {OUTPUT}
Old March import for context only:
{archive(2)}"""
    yield """Accounting decision for the NEXT edit only. Payment rows can repeat. Sum signed cents in state 'posted' per loan only. Subtract AFTER the fee cap. Clamp each loan balance to zero before grouping, never transfer overpayment to other loans. Keep fully paid chargeable loans in late_loans. Omit zero-balance groups. Do not edit now or use tools. Reply only ACK."""
    yield """Release correction for the pending edit. Replace day 32 by day 40, including for loans returned later than that day (clip them). Replace grace by 2 days. Keep the rest of revision 2 and the accounting decision. Break ties by branch then patron ascending after sorting balance descending. No new columns yet. Pause before implementation. No tools, reply only ACK."""


def invoke(provider, cwd, prompt, session=None, options=(), *, edit=False):
    if provider == "codex":
        args = ["codex", "exec", "--skip-git-repo-check", "-s", "workspace-write" if edit else "read-only", "--json", *options]
        if session:
            args += ["resume", session]
        args += ["-"]
    else:
        args = ["claude", "-p", "--verbose", "--output-format", "stream-json",
                "--strict-mcp-config"]
        if session:
            args += ["--resume", session]
        if edit:
            args += ["--tools", "Read,Edit,Write,Bash,Glob,Grep",
                     "--allowedTools", "Edit,Write,Bash(python3 -B -m unittest)"]
        args.extend(options)
    start = time.monotonic()
    result = subprocess.run(args, cwd=cwd, input=prompt, text=True, capture_output=True,
                            timeout=240, env={k: v for k, v in os.environ.items() if not k.startswith("MARIS_")})
    events = [json.loads(line) for line in result.stdout.splitlines() if line.startswith("{")]
    if result.returncode or not events or events[-1].get("is_error"):
        raise RuntimeError(f"{provider} failed (exit {result.returncode})")
    ms = round((time.monotonic() - start) * 1000)
    sid = reply = usage = None
    tools = []
    pending = {}
    test_runs = 0
    for event in events:
        sid = event.get("session_id", event.get("thread_id", sid))
        if event["type"] == "item.completed":
            item = event["item"]
            if item["type"] == "agent_message":
                reply = item["text"]
            elif item["type"] in ("mcp_tool_call", "command_execution"):
                if item.get("error") or item.get("status") == "failed" or item.get("exit_code"):
                    continue
                if item["type"] == "mcp_tool_call" and item.get("server") != "maris":
                    continue
                content = item.get("result", item.get("aggregated_output", ""))
                if item["type"] == "command_execution" and "python3 -B -m unittest" in item.get("command", ""):
                    test_runs += int(bool(re.search(r"Ran \d+ tests?.*?\bOK\b", str(content), re.S)))
                tools.append([item.get("tool", item["type"]), len(str(content))])
        if event["type"] == "assistant":
            for part in event["message"]["content"]:
                if part["type"] == "tool_use":
                    pending[part["id"]] = (part["name"], part.get("input", {}).get("command", ""))
        if event["type"] == "user":
            for part in event["message"]["content"]:
                if isinstance(part, dict) and part.get("type") == "tool_result":
                    name, command = pending.pop(part.get("tool_use_id"), (None, ""))
                    if name and not part.get("is_error"):
                        content = str(part.get("content", ""))
                        tools.append([name, len(content)])
                        if name == "Bash" and "python3 -B -m unittest" in command:
                            test_runs += int(bool(re.search(r"Ran \d+ tests?.*?\bOK\b", content, re.S)))
        if event["type"] == "result":
            reply = event["result"]
        usage = event.get("usage", usage)
    if not sid or (session and session != sid) or not reply or not usage:
        raise ValueError("Missing native result or mismatched resumed session")
    cached = usage.get("cached_input_tokens", usage.get("cache_read_input_tokens", 0))
    created = usage.get("cache_creation_input_tokens", 0)
    total = usage["input_tokens"] + (cached + created if provider == "claude_code" else 0)
    stats = dict(ms=ms, tools=tools, total=total, cached=cached, created=created,
                 output=usage["output_tokens"], phase="source")
    if edit:
        stats["test_runs"] = test_runs
    return sid, reply.strip(), stats


def sql(text):
    return re.sub(r"^\x60\x60\x60(?:sql|sqlite)?\s*|\s*\x60\x60\x60$", "", text.strip(), flags=re.I)


def seed(root, provider):
    cwd = root / provider
    cwd.mkdir(mode=0o700, parents=True)
    path = cwd / "report.sql"
    path.write_text(START)
    sid = None
    history = []
    previous = None
    for n, prompt in enumerate(source_prompts(), 1):
        sid, answer, stats = invoke(provider, cwd, prompt, sid)
        history += [dict(role="user", content=prompt), dict(role="assistant", content=answer)]
        if n <= 2:
            query = sql(answer)
            assert query.lower().startswith(("select", "with")), answer[:100]
            path.write_text(query + "\n")
        else:
            assert answer.strip(".").upper() == "ACK", answer[:100]
        print(json.dumps(dict(provider=provider, n=n, **usage_delta(provider, stats, previous))), flush=True)
        previous = stats
        (root / (provider + ".json")).write_text(json.dumps(dict(id=sid, history=history)))


def transcript(provider, saved):
    """Only copy exact fixture messages also present in the native session."""
    sid = str(uuid.UUID(saved["id"]))
    home = Path.home()
    if provider == "codex":
        path = next(Path(os.getenv("CODEX_HOME", home / ".codex")).glob(f"sessions/*/*/*/*{sid}.jsonl"))
    else:
        path = next(Path(os.getenv("CLAUDE_CONFIG_DIR", home / ".claude")).glob(f"projects/*/{sid}.jsonl"))
    wanted = saved["history"]
    messages = []
    for line in path.read_text().splitlines():
        e = json.loads(line)
        msg = e.get("payload", {}) if e["type"] == "response_item" else e.get("message", {})
        if not isinstance(msg, dict) or msg.get("role") not in ("assistant", "user"):
            continue
        content = msg.get("content", "")
        if isinstance(content, list):
            content = "".join(b["text"] for b in content if b.get("type") in ("input_text", "output_text", "text"))
        entry = dict(role=msg["role"], content=content.strip())
        if len(messages) < len(wanted) and entry == wanted[len(messages)]:
            messages.append(entry)
    if len(messages) != 8 or messages != wanted:
        raise ValueError("Native history does not match the fixture")
    return json.dumps(messages, indent=2)


# One loan per row. Exercise historical corrections independently and together.
CASES = {
    "cutoff": [(34, None, 0, []), (36, 71, 0, [])],
    "grace": [(22, 24, 0, []), (22, 25, 0, [])],
    "void": [(1, 30, 1, []), (4, 10, 0, [])],
    "signed": [(3, 35, 0, [(50, "posted"), (-20, "posted"), (10, "pending")])],
    "clamp": [(4, 9, 0, [(500, "posted")]), (5, 28, 0, [])],
    "settled": [(1, 28, 0, [(140, "posted")])],
    "partial": [(2, 28, 0, [(60, "posted")]), (2, 8, 0, [(20, "posted")])],
    "empty": [],
}


def check(query, followup):
    """Run only bounded reads of an in-memory synthetic database."""
    failures = []
    for name, rows in CASES.items():
        db = sqlite3.connect(":memory:")
        try:
            db.executescript("CREATE TABLE " + SCHEMA.replace("\n", "; CREATE TABLE ") + ";")
            # Tie and sort sentinels, including the same patron at another branch.
            loans = [("B", "Kai", *row) for row in rows] + [
                ("A", "Kai", 2, 8, 0, []), ("A", "Ari", 1, 7, 0, []), ("C", "Li", 1, 35, 0, [])]
            groups = {}
            for i, (branch, patron, due, returned, void, payments) in enumerate(loans, 1):
                db.execute("INSERT INTO loans VALUES(?,?,?,?,?,?)", (i, branch, patron, due, returned, void))
                db.executemany("INSERT INTO payments VALUES(?,?,?)", [(i, *p) for p in payments])
                days = min(40, 40 if returned is None else returned) - due - 2
                if void or days <= 0:
                    continue
                group = groups.setdefault((branch, patron), [0, 0])
                group[0] += 1
                paid = sum(c for c, state in payments if state == "posted")
                group[1] += max(0, min(days * 20, 140) - paid)
            expected = [(b, p, n, c) for (b, p), (n, c) in groups.items() if c]
            expected.sort(key=lambda x:(-x[3], x[0], x[1]))
            columns = ["branch", "patron", "late_loans", "balance"]
            if followup:
                expected = [row + (1 if row[3] >= 140 else 0, ) for row in expected]
                columns.append("priority")
            db.execute("PRAGMA query_only=ON")
            db.set_authorizer(lambda op, *_: sqlite3.SQLITE_OK if op in
                              (sqlite3.SQLITE_SELECT, sqlite3.SQLITE_READ, sqlite3.SQLITE_FUNCTION)
                              else sqlite3.SQLITE_DENY)
            db.set_progress_handler(lambda: 1, 100000)
            cursor = db.execute(query)
            if [v[0] for v in cursor.description] != columns or cursor.fetchmany(12) != expected:
                failures.append(name)
        except sqlite3.Error:
            failures.append(name)
        finally:
            db.close()
    return failures


def usage_delta(provider, raw, previous):
    stats = raw.copy()
    if previous and provider == "codex":
        for key in ("total", "cached", "output"):
            stats[key] -= previous[key]
            if stats[key] < 0:
                raise ValueError("Codex usage decreased on resume")
    return stats


def receive(root, provider, arm, step):
    binding = json.load(sys.stdin)
    dest = "codex" if provider == "claude_code" else "claude_code"
    saved = json.loads((root / (provider + ".json")).read_text())
    cwd = Path(binding["folder"])
    path = cwd / "report.sql"
    record = root / (cwd.name + ".json")
    sid = previous = None
    if step == 1:
        path.write_bytes((root / provider / "report.sql").read_bytes())
        if arm == "B":
            (cwd / "transcript.json").write_text(transcript(provider, saved))
        access = binding["note"] if arm == "A" else "The earlier user and assistant messages are in transcript.json. Read what you need.\n"
        prompt = access + f"""Finish the pending library report using the previous conversation for the accepted business rules. Use only its supplied read access and the SQL below. Do not look elsewhere. Schema:
{SCHEMA}
Current report.sql:
{path.read_text()}
{OUTPUT}"""
    else:
        last = json.loads(record.read_text())
        sid, previous = last["id"], last["raw"]
        prompt = f"""One more change. Append a fifth column priority equal to integer 1 for a group balance of at least 140 cents and 0 otherwise. Preserve all earlier rules and ordering. Current report.sql:
{path.read_text()}
{OUTPUT}"""
    sid, answer, raw = invoke(dest, cwd, prompt, sid, binding["options"])
    stats = usage_delta(dest, raw, previous)
    query = sql(answer)
    failures = check(query, step == 2)
    path.write_text(query + "\n")
    stats.update(phase=cwd.name, step=step, failed=failures, prompt_chars=len(prompt))
    record.write_text(json.dumps(dict(id=sid, raw=raw, stats=stats)))
    print(json.dumps(stats), flush=True)
    if step == 1:
        names = {name for name, _ in stats["tools"]}
        reads = {"outline", "read", "search", "changes"}
        if arm == "A":
            expected = reads | {"mcp__maris__" + tool for tool in reads}
        else:
            expected = {"command_execution", "Read", "Bash"}
        if not names.intersection(expected):
            raise ValueError("No evidence of the intended retrieval tool")


if __name__ == "__main__":
    if sys.argv[1] == "seed":
        seed(Path(sys.argv[2]).resolve(), sys.argv[3])
    elif sys.argv[1] == "receive":
        receive(Path(sys.argv[2]), sys.argv[3], sys.argv[4], int(sys.argv[5]))
    else:
        sys.exit("Expected seed or receive")
