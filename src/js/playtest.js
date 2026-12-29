// Ask the running preview to try itself (the probe is injected by preview.rs),
// and put what it found into words.

const running = new Map();   // iframe -> the run in progress

/** Resolves with the report, or null when the page never answered. The frame is
 *  reloaded afterwards, so the user gets their app back as it was. */
export function runPlaytest(iframe, { timeout = 20000 } = {}) {
  if (!iframe?.contentWindow) return Promise.resolve(null);
  if (running.has(iframe)) return running.get(iframe);
  const p = new Promise(resolve => {
    const finish = report => {
      clearTimeout(timer);
      window.removeEventListener('message', hear);
      running.delete(iframe);
      if (report) { const src = iframe.src; iframe.src = src; }
      resolve(report);
    };
    const hear = e => {
      if (e.source !== iframe.contentWindow || e.data?.__vibe !== 1 || e.data.type !== 'playtest') return;
      finish(e.data.payload);
    };
    const timer = setTimeout(() => finish(null), timeout);
    window.addEventListener('message', hear);
    iframe.contentWindow.postMessage({ __vibeCmd: 'playtest' }, '*');
  });
  running.set(iframe, p);
  return p;
}

const some = list => list.slice(0, 6).map(s => `"${s}"`).join(', ') + (list.length > 6 ? ` and ${list.length - 6} more` : '');

/** Findings as short lines, worst first. Empty means nothing was wrong. */
export function findings(r) {
  if (!r || r.failed) return [];
  const out = r.errors.map(e => ({ bad: true, text: `Error when ${e.after}: ${e.message}` }));
  if (r.canvas?.blank) out.push({ bad: false, text: 'The game canvas is one flat colour: nothing was drawn on it.' });
  else if (r.canvas && !r.canvas.responded) out.push({ bad: false, text: 'The game did not react to arrow keys, WASD, space or touch.' });
  if (r.dead.length) out.push({ bad: false, text: `Did nothing when tapped: ${some(r.dead)}.` });
  if (r.small?.length) out.push({ bad: false, text: `Too small for a thumb (under 44 pt): ${some(r.small)}.` });
  if (r.tiny) out.push({ bad: false, text: `${r.tiny} piece${r.tiny === 1 ? '' : 's'} of text under 11 px.` });
  if (r.notes.some(n => n.includes('sideways'))) out.push({ bad: false, text: 'The page scrolls sideways: it is wider than the screen.' });
  return out;
}

/** One line for a status or a card. */
export function summary(r) {
  if (!r) return 'The preview did not answer.';
  if (r.failed) return `The playtest itself failed: ${r.failed}`;
  const f = findings(r);
  const did = `${r.tried} control${r.tried === 1 ? '' : 's'} tapped${r.canvas ? ', game input tried' : ''}`;
  return f.length ? `${did} — ${f.length} problem${f.length === 1 ? '' : 's'}` : `${did} — no problems found`;
}

/** A repair request for the problems that are not already runtime errors. */
export function fixPrompt(r) {
  return 'A playtest of the running app found these problems. Fix each one, and keep everything else as it is.\n'
    + findings(r).map(f => `- ${f.text}`).join('\n');
}
