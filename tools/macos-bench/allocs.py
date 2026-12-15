import sys,subprocess,collections,bisect,re
log,binp=sys.argv[1:3]; rows=[];imgs=[]
for l in open(log):
    if l[0]=='I': _,a,p=l.rstrip('\n').split(' ',2); imgs.append((int(a,16),p))
    else: t=l.split(); rows.append((int(t[0]),[int(x,16) for x in t[1:]]))
imgs.sort(); base=[a for a,_ in imgs]
def img(x): return imgs[bisect.bisect(base,x)-1]
app=[(a,p) for a,p in imgs if p.endswith(binp.split('/')[-1])][0]
need=sorted({x for _,s in rows for x in s if img(x)[0]==app[0]})
sym={}
for i in range(0,len(need),2000):
    c=need[i:i+2000]; o=subprocess.run(['atos','-o',binp,'-l',hex(app[0])]+[hex(x) for x in c],capture_output=True,text=True).stdout.splitlines(); sym.update(zip(c,o))
def nm(x):
    b=img(x)
    return re.sub(r' \(in [^)]*\)','',sym.get(x,'?')) if b[0]==app[0] else '['+b[1].split('/')[-1]+']'
skip=re.compile(r'^(alloc::|core::|std::|__rust|hashbrown|__rdl|<alloc|<core|<std|alloc_|realloc|\[lib)')
who=collections.Counter(); lib=collections.Counter()
for z,s in rows:
    names=[nm(x) for x in s]
    own=[n for n in names if n.startswith(('organza','<organza')) or 'taffy' in n]
    first=next((n for n in names if not skip.match(n)),'?')
    direct='system' if first.startswith('[') else 'rust'
    lib[direct]+=1; who[(direct,own[0] if own else first)]+=1
print(len(rows)/100,'allocations a frame',dict(lib))
for (d,k),c in who.most_common(28): print(f"{c/100:8.1f} {d} {k[:150]}")
