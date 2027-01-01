// VibeApp kit: the behaviour behind kit.css. A plain script, so it runs from a
// folder, a phone or a server alike. Everything is on window.Kit.
(function () {
  'use strict';
  var NS = 'http://www.w3.org/2000/svg';
  var $ = function (q, root) { return (root || document).querySelector(q); };
  var $$ = function (q, root) { return Array.prototype.slice.call((root || document).querySelectorAll(q)); };

  /** Kit.h('button', { class: 'btn', onclick: fn }, 'Save') — text is always text, never HTML. */
  function h(tag, props) {
    var el = document.createElement(tag);
    Object.keys(props || {}).forEach(function (k) {
      var v = props[k];
      if (v == null || v === false) return;
      if (k.slice(0, 2) === 'on' && typeof v === 'function') el.addEventListener(k.slice(2).toLowerCase(), v);
      else if (k === 'style' && typeof v === 'object') Object.keys(v).forEach(function (s) { if (s.slice(0, 2) === '--') el.style.setProperty(s, v[s]); else el.style[s] = v[s]; });
      else if (k === 'text') el.textContent = v;
      else if (k === 'value' || k === 'checked') el[k] = v;
      else el.setAttribute(k === 'className' ? 'class' : k, v === true ? '' : v);
    });
    add(el, Array.prototype.slice.call(arguments, 2));
    return el;
  }
  function add(el, kids) {
    kids.forEach(function (c) {
      if (Array.isArray(c)) add(el, c);
      else if (c != null && c !== false && c !== true) el.append(c.nodeType ? c : String(c));
    });
  }

  var ICONS = {
    home: 'M3 11l9-8 9 8M5.5 9.5V20h13V9.5M10 20v-6h4v6', search: 'M10.5 17a6.5 6.5 0 100-13 6.5 6.5 0 000 13zM15.5 15.5L21 21',
    plus: 'M12 5v14M5 12h14', check: 'M5 12.5l4.5 4.5L19 7.5', x: 'M6 6l12 12M18 6L6 18', minus: 'M5 12h14',
    gear: 'M12 15.2a3.2 3.2 0 100-6.4 3.2 3.2 0 000 6.4zM12 2.8v2.6M12 18.6v2.6M21.2 12h-2.6M5.4 12H2.8M18.5 5.5l-1.8 1.8M7.3 16.7l-1.8 1.8M18.5 18.5l-1.8-1.8M7.3 7.3L5.5 5.5',
    user: 'M12 12a4 4 0 100-8 4 4 0 000 8zM4.5 20.5c.8-3.8 3.7-5.5 7.5-5.5s6.7 1.7 7.5 5.5', heart: 'M12 20S4 15 4 9.3A4.3 4.3 0 0112 7a4.3 4.3 0 018 2.3C20 15 12 20 12 20z',
    star: 'M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.9-5.2-2.8-5.2 2.8 1-5.9L3.5 9.7l5.9-.8z', trash: 'M4.5 6.5h15M9 6.5V4h6v2.5M6.5 6.5l1 13.5h9l1-13.5M10.5 10.5v5.5M13.5 10.5v5.5',
    edit: 'M4 20l1-4.5L16.5 4l3.5 3.5L8.5 19zM14 6.5l3.5 3.5', calendar: 'M4 6h16v14H4zM4 10.5h16M8.5 3.5V7M15.5 3.5V7', clock: 'M12 21a9 9 0 100-18 9 9 0 000 18zM12 7v5.3l3.5 2',
    chart: 'M4 20h16M7 16.5v-5M12 16.5v-10M17 16.5v-7', list: 'M8.5 6.5H20M8.5 12H20M8.5 17.5H20M4.5 6.5h.01M4.5 12h.01M4.5 17.5h.01', bell: 'M6 16.5V11a6 6 0 0112 0v5.5l1.5 1.5h-15zM10 20.5h4',
    play: 'M7.5 4.5v15l12-7.5z', pause: 'M8.5 5v14M15.5 5v14', back: 'M14.5 5l-7 7 7 7', forward: 'M9.5 5l7 7-7 7', up: 'M5 14.5l7-7 7 7', down: 'M5 9.5l7 7 7-7',
    sun: 'M12 16.5a4.5 4.5 0 100-9 4.5 4.5 0 000 9zM12 2.5v2M12 19.5v2M21.5 12h-2M4.5 12h-2M18.7 5.3l-1.4 1.4M6.7 17.3l-1.4 1.4M18.7 18.7l-1.4-1.4M6.7 6.7L5.3 5.3', moon: 'M20 14.5A8.5 8.5 0 019.5 4a8.5 8.5 0 1010.5 10.5z',
    camera: 'M3.5 8h4L9 5.5h6L16.5 8h4v11h-17zM12 16.5a3.5 3.5 0 100-7 3.5 3.5 0 000 7z', image: 'M4 5h16v14H4zM4 16l4.5-4.5L13 16l2.5-2.5L20 18M15.5 9.5h.01', map: 'M12 21s6.5-6 6.5-11a6.5 6.5 0 00-13 0c0 5 6.5 11 6.5 11zM12 12.2a2.2 2.2 0 100-4.4 2.2 2.2 0 000 4.4z',
    bag: 'M5.5 8h13l1 12.5h-15zM8.5 8V7a3.5 3.5 0 017 0v1', book: 'M12 6.5C10 5 7 4.5 4 5v13.5c3-.5 6 0 8 1.5 2-1.5 5-2 8-1.5V5c-3-.5-6 0-8 1.5zM12 6.5V20', filter: 'M4 6h16M7 12h10M10 18h4', share: 'M12 15V3.5M7.5 7.5L12 3l4.5 4.5M5 12.5V20h14v-7.5',
    lock: 'M6 11h12v9.5H6zM8.5 11V8a3.5 3.5 0 017 0v3', music: 'M9 18V5.5l10-2V16M9 18a2.5 2.5 0 11-5 0 2.5 2.5 0 015 0zM19 16a2.5 2.5 0 11-5 0 2.5 2.5 0 015 0z', bolt: 'M13 2.5L5 13.5h6l-1 8 8-11h-6z', fire: 'M12 21c-4 0-6.5-2.6-6.5-6.2 0-3.3 2.3-5 3.5-7.8 1.3 1 2 2 2.2 3.3C13 8.5 13.3 6 12.5 3c3.5 2 6 6.5 6 11.3 0 4-2.5 6.7-6.5 6.7z',
    repeat: 'M4 11V9.5A3.5 3.5 0 017.5 6H20M16.5 2.5L20 6l-3.5 3.5M20 13v1.5a3.5 3.5 0 01-3.5 3.5H4M7.5 21.5L4 18l3.5-3.5', info: 'M12 21a9 9 0 100-18 9 9 0 000 18zM12 11v5.5M12 7.5h.01'
  };
  function icon(name, size) {
    var s = document.createElementNS(NS, 'svg'), p = document.createElementNS(NS, 'path');
    s.setAttribute('viewBox', '0 0 24 24'); s.setAttribute('class', 'icon'); s.setAttribute('aria-hidden', 'true');
    if (size) { s.style.width = s.style.height = size + 'px'; }
    p.setAttribute('d', ICONS[name] || ICONS.info); s.append(p);
    return s;
  }

  /** Kit.store('todos', { items: [] }) — saved on the device, and tells you when it changes. */
  function store(name, initial) {
    var key = 'kit:' + name, subs = [], state, timer;
    var plain = function (o) { return o && typeof o === 'object' && !Array.isArray(o); };
    try { state = JSON.parse(localStorage.getItem(key)); } catch (e) { state = null; }
    // New fields added in a later version of the app keep their starting value.
    if (state == null) state = JSON.parse(JSON.stringify(initial));
    else if (plain(initial) && plain(state)) state = Object.assign(JSON.parse(JSON.stringify(initial)), state);
    var save = function () { clearTimeout(timer); timer = 0; try { localStorage.setItem(key, JSON.stringify(state)); } catch (e) { toast('There is no room left to save on this device.'); } };
    addEventListener('pagehide', function () { if (timer) save(); });
    return {
      get: function () { return state; },
      /** set({ a: 1 }) merges; set(fn) lets fn change the state in place. */
      set: function (next) {
        if (typeof next === 'function') { var r = next(state); if (r !== undefined) state = r; }
        else state = plain(next) && plain(state) ? Object.assign({}, state, next) : next;
        clearTimeout(timer); timer = setTimeout(save, 60);
        subs.slice().forEach(function (f) { f(state); });
      },
      on: function (f) { subs.push(f); return function () { subs = subs.filter(function (x) { return x !== f; }); }; }
    };
  }

  /** Kit.view('#list', () => [nodes], store) — draws now, and again whenever a store changes. */
  function view(where, draw) {
    var root = typeof where === 'string' ? $(where) : where, stores = Array.prototype.slice.call(arguments, 2), queued = false;
    if (!root) throw new Error('Kit.view: nothing on the page matches ' + where);
    function paint() {
      queued = false;
      // Typing must survive a redraw: the same field gets its cursor back.
      var a = document.activeElement, id = a && root.contains(a) && (a.id || a.name), at = id && a.selectionStart, end = id && a.selectionEnd, top = root.scrollTop;
      var out = draw();
      root.replaceChildren(); add(root, [out]);
      root.scrollTop = top;
      if (id) {
        var b = document.getElementById(id) || root.querySelector('[name="' + id + '"]');
        if (b) { b.focus({ preventScroll: true }); try { if (at != null) b.setSelectionRange(at, end); } catch (e) {} }
      }
    }
    var later = function () { if (!queued) { queued = true; (document.hidden ? setTimeout : requestAnimationFrame)(paint); } };
    stores.forEach(function (s) { s.on(later); });
    paint();
    return later;
  }

  /** Show one <section class="screen" id="…">. Tab buttons use data-to="id". */
  function go(id) {
    var next = document.getElementById(id);
    if (!next || !next.classList.contains('screen')) return;
    $$('.screen').forEach(function (s) { s.classList.toggle('on', s === next); });
    $$('[data-to]').forEach(function (b) { if (b.dataset.to === id) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current'); });
    if (location.hash.slice(1) !== id) { try { history.replaceState(null, '', '#' + id); } catch (e) {} }
    document.dispatchEvent(new CustomEvent('screen', { detail: id }));
  }

  /** Kit.sheet({ title, body, actions: [{ label, kind, run }] }). A run that returns false keeps it open. */
  function sheet(o) {
    var d = h('dialog', { class: 'sheet', 'aria-label': o.title || 'Panel' });
    var close = function () { if (d.open) d.close(); };
    var acts = (o.actions || [{ label: 'Done', kind: 'primary' }]).map(function (a) {
      return h('button', { type: 'button', class: 'btn ' + (a.kind || ''), onclick: function () { if (!a.run || a.run() !== false) close(); } }, a.label);
    });
    d.append(h('div', { class: 'in' },
      h('div', { class: 'row' }, h('h2', { class: 'grow', text: o.title || '' }), h('button', { type: 'button', class: 'btn icon-only', 'aria-label': 'Close', onclick: close }, icon('x'))),
      o.text ? h('p', { class: 'muted', text: o.text }) : null, o.body || null, acts.length ? h('div', { class: 'acts' }, acts) : null));
    d.addEventListener('click', function (e) { if (e.target === d) close(); });
    d.addEventListener('close', function () { d.remove(); if (o.onclose) o.onclose(); });
    document.body.append(d);
    d.showModal();
    var first = d.querySelector('input, textarea, select') || d.querySelector('.acts .primary');
    if (first) first.focus();
    return { el: d, close: close };
  }
  function confirm(o) {
    o = typeof o === 'string' ? { title: o } : o;
    return new Promise(function (yes) {
      var said = false;
      sheet({ title: o.title, text: o.text, onclose: function () { yes(said); }, actions: [{ label: o.cancel || 'Cancel' }, { label: o.ok || 'OK', kind: o.danger ? 'danger' : 'primary', run: function () { said = true; } }] });
    });
  }
  /** Ask for one line of text. Resolves to it, or to null. */
  function ask(o) {
    o = typeof o === 'string' ? { title: o } : o;
    return new Promise(function (yes) {
      var said = null, s;
      var box = h('input', { class: 'input', value: o.value || '', placeholder: o.placeholder || '', type: o.type || 'text', inputmode: o.inputmode, 'aria-label': o.label || o.title, autocomplete: 'off' });
      var take = function () { var v = box.value.trim(); if (!v) { box.setAttribute('aria-invalid', 'true'); box.focus(); return false; } said = v; };
      box.addEventListener('keydown', function (e) { if (e.key === 'Enter' && take() !== false) s.close(); });
      s = sheet({ title: o.title, text: o.text, body: o.label ? h('label', { class: 'field' }, h('span', { text: o.label }), box) : box, onclose: function () { yes(said); }, actions: [{ label: o.cancel || 'Cancel' }, { label: o.ok || 'Save', kind: 'primary', run: take }] });
    });
  }
  /** Kit.toast('Deleted', { action: 'Undo', run: fn }) */
  function toast(text, o) {
    o = o || {};
    var host = $('.toasts') || document.body.appendChild(h('div', { class: 'toasts', role: 'status', 'aria-live': 'polite' }));
    var t = h('div', { class: 'toast' }, h('span', { text: text }), o.action ? h('button', { type: 'button', onclick: function () { t.remove(); o.run && o.run(); } }, o.action) : null);
    host.append(t);
    while (host.children.length > 2) host.firstChild.remove();
    setTimeout(function () { t.remove(); }, o.ms || (o.action ? 5000 : 2600));
  }

  function svg(tag, a) { var n = document.createElementNS(NS, tag); Object.keys(a).forEach(function (k) { n.setAttribute(k, a[k]); }); return n; }
  /** Kit.chart([3, 5, 2], { labels: ['M', 'T', 'W'], kind: 'bar' | 'line' }) */
  function chart(values, o) {
    o = o || {};
    var W = 320, H = o.height || 150, foot = o.labels ? 22 : 4, top = 8, n = values.length || 1;
    var max = Math.max.apply(null, values.concat([o.max || 0])) || 1, step = W / n, y = function (v) { return top + (H - foot - top) * (1 - Math.max(0, v) / max); };
    var s = svg('svg', { viewBox: '0 0 ' + W + ' ' + H, class: 'chart', role: 'img', 'aria-label': (o.title || 'Chart') + ': ' + values.map(function (v, i) { return (o.labels ? o.labels[i] + ' ' : '') + v; }).join(', ') });
    s.append(svg('line', { x1: 0, x2: W, y1: H - foot + .5, y2: H - foot + .5, stroke: 'var(--line)' }));
    if (o.kind === 'line') {
      var pts = values.map(function (v, i) { return [step * (i + .5), y(v)]; });
      s.append(svg('polyline', { points: pts.join(' '), fill: 'none', stroke: 'currentColor', 'stroke-width': 3, 'stroke-linejoin': 'round', 'stroke-linecap': 'round' }));
      pts.forEach(function (p) { s.append(svg('circle', { cx: p[0], cy: p[1], r: 4, fill: 'var(--surface)', stroke: 'currentColor', 'stroke-width': 2.5 })); });
    } else values.forEach(function (v, i) {
      var w = Math.min(34, step * .62), t = Math.min(y(v), H - foot - (v > 0 ? 3 : 0));
      s.append(svg('rect', { x: step * (i + .5) - w / 2, y: t, width: w, height: Math.max(0, H - foot - t), rx: Math.min(6, w / 2), fill: 'currentColor', opacity: o.now == null || o.now === i ? 1 : .38 }));
    });
    (o.labels || []).forEach(function (l, i) { var t = svg('text', { x: step * (i + .5), y: H - 4, 'text-anchor': 'middle' }); t.textContent = l; s.append(t); });
    return s;
  }
  /** Kit.ring(0.7, { label: '70%' }) */
  function ring(part, o) {
    o = o || {};
    var size = o.size || 92, r = size / 2 - 6, c = 2 * Math.PI * r, p = Math.max(0, Math.min(1, part || 0)), s = svg('svg', { width: size, height: size, viewBox: '0 0 ' + size + ' ' + size, 'aria-hidden': 'true' });
    var at = { cx: size / 2, cy: size / 2, r: r, fill: 'none', 'stroke-width': 9 };
    s.append(svg('circle', Object.assign({ stroke: 'var(--sunk)' }, at)), svg('circle', Object.assign({ stroke: o.color || 'var(--accent)', 'stroke-linecap': 'round', 'stroke-dasharray': c * p + ' ' + c, transform: 'rotate(-90 ' + size / 2 + ' ' + size / 2 + ')', opacity: p ? 1 : 0 }, at)));
    return h('span', { class: 'ring', role: 'img', 'aria-label': o.title || Math.round(p * 100) + '%' }, s, h('b', { text: o.label == null ? Math.round(p * 100) + '%' : o.label }));
  }

  var fmt = {
    num: function (n, digits) { return new Intl.NumberFormat(undefined, { maximumFractionDigits: digits == null ? 1 : digits }).format(n); },
    money: function (n, currency) { return new Intl.NumberFormat(undefined, { style: 'currency', currency: currency || 'USD' }).format(n); },
    date: function (d, o) { return new Intl.DateTimeFormat(undefined, o || { weekday: 'short', month: 'short', day: 'numeric' }).format(new Date(d)); },
    time: function (d) { return new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' }).format(new Date(d)); },
    /** The local calendar day, as 2027-01-31: a safe key for "once a day" data. */
    day: function (d) { d = d ? new Date(d) : new Date(); return d.getFullYear() + '-' + ('0' + (d.getMonth() + 1)).slice(-2) + '-' + ('0' + d.getDate()).slice(-2); }
  };

  var look = store('kit-theme', { theme: 'auto' });
  function theme(t) {
    if (t) look.set({ theme: t });
    t = look.get().theme;
    if (t === 'auto') document.documentElement.removeAttribute('data-theme'); else document.documentElement.setAttribute('data-theme', t);
    return t;
  }
  theme();

  function wire() {
    $$('[data-icon]').forEach(function (n) { if (!n.querySelector('.icon')) n.prepend(icon(n.dataset.icon)); });
    document.addEventListener('click', function (e) { var b = e.target.closest && e.target.closest('[data-to]'); if (b) go(b.dataset.to); });
    var all = $$('.screen');
    if (all.length) { var want = document.getElementById(location.hash.slice(1)); go((want && want.classList.contains('screen') ? want : $('.screen.on') || all[0]).id); }
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', wire); else wire();

  window.Kit = {
    $: $, $$: $$, h: h, icon: icon, icons: Object.keys(ICONS), store: store, view: view, go: go, sheet: sheet, confirm: confirm, ask: ask, toast: toast,
    chart: chart, ring: ring, fmt: fmt, theme: theme, id: function () { return Date.now().toString(36) + Math.random().toString(36).slice(2, 7); },
    haptic: function (k) { try { var x = window.haptics; if (!x) return; if (k === 'success' || k === 'error' || k === 'warning') x.notify(k); else if (k) x.impact(k); else x.selection(); } catch (e) {} }
  };
})();
