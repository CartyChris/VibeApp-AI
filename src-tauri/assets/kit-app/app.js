// A small working app to build on: a list that saves itself, a chart, settings.
(function () {
  'use strict';
  const { h, icon, fmt } = Kit;
  const db = Kit.store('app', { items: [], days: {}, goal: 3 });
  const today = () => fmt.day();

  function add() {
    Kit.ask({ title: 'Add something', placeholder: 'What needs doing?', ok: 'Add' }).then(text => {
      if (!text) return;
      db.set(s => { s.items.unshift({ id: Kit.id(), text, done: false }); });
      Kit.haptic('success');
    });
  }

  function toggle(item) {
    db.set(s => {
      const it = s.items.find(i => i.id === item.id);
      if (!it) return;
      it.done = !it.done;
      s.days[today()] = Math.max(0, (s.days[today()] || 0) + (it.done ? 1 : -1));
    });
    Kit.haptic('light');
  }

  function remove(item) {
    const at = db.get().items.findIndex(i => i.id === item.id);
    db.set(s => { s.items = s.items.filter(i => i.id !== item.id); });
    Kit.toast('Removed', { action: 'Undo', run: () => db.set(s => { s.items.splice(at, 0, item); }) });
  }

  Kit.view('#summary', () => {
    const { days, goal, items } = db.get();
    const done = days[today()] || 0;
    return h('div', { class: 'card row' },
      Kit.ring(done / goal, { label: `${done}/${goal}`, title: `${done} of ${goal} done today` }),
      h('div', { class: 'grow' },
        h('h2', { text: done >= goal ? 'Goal reached' : items.length ? 'Keep going' : 'A fresh start' }),
        h('p', { class: 'muted', text: fmt.date(new Date(), { weekday: 'long', month: 'long', day: 'numeric' }) })),
      h('button', { type: 'button', class: 'btn primary icon-only', 'aria-label': 'Add', onclick: add }, icon('plus')));
  }, db);

  Kit.view('#list', () => {
    const { items } = db.get();
    if (!items.length) {
      return h('div', { class: 'card empty' }, icon('list'), h('h2', { text: 'Nothing here yet' }),
        h('p', { text: 'Add your first one. It stays on this device.' }),
        h('button', { type: 'button', class: 'btn primary', onclick: add }, 'Add something'));
    }
    return h('ul', { class: 'list' }, items.map(item =>
      h('li', { class: 'item' + (item.done ? ' done' : '') },
        h('input', { type: 'checkbox', class: 'check', checked: item.done, 'aria-label': item.text, onchange: () => toggle(item) }),
        h('span', { class: 'what grow', text: item.text }),
        h('button', { type: 'button', class: 'btn plain icon-only', 'aria-label': `Remove ${item.text}`, onclick: () => remove(item) }, icon('trash')))));
  }, db);

  Kit.view('#stats', () => {
    const { days } = db.get();
    const week = Array.from({ length: 7 }, (_, i) => { const d = new Date(); d.setDate(d.getDate() - 6 + i); return d; });
    const counts = week.map(d => days[fmt.day(d)] || 0);
    const best = Math.max(0, ...Object.values(days));
    return h('div', { class: 'stack' },
      h('div', { class: 'grid' },
        h('div', { class: 'card stat' }, h('b', { text: fmt.num(counts.reduce((a, b) => a + b, 0)) }), h('span', { class: 'muted small', text: 'Done this week' })),
        h('div', { class: 'card stat' }, h('b', { text: fmt.num(best) }), h('span', { class: 'muted small', text: 'Best day' }))),
      h('div', { class: 'card stack' }, h('h2', { text: 'Last 7 days' }),
        Kit.chart(counts, { title: 'Done each day', labels: week.map(d => fmt.date(d, { weekday: 'narrow' })), now: 6, max: db.get().goal })));
  }, db);

  const seg = (now, options, pick) => h('div', { class: 'seg' }, options.map(([id, label]) =>
    h('button', { type: 'button', 'aria-pressed': String(now === id), onclick: () => pick(id) }, label)));

  const redraw = Kit.view('#options', () => h('div', { class: 'stack' },
    h('div', { class: 'card stack' }, h('h2', { text: 'Appearance' }),
      seg(Kit.theme(), [['auto', 'Auto'], ['light', 'Light'], ['dark', 'Dark']], t => { Kit.theme(t); redraw(); })),
    h('div', { class: 'card stack' }, h('h2', { text: 'Daily goal' }),
      seg(db.get().goal, [[1, '1'], [3, '3'], [5, '5'], [10, '10']], goal => db.set({ goal }))),
    h('button', { type: 'button', class: 'btn danger wide', onclick: async () => {
      if (await Kit.confirm({ title: 'Erase everything?', text: 'This removes your list and history from this device.', ok: 'Erase', danger: true })) {
        db.set({ items: [], days: {} });
        Kit.toast('Erased');
      }
    } }, 'Erase all data')), db);
})();
