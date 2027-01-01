#!/usr/bin/env python3
"""Build every exported Xcode project in a folder, run it on an iPhone simulator,
and check that its scripts all ran and it drew something. Needs a Mac with Xcode.

    python3 tools/ios_test.py EXPORTS --shots DIR [--control NAME]

The page reports on itself: a script added to the exported page listens for
errors, then paints a patch at the left edge, green for none and red for any.
--control runs one export again loaded as a file:// page, where modules are
refused, and fails unless that is reported as broken. It proves the test can fail.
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


WATCH = """<script>(() => {
  let errors = 0;
  addEventListener('error', () => errors++, true);
  addEventListener('unhandledrejection', () => errors++);
  setTimeout(() => {
    const d = document.createElement('div');
    d.style.cssText = 'all:initial;position:fixed;left:0;top:45vh;width:14vw;height:10vh;z-index:2147483647;background:' + (errors ? '#f00' : '#0f0');
    document.documentElement.append(d);
  }, 12000);
})()</script>"""


def look(png):
    """What a screenshot shows: how many distinct colours, in coarse steps, and
    the page's verdict on itself, or None while the patch is not up yet."""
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
    raw, stride, prev, seen, verdict = zlib.decompress(chunks), w * bpp, bytearray(w * bpp), set(), None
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
        if y == h // 2:
            x, step = w // 20 * bpp, depth // 8
            r, g, b = line[x], line[x + step], line[x + 2 * step]
            # Loose, because the simulator may convert to its display's colours.
            if g > 200 and r < 150 and b < 110:
                verdict = "ran"
            elif r > 200 and g < 90 and b < 90:
                verdict = "errors"
    return len(seen), verdict


def start(proj, udid, shot):
    """Build and run one project. Returns its colours and verdict."""
    target = proj.stem
    r = subprocess.run(["xcodebuild", "-project", proj.name, "-scheme", target, "-sdk", "iphonesimulator",
                        "-configuration", "Debug", "-destination", f"id={udid}", "-derivedDataPath", "build", "build"],
                       cwd=proj.parent, capture_output=True, text=True)
    if r.returncode:
        print(f"{target}: DID NOT BUILD\n{r.stdout[-3000:]}", flush=True)
        return 0, "no build"
    app = next((proj.parent / "build/Build/Products/Debug-iphonesimulator").glob("*.app"))
    bundle = plistlib.loads((app / "Info.plist").read_bytes())["CFBundleIdentifier"]
    run("xcrun", "simctl", "install", udid, str(app))
    run("xcrun", "simctl", "launch", udid, bundle)
    until, n, verdict, tmp = time.time() + 120, 0, None, shot.with_suffix(".now.png")
    while verdict is None and time.time() < until:
        time.sleep(3)
        run("xcrun", "simctl", "io", udid, "screenshot", str(tmp))
        seen, verdict = look(tmp)
        # Keep the last picture from before the patch went up.
        if verdict is None or not shot.exists():
            n = seen
            tmp.replace(shot)
    tmp.unlink(missing_ok=True)
    run("xcrun", "simctl", "terminate", udid, bundle)
    return n, verdict or "no answer"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("exports")
    ap.add_argument("--shots", default="shots")
    ap.add_argument("--control", metavar="NAME")
    args = ap.parse_args()
    shots = Path(args.shots)
    shots.mkdir(parents=True, exist_ok=True)
    booted, version, name, udid = an_iphone()
    print(f"using {name}, iOS {'.'.join(map(str, version))}", flush=True)
    if not booted:
        run("xcrun", "simctl", "boot", udid)
        run("xcrun", "simctl", "bootstatus", udid, "-b")
    bad = []
    projects = sorted(Path(args.exports).glob("*/*.xcodeproj"))
    for proj in projects:
        page = proj.parent / proj.stem / "www/index.html"
        html = page.read_text()
        if WATCH not in html:
            assert "<head>" in html, f"{page} has no <head>"
            page.write_text(html.replace("<head>", "<head>" + WATCH, 1))
        n, verdict = start(proj, udid, shots / f"{proj.stem}.png")
        ok = verdict == "ran" and n >= 6
        print(f"{proj.stem}: scripts: {verdict}, {n} colours on screen: {'ok' if ok else 'FAILED'}", flush=True)
        if not ok:
            bad.append(proj.stem)
    if args.control:
        proj = next(p for p in projects if p.stem == args.control)
        swift = proj.parent / proj.stem / "App.swift"
        code = swift.read_text()
        assert "NEEDS_ORIGIN = true" in code, f"{args.control} is not served from an address"
        swift.write_text(code.replace("NEEDS_ORIGIN = true", "NEEDS_ORIGIN = false"))
        n, verdict = start(proj, udid, shots / f"{proj.stem}-as-a-file.png")
        swift.write_text(code)
        ok = verdict == "errors"
        print(f"control, {proj.stem} as a file:// page: scripts: {verdict}, {n} colours on screen: "
              f"{'broken, as it should be' if ok else 'NOT CAUGHT'}", flush=True)
        if not ok:
            bad.append("control")
    sys.exit(f"failed: {', '.join(bad)}" if bad else 0)


if __name__ == "__main__":
    main()
