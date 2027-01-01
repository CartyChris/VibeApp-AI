#!/usr/bin/env python3
"""Build every exported Xcode project in a folder, run it on an iPhone simulator
and check that it drew something. Needs a Mac with Xcode.

    python3 tools/ios_test.py EXPORTS --shots DIR
"""
import argparse
import json
import plistlib
import subprocess
import sys
import time
import zlib
from pathlib import Path


def run(*cmd, **kw):
    return subprocess.run(cmd, check=True, capture_output=True, text=True, **kw).stdout


def an_iphone():
    """A simulator this machine has: one already running, or the newest iPhone."""
    found = []
    for runtime, devices in json.loads(run("xcrun", "simctl", "list", "devices", "available", "-j"))["devices"].items():
        if "iOS" in runtime:
            version = [int(n) for n in runtime.rsplit("iOS-", 1)[1].split("-")]
            found += [(d["state"] == "Booted", version, d["name"], d["udid"]) for d in devices if d["name"].startswith("iPhone")]
    if not found:
        sys.exit("no iPhone simulator is installed")
    return max(found)


def colours(png):
    """How many distinct colours a screenshot holds, in coarse steps. A page that
    never started is one flat colour plus the clock."""
    data, chunks, at = Path(png).read_bytes(), b"", 8
    while at < len(data):
        size, kind = int.from_bytes(data[at:at + 4], "big"), data[at + 4:at + 8]
        body = data[at + 8:at + 8 + size]
        if kind == b"IHDR":
            w, h, depth, ctype = int.from_bytes(body[:4], "big"), int.from_bytes(body[4:8], "big"), body[8], body[9]
        elif kind == b"IDAT":
            chunks += body
        at += size + 12
    bpp = {2: 3, 6: 4}[ctype] * depth // 8
    raw, stride, prev, seen = zlib.decompress(chunks), w * bpp, bytearray(w * bpp), set()
    for y in range(h):
        f, line = raw[y * (stride + 1)], bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a, b, c = line[i - bpp] if i >= bpp else 0, prev[i], prev[i - bpp] if i >= bpp else 0
            if f == 1:
                line[i] = (line[i] + a) & 255
            elif f == 2:
                line[i] = (line[i] + b) & 255
            elif f == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        # Below the clock and above the home bar, so only the app is counted.
        if h * .1 < y < h * .95 and y % 8 == 0:
            step = depth // 8
            seen.update((line[x] >> 4, line[x + step] >> 4, line[x + 2 * step] >> 4) for x in range(0, stride, bpp * 8))
    return len(seen)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("exports")
    ap.add_argument("--shots", default="shots")
    args = ap.parse_args()
    shots = Path(args.shots)
    shots.mkdir(parents=True, exist_ok=True)
    booted, version, name, udid = an_iphone()
    print(f"using {name}, iOS {'.'.join(map(str, version))}", flush=True)
    if not booted:
        run("xcrun", "simctl", "boot", udid)
        run("xcrun", "simctl", "bootstatus", udid, "-b")
    bad = []
    for proj in sorted(Path(args.exports).glob("*/*.xcodeproj")):
        target = proj.stem
        r = subprocess.run(["xcodebuild", "-project", proj.name, "-scheme", target, "-sdk", "iphonesimulator",
                            "-configuration", "Debug", "-destination", f"id={udid}", "-derivedDataPath", "build", "build"],
                           cwd=proj.parent, capture_output=True, text=True)
        if r.returncode:
            print(f"{target}: DID NOT BUILD\n{r.stdout[-3000:]}", flush=True)
            bad.append(target)
            continue
        app = next((proj.parent / "build/Build/Products/Debug-iphonesimulator").glob("*.app"))
        bundle = plistlib.loads((app / "Info.plist").read_bytes())["CFBundleIdentifier"]
        run("xcrun", "simctl", "install", udid, str(app))
        run("xcrun", "simctl", "launch", udid, bundle)
        time.sleep(15)
        shot = shots / f"{target}.png"
        run("xcrun", "simctl", "io", udid, "screenshot", str(shot))
        n = colours(shot)
        print(f"{target}: {n} colours on screen — {'ok' if n >= 6 else 'BLANK'}", flush=True)
        if n < 6:
            bad.append(target)
        run("xcrun", "simctl", "terminate", udid, bundle)
    sys.exit(f"failed: {', '.join(bad)}" if bad else 0)


if __name__ == "__main__":
    main()
