#!/bin/zsh
# Observer: copy P06's native Codex rollout and Claude Code transcript, and export the Journal.
R=~/research-playgrounds/p06/evidence/raw
CX=$(grep -l '"cwd":"/Users/xiyuanpan/research-playgrounds/p06/ws/codex"' ~/.codex/sessions/2026/11/29/*.jsonl 2>/dev/null | head -5)
echo "codex rollouts: $CX"
cp $(ls -S ${=CX} | head -1) $R/runtime/codex-rollout.jsonl
CL=$(ls -S ~/.claude/projects/-Users-xiyuanpan-research-playgrounds-p06-ws-claude/*.jsonl | head -1)
echo "claude transcript: $CL"; ls ~/.claude/projects/-Users-xiyuanpan-research-playgrounds-p06-ws-claude/
cp "$CL" $R/runtime/claude-transcript.jsonl
python3 - <<'PY'
import json, os
R = os.path.expanduser("~/research-playgrounds/p06/evidence/raw")
v = json.load(open(f"{R}/view-latest.json"))
with open(f"{R}/journal-export.jsonl", "w") as f:
    for e in v["entries"]: f.write(json.dumps(e, ensure_ascii=False) + "\n")
json.dump(v, open(f"{R}/collaboration-view-final.json", "w"), indent=1, ensure_ascii=False)
print(len(v["entries"]), "entries")
PY
