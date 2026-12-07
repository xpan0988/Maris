exec(open('solve.py').read().split('for q in range(4):')[0])
from itertools import permutations
s=bests[:]
groups=[list(range(g,min(g+14,n))) for g in range(0,n,14)]
def shuffleBlocks(perm,temp):
 global best,bests
 keys=list(perm);h={k:[sum(wi[j]*p[k][a] for j,a in enumerate(s) if wi[j]) + pe[k] for wi,pe in zip(w,pen)] for k in keys}
 blocks=[[e for e in gr if s[e] in perm] for gr in groups]
 blocks=[b for b in blocks if b]
 def cross(i,j):
  a=s[i];b=s[j];aa=perm[a];bb=perm[b]
  return w[i][j]*(p[aa][bb]+p[a][b]-p[aa][b]-p[a][bb])
 loads=[sum(size[i] for i in range(n) if s[i]==k) for k in keys]
 ch=[];lin=[];couple=[]
 for t,gr in enumerate(blocks):
  c=[0]*len(keys);d=0
  for i in gr:
   a=s[i];b=perm[a]
   c[keys.index(a)]-=size[i];c[keys.index(b)]+=size[i]
   d+=h[b][i]-h[a][i]
  ch.append(c)
  lin.append(d+sum(cross(i,j) for i,j in combinations(gr,2)))
  couple.append([sum(cross(i,j) for i in gr for j in other) for other in blocks[:t]])
 # enumerate subsets incrementally by extending lower-bit masks with this group
 vals=[0];ll=[[l] for l in loads];winner=0;value=0
 for t,base in enumerate(lin):
  inc=[base]
  for v0 in couple[t]:inc+=[u+v0 for u in inc]
  vv0=list(map(int.__add__,vals,inc))
  old=len(vals); vals+=vv0
  for k,ar in enumerate(ll):
   step=ch[t][k];ar += [x+step for x in ar]
  for idx,delta in enumerate(vv0,old):
   if delta<value and all(ar[idx]<=C for ar in ll):value=delta;winner=idx
 if winner:
  for t,gr in enumerate(blocks):
   if winner>>t&1:
    for i in gr:s[i]=perm[s[i]]
  new=score(s)
  if new<best:best=new;bests=s[:];json.dump(s,open('timetable.json','w'))
pairs=list(combinations(range(K),2))
options=[{a:b,b:a} for a,b in pairs]
for x,y in combinations(range(5),2):
 for flip in range(2):
  m={}
  for z in range(3):
   a=x*3+z;b=y*3+(2-z if flip else z);m[a]=b;m[b]=a
  options.append(m)
for d in range(5):
 for off in (1,2):options.append({3*d+k:3*d+(k+off)%3 for k in range(3)})
while time.monotonic()-start<53:
 random.shuffle(options);old=best
 for perm in options:
  if time.monotonic()-start>=53:break
  shuffleBlocks(perm,0)
 if best==old:break
print(best,flush=True)
