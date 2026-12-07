import json, itertools, random, time, sys, math
from pathlib import Path
from collections import Counter
start=time.monotonic()
limit=float(sys.argv[1])
seed=int(sys.argv[2]); r=random.Random(seed)
x=json.load(open('instance.json')); n=180; K=15; cap=x['capacity']; size=x['size']; large=x['large']
edges=Counter(p for s in x['students'] for p in itertools.combinations(sorted(s),2))
def pen(a,b):
    a,b=sorted((a,b))
    if a==b:return 100
    if a//3==b//3:return 5 if b-a==1 else 2
    return int(b-a==1 and a%3==2)
P=[[pen(a,b) for b in range(K)] for a in range(K)]
shift=[16*s for s in range(K)]; mask=65535
packed=[sum(p<<sh for p,sh in zip(row,shift)) for row in P]
adj=[[] for _ in range(n)]
W=[[0]*n for i in range(n)]
for (i,j),w in edges.items():
    adj[i].append((j,w));adj[j].append((i,w));W[i][j]=W[j][i]=w
bias=[[25*int(l and a>=6) for a in range(K)] for l in large]
def score(y):
    return sum(w*P[y[i]][y[j]] for (i,j),w in edges.items())+sum(bias[i][a] for i,a in enumerate(y))
def init():
    while True:
        y=[a for i in range(0,n,14) for a in r.sample(range(K),min(14,n-i))]
        load=[0]*K
        for i,a in enumerate(y):load[a]+=size[i]
        for _ in range(400):
            src=max(range(K),key=load.__getitem__)
            if load[src]<=cap:return y
            i=r.choice([i for i,a in enumerate(y) if a==src]); a=r.randrange(K)
            if load[a]+size[i]<=cap:
                load[src]-=size[i];load[a]+=size[i];y[i]=a
file=Path('timetable.json')
best=score(json.loads(file.read_text())) if file.exists() else 10**9
def save():
    global best
    best=cost
    assert score(y)==cost and max(load)<=cap
    file.write_text(json.dumps(y)+'\n')
    print(round(time.monotonic()-start,1),best,flush=True)
rand=r.random; ri=r.randrange
roundno=0
while time.monotonic()-start<limit:
    roundno+=1
    if file.exists() and (seed!=1 or roundno%4!=1):
        y=json.loads(file.read_text())
    else:y=init()
    load=[0]*K
    group=[[set() for _ in range(K)] for i in range(13)]
    for i,a in enumerate(y):load[a]+=size[i];group[i//14][a].add(i)
    C=[sum(v<<h for v,h in zip(row,shift)) for row in bias]
    for i,a in enumerate(y):
        p=packed[a]
        for j,w in adj[i]:C[j]+=w*p
    cost=score(y)
    if cost<best:save()
    steps=220000 if roundno>1 or seed!=1 else 320000
    t0=(22 if roundno==1 and seed==1 else [3.0,5.5,8.0,12.0,16.0, 2.0][(roundno+seed)%6])
    for step in range(steps):
        if step%2048==0:
            if time.monotonic()-start>=limit:break
            T=t0*(0.24/t0)**(step/steps)
            accept=[math.exp(-d/T) for d in range(501)]
        i=ri(n); a=y[i]; q=rand(); b=ri(K)
        if a==b:continue
        si=size[i]; ci=C[i]; sa=shift[a];sb=shift[b]
        di=((ci>>sb)&mask)-((ci>>sa)&mask)
        if q<.25:
            if load[b]+si>cap:continue
            d=di; moves=((i,a,b),)
        elif q<.83:
            if q<.65 and group[i//14][b]:
                j=next(iter(group[i//14][b]))
            else:
                j=ri(n)
                if y[j]!=b:continue
            diff=si-size[j]
            if load[b]+diff>cap or load[a]-diff>cap:continue
            cj=C[j]
            d=di+((cj>>sa)&mask)-((cj>>sb)&mask)+(P[a][b]-100)*2*W[i][j]
            moves=((i,a,b),(j,b,a))
        else:
            c=ri(K)
            if c==a or c==b:continue
            g=group[i//14]
            if q<.96 and g[b] and g[c]:
                j=next(iter(g[b])); k=next(iter(g[c]))
            else:
                j=ri(n); k=ri(n)
                if y[j]!=b or y[k]!=c:continue
            sj=size[j]; sk=size[k]
            if load[a]+sk-si>cap or load[b]+si-sj>cap or load[c]+sj-sk>cap:continue
            sc=shift[c]; cj=C[j];ck=C[k]
            d=di+((cj>>sc)&mask)-((cj>>sb)&mask)+((ck>>sa)&mask)-((ck>>sc)&mask)
            ab=P[a][b];bc=P[b][c];ca=P[c][a]
            d+=(ab+bc-ca-100)*W[i][j]+(bc+ca-ab-100)*W[j][k]+(ca+ab-bc-100)*W[k][i]
            moves=((i,a,b),(j,b,c),(k,c,a))
        if d>0 and (d>500 or rand()>=accept[d]):continue
        for i,a,b in moves:
            y[i]=b; z=size[i];load[a]-=z;load[b]+=z
            g=group[i//14];g[a].remove(i);g[b].add(i)
            p=packed[b]-packed[a]
            for j,w in adj[i]:C[j]+=w*p
        cost+=d
        if cost<best:save()
