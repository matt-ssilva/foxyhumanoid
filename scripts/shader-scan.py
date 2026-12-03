#!/usr/bin/env python3
"""Idea E, phase 0: do the title's shader containers carry the original DXIL?

    python3 scripts/shader-scan.py DIR [CSV]

DIR holds the containers `VICTORY_SHADER_SAVE=<dir>` wrote, one
`<hash>.<stage>.cdxil` per shader the run used (the `.dxil` beside each is our
translation and is not read). Prints, per stage and in all: how many carry
LLVM bitcode in the `DXIL` part, its size, the XDAT blob kinds, and the parts
(RTS0 root signature, ILDB/ILDN debug, PSV0, ...). A stripped container keeps a
stub module: the size spread tells a stub from a whole program. CSV, if given:
one row per shader. Reads only the files; the containers stay where they are
(they are the title's; nothing of them goes in the repository).
"""
import collections, os, struct, sys

BITCODE = b'BC\xc0\xde'


def parts(data):
    if len(data) < 0x20 or data[:4] != b'DXBC':
        return None
    total, count = struct.unpack_from('<II', data, 0x18)
    data = data[:total]
    out = []
    for i in range(min(count, 256)):
        off = struct.unpack_from('<I', data, 0x20 + 4 * i)[0]
        fourcc = data[off:off + 4]
        size = struct.unpack_from('<I', data, off + 4)[0]
        out.append((fourcc.decode('latin1'), data[off + 8:off + 8 + size]))
    return out


def program(part):
    """(bitcode, prefix, trailer) of a program header + bitcode, or None."""
    if len(part) < 24 or part[8:12] != b'DXIL':
        return None
    size = struct.unpack_from('<I', part, 4)[0] * 4
    part = part[:size] if 24 <= size <= len(part) else part
    off, length = struct.unpack_from('<II', part, 16)
    start = 8 + off
    bitcode = part[start:start + length]
    return bitcode, part[24:start], part[start + length:]


def xdat(part):
    """[(kind, offset, size)] of the XDAT index after the program header."""
    if part[0x18:0x1c] != b'XDAT':
        return []
    count = struct.unpack_from('<I', part, 0x1c)[0]
    out = []
    for i in range(min(count, 64)):
        at = 0x18 + 12 + 12 * i
        if at + 12 > len(part):
            break
        out.append(struct.unpack_from('<III', part, at))
    return out


def scan(path):
    data = open(path, 'rb').read()
    name = os.path.basename(path)
    bits = name.split('.')
    row = {'shader': bits[0], 'stage': bits[1] if len(bits) > 2 else '?', 'bytes': len(data)}
    ps = parts(data)
    if ps is None:
        row['error'] = 'not DXBC'
        return row
    row['parts'] = ' '.join(f'{f}:{len(b)}' for f, b in ps)
    dxil = next((b for f, b in ps if f == 'DXIL'), None)
    row['rts0'] = any(f == 'RTS0' for f, _ in ps)
    row['debug'] = any(f in ('ILDB', 'ILDN') for f, _ in ps)
    if dxil is None:
        row['error'] = 'no DXIL part'
        return row
    p = program(dxil)
    row['main_bitcode'] = len(p[0]) if p and p[0][:4] == BITCODE else 0
    # The console compiler's mark for a program whose bitcode was stripped
    # (`__XBOX_FULL_PRECOMPILE_PROMISE`): four bytes "NOBC" in its place.
    row['stripped'] = bool(p) and p[0] == b'NOBC'
    kinds = xdat(dxil)
    row['xdat'] = ' '.join(f'{k:#x}:{s}' for k, _, s in kinds)
    inner = 0
    for kind, off, size in kinds:
        blob = dxil[off:off + size]
        if kind == 0x07:
            q = program(blob)
            if q and q[0][:4] == BITCODE:
                inner = max(inner, len(q[0]))
            elif BITCODE in blob:
                inner = max(inner, size - blob.index(BITCODE))
    row['inner_bitcode'] = inner
    best = max(row['main_bitcode'], inner)
    row['bitcode'] = best
    # Names may be packed 6 bits a character in the bitstream: a miss here
    # proves nothing, a hit is certain.
    row['xbox_names'] = any(n in dxil for n in (b'xb_', b'xbox', b'Xbox'))
    row['dx_op_names'] = b'dx.op' in dxil
    return row


def main():
    folder = sys.argv[1]
    rows = [scan(os.path.join(folder, n)) for n in sorted(os.listdir(folder)) if n.endswith('.cdxil')]
    if not rows:
        sys.exit('no .cdxil files in ' + folder)
    by_stage = collections.defaultdict(list)
    for r in rows:
        by_stage[r['stage']].append(r)
    print(f'{len(rows)} shaders')
    for stage, rs in sorted(by_stage.items()) + [('all', rows)]:
        sizes = sorted(r.get('bitcode', 0) for r in rs)
        n = len(sizes)
        q = lambda f: sizes[min(n - 1, int(f * n))]
        print(f'{stage:>10}: {n:6d}; bitcode size min {sizes[0]} p10 {q(.1)} median {q(.5)} p90 {q(.9)} max {sizes[-1]}; '
              f'stripped (NOBC) {sum(r.get("stripped", False) for r in rs)}, RTS0 {sum(r.get("rts0", False) for r in rs)}, debug {sum(r.get("debug", False) for r in rs)}, '
              f'Xbox names {sum(r.get("xbox_names", False) for r in rs)}, dx.op names {sum(r.get("dx_op_names", False) for r in rs)}, '
              f'errors {sum("error" in r for r in rs)}')
    hist = collections.Counter()
    for r in rows:
        b = r.get('bitcode', 0)
        hist[0 if b == 0 else 1 << max(0, b.bit_length() - 1)] += 1
    print('bitcode size, by power of two:', ', '.join(f'{k}: {v}' for k, v in sorted(hist.items())))
    kinds = collections.Counter(k.split(':')[0] for r in rows for k in r.get('xdat', '').split())
    print('XDAT kinds:', ', '.join(f'{k} x{v}' for k, v in sorted(kinds.items())))
    parts_seen = collections.Counter(p.split(':')[0] for r in rows for p in r.get('parts', '').split())
    print('parts:', ', '.join(f'{k} x{v}' for k, v in sorted(parts_seen.items())))
    if len(sys.argv) > 2:
        keys = ['shader', 'stage', 'bytes', 'stripped', 'bitcode', 'main_bitcode', 'inner_bitcode', 'rts0', 'debug',
                'xbox_names', 'dx_op_names', 'xdat', 'parts', 'error']
        with open(sys.argv[2], 'w') as f:
            f.write(','.join(keys) + '\n')
            for r in rows:
                f.write(','.join(str(r.get(k, '')).replace(',', ';') for k in keys) + '\n')


if __name__ == '__main__':
    main()
