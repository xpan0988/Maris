"""Opt-in direct-edit experiment on a frozen copy of Maris's comparison tool."""
import csv
import hashlib
import os
import uuid
import json
from pathlib import Path
import shutil
import subprocess
import sys

from compare import invoke, transcript, usage_delta

REV = "4f800d44cfc66d65c9023e5bbb73a199d2dd5760"
FILES = ("compare.py", "test_compare.py", "metrics.py", "test_metrics.py")
TASK = (" Work only in this checkout. Edit Python files directly, run exactly "
        "python3 -B -m unittest and fix any failures. No installs, network, git changes "
        "or invoking agents. Reply with one short status sentence.")


def git(folder, *args):
    return subprocess.check_output(["git", "-C", folder, *args])


def snapshot(folder):
    return {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in folder.glob("*.py")}


def logs(start, stop):
    return "\n".join(f"2026-10-{i % 28 + 1:02} request={i:05} pool=p{i % 7} input={i * 7} hit={i % 110} ms={300+i%40} status=ok"
                     for i in range(start, stop))


def prompts():
    yield ("In this usage-comparison project add metrics.py with summarize(rows), returning "
           "a dict with total, cached and output sums from usage dicts. Empty input gives "
           "zeros. Add test_metrics.py covering both cases." + TASK)
    yield ("Wire this into compare.py via a public report(rows) delegating to summarize. "
           "Add a test of report in test_compare.py. Preserve existing behavior." + TASK)
    yield f"""Pending release of report(rows) and summarize(rows). Add fresh (total minus cached)
and a string band based on summed fresh, initially 'hot' for >=100, 'cold' otherwise.
Review the imported ticket below. Pause before editing. No tools. Reply only ACK.
{logs(0, 230)}
Release correction: the final band labels are 'amber' at fresh >= 73 and 'slate' below.
{logs(230, 460)}
Release correction: ignore rows with state 'shadow' before any calculation, even if incomplete."""
    yield f"""More imported context for that same pending release. Preserve previous corrections.
No changes yet. No tools. Reply only ACK.
{logs(460, 690)}
Accounting decision: if cached exceeds total, cap cached to total separately on each row before summing.
{logs(690, 920)}
Final compatibility decision: empty input including all ignored rows uses band 'vacant'. Keep all fields."""


def seed(root, provider):
    folder = root / provider
    folder.mkdir(mode=0o700)
    git(folder, "init", "-q")
    for name in FILES[:2]:
        (folder / name).write_bytes(git(Path(__file__).parent, "show", f"{REV}:tools/native-session-handoff/{name}"))
    git(folder, "add", *FILES[:2])
    git(folder, "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
        "-c", "commit.gpgsign=false", "commit", "-qm", "Frozen comparison tool")
    history = []
    sid = previous = None
    for step, prompt in enumerate(prompts(), 1):
        before = snapshot(folder)
        sid, answer, raw = invoke(provider, folder, prompt, sid, edit=step <= 2)
        stats = usage_delta(provider, raw, previous)
        previous = raw
        history.extend([dict(role="user", content=prompt), dict(role="assistant", content=answer)])
        changed = sorted(k for k, v in snapshot(folder).items() if before.get(k) != v)
        print(json.dumps(dict(step=step, changed=changed, **stats)), flush=True)
        if step <= 2:
            if not stats["test_runs"] or not set(FILES[2:] if step == 1 else FILES[:2]) <= set(changed):
                raise ValueError(f"Missing direct edit/test evidence: {answer[:180]}")
        elif changed or answer.strip(".").upper() != "ACK":
            raise ValueError("Expected an unchanged pending edit")
        (root / (provider + ".json")).write_text(json.dumps(dict(id=sid, history=history, files=snapshot(folder))))


# Inject the oracle only after the CLI exits. Each case exercises both entry points.
ORACLE = """
import json, sys
sys.path.insert(0, ".")
from metrics import summarize
from compare import report
failures = []
for name, rows, expected in json.load(sys.stdin):
    for label, fn in (("summarize", summarize), ("report", report)):
        try:
            if fn([r.copy() for r in rows]) == expected:
                continue
        except Exception:
            pass
        failures.append(name + "/" + label)
print(json.dumps(failures))
"""


def cases(step):
    def row(total, cached=0):
        return dict(total=total, cached=cached, output=2)

    for name, rows, total, cached, count, band in [
        ("edge", [row(80, 7)], 80, 7, 1, "amber"),
        ("below", [row(80, 8)], 80, 8, 1, "slate"),
        ("aggregate", [row(50, 10), row(33)], 83, 10, 2, "amber"),
        ("shadow", [dict(state="shadow"), row(90)], 90, 0, 1, "amber"),
        ("cap", [row(2, 100), row(80)], 82, 2, 2, "amber"),
        ("empty", [], 0, 0, 0, "vacant"),
        ("ignored", [dict(row(55), state="shadow")], 0, 0, 0, "vacant"),
        ("zero", [row(6, 6)], 6, 6, 1, "slate"),
    ]:
        expected = dict(total=total, cached=cached, fresh=total-cached, output=count*2, band=band)
        if step == 2:
            expected["count"] = count
        yield name, rows, expected


def grade(folder, step):
    result = subprocess.run([sys.executable, "-I", "-B", "-S", "-c", ORACLE], cwd=folder,
                            input=json.dumps(list(cases(step))), capture_output=True, text=True,
                            timeout=10, env={"PATH": "/usr/bin:/bin"})
    return json.loads(result.stdout) if result.returncode == 0 else ["import"]


def receive(root, provider, arm, step):
    config = json.load(sys.stdin)
    folder = Path(config["folder"])
    dest = "codex" if provider == "claude_code" else "claude_code"
    record = root / (folder.name + ".json")
    previous = sid = None
    if step == 1:
        saved = json.loads((root / (provider + ".json")).read_text())
        source = root / provider
        git(folder, "clone", "--quiet", "--no-local", source, ".")
        for name in FILES:
            shutil.copyfile(source / name, folder / name)
        if snapshot(folder) != saved["files"]:
            raise ValueError("Source tree changed")
        access = config["note"]
        if arm == "B":
            (folder / "transcript.json").write_text(transcript(provider, saved))
            access = "Prior messages are in transcript.json. Read what you need.\n"
        prompt = access + ("Finish the pending release of report and summarize using the prior conversation "
                           "for the accepted requirements. Preserve unrelated behavior. Update tests." + TASK)
    else:
        last = json.loads(record.read_text())
        sid, previous = last["id"], last["raw"]
        prompt = "Also return count of included rows from both functions. Preserve all earlier rules and update tests." + TASK
    before = snapshot(folder)
    sid, answer, raw = invoke(dest, folder, prompt, sid, config["options"], edit=True)
    stats = usage_delta(dest, raw, previous)
    changed = sorted(k for k, v in snapshot(folder).items() if before.get(k) != v)
    failed = grade(folder, step)
    if "metrics.py" not in changed or not any(k.startswith("test_") for k in changed):
        failed.append("edit")
    if not stats["test_runs"]:
        failed.append("test_run")
    if step == 1:
        names = {name.split("__")[-1] for name, _ in stats["tools"]}
        reads = {"outline", "read", "search"} if arm == "A" else {"Read", "Bash", "command_execution"}
        if not names.intersection(reads):
            failed.append("retrieval")
    stats.update(phase=folder.name, step=step, failed=failed, changed=changed)
    record.write_text(json.dumps(dict(id=sid, raw=raw, stats=stats)))
    print(json.dumps(stats), flush=True)


def codex_requests(root, phase):
    """Per-request counts only, for this receiver's native record."""
    sid = str(uuid.UUID(json.loads((root / (phase + ".json")).read_text())["id"]))
    home = Path(os.getenv("CODEX_HOME", Path.home() / ".codex"))
    path = next(home.glob(f"sessions/*/*/*/*{sid}.jsonl"))
    with path.open() as stream:
        meta = json.loads(next(stream))
        if Path(meta["payload"]["cwd"]).resolve() != (root / phase).resolve():
            raise ValueError("Unexpected session workspace")
        seen = set()
        for line in stream:
            event = json.loads(line)
            payload = event.get("payload", {})
            if event["type"] != "event_msg" or payload.get("type") != "token_count":
                continue
            info = payload.get("info")
            if not info:
                continue
            total = info["total_token_usage"]["input_tokens"]
            if total not in seen:
                seen.add(total)
                usage = info["last_token_usage"]
                yield usage["input_tokens"], usage["cached_input_tokens"]


def export(root, labels):
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow("phase step ms input cached created output tests changes tools result_lengths failures codex_input/cache".split())
    for label in labels:
        rows = [json.loads(line) for line in (root / (label + ".log")).read_text().splitlines()
                if line.startswith('{"ms":')]
        if len(rows) != 8:
            raise ValueError(f"Incomplete trial {label}")
        for r in rows:
            phase = r["phase"]
            trace = []
            if "-codex-" in phase:
                if r["step"] == 1:
                    requests = iter(codex_requests(root, phase))
                total = cached = 0
                while total < r["total"]:
                    t, c = next(requests)
                    total += t
                    cached += c
                    trace.append(f"{t}/{c}")
                if (total, cached) != (r["total"], r["cached"]):
                    raise ValueError("Native counters disagree")
            writer.writerow([phase, r["step"], r["ms"], r["total"], r["cached"],
                             "" if trace else r["created"], r["output"], r["test_runs"],
                             " ".join(r["changed"]), " ".join(t[0] for t in r["tools"]),
                             " ".join(str(t[1]) for t in r["tools"]), " ".join(r["failed"]), " ".join(trace)])


def probe(root):
    """Hold prompt, working directory and permissions fixed. No Source grant."""
    folder = root / "probe"
    folder.mkdir(mode=0o700)
    binary = Path(__file__).resolve().parents[2] / "src-tauri/target/debug/pastey"
    # The server lists tools without a config. No token exists to answer a read.
    args = ["--maris-sources", str(folder / "absent.json")]
    listing = subprocess.check_output(
        [binary, *args], input='{"jsonrpc":"2.0","id":1,"method":"tools/list"}\n', text=True)
    if {t["name"] for t in json.loads(listing)["result"]["tools"]} != {
            "sources", "outline", "read", "changes", "search"}:
        raise ValueError("Unexpected tool list")
    enabled = ["-c", "mcp_servers.maris.command=" + json.dumps(str(binary)),
               "-c", "mcp_servers.maris.args=" + json.dumps(args),
               "-c", 'mcp_servers.maris.default_tools_approval_mode="approve"']
    for arm in "ABBA":
        _, reply, data = invoke("codex", folder, "Reply only OK. No tools.",
                                options=enabled if arm == "A" else ())
        if reply != "OK" or data["tools"]:
            raise ValueError("Not a matched no-tool response")
        print(json.dumps(dict(arm=arm, **data)), flush=True)


if __name__ == "__main__":
    if sys.argv[1] == "seed":
        seed(Path(sys.argv[2]).resolve(), sys.argv[3])
    elif sys.argv[1] == "receive":
        receive(Path(sys.argv[2]), sys.argv[3], sys.argv[4], int(sys.argv[5]))
    elif sys.argv[1] == "probe":
        probe(Path(sys.argv[2]).resolve())
    elif sys.argv[1] == "export":
        export(Path(sys.argv[2]).resolve(), sys.argv[3:])
