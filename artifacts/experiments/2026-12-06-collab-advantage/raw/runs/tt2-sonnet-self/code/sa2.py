import json,random,math,time
d=json.load(open('instance.json'));n=180;C=d['capacity'];sz=d['size'];lg=d['large']
W=[[0]*n for _ in range(n)]
for s in d['students']:
    for a in s:
        for b in s:
            if a<b:W[a][b]+=1;W[b][a]+=1
nb=[[(j,W[i][j]) for j in range(n) if W[i][j]] for i in range(n)]
def pc(a,b):
    if a==b:return 100
    if a//3!=b//3:
        return 1 if (b%3==0 and a%3==2 and b//3-a//3==1) or (a%3==0 and b%3==2 and a//3-b//3==1) else 0
    return 2 if abs(a-b)==2 else 5
P=[[pc(a,b) for b in range(15)] for a in range(15)]
def ec(i,s,x):
    return sum(w*P[s][x[j]] for j,w in nb[i])+(25 if lg[i] and s//3>=2 else 0)
random.seed(7)
# greedy init
x=[-1]*n;load=[0]*15
for i in sorted(range(n),key=lambda i:-sz[i]):
    best=min((s for s in range(15) if load[s]+sz[i]<=C),key=lambda s:sum(w*P[s][x[j]] for j,w in nb[i] if x[j]>=0)+(25 if lg[i] and s//3>=2 else 0))
    x[i]=best;load[best]+=sz[i]
x=json.load(open('prev.json'));load=[0]*15
for i in range(n):load[x[i]]+=sz[i]
T0=time.time();T=30.0;cur=sum(ec(i,x[i],x) for i in range(n))//2+25*0
cur=sum(ec(i,x[i],x)-(25 if lg[i] and x[i]//3>=2 else 0)*0 for i in range(n))
best=None;bc=10**9
def total():
    t=0
    for i in range(n):
        t+=sum(w*P[x[i]][x[j]] for j,w in nb[i] if j>i)+(25 if lg[i] and x[i]//3>=2 else 0)
    return t
cur=total();bc=cur;best=x[:]
it=0
while True:
    it+=1
    if it%2000==0:
        el=time.time()-T0
        if el>50:break
        T=6*(0.02/6)**(el/50)
    if random.random()<0.6:
        i=random.randrange(n);s=random.randrange(15);o=x[i]
        if s==o or load[s]+sz[i]>C:continue
        dl=ec(i,s,x)-ec(i,o,x)
        if dl<=0 or random.random()<math.exp(-dl/T):
            x[i]=s;load[o]-=sz[i];load[s]+=sz[i];cur+=dl
    else:
        i=random.randrange(n);j=random.randrange(n);a,b=x[i],x[j]
        if a==b or load[a]-sz[i]+sz[j]>C or load[b]-sz[j]+sz[i]>C:continue
        dl=ec(i,b,x)-ec(i,a,x)
        x[i]=b;dl+=ec(j,a,x)-ec(j,b,x)
        # pair term correction: W counted with stale positions
        dl-=0
        x[i]=a
        # exact: compute via before/after
        before=ec(i,a,x)+ec(j,b,x)
        x[i]=b;x[j]=a
        after=ec(i,b,x)+ec(j,a,x)
        w=W[i][j];before-=0
        dl=after-before
        # pair term double-counted identically before/after properly? recompute exact
        dl=dl-(w*P[b][a]-w*P[a][b])*0
        if dl<=0 or random.random()<math.exp(-dl/T):
            load[a]+=sz[j]-sz[i];load[b]+=sz[i]-sz[j]
        else:
            x[i]=a;x[j]=b
    if it%2000==0:
        cur=total()
        if cur<bc:bc=cur;best=x[:]
cur=total()
if cur<bc:bc=cur;best=x[:]
print(bc,it)
json.dump(best,open('new.json','w'))
