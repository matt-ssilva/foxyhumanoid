#!/usr/bin/env python3
"""Where a group of threads spends its time, from a VICTORY_PROFILE file.

    python3 scripts/profile-threads.py PROFILE EXE_OR_PDB GROUP [TOP]

GROUP: a thread id, a thread-name prefix (victory-list, victory-submit, ...),
or `title` (the title's own threads). EXE_OR_PDB: the build's .exe (llvm-symbolizer
reads the .pdb beside it). Prints the share of samples running and waiting, the
module on top of the stack, the hottest functions (self) and the layer's
functions inclusive (TOP lines, 50 by default). Needs llvm-symbolizer.
"""
import sys,subprocess,collections,re,json
prof,exe,group=sys.argv[1],sys.argv[2],sys.argv[3]
# The layer's module as the profile names it (victory.exe, foxyhumanoid-layer.exe, ...).
_mods=collections.Counter()
for _l in open(prof,errors='replace'):
    if _l.startswith('stack '):
        for _f in _l.split(' ',4)[4].split(';')[:3]:
            _m=_f.split('+')[0]
            if _m.endswith('.exe') and not _m.startswith('victory-image'): _mods[_m]+=1
MOD=_mods.most_common(1)[0][0] if _mods else 'victory.exe'
tids={}
for line in open(prof,errors='replace'):
    if line.startswith('thread '):
        p=line.rstrip('\n').split(' ',5)
        name=p[5] if len(p)>5 else ''
        ok = (p[1]==group) if group.isdigit() else (p[2].startswith('victory-image-b99f') if group=='title' else name.startswith(group))
        if ok: tids[p[1]]=(int(p[3]),int(p[4]))
stacks=[]
for line in open(prof,errors='replace'):
    if line.startswith('stack '):
        p=line.rstrip('\n').split(' ',4)
        if p[1] in tids: stacks.append((int(p[3]),[f for f in p[4].split(';') if f]))
addrs=sorted({f for n,fr in stacks for f in fr if f.startswith(MOD+'+')})
inp='\n'.join(hex(0x140000000+int(a.split('+')[1],16)) for a in addrs)
out=subprocess.run(['llvm-symbolizer','--obj='+exe,'--output-style=JSON','--functions=short'],input=inp,capture_output=True,text=True).stdout
names={}
for a,l in zip(addrs,out.strip().split('\n')):
    try: names[a]=[s['FunctionName'] for s in json.loads(l)['Symbol']]
    except Exception: names[a]=[a]
def expand(fr):
    r=[]
    for f in fr:
        if f in names: r+=names[f]
        else: r.append(re.sub(r'\+0x[0-9a-f]+$','',f))
    return r
W=re.compile(r'wait_on_address|Condvar::wait|futex::.*wait|Parker::park|park_timeout|::sleep|WaitForSingleObject|WaitForMultiple|SleepConditionVariable|WaitOnAddress|RtlSleep|NtWaitFor|NtDelayExecution|recv_timeout|Receiver::recv|channel::.*recv|timeline::hooks::wrappers')
cpu=sum(c for c,s in tids.values())
tot=sum(n for n,_ in stacks)
run=[];waits=collections.Counter()
for n,fr in stacks:
    e=expand(fr)
    top=fr[0].split('+')[0] if fr else '?'
    if top in('ntdll.dll','KERNELBASE.dll','win32u.dll'):
        head=e[:10]
        w=[x for x in head if W.search(x)]
        mods=[f.split('+')[0] for f in fr[:4]]
        if w: waits[w[0][:80]]+=n; continue
        if len(mods)>2 and mods[1]=='KERNELBASE.dll' and mods[2].startswith('victory-image'): waits['title wait (KERNELBASE)']+=n; continue
        if all(m in('ntdll.dll','KERNELBASE.dll') for m in mods) and fr[0] in('ntdll.dll+0x9d624','ntdll.dll+0x9dc24','ntdll.dll+0xa0fd4'): waits['ntdll wait stub']+=n; continue
    run.append((n,e,fr))
rt=sum(n for n,_,_ in run)
print(f"{group}: threads {len(tids)} cpu {cpu/1000:.0f} s; samples {tot}, running {rt} ({100*rt/max(tot,1):.0f}%)")
print("waits:",', '.join(f"{k} {100*v/tot:.0f}%" for k,v in waits.most_common(5)))
topmod=collections.Counter()
for n,e,fr in run: topmod[fr[0].split('+')[0] if fr else '?']+=n
print("--- running, by module on top")
for k,v in topmod.most_common(8): print(f"{100*v/rt:5.1f}% {k}")
inc=collections.Counter(); self_=collections.Counter()
for n,e,fr in run:
    self_[e[0][:110]]+=n
    for x in set(e):
        if re.search(r'victory',x): inc[x[:120]]+=n
print("--- self (running)")
for k,v in self_.most_common(25): print(f"{100*v/rt:5.1f}% {k}")
print("--- inclusive victory (running)")
for k,v in inc.most_common(int(sys.argv[4]) if len(sys.argv)>4 else 50): print(f"{100*v/rt:5.1f}% {k}")
