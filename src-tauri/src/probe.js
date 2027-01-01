// The playtest probe, injected after the runtime shim. It does nothing until the
// app asks: then it taps what is on screen, presses game keys, and reports what
// broke or did nothing. Errors it provokes also reach the app through the shim.
(function(){
  if (window.__vibeProbe) return; window.__vibeProbe = 1;

  // Which kind of context each canvas got. Asking later would create one.
  var getContext = HTMLCanvasElement.prototype.getContext;
  HTMLCanvasElement.prototype.getContext = function(kind){
    var c = getContext.apply(this, arguments);
    if (c && !this.__vibeCtx) this.__vibeCtx = String(kind);
    return c;
  };

  var effects = 0;
  var bump = function(){ effects++; };
  var sleep = function(ms){ return new Promise(function(r){ setTimeout(r, ms); }); };

  // Things a tap can do that leave no trace in the page.
  function watchEffects(){
    var wrap = function(obj, name, impl){
      if (!obj || !obj[name]) return;
      var orig = obj[name];
      obj[name] = impl ? function(){ bump(); return impl.apply(this, arguments); }
                       : function(){ bump(); return orig.apply(this, arguments); };
    };
    // Dialogs would stop the run; opening a window would leave the preview.
    wrap(window, 'alert', function(){});
    wrap(window, 'confirm', function(){ return false; });
    wrap(window, 'prompt', function(){ return null; });
    wrap(window, 'open', function(){ return null; });
    wrap(window, 'print', function(){});
    wrap(window.HTMLMediaElement && HTMLMediaElement.prototype, 'play');
    wrap(window.AudioScheduledSourceNode && AudioScheduledSourceNode.prototype, 'start');
    wrap(navigator, 'vibrate');
    if (window.haptics) { wrap(window.haptics, 'impact'); wrap(window.haptics, 'selection'); wrap(window.haptics, 'notify'); }
    // A tap must not send anything for real. Writes to other hosts never leave.
    var outside = function(url){
      try { var u = new URL(url, location.href); return /^https?:$/.test(u.protocol) && u.host !== location.host; }
      catch(e){ return false; }
    };
    var f = window.fetch;
    if (f) window.fetch = function(input, init){
      bump();
      var url = typeof input === 'string' ? input : (input && input.url) || String(input);
      var method = String((init && init.method) || (input && input.method) || 'GET').toUpperCase();
      if (method !== 'GET' && method !== 'HEAD' && outside(url)) return new Promise(function(){});
      return f.apply(this, arguments);
    };
    var open = XMLHttpRequest.prototype.open, send = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.open = function(m, u){
      this.__held = !/^(GET|HEAD)$/i.test(m) && outside(u); return open.apply(this, arguments);
    };
    XMLHttpRequest.prototype.send = function(){ bump(); if (!this.__held) return send.apply(this, arguments); };
    if (navigator.sendBeacon) navigator.sendBeacon = function(){ bump(); return true; };
    window.addEventListener('submit', function(e){ bump(); e.preventDefault(); }, true);
    window.addEventListener('hashchange', bump);
  }

  function canvases(){ return [].slice.call(document.querySelectorAll('canvas')); }
  function webgl(){ return canvases().some(function(c){ return /webgl|webgpu|bitmap/.test(c.__vibeCtx || ''); }); }
  function pixels(){
    return canvases().filter(function(c){ return c.__vibeCtx === '2d' && c.width && c.height; }).map(function(c){
      try {
        var t = document.createElement('canvas'); t.width = t.height = 48;
        var x = getContext.call(t, '2d'); x.drawImage(c, 0, 0, 48, 48);
        var d = x.getImageData(0, 0, 48, 48).data, h = 0;
        for (var i = 0; i < d.length; i += 3) h = (h * 31 + d[i]) | 0;
        return h;
      } catch(e){ return 0; }
    }).join(',');
  }
  // Every pixel the same: the game is running but has drawn nothing.
  function flat(c){
    if (c.__vibeCtx !== '2d' || !c.width || !c.height) return false;
    try {
      var d = new Uint32Array(c.getContext('2d').getImageData(0, 0, c.width, c.height).data.buffer);
      for (var i = 1; i < d.length; i++) if (d[i] !== d[0]) return false;
      return true;
    } catch(e){ return false; }
  }
  // A game may expose window.gameState (a value or a function). It says far
  // more about whether input did anything than pixels do, and works for 3D.
  function game(){
    try {
      var g = typeof window.gameState === 'function' ? window.gameState() : window.gameState;
      return g === undefined ? null : JSON.stringify(g);
    } catch(e){ return null; }
  }
  // What a thumb and an eye would struggle with.
  function layout(){
    var small = [], tiny = 0;
    [].forEach.call(document.querySelectorAll('button,[role=button],[role=tab],input[type=button],input[type=submit]'), function(n){
      var r = n.getBoundingClientRect();
      if (visible(n) && (r.width < 43 || r.height < 43)) small.push(label(n));
    });
    [].forEach.call(document.querySelectorAll('body *'), function(n){
      var own = [].some.call(n.childNodes, function(c){ return c.nodeType === 3 && c.textContent.trim().length > 1; });
      if (own && parseFloat(getComputedStyle(n).fontSize) < 11 && visible(n)) tiny++;
    });
    return {small: small.slice(0, 12), tiny: tiny};
  }
  function stored(){ try { return JSON.stringify(localStorage) + JSON.stringify(sessionStorage); } catch(e){ return ''; } }
  function fields(){
    return [].map.call(document.querySelectorAll('input,select,textarea'), function(n){ return n.value + (n.checked ? '*' : ''); }).join('|');
  }
  function state(){ return [effects, location.hash, stored(), fields(), pixels(), window.scrollX, window.scrollY].join('~'); }

  function visible(n){
    var r = n.getBoundingClientRect();
    if (r.width < 4 || r.height < 4 || r.right <= 0 || r.left >= innerWidth) return false;
    var s = getComputedStyle(n);
    if (s.visibility === 'hidden' || s.pointerEvents === 'none' || +s.opacity === 0) return false;
    // Covered by something else (a modal, another screen): a finger can't reach it.
    var x = Math.min(innerWidth - 1, Math.max(0, r.left + r.width / 2)), y = r.top + r.height / 2;
    if (y < 0 || y >= innerHeight) return true;
    var top = document.elementFromPoint(x, y);
    return !top || top === n || n.contains(top) || top.contains(n);
  }
  var SELECTOR = 'button,[role=button],[role=tab],[role=switch],input[type=button],input[type=submit],input[type=checkbox],input[type=radio],summary,a[href],[onclick],[data-action],[data-tab],[data-screen]';
  var RISKY = /\b(delete|remove|reset|erase|wipe|clear all|sign ?out|log ?out|buy|purchase|pay|checkout|subscribe)\b/i;
  var FIRST = /\b(start|play|begin|new game|continue|enter|go)\b/i;

  function label(n){
    var t = (n.getAttribute('aria-label') || n.innerText || n.value || n.title || n.id || '').replace(/\s+/g, ' ').trim();
    return (t || n.tagName.toLowerCase() + (n.className && typeof n.className === 'string' ? '.' + n.className.trim().split(/\s+/)[0] : '')).slice(0, 48);
  }
  function key(n){ return n.tagName + '|' + n.id + '|' + n.className + '|' + label(n); }
  // A link that would replace the page ends the run, so it is left alone.
  function leaves(n){
    if (n.tagName !== 'A') return false;
    var h = n.getAttribute('href') || '';
    return !(h === '' || h.charAt(0) === '#' || /^javascript:/i.test(h));
  }

  function pointer(n, type, x, y){
    var C = /^pointer/.test(type) && window.PointerEvent ? PointerEvent : MouseEvent;
    n.dispatchEvent(new C(type, {bubbles: true, cancelable: true, clientX: x, clientY: y, pointerId: 1, isPrimary: true, button: 0}));
  }
  function touch(n, type, x, y){
    try {
      var t = new Touch({identifier: 1, target: n, clientX: x, clientY: y});
      n.dispatchEvent(new TouchEvent(type, {bubbles: true, cancelable: true, touches: type === 'touchend' ? [] : [t], changedTouches: [t]}));
    } catch(e){}
  }
  function tap(n){
    var r = n.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2;
    pointer(n, 'pointerdown', x, y); touch(n, 'touchstart', x, y); pointer(n, 'mousedown', x, y);
    pointer(n, 'pointerup', x, y); touch(n, 'touchend', x, y); pointer(n, 'mouseup', x, y);
    if (typeof n.click === 'function') n.click(); else pointer(n, 'click', x, y);
  }

  async function run(){
    var report = {tried: 0, controls: [], errors: [], dead: [], skipped: [], notes: [], canvas: null};
    var saved = {};
    try { saved = {l: Object.assign({}, localStorage), s: Object.assign({}, sessionStorage)}; } catch(e){}
    var during = 'loading';
    var note = function(m){
      m = String(m || 'Script error').slice(0, 300);
      if (report.errors.length < 12 && !report.errors.some(function(e){ return e.message === m; }))
        report.errors.push({message: m, after: during});
    };
    window.addEventListener('error', function(e){ if (e.message) note(e.message); }, true);
    window.addEventListener('unhandledrejection', function(e){ note((e.reason && e.reason.message) || e.reason); });
    watchEffects();

    var mutations = 0;
    var seen = new MutationObserver(function(list){ mutations += list.length; });
    seen.observe(document.documentElement, {subtree: true, childList: true, attributes: true, characterData: true});

    // Does the page change on its own? Then "nothing happened" can't be judged.
    var before = pixels(); mutations = 0;
    await sleep(500);
    var lively = mutations > 0 || pixels() !== before;
    var judgeDead = !lively && !webgl();
    if (!judgeDead) report.notes.push(lively ? 'The screen animates on its own, so silent buttons were not judged.'
                                             : 'A 3D canvas is on screen, so silent buttons were not judged.');

    var first = layout();
    report.small = first.small; report.tiny = first.tiny;

    var done = {}, end = Date.now() + 12000;
    while (report.tried < 30 && Date.now() < end) {
      var open = [].filter.call(document.querySelectorAll(SELECTOR), function(n){
        return !done[key(n)] && !n.disabled && visible(n);
      });
      if (!open.length) break;
      var n = open.filter(function(e){ return FIRST.test(label(e)); })[0] || open[0];
      done[key(n)] = 1;
      var name = label(n);
      if (RISKY.test(name) || leaves(n) || n.type === 'file') { report.skipped.push(name); continue; }
      report.tried++; report.controls.push(name);
      during = 'tapping "' + name + '"';
      try { n.scrollIntoView({block: 'nearest'}); } catch(e){}
      var was = state(); mutations = 0;
      var errorsWere = report.errors.length;
      try { tap(n); } catch(e){ note(e.message || e); }
      await sleep(130);
      var selected = n.getAttribute('aria-selected') === 'true' || /\b(active|selected|current)\b/.test(n.className);
      if (judgeDead && !selected && !mutations && state() === was && report.errors.length === errorsWere
          && !/^(checkbox|radio)$/.test(n.type || '')) report.dead.push(name);
    }

    var stage = canvases().filter(visible)[0];
    if (stage) {
      var start = pixels(), effectsWere = effects, gameWas = game();
      mutations = 0;
      var keys = [['ArrowUp','ArrowUp'],['ArrowRight','ArrowRight'],['ArrowDown','ArrowDown'],['ArrowLeft','ArrowLeft'],
                  [' ','Space'],['Enter','Enter'],['w','KeyW'],['d','KeyD'],['s','KeyS'],['a','KeyA']];
      for (var i = 0; i < keys.length; i++) {
        during = 'pressing ' + keys[i][1];
        var init = {key: keys[i][0], code: keys[i][1], bubbles: true, cancelable: true};
        (document.body || document).dispatchEvent(new KeyboardEvent('keydown', init));
        await sleep(90);
        (document.body || document).dispatchEvent(new KeyboardEvent('keyup', init));
      }
      during = 'touching the game';
      var r = stage.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2;
      pointer(stage, 'pointerdown', x, y); touch(stage, 'touchstart', x, y); pointer(stage, 'mousedown', x, y);
      for (var s = 1; s <= 4; s++) { pointer(stage, 'pointermove', x + s * 20, y); touch(stage, 'touchmove', x + s * 20, y); pointer(stage, 'mousemove', x + s * 20, y); await sleep(40); }
      pointer(stage, 'pointerup', x + 80, y); touch(stage, 'touchend', x + 80, y); pointer(stage, 'mouseup', x + 80, y); pointer(stage, 'click', x + 80, y);
      await sleep(200);
      var readable = stage.__vibeCtx === '2d';
      var acted = mutations > 0 || effects > effectsWere;
      report.canvas = {responded: gameWas !== null ? acted || game() !== gameWas
                                                   : !readable || lively || acted || pixels() !== start,
                       blank: flat(stage)};
    }

    if (document.scrollingElement && document.scrollingElement.scrollWidth > innerWidth + 2)
      report.notes.push('The page scrolls sideways: it is wider than the screen.');
    seen.disconnect();
    try {
      localStorage.clear(); sessionStorage.clear();
      Object.keys(saved.l || {}).forEach(function(k){ localStorage.setItem(k, saved.l[k]); });
      Object.keys(saved.s || {}).forEach(function(k){ sessionStorage.setItem(k, saved.s[k]); });
    } catch(e){}
    return report;
  }

  /* ---- does the first screen fit this size? ---- */

  // The nearest box that scrolls on this axis, the page itself included.
  function scroller(n, y){
    for (var p = n.parentElement; p && p !== document.documentElement; p = p.parentElement) {
      var o = getComputedStyle(p)[y ? 'overflowY' : 'overflowX'];
      if (/auto|scroll/.test(o) && (y ? p.scrollHeight > p.clientHeight + 1 : p.scrollWidth > p.clientWidth + 1)) return p;
    }
    var d = document.scrollingElement || document.documentElement;
    if (/hidden|clip/.test(getComputedStyle(document.body)[y ? 'overflowY' : 'overflowX'])) return null;
    return (y ? d.scrollHeight > innerHeight + 1 : d.scrollWidth > innerWidth + 1) ? d : null;
  }
  // [r, g, b, a] as 0-255 and 0-1. WebKit writes some colours as color(srgb …), in 0-1.
  function rgba(s){
    var n = (String(s).match(/-?[\d.]+(?:e-?\d+)?/g) || []).map(Number);
    if (/^color[(]srgb/.test(s)) return [n[0] * 255, n[1] * 255, n[2] * 255, n.length > 3 ? n[3] : 1];
    return /^rgb/.test(s) ? [n[0], n[1], n[2], n.length > 3 ? n[3] : 1] : null;
  }
  function light(c){
    var f = [0, 1, 2].map(function(i){ var v = c[i] / 255; return v <= .03928 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4); });
    return .2126 * f[0] + .7152 * f[1] + .0722 * f[2];
  }
  // How far text stands out from what is behind it, or null where that can't be
  // known: a picture, a gradient, glass, or something see-through.
  function contrast(n){
    var s = getComputedStyle(n), ink = rgba(s.color);
    if (!ink || ink[3] < 1 || s.webkitTextFillColor !== s.color || (s.textShadow && s.textShadow !== 'none')) return null;
    for (var p = n; p; p = p.parentElement) {
      var q = getComputedStyle(p);
      if (q.backgroundImage !== 'none' || +q.opacity < 1 || (q.backdropFilter && q.backdropFilter !== 'none') || q.mixBlendMode !== 'normal') return null;
      if (p !== n && q.position !== 'static' && p.querySelector(':scope > canvas, :scope > img, :scope > video')) return null;
      var bg = rgba(q.backgroundColor);
      if (!bg) return null;
      if (bg[3] >= 1) { var a = light(ink), b = light(bg); return (Math.max(a, b) + .05) / (Math.min(a, b) + .05); }
      if (bg[3] > 0) return null;
      if (q.position === 'fixed' || q.position === 'absolute') return null; // what it floats over is unknown
    }
    return null;
  }

  function fit(){
    var out = [], safe = window.__safeArea || {top: 0, right: 0, bottom: 0, left: 0};
    var say = function(kind, who, more){ if (out.length < 24 && !out.some(function(o){ return o.kind === kind && o.who === who; })) out.push({kind: kind, who: who, more: more || ''}); };
    var d = document.scrollingElement || document.documentElement;
    if (d.scrollWidth > innerWidth + 2 && !/hidden|clip/.test(getComputedStyle(document.body).overflowX + getComputedStyle(document.documentElement).overflowX)) {
      var wide = [].filter.call(document.body.querySelectorAll('*'), function(n){ return n.getBoundingClientRect().right > innerWidth + 2 && visible(n); });
      say('wide', wide.length ? label(wide[wide.length - 1]) : 'the page');
    }
    var modal = document.querySelector('dialog[open], [aria-modal="true"]');
    [].forEach.call(document.querySelectorAll(SELECTOR + ',input,select,textarea'), function(n){
      var r = n.getBoundingClientRect(), s = getComputedStyle(n);
      if (n.disabled || r.width < 8 || r.height < 8 || s.visibility === 'hidden' || +s.opacity === 0 || s.pointerEvents === 'none' || (modal && !modal.contains(n))) return;
      for (var p = n.parentElement; p; p = p.parentElement) { var o = getComputedStyle(p); if (+o.opacity === 0 || o.visibility === 'hidden') return; }
      var x = r.left + r.width / 2, y = r.top + r.height / 2, name = label(n);
      var sx = scroller(n, false), sy = scroller(n, true);
      // Parked beyond the edge on purpose (a closed drawer) is fully outside;
      // cut by the edge is not.
      if (((r.right > innerWidth + 3 && r.left < innerWidth - 4) || (r.left < -3 && r.right > 4)) && !sx) return say('off', name);
      if (((r.bottom > innerHeight + 3 && r.top < innerHeight - 4) || (r.top < -3 && r.bottom > 4)) && !sy) return say('off', name);
      if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) return;
      if (!sy && !sx) {
        var top = document.elementFromPoint(x, y);
        if (top && top !== n && !n.contains(top) && !top.contains(n) && !(top.control === n || (n.labels && [].some.call(n.labels, function(l){ return l.contains(top); })))) return say('covered', name, label(top));
      }
      if (r.top < safe.top - 6 && (!sy || sy.scrollTop === 0)) say('notch', name);
      else if (!sy && r.bottom > innerHeight - Math.min(safe.bottom, 14)) say('homebar', name);
      else if (safe.left && !sx && r.left < safe.left - 14 && r.width < innerWidth * .8) say('notch', name);
      else if (safe.right && !sx && r.right > innerWidth - safe.right + 14 && r.width < innerWidth * .8) say('notch', name);
      if (/^(BUTTON|A)$/.test(n.tagName) && s.textOverflow !== 'ellipsis' && n.scrollWidth > n.clientWidth + 2 && /hidden|clip/.test(s.overflowX)) say('cut', name);
    });
    [].forEach.call(document.body.querySelectorAll('*'), function(n){
      if (/^(SCRIPT|STYLE|OPTION|CANVAS|svg)$/i.test(n.tagName) || n.ownerSVGElement || n.disabled || n.closest('[disabled],[aria-disabled="true"]')) return;
      var own = [].some.call(n.childNodes, function(c){ return c.nodeType === 3 && c.textContent.trim().length > 1; });
      if (!own || !visible(n)) return;
      var c = contrast(n);
      if (c !== null && c < 3) say('faint', label(n), c.toFixed(1));
    });
    return out;
  }

  window.addEventListener('message', function(e){
    if (!e.data || e.data.__vibeCmd !== 'fit' || e.source !== parent) return;
    var items = null;
    try { items = fit(); } catch(x){}
    try { parent.postMessage({__vibe: 1, type: 'fit', payload: items, path: location.pathname}, '*'); } catch(x){}
  });

  var running = false;
  window.addEventListener('message', function(e){
    if (!e.data || e.data.__vibeCmd !== 'playtest' || e.source !== parent || running) return;
    running = true;
    var post = function(payload){
      try { parent.postMessage({__vibe: 1, type: 'playtest', payload: payload, path: location.pathname}, '*'); } catch(x){}
    };
    run().then(post, function(x){ post({failed: String((x && x.message) || x)}); });
  });
})();
