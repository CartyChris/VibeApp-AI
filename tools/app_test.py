#!/usr/bin/env python3
"""Drive the real app, real Rust core included, against a scripted model on localhost.

    python3 tools/app_test.py [--binary PATH] [--shots DIR]

Linux only: needs xvfb, dbus and WebKitWebDriver (package webkit2gtk-driver), and
a debug build. Nothing is sent to a real provider and the home folder is a
temporary one. Each check is a promise the app makes to its user.
"""
import argparse
import base64
import ctypes
import json
import os
import platform
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DISPLAY = ":91"
with socket.socket() as s:
    s.bind(("127.0.0.1", 0))
    DRIVER = s.getsockname()[1]
http = urllib.request.build_opener(urllib.request.ProxyHandler({}))

# --------------------------------------------------------------------------
# The scripted model
# --------------------------------------------------------------------------


def write(path, body):
    return f'<vibe:write path="{path}">\n{body}\n</vibe:write>\n'


def replace(path, find, to):
    return f'<vibe:replace path="{path}">\n<vibe:find>\n{find}\n</vibe:find>\n<vibe:to>\n{to}\n</vibe:to>\n</vibe:replace>\n'


PAGE = '<!doctype html>\n<html lang="en"><head><meta charset="utf-8"><title>t</title></head><body>%s</body></html>'


def reply(model, asks, last):
    if "SLOW" in asks:
        return write("index.html", PAGE % "<h1>Hi</h1>") + write("big.js", "".join(f"// line {n * n}\n" for n in range(700)))
    if "RENAMED" in asks:
        if "REJECTED" in last:
            # A model can only put this right if it was shown the real line.
            real = next(l for l in last.splitlines() if l.startswith("function addScore("))
            return replace("app.js", real, real + " // fixed")
        return replace("app.js", "function addScore(points) {", "function addScore(points) { // new")
    if "MODULE" in asks:
        if "did not land cleanly" in last:
            return write("engine.js", 'export const start = () => { document.title = "on"; };')
        return write("index.html", PAGE % '<script type="module">import { start } from "./engine.js"; start();</script>')
    return write("index.html", PAGE % f"<h1>by {model}</h1>")


class Model(BaseHTTPRequestHandler):
    seen = []
    down = True

    def log_message(self, *args):
        pass

    def answer(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        self.answer(200, {"data": [{"id": "busy"}, {"id": "steady"}]})

    def do_POST(self):
        req = json.loads(self.rfile.read(int(self.headers["content-length"])))
        Model.seen.append(req)
        text = [m["content"] if isinstance(m["content"], str) else " ".join(p.get("text", "") for p in m["content"])
                for m in req["messages"] if m["role"] == "user"]
        if req["model"] == "busy" and Model.down and "OVERLOADED" in " ".join(text):
            return self.answer(529, {"error": {"message": "Overloaded", "type": "overloaded_error"}})
        out = reply(req["model"], " ".join(text), text[-1])
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        # Three characters at a time, as real providers do.
        for i in range(0, len(out), 3):
            self.wfile.write(b"data: " + json.dumps({"choices": [{"delta": {"content": out[i:i + 3]}}]}).encode() + b"\n\n")
            time.sleep(0.0005)
        self.wfile.write(b'data: {"choices":[{"delta":{},"finish_reason":"stop"}]}\n\ndata: [DONE]\n\n')


# --------------------------------------------------------------------------
# The app
# --------------------------------------------------------------------------


def driver(method, path, body=None):
    req = urllib.request.Request(f"http://127.0.0.1:{DRIVER}{path}", method=method,
                                 data=None if body is None else json.dumps(body).encode(),
                                 headers={"Content-Type": "application/json"})
    try:
        return json.load(http.open(req, timeout=120))["value"]
    except urllib.error.HTTPError as e:
        raise RuntimeError(e.read().decode()[:800]) from None


def own_keyring():
    """Give the app one kernel keyring, as a login does. Without it every thread
    makes its own, and a key saved by one cannot be read by another."""
    number = {"x86_64": 250, "aarch64": 219}.get(platform.machine())
    if number:
        ctypes.CDLL(None).syscall(number, 1, None)  # keyctl(KEYCTL_JOIN_SESSION_KEYRING)


class App:
    def __init__(self, binary, home, shots):
        self.shots = shots
        env = {k: v for k, v in os.environ.items() if k.lower() not in ("http_proxy", "https_proxy", "all_proxy")}
        env.update(HOME=home, XDG_DATA_HOME=f"{home}/.local/share", DISPLAY=DISPLAY, TAURI_AUTOMATION="true",
                   TAURI_WEBVIEW_AUTOMATION="true", WEBKIT_DISABLE_COMPOSITING_MODE="1", LIBGL_ALWAYS_SOFTWARE="1")
        # A group of its own, so the driver goes when this does. One left behind
        # would hand the next run this run's home folder.
        quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL, "start_new_session": True}
        self.procs = [subprocess.Popen(["Xvfb", DISPLAY, "-screen", "0", "1600x1040x24"], **quiet)]
        time.sleep(1)
        self.procs.append(subprocess.Popen(["dbus-run-session", "--", "WebKitWebDriver", f"--port={DRIVER}"], env=env, preexec_fn=own_keyring, **quiet))
        time.sleep(1.5)
        caps = {"webkitgtk:browserOptions": {"binary": str(binary), "args": []}}
        self.session = "/session/" + driver("POST", "/session", {"capabilities": {"alwaysMatch": caps}})["sessionId"]
        driver("POST", self.session + "/timeouts", {"script": 60000})

    def js(self, code, *args):
        """Run an async function body in the page and return its value."""
        wrapped = ("const done = arguments[arguments.length - 1]; const args = arguments;"
                   "(async () => {" + code + "})().then(v => done({ v }), e => done({ e: String(e && e.stack || e) }))")
        r = driver("POST", self.session + "/execute/async", {"script": wrapped, "args": list(args)})
        if "e" in r:
            raise RuntimeError(r["e"])
        return r.get("v")

    def call(self, cmd, **args):
        return self.js("return await window.__TAURI__.core.invoke(args[0], args[1])", cmd, args)

    def open(self, pid):
        self.js('const s = await import("./js/store.js"); await s.loadProjects(); await s.openProject(args[0]);'
                's.emit("show-panel", "preview")', pid)
        time.sleep(2)

    def shot(self, name):
        if self.shots:
            (self.shots / f"{name}.png").write_bytes(base64.b64decode(driver("GET", self.session + "/screenshot")))

    def close(self):
        try:
            driver("DELETE", self.session)
        except Exception:
            pass
        for p in reversed(self.procs):
            try:
                os.killpg(p.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass


# Text in the app's own interface that is too close to what it sits on.
FAINT = r"""
const num = s => (String(s).match(/-?[\d.]+(?:e-?\d+)?/g) || []).map(Number);
const rgba = s => { const n = num(s); return /^color\(srgb/.test(s) ? [n[0]*255, n[1]*255, n[2]*255, n[3] ?? 1] : /^rgb/.test(s) ? [n[0], n[1], n[2], n[3] ?? 1] : [0,0,0,0]; };
const over = (a, b) => [0,1,2].map(i => a[i]*a[3] + b[i]*(1-a[3])).concat(1);
const light = c => { const f = c.slice(0,3).map(v => (v /= 255) <= .03928 ? v/12.92 : ((v+.055)/1.055)**2.4); return .2126*f[0] + .7152*f[1] + .0722*f[2]; };
const out = {};
for (const n of document.body.querySelectorAll('*')) {
  if (n.ownerSVGElement || /^(SCRIPT|STYLE|OPTION|IFRAME)$/.test(n.tagName) || n.closest('.device, [disabled], .modelcard')) continue;
  const text = [...n.childNodes].filter(c => c.nodeType === 3).map(c => c.textContent.trim()).join(' ').trim();
  const r = n.getBoundingClientRect(), s = getComputedStyle(n);
  if (text.length < 2 || r.width < 3 || r.height < 3 || s.visibility === 'hidden') continue;
  let stack = [], opacity = 1, picture = false;
  for (let p = n; p; p = p.parentElement) {
    const q = getComputedStyle(p), b = rgba(q.backgroundColor);
    opacity *= +q.opacity; stack.push(b);
    if (q.backgroundImage !== 'none' && p.getBoundingClientRect().height < 80) picture = true;
    if (b[3] >= 1) break;
  }
  if (picture || !opacity) continue;
  let bg = [...rgba(getComputedStyle(document.body).backgroundColor).slice(0, 3), 1];
  for (const b of stack.reverse()) bg = over(b, bg);
  const ink = rgba(s.color); ink[3] *= opacity;
  const a = light(over(ink, bg)), b = light(bg), c = (Math.max(a,b)+.05) / (Math.min(a,b)+.05);
  if (c < 4.2) out[(n.className || n.tagName) + ': ' + text.slice(0, 30)] = +c.toFixed(2);
}
return out;
"""

AWKWARD = """<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<style>body{margin:0;background:#fff;color:#111;height:100vh;overflow:hidden;font:17px system-ui}
button{min-width:80px;min-height:48px}</style></head><body>
<button style="position:fixed;top:0;left:10px" onclick="this.textContent='x'">Menu</button>
<button style="position:fixed;top:200px;left:330px;width:180px" onclick="this.textContent='y'">Save draft</button>
<button style="position:fixed;top:300px;left:20px" onclick="this.textContent='z'">Hidden one</button>
<div style="position:fixed;top:290px;left:0;width:200px;height:80px;background:#eee">Banner</div>
<p style="margin-top:420px;color:#ccc">Nearly invisible words</p>
<div style="padding:env(safe-area-inset-top) 0 0 env(safe-area-inset-left)" id="pad">padded</div>
</body></html>"""


LISTEN = """window.T = []; const on = window.__TAURI__.event.listen;
  on('chat:delta', e => { if (e.payload.kind === 'applied') T.push([e.payload.text, performance.now()]); });
  on('chat:done', e => { T.push(['done', performance.now()]); window.D = e.payload; });"""


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--binary", default=ROOT / "src-tauri/target/debug/vibeapp-ai")
    ap.add_argument("--shots")
    args = ap.parse_args()
    shots = Path(args.shots) if args.shots else None
    if shots:
        shots.mkdir(parents=True, exist_ok=True)

    server = ThreadingHTTPServer(("127.0.0.1", 0), Model)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    # A provider that charges, as far as the app can tell: anything on https is
    # somewhere else. It hangs up on everyone, and counts who called.
    paid_server, calls = socket.create_server(("127.0.0.1", 0)), []

    def hang_up():
        while True:
            calls.append(paid_server.accept()[0].close())
    threading.Thread(target=hang_up, daemon=True).start()
    home = tempfile.mkdtemp(prefix="vibe-home-")
    failed = []

    def check(what, ok, detail=""):
        print(f"  {'ok  ' if ok else 'FAIL'} {what}" + (f" — {detail}" if detail and not ok else ""), flush=True)
        if not ok:
            failed.append(what)

    app = App(args.binary, home, shots)
    try:
        time.sleep(2)
        check("the test has a home folder of its own", app.call("projects_list") == [], "another copy of the driver is running")
        app.call("endpoint_save", key="", endpoint={"id": "mock", "name": "Mock", "note": "", "uncensored": False, "keys_url": "",
                                                     "base_url": f"http://127.0.0.1:{server.server_port}/v1"})
        app.call("endpoint_save", key="not-a-key", endpoint={"id": "paid", "name": "Paid", "note": "", "uncensored": False, "keys_url": "",
                                                              "base_url": f"https://127.0.0.1:{paid_server.getsockname()[1]}/v1"})

        def add_model(m, route="custom:mock", price=0, vendor="Mock", room=128000):
            app.call("custom_model_add", card={
                "id": m, "name": m, "vendor": vendor, "description": "", "context": room, "max_out": 32000, "price_in": price,
                "price_out": price, "in_mod": ["text"], "out_mod": ["text"], "route": route, "tier": "Free", "badge": "",
                "tools": True, "reasoning": False, "released": ""})

        for m in ("busy", "steady"):
            add_model(m)
        add_model("pricey", "custom:paid", 3, "Else", 9000000)  # room enough to be the first choice
        settings = app.call("get_settings")
        settings.update(chat_model="steady", setup_seen=True, onboarded=True)
        app.call("set_settings", next=settings)
        app.js(LISTEN)

        def build(ask, files=(), model="steady", handoff=(), **create):
            p = app.call("project_create", **{"name": "T", "kind": "web", "emoji": "", **create})
            for path, body in files:
                app.call("file_write", id=p["id"], path=path, content=body)
            app.js("T.length = 0; window.D = null")
            app.call("chat_send", req={
                "projectId": p["id"], "messages": [{"role": "user", "content": ask, "images": []}], "model": model,
                "route": "custom:mock", "reasoningEffort": "off", "temperature": 0.5, "maxTokens": 0, "maxMode": "auto",
                "autoApply": True, "extra": "", "handoff": list(handoff), "origin": "user"})
            for _ in range(300):
                if app.js("return !!window.D"):
                    break
                time.sleep(0.1)
            return p["id"], app.js("return { d: D, t: T }")

        print("building")
        pid, r = build("SLOW")
        names = [t[0] for t in r["t"]]
        check("a file appears as soon as it is finished, not when the reply ends", names[:1] == ["index.html"]
              and r["t"][-1][1] - r["t"][0][1] > 300, str(r["t"]))

        pid, r = build("RENAMED", [("index.html", "<h1>x</h1>"), ("app.js", "let s = 0;\nfunction addScore(points, player) {\n  s += points;\n}\n")])
        check("an edit that misses is shown the real text, and lands", "// fixed" in app.call("file_read", id=pid, path="app.js"))

        pid, r = build("MODULE")
        check("a script nobody wrote is noticed and written in the same turn",
              "engine.js" in r["d"]["applied"]["written"] and not r["d"]["applied"]["errors"], str(r["d"]["applied"]))

        pid, r = build("OVERLOADED", model="busy", handoff=["steady"])
        check("a model that is overloaded hands over to the next", r["d"]["ok"] and r["d"]["models_used"] == ["busy", "steady"], r["d"]["error"])

        pid, r = build("OVERLOADED", model="busy", handoff=["pricey"])
        check("a model on this machine is not followed by one elsewhere", not r["d"]["ok"] and not r["d"]["offer"] and not calls, str(r["d"]))
        # That is a switch of its own. With it on, the cost is still asked about.
        online = {**settings, "local_handoff": True}
        app.call("set_settings", next=online)
        pid, r = build("OVERLOADED", model="busy", handoff=["pricey"])
        check("a paid model is offered, not used", not r["d"]["ok"] and r["d"]["offer"] == "pricey" and not calls, str(r["d"]))
        pid, r = build("OVERLOADED", model="busy", handoff=["pricey", "steady"])
        check("a free one behind it still steps in", r["d"]["models_used"] == ["busy", "steady"] and not r["d"]["offer"] and not calls)
        for how, change in (("any model is allowed", {"handoff": "paid"}), ("it is the model the user picked", {"handoff_model": "pricey"})):
            app.call("set_settings", next={**online, **change})
            before = len(calls)
            pid, r = build("OVERLOADED", model="busy", handoff=["pricey"])
            check(f"a paid model takes over when {how}", r["d"]["models_used"] == ["busy", "pricey"] and len(calls) > before, r["d"]["error"])

        # The same through the chat box, with nothing free left to step in.
        app.call("set_settings", next={**online, "chat_model": "busy"})
        app.call("custom_model_remove", id="steady")
        app.js("location.reload()")
        time.sleep(3)
        app.open(pid)
        before = len(calls)
        app.js("""const box = document.querySelector('#prompt'); box.value = 'OVERLOADED'; box.dispatchEvent(new Event('input'));
                  document.querySelector('#sendBtn').click()""")

        def bar(press=""):
            """Press a button under the last reply, then wait for what it says next."""
            if press:
                app.js("[...document.querySelectorAll('.resume-bar button')].find(b => b.textContent === args[0]).click()", press)
                time.sleep(0.5)
            for _ in range(300):
                if not app.js("return !!(await import('./js/store.js')).S.streaming"):
                    break
                time.sleep(0.1)
            return app.js("return [...document.querySelectorAll('.resume-bar')].pop()?.innerText || ''")

        time.sleep(0.5)
        said = bar()
        app.shot("paid-offer")
        check("the chat names the paid model and its price, and waits", "pricey can finish this" in said and "$3 / $3" in said
              and len(calls) == before, said)
        said = bar("Use it once")
        check("one press uses it, and allows nothing for next time", len(calls) > before and app.call("get_settings")["handoff"] == "auto")
        Model.down = False
        before = len(calls)
        left = bar("Try again")
        check("a request that failed before a word was written can be tried again", "Nothing was written" in said and not left
              and "by busy" in app.call("file_read", id=pid, path="index.html") and len(calls) == before, f"{said} / {left}")
        Model.down = True
        add_model("steady")
        app.call("custom_model_remove", id="pricey")
        app.call("endpoint_remove", id="paid")
        app.call("set_settings", next=settings)
        app.js("location.reload()")
        time.sleep(3)
        app.js(LISTEN)

        for n in range(3):
            app.call("history_checkpoint", id=pid, label=f"v{n}")
            app.call("file_write", id=pid, path="n.txt", content=str(n))
        back = []
        for _ in range(2):
            app.call("history_undo", id=pid)
            back.append(app.call("file_read", id=pid, path="n.txt"))
        check("undo steps back one change at a time", back == ["1", "0"], str(back))

        pid, r = build("hello", starter="app", kind="mobile")
        sent = json.dumps(Model.seen[-1])
        check("the model is told what a kit offers, and is not sent its source",
              "The app kit in this project" in sent and "createElementNS" not in sent)

        print("starters")
        play = """const p = await import('./js/panels.js'), t = await import('./js/playtest.js');
                  const r = await p.playPreview(); return { r, found: t.findings(r).map(f => f.text), said: t.summary(r) };"""
        for starter, kind in (("app", "mobile"), ("arcade", "game")):
            p = app.call("project_create", name="Steady" if starter == "app" else "Lantern Run", kind=kind, emoji="", starter=starter)
            app.open(p["id"])
            app.shot(f"starter-{starter}")
            r = app.js(play)
            check(f"the {starter} kit's example passes its own playtest", r["r"] and r["r"]["tried"] > 3 and not r["found"], f"{r['said']} {r['found']}")
        time.sleep(1)
        check("and logs no errors", not app.js("return (await import('./js/store.js')).S.errors"))

        print("playtest")
        p = app.call("project_create", name="Awkward", kind="mobile", emoji="")
        app.call("file_write", id=p["id"], path="index.html", content=AWKWARD)
        app.open(p["id"])
        found = " | ".join(app.js(play)["found"])
        for what, words in (("a button under the camera", '"Menu" sits under the status bar'), ("a button off the edge", '"Save draft" runs off'),
                            ("a button behind something", '"Hidden one" is covered'), ("text too faint to read", '"Nearly invisible words" is hard to read')):
            check(f"finds {what}", words in found, found)
        said = app.js("""const t = await import('./js/playtest.js');
            const fit = await t.checkFit('about:blank', [{ name: 'A phone', w: 300, h: 600 }], { timeout: 50 });
            return t.summary({ tried: 1, errors: [], dead: [], notes: [], fit: [...fit, { name: 'A tablet', items: [], answered: true }] })""")
        check("a screen size that never answers is not counted as checked", "1 of 2 screen sizes checked (no answer at A phone)" in said, said)
        app.js("window.P = null; addEventListener('message', e => { if (e.data && e.data.type === 'pad') window.P = e.data.v })")
        app.call("file_write", id=p["id"], path="index.html", content=AWKWARD.replace("</body>",
                 "<script>setTimeout(()=>parent.postMessage({type:'pad',v:getComputedStyle(document.getElementById('pad')).paddingTop},'*'),900)</script></body>"))
        app.js("(await import('./js/store.js')).emit('reload')")
        time.sleep(2.5)
        check("the simulator's safe area reaches shorthand styles", app.js("return window.P") not in (None, "0px"), str(app.js("return window.P")))

        print("interface")
        ids = app.js("return [...document.querySelectorAll('#rail .rail-btn')].map(b => b.id)")
        app.js("window.E = []; addEventListener('error', e => E.push(e.message)); addEventListener('unhandledrejection', e => E.push(String(e.reason)))")
        for theme in ("midnight", "daylight", "dracula"):
            app.js("await (await import('./js/theme.js')).usePreset(args[0])", theme)
            faint, wide = {}, []
            for i in ids:
                app.js("document.getElementById(args[0]).click()", i)
                time.sleep(0.15)
                faint.update(app.js(FAINT))
                if app.js("const b = document.querySelector('#panelHost > .active .panel-body'); return b ? b.scrollWidth - b.clientWidth : 0") > 2:
                    wide.append(i)
                if shots and i in ("rail-preview", "rail-audit", "rail-setup"):
                    app.shot(f"{theme}-{i[5:]}")
            check(f"every word in all {len(ids)} panels can be read in {theme}", not faint, str(dict(list(faint.items())[:6])))
            check(f"no panel scrolls sideways in {theme}", not wide, str(wide))
        check("no panel raised an error", not app.js("return E"), str(app.js("return E.slice(0, 4)")))
    finally:
        app.close()
        server.shutdown()
        shutil.rmtree(home, ignore_errors=True)
    print(f"\n{len(failed)} failed" if failed else "\nALL APP CHECKS PASSED")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
