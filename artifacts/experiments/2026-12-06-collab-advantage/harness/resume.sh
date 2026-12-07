#!/bin/zsh
# Resume a plan across Codex 5-hour windows: wait for the reset, run, repeat; stop at the weekly cap.
# resume.sh <plan> <weekly_cap_percent> <max_passes>
cd "$(dirname $0)/.."
PLAN=$1; CAP=$2; N=$3
q() { env -i HOME="$HOME" USER="$USER" PATH="$PATH" LANG=en_US.UTF-8 python3 tools/codex_limits.py; }
for i in $(seq 1 $N); do
  while pgrep -f "harness/run.py $PLAN" >/dev/null; do sleep 30; done
  Q=$(q); echo "$(date '+%F %T') resume check $Q" >> raw/quota.log
  W=$(echo $Q | python3 -c "import sys,json;print(json.load(sys.stdin)['week'])")
  F=$(echo $Q | python3 -c "import sys,json;print(json.load(sys.stdin)['5h'])")
  R=$(echo $Q | python3 -c "import sys,json;print(json.load(sys.stdin)['5h_resets'])")
  if [ $W -ge $CAP ]; then echo "$(date '+%H:%M:%S') WEEKLY CAP $W >= $CAP: stopping" >> raw/runlog.txt; exit 0; fi
  if [ $F -ge 60 ]; then
    echo "$(date '+%H:%M:%S') waiting for 5h reset at $(date -r $R '+%H:%M')" >> raw/runlog.txt
    until [ $(date +%s) -ge $((R + 90)) ]; do sleep 30; done
  fi
  python3 harness/run.py $PLAN --parallel 5 >> raw/resume.out 2>&1
  left=$(python3 -c "
import json,os
p=json.load(open('$PLAN')); print(sum(1 for s in p if not os.path.exists(f'raw/runs/{s[\"id\"]}/result.json')))")
  echo "$(date '+%H:%M:%S') resume pass $i ended, $left runs left" >> raw/runlog.txt
  [ $left -eq 0 ] && exit 0
done
