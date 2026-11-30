#!/bin/zsh
# One scored X4 batch in a fresh bridge built from 02f5f26: batch.sh <name> <seeds> [tag]
set -u
X4=$HOME/research-playgrounds/x4
WT=$X4/maris-02f5f26/src-tauri
S=/private/tmp/claude-501/-Users-xiyuanpan--claude-spares-spare-OWzcDH/1b9b74de-4a00-4278-9b16-0389514480e4/scratchpad
quota() { env -i HOME="$HOME" USER="$USER" PATH="$PATH" LANG=en_US.UTF-8 python3 $S/codex_limits.py 2>&1 | python3 -c "
import sys,json; t=sys.stdin.read(); d=json.loads(t[t.find('{'):]); r=d['result']['rateLimits']; print('5h',r['primary']['usedPercent'],'week',r['secondary']['usedPercent'])"; }
echo "$(date +%H:%M:%S) $1 quota before: $(quota)" >> $X4/evidence/quota.log
rm -f $WT/target/ui-bridge/stop
(cd $WT && env -i HOME="$HOME" USER="$USER" LOGNAME="$LOGNAME" SHELL=/bin/zsh PATH="$PATH" LANG=en_US.UTF-8 ANTHROPIC_MODEL=claude-sonnet-5-5 CARGO_TARGET_DIR=$X4/maris-target cargo test --bin pastey collaboration_screens_over_a_browser_bridge -- --ignored --nocapture > $X4/evidence/bridge-$1.log 2>&1) &
until curl -s -m 2 -o /dev/null http://127.0.0.1:17431/ipc -d '{"cmd":"list_collaborations","args":{}}'; do grep -q "test result: FAILED" $X4/evidence/bridge-$1.log 2>/dev/null && { echo "BRIDGE FAILED" > $X4/evidence/$1.out; exit 1; }; sleep 2; done
cd $X4/run && env -i HOME="$HOME" USER="$USER" PATH="$PATH" LANG=en_US.UTF-8 X4_TAG="${3:-}" python3 run.py $1 $2 > $X4/evidence/$1.out 2>&1
mkdir -p $WT/target/ui-bridge && touch $WT/target/ui-bridge/stop
wait
echo "$(date +%H:%M:%S) $1 quota after: $(quota)" >> $X4/evidence/quota.log
cat $X4/evidence/$1.out
