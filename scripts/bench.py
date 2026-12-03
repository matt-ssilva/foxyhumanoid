#!/usr/bin/env python3
"""One line per run of the stand-still bench ('parado': A on the title screen, then the player
stands still; VICTORY_INPUT_PLAY with a long VICTORY_INPUT_PLAY_TAIL).

    python3 scripts/bench.py [--skip N] LOG [LOG...]

Takes the log's 5-second frame lines with >= 2,000 draws a frame (the scene), drops the first
N windows of the scene (default 2) and averages the rest in two bins of draws a frame (the
standing view swings between ~7 and ~13 thousand: 'low' 5-9.5k, 'high' 11-15k), and in all: ms a frame and fps (with the spread of ms between windows, the run's own
noise), draws and list calls a frame, translation microseconds per call and ms per frame (all
threads), the submitting thread's busy ms, the title's wait at presents, the card's idle ms and
busy share, and the processors the whole process kept busy (h5 on). Says whether the run ended by the playback (as it should), a GPU device removed or
an unhandled exception. ANSI colours are removed here.
"""
import re
import statistics
import sys


def rows_of(path):
    rows, cur, events = [], {}, []
    for line in open(path, errors="replace"):
        line = re.sub(r"\x1b\[[0-9;]*m", "", line)
        m = re.search(r"host: ([\d.]+) fps, ([\d.]+) ms/frame .*?, (\d+) draws/frame, dropped (\d+) without a host pipeline \((\d+) being made\)", line)
        if m:
            if cur:
                rows.append(cur)
            cur = {"fps": float(m[1]), "ms": float(m[2]), "draws": int(m[3]), "drop": int(m[4]), "making": int(m[5])}
            continue
        m = re.search(r"list calls translated by threads.*?: ([\d.]+) in ([\d.]+) ms \(all threads\)", line)
        if m:
            cur["calls"], cur["tr"] = float(m[1]), float(m[2])
            continue
        m = re.search(r"that thread worked ([\d.]+) ms.*?([\d.]+) ms at presents", line)
        if m:
            cur["sub"], cur["pres"] = float(m[1]), float(m[2])
            continue
        m = re.search(r"process: ([\d.]+) of \d+ logical processors busy", line)
        if m and cur:
            cur["cpu"] = float(m[1])
            continue
        m = re.search(r"card's clock per frame: nothing of ours queued ([\d.]+) ms \(the card about (\d+)% busy", line)
        if m:
            cur["idle"], cur["busy"] = float(m[1]), float(m[2])
            continue
        if "input playback ended" in line:
            events.append("playback ended")
        elif "device removed" in line and "ERROR" in line:
            events.append("DEVICE REMOVED")
        elif "unhandled exception" in line:
            events.append("UNHANDLED EXCEPTION")
    if cur:
        rows.append(cur)
    return rows, events


BINS = (("low", 5000, 9500), ("high", 11000, 15000))


def line_of(use):
    g = lambda k: sum(r.get(k, 0) for r in use) / len(use)
    ms = [r["ms"] for r in use]
    spread = statistics.pstdev(ms) if len(ms) > 1 else 0.0
    return (
        f"n={len(use)} {g('ms'):.1f} ms {1000 / g('ms'):.2f} fps (sd {spread:.1f}) draws {g('draws'):.0f} "
        f"calls {g('calls'):.0f} tr {1000 * g('tr') / max(g('calls'), 1):.2f} us/call {g('tr'):.0f} ms "
        f"sub {g('sub'):.0f} pres {g('pres'):.0f} idle {g('idle'):.0f} busy {g('busy'):.0f}% cpu {g('cpu'):.2f}"
    )


def main(argv):
    skip = 2
    if len(argv) > 1 and argv[0] == "--skip":
        skip, argv = int(argv[1]), argv[2:]
    for path in argv:
        rows, events = rows_of(path)
        scene = [r for r in rows if r.get("draws", 0) >= 2000 and "tr" in r and "sub" in r]
        use = scene[skip:]
        print(f"{path}: {len(use)} scene windows (of {len(scene)}); {', '.join(events) or 'no end event'}")
        for name, lo, hi in BINS:
            b = [r for r in use if lo <= r["draws"] < hi]
            print(f"  {name:4} {line_of(b) if b else 'none'}")
        if use:
            print(f"  all  {line_of(use)}")
        if len(use) >= 4:
            # The bins' mixes differ between runs (the view's phases fall on other
            # windows): a line through all windows, ms against draws, read at
            # fixed loads, compares runs at equal load.
            xs = [r["draws"] for r in use]
            ys = [r["ms"] for r in use]
            mx, my = sum(xs) / len(xs), sum(ys) / len(ys)
            sxx = sum((x - mx) ** 2 for x in xs)
            if sxx > 0:
                b = sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / sxx
                a = my - b * mx
                res = statistics.pstdev([y - (a + b * x) for x, y in zip(xs, ys)])
                at = lambda d: a + b * d
                print(f"  fit  ms = {a:.1f} + {1000 * b:.2f}/k draws (residual sd {res:.1f}); "
                      f"at 6k draws {at(6000):.1f} ms {1000 / at(6000):.2f} fps, at 12k {at(12000):.1f} ms {1000 / at(12000):.2f} fps")


if __name__ == "__main__":
    main(sys.argv[1:])
