import json,random,math,time,sys
d=json.load(open('instance.json'))
n=180;cap=d['capacity'];size=d['size'];large=d['large']
W=[[0]*n for _ in range(n)]
for s in d['students']:
    for a in s:
        for b in s:
            if a<b:W[a][b]+=1;W[b][a]+=1
nb=[[(j,W[i][j]) for j in range(n) if W[i][j]] for i in range(n)]
def pc(a,b):
    if a==b:return 100
    if a//3==b//3:return 2 if abs(a-b)==2 else 5
    return 1 if (a%3==2 and b%3==0 and b//3==a//3+1) or (b%3==2 and a%3==0 and a//3==b//3+1) else 0
C=[[pc(a,b) for b in range(15)] for a in range(15)]
def ec(i,s,x):
    return sum(w*C[s][x[j]] for j,w in nb[i])+(25 if large[i] and s//3>=2 else 0)
def true(x):
    return sum(C[x[a]][x[b]] for s in d['students'] for k,a in enumerate(s) for b in s[k+1:])+25*sum(1 for i in range(n) if large[i] and x[i]//3>=2)
def run(x,T0,L,seed):
    random.seed(seed)
    load=[0]*15
    for i in range(n):load[x[i]]+=size[i]
    cur=true(x);bx=x[:];bc=cur;t0=time.time();it=0;T=T0
    while True:
        it+=1
        if it%2000==0:
            el=time.time()-t0
            if el>L:break
            T=T0*math.exp(-el/L*math.log(T0/0.05))
        i=random.randrange(n);o=x[i]
        if random.random()<0.5:
            s=random.randrange(15)
            if s==o or load[s]+size[i]>cap:continue
            delta=ec(i,s,x)-ec(i,o,x)
            if delta<=0 or random.random()<math.exp(-delta/T):
                x[i]=s;load[o]-=size[i];load[s]+=size[i];cur+=delta
        else:
            j=random.randrange(n);p=x[j]
            if p==o:continue
            if load[o]-size[i]+size[j]>cap or load[p]-size[j]+size[i]>cap:continue
            before=ec(i,o,x)+ec(j,p,x)
            x[i]=p;x[j]=o
            delta=ec(i,p,x)+ec(j,o,x)-before
            if delta<=0 or random.random()<math.exp(-delta/T):
                load[o]+=size[j]-size[i];load[p]+=size[i]-size[j];cur+=delta
            else:x[i]=o;x[j]=p
        if cur<bc:bc=cur;bx=x[:]
    return bx
x=json.load(open('timetable.json'))
best=x[:];bc=true(best)
print('start',bc)
bx=run(x[:],float(sys.argv[1]),float(sys.argv[2]),int(sys.argv[3]))
c=true(bx);ld=[0]*15
for i in range(n):ld[bx[i]]+=size[i]
print(c,max(ld),cap)
if c<bc and max(ld)<=cap:json.dump(bx,open('timetable.json','w'))
