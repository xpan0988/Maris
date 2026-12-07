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
def reorder(x):
 q=[[0]*15 for _ in range(15)]
 late=[0]*15
 for i,a in enumerate(x):
  late[a]+=25*large[i]
  for j,v in adj[i]:
   if j<i:
    b=x[j];q[a][b]+=v;q[b][a]+=v
 def value(y):
  return sum(q[y[a]][y[b]]*P[a][b] for a in range(15) for b in range(a) if P[a][b])+sum(late[y[a]] for a in range(6,15))
 y=list(range(15)); yc=value(y); by=y[:]; bc=yc
 for k in range(1400):
  a=rr(15);b=rr(15)
  old=y[:]
  if k%5==0:
   a=a//3*3;b=b//3*3
   y[a:a+3],y[b:b+3]=y[b:b+3],y[a:a+3]
  else:
   y[a],y[b]=y[b],y[a]
  cc=value(y)
  if cc<=yc or rnd()<math.exp((yc-cc)/(24*(1-k/1400)+1)):
   yc=cc
   if cc<bc:bc=cc;by=y[:]
  else:y=old
 inv=[by.index(a) for a in range(15)]
 return [inv[a] for a in x]
def local(i,a,b,h):
 hi=h[i]
 return 100*(hi[b]-hi[a])+5*(hi[A[b]]-hi[A[a]])+M[b]*hi[B[b]]-M[a]*hi[B[a]]+hi[O[b]]-hi[O[a]]+L[i][b]-L[i][a]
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
   mode=rnd()
   if mode<.035:
    b=rr(15)
    if a==b:continue
    seen={i}; chain=[i]; k=0; dc=0
    cross=P[a][b]
    for f in chain:
     old=x[f]; new=b if old==a else a
     k+=size[f] if old==a else -size[f]
     hf=h[f]
     dc+=local(f,old,new,h)-(100-cross)*(hf[new]-hf[old])
     for g,v in adj[f]:
      if (x[g]==a or x[g]==b) and g not in seen:
       seen.add(g);chain.append(g)
    if len(chain)==1 or dc>u or load[a]-k>cap or load[b]+k>cap:continue
    load[a]-=k;load[b]+=k
    for f in chain:
     old=x[f]; new=b if old==a else a; x[f]=new
     for g,v in adj[f]:
      hg=h[g];hg[old]-=v;hg[new]+=v
    c+=dc
    if c<best:save(x,c)
    continue
   if mode<.23:
    j=rr(n); b=x[j]; z=rr(n); e=x[z]
    if a==b or a==e or b==e:continue
    sj=size[j]; sz=size[z]
    if load[a]+sz-si>cap or load[b]+si-sj>cap or load[e]+sj-sz>cap:continue
    dc=local(i,a,b,h)+local(j,b,e,h)+local(z,e,a,h)
    correction=P[a][b]+P[b][e]+P[e][a]-100
    dc+=correction*(w[i][j]+w[j][z]+w[z][i])-2*(P[b][e]*w[z][i]+P[e][a]*w[i][j]+P[a][b]*w[j][z])
    if dc>u:continue
    for f,old,new in ((i,a,b),(j,b,e),(z,e,a)):
     x[f]=new;load[old]-=size[f];load[new]+=size[f]
     for g,v in adj[f]:
      hg=h[g]; hg[old]-=v;hg[new]+=v
    c+=dc
    if c<best:save(x,c)
    continue
   if mode<.76:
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
 assert score(x)==c, (score(x),c)
 return c
deadline=time.monotonic()+float(sys.argv[2])
for r in range(100):
 left=deadline-time.monotonic()
 if left<.12:break
 fresh=bx is None or (False)
 x=initial() if fresh else reorder(bx)
 t0=260 if fresh else [18,8,27,70,16,40,12][r%7]
 c=anneal(x,min(left-.06, 9 if fresh else 6),t0,.65)
 print(r,c,best,flush=True)
