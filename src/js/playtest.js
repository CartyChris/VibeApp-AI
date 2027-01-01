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

/** The sizes worth trying, from the devices the simulator knows: the smallest
 *  and largest phone, a phone on its side, and a tablet. */
export function fitSizes(devices, current) {
  const phones = devices.filter(d => d.family === 'iPhone').sort((a, b) => a.w * a.h - b.w * b.h);
  const tablet = devices.find(d => d.family === 'iPad');
  const big = phones[phones.length - 1];
  const turned = devices.find(d => d.id === current && phones.includes(d)) || big;
  const up = d => d && { name: d.name, w: d.w, h: d.h, safe: d.safe_p };
  return [up(phones[0]), up(big), turned && { name: `${turned.name} on its side`, w: turned.h, h: turned.w, safe: turned.safe_l }, up(tablet)]
    .filter(Boolean).filter((s, i, all) => all.findIndex(x => x.w === s.w && x.h === s.h) === i);
}

/** Copies of the app loaded out of sight. What they log is not the preview's. */
const offstage = new Set();
export const isOffstage = source => offstage.has(source);

/** Load the app at each size, out of sight, and ask it what does not fit. */
export async function checkFit(base, sizes, { settle = 900, timeout = 6000 } = {}) {
  const one = size => new Promise(resolve => {
    const [t, r, b, l] = size.safe || [0, 0, 0, 0];
    const box = document.createElement('div');
    box.setAttribute('aria-hidden', 'true');
    box.style.cssText = `position:fixed;left:-9999px;top:0;width:${size.w}px;height:${size.h}px;overflow:hidden;pointer-events:none`;
    const frame = document.createElement('iframe');
    frame.tabIndex = -1;
    frame.style.cssText = `width:${size.w}px;height:${size.h}px;border:0`;
    const finish = items => {
      clearTimeout(timer);
      window.removeEventListener('message', hear);
      offstage.delete(frame.contentWindow);
      box.remove();
      resolve({ name: size.name, items: items || [], answered: !!items });
    };
    const hear = e => {
      if (e.source === frame.contentWindow && e.data?.__vibe === 1 && e.data.type === 'fit') finish(e.data.payload);
    };
    const timer = setTimeout(() => finish(null), timeout);
    window.addEventListener('message', hear);
    frame.onload = () => setTimeout(() => frame.contentWindow?.postMessage({ __vibeCmd: 'fit' }, '*'), settle);
    frame.src = `${base}?sat=${t}&sar=${r}&sab=${b}&sal=${l}&fit=1`;
    box.append(frame);
    document.body.append(box);
    offstage.add(frame.contentWindow);
  });
  return Promise.all(sizes.map(one));
}

const FIT_WORDS = {
  wide: w => `The page is wider than the screen because of "${w}"`,
  off: w => `"${w}" runs off the edge and cannot be scrolled to`,
  covered: (w, by) => `"${w}" is covered by "${by}", so it cannot be tapped`,
  notch: w => `"${w}" sits under the status bar or camera cut-out`,
  homebar: w => `"${w}" sits under the home indicator`,
  cut: w => `The label "${w}" is cut off`,
  faint: (w, c) => `"${w}" is hard to read against its background (contrast ${c}, aim for 4.5)`,
};

/** One line per problem, naming every size it shows up at. */
function fitFindings(fit) {
  const seen = new Map();
  for (const size of fit || []) {
    for (const i of size.items) {
      const key = `${i.kind}|${i.who}`;
      if (!seen.has(key)) seen.set(key, { ...i, at: [] });
      seen.get(key).at.push(size.name);
    }
  }
  const all = (fit || []).filter(s => s.answered !== false).length;
  return [...seen.values()].slice(0, 10).map(i => ({ bad: false,
    text: `${FIT_WORDS[i.kind]?.(i.who, i.more) || i.who}${i.at.length === all ? '.' : `, on ${i.at.join(' and ')}.`}` }));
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
  const sizes = fitFindings(r.fit);
  out.push(...sizes);
  if (r.notes.some(n => n.includes('sideways')) && !sizes.some(s => s.text.startsWith('The page is wider'))) out.push({ bad: false, text: 'The page scrolls sideways: it is wider than the screen.' });
  return out;
}

/** How much of the size check really happened: a size that never answered is
 *  named, not counted as fine. It is no fault of the app's, so not a finding. */
function sizesSaid(fit) {
  if (!fit?.length) return '';
  const silent = fit.filter(s => s.answered === false).map(s => s.name);
  const done = fit.length - silent.length;
  return `, ${silent.length ? `${done} of ${fit.length}` : done} screen sizes checked`
    + (silent.length ? ` (no answer at ${silent.join(', ')})` : '');
}

/** One line for a status or a card. */
export function summary(r) {
  if (!r) return 'The preview did not answer.';
  if (r.failed) return `The playtest itself failed: ${r.failed}`;
  const f = findings(r);
  const did = `${r.tried} control${r.tried === 1 ? '' : 's'} tapped${r.canvas ? ', game input tried' : ''}${sizesSaid(r.fit)}`;
  return f.length ? `${did} — ${f.length} problem${f.length === 1 ? '' : 's'}` : `${did} — no problems found`;
}

/** A repair request for the problems that are not already runtime errors. */
export function fixPrompt(r) {
  return 'A playtest of the running app found these problems. Fix each one, and keep everything else as it is.\n'
    + findings(r).map(f => `- ${f.text}`).join('\n');
}
