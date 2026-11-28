"""X0: how much of P01-P03's token use is the collaboration protocol (read only).

Uses the in-flight study's parser (traces.py). Token counts for protocol text are
estimated from characters (CPT chars per token, with a pessimistic 3.0 bound);
totals come from the native usage records.

Protocol input  = text Pastey wrote into a member's turn prompt:
  - framing: envelope, note, plan-phase text, briefing, digest, facts, preferences
  - content: the bodies of messages it delivered (peer, user, pastey)
Protocol output = the pastey-* fenced blocks in the member's own replies.
Context share   = for every model call, protocol tokens already in the context
                  divided by that call's total input (fresh + cached).
"""
import json, re, sys

sys.path.insert(0, sys.argv[1])
from traces import Run  # noqa: E402

BLOCK = re.compile(r"(`{3,})pastey-[a-z]+[^\n]*\n.*?\n\1(?!`)", re.S)
MSG = re.compile(r"--- message \d+ of \d+ ---\n(.*?)(?=\n--- (?:message \d+ of \d+|end) ---)", re.S)


def usage_of(member, u):
    if member == "claude":
        fresh = u.get("input_tokens", 0) + u.get("cache_creation_input_tokens", 0)
        cached = u.get("cache_read_input_tokens", 0)
        out = u.get("output_tokens", 0)
    else:
        cached = u.get("cached_input_tokens", 0)
        fresh = u.get("input_tokens", 0) - cached  # Codex input_tokens includes cached
        out = u.get("output_tokens", 0)  # includes reasoning_output_tokens
    return fresh, cached, out


def analyse(run, member, cpt):
    ev = sorted(run.events[member], key=lambda e: e["t"])
    framing = content = blocks = 0
    harness_inputs = 0
    in_ctx = 0.0  # protocol tokens in context so far
    calls = tot_in = proto_in_ctx = 0.0
    fresh_t = cached_t = out_t = 0
    for e in ev:
        k = e["kind"]
        if k == "input":
            txt = e["text"]
            if "[Pastey" not in txt and "[Maris" not in txt:
                harness_inputs += len(txt)
                continue
            body = sum(len(m) for m in MSG.findall(txt))
            content += body
            framing += len(txt) - body
            in_ctx += len(txt) / cpt
        elif k == "say":
            b = sum(len(m.group(0)) for m in BLOCK.finditer(e["text"]))
            blocks += b
            in_ctx += b / cpt
        elif k == "tokens" and e.get("usage"):
            f, c, o = usage_of(member, e["usage"])
            fresh_t += f; cached_t += c; out_t += o
            calls += 1
            tot_in += f + c
            proto_in_ctx += min(in_ctx, f + c)
    return {
        "calls": int(calls),
        "fresh_in": fresh_t, "cached_in": cached_t, "out": out_t,
        "framing_chars": framing, "content_chars": content, "block_chars": blocks,
        "proto_new_tok": (framing + content) / cpt, "framing_tok": framing / cpt,
        "block_tok": blocks / cpt,
        "ctx_share": proto_in_ctx / tot_in if tot_in else 0,
        "framing_ctx_share": (proto_in_ctx / tot_in) * framing / (framing + content + blocks) if tot_in else 0,
        "out_share": (blocks / cpt) / out_t if out_t else 0,
        "new_in_share": ((framing + content) / cpt) / fresh_t if fresh_t else 0,
    }


if __name__ == "__main__":
    rows = {}
    for cpt in (4.0, 3.0):
        for name in ("p01", "p02", "p03"):
            run = Run(name)
            for m in ("claude", "codex"):
                rows[f"{name}/{m}/cpt{cpt}"] = analyse(run, m, cpt)
    print(json.dumps(rows, indent=1))
