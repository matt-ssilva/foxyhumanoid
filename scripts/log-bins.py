#!/usr/bin/env python3
"""Runs compared at equal load: the frame-rate windows of each log binned by list calls a frame.

    python3 scripts/log-bins.py LOG [LOG...]

For each log (ANSI colours removed first, e.g. sed 's/\\x1b\\[[0-9;]*m//g'), the scene
windows (>= 7,000 draws a frame) are put in bins of 40-55k, 55-65k, 65-75k and
75-90k list calls a frame; per bin: ms a frame and fps, translation microseconds
per call, the submitting thread's busy ms, the title's wait at presents and the
card's idle ms (nothing of ours queued). Compare builds bin by bin, never whole
runs: the load changes from run to run.
"""
import sys,re
def rows_of(f):
    rows=[];cur={}
    for line in open(f,errors='replace'):
        line=re.sub(r'\x1b\[[0-9;]*m','',line)
        m=re.search(r'host: ([\d.]+) fps, ([\d.]+) ms/frame .*?, (\d+) draws/frame',line)
        if m:
            if cur: rows.append(cur)
            cur={'fps':float(m[1]),'ms':float(m[2]),'draws':int(m[3])}; continue
        m=re.search(r'list calls translated by threads.*?: ([\d.]+) in ([\d.]+) ms \(all threads\)',line)
        if m: cur['calls']=float(m[1]); cur['tr']=float(m[2]); continue
        m=re.search(r'that thread worked ([\d.]+) ms.*?([\d.]+) ms at presents',line)
        if m: cur['sub']=float(m[1]); cur['pres']=float(m[2]); continue
        m=re.search(r"card's clock per frame: nothing of ours queued ([\d.]+) ms",line)
        if m: cur['idle']=float(m[1])
    return [r for r in rows if r.get('draws',0)>=7000 and 'tr' in r and 'sub' in r and r['fps']>3]
bins=[(40000,55000),(55000,65000),(65000,75000),(75000,90000)]
for f in sys.argv[1:]:
    rs=rows_of(f); out=[]
    for lo,hi in bins:
        b=[r for r in rs if lo<=r['calls']<hi]
        if b:
            n=len(b); g=lambda k: sum(r.get(k,0) for r in b)/n
            out.append(f"[{lo//1000}-{hi//1000}k n={n}: {g('ms'):.0f}ms {1000/g('ms'):.1f}fps tr/call {1000*g('tr')/g('calls'):.2f}us sub {g('sub'):.0f} pres {g('pres'):.0f} idle {g('idle'):.0f}]")
    print(f, ' '.join(out) or 'no scene windows')
