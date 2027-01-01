// Lantern Run: a small complete game to build on. Steer the boat, gather the
// lights, miss the rocks. Gathering without a gap builds a chain.
(function () {
  'use strict';
  const INK = '#101a33', BOAT = { 1: '#f6e7c8', 2: '#c9743f', 3: '#8a4a2b', 4: '#ffd166' };
  const boat = Arcade.sprite([
    '....4....',
    '....1....',
    '...111...',
    '..11111..',
    '.1111111.',
    '....3....',
    '222222222',
    '.3333333.',
    '..33333..'
  ], BOAT, 4);

  Arcade.start({
    title: document.title,
    how: 'Drag anywhere or use the arrow keys. Gather the lights and miss the rocks.',
    width: 360, height: 640, lives: 3, background: INK, accent: '#ffd166', controls: 'stick',

    setup(g) {
      g.chain = 0;
      g.player = g.add('boat', { x: g.w / 2, y: g.h * .72, r: 15, safe: 0, draw: (c, me) => {
        if (me.safe > 0 && Math.floor(me.safe * 12) % 2) return;
        boat.draw(c, 0, 0, { angle: me.vx / 900 });
      } });
      g.stars = Array.from({ length: 60 }, () => ({ x: Math.random(), y: Math.random(), z: g.rand(.3, 1) }));
      const light = () => {
        g.add('light', { x: g.rand(28, g.w - 28), y: -20, r: 11, vy: g.rand(110, 150) + g.level * 9, draw: (c, me) => {
          const glow = 15 + Math.sin(me.t * 6) * 2;
          c.fillStyle = 'rgba(255, 209, 102, .22)'; c.beginPath(); c.arc(0, 0, glow + 7, 0, 7); c.fill();
          c.fillStyle = '#ffd166'; c.beginPath(); c.arc(0, 0, 8, 0, 7); c.fill();
        } });
        g.after(Math.max(.34, .8 - g.level * .04), light);
      };
      const rock = () => {
        const r = g.rand(15, 27);
        const edge = Array.from({ length: 8 }, (_, i) => { const a = i / 8 * 6.283, d = r * g.rand(.82, 1.12); return [Math.cos(a) * d, Math.sin(a) * d]; });
        g.add('rock', { x: g.rand(20, g.w - 20), y: -40, r: r * .9, vy: g.rand(120, 190) + g.level * 15, vx: g.rand(-22, 22), draw: (c, me) => {
          c.rotate(me.t * .5 * Math.sign(me.vx || 1));
          c.fillStyle = '#51618c'; c.beginPath(); edge.forEach(p => c.lineTo(p[0], p[1])); c.closePath(); c.fill();
          c.fillStyle = '#7284b4'; c.beginPath(); c.arc(-r * .22, -r * .25, r * .36, 0, 7); c.fill();
        } });
        g.after(Math.max(.28, 1.05 - g.level * .07), rock);
      };
      g.after(.3, light);
      g.after(1.6, rock);
      g.every(11, () => { g.level++; g.text('Faster!', g.w / 2, g.h * .35, '#9fd8ff'); g.sfx.play('power'); });
    },

    update(g, dt) {
      const p = g.player;
      // Speed eases toward the stick, which reads as weight on the water.
      p.vx = g.lerp(p.vx, g.stick.x * 330, .16);
      p.vy = g.lerp(p.vy, g.stick.y * 280, .16);
      p.x = g.clamp(p.x + p.vx * dt, 20, g.w - 20);
      p.y = g.clamp(p.y + p.vy * dt, 90, g.h - 40);
      p.safe = Math.max(0, p.safe - dt);

      for (const e of g.things) {
        if (e === p) continue;
        e.x += e.vx * dt; e.y += e.vy * dt;
        if (e.y > g.h + 50) { e.dead = true; if (e.kind === 'light') g.chain = 0; continue; }
        if (!g.hit(p, e)) continue;
        if (e.kind === 'light') {
          e.dead = true;
          g.chain++;
          const worth = 10 * Math.min(5, 1 + Math.floor(g.chain / 5));
          g.points(worth, e.x, e.y - 14);
          g.burst(e.x, e.y, { color: ['#ffd166', '#fff3cf'], count: 12 });
          g.sfx.play('coin', 1 + Math.min(12, g.chain) * .04);
          g.haptic('light');
        } else if (!p.safe) {
          e.dead = true;
          p.safe = 1.5; g.chain = 0;
          g.burst(p.x, p.y, { color: ['#ff8a5c', '#7284b4'], count: 26, speed: 240 });
          g.shake(13); g.freeze(.07); g.flash('#ff6b4a', .35); g.sfx.play('hit'); g.haptic('heavy');
          if (g.lose() <= 0) { p.dead = true; g.sfx.play('boom'); }
        }
      }
      g.info('\u2665'.repeat(Math.max(0, g.lives)) + (g.chain >= 5 ? `   chain ${g.chain}` : ''));
    },

    backdrop(g, c) {
      const sea = c.createLinearGradient(0, 0, 0, g.h);
      sea.addColorStop(0, '#0d1530'); sea.addColorStop(1, '#1d3a63');
      c.fillStyle = sea; c.fillRect(0, 0, g.w, g.h);
      c.fillStyle = '#b9d2ff';
      for (const s of g.stars || []) {
        c.globalAlpha = s.z * .45;
        c.fillRect(s.x * g.w, (s.y * g.h + g.t * 70 * s.z) % g.h, 1.5 * s.z + .5, 9 * s.z);
      }
    },
  });
})();
