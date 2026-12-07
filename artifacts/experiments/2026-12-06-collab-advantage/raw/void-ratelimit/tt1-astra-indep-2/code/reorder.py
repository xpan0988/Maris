import itertools,json
d=json.load(open('instance.json'));x=json.load(open('timetable.json'))
assert len(x)==180 and all(type(a)==int and 0<=a<15 for a in x)
loads=[sum(z for z,a in zip(d['size'],x) if a==s) for s in range(15)]
assert max(loads)<=d['capacity']
w=[[0]*15 for _ in range(15)]
for st in d['students']:
 for i,j in itertools.combinations(st,2):
  a,b=x[i],x[j];w[a][b]+=1;w[b][a]+=1
large=[sum(l for l,a in zip(d['large'],x) if a//3==k) for k in range(5)]
best=10**8
for days in itertools.permutations(range(5)):
 lc=25*sum(large[k] for k in days[2:])
 for flips in itertools.product([0,2],repeat=5):
  c=lc+sum(w[days[k]*3+2-flips[k]][days[k+1]*3+flips[k+1]] for k in range(4))
  if c<best:
   best=c;mapping={3*day+s:3*k+(2-s if flips[k] else s) for k,day in enumerate(days) for s in range(3)}
x=[mapping[s] for s in x]
c=sum(25 for i,a in enumerate(x) if d['large'][i] and a>=6)
for st in d['students']:
 for a,b in itertools.combinations((x[i] for i in st),2):
  c+=100 if a==b else (5 if abs(a-b)==1 else 2) if a//3==b//3 else int(abs(a-b)==1)
print(c);json.dump(x,open('timetable.json','w'))
