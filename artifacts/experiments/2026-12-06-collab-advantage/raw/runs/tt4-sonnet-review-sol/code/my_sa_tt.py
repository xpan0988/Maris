import json,random,math,time
d=json.load(open('instance.json'));n=180;cap=d['capacity'];size=d['size'];large=d['large']
W=[[0]*n for _ in range(n)]
for s in d['students']:
    for a in s:
        for b in s:
            if a<b:W[a][b]+=1;W[b][a]+=1
nb=[[(j,W[i][j]) for j in range(n) if W[i][j]] for i in range(n)]
def pc(a,b):
    if a==b:return 100
    if a//3==b//3:return 2 if abs(a-b)==2 else 5
    if (a%3==2 and b%3==0 and b//3==a//3+1) or (b%3==2 and a%3==0 and a//3==b//3+1):return 1
    return 0
P=[[pc(a,b) for b in range(15)] for a in range(15)]
L=[25 if large[i] else 0 for i in range(n)]
x=json.load(open('colleague_timetable.json'))
def ec(i,s):
    return sum(w*P[s][x[j]] for j,w in nb[i])+(L[i] if s//3>=2 else 0)
load=[0]*15
for i in range(n):load[x[i]]+=size[i]
def total():
    return sum(W[i][j]*P[x[i]][x[j]] for i in range(n) for j in range(i+1,n))+sum(L[i] for i in range(n) if x[i]//3>=2)
cur=total();best=cur;bx=x[:];print(cur)
t0=time.time();T=6.0;it=0
while True:
    it+=1
    if it%2000==0:
        f=(time.time()-t0)/45
        if f>=1:break
        T=6.0*math.exp(-6*f)
    i=random.randrange(n);a=x[i]
    if random.random()<.5:
        b=random.randrange(15)
        if b==a or load[b]+size[i]>cap:continue
        dl=ec(i,b)-ec(i,a)
        if dl<=0 or random.random()<math.exp(-dl/T):
            load[a]-=size[i];load[b]+=size[i];x[i]=b;cur+=dl
    else:
        j=random.randrange(n);b=x[j]
        if a==b or load[a]-size[i]+size[j]>cap or load[b]-size[j]+size[i]>cap:continue
        w=W[i][j]
        dl=(ec(i,b)-w*P[b][b])-(ec(i,a)-w*P[a][b])+(ec(j,a)-w*P[a][a])-(ec(j,b)-w*P[a][b])
        if dl<=0 or random.random()<math.exp(-dl/T):
            load[a]+=size[j]-size[i];load[b]+=size[i]-size[j];x[i]=b;x[j]=a;cur+=dl
    if cur<best:best=cur;bx=x[:]
x=bx
loads=[sum(size[i] for i in range(n) if x[i]==s) for s in range(15)]
print(best,total(),max(loads),cap,it)
if max(loads)<=cap and len(x)==180:json.dump(x,open('timetable.json','w'))
