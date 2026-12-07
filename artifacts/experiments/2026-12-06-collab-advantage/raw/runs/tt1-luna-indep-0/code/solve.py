import json, random, time

x=json.load(open('instance.json')); n=len(x['size']); cap=x['capacity']; large=x['large']
W=[[0]*n for _ in range(n)]
for st in x['students']:
    for ai in range(len(st)):
        a=st[ai]
        for bi in range(ai):
            b=st[bi]; W[a][b]+=1; W[b][a]+=1
pc=[[0]*15 for _ in range(15)]
for a in range(15):
  for b in range(15):
    if a==b: pc[a][b]=100
    elif a//3==b//3: pc[a][b]=5 if abs(a%3-b%3)==1 else 2
    elif abs(a-b)==1 and a%3==2: pc[a][b]=1
def score(a):
    z=0
    for i in range(n):
        for j in range(i): z += W[i][j]*pc[a[i]][a[j]]
        if large[i] and a[i]//3>=2: z+=25
    return z
def make():
    deg=[sum(r) for r in W]
    order=sorted(range(n), key=lambda i:(deg[i]+random.random()*max(deg)*.25,x['size'][i]), reverse=True)
    a=[-1]*n; load=[0]*15
    for i in order:
        opts=[]
        for s in range(15):
            if load[s]+x['size'][i] <= cap:
                v=sum(W[i][j]*pc[s][a[j]] for j in range(n) if a[j]>=0)
                v += 25 if large[i] and s//3>=2 else 0
                opts.append((v+random.random()*25,s))
        if not opts: return None
        s=min(opts)[1]; a[i]=s; load[s]+=x['size'][i]
    return a,load
def improve(a,load,deadline):
    cur=score(a)
    while time.time()<deadline:
        best=None; bestd=0
        for i in range(n):
            old=a[i]; base=sum(w*pc[old][a[j]] for j,w in enumerate(W[i]) if w)
            oldextra=25 if large[i] and old//3>=2 else 0
            for s in range(15):
                if s==old or load[s]+x['size'][i]>cap: continue
                nw=sum(w*pc[s][a[j]] for j,w in enumerate(W[i]) if w)
                ne=25 if large[i] and s//3>=2 else 0
                d=nw+ne-base-oldextra
                if d<bestd: bestd=d; best=(i,s)
        if best is None: break
        i,s=best; old=a[i]; load[old]-=x['size'][i]; load[s]+=x['size'][i]; a[i]=s; cur+=bestd
    return cur
best=(10**18,None); end=time.time()+55
while time.time()<end:
    q=make()
    if q is None: continue
    a,l=q; z=improve(a,l,min(end,time.time()+2.5))
    if z<best[0]: best=(z,a[:]); print('best',z,flush=True)
json.dump(best[1],open('timetable.json','w'))
print('FINAL',best[0])
