// Goals (a long run the app judges, not the model) and Runs (what every
// model call cost, and whether a run went in circles).

import { el, clear, call, guard, ok, err, toast, money, tokens, ago, latest,
         askText, askConfirm } from './api.js';
import { S, on, emit, refreshFiles } from './store.js';
import { PANELS, shell, emptyState, icon, playPreview } from './panels.js';
import { findings } from './playtest.js';

const reg = p => { PANELS.push(p); return p; };
const pct = n => n == null ? '—' : `${Math.round(n * 100)}%`;
const once = evt => new Promise(res => { const off = on(evt, d => { off(); res(d); }); });
const sleep = ms => new Promise(r => setTimeout(r, ms));

/* ========================================================================== */
/* Goals                                                                      */
/* ========================================================================== */

// The preview's blank-page check reports at 2.5 s; wait past it.
const SETTLE_MS = 3600;
const MAX_ROUNDS = 60;

const goalRun = { on: false, stop: false };

/** Send one brief and wait for its turn to end. Null if it never started. */
async function attempt(text) {
  const done = once('turn-done');
  const started = await new Promise(res => emit('send-text', { text, started: res }));
  return started ? done : null;
}

/** After a turn: let the preview load, and let any automatic repair finish. */
async function settle() {
  for (let i = 0; i < 4; i++) {
    await sleep(SETTLE_MS);
    if (!S.streaming) return;
    await once('turn-done');
  }
}

async function runGoals(id, paint) {
  if (S.pending || S.sandboxed) return err('Apply or discard the change waiting in Changes first. A goal run writes as it goes.');
  const mode = S.applyMode || S.settings.apply_mode || 'live';
  if (mode !== 'live') return err('Goal runs need the toolbar set to Live, so each attempt can be checked in the preview.');
  goalRun.on = true; goalRun.stop = false; paint();
  try {
    for (let round = 0; round < MAX_ROUNDS && !goalRun.stop; round++) {
      const brief = await call('goals_brief', { id });
      if (!brief) { ok('Every goal passes, or the rest are stuck. See the list.'); break; }
      const cap = Number(S.settings.budget_usd) || 0;
      const local = (S.models.find(m => m.id === S.settings.chat_model)?.route || '').startsWith('local');
      if (cap && (S.settings.session_cost || 0) >= cap && !local) { err('The budget is used up. The run stopped.'); break; }
      toast(`Goal ${brief.goal}: ${brief.title}`);
      const t = await attempt(brief.text);
      if (!t) { err('The attempt did not start. Check the chat for why.'); break; }
      if (goalRun.stop) break;
      await settle();
      let playNotes = [];
      if (S.settings.playtest !== false) {
        const report = await playPreview();
        // Long enough for an automatic repair to have started, if one will.
        await sleep(1500);
        // A repair the playtest set off has to land and load before judging.
        if (S.streaming) { await once('turn-done'); await settle(); }
        playNotes = findings(report).filter(f => !f.bad).map(f => f.text);
      }
      const evidence = {
        playNotes,
        incomplete: !!(t.incomplete || t.error),
        runtimeErrors: [...new Set(S.errors.map(e => String(e.message || '').slice(0, 300)))].slice(0, 20),
        blank: !!S.blank,
        opErrors: (t.opErrors || []).slice(0, 20),
      };
      const r = await call('goals_judge', { id, goal: brief.goal, evidence, model: S.settings.chat_model });
      if (r.restored) { await refreshFiles(); emit('reload'); }
      (r.verdict.passed ? ok : toast)(`Goal ${brief.goal} ${r.verdict.passed ? 'passes' : `did not pass: ${r.verdict.note}`}`);
      paint();
    }
  } catch (e) {
    err(String(e));
  } finally {
    goalRun.on = false; paint();
  }
}

reg({
  id: 'goals', label: 'Goals', icon: icon('trophy'), group: 1,
  mount(host) {
    const runBtn = el('button', { class: 'btn sm primary', text: 'Run' });
    const stopBtn = el('button', { class: 'btn sm', text: 'Stop' });
    const { root, body } = shell('Goals',
      'One request becomes a checklist. The app checks each goal in the preview; the model cannot mark its own work done.',
      [stopBtn, runBtn]);

    const paint = latest(async (stale) => {
      runBtn.disabled = goalRun.on || !S.project;
      stopBtn.disabled = !goalRun.on;
      if (!S.project) { clear(body); body.append(emptyState('trophy', 'Open a project first')); return; }
      const id = S.project.id;
      const b = await call('goals_get', { id }).catch(() => null);
      if (stale() || !b) return;
      clear(body);

      const ask = el('textarea', { class: 'field', rows: 3, placeholder: 'What should exist when this is finished? e.g. "A pocket pet game with feeding, a mood meter and saved progress"' });
      ask.value = b.request || '';
      body.append(el('div', { class: 'card' },
        el('h4', { text: 'Request' }), ask,
        el('div', { class: 'row', style: { marginTop: '8px' } },
          el('button', { class: 'btn sm', text: b.goals.length ? 'Plan again (replaces the list)' : 'Make the checklist',
            disabled: goalRun.on, onclick: async e => {
              if (b.goals.length && !await askConfirm('Replace the checklist?', { body: 'Progress on the current goals is dropped. The files are not touched.', confirm: 'Replace' })) return;
              e.target.disabled = true; e.target.textContent = 'Planning…';
              await guard(() => call('goals_plan', { id, request: ask.value, model: S.settings.chat_model }), 'Planning');
              paint();
            } }),
          el('span', { class: 'hint', text: 'Uses the model picked in the chat. Each goal is one round; three failed rounds stop that goal and put the files back.' }))));

      if (!b.goals.length) return;
      const passing = b.goals.filter(g => g.passes).length;
      body.append(el('div', { class: 'stat-grid', style: { margin: '12px 0' } },
        el('div', { class: 'stat' }, el('div', { class: 'sv', text: `${passing} / ${b.goals.length}` }), el('div', { class: 'sl', text: 'Goals passing' })),
        el('div', { class: 'stat' }, el('div', { class: 'sv', text: String(b.goals.filter(g => !g.passes && g.attempts >= 3).length) }), el('div', { class: 'sl', text: 'Stuck' })),
        el('div', { class: 'stat' }, el('div', { class: 'sv', text: String(b.checkpoints.length) }), el('div', { class: 'sl', text: 'Safe points' }))));

      const list = el('div', { class: 'card' }, el('h4', { text: 'Checklist' }));
      for (const g of b.goals) {
        const stuck = !g.passes && g.attempts >= 3;
        const state = g.passes ? el('span', { class: 'pill ok', text: 'passes' })
          : stuck ? el('span', { class: 'pill warn', text: 'stuck' })
          : el('span', { class: 'pill', text: g.attempts ? `try ${g.attempts + 1}` : 'to do' });
        list.append(el('div', { class: 'row engine-tool', style: { alignItems: 'flex-start' } },
          state,
          el('div', { class: 'grow' },
            el('b', { text: `${g.id}. ${g.title}` }),
            el('div', { class: 'hint', text: `Done when: ${g.done_when}` }),
            g.note ? el('div', { class: `note ${g.passes ? '' : 'warn'}`, text: g.note }) : null),
          el('div', { class: 'row' },
            el('button', { class: 'btn xs ghost', text: 'Edit', disabled: goalRun.on, onclick: async () => {
              const t = await askText('When is this goal done?', { value: g.done_when, help: 'Say what a person would do and see. Changing it starts the goal over.' });
              if (t == null) return;
              const next = b.goals.map(x => x.id === g.id ? { ...x, done_when: t } : x);
              await guard(() => call('goals_edit', { id, list: next }), 'Saving'); paint();
            } }),
            stuck || g.passes ? el('button', { class: 'btn xs ghost', text: g.passes ? 'Recheck' : 'Try again', disabled: goalRun.on,
              onclick: async () => { await guard(() => call('goals_retry', { id, goal: g.id }), 'Resetting'); paint(); } }) : null,
            el('button', { class: 'btn xs ghost', text: 'Remove', disabled: goalRun.on, onclick: async () => {
              await guard(() => call('goals_edit', { id, list: b.goals.filter(x => x.id !== g.id) }), 'Saving'); paint();
            } }))));
      }
      body.append(list);

      if (b.checkpoints.length) {
        const cps = el('div', { class: 'card' }, el('h4', { text: 'Safe points' }),
          el('p', { text: 'Taken only when a goal passes. Going back changes the files; the checklist keeps its history.' }));
        b.checkpoints.forEach((c, i) => cps.append(el('div', { class: 'row engine-tool' },
          el('div', { class: 'grow' }, el('b', { text: c.title }), el('span', { class: 'hint', text: `  ${ago(c.at)}` })),
          el('button', { class: 'btn xs', text: 'Go back here', disabled: goalRun.on, onclick: async () => {
            if (!await askConfirm(`Go back to "${c.title}"?`, { body: 'Files changed since then are put back. You can undo this from History.', confirm: 'Go back' })) return;
            if (await guard(() => call('goals_restore', { id, index: i }), 'Going back')) { await refreshFiles(); emit('reload'); paint(); }
          } }))));
        body.append(cps);
      }

      if (b.log.length) {
        const log = el('div', { class: 'card' }, el('h4', { text: 'Log' }));
        for (const l of b.log.slice(-25).reverse()) {
          log.append(el('div', { class: 'hint' }, el('b', { text: `${l.kind} ` }), el('span', { text: `${l.text} · ${ago(l.at)}` })));
        }
        body.append(log);
      }
    });

    runBtn.onclick = () => S.project && runGoals(S.project.id, paint);
    stopBtn.onclick = () => {
      goalRun.stop = true;
      if (S.streaming) call('chat_cancel', { stream: S.streaming }).catch(() => {});
      toast('Stopping after this step.');
    };
    on('project', paint);
    paint();
    host.append(root);
    return root;
  },
});

/* ========================================================================== */
/* Runs                                                                       */
/* ========================================================================== */

function spanTree(spans) {
  const kids = new Map();
  for (const s of spans) {
    if (!kids.has(s.parent)) kids.set(s.parent, []);
    kids.get(s.parent).push(s);
  }
  const ids = new Set(spans.map(s => s.id));
  const out = [];
  const walk = (s, depth) => { out.push([s, depth]); (kids.get(s.id) || []).forEach(c => walk(c, depth + 1)); };
  spans.filter(s => !ids.has(s.parent)).forEach(s => walk(s, 0));
  return out;
}

function showRun(host, id) {
  return guard(async () => {
    const r = await call('trace_get', { id });
    clear(host);
    if (!r) return host.append(el('p', { class: 'hint', text: 'That run is gone.' }));
    for (const [s, depth] of spanTree(r.spans)) {
      const u = s.usage || {};
      const line = el('details', { class: 'span-row', style: { marginLeft: `${depth * 16}px` } },
        el('summary', {},
          el('b', { text: s.name }), el('span', { class: 'pill', text: s.kind }),
          el('span', { class: 'hint', text:
            ` ${(s.ms / 1000).toFixed(1)}s · ${tokens(u.prompt_tokens || 0)} in`
            + (u.cached_tokens ? ` (${tokens(u.cached_tokens)} cached)` : '')
            + ` · ${tokens(u.completion_tokens || 0)} out`
            + (u.reasoning_tokens ? ` (${tokens(u.reasoning_tokens)} thinking)` : '')
            + (s.cost ? ` · ${money(s.cost)}` : '') + (s.ctx_chars ? ` · ${tokens(s.ctx_chars)} chars sent` : '') }),
          s.error ? el('span', { class: 'pill warn', text: 'error' }) : null),
        s.error ? el('div', { class: 'note warn', text: s.error }) : null,
        s.reasoning ? el('pre', { class: 'hint mono span-text', text: `Thinking${s.reasoning_len > s.reasoning.length ? ' (cut)' : ''}:\n${s.reasoning}` }) : null,
        s.text ? el('pre', { class: 'hint mono span-text', text: s.text + (s.text_len > s.text.length ? '\n… (cut for storage)' : '') }) : null);
      host.append(line);
    }
  }, 'Loading the run');
}

reg({
  id: 'runs', label: 'Runs', icon: icon('gauge'), group: 2,
  mount(host) {
    const clearBtn = el('button', { class: 'btn sm ghost', text: 'Clear' });
    const { root, body } = shell('Runs', 'Every model and tool call, what it cost, and warnings when a run goes in circles', [clearBtn]);

    const paint = latest(async (stale) => {
      const t = await call('trace_list', { project: S.project?.id || '' }).catch(() => null);
      if (stale() || !t) return;
      clear(body);
      const m = t.metrics;
      body.append(el('div', { class: 'stat-grid' },
        el('div', { class: 'stat' }, el('div', { class: 'sv', text: `${m.done} / ${m.runs}` }), el('div', { class: 'sl', text: 'Builds finished' })),
        el('div', { class: 'stat' }, el('div', { class: 'sv', text: m.per_done == null ? '—' : money(m.per_done) }), el('div', { class: 'sl', text: 'Cost per finished build' })),
        el('div', { class: 'stat' }, el('div', { class: 'sv', text: money(m.wasted || 0) }), el('div', { class: 'sl', text: 'Spent on failed builds' })),
        el('div', { class: 'stat' }, el('div', { class: 'sv', text: pct(m.first_try) }), el('div', { class: 'sl', text: 'Worked first time' })),
        el('div', { class: 'stat' }, el('div', { class: 'sv', text: pct(m.cache_hit) }), el('div', { class: 'sl', text: 'Prompt served from cache' }))));
      body.append(el('p', { class: 'hint', style: { margin: '8px 0 12px' }, text:
        'Cost per finished build counts everything spent, failed attempts included, divided by the builds that finished cleanly. '
        + 'Tool output is never stored here, and neither are keys.' }));

      if (!t.runs.length) { body.append(emptyState('gauge', 'No runs yet', 'Send a message and it appears here.')); return; }
      for (const r of t.runs) {
        const detail = el('div', { class: 'run-detail' });
        const bad = r.flags.filter(f => f.sev === 'high');
        const card = el('div', { class: 'card' },
          r.flags.length ? el('div', {}, ...r.flags.map(f => el('div', { class: `note ${f.sev === 'high' ? 'warn' : ''}` }, el('span', { html: icon('warn') }), el('span', { text: ` ${f.msg}` })))) : null,
          el('div', { class: 'row engine-tool' },
            el('span', { class: `pill ${r.outcome === 'done' ? 'ok' : r.outcome === 'running' ? '' : 'warn'}`, text: r.outcome }),
            el('div', { class: 'grow' },
              el('b', { text: r.title || r.kind }),
              el('div', { class: 'hint', text:
                `${r.kind} · ${ago(r.at)} · ${(r.ms / 1000).toFixed(0)}s · ${r.calls} model call${r.calls === 1 ? '' : 's'}`
                + (r.tools ? ` · ${r.tools} tool${r.tools === 1 ? '' : 's'}` : '')
                + ` · ${tokens(r.prompt_tokens)} in${r.cached_tokens ? ` (${tokens(r.cached_tokens)} cached)` : ''}`
                + ` · ${tokens(r.answer_tokens)} answer · ${tokens(r.reasoning_tokens)} thinking`
                + (r.cost ? ` · ${money(r.cost)}` : ' · free') }),
              r.detail ? el('div', { class: 'hint', text: r.detail }) : null),
            el('button', { class: 'btn xs', text: 'Open', onclick: e => {
              if (detail.childNodes.length) { clear(detail); e.target.textContent = 'Open'; return; }
              e.target.textContent = 'Close'; showRun(detail, r.id);
            } })),
          detail);
        if (bad.length) card.classList.add('flagged');
        body.append(card);
      }
    });

    clearBtn.onclick = async () => {
      if (!await askConfirm('Clear every run?', { body: 'Only the run history is removed. Usage totals and your projects are kept.', confirm: 'Clear' })) return;
      await guard(() => call('trace_clear'), 'Clearing'); paint();
    };
    on('project', paint);
    on('turn-done', () => setTimeout(paint, 300));
    paint();
    host.append(root);
    return root;
  },
});
