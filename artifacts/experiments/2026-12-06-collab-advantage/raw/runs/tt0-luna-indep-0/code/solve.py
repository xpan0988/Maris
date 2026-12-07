import json, random, time, math

I=json.load(open('instance.json')); n=I['exams']; K=I['slots']; cap=I['capacity']; sz=I['size']; large=I['large']
w=[[0]*n for _ in range(n)]
for st in I['students']:
    for ai in range(len(st)):
        for bi in range(ai):
            a,b=st[ai],st[bi]; w[a][b]+=1; w[b][a]+=1
def pc(a,b):
    if a==b:return 100
    da,db=a//3,b//3; pa,pb=a%3,b%3
    if da==db:return 5 if abs(pa-pb)==1 else 2
    if db==da+1 and pa==2 and pb==0:return 1
    if da==db+1 and pb==2 and pa==0:return 1
    return 0
def score(x):
    z=0
    for i in range(n):
        for j in range(i): z+=w[i][j]*pc(x[i],x[j])
    z+=25*sum(large[i] and x[i]//3>=2 for i in range(n))
    return z
def delta(i,old,new,x):
    d=25*large[i]*((new//3>=2)-(old//3>=2))
    for j in range(n):
        if w[i][j]: d+=w[i][j]*(pc(new,x[j])-pc(old,x[j]))
    return d
def build(rng):
    x=[-1]*n; load=[0]*K
    order=sorted(range(n),key=lambda i:(-sum(w[i]),-sz[i]))
    for i in order:
        opts=[s for s in range(K) if load[s]+sz[i]<=cap]
        vals=[]
        for s in opts:
            # mild randomization among near-best placements
            vals.append((sum(w[i][j]*pc(s,x[j]) for j in range(n) if x[j]>=0)+25*large[i]*(s//3>=2),s))
        vals.sort(); s=vals[min(len(vals)-1,int(rng.random()*min(5,len(vals))))][1]
        x[i]=s; load[s]+=sz[i]
    return x,load
best=None; bestz=10**18; start=time.time(); rng=random.Random(91731)
while time.time()-start<56:
    x,load=build(rng); z=score(x); temp=18.0
    for it in range(180000):
        i=rng.randrange(n); old=x[i]
        if rng.random()<.08:
            j=rng.randrange(n)
            if i==j: continue
            a,b=x[i],x[j]
            if a==b or load[a]-sz[i]+sz[j]>cap or load[b]-sz[j]+sz[i]>cap: continue
            # exact swap delta
            dz=0
            for q in (i,j):
                for k in range(n):
                    if k not in (i,j) and w[q][k]: dz+=w[q][k]*(pc((b if q==i else a),x[k])-pc(x[q],x[k]))
                dz+=25*large[q]*(((b if q==i else a)//3>=2)-(x[q]//3>=2))
            if dz<=0 or rng.random()<math.exp(-dz/max(temp,.05)):
                x[i],x[j]=b,a; load[a]+=sz[j]-sz[i]; load[b]+=sz[i]-sz[j]; z+=dz
        else:
            new=rng.randrange(K)
            if new==old or load[new]+sz[i]>cap: continue
            dz=delta(i,old,new,x)
            if dz<=0 or rng.random()<math.exp(-dz/max(temp,.05)):
                x[i]=new; load[old]-=sz[i]; load[new]+=sz[i]; z+=dz
        temp*=0.99996
        if z<bestz:
            bestz=z; best=x[:]
    print('best',bestz,'elapsed',round(time.time()-start,1),flush=True)
json.dump(best,open('timetable.json','w'))
print('FINAL',bestz)
