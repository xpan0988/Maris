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
def reorder(y):
    day_large=[0]*5
    weights=[[0]*15 for _ in range(15)]
    for i,a in enumerate(y):
        day_large[a//3]+=25*large[i]
    for (i,j),w in edges.items():
        a,b=y[i],y[j]
        weights[a][b]+=w
        weights[b][a]+=w
    choice=None
    value=10**9
    for order in itertools.permutations(range(5)):
        days=[3*d for d in order]
        x0,x1=0,0
        back=[]
        for a,b in zip(days,days[1:]):
            z00=x0+weights[a+2][b]; z10=x1+weights[a][b]
            z01=x0+weights[a+2][b+2]; z11=x1+weights[a][b+2]
            back.append((int(z10<z00),int(z11<z01)))
            x0,x1=min(z00,z10),min(z01,z11)
        v=min(x0,x1)+sum(day_large[d] for d in order[2:])
        if v<value:
            value=v
            f=[int(x1<x0)]
            for pair in reversed(back):f.append(pair[f[-1]])
            choice=(order,f[::-1])
    order,flip=choice
    mapping=[0]*15
    for j,i in enumerate(order):
        for k in range(3):mapping[3*i+k]=3*j+(2-k if flip[j] else k)
    return [mapping[a] for a in y]
def optimize_subset(ids, targets, y, load, C, distinct=True):
    original=[y[i] for i in ids]
    spare=[cap-z for z in load]
    for i,a in zip(ids,original):spare[a]+=size[i]
    options=[]
    for i in ids:
        internal=[(y[j],W[i][j]) for j in ids if W[i][j]]
        row=[]
        for k,a in enumerate(targets):
            if size[i]<=spare[a]:
                v=((C[i]>>shift[a])&mask)-sum(w*P[a][b] for b,w in internal)
                row.append((v,k,a))
        options.append(sorted(row))
    order=sorted(range(len(ids)),key=lambda k:(len(options[k]),-sum(W[ids[k]][j] for j in ids)))
    ids=[ids[k] for k in order]
    options=[options[k] for k in order]
    original=[original[k] for k in order]
    base=sum(next(v for v,k,a in row if a==b) for row,b in zip(options,original))
    L=len(ids)
    wt=[[W[i][j] for j in ids[:k]] for k,i in enumerate(ids)]
    base+=sum(w*P[original[k]][original[j]] for k,row in enumerate(wt) for j,w in enumerate(row))
    bound=[0]*(L+1)
    for i in range(L-1,-1,-1):bound[i]=bound[i+1]+options[i][0][0]
    best_value=base
    result=None
    assigned=[0]*L
    links=[[(j,w) for j,w in enumerate(row) if w] for row in wt]
    def visit(k,used,value):
        nonlocal best_value,result
        if k==L:
            best_value=value
            result=assigned[:]
            return
        for v,j,a in options[k]:
            nv=value+v
            if nv+bound[k+1]>=best_value:break
            bit=1<<j
            if distinct:
                if used&bit:continue
            elif spare[a]<size[ids[k]]:continue
            pa=P[a]
            for h,w in links[k]:nv+=w*pa[assigned[h]]
            if nv+bound[k+1]<best_value:
                assigned[k]=a
                if not distinct:spare[a]-=size[ids[k]]
                visit(k+1,used|bit,nv)
                if not distinct:spare[a]+=size[ids[k]]
    visit(0,0,0)
    if result is None:return (),0
    return [(i,a,b) for i,a,b in zip(ids,original,result) if a!=b],best_value-base
file=Path('timetable.json')
best=score(json.loads(file.read_text())) if file.exists() else 10**9
def save():
    global best
    best=cost
    assert score(y)==cost and max(load)<=cap
    file.write_text(json.dumps(y)+'\n')
    if best%10==0:print(round(time.monotonic()-start,1),best,flush=True)
rand=r.random; ri=r.randrange
roundno=0
while time.monotonic()-start<limit:
    roundno+=1
    if file.exists() and (seed!=1 or roundno%4!=1):
        y=json.loads(file.read_text())
    else:y=init()
    y=reorder(y)
    load=[0]*K
    group=[[set() for _ in range(K)] for i in range(13)]
    for i,a in enumerate(y):load[a]+=size[i];group[i//14][a].add(i)
    over=sum(max(0,z-cap) for z in load)
    C=[sum(v<<h for v,h in zip(row,shift)) for row in bias]
    for i,a in enumerate(y):
        p=packed[a]
        for j,w in adj[i]:C[j]+=w*p
    cost=score(y)
    if not over and cost<best:save()
    steps=115000
    t0=(22 if roundno==1 and seed==1 else [2.5,4.5,7.0,10.0,14.0, 3.5][(roundno+seed)%6])
    for step in range(steps):
        if step%512==0:
            if time.monotonic()-start>=limit:break
            T=t0*(0.24/t0)**(step/steps)
            accept=[math.exp(-d/T) for d in range(501)]
            coef=1 if step<steps*.56 else 2 if step<steps*.76 else 4 if step<steps*.90 else 12
        i=ri(n); a=y[i]; q=rand(); b=ri(K)
        if a==b:continue
        si=size[i]; ci=C[i]; sa=shift[a];sb=shift[b]
        di=((ci>>sb)&mask)-((ci>>sa)&mask)
        if step%89==0 and not over:
            if rand()<.68:
                g=group[i//14]
                occupied=[next(iter(v)) for v in g if v]
                if len(occupied)<6:continue
                ids=r.sample(occupied, min(len(occupied),r.choice((5,6,7))))
                targets=[y[j] for j in ids]
                free=[a for a in range(K) if not g[a]]
                if free:targets.append(r.choice(free))
                moves,d=optimize_subset(ids,targets,y,load,C)
            else:
                targets=r.sample(range(K),r.choice((2,2,3)))
                occupants=[j for j,t in enumerate(y) if t in targets]
                ids=r.sample(occupants,min(len(occupants),9 if len(targets)==2 else 7))
                moves,d=optimize_subset(ids,targets,y,load,C,False)
            if not moves:continue
            o=0
        elif q<.25:
            la=load[a]-si;lb=load[b]+si
            o=max(0,la-cap)+max(0,lb-cap)-max(0,load[a]-cap)-max(0,load[b]-cap)
            d=di; moves=((i,a,b),)
        elif q<.83:
            if q<.65 and group[i//14][b]:
                j=next(iter(group[i//14][b]))
            else:
                j=ri(n)
                if y[j]!=b:continue
            diff=si-size[j]
            la=load[a]-diff;lb=load[b]+diff
            o=max(0,la-cap)+max(0,lb-cap)-max(0,load[a]-cap)-max(0,load[b]-cap)
            cj=C[j]
            d=di+((cj>>sa)&mask)-((cj>>sb)&mask)+(P[a][b]-100)*2*W[i][j]
            moves=((i,a,b),(j,b,a))
        elif q<.985:
            c=ri(K)
            if c==a or c==b:continue
            g=group[i//14]
            if q<.96 and g[b] and g[c]:
                j=next(iter(g[b])); k=next(iter(g[c]))
            else:
                j=ri(n); k=ri(n)
                if y[j]!=b or y[k]!=c:continue
            sj=size[j]; sk=size[k]
            la=load[a]+sk-si;lb=load[b]+si-sj;lc=load[c]+sj-sk
            o=max(0,la-cap)+max(0,lb-cap)+max(0,lc-cap)-max(0,load[a]-cap)-max(0,load[b]-cap)-max(0,load[c]-cap)
            sc=shift[c]; cj=C[j];ck=C[k]
            d=di+((cj>>sc)&mask)-((cj>>sb)&mask)+((ck>>sa)&mask)-((ck>>sc)&mask)
            ab=P[a][b];bc=P[b][c];ca=P[c][a]
            d+=(ab+bc-ca-100)*W[i][j]+(bc+ca-ab-100)*W[j][k]+(ca+ab-bc-100)*W[k][i]
            moves=((i,a,b),(j,b,c),(k,c,a))
        else:
            ga=3*(a//3); gb=3*(b//3)
            if ga==gb:continue
            g=group[i//14]
            pa=r.sample(range(gb,gb+3),3) if rand()<.5 else range(gb,gb+3)
            pb=r.sample(range(ga,ga+3),3) if rand()<.5 else range(ga,ga+3)
            moves=[]
            changes={}
            d=0
            for source,target in itertools.chain(zip(range(ga,ga+3),pa),zip(range(gb,gb+3),pb)):
                for j in g[source]:
                    cj=C[j]
                    d+=((cj>>shift[target])&mask)-((cj>>shift[source])&mask)
                    for k,old,new in moves:
                        d+=W[j][k]*(P[target][new]+P[source][old]-P[target][old]-P[source][new])
                    moves.append((j,source,target))
                    changes[source]=changes.get(source,0)-size[j]
                    changes[target]=changes.get(target,0)+size[j]
            o=sum(max(0,load[t]+z-cap)-max(0,load[t]-cap) for t,z in changes.items())
        penalized=d+coef*o
        if penalized>0 and (penalized>500 or rand()>=accept[penalized]):continue
        over+=o
        for i,a,b in moves:
            y[i]=b; z=size[i];load[a]-=z;load[b]+=z
            g=group[i//14];g[a].remove(i);g[b].add(i)
            p=packed[b]-packed[a]
            for j,w in adj[i]:C[j]+=w*p
        cost+=d
        if not over and cost<best:save()
