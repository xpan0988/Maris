import json, random, math, time, os, sys
from itertools import combinations
start=time.monotonic()
r=random.Random(int(sys.argv[1]))
d=json.load(open('instance.json')); sizes=d['size']; cap=d['capacity']; large=d['large']; n=len(sizes)
W=[[0]*n for _ in sizes]
for st in d['students']:
 for i,j in combinations(st,2):
  W[i][j]+=1;W[j][i]+=1
adj=[[(j,v) for j,v in enumerate(row) if v] for row in W]
P=[[100 if a==b else (5 if abs(a-b)==1 else 2) if a//3==b//3 else int(abs(a-b)==1) for b in range(15)] for a in range(15)]
shift=[20*i for i in range(15)]; mask=(1<<20)-1
pack=lambda v:sum(a<<s for a,s in zip(v,shift))
pp=[pack(row) for row in P]
mv=[[[v*(pp[b]-pp[a]) for v in range(max(map(max,W))+1)] for b in []] for a in []]
mx=max(map(max,W)); mv=[[[v*(pp[b]-pp[a]) for v in range(mx+1)] for b in range(15)] for a in range(15)]
def init(x):
 global S,L,F,c
 S=x[:];L=[0]*15
 for i,a in enumerate(S):L[a]+=sizes[i]
 F=[sum(pp[S[j]]*w for j,w in row)+pack([25*int(large[i] and s>=6) for s in range(15)]) for i,row in enumerate(adj)]
 c=sum(W[i][j]*P[S[i]][S[j]] for i in range(n) for j in range(i))+sum(25 for i,a in enumerate(S) if large[i] and a>=6)
def change(i,a,b):
 S[i]=b;L[a]-=sizes[i];L[b]+=sizes[i];t=mv[a][b]
 for j,v in adj[i]: F[j]+=t[v]
if os.path.exists('timetable.json'):x=json.load(open('timetable.json'))
else:
 x=[0]*n;l=[0]*15
 for i in sorted(range(n),key=lambda i:-sizes[i]):
  a=l.index(min(l));l[a]+=sizes[i];x[i]=a
init(x);best=c;bx=x[:]; rand=r.random; rr=r.randrange; steps=0
duration=float(sys.argv[2]);new=sys.argv[3]=='1'
# Infer contiguous exam groups from the density of shared students.
cuts=[sum(W[i][j] for i in range(max(0,k-12),k) for j in range(k,min(n,k+12))) for k in range(n+1)]
dp={0:(0,[])}
for k in range(1,n+1):
 cand=[(dp[h][0]+cuts[k]+2*(k-h-14)**2,dp[h][1]+[k]) for h in range(max(0,k-20),k-8) if h in dp]
 if cand:dp[k]=min(cand)
bounds=list(range(0,n,14))+[n]
groups=[list(range(lo,hi)) for lo,hi in zip(bounds,bounds[1:])]
groupof={i:g for g in groups for i in g}
def block(T):
 global c,best,bx,over
 g=r.choice(groups); a=rr(15);b=rr(15)
 if a==b:return
 if rand()<.5:
  aa=a//3;bb=b//3
  if aa==bb:return
  rev=rand()<.5
  m={s:3*(bb if s//3==aa else aa)+(2-s%3 if rev else s%3) for s in range(15) if s//3 in (aa,bb)}
 else:
  z=rr(15)
  m={a:b,b:z,z:a} if z!=a and z!=b and rand()<.26 else {a:b,b:a}
 if rand()<.33:
  g=g+r.choice([h for h in groups if h!=g])
 changes=[(i,S[i],m[S[i]]) for i in g if S[i] in m]
 if len(changes)<2:return
 loads=L[:];delta=0
 for k,(i,a,b) in enumerate(changes):
  loads[a]-=sizes[i];loads[b]+=sizes[i]
  f=F[i];delta+=((f>>shift[b])&mask)-((f>>shift[a])&mask)
  for j,u,v in changes[:k]:delta+=W[i][j]*(P[b][v]+P[a][u]-P[a][v]-P[b][u])
 pen=sum(max(0,l-cap) for l in loads)-over
 penalty=rate*pen
 if delta+penalty<=0 or (delta+penalty<15*T and rand()<math.exp(-(delta+penalty)/T)):
  for i,a,b in changes:change(i,a,b)
  c+=delta;over+=pen
  if over==0 and c<best:best=c;bx=S[:]
over=0;rate=1
while time.monotonic()-start<duration:
 elapsed=time.monotonic()-start
 if new: frac=min(1,elapsed/(duration*.80)); T=65*(.014**frac)
 else:
  frac=min(1,elapsed/duration); T=float(sys.argv[4])*(.04**frac)
 rate=1+(elapsed%8)/2 if frac<.85 else 14
 for _ in range(3000):
  steps+=1
  if steps%9==0:
   block(T);continue
  i=rr(n);a=S[i];swap=rand()<.35;j=(r.choice(groupof[i]) if rand()<.65 else rr(n)) if swap else -1;b=S[j] if swap else rr(15)
  if a==b:continue
  net=sizes[i]-(sizes[j] if swap else 0)
  pen=max(0,L[b]+net-cap)+max(0,L[a]-net-cap)-max(0,L[b]-cap)-max(0,L[a]-cap)
  penalty=rate*pen
  f=F[i]; delta=((f>>shift[b])&mask)-((f>>shift[a])&mask)
  if swap:
   f=F[j];delta+=((f>>shift[a])&mask)-((f>>shift[b])&mask)-2*W[i][j]*(100-P[a][b])
  if delta+penalty<=0 or (delta+penalty<15*T and rand()<math.exp(-(delta+penalty)/T)):
   change(i,a,b)
   if swap:change(j,b,a)
   c+=delta;over+=pen
   if over==0 and c<best:
    best=c;bx=S[:]
 json.dump(bx,open('timetable.json','w'))
print(best,steps)
