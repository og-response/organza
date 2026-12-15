# GPU time of each frame divided by the fixed job's time just before it, times 1200 us
# (the job's time at the highest clock seen): the frame's cost at one clock.
import sys,glob,re,statistics as st
d=sys.argv[1]; names=sys.argv[2].split(",")
S="Spinner ScrollSidebar ScrollPage ScrollTable RefreshTable ScrollList WorkspaceQuotes WorkspaceScroll WorkspaceHover".split()
def one(p):
    fr=[]
    for l in open(p):
        t=l.split()
        if t[0]=="F": fr.append([0.,0.])
        elif fr: fr[-1][0]+=float(t[1])/float(t[2])*1200; fr[-1][1]+=float(t[1])
    n=len(fr); f=[x[0] for x in fr[n//4:n-1] if x[0]>0]
    return st.median(f)
for s in ("2","1"):
    if not glob.glob(f"{d}/*-{s}x-*.log"): continue
    print(f"== {s}x  us at one clock: median of processes [min-max]"+"".join(f" | {n}/{names[0]}" for n in names[1:]))
    for sc in S:
        m={}
        line=f"{sc:<16}"
        for n in names:
            v=[one(p) for p in glob.glob(f"{d}/{n}-{s}x-{sc}-*.log")]
            if not v: continue
            m[n]=st.median(v); line+=f" | {n} {m[n]:5.0f} [{min(v):.0f}-{max(v):.0f}]"
        line+="".join(f" | {m[n]/m[names[0]]:.2f}" for n in names[1:] if n in m)
        print(line)
