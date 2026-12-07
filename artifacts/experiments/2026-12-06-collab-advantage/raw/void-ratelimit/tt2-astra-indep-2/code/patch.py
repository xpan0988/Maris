s=open('solve.py').read().replace('j=rr(n);b=x[j]','j=(rr(i//14*14,min(n,i//14*14+14)) if rand()<0.91 else rr(n));b=x[j]')
p=s.index('   i=rr(n)')
s=s[:p]+'''   if rand()<0.045:
    g=rr(13);idx=range(14*g,min(n,14*g+14))
    mode=rr(10)
    if mode<5:
     a,b=random.sample(range(5),2); rev=rr(2)
     m=[3*(b if t//3==a else a)+(2-t%3 if rev else t%3) if t//3 in (a,b) else t for t in range(15)]
    elif mode<7:
     a=rr(5)*3;b=a+2;m=list(range(15));m[a],m[b]=b,a
    else:
     m=list(range(15));a,b,h=random.sample(range(15),3);m[a],m[b],m[h]=b,h,a
    if rand()<0.05:idx=range(n)
    moves=[(i,x[i],m[x[i]]) for i in idx if x[i]!=m[x[i]]]
    if not moves:continue
    nl=load[:]
    for i,a,b in moves:nl[a]-=sz[i];nl[b]+=sz[i]
    if max(nl)>cap:continue
    d=0
    for i,a,b in moves:
     p=shift[i];d+=((H[b]>>p)&65535)-((H[a]>>p)&65535);move(i,a,b)
    if d>0 and (d>12*temp or rand()>math.exp(-d/temp)):
     for i,a,b in moves:move(i,b,a)
    else:
     c+=d
     if c<best:best=c;bx=x[:]
    continue
'''+s[p:]
open('solve2.py','w').write(s)
