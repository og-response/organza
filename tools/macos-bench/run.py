import subprocess,os,sys,statistics as st,json,time
W=os.getcwd(); L=W+"/gpubench/libgputime.dylib"
S="Spinner ScrollSidebar ScrollPage ScrollTable RefreshTable ScrollList WorkspaceQuotes WorkspaceScroll WorkspaceHover".split()
B={"organza":[W+"/organza/target/release/organza-perf"],"fast":[W+"/target-fast/release/gpui_perf","--retention","on"],"gpui":[W+"/target-up/release/gpui_perf"]}
for k,v in (a.split("=",1) for a in os.environ.get("EXTRA","").split(";") if a): B[k]=[v]
names=sys.argv[1].split(","); scales=sys.argv[2].split(","); rounds=int(sys.argv[3]); out=sys.argv[4]
only=sys.argv[5].split(",") if len(sys.argv)>5 else S
os.makedirs(out,exist_ok=True)
def parse(p):
    frames={};jobs=[];size=None
    for l in open(p):
        t=l.split()
        if t[0]=="F": size=t[1]+"x"+t[2]
        elif t[4]!="0": frames[int(t[4])]=frames.get(int(t[4]),0.)+float(t[1]); jobs.append(float(t[2]))
        if t[0]=="B" and t[3]!="4": print("BAD STATUS",p,l)
    frames=[frames[k] for k in sorted(frames)]; n=len(frames); f=sorted(frames[n//4:n-1]); return f,jobs[n//4:],size,n
res={}
for r in range(rounds):
    for s in scales:
        for sc in only:
            for i in range(len(names)):
                n=names[(i+r)%len(names)]; log=f"{out}/{n}-{s}x-{sc}-{r}.log"
                e=dict(os.environ,GPUTIME_OUT=log,GPUTIME_SCALE=s,DYLD_INSERT_LIBRARIES=L)
                try: p=subprocess.run(B[n]+["--auto","--only",sc,"--frames","240"],env=e,capture_output=True,text=True,timeout=90)
                except subprocess.TimeoutExpired: print("TIMEOUT",n,s,sc); continue
                open(log+".txt","w").write(p.stdout+p.stderr)
                f,j,size,cnt=parse(log)
                if len(f)<20: print("FEW FRAMES",n,s,sc,cnt,p.returncode,p.stderr[-200:]); continue
                res.setdefault(f"{s}|{sc}|{n}",[]).append(dict(p50=st.median(f),mean=st.mean(f),job=st.median(j),size=size,frames=cnt))
                time.sleep(.3)
json.dump(res,open(out+"/res.json","w"))
for s in scales:
    print(f"\n== {s}x, GPU us/frame: median over {rounds} processes of p50 [min-max], mean; clock job us; frames")
    for sc in only:
        line=f"{sc:<16}"
        for n in names:
            v=res.get(f"{s}|{sc}|{n}")
            if not v: line+=" | none"; continue
            p=[x["p50"] for x in v]
            line+=f" | {n} {st.median(p):6.0f} [{min(p):.0f}-{max(p):.0f}] m{st.median([x['mean'] for x in v]):.0f} job{st.median([x['job'] for x in v]):.0f} n{v[0]['frames']} {v[0]['size']}"
        print(line)
