#!/usr/bin/env python3
"""Sums the new copy cache's census lines (VICTORY_CACHE2) of a log over the world phase.
   cache2-census.py LOG"""
import re, sys, collections
txt = open(sys.argv[1], encoding='utf-8', errors='replace').read()
txt = re.sub(r'\x1b\[[0-9;]*m', '', txt)
lines = txt.split('\n')
world = next((i for i, l in enumerate(lines) if 'the world began' in l), 0)
cls = collections.OrderedDict(); frames = 0
own = {'landed': collections.Counter(), 'read': collections.Counter()}
names = {}
reads = None
sampled = collections.Counter(); readby = collections.Counter()
last_frames = 0
for l in lines[world:]:
    m = re.search(r'census per frame over (\d+) frames \((\d+) allocations known\): (.*)', l)
    if m:
        n = int(m.group(1)); frames += n; last_frames = n
        for part in m.group(3).split('; '):
            k, v = part.split(': ', 1)
            nums = [float(x) for x in re.findall(r'[\d.]+', v)]
            c = cls.setdefault(k, [0.0] * 6)
            for j, x in enumerate(nums[:6]):
                c[j] += x if j == 5 else x * n
        continue
    m = re.search(r'census, (landed in blocks the title never touched|read by refreshes in blocks the title writes), most by allocation: (.*)', l)
    if m and last_frames:
        key = 'landed' if m.group(1).startswith('landed') else 'read'
        for e in m.group(2).split('; '):
            mm = re.match(r'(0x[0-9a-f]+|no allocation known)(?: \((.*?)\))? ([\d.]+) MB in (\d+) blocks', e)
            if mm:
                own[key][mm.group(1)] += float(mm.group(3)) * last_frames
                if mm.group(2): names[mm.group(1)] = mm.group(2)
    m = re.search(r'census of reads, by allocation \(blocks sampled, of them read by the title\): (.*)', l)
    if m:
        for e in m.group(1).split('; '):
            mm = re.match(r'(0x[0-9a-f]+|no allocation known)(?: \((.*?)\))? sampled (\d+), read (\d+)', e)
            if mm:
                key = re.search(r'site (title\+0x[0-9a-f]+|\?)', mm.group(2) or '')
                key = key.group(1) if key else mm.group(1)
                sampled[key] += int(mm.group(3)); readby[key] += int(mm.group(4))
                names[key] = mm.group(2) or ''
        continue
    m = re.search(r'census of reads \(.*?: (\d+) blocks shaders .*? (\d+) read by the title .*? (\d+) (?:by us|touches of ours).*?, (\d+) written, (\d+) given back untouched(?:, (\d+) given back touched by us alone)?', l)
    if m: reads = m.groups()
print(f'world frames counted: {frames}')
print(f"{'class':32} {'blocks/win':>10} {'title MB/f':>10} {'landed':>8} {'stream':>8} {'refresh rd':>10} {'reads':>6}")
for k, c in cls.items():
    print(f"{k:32} {c[0]/frames:10.0f} {c[1]/frames:10.2f} {c[2]/frames:8.2f} {c[3]/frames:8.2f} {c[4]/frames:10.2f} {c[5]:6.0f}")
tot = [sum(c[j] for c in cls.values())/frames for j in range(6)]
print(f"{'total':32} {tot[0]:10.0f} {tot[1]:10.2f} {tot[2]:8.2f} {tot[3]:8.2f} {tot[4]:10.2f}")
for key, label in (('landed', 'landed in blocks the title never touched (GPU only), MB/frame'), ('read', 'read by refreshes in blocks the title writes, MB/frame')):
    print(f'\n{label}:')
    for a, v in own[key].most_common(8):
        print(f'  {v/frames:7.2f}  {a} {names.get(a, "")}')
if reads: print('\nreads census (since start): made unreadable %s, title reads %s, our touches %s, written %s, given back untouched %s, touched by us alone %s' % reads)
if sampled:
    print('\nreads by allocation site (windows summed): sampled, read by the title')
    for k, v in sampled.most_common(10):
        print(f'  {v:6d} {readby[k]:6d}  {k}  {names.get(k, "")}')
