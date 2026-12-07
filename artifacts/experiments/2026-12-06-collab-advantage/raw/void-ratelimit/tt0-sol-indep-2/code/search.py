import json, random, math, time, sys, os
from itertools import combinations
D=json.load(open('instance.json'))
size=D['size']; large=D['large']; cap=D['capacity']; n=len(size)
w=[[0]*n for i in range(n)]
for st in D['students']:
 for i,j in combinations(st,2):
  w[i][j]+=1; w[j][i]+=1
adj=[[(j,v) for j,v in enumerate(row) if v] for row in w]
P=[[100 if a==b else (2 if abs(a-b)==2 else 5) if a//3==b//3 else int(abs(a-b)==1) for b in range(15)] for a in range(15)]
A=[s//3*3+(1 if s%3!=1 else 0) for s in range(15)]
B=[s//3*3+(2 if s%3==1 else (0 if s%3==2 else 2)) for s in range(15)]
M=[5 if s%3==1 else 2 for s in range(15)]
O=[(s-1 if s else 15) if s%3==0 else (s+1 if s<14 else 15) if s%3==2 else 15 for s in range(15)]
L=[[25*large[i] if s>=6 else 0 for s in range(15)] for i in range(n)]
rng=random.Random(int(sys.argv[1])); rr=rng.randrange; rnd=rng.random
def score(x):
 return sum(v*P[x[i]][x[j]] for i in range(n) for j,v in adj[i] if j<i)+sum(L[i][s] for i,s in enumerate(x))
best=10**9; bx=None
if os.path.exists('timetable.json'):
 bx=json.load(open('timetable.json')); best=score(bx)
def save(x,c):
 global best,bx
 if c<best:
  best=c; bx=x[:]
  with open('timetable.json','w') as f: json.dump(x,f)
def initial():
 x=[-1]*n; load=[0]*15
 h=[[0]*16 for _ in x]
 for i in sorted(range(n),key=lambda i: -size[i]*(.35+rnd())):
  a=h[i]
  s=min((s for s in range(15) if load[s]+size[i]<=cap),key=lambda s:100*a[s]+5*a[A[s]]+M[s]*a[B[s]]+a[O[s]]+L[i][s]+rnd()*25)
  x[i]=s;load[s]+=size[i]
  for j,v in adj[i]:h[j][s]+=v
 return x
def anneal(x, seconds, t0, t1):
 h=[[0]*16 for _ in x]; load=[0]*15
 for i,s in enumerate(x):
  load[s]+=size[i]
  for j,v in adj[i]: h[j][s]+=v
 c=score(x); save(x,c)
 start=time.monotonic(); end=start+seconds
 while (now:=time.monotonic())<end:
  t=t0*(t1/t0)**((now-start)/seconds)
  lim=[-t*math.log(max(1e-15,rnd())) for _ in range(2048)]
  for u in lim:
   i=rr(n); a=x[i]; si=size[i]
   if rnd()<.70:
    j=rr(n); b=x[j]
    if a==b:continue
    k=si-size[j]
    if load[a]-k>cap or load[b]+k>cap:continue
   else:
    j=-1; b=rr(15); k=si
    if a==b or load[b]+k>cap:continue
   hi=h[i]; aa=A[a]; ab=A[b]; ba=B[a]; bb=B[b]; ma=M[a]; mb=M[b]; oa=O[a]; ob=O[b]
   dc=100*(hi[b]-hi[a])+5*(hi[ab]-hi[aa])+mb*hi[bb]-ma*hi[ba]+hi[ob]-hi[oa]+L[i][b]-L[i][a]
   if j>=0:
    hj=h[j]
    dc+=100*(hj[a]-hj[b])+5*(hj[aa]-hj[ab])+ma*hj[ba]-mb*hj[bb]+hj[oa]-hj[ob]+L[j][a]-L[j][b]+(2*P[a][b]-200)*w[i][j]
   if dc>u:continue
   x[i]=b; load[a]-=k;load[b]+=k
   for z,v in adj[i]:
    hz=h[z]; hz[a]-=v;hz[b]+=v
   if j>=0:
    x[j]=a
    for z,v in adj[j]:
     hz=h[z];hz[b]-=v;hz[a]+=v
   c+=dc
   if c<best:save(x,c)
 return c
deadline=time.monotonic()+float(sys.argv[2])
for r in range(100):
 left=deadline-time.monotonic()
 if left<.12:break
 fresh=bx is None or (r%4==3 and left>6)
 x=initial() if fresh else bx[:]
 t0=260 if fresh else [25,55,105,35,16,45,70][r%7]
 c=anneal(x,min(left-.06, 9 if fresh else 6),t0,.65)
 print(r,c,best,flush=True)
