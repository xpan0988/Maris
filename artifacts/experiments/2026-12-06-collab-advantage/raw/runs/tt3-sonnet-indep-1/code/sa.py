import json,random,math,time
d=json.load(open('instance.json'));n=len(d['size']);cap=d['capacity'];L=d['large']
sz=[0]*n
W=[dict() for _ in range(n)]
for st in d['students']:
    for x in st: sz[x]+=1
    for a in st:
        for b in st:
            if a!=b: W[a][b]=W[a].get(b,0)+1
W=[list(w.items()) for w in W]
def pc(a,b):
    if a==b:return 100
    da,db=a//3,b//3
    if da==db:
        return 2 if abs(a-b)==2 else 5
    if db==da+1 and b%3==0 and a%3==2:return 1
    if da==db+1 and a%3==0 and b%3==2:return 1
    return 0
C=[[pc(a,b) for b in range(15)] for a in range(15)]
def lp(i,s): return 25 if L[i] and s>=6 else 0
random.seed(1)
# greedy init
load=[0]*15;S=[0]*n
for i in sorted(range(n),key=lambda i:-sz[i]):
    best=None
    for s in range(15):
        if load[s]+sz[i]<=cap:
            c=sum(w*C[s][S[j]] for j,w in W[i] if j<n and S[j]>=0) if False else 0
            c=lp(i,s)*1+load[s]*1e-3
            if best is None or c<best[0]:best=(c,s)
    S[i]=best[1];load[best[1]]+=sz[i]
def cost1(i,s):
    return sum(w*C[s][S[j]] for j,w in W[i])+lp(i,s)
T0=time.time();T=30.0;lim=50
it=0
while True:
    it+=1
    if it%1000==0:
        f=(time.time()-T0)/lim
        if f>=1:break
        T=30*(0.005/30)**f if False else 30*(0.02)**f
    i=random.randrange(n);s=S[i]
    if random.random()<0.6:
        t=random.randrange(15)
        if t==s or load[t]+sz[i]>cap:continue
        dl=cost1(i,t)-cost1(i,s)
        if dl<=0 or random.random()<math.exp(-dl/T):
            load[s]-=sz[i];load[t]+=sz[i];S[i]=t
    else:
        j=random.randrange(n);t=S[j]
        if t==s:continue
        if load[s]-sz[i]+sz[j]>cap or load[t]-sz[j]+sz[i]>cap:continue
        old=cost1(i,s)+cost1(j,t)
        S[i]=t;S[j]=s
        new=cost1(i,t)+cost1(j,s)
        # correct pair double count if i,j related
        wij=sum(w for k,w in W[i] if k==j)
        dl=new-old+wij*(C[s][t]*0)  # pair cost symmetric under swap: old counted with (s,t) both, new with (t,s) equal; fine
        dl=new-old
        if dl<=0 or random.random()<math.exp(-dl/T):
            load[s]+=sz[j]-sz[i];load[t]+=sz[i]-sz[j]
        else:S[i]=s;S[j]=t
tot=sum(W[i][k][1]*C[S[i]][S[W[i][k][0]]] for i in range(n) for k in range(len(W[i])))//2+sum(lp(i,S[i]) for i in range(n))
assert all(l<=cap for l in load)
print(tot,it)
json.dump(S,open('timetable.json','w'))
