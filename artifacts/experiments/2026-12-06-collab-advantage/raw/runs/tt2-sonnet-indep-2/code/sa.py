import json,random,math,time
d=json.load(open('instance.json'));n=180;cap=d['capacity'];sz=d['size'];lg=d['large']
W=[{} for _ in range(n)]
for s in d['students']:
    for i in s:
        for j in s:
            if i<j:
                W[i][j]=W[i].get(j,0)+1;W[j][i]=W[j].get(i,0)+1
def pc(a,b):
    if a==b:return 100
    if a//3!=b//3:
        lo,hi=min(a,b),max(a,b)
        return 1 if (hi//3==lo//3+1 and lo%3==2 and hi%3==0) else 0
    p=abs(a-b);return 5 if p==1 else 2
C=[[pc(a,b) for b in range(15)] for a in range(15)]
nb=[list(W[i].items()) for i in range(n)]
def pen(i,s):return 25 if lg[i] and s>=6 else 0
def ec(i,s,sl):
    return sum(w*C[s][sl[j]] for j,w in nb[i])+pen(i,s)
random.seed(1)
# initial: greedy by size
sl=[0]*n;load=[0]*15
for i in sorted(range(n),key=lambda i:-sz[i]):
    s=min((s for s in range(15) if load[s]+sz[i]<=cap),key=lambda s:(ec(i,s,sl) if False else load[s]))
    sl[i]=s;load[s]+=sz[i]
cur=sum(ec(i,sl[i],sl) for i in range(n))//1
tot=lambda:(sum(sum(w*C[sl[i]][sl[j]] for j,w in nb[i]) for i in range(n))//2+sum(pen(i,sl[i]) for i in range(n)))
cur=tot();best=cur;bs=sl[:]
T0,T1=30.0,0.3;t0=time.time();L=50;it=0
while True:
    it+=1
    if it%2000==0:
        f=(time.time()-t0)/L
        if f>=1:break
        T=T0*(T1/T0)**f
    elif it==1:T=T0
    i=random.randrange(n);a=sl[i]
    if random.random()<0.5:
        b=random.randrange(15)
        if b==a or load[b]+sz[i]>cap:continue
        dl=ec(i,b,sl)-ec(i,a,sl)
        if dl<=0 or random.random()<math.exp(-dl/T):
            sl[i]=b;load[a]-=sz[i];load[b]+=sz[i];cur+=dl
    else:
        j=random.randrange(n);b=sl[j]
        if a==b:continue
        if load[a]-sz[i]+sz[j]>cap or load[b]-sz[j]+sz[i]>cap:continue
        w=W[i].get(j,0)
        dl=ec(i,b,sl)-ec(i,a,sl)+ec(j,a,sl)-ec(j,b,sl)
        # correct i-j pair double count
        dl-= w*(C[b][a]-C[a][a])*0  # pair cost symmetric & unchanged by swap except same-slot; handle:
        # ec(i,b) uses sl[j]=b -> counted C[b][b]; true is C[b][a]; fix
        dl+= -w*C[b][b]+w*C[b][a] - w*C[a][a]+w*C[a][b] + w*C[a][a] - w*C[b][b]*0
        # recompute exactly instead
        sl[i],sl[j]=b,a
        new=ec(i,b,sl)+ec(j,a,sl)-w*C[b][a]
        sl[i],sl[j]=a,b
        old=ec(i,a,sl)+ec(j,b,sl)-w*C[a][b]
        dl=new-old
        if dl<=0 or random.random()<math.exp(-dl/T):
            sl[i],sl[j]=b,a;load[a]+=sz[j]-sz[i];load[b]+=sz[i]-sz[j];cur+=dl
    if cur<best:best=cur;bs=sl[:]
sl=bs
L2=[0]*15
for i in range(n):L2[sl[i]]+=sz[i]
assert max(L2)<=cap
print(tot(),best)
json.dump(sl,open('timetable.json','w'))
