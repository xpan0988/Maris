import json, subprocess, time, select
p = subprocess.Popen(["codex", "app-server"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
def send(o): p.stdin.write(json.dumps(o) + "\n"); p.stdin.flush()
def recv(want):
    end=time.time()+20
    while time.time()<end:
        r,_,_=select.select([p.stdout],[],[],1)
        if r:
            m=json.loads(p.stdout.readline())
            if m.get("id")==want: return m
send({"id":1,"method":"initialize","params":{"clientInfo":{"name":"m","version":"0"}}}); recv(1)
send({"method":"initialized"}); send({"id":2,"method":"model/list","params":{}})
m=recv(2); p.kill()
for x in m["result"]["data"]: print(x.get("id"), x.get("displayName"), [e.get("reasoningEffort") for e in x.get("supportedReasoningEfforts",[])], x.get("isDefault"))
