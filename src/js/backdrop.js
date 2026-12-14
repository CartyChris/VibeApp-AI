// Animated backgrounds behind the studio. No libraries: CSS for the light
// ones, a 2D canvas for the starfield, raw WebGL for the 3D shader scenes.
// Every animated one runs at 30 fps at most, renders at 1× pixels, stops when
// the window is hidden, and stays still when Animation is off.

export const BACKDROPS = {
  none: 'None',
  aurora: 'Aurora',
  grid: 'Retro grid',
  stars: 'Starfield (3D)',
  waves: 'Shader waves (WebGL)',
  nebula: 'Nebula (WebGL)',
};

export const SURFACES = {
  flat: 'Flat',
  glass: 'Glass',
  neon: 'Neon',
  soft: 'Soft',
  brutal: 'Brutalist',
};

let host = null, stop = null, current = '';

function layer() {
  if (host) return host;
  host = document.createElement('div');
  host.id = 'backdrop';
  host.setAttribute('aria-hidden', 'true');
  document.body.prepend(host);
  return host;
}

/** A 30 fps loop that idles while the window is hidden. */
function loop(frame) {
  let raf = 0, last = 0, alive = true;
  const t0 = performance.now();
  const tick = now => {
    if (!alive) return;
    raf = requestAnimationFrame(tick);
    if (document.hidden || now - last < 33) return;
    last = now;
    frame((now - t0) / 1000);
  };
  raf = requestAnimationFrame(tick);
  return () => { alive = false; cancelAnimationFrame(raf); };
}

function fit(canvas) {
  const r = () => { canvas.width = Math.max(1, innerWidth); canvas.height = Math.max(1, innerHeight); };
  r();
  addEventListener('resize', r);
  return () => removeEventListener('resize', r);
}

function css(v) { return getComputedStyle(document.documentElement).getPropertyValue(v).trim() || '#7c6cff'; }

function rgb(hex) {
  const h = hex.replace('#', '');
  const n = h.length === 3 ? h.split('').map(c => c + c).join('') : h.slice(0, 6);
  const v = parseInt(n, 16);
  return Number.isNaN(v) ? [0.5, 0.4, 1] : [(v >> 16 & 255) / 255, (v >> 8 & 255) / 255, (v & 255) / 255];
}

function starfield(canvas, motion) {
  const g = canvas.getContext('2d');
  const stars = Array.from({ length: 420 }, () => ({ x: Math.random() * 2 - 1, y: Math.random() * 2 - 1, z: Math.random() }));
  const ink = css('--ink'), accent = css('--accent');
  const draw = t => {
    const w = canvas.width, h = canvas.height, f = Math.min(w, h) * 0.6;
    g.clearRect(0, 0, w, h);
    for (const s of stars) {
      if (motion) { s.z -= 0.0025; if (s.z <= 0.02) { s.z = 1; s.x = Math.random() * 2 - 1; s.y = Math.random() * 2 - 1; } }
      const k = f / (s.z * 1.6 + 0.05);
      const x = w / 2 + s.x * k * 0.35, y = h / 2 + s.y * k * 0.35;
      if (x < 0 || y < 0 || x > w || y > h) continue;
      const a = Math.min(1, (1 - s.z) * 1.4);
      g.globalAlpha = a * 0.85;
      g.fillStyle = s.z < 0.25 ? accent : ink;
      const r = (1 - s.z) * 1.8 + 0.2;
      g.fillRect(x, y, r, r);
    }
    g.globalAlpha = 1;
  };
  draw(0);
  return motion ? loop(draw) : () => {};
}

const VERT = 'attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}';
const FRAG = {
  // Lit, folded 3D wave surface seen at a low angle.
  waves: `precision mediump float;uniform vec2 r;uniform float t;uniform vec3 a,b,bg;
  float h(vec2 p){return sin(p.x*1.3+t*.6)*.35+sin(p.y*1.7-t*.45)*.3+sin((p.x+p.y)*2.1+t*.3)*.15;}
  void main(){vec2 uv=(gl_FragCoord.xy-.5*r)/r.y;vec3 ro=vec3(0.,1.2,t*.4),rd=normalize(vec3(uv.x,uv.y-.35,1.));
  float d=0.;vec3 col=bg;for(int i=0;i<64;i++){vec3 q=ro+rd*d;float s=q.y-h(q.xz);if(s<.002||d>18.)break;d+=s*.6;}
  if(d<18.){vec3 q=ro+rd*d;vec2 e=vec2(.01,0.);vec3 n=normalize(vec3(h(q.xz-e.xy)-h(q.xz+e.xy),.02,h(q.xz-e.yx)-h(q.xz+e.yx)));
  float l=clamp(dot(n,normalize(vec3(.4,.8,-.3))),0.,1.);float rim=pow(1.-max(dot(n,-rd),0.),3.);
  col=mix(a,b,.5+.5*sin(q.x*.3+t*.2))*(.25+.75*l)+rim*b*.6;col=mix(col,bg,clamp(d/18.,0.,1.));}
  gl_FragColor=vec4(mix(bg,col,.55),1.);}`,
  // Soft volumetric clouds drifting in depth.
  nebula: `precision mediump float;uniform vec2 r;uniform float t;uniform vec3 a,b,bg;
  float n(vec3 p){return sin(p.x)*sin(p.y)*sin(p.z);}
  float f(vec3 p){float s=0.,m=.5;for(int i=0;i<5;i++){s+=n(p)*m;p=p*2.03+vec3(1.7,9.2,3.1);m*=.5;}return s;}
  void main(){vec2 uv=(gl_FragCoord.xy-.5*r)/r.y;vec3 col=bg;float acc=0.;
  for(int i=0;i<24;i++){float z=float(i)*.15;vec3 p=vec3(uv*(1.+z)*2.5,z+t*.08);float d=f(p*1.3);
  float w=smoothstep(.05,.45,d)*.06;col+=w*mix(a,b,float(i)/24.);acc+=w;}
  gl_FragColor=vec4(mix(bg,col,.8),1.);}`,
};

function shader(canvas, kind, motion) {
  const gl = canvas.getContext('webgl', { antialias: false, alpha: false, powerPreference: 'low-power' });
  if (!gl) return null;
  const sh = (type, src) => { const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s); return gl.getShaderParameter(s, gl.COMPILE_STATUS) ? s : null; };
  const vs = sh(gl.VERTEX_SHADER, VERT), fs = sh(gl.FRAGMENT_SHADER, FRAG[kind]);
  if (!vs || !fs) return null;
  const prog = gl.createProgram();
  gl.attachShader(prog, vs); gl.attachShader(prog, fs); gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return null;
  gl.useProgram(prog);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const loc = gl.getAttribLocation(prog, 'p');
  gl.enableVertexAttribArray(loc);
  gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
  const u = n => gl.getUniformLocation(prog, n);
  gl.uniform3fv(u('a'), rgb(css('--accent')));
  gl.uniform3fv(u('b'), rgb(css('--accent-2')));
  gl.uniform3fv(u('bg'), rgb(css('--bg')));
  const draw = t => {
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.uniform2f(u('r'), canvas.width, canvas.height);
    gl.uniform1f(u('t'), t);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
  draw(3);
  return motion ? loop(draw) : () => {};
}

/** Show a backdrop and a surface style. Safe to call on every theme change. */
export function setBackdrop(kind = 'none', surface = 'flat', motion = true) {
  const b = document.body;
  for (const s of Object.keys(SURFACES)) b.classList.toggle(`surface-${s}`, s === surface);
  const key = `${kind}|${motion}|${css('--accent')}|${css('--bg')}`;
  b.classList.toggle('has-backdrop', kind !== 'none');
  if (key === current) return;
  current = key;
  if (stop) { stop(); stop = null; }
  const el = layer();
  el.className = '';
  el.textContent = '';
  if (kind === 'none' || !BACKDROPS[kind]) return;
  el.className = `bd-${kind}${motion ? '' : ' still'}`;
  if (kind === 'aurora' || kind === 'grid') return;
  const canvas = document.createElement('canvas');
  el.append(canvas);
  const unfit = fit(canvas);
  const halt = kind === 'stars' ? starfield(canvas, motion) : shader(canvas, kind, motion);
  if (!halt) { el.className = 'bd-aurora'; canvas.remove(); unfit(); return; } // no WebGL: fall back
  stop = () => { halt(); unfit(); };
}
