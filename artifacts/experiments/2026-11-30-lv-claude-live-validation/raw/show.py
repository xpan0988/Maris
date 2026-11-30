import sys,json,time,urllib.request
cid=sys.argv[1]
req=urllib.request.Request("http://127.0.0.1:17431/ipc",data=json.dumps({"cmd":"get_collaboration","args":{"collaborationId":cid}}).encode(),headers={"content-type":"application/json"})
v=json.load(urllib.request.urlopen(req))['ok']
for e in v['entries']:
    b=e['body']; t=b.get('type')
    if t in ('member','execution_changed','grant','released'): continue
    print(time.strftime('%H:%M:%S',time.localtime(e['at'])), e.get('member'), e.get('basis'), t, (e.get('status') or {}).get('state'), json.dumps({k:b[k] for k in b if k!='type'})[:int(sys.argv[2]) if len(sys.argv)>2 else 400])
print([(m['alias'], m.get('busy'), m.get('condition')) for m in v['members']])
