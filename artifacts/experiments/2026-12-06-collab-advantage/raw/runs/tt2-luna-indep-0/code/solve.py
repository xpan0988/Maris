import json, random, math, time

X=json.load(open('instance.json'))
n=X['exams']; cap=X['capacity']; sz=X['size']; large=X['large']
w=[[0]*n for _ in range(n)]
for st in X['students']:
    for ai in range(len(st)):
        a=st[ai]
        for bi in range(ai):
            b=st[bi]; w[a][b]+=1; w[b][a]+=1

def pc(a,b):
    if a==b:return 100
    da,pa=divmod(a,3); db,pb=divmod(b,3)
    if da==db: return 5 if abs(pa-pb)==1 else 2 if abs(pa-pb)==2 else 0
    if db==da+1 and pa==2 and pb==0:return 1
    if da==db+1 and pb==2 and pa==0:return 1
    return 0
P=[[pc(a,b) for b in range(15)] for a in range(15)]
adj=[[(j,w[i][j]) for j in range(n) if w[i][j]] for i in range(n)]
def total(x):
    z=sum(w[i][j]*P[x[i]][x[j]] for i in range(n) for j in range(i))
    z+=25*sum(large[i] and x[i]//3>=2 for i in range(n))
    return z

best=(10**18,None); start=time.time()
for restart in range(14):
    order=list(range(n)); random.shuffle(order)
    order.sort(key=lambda i: -sum(v for _,v in adj[i]))
    x=[-1]*n; load=[0]*15
    for i in order:
        opts=[s for s in range(15) if load[s]+sz[i]<=cap]
        random.shuffle(opts)
        # incremental conflict cost, with a mild balancing tie-break
        def val(s):
            q=sum(v*P[s][x[j]] for j,v in adj[i] if x[j]>=0)
            q += 25*(large[i] and s//3>=2)
            return q + .015*load[s]
        s=min(opts,key=val); x[i]=s; load[s]+=sz[i]
    cur=total(x)
    T=8.0
    for it in range(180000):
        if time.time()-start>52: break
        i=random.randrange(n); old=x[i]
        if random.random()<.18:
            j=random.randrange(n)
            if i==j: continue
            a,b=x[i],x[j]
            if a==b or load[a]-sz[i]+sz[j]>cap or load[b]-sz[j]+sz[i]>cap: continue
            d=0
            for k,v in adj[i]:
                if k!=j:d+=v*(P[b][x[k]]-P[a][x[k]])
            for k,v in adj[j]:
                if k!=i:d+=v*(P[a][x[k]]-P[b][x[k]])
            d+=25*((large[i] and b//3>=2)-(large[i] and a//3>=2))
            d+=25*((large[j] and a//3>=2)-(large[j] and b//3>=2))
            if d<=0 or random.random()<math.exp(-d/max(.08,T)):
                x[i],x[j]=b,a; cur+=d; load[a]+=sz[j]-sz[i]; load[b]+=sz[i]-sz[j]
        else:
            s=random.randrange(15)
            if s==old or load[s]+sz[i]>cap: continue
            d=sum(v*(P[s][x[j]]-P[old][x[j]]) for j,v in adj[i])
            d+=25*((large[i] and s//3>=2)-(large[i] and old//3>=2))
            if d<=0 or random.random()<math.exp(-d/max(.08,T)):
                x[i]=s; load[old]-=sz[i]; load[s]+=sz[i]; cur+=d
        T*=.99996
        if cur<best[0]:
            best=(cur,x[:]); print('best',cur,'restart',restart,'iter',it,flush=True)
    random.seed(1000+restart)

ans=best[1]
json.dump(ans,open('timetable.json','w'))
print('FINAL',best[0], 'loads', [sum(sz[i] for i in range(n) if ans[i]==s) for s in range(15)], 'elapsed',time.time()-start)
