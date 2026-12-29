#!/usr/bin/env python3
"""UI smoke harness: copy src/ and fake window.__TAURI__ so it runs in a plain browser.

    python3 tools/ui_smoke.py --write DIR
    (serve DIR over http, open index.html, then run `await window.__smoke()`)

Fake replies are derived from the Rust command return types and structs, so they
follow the backend; OVERRIDES pins the values the UI needs to be believable.
"""
import argparse
import json
import re
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NOW = "2026-01-15T12:00:00Z"


def strip_attrs(text):
    """Split leading #[...] attributes and comments from a field or variant."""
    text = re.sub(r"//[^\n]*", "", text).strip()
    attrs = ""
    while text.startswith("#["):
        depth = 0
        for i, c in enumerate(text):
            depth += {"[": 1, "]": -1}.get(c, 0)
            if c == "]" and not depth:
                break
        attrs, text = attrs + text[:i + 1], text[i + 1:].strip()
    return attrs, text


def split_top(text):
    """Split on commas that are not inside brackets."""
    out, depth, cur = [], 0, ""
    for c in text:
        depth += {"<": 1, "(": 1, "[": 1, "{": 1, ">": -1, ")": -1, "]": -1, "}": -1}.get(c, 0)
        if c == "," and not depth:
            out.append(cur)
            cur = ""
        else:
            cur += c
    return [p for p in out + [cur] if p.strip()]


def rename(name, rule):
    words = [w for w in re.split(r"_|(?<=[a-z0-9])(?=[A-Z])", name) if w]
    if rule == "camelCase":
        return words[0].lower() + "".join(w.title() for w in words[1:])
    if rule in ("snake_case", "kebab-case"):
        return ("_" if rule == "snake_case" else "-").join(w.lower() for w in words)
    return name.lower() if rule == "lowercase" else name


def parse_rust():
    types, commands = {}, {}
    for path in (ROOT / "src-tauri" / "src").rglob("*.rs"):
        src = re.sub(r"//[^\n]*", "", path.read_text(encoding="utf-8"))
        for m in re.finditer(r"((?:#\[[^\n]*\]\s*)*)(?:pub(?:\([a-z]+\))?\s+)?(struct|enum)\s+(\w+)\s*\{", src):
            depth, i = 1, m.end()
            while depth and i < len(src):
                depth += {"{": 1, "}": -1}.get(src[i], 0)
                i += 1
            types[(path.stem, m[3])] = (m[2], m[1], src[m.end():i - 1])
        for m in re.finditer(r"#\[tauri::command[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([a-z]+\))?\s+)?"
                             r"(?:async\s+)?fn\s+(\w+)([^{]*)\{", src):
            sig = m[2]
            commands[m[1]] = (sig.rsplit("->", 1)[1].strip() if "->" in sig else "()", path.stem)
    return types, commands


def fake(ty, field, mod, types, depth=0):
    ty = ty.strip().lstrip("&").replace("'static ", "")
    m = re.match(r"([\w:]+)\s*<(.*)>$", ty, re.S)
    if m:
        outer, args = m[1].split("::")[-1], split_top(m[2])
        if outer in ("R", "Result", "Option", "Box", "Arc"):
            return fake(args[0], field, mod, types, depth)
        if outer in ("Vec", "VecDeque", "HashSet", "BTreeSet"):
            return [fake(args[0], field, mod, types, depth + 1)] if depth < 5 else []
        return {}
    if ty.startswith("["):
        inner, _, n = ty[1:-1].partition(";")
        return [fake(inner, field, mod, types, depth)] * int(n or 1)
    if ty.startswith("("):
        return [fake(t, field, mod, types, depth) for t in split_top(ty[1:-1])] or None
    if ty == "bool":
        return True
    if re.fullmatch(r"[ui](8|16|32|64|128|size)", ty):
        return 1
    if ty in ("f32", "f64"):
        return 0.5
    if ty in ("String", "str", "PathBuf", "char"):
        if field in ("at", "created", "updated", "started"):
            return NOW
        return "/tmp/demo" if field in ("path", "dir", "root") else f"demo {field or 'text'}"
    if ty.endswith("Value"):
        return {}

    parts = ty.split("::")
    name, mod = parts[-1], parts[-2] if len(parts) > 1 else mod
    found = (mod, name) if (mod, name) in types else next((k for k in types if k[1] == name), None)
    if not found or depth > 5:
        return None
    mod = found[0]
    kind, attrs, body = types[found]
    rule = (re.findall(r'rename_all\s*=\s*"([^"]+)"', attrs) or [""])[0]
    tag = re.search(r'\btag\s*=\s*"([^"]+)"', attrs)
    out = {}
    for raw in split_top(body):
        fattrs, item = strip_attrs(raw)
        if re.search(r"serde\([^\]]*\bskip(_serializing)?\b(?!_)", fattrs):
            continue
        renamed = re.search(r'\brename\s*=\s*"([^"]+)"', fattrs)
        if kind == "enum":
            v = re.match(r"(\w+)", item)[1]
            v = renamed[1] if renamed else rename(v, rule)
            return {tag[1]: v} if tag else v
        f = re.match(r"(?:pub(?:\([a-z]+\))?\s+)?(\w+)\s*:\s*(.*)$", item, re.S)
        if not f:
            continue
        value = fake(f[2], f[1], mod, types, depth + 1)
        if "flatten" in fattrs and isinstance(value, dict):
            out.update(value)
        else:
            out[renamed[1] if renamed else rename(f[1], rule) if rule else f[1]] = value
    return out


def fixtures():
    types, commands = parse_rust()
    r = {name: fake(ret, "", mod, types) for name, (ret, mod) in commands.items()}

    def card(**kw):
        return {**r["models_list"][0], "tier": "Balanced", "badge": "", "context": 200000,
                "max_out": 32000, "in_mod": ["text", "image"], "out_mod": ["text"], "route": "openrouter", **kw}

    models = [card(id="anthropic/claude-opus-5", name="Claude Opus 5", vendor="Anthropic", price_in=5.0, price_out=25.0),
              card(id="demo/free", name="Demo Free", vendor="Demo", tier="Free", price_in=0, price_out=0)]
    project = {**r["project_get"], "id": "p1", "name": "Demo App", "kind": "mobile", "emoji": "*",
               "entry": "index.html", "device_id": "iphone-17-pro", "dna": {}, "stack": {}}
    device = {**r["devices_list"][0], "id": "iphone-17-pro", "name": "iPhone 17 Pro", "family": "iPhone",
              "w": 402, "h": 874, "scale": 3, "cutout": "island", "radius": 55,
              "safe_p": [59, 0, 34, 0], "safe_l": [0, 59, 21, 59]}
    r.update({
        "get_settings": {**r["get_settings"], "provider": "openrouter", "chat_model": models[0]["id"],
                         "reasoning_effort": "medium", "max_mode": "auto", "max_tokens": 0, "handoff": "auto",
                         "handoff_model": "", "plan_model": "", "theme": "midnight", "accent": "#7c6cff",
                         "device_id": device["id"], "orientation": "portrait", "apply_mode": "live",
                         "heal": "ask", "budget_usd": 0, "turn_warn_usd": 0, "session_cost": 0.12,
                         "setup_seen": True, "onboarded": True, "last_project": "p1", "ui": None},
        "models_list": models, "local_models": [], "custom_models_list": [], "handoff_chain": models,
        "devices_list": [device],
        "projects_list": [project], "project_get": project, "project_create": project,
        "files_list": [{"path": "index.html", "size": 420, "is_text": True, "lang": "html"}],
        "file_read": "<!doctype html>\n<h1>Demo</h1>\n",
        "chat_load": [{"role": "user", "content": "Make a demo", "at": NOW},
                      {"role": "assistant", "content": "Done.", "model": models[0]["id"], "at": NOW}],
        "keys_status": [{**r["keys_status"][0], "id": "openrouter", "label": "OpenRouter", "present": True}],
        # Null means "nothing pending": anything else opens a recovery or approval prompt at boot.
        "turn_recover": None, "changes_restore": None, "local_size_warning": None,
    })
    return r


SHIM = r"""(() => {
const R = __FIXTURES__;
window.__errors = [];
window.__unknown = [];
const note = e => window.__errors.push(String((e && e.stack) || e));
window.addEventListener('error', e => note(e.error || e.message));
window.addEventListener('unhandledrejection', e => note(e.reason));
const real = console.error.bind(console);
console.error = (...a) => { note(a.map(x => (x && x.stack) || String(x)).join(' ')); real(...a); };

const subs = {};
const listen = async (name, fn) => {
  (subs[name] ||= new Set()).add(fn);
  return () => subs[name].delete(fn);
};
const emit = async (name, payload) => (subs[name] || []).forEach(fn => fn({ event: name, payload }));
window.__TAURI__ = {
  core: {
    invoke: async cmd => {
      if (Object.hasOwn(R, cmd)) return structuredClone(R[cmd]);
      window.__unknown.push(cmd);
      return null;
    },
    convertFileSrc: p => p,
  },
  event: { listen, emit, once: listen },
  dialog: { open: async () => null, save: async () => null },
};

const sleep = ms => new Promise(r => setTimeout(r, ms));
/* Painted = the panel host has not changed for 300ms (give up after 4s). */
const settled = () => new Promise(resolve => {
  let quiet;
  const done = () => { obs.disconnect(); clearTimeout(quiet); clearTimeout(cap); resolve(); };
  const bump = () => { clearTimeout(quiet); quiet = setTimeout(done, 300); };
  const obs = new MutationObserver(bump);
  obs.observe(document.querySelector('#panelHost'), { subtree: true, childList: true, characterData: true });
  const cap = setTimeout(done, 4000);
  bump();
});

window.__smoke = async () => {
  for (let i = 0; i < 100 && !document.querySelector('#rail .rail-btn'); i++) await sleep(50);
  await sleep(500); // let boot finish
  const panels = [];
  const boot = window.__errors.slice();
  for (const id of [...document.querySelectorAll('#rail .rail-btn')].map(b => b.id)) {
    document.querySelectorAll('.dlg-back, #toasts > *').forEach(n => n.remove());
    const from = window.__errors.length;
    document.getElementById(id).click(); // looked up again: the rail can be rebuilt
    await settled();
    // Failures caught by guard() only surface as error toasts.
    const toasts = [...document.querySelectorAll('#toasts .toast.err')].map(n => n.textContent);
    const active = document.querySelector('#panelHost > .active');
    panels.push({ id: id.replace(/^rail-/, ''), errors: [...window.__errors.slice(from), ...toasts],
                  textLength: active ? active.innerText.trim().length : 0 });
  }
  return { panels, boot, unknown: [...new Set(window.__unknown)] };
};
})();
"""


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--write", required=True, metavar="DIR")
    out = Path(ap.parse_args().write).resolve()
    src = ROOT / "src"
    if out == src or src in out.parents or out in src.parents:
        sys.exit("DIR must be outside src/")
    shutil.copytree(src, out, dirs_exist_ok=True)
    index = out / "index.html"
    html, tag = index.read_text(encoding="utf-8"), '<script type="module" src="js/main.js">'
    if tag not in html:
        sys.exit("module script tag not found in index.html")
    index.write_text(html.replace(tag, '<script src="ui-smoke-shim.js"></script>\n' + tag), encoding="utf-8")
    r = fixtures()
    (out / "ui-smoke-shim.js").write_text(SHIM.replace("__FIXTURES__", json.dumps(r)), encoding="utf-8")
    print(f"wrote {out} ({len(r)} commands faked)")


if __name__ == "__main__":
    main()
