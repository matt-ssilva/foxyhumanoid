#!/usr/bin/env python3
"""One line per run of the stand-still bench ('parado': A on the title screen, then the player
stands still; VICTORY_INPUT_PLAY with a long VICTORY_INPUT_PLAY_TAIL).

    python3 scripts/bench.py [--skip N] LOG [LOG...]

Takes the log's 5-second frame lines with >= 7,000 draws a frame (the scene), drops the first
N of them (default 12, about a minute of streaming textures after the world appears) and
averages the rest: ms a frame and fps (with the spread of ms between windows, the run's own
noise), draws and list calls a frame, translation microseconds per call and ms per frame (all
threads), the submitting thread's busy ms, the title's wait at presents, the card's idle ms and
busy share. Says whether the run ended by the playback (as it should), a GPU device removed or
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


def main(argv):
    skip = 12
    if len(argv) > 1 and argv[0] == "--skip":
        skip, argv = int(argv[1]), argv[2:]
    for path in argv:
        rows, events = rows_of(path)
        scene = [r for r in rows if r.get("draws", 0) >= 7000 and "tr" in r and "sub" in r]
        use = scene[skip:]
        if not use:
            print(f"{path}: no scene windows after skipping {skip} ({len(scene)} in all); {', '.join(events) or 'no end event'}")
            continue
        g = lambda k: sum(r.get(k, 0) for r in use) / len(use)
        ms = [r["ms"] for r in use]
        spread = statistics.pstdev(ms) if len(ms) > 1 else 0.0
        print(
            f"{path}: n={len(use)} (of {len(scene)}) {g('ms'):.1f} ms {1000 / g('ms'):.2f} fps (sd {spread:.1f} ms) | "
            f"draws {g('draws'):.0f} calls {g('calls'):.0f} | tr {1000 * g('tr') / g('calls'):.2f} us/call {g('tr'):.0f} ms | "
            f"sub {g('sub'):.0f} pres {g('pres'):.0f} idle {g('idle'):.0f} busy {g('busy'):.0f}% | "
            f"dropped {g('drop'):.0f} making {g('making'):.0f} | {', '.join(events) or 'no end event'}"
        )


if __name__ == "__main__":
    main(sys.argv[1:])
