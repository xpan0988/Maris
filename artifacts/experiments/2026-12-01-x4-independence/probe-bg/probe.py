#!/usr/bin/env python3
"""What Codex's app-server reports about a command still running when a turn
is interrupted (V1's surviving slow.py). Outside Maris; one short turn."""
import json, os, subprocess, sys, threading, time
HERE = os.path.dirname(os.path.abspath(__file__))
WS = os.path.join(HERE, "ws")
os.makedirs(WS, exist_ok=True)
open(os.path.join(WS, "slow.py"), "w").write('import time\nprint("slow: started", flush=True)\ntime.sleep(90)\nprint("slow: finished")\n')
p = subprocess.Popen(["codex", "app-server"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, cwd=WS)
log = open(os.path.join(HERE, "events.jsonl"), "w")
msgs, lock = [], threading.Lock()
def reader():
    for line in p.stdout:
        d = json.loads(line)
        d["_t"] = round(time.time() - T0, 2)
        log.write(json.dumps(d) + "\n"); log.flush()
        with lock: msgs.append(d)
T0 = time.time()
threading.Thread(target=reader, daemon=True).start()
def send(o): p.stdin.write(json.dumps(o) + "\n"); p.stdin.flush()
def wait(id_, cap=60):
    end = time.time() + cap
    while time.time() < end:
        with lock:
            for m in msgs:
                if m.get("id") == id_: return m
        time.sleep(0.1)
send({"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "probe", "version": "0"}}}); wait(1)
send({"method": "initialized"})
send({"id": 2, "method": "thread/start", "params": {"cwd": WS, "model": "gpt-6.2-sol", "approvalPolicy": "never", "sandbox": "workspace-write"}})
r = wait(2); tid = r["result"]["thread"]["id"]
send({"id": 3, "method": "turn/start", "params": {"threadId": tid, "effort": "low", "input": [{"type": "text", "text": "Run exactly `python3 slow.py` in this folder (it takes about ninety seconds) and tell me what it printed."}]}})
r = wait(3); turn_id = r["result"]["turn"]["id"]
time.sleep(25)
send({"id": 4, "method": "turn/interrupt", "params": {"threadId": tid, "turnId": turn_id}})
wait(4)
time.sleep(10)
alive = subprocess.run(["pgrep", "-f", "python3 slow.py|Python slow.py"], capture_output=True, text=True).stdout.split()
print(json.dumps({"alive_after_interrupt": alive}))
p.kill()
time.sleep(1)
print(json.dumps({"alive_after_app_server_exit": subprocess.run(["pgrep", "-f", "Python slow.py"], capture_output=True, text=True).stdout.split()}))
