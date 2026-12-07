import json,random,time,math,os,sys,itertools
start=time.monotonic()
A=json.load(open('instance.json')); n=180; sz=A['size']; L=A['large']; cap=A['capacity']
W=[[0]*n for _ in range(n)]
for st in A['students']:
 for i,j in itertools.combinations(st,2):W[i][j]+=1;W[j][i]+=1
P=[[100 if a==b else (5 if abs(a-b)==1 else 2) if a//3==b//3 else int(abs(a-b)==1) for b in range(15)]for a in range(15)]
V=[sum(x<<(16*i) for i,x in enumerate(row)) for row in W]
U=[[(25 if l and a>=6 else 0) for a in range(15)] for l in L]
shift=[16*i for i in range(n)]
def init(x):
 global H,load,c
 H=[sum(v*P[a][b] for v,b in zip(V,x))+sum(U[i][a]<<shift[i] for i in range(n)) for a in range(15)]
 load=[sum(z for z,b in zip(sz,x) if a==b) for a in range(15)]
 c=sum(((H[b]>>shift[i])&65535)+U[i][b] for i,b in enumerate(x))//2
def move(i,a,b):
 v=V[i]
 for t,k in dif[a][b]: H[t]+=v*k
 load[a]-=sz[i];load[b]+=sz[i];x[i]=b
dif=[[[(t,P[t][b]-P[t][a])for t in range(15) if P[t][b]!=P[t][a]]for b in range(15)]for a in range(15)]
if os.path.exists('timetable.json'):x=json.load(open('timetable.json'))
else:
 x=[-1]*n;load=[0]*15
 for i in sorted(range(n),key=sz.__getitem__,reverse=True):
  a=load.index(min(load));x[i]=a;load[a]+=sz[i]
init(x);best=c;bx=x[:];rr=random.randrange;rand=random.random
stage=int(sys.argv[1]);cycle=0
while time.monotonic()-start<54:
 x=bx[:];init(x)
 duration=(25 if stage==0 and cycle==0 else 10)
 top=(65 if stage==0 and cycle==0 else random.uniform(8,25))
 s=time.monotonic();now=s
 while now-s<duration and now-start<54:
  temp=top*(0.35/top)**((now-s)/duration)
  for _ in range(1024):
   i=rr(n);a=x[i];z=sz[i];j=-1
   if rand()<0.55:
    j=rr(n);b=x[j];dz=z-sz[j]
    if a==b or load[b]+dz>cap or load[a]-dz>cap:continue
   else:
    b=rr(15)
    if a==b or load[b]+z>cap:continue
   # extraction individually to avoid carry between lanes
   p=shift[i];d=((H[b]>>p)&65535)-((H[a]>>p)&65535)
   if j>=0:
    p=shift[j];d+=((H[a]>>p)&65535)-((H[b]>>p)&65535)-2*W[i][j]*(100-P[a][b])
   if d>0 and (d>12*temp or rand()>math.exp(-d/temp)):continue
   move(i,a,b)
   if j>=0:move(j,b,a)
   c+=d
   if c<best:best=c;bx=x[:]
  now=time.monotonic()
 json.dump(bx,open('timetable.json','w'))
 print(best,flush=True);cycle+=1
