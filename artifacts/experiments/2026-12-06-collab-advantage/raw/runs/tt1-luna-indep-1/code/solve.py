import json, random, math, time

X=json.load(open('instance.json'))
n=X['exams']; S=X['slots']; cap=X['capacity']; sz=X['size']; large=X['large']
adj=[{} for _ in range(n)]
for st in X['students']:
    for ai in range(len(st)):
        a=st[ai]
        for bi in range(ai):
            b=st[bi]; adj[a][b]=adj[a].get(b,0)+1; adj[b][a]=adj[b].get(a,0)+1

def paircost(a,b):
    da,pa=divmod(a,3); db,pb=divmod(b,3)
    if a==b: return 100
    if da==db: return 5 if abs(pa-pb)==1 else 2
    if (da+1==db and pa==2 and pb==0) or (db+1==da and pb==2 and pa==0): return 1
    return 0

def score(x):
    z=0
    for i in range(n):
        for j,w in adj[i].items():
            if j<i: z += w*paircost(x[i],x[j])
        if large[i] and x[i]//3>=2: z+=25
    return z

def run(seed, deadline):
    rng=random.Random(seed)
    order=sorted(range(n), key=lambda i: -sum(adj[i].values())/sz[i])
    x=[-1]*n; load=[0]*S
    for i in order:
        opts=[]
        for s in range(S):
            if load[s]+sz[i]<=cap:
                v=(25 if large[i] and s//3>=2 else 0)
                v+=sum(w*paircost(s,x[j]) for j,w in adj[i].items() if x[j]>=0)
                opts.append((v+rng.random()*3,s))
        s=min(opts)[1]; x[i]=s; load[s]+=sz[i]
    cur=score(x); best=cur; bx=x[:]; start=time.time()
    while time.time()<deadline:
        i=rng.randrange(n); old=x[i]
        candidates=[s for s in range(S) if s!=old and load[s]+sz[i]<=cap]
        if not candidates: continue
        new=rng.choice(candidates); d=0
        for j,w in adj[i].items(): d += w*(paircost(new,x[j])-paircost(old,x[j]))
        if large[i]: d += (25 if new//3>=2 else 0)-(25 if old//3>=2 else 0)
        temp=max(.12,18.0*(1-(time.time()-start)/24))
        if d<=0 or rng.random()<math.exp(-d/temp):
            x[i]=new; load[old]-=sz[i]; load[new]+=sz[i]; cur+=d
            if cur<best: best=cur; bx=x[:]
        if cur==0: break
    return best,bx

deadline=time.time()+52; best=10**18; ans=None; seed=0
while time.time()<deadline:
    v,x=run(seed,deadline); seed+=1
    if v<best: best,ans=v,x; print('best',best,'seed',seed,flush=True)
json.dump(ans,open('timetable.json','w'))
print('FINAL',best)
