"""Run one native Agent turn headlessly in a folder, and record what it cost.

Codex: `codex exec --json` (resume with `codex exec resume <thread>`), with
memories, plugins, apps, hooks, goals and web search disabled for the run so
that no state carries over between runs. Claude Code: `claude -p` stream-json
(resume with `--resume`). Both at effort `low`. Every child gets a clean
environment (`env -i` equivalent) so this session's variables don't leak.
"""
import json, os, subprocess, time

PLAY = os.path.expanduser("~/research-playgrounds/2026-12-06-collab-advantage")
CLEAN_ENV = {k: os.environ[k] for k in ("HOME", "USER", "PATH") if k in os.environ}
CLEAN_ENV.update({"LANG": "en_US.UTF-8", "SHELL": "/bin/zsh", "LOGNAME": os.environ.get("USER", "")})

CODEX_ISOLATION = [
    "--disable", "memories", "--disable", "plugins", "--disable", "apps", "--disable", "hooks",
    "--disable", "goals", "-c", "web_search=\"disabled\"", "-c", "notify=[]",
    "-c", "model_reasoning_effort=\"low\"",
]


def run_codex(model, workdir, prompt, events_path, resume=None, fork=False, timeout=1500):
    if resume:
        cmd = ["codex", "exec", "--json", "--skip-git-repo-check", "-s", "workspace-write", "-C", workdir,
               "fork" if fork else "resume", *CODEX_ISOLATION, "-c", f"model=\"{model}\"", resume, prompt]
    else:
        cmd = ["codex", "exec", "--json", "--skip-git-repo-check", *CODEX_ISOLATION, "-m", model,
               "-s", "workspace-write", "-C", workdir, prompt]
    t0 = time.time()
    with open(events_path, "a") as ev:
        try:
            p = subprocess.run(cmd, cwd=workdir, env=CLEAN_ENV, stdin=subprocess.DEVNULL, stdout=ev,
                               stderr=subprocess.PIPE, text=True, timeout=timeout)
            code, err = p.returncode, p.stderr[-2000:]
        except subprocess.TimeoutExpired:
            code, err = "timeout", ""
    wall = time.time() - t0
    thread, usage, final, failed, n_cmd = resume, {"input": 0, "cached": 0, "output": 0, "reasoning": 0}, "", None, 0
    started = False
    for line in open(events_path):
        try:
            e = json.loads(line)
        except Exception:
            continue
        if e.get("type") == "thread.started":
            thread = e.get("thread_id")
        # only count this invocation's turn: events after the last turn.started
        if e.get("type") == "turn.started":
            started, usage, final, failed, n_cmd = True, {"input": 0, "cached": 0, "output": 0, "reasoning": 0}, "", None, 0
        if e.get("type") == "turn.completed":
            u = e.get("usage", {})
            usage = {"input": u.get("input_tokens", 0), "cached": u.get("cached_input_tokens", 0),
                     "output": u.get("output_tokens", 0), "reasoning": u.get("reasoning_output_tokens", 0)}
        if e.get("type") in ("turn.failed", "error"):
            failed = e.get("error", e.get("message"))
        if e.get("type") == "item.completed":
            it = e.get("item", {})
            if it.get("type") == "agent_message":
                final = it.get("text", "")
            if it.get("type") == "command_execution":
                n_cmd += 1
    return {"provider": "codex", "model": model, "thread": thread, "exit": code, "stderr": err if code else "",
            "failed": failed, "wall_s": round(wall, 1), "usage": usage, "commands": n_cmd, "final": final[-500:]}


def run_claude(model, workdir, prompt, events_path, resume=None, fork=False, timeout=1500):
    cmd = ["claude", "-p", prompt, "--model", model, "--effort", "low", "--output-format", "stream-json",
           "--verbose", "--permission-mode", "acceptEdits", "--allowedTools", "Bash,Read,Write,Edit,Glob,Grep",
           "--strict-mcp-config", "--disable-slash-commands"]
    if resume:
        cmd += ["--resume", resume] + (["--fork-session"] if fork else [])
    t0 = time.time()
    with open(events_path, "a") as ev:
        try:
            p = subprocess.run(cmd, cwd=workdir, env=CLEAN_ENV, stdin=subprocess.DEVNULL, stdout=ev,
                               stderr=subprocess.PIPE, text=True, timeout=timeout)
            code, err = p.returncode, p.stderr[-2000:]
        except subprocess.TimeoutExpired:
            code, err = "timeout", ""
    wall = time.time() - t0
    thread, usage, final, failed, n_cmd, rate = resume, None, "", None, 0, None
    for line in open(events_path):
        try:
            e = json.loads(line)
        except Exception:
            continue
        if e.get("type") == "rate_limit_event":
            w = (e.get("rate_limit_info") or {}).get("unifiedWindows") or {}
            rate = {k: v.get("utilization") for k, v in w.items()}
        if e.get("type") == "system" and e.get("subtype") == "init":
            thread, n_cmd = e.get("session_id"), 0
        if e.get("type") == "assistant":
            for c in e.get("message", {}).get("content", []):
                if c.get("type") == "tool_use" and c.get("name") == "Bash":
                    n_cmd += 1
        if e.get("type") == "result":
            u = e.get("usage", {})
            usage = {"input": u.get("input_tokens", 0) + u.get("cache_creation_input_tokens", 0),
                     "cached": u.get("cache_read_input_tokens", 0), "output": u.get("output_tokens", 0),
                     "reasoning": (u.get("output_tokens_details") or {}).get("thinking_tokens", 0)}
            final = e.get("result", "") or ""
            if e.get("is_error") or e.get("terminal_reason") not in (None, "completed", "end_turn"):
                failed = e.get("terminal_reason")
    return {"provider": "claude", "model": model, "thread": thread, "exit": code, "stderr": err if code else "",
            "failed": failed, "rate": rate, "wall_s": round(wall, 1), "usage": usage, "commands": n_cmd, "final": final[-500:]}


def run(model, workdir, prompt, events_path, resume=None, fork=False):
    if model.startswith("claude"):
        return run_claude(model, workdir, prompt, events_path, resume, fork)
    return run_codex(model, workdir, prompt, events_path, resume, fork)
