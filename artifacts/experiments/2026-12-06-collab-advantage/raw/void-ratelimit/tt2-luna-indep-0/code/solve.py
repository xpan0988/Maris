import json, random, time, math

with open('instance.json') as f: D=json.load(f)
n=D['exams']; K=D['slots']; cap=D['capacity']; sizes=D['size']; large=D['large']
W=[[0]*n for _ in range(n)]
for st in D['students']:
    for ai in range(len(st)):
        for bi in range(ai):
            a,b=st[ai],st[bi]; W[a][b]+=1; W[b][a]+=1

def pc(a,b):
    if a==b:return 100
    da,pa=divmod(a,3); db,pb=divmod(b,3)
    if da==db:return 5 if abs(pa-pb)==1 else 2
    if db==da+1 and pa==2 and pb==0:return 1
    if da==db+1 and pb==2 and pa==0:return 1
    return 0
P=[[pc(a,b) for b in range(K)] for a in range(K)]
best=None; bestval=10**18; start=time.time()
rng=random.Random(918273)
for restart in range(4):
    # greedy randomized construction, prioritizing highly connected exams
    deg=[sum(row) for row in W]
    order=sorted(range(n),key=lambda i:deg[i]+rng.random()*deg[i]*.15,reverse=True)
    x=[-1]*n; load=[0]*K
    for i in order:
        cand=[]
        for s in range(K):
            if load[s]+sizes[i]<=cap:
                v=sum(W[i][j]*P[s][x[j]] for j in range(n) if x[j]>=0)
                if large[i] and s//3>=2:v+=25
                cand.append((v+rng.random()*12,s))
        s=min(cand)[1]; x[i]=s; load[s]+=sizes[i]
    def move_delta(i,ns):
        os=x[i]
        if ns==os:return 0
        z=(25 if large[i] and ns//3>=2 else 0)-(25 if large[i] and os//3>=2 else 0)
        for j,w in enumerate(W[i]):
            if w and j!=i:z+=w*(P[ns][x[j]]-P[os][x[j]])
        return z
    cur=0
    for i in range(n):
        if large[i] and x[i]//3>=2:cur+=25
        for j in range(i):cur+=W[i][j]*P[x[i]][x[j]]
    T0=35.0
    end=time.time()+52
    it=0
    while time.time()<end:
        it+=1
        i=rng.randrange(n); os=x[i]
        if rng.random()<.12:
            j=rng.randrange(n)
            if i==j:continue
            sj=x[j]
            if sj==os or load[os]-sizes[i]+sizes[j]>cap or load[sj]-sizes[j]+sizes[i]>cap:continue
            # exact swap delta
            old=cur
            x[i],x[j]=sj,os
            nv=cur+move_delta(i,os) + move_delta(j,sj) # not valid due changed, recompute affected
            # recompute directly for affected edges
            nv=cur
            for q in (i,j): nv+=move_delta(q,x[q])
            # move_delta sees current assignment, so calculate old-to-new manually
            nv=cur
            for q in (i,j):
                oq= os if q==i else sj; nq=sj if q==i else os
                nv += (25 if large[q] and nq//3>=2 else 0)-(25 if large[q] and oq//3>=2 else 0)
                for k,w in enumerate(W[q]):
                    if w and k not in (i,j): nv+=w*(P[nq][x[k]]-P[oq][x[k]])
                if q==i: nv+=W[i][j]*(P[nq][os]-P[oq][sj])
            accept=nv<=cur or rng.random()<math.exp(min(0,(cur-nv)/(T0*(1-it/900000))))
            if accept: load[os]+=sizes[j]-sizes[i];load[sj]+=sizes[i]-sizes[j];cur=nv
            else:x[i],x[j]=os,sj
        else:
            ns=rng.randrange(K)
            if load[ns]+sizes[i]-sizes[i] > cap: continue
            d=move_delta(i,ns)
            temp=T0*(1-it/900000)
            if d<=0 or rng.random()<math.exp(max(-50,-d/max(.1,temp))):
                load[os]-=sizes[i];load[ns]+=sizes[i];x[i]=ns;cur+=d
        if cur<bestval:
            bestval=cur;best=x[:];print('best',bestval,'time',round(time.time()-start,1),flush=True)
    print('restart',restart,'cur',cur,'best',bestval,flush=True)
with open('timetable.json','w') as f:json.dump(best,f)
print('FINAL',bestval,'loads',[sum(sizes[i] for i,v in enumerate(best) if v==s) for s in range(K)])
