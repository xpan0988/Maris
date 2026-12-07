import json,random,math,time,sys,os
from itertools import combinations
start=time.monotonic()
D=json.load(open('instance.json')); size=D['size']; C=D['capacity']
n=180; K=15
w=[[0]*n for i in range(n)]
for st in D['students']:
 for i,j in combinations(st,2): w[i][j]+=1;w[j][i]+=1
def cost(a,b):
 if a==b:return 100
 if a//3==b//3:return 5 if abs(a-b)==1 else 2
 return int(abs(a-b)==1)
p=[[cost(a,b) for b in range(K)] for a in range(K)]
pen=[[25*int(l and a>=6) for a in range(K)] for l in D['large']]
sh=[i*20 for i in range(n)]; mask=2**20-1
v=[sum(x<<s for x,s in zip(row,sh)) for row in w]
upd=[[[ (k,p[b][k]-p[a][k]) for k in range(K) if p[b][k]!=p[a][k]] for b in range(K)] for a in range(K)]
vv=[{d:d*x for d in range(-100,101) if d in {z for row in upd for u in row for _,z in u}} for x in []]
diff={z for row in upd for u in row for _,z in u}
vv=[{z:z*x for z in diff} for x in v]
def score(s):
 return sum(w[i][j]*p[s[i]][s[j]] for i in range(n) for j in range(i))+sum(pen[i][a] for i,a in enumerate(s))
r=random.randrange; rand=random.random
if os.path.exists('timetable.json'):
 bests=json.load(open('timetable.json')); best=score(bests)
else:
 best=10**10;bests=[]
def run(s,t0,t1,sec):
 global best,bests
 h=[sum(v[i]*p[a][k] for i,a in enumerate(s)) for k in range(K)]
 loads=[sum(size[i] for i,a in enumerate(s) if a==k) for k in range(K)]
 f=score(s);loc=range(180)
 end=time.monotonic()+sec
 while time.monotonic()<end:
  T=t1*(t0/t1)**((end-time.monotonic())/sec)
  capweight=3+8*(1-(end-time.monotonic())/sec)**4
  for it in range(1500):
   i=r(n);a=s[i];j=-1
   u=rand()
   if u<.065:
    x=r(5);y=r(5);flip=r(2)
    if x==y:flip=1
    g=(i//14)*14
    ids=range(g,min(n,g+14))
    moved=[]
    for e in ids:
     old=s[e];day,pos=divmod(old,3)
     if day!=x and day!=y:continue
     new=3*(y if day==x else x)+(2-pos if flip else pos)
     if new!=old:moved.append((e,old,new))
    if not moved:continue
    ch={};d=0
    for idx,(e,old,new) in enumerate(moved):
     d+=((h[new]>>sh[e])&mask)-((h[old]>>sh[e])&mask)+pen[e][new]-pen[e][old]
     ch[old]=ch.get(old,0)-size[e];ch[new]=ch.get(new,0)+size[e]
     for ee,oo,nn in moved[:idx]:
      d+=w[e][ee]*(p[new][nn]+p[old][oo]-p[new][oo]-p[old][nn])
    delta=d+capweight*sum(max(0,loads[k]+v-C)-max(0,loads[k]-C) for k,v in ch.items())
    if delta>0 and (delta>12*T or rand()>=math.exp(-delta/T)):continue
    for k,change in ch.items():loads[k]+=change
    for e,old,new in moved:
     s[e]=new;ve=vv[e]
     for k,y in upd[old][new]:h[k]+=ve[y]
    f+=d
    if f<best and max(loads)<=C:best=f;bests=s[:]
    continue
   if u<.52:
    g=i//14*14 if i<168 else 168
    j=g+r(14 if i<168 else 12);b=s[j]
   elif u<.58:
    j=r(n);b=s[j]
   else:b=r(K)
   if a==b:continue
   d=((h[b]>>sh[i])&mask)-((h[a]>>sh[i])&mask)+pen[i][b]-pen[i][a]
   z=size[i]
   if j>=0:
    d+=((h[a]>>sh[j])&mask)-((h[b]>>sh[j])&mask)+pen[j][a]-pen[j][b]-2*w[i][j]*(100-p[a][b]);z-=size[j]
   l=loads[a];m=loads[b]
   delta=d+capweight*(max(0,l-z-C)+max(0,m+z-C)-max(0,l-C)-max(0,m-C))
   if delta>0 and (delta>12*T or rand()>=math.exp(-delta/T)):continue
   f+=d;loads[a]-=z;loads[b]+=z;s[i]=b
   vi=vv[i]
   if j>=0:
    s[j]=a;vj=vv[j]
    for k,y in upd[a][b]:h[k]+=vi[y]-vj[y]
   else:
    for k,y in upd[a][b]:h[k]+=vi[y]
   if f<best and max(loads)<=C:
    best=f;bests=s[:]
  if bests:json.dump(bests,open('timetable.json','w'))
for q in range(3):
 if q==0 and not bests:
  s=sum([random.sample(range(K),14) for _ in range(12)],[])+random.sample(range(K),12);t=240
 else:s=bests[:];t=random.choice([14,20,26])
 run(s,t,0.8,17.5)
 print(best,flush=True)
