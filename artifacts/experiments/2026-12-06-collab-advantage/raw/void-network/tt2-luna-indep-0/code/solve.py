import json, random, math, time

X=json.load(open('instance.json')); n=180; K=15; cap=X['capacity']
sz=X['size']; large=X['large']; students=X['students']
w=[[0]*n for _ in range(n)]
for st in students:
    for ai in range(len(st)):
        for bi in range(ai):
            a,b=st[ai],st[bi]; w[a][b]+=1; w[b][a]+=1
def pen(a,b):
    if a==b:return 100
    da,pa=divmod(a,3); db,pb=divmod(b,3)
    if da==db:return 5 if abs(pa-pb)==1 else 2
    if db==da+1 and pa==2 and pb==0:return 1
    if da==db+1 and pb==2 and pa==0:return 1
    return 0
P=[[pen(a,b) for b in range(K)] for a in range(K)]
adj=[[(j,w[i][j]) for j in range(n) if w[i][j]] for i in range(n)]
def move_delta(i,old,new,asgn):
    d=25*(large[i] and new//3 in (2,3,4))-25*(large[i] and old//3 in (2,3,4))
    for j,ww in adj[i]: d += ww*(P[new][asgn[j]]-P[old][asgn[j]])
    return d
def objective(a):
    z=sum(25 for i in range(n) if large[i] and a[i]//3>=2)
    for i in range(n):
        for j,ww in adj[i]:
            if j<i:z+=ww*P[a[i]][a[j]]
    return z
best=None; bestv=10**18
start=time.time()
for restart in range(8):
    a=[-1]*n; load=[0]*K
    order=list(range(n)); random.shuffle(order); order.sort(key=lambda i:-(sum(x for _,x in adj[i])*sz[i]))
    for i in order:
        opts=[s for s in range(K) if load[s]+sz[i]<=cap]
        random.shuffle(opts)
        def initial_delta(q):
            z=25*(large[i] and q//3>=2)
            for j,ww in adj[i]:
                if a[j]>=0:z+=ww*P[q][a[j]]
            return z
        s=min(opts,key=initial_delta)
        a[i]=s; load[s]+=sz[i]
    cur=objective(a)
    # anneal with occasional swaps; capacity always preserved
    end=min(start+58,time.time()+7.2)
    it=0
    while time.time()<end:
        it+=1
        if random.random()<.12:
            i,j=random.sample(range(n),2); si,sj=a[i],a[j]
            if si!=sj and load[si]-sz[i]+sz[j]<=cap and load[sj]-sz[j]+sz[i]<=cap:
                d=move_delta(i,si,sj,a)+move_delta(j,sj,si,a)-2*w[i][j]*(P[sj][si]-P[si][sj])
                # correction: each move sees the other at its old slot; desired pair unchanged swap
                d=0
                for x,y,ox,nx in ((i,j,si,sj),(j,i,sj,si)):
                    for q,ww in adj[x]:
                        if q!=y:d+=ww*(P[nx][a[q]]-P[ox][a[q]])
                if d<0 or random.random()<math.exp(-d/max(.1,18*(1-it/300000))):
                    a[i],a[j]=sj,si; load[si]+=sz[j]-sz[i]; load[sj]+=sz[i]-sz[j]; cur+=d
        else:
            i=random.randrange(n); old=a[i]
            opts=[s for s in range(K) if s!=old and load[s]+sz[i]<=cap]
            if not opts:continue
            new=random.choice(opts); d=move_delta(i,old,new,a)
            temp=max(.1,22*(1-it/300000))
            if d<0 or random.random()<math.exp(-d/temp):
                a[i]=new;load[old]-=sz[i];load[new]+=sz[i];cur+=d
        if cur<bestv:
            bestv=cur;best=a[:]; print(bestv, 'restart',restart,'t',round(time.time()-start,1),flush=True)
    random.seed(restart+19)
json.dump(best,open('timetable.json','w'))
print('FINAL',bestv,'loads',[sum(sz[i] for i in range(n) if best[i]==s) for s in range(K)])
