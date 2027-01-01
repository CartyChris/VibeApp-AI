// VibeApp arcade: a small 2D game engine. Screens, loop, input, sound, particles,
// tile maps and pixel sprites, with no files to load. Everything is on window.Arcade.
(function () {
  'use strict';
  var reduce = window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches;
  var clamp = function (v, a, b) { return v < a ? a : v > b ? b : v; };
  var lerp = function (a, b, t) { return a + (b - a) * t; };

  var CSS = '.arc{position:fixed;inset:0;overflow:hidden;background:var(--arc-bg,#0c1020);color:#fff;font:600 17px/1.35 ui-rounded,-apple-system,"SF Pro Rounded",system-ui,sans-serif;-webkit-user-select:none;user-select:none;-webkit-touch-callout:none;touch-action:none}'
    + '.arc canvas{position:absolute;inset:0;width:100%;height:100%;display:block}'
    + '.arc-hud{position:absolute;inset:calc(env(safe-area-inset-top,0px) + 10px) calc(env(safe-area-inset-right,0px) + 14px) auto calc(env(safe-area-inset-left,0px) + 14px);display:flex;align-items:center;gap:12px;pointer-events:none;text-shadow:0 1px 6px rgba(0,0,0,.55)}'
    + '.arc-score{font-size:30px;font-weight:800;font-variant-numeric:tabular-nums;letter-spacing:-.02em}.arc-info{flex:1;font-size:15px}'
    + '.arc button{font:inherit;color:inherit;border:0;cursor:pointer;touch-action:manipulation;-webkit-tap-highlight-color:transparent}.arc button:focus-visible{outline:3px solid #fff;outline-offset:3px}'
    + '.arc-ic{pointer-events:auto;width:44px;height:44px;border-radius:14px;background:rgba(10,14,28,.5);display:grid;place-items:center}.arc-ic svg{width:22px;height:22px;fill:none;stroke:#fff;stroke-width:2.2;stroke-linecap:round;stroke-linejoin:round}'
    + '.arc-panel{position:absolute;inset:0;display:grid;place-content:center;justify-items:center;gap:14px;text-align:center;padding:calc(env(safe-area-inset-top,0px) + 20px) calc(env(safe-area-inset-right,0px) + 24px) calc(env(safe-area-inset-bottom,0px) + 20px) calc(env(safe-area-inset-left,0px) + 24px);background:radial-gradient(circle at 50% 45%,rgba(6,9,20,.5),rgba(6,9,20,.82));animation:arc-in .25s ease-out}'
    + '.arc-panel h1{margin:0;font-size:clamp(34px,11vmin,60px);line-height:1;font-weight:850;letter-spacing:-.03em;text-wrap:balance}.arc-panel p{margin:0;max-width:30ch;opacity:.9}.arc-big{font-size:64px;font-weight:850;line-height:1;font-variant-numeric:tabular-nums}'
    + '.arc .arc-go{min-width:190px;min-height:58px;padding:0 30px;border-radius:20px;background:var(--arc-accent,#ffd166);color:#1b1403;font-size:20px;font-weight:800;box-shadow:0 6px 0 rgba(0,0,0,.28)}.arc .arc-go:active{transform:translateY(4px);box-shadow:0 2px 0 rgba(0,0,0,.28)}.arc .arc-alt{min-height:46px;padding:0 20px;border-radius:14px;background:rgba(255,255,255,.16)}'
    + '.arc-pads{position:absolute;inset:auto calc(env(safe-area-inset-right,0px) + 18px) calc(env(safe-area-inset-bottom,0px) + 18px) calc(env(safe-area-inset-left,0px) + 18px);display:flex;align-items:flex-end;justify-content:space-between;pointer-events:none}.arc-pads>div{display:flex;gap:12px}'
    + '.arc .arc-pad{pointer-events:auto;width:66px;height:66px;border-radius:50%;background:rgba(255,255,255,.18);border:2px solid rgba(255,255,255,.4);font-weight:800;touch-action:none}.arc .arc-pad.on{background:rgba(255,255,255,.42)}'
    + '@keyframes arc-in{from{opacity:0}}@media (hover:hover) and (pointer:fine){.arc-pads{display:none}}[hidden]{display:none!important}';
  var ICON = { pause: 'M8 5v14M16 5v14', on: 'M4 9.5v5h3.5l5 4v-13l-5 4zM16 9a4.5 4.5 0 010 6M18.5 6.5a8 8 0 010 11', off: 'M4 9.5v5h3.5l5 4v-13l-5 4zM16.5 9.5l5 5M21.5 9.5l-5 5' };
  function el(tag, cls, text) { var n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; }
  function glyph(b, name) { b.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="' + ICON[name] + '"/></svg>'; }

  /* ------------------------------ sound: synthesised, so nothing to load ------------------------------ */
  function Sound(key) {
    var ac, out, muted = false, song = null;
    try { muted = localStorage.getItem(key) === '1'; } catch (e) {}
    function wake() {
      if (!ac) { var C = window.AudioContext || window.webkitAudioContext; if (!C) return false; ac = new C(); out = ac.createGain(); out.gain.value = muted ? 0 : .5; out.connect(ac.destination); }
      if (ac.state === 'suspended') ac.resume();
      return true;
    }
    function tone(type, from, to, len, vol, at) {
      var t = ac.currentTime + (at || 0), o = ac.createOscillator(), g = ac.createGain();
      o.type = type; o.frequency.setValueAtTime(from, t); o.frequency.exponentialRampToValueAtTime(Math.max(20, to), t + len);
      g.gain.setValueAtTime(vol, t); g.gain.exponentialRampToValueAtTime(.001, t + len); o.connect(g); g.connect(out); o.start(t); o.stop(t + len + .02);
    }
    function noise(len, vol, cut) {
      var n = Math.floor(ac.sampleRate * len), b = ac.createBuffer(1, n, ac.sampleRate), d = b.getChannelData(0);
      for (var i = 0; i < n; i++) d[i] = (Math.random() * 2 - 1) * (1 - i / n);
      var s = ac.createBufferSource(), f = ac.createBiquadFilter(), g = ac.createGain(); s.buffer = b; f.type = 'lowpass'; f.frequency.value = cut; g.gain.value = vol; s.connect(f); f.connect(g); g.connect(out); s.start();
    }
    var FX = {
      click: function () { tone('triangle', 620, 520, .06, .25); }, coin: function (p) { tone('square', 880 * p, 880 * p, .07, .12); tone('square', 1320 * p, 1320 * p, .16, .12, .07); },
      jump: function () { tone('square', 260, 620, .16, .14); }, shoot: function () { tone('sawtooth', 760, 180, .12, .1); }, hit: function () { tone('square', 220, 70, .18, .2); noise(.12, .3, 1800); },
      boom: function () { tone('sine', 160, 36, .45, .55); noise(.5, .5, 900); }, power: function () { [0, 4, 7, 12].forEach(function (n, i) { var f = 440 * Math.pow(2, n / 12); tone('triangle', f, f, .16, .22, i * .07); }); },
      lose: function () { [0, -3, -7, -12].forEach(function (n, i) { var f = 392 * Math.pow(2, n / 12); tone('triangle', f, f * .98, .26, .25, i * .14); }); }, win: function () { [0, 4, 7, 12, 16].forEach(function (n, i) { var f = 523 * Math.pow(2, n / 12); tone('square', f, f, .2, .12, i * .1); }); }
    };
    return {
      wake: wake,
      /** play('coin', 1.2) — the second number is pitch, for rising combos. */
      play: function (name, pitch) { if (!muted && FX[name] && wake()) try { FX[name](pitch || 1); } catch (e) {} },
      /** music([0, 3, 7, 10, null], { bpm, root }) loops semitones from a root note. music(null) stops. */
      music: function (notes, o) {
        clearInterval(song); song = null; o = o || {};
        if (!notes || !wake()) return;
        var i = 0, beat = 30 / (o.bpm || 100), root = o.root || 110;
        song = setInterval(function () { if (muted || document.hidden) return; var n = notes[i++ % notes.length]; if (n == null) return; var f = root * Math.pow(2, n / 12); try { tone('triangle', f, f, beat * .9, .13); if (i % 4 === 1) tone('sine', root / 2, root / 2, beat * 2, .2); } catch (e) {} }, beat * 1000);
      },
      muted: function (v) { if (v != null) { muted = !!v; if (out) out.gain.value = muted ? 0 : .5; try { localStorage.setItem(key, muted ? '1' : '0'); } catch (e) {} } return muted; }
    };
  }

  /* ------------------------------ the game ------------------------------ */
  function start(o) {
    var name = (o.title || document.title || 'game').toLowerCase().replace(/[^a-z0-9]+/g, '-'), bestKey = 'arcade:' + name + ':best';
    var W = o.width || 360, H = o.height || 640;
    document.head.append(Object.assign(el('style'), { textContent: CSS }));
    var root = el('div', 'arc'), cv = el('canvas'), c = cv.getContext('2d'), hud = el('div', 'arc-hud'), score = el('div', 'arc-score', '0'), info = el('div', 'arc-info');
    var mute = el('button', 'arc-ic'), pause = el('button', 'arc-ic'), panel = el('div', 'arc-panel'), pads = el('div', 'arc-pads');
    mute.type = pause.type = 'button'; pause.setAttribute('aria-label', 'Pause'); glyph(pause, 'pause'); score.setAttribute('aria-label', 'Score');
    if (o.background) root.style.setProperty('--arc-bg', o.background); if (o.accent) root.style.setProperty('--arc-accent', o.accent);
    hud.append(score, info, mute, pause); root.append(cv, pads, hud, panel); document.body.append(root);
    cv.setAttribute('role', 'img'); cv.setAttribute('aria-label', (o.title || 'Game') + ' play area');

    var sfx = Sound('arcade:muted'), held = {}, edge = {}, bits = [], tags = [], timers = [], shakeBy = 0, flashBy = 0, flashIs = '#fff', stop = 0, last = 0, left = 0, scale = 1;
    var best = 0; try { best = +localStorage.getItem(bestKey) || 0; } catch (e) {}
    var g = {
      w: W, h: H, t: 0, score: 0, lives: o.lives == null ? 1 : o.lives, level: 1, best: best, screen: 'title', things: [], player: null, camera: { x: 0, y: 0 }, sfx: sfx, clamp: clamp, lerp: lerp,
      /** Steering from arrows, WASD, the thumb stick or the on-screen pads: x and y from -1 to 1. */
      stick: { x: 0, y: 0 },
      /** The finger or mouse, in game units. `tapped` is true for one step. */
      pointer: { x: W / 2, y: H / 2, down: false, tapped: false, dx: 0, dy: 0 },
      /** 'left' 'right' 'up' 'down' 'a' 'b' — held now, or pressed this step. */
      held: function (k) { return !!held[k]; }, pressed: function (k) { return !!edge[k]; }, swipe: '',
      rand: function (a, b) { return a + Math.random() * (b - a); }, pick: function (list) { return list[Math.floor(Math.random() * list.length)]; },
      add: function (kind, e) { e = Object.assign({ kind: kind, x: 0, y: 0, w: 20, h: 20, vx: 0, vy: 0, dead: false, t: 0 }, e); g.things.push(e); return e; },
      all: function (kind) { return g.things.filter(function (e) { return e.kind === kind && !e.dead; }); },
      /** x and y are the middle of a thing. Circles when both have r, boxes otherwise. */
      hit: function (a, b) { if (a.r && b.r) { var x = a.x - b.x, y = a.y - b.y, r = a.r + b.r; return x * x + y * y < r * r; } var aw = a.r ? a.r * 2 : a.w, ah = a.r ? a.r * 2 : a.h, bw = b.r ? b.r * 2 : b.w, bh = b.r ? b.r * 2 : b.h; return Math.abs(a.x - b.x) * 2 < aw + bw && Math.abs(a.y - b.y) * 2 < ah + bh; },
      points: function (n, x, y) { g.score += n; if (x != null) g.text('+' + n, x, y); },
      lose: function () { g.lives--; if (g.lives <= 0) g.over(); return g.lives; }, over: function (title) { end(title || 'Game over', 'lose'); }, win: function (title) { end(title || 'You win', 'win'); },
      burst: function (x, y, b) { b = b || {}; var n = reduce ? 4 : b.count || 14, colors = [].concat(b.color || '#fff'); for (var i = 0; i < n && bits.length < 400; i++) { var a = Math.random() * 6.283, s = (b.speed || 160) * (.3 + Math.random() * .7); bits.push({ x: x, y: y, vx: Math.cos(a) * s, vy: Math.sin(a) * s, life: 1, fade: 1 / (b.life || .55), size: (b.size || 4) * (.5 + Math.random()), color: colors[i % colors.length], g: b.gravity || 0 }); } },
      text: function (s, x, y, color) { tags.push({ s: String(s), x: x, y: y, life: 1, color: color || '#fff' }); },
      shake: function (n) { if (!reduce) shakeBy = Math.max(shakeBy, n || 8); }, flash: function (color, n) { flashIs = color || '#fff'; flashBy = reduce ? 0 : n || .5; }, freeze: function (sec) { stop = Math.max(stop, sec || .06); },
      after: function (sec, fn) { timers.push({ at: g.t + sec, fn: fn }); }, every: function (sec, fn) { var r = { at: g.t + sec, fn: fn, each: sec }; timers.push(r); return function () { r.off = true; }; },
      info: function (s) { s = String(s); if (info.textContent !== s) info.textContent = s; }, haptic: function (k) { try { window.haptics && window.haptics.impact(k || 'light'); } catch (e) {} },

      /** Tiles from rows of text. solid: characters that stop things. at(x, y) reads one; set(x, y, ch) changes it. */
      map: function (rows, tile, solid) { rows = rows.map(function (r) { return r.split(''); }); var at = function (x, y) { var r = rows[Math.floor(y / tile)]; return (r && r[Math.floor(x / tile)]) || ' '; }; return { tile: tile, rows: rows, w: Math.max.apply(null, rows.map(function (r) { return r.length; })) * tile, h: rows.length * tile, at: at, set: function (x, y, ch) { var r = rows[Math.floor(y / tile)]; if (r) r[Math.floor(x / tile)] = ch; }, solid: function (x, y) { return (solid || '#').indexOf(at(x, y)) >= 0; },
        /** Every tile: each((ch, x, y) => …) with the tile's middle. */
        each: function (f) { rows.forEach(function (r, j) { r.forEach(function (ch, i) { if (ch !== ' ') f(ch, (i + .5) * tile, (j + .5) * tile); }); }); } }; },
      /** Move by velocity and stop at solid tiles. Sets e.ground, e.wall (-1 or 1) and e.roof. */
      move: function (e, dt, m) {
        e.ground = e.roof = false; e.wall = 0;
        var go = function (axis, by) {
          var half = (axis === 'x' ? e.w : e.h) / 2, other = (axis === 'x' ? e.h : e.w) / 2 - .5, left = Math.abs(by), dir = by < 0 ? -1 : 1;
          while (left > 0) {
            var step = Math.min(left, m.tile / 2); left -= step; e[axis] += step * dir;
            var front = e[axis] + half * dir, n = Math.max(1, Math.ceil(other * 2 / (m.tile * .9)));
            for (var i = 0; i <= n; i++) { var s = lerp(-other, other, i / n), hx = axis === 'x' ? front : e.x + s, hy = axis === 'x' ? e.y + s : front; if (m.solid(hx, hy)) { var line = Math.floor(front / m.tile) * m.tile; e[axis] = dir > 0 ? line - half - .01 : line + m.tile + half + .01; return dir; } }
          }
          return 0;
        };
        if (e.vx) { e.wall = go('x', e.vx * dt); if (e.wall) e.vx = 0; }
        var v = go('y', e.vy * dt); if (v > 0) { e.ground = true; e.vy = 0; } else if (v < 0) { e.roof = true; e.vy = 0; }
      },
      /** Keep a thing in view, inside the map's edges. */
      follow: function (e, m, ease) { var k = ease || .12, x = e.x - g.w / 2, y = e.y - g.h / 2; if (m) { x = m.w > g.w ? clamp(x, 0, m.w - g.w) : (m.w - g.w) / 2; y = m.h > g.h ? clamp(y, 0, m.h - g.h) : (m.h - g.h) / 2; } g.camera.x = lerp(g.camera.x, x, k); g.camera.y = lerp(g.camera.y, y, k); }
    };

    function show(title, text, big, go, alt) {
      panel.replaceChildren(el('h1', '', title)); if (big != null) panel.append(el('div', 'arc-big', big)); if (text) panel.append(el('p', '', text));
      var b = el('button', 'arc-go', go[0]); b.type = 'button'; b.onclick = function () { sfx.play('click'); go[1](); }; panel.append(b);
      if (alt) { var a = el('button', 'arc-alt', alt[0]); a.type = 'button'; a.onclick = alt[1]; panel.append(a); }
      panel.hidden = false; pads.hidden = pause.hidden = true; b.focus({ preventScroll: true });
    }
    function clear() { g.things = []; bits = []; tags = []; timers = []; g.t = g.score = 0; g.level = 1; g.lives = o.lives == null ? 1 : o.lives; g.player = null; g.camera.x = g.camera.y = shakeBy = flashBy = stop = left = 0; edge = {}; g.pointer.tapped = false; g.info(''); }
    function play() { clear(); if (o.setup) o.setup(g); resume(); }
    function resume() { g.screen = 'play'; panel.hidden = true; pads.hidden = pause.hidden = false; for (var k in held) held[k] = false; edge = {}; last = 0; sfx.wake(); }
    function hold() { if (g.screen !== 'play') return; g.screen = 'pause'; show('Paused', '', null, ['Resume', resume], ['Start over', play]); }
    function end(title, sound) {
      if (g.screen !== 'play') return;
      var record = g.score > g.best; if (record) { g.best = g.score; try { localStorage.setItem(bestKey, g.best); } catch (e) {} }
      g.screen = 'over'; sfx.play(sound); try { window.haptics && window.haptics.notify(sound === 'win' ? 'success' : 'error'); } catch (e) {}
      setTimeout(function () { if (g.screen === 'over') show(title, record ? 'New best!' : 'Best ' + g.best, g.score, ['Play again', play]); }, reduce ? 0 : 550);
    }

    /* input */
    var KEYS = { ArrowLeft: 'left', KeyA: 'left', ArrowRight: 'right', KeyD: 'right', ArrowUp: 'up', KeyW: 'up', ArrowDown: 'down', KeyS: 'down', Space: 'a', KeyZ: 'a', KeyJ: 'a', Enter: 'a', KeyX: 'b', KeyK: 'b', ShiftLeft: 'b' };
    function press(k, on) { if (on && !held[k]) edge[k] = true; held[k] = on; }
    addEventListener('keydown', function (e) {
      if (e.code === 'Escape' || e.code === 'KeyP') { if (g.screen === 'play') hold(); else if (g.screen === 'pause') resume(); return; }
      if (e.code === 'KeyM') return setMute(!sfx.muted());
      var k = KEYS[e.code]; if (!k || g.screen !== 'play') return; e.preventDefault(); if (!e.repeat) press(k, true);
    });
    addEventListener('keyup', function (e) { var k = KEYS[e.code]; if (k) press(k, false); });
    var origin = null, mode = o.controls || 'stick';
    function at(e) { var r = cv.getBoundingClientRect(); return { x: (e.clientX - r.left) / scale, y: (e.clientY - r.top) / scale }; }
    cv.addEventListener('pointerdown', function (e) {
      if (g.screen !== 'play') return; if (e.cancelable) e.preventDefault(); try { cv.setPointerCapture(e.pointerId); } catch (x) {}
      var p = at(e); origin = { x: p.x, y: p.y, id: e.pointerId, t: performance.now() }; Object.assign(g.pointer, p, { down: true, tapped: true, dx: 0, dy: 0 }); if (mode !== 'pads') press('a', true);
    });
    addEventListener('pointermove', function (e) { var p = at(e); if (origin && e.pointerId === origin.id) { g.pointer.dx += p.x - g.pointer.x; g.pointer.dy += p.y - g.pointer.y; } if (!origin || e.pointerId === origin.id) { g.pointer.x = p.x; g.pointer.y = p.y; } });
    function lift(e) {
      if (!origin || e.pointerId !== origin.id) return;
      var dx = g.pointer.x - origin.x, dy = g.pointer.y - origin.y;
      if (Math.max(Math.abs(dx), Math.abs(dy)) > 24 && performance.now() - origin.t < 500) { g.swipe = Math.abs(dx) > Math.abs(dy) ? (dx > 0 ? 'right' : 'left') : (dy > 0 ? 'down' : 'up'); if (mode === 'swipe') edge[g.swipe] = true; }
      origin = null; g.pointer.down = false; if (mode !== 'pads') press('a', false);
    }
    addEventListener('pointerup', lift); addEventListener('pointercancel', lift);
    function pad(k, label, name) { var b = el('button', 'arc-pad', label); b.type = 'button'; b.setAttribute('aria-label', name); var on = function (v) { return function (e) { if (e.cancelable) e.preventDefault(); press(k, v); b.classList.toggle('on', v); }; }; b.addEventListener('pointerdown', on(true)); ['pointerup', 'pointercancel', 'pointerleave'].forEach(function (t) { b.addEventListener(t, on(false)); }); return b; }
    if (mode === 'pads') { var l = el('div'), r = el('div'); l.append(pad('left', '\u2039', 'Left'), pad('right', '\u203a', 'Right')); if (o.buttons !== 1) r.append(pad('b', 'B', o.b || 'B')); r.append(pad('a', 'A', o.a || 'A')); pads.append(l, r); }
    function setMute(v) { sfx.muted(v); glyph(mute, v ? 'off' : 'on'); mute.setAttribute('aria-label', v ? 'Turn sound on' : 'Turn sound off'); }
    mute.onclick = function () { setMute(!sfx.muted()); }; setMute(sfx.muted()); pause.onclick = hold;
    document.addEventListener('visibilitychange', function () { if (document.hidden) hold(); }); addEventListener('blur', function () { for (var k in held) held[k] = false; });

    /* The width × height you ask for is always visible; longer screens see more. */
    function fit() {
      var w = root.clientWidth || innerWidth, h = root.clientHeight || innerHeight, d = Math.min(3, devicePixelRatio || 1);
      var bw = Math.max(1, Math.round(w * d)), bh = Math.max(1, Math.round(h * d)); if (cv.width !== bw || cv.height !== bh) { cv.width = bw; cv.height = bh; }
      scale = Math.min(w / W, h / H) || 1; g.w = w / scale; g.h = h / scale; if (o.resize) o.resize(g);
    }
    addEventListener('resize', fit); fit();

    function step(dt) {
      if (stop > 0) { stop -= dt; return; }
      g.t += dt;
      var x = (held.right ? 1 : 0) - (held.left ? 1 : 0), y = (held.down ? 1 : 0) - (held.up ? 1 : 0);
      if (!x && !y && mode === 'stick' && origin) { x = clamp((g.pointer.x - origin.x) / 46, -1, 1); y = clamp((g.pointer.y - origin.y) / 46, -1, 1); }
      g.stick.x = x; g.stick.y = y;
      for (var i = 0; i < timers.length; i++) { var t = timers[i]; if (t.off || g.t < t.at) continue; if (t.each) t.at += t.each; else t.off = true; t.fn(); }
      if (timers.some(function (t) { return t.off; })) timers = timers.filter(function (t) { return !t.off; });
      g.things.forEach(function (e) { e.t += dt; if (e.update) e.update(e, dt, g); });
      if (o.update) o.update(g, dt);
      g.things = g.things.filter(function (e) { return !e.dead; });
      edge = {}; g.swipe = ''; g.pointer.tapped = false; g.pointer.dx = g.pointer.dy = 0;
    }
    function effects(dt) {
      for (var i = bits.length; i--;) { var b = bits[i]; b.life -= b.fade * dt; if (b.life <= 0) { bits[i] = bits[bits.length - 1]; bits.pop(); continue; } b.vy += b.g * dt; b.x += b.vx * dt; b.y += b.vy * dt; b.vx *= .985; b.vy *= .985; }
      for (i = tags.length; i--;) { tags[i].life -= dt * 1.3; tags[i].y -= 42 * dt; if (tags[i].life <= 0) tags.splice(i, 1); }
      shakeBy = shakeBy > .3 ? shakeBy * Math.pow(.0015, dt) : 0; flashBy = Math.max(0, flashBy - dt * 2.2);
    }
    function draw() {
      var k = cv.width / (g.w || 1);
      c.setTransform(k, 0, 0, k, 0, 0); c.clearRect(0, 0, g.w, g.h);
      if (o.backdrop) { c.save(); o.backdrop(g, c); c.restore(); }
      c.save(); c.translate(-g.camera.x + (Math.random() - .5) * shakeBy, -g.camera.y + (Math.random() - .5) * shakeBy);
      if (o.draw) o.draw(g, c);
      g.things.forEach(function (e) { if (!e.draw) return; c.save(); c.translate(e.x, e.y); e.draw(c, e, g); c.restore(); });
      bits.forEach(function (b) { c.globalAlpha = Math.max(0, b.life); c.fillStyle = b.color; c.fillRect(b.x - b.size / 2, b.y - b.size / 2, b.size, b.size); });
      c.textAlign = 'center'; c.font = '800 20px ui-rounded, system-ui, sans-serif';
      tags.forEach(function (t) { c.globalAlpha = clamp(t.life * 2, 0, 1); c.fillStyle = t.color; c.fillText(t.s, t.x, t.y); });
      c.restore();
      if (flashBy > 0) { c.globalAlpha = flashBy; c.fillStyle = flashIs; c.fillRect(0, 0, g.w, g.h); c.globalAlpha = 1; }
      var s = String(g.score); if (score.textContent !== s) score.textContent = s;
    }
    function frame(now) {
      requestAnimationFrame(frame);
      var dt = last ? Math.min(.1, (now - last) / 1000) : 0; last = now;
      // A fixed step: the game plays the same at 60 and 120 frames a second.
      if (g.screen === 'play') { left += dt; for (var n = 0; left >= 1 / 60 && n < 6 && g.screen === 'play'; n++) { left -= 1 / 60; step(1 / 60); } if (left > .1) left = 0; }
      effects(dt); draw();
    }
    window.gameState = function () { var p = g.player || {}; return Object.assign({ screen: g.screen, score: g.score, lives: g.lives, level: g.level, x: Math.round(p.x || 0), y: Math.round(p.y || 0) }, o.state ? o.state(g) : {}); };
    clear(); if (o.setup) o.setup(g);
    show(o.title || 'Play', o.how || '', null, ['Play', play]);
    requestAnimationFrame(frame);
    return g;
  }

  /** Pixel art from text: sprite(['.11.', '1221'], { 1: '#fff', 2: '#f55' }, 3).draw(ctx, x, y, { flip, angle, size }) — centred on x, y. */
  function sprite(rows, colors, px) {
    px = px || 1;
    var cv = document.createElement('canvas'), w = Math.max.apply(null, rows.map(function (r) { return r.length; })), c; cv.width = w; cv.height = rows.length; c = cv.getContext('2d');
    rows.forEach(function (r, y) { for (var x = 0; x < r.length; x++) if (colors[r[x]]) { c.fillStyle = colors[r[x]]; c.fillRect(x, y, 1, 1); } });
    return { w: w * px, h: rows.length * px, image: cv, draw: function (ctx, x, y, o) { o = o || {}; var s = px * (o.size || 1); ctx.save(); ctx.imageSmoothingEnabled = false; ctx.translate(x, y); if (o.angle) ctx.rotate(o.angle); if (o.flip) ctx.scale(-1, 1); if (o.alpha != null) ctx.globalAlpha *= o.alpha; ctx.drawImage(cv, -w * s / 2, -rows.length * s / 2, w * s, rows.length * s); ctx.restore(); } };
  }

  window.Arcade = { start: start, sprite: sprite, clamp: clamp, lerp: lerp };
})();
