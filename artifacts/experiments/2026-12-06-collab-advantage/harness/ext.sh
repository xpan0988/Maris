#!/bin/zsh
# Amendment 6 driver: stage-2 remainder, then the extension pool, then its replay; each across 5-hour windows.
cd "$(dirname $0)/.."
while pgrep -f "resume.sh harness/plan-stage2" >/dev/null; do sleep 30; done
zsh harness/resume.sh harness/plan-tt-ext-pool.json 88 4
python3 harness/make_tt_ext.py replay >> raw/runlog.txt
zsh harness/resume.sh harness/plan-tt-ext-replay.json 88 4
echo "$(date '+%H:%M:%S') EXT DONE" >> raw/runlog.txt
