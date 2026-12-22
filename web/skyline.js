// The board: every server is a tower in a flooded city, and its ice stands in
// front of it as gates. Built from plain shapes each time something changes,
// lit from behind by a low sun, with the water mirroring all of it.

const WATER = -4, TOWER = 420, FOCAL = 1.48, NEAREST = 356;
const PALE = [2.4, 2.9, 3], GOLD = [3.1, 1.75, .6], DOOR = [1.5, 1.1, .7];
const STONE = [.17, .125, .11], DARK = [.055, .05, .056], FAR = [.18, .14, .13], PATH = [.21, .17, .15];
const LAMPS = 28;

const COMMON = `#version 300 es
precision highp float;
uniform vec3 eye; uniform vec2 size; uniform float pitch, time, shade;
float rnd(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
float noise(vec2 p) { vec2 i = floor(p), f = fract(p); f = f*f*(3.-2.*f);
  return mix(mix(rnd(i), rnd(i+vec2(1,0)), f.x), mix(rnd(i+vec2(0,1)), rnd(i+vec2(1,1)), f.x), f.y); }
const vec3 SUN = vec3(-.1303, .1629, .9775);
vec3 haze(vec3 d) { float s = max(dot(d, SUN), 0.);
  return mix(vec3(.42, .27, .19), vec3(.17, .115, .13), clamp(d.y*2.6 + .15, 0., 1.)) + vec3(1., .66, .38) * (.34*pow(s, 14.) + .42*pow(s, 120.)); }
vec3 ray(vec2 at) { vec2 q = vec2(at.x * size.x / size.y, at.y) * .5; vec3 d = normalize(vec3(q, ${FOCAL}));
  float s = sin(pitch), c = cos(pitch); return vec3(d.x, d.y*c + d.z*s, d.z*c - d.y*s); }
`;
const TONE = `
vec3 tone(vec3 c) { c *= 1.05 * shade; c = clamp(c*(2.51*c + .03) / (c*(2.43*c + .59) + .14), 0., 1.);
  return pow(c, vec3(1.45/2.2)) + (rnd(gl_FragCoord.xy + fract(time)*61.) - .5) * .016; }
`;
// Clip space for a point. The mirror image is the same city upside down.
const PLACE = `
uniform float mirror;
vec4 place(vec3 p) { p.y = mix(p.y, ${2 * WATER}. - p.y, mirror); p -= eye; float s = sin(pitch), c = cos(pitch);
  float deep = p.y*s + p.z*c, up = p.y*c - p.z*s;
  return vec4(p.x * ${2 * FOCAL} * size.y / size.x, up * ${2 * FOCAL}, deep * 1.002 - 4., deep); }
`;

const SKY_V = `${COMMON} in vec2 at; out vec2 v; void main() { v = at; gl_Position = vec4(at, 1., 1.); }`;
const SKY_F = `${COMMON} ${TONE} in vec2 v; uniform float mirror; out vec4 o;
void main() { vec3 d = ray(v); if (mirror > .5) { d.y = abs(d.y); o = vec4(sqrt(haze(d) * .25), 1.); } else o = vec4(tone(haze(d)), 1.); }`;

const SOLID_V = `${COMMON} ${PLACE}
in vec3 spot, normal, colour; in float kind; out vec3 p, n, tint; flat out float what;
void main() { p = spot; n = normal; tint = colour; what = kind; gl_Position = place(spot); }`;
const SOLID_F = `${COMMON} ${TONE}
in vec3 p, n, tint; flat in float what; out vec4 o;
uniform float mirror; uniform int count; uniform vec4 lamps[${LAMPS}]; uniform vec3 lights[${LAMPS}]; uniform sampler2D below;
float edge(float x) { return abs(fract(x) - .5); }
void main() {
  if (mirror > .5 && (p.y < ${WATER}. || what > 3.5)) discard;
  vec3 from = eye; if (mirror > .5) from.y = ${2 * WATER}. - from.y;
  vec3 d = p - from; float t = length(d); d /= t; vec3 c, m = normalize(n), hz = haze(d);
  bool water = what > 3.5;
  if (what > .5 && what < 1.5) c = tint;
  else {
    if (water) m = normalize(vec3((noise(vec2(p.x*.35 + time*.12, p.z*.10 - time*.22)) - .5)*.07, 1., (noise(vec2(p.x*.2 + 7., p.z*.22 - time*.3)) - .5)*.10));
    float low = smoothstep(-6., 26., p.y) * .45 + .55;
    float grain = .72 + .34*noise(vec2(p.x*.5 + p.z*.4, p.y*.3)) + .20*noise(vec2(p.x*2.3 + p.z*1.9, p.y*2.1));
    vec3 base = tint * grain;
    c = base * (vec3(3., 2., 1.25) * max(dot(m, SUN), 0.) + vec3(.72, .56, .52) * low * (.6 + .4*m.y) + vec3(.35, .25, .19) * (.5 - .5*m.z) * low);
    if (what > 1.5 && what < 2.5 && m.z < -.5) { vec2 w = vec2(p.x*.3, p.y*.25);
      if (rnd(floor(w)) > .975 && edge(w.x) < .2 && edge(w.y) < .2) c += vec3(1.6, 1., .5) * (.7 + .3*sin(time*.4 + p.x)); }
    for (int i = 0; i < count; i++) { vec3 v = lamps[i].xyz - p; float r = dot(v, v);
      if (r < 9000.) c += tint * lights[i] * lamps[i].w * max(dot(m, v / sqrt(r)) * .7 + .3, 0.) / (r + 40.); }
    if ((water || what > 2.5) && mirror < .5) {
      vec2 at = gl_FragCoord.xy / size; at += m.xz * vec2(.55, .9) * clamp(120. / t, .15, .7);
      vec3 seen = texture(below, at).rgb; seen *= seen * 4.;
      float f = (.16 + .84*pow(max(1. + dot(d, m), 0.), 4.)) * (water ? 1.7 : .5); f = min(f, .9); c = mix(c, seen, f);
    }
  }
  float far = max(t - 430., 0.)*.0016 + min(max(p.z - 450., 0.)*.0062, 1.1);
  float fog = 1. - exp(-far * (1. - .3*smoothstep(0., 130., p.y))); if (what > .5 && what < 1.5) fog *= .3;
  c = mix(c, hz, fog);
  o = mirror > .5 ? vec4(sqrt(min(c, 4.) * .25), 1.) : vec4(tone(c), 1.);
}`;

const GLOW_V = `${COMMON} ${PLACE}
in vec3 spot, colour; in vec2 corner, reach; out vec2 v; out vec3 tint;
void main() { v = corner; tint = colour; vec4 at = place(spot); at.xy += corner * reach * vec2(size.y / size.x, 1.) * ${2 * FOCAL}; at.z -= 5.; gl_Position = at; }`;
const GLOW_F = `${COMMON} ${TONE} in vec2 v; in vec3 tint; out vec4 o;
void main() { float r = max(0., 1. - length(v)); o = vec4(tint * shade * r*r*r, 0.); }`;

const ease = (t) => t * t * (3 - 2 * t), mix = (a, b, t) => a + (b - a) * t;
const calm = matchMedia("(prefers-reduced-motion: reduce)");

// ---- shapes

class Shape {
  constructor() { this.data = []; this.glows = []; this.lamps = []; }
  quad(a, b, c, d, normal, colour, kind) { for (const p of [a, b, c, a, c, d]) this.data.push(...p, ...normal, ...colour, kind); }
  // A block, turned about the z axis around its own middle.
  box(x, y, z, w, h, d, colour, kind = 0, turn = 0) {
    const c = Math.cos(turn), s = Math.sin(turn), at = (i, j, k) => [x + i * w * c - j * h * s, y + i * w * s + j * h * c, z + k * d], way = (i, j, k) => [i * c - j * s, i * s + j * c, k];
    const f = (a, b, e, g, n) => this.quad(at(...a), at(...b), at(...e), at(...g), way(...n), colour, kind);
    f([-1, -1, -1], [1, -1, -1], [1, 1, -1], [-1, 1, -1], [0, 0, -1]); f([-1, -1, 1], [-1, 1, 1], [1, 1, 1], [1, -1, 1], [0, 0, 1]);
    f([-1, 1, -1], [1, 1, -1], [1, 1, 1], [-1, 1, 1], [0, 1, 0]); f([-1, -1, -1], [-1, -1, 1], [1, -1, 1], [1, -1, -1], [0, -1, 0]);
    f([-1, -1, -1], [-1, 1, -1], [-1, 1, 1], [-1, -1, 1], [-1, 0, 0]); f([1, -1, -1], [1, -1, 1], [1, 1, 1], [1, 1, -1], [1, 0, 0]);
  }
  both(x, mid, ...rest) { this.box(x - mid, ...rest); this.box(x + mid, ...rest); }
  // A flat band around a middle, like a hoop cut from a plate.
  hoop(x, y, z, inner, outer, d, colour) {
    const n = 48; for (let i = 0; i < n; i++) {
      const a = i / n * Math.PI * 2, b = (i + 1) / n * Math.PI * 2, at = (t, r, k) => [x + Math.cos(t) * r, y + Math.sin(t) * r, z + k * d], m = (a + b) / 2, out = [Math.cos(m), Math.sin(m), 0];
      this.quad(at(a, inner, -1), at(b, inner, -1), at(b, outer, -1), at(a, outer, -1), [0, 0, -1], colour, 0);
      this.quad(at(a, outer, -1), at(b, outer, -1), at(b, outer, 1), at(a, outer, 1), out, colour, 0);
      this.quad(at(a, inner, -1), at(a, inner, 1), at(b, inner, 1), at(b, inner, -1), out.map((v) => -v), colour, 0);
    }
  }
  // An egg shape leaning away from the point it grows from.
  petal(x, y, z, w, h, d, lean, colour) {
    const c = Math.cos(lean), s = Math.sin(lean), U = 12, V = 10, spin = (p) => [p[0] * c + p[1] * s, -p[0] * s + p[1] * c, p[2]];
    const at = (i, j) => { const a = i / U * Math.PI * 2, b = j / V * Math.PI, u = [Math.sin(b) * Math.cos(a), -Math.cos(b), Math.sin(b) * Math.sin(a)];
      const p = spin([u[0] * w, h + u[1] * h, u[2] * d + (u[1] + .1) ** 2 * 1.4]), n = spin([u[0] / w, u[1] / h, u[2] / d]), l = Math.hypot(...n); return [[x + p[0], y + p[1], z + p[2]], n.map((v) => v / l)]; };
    for (let j = 0; j < V; j++) for (let i = 0; i < U; i++) for (const [p, n] of [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j), at(i + 1, j + 1), at(i, j + 1)]) this.data.push(...p, ...n, ...colour, 0);
  }
  // Something that shines: the thing itself, its glow in the air and on stone.
  light(x, y, z, w, h, colour, level = 1, d = .4) {
    this.box(x, y, z, w, h, d, colour.map((v) => v * (.06 + .94 * level)), 1); if (level < .03) return;
    const tint = colour.map((v) => v * .075 * level), reach = [w * 1.7 + 7, h * 1.5 + 7];
    for (const corner of [[-1, -1], [1, -1], [1, 1], [-1, -1], [1, 1], [-1, 1]]) this.glows.push(x, y, z - d - .5, ...tint, ...corner, ...reach);
  }
  lamp(x, y, z, colour, power) { if (power > .5 && this.lamps.length < LAMPS) this.lamps.push([x, y, z, power, ...colour]); }
}

function farCity(shape) {
  const rnd = (a, b) => { const s = Math.sin(a * 127.1 + b * 311.7 + 11.7) * 43758.547; return s - Math.floor(s); };
  for (let i = -16; i <= 16; i++) for (const r of [0, 1]) {
    const h = 70 + rnd(i, 3 + r) * (130 + r * 110), w = 13 + rnd(i, 7 + r) * 15;
    shape.box((i + .5) * 62 + (rnd(i, r) - .5) * 20, h / 2 - 3, 590 + r * 130, w, h / 2 + 3, 16, FAR, 2);
  }
  shape.quad([-1500, WATER, -500], [1500, WATER, -500], [1500, WATER, 1500], [-1500, WATER, 1500], [0, 1, 0], [.05, .045, .045], 4);
}

const TOWERS = {
  archives(s, x, z, b) {
    for (const [w, h] of [[20, 8], [15.5, 17], [11, 25], [6, 31]]) s.box(x, h / 2 - 3 + b, z, w, h / 2 + 3, w * .7, STONE);
    s.box(x + 9, 36 + b, z, 2.2, 14, 3, STONE, 0, -.35);
  },
  rd(s, x, z, b) {
    s.both(x, 7.2, 58 + b, z, 5.8, 62, 9, STONE); s.both(x, 15.5, 30 + b, z + 2, 3, 34, 8, STONE); s.box(x, 8 + b, z - 3, 12, 12, 8, STONE);
    s.hoop(x, 88 + b, z + 11, 22.1, 23.9, .9, STONE); s.hoop(x, 88 + b, z + 11, 26.1, 26.9, .4, STONE); s.light(x, 72 + b, z + 3, 1.1, 44, GOLD, .8, 1);
  },
  hq(s, x, z, b) {
    for (const [w, y, h] of [[20, 12, 17], [16.5, 38, 11], [13.5, 58, 10], [10.5, 75, 9]]) s.box(x, y + b, z, w, h, w * .62, STONE);
    s.box(x, 98 + b, z, 8, 2, 6, STONE); s.both(x, 6.4, 90 + b, z, 1, 8, 2, STONE); s.box(x, 106 + b, z, .4, 8, .4, STONE); s.light(x, 90 + b, z, 4.6, 4, PALE, .8, 2);
  },
  remote(s, x, z, b, tower) {
    s.box(x, 28 + b, z + 3, 12.5, 34, 8, STONE); s.both(x, 14.6, 28 + b, z + 2, 1.6, 34, 6, STONE); s.both(x, 11, 31 + b, z - 6, 1.5, 31, 1, STONE); s.box(x, 7 + b, z - 6, 9.6, 9.6, 1, STONE);
    // One floor lights up for each time the card inside is advanced.
    for (let f = 0; f < 5; f++) { const y = 20 + f * 8.6 + b; s.box(x, y + 4.3, z - 6, 9.6, 1.3, 1, STONE); if (f < tower.gold) s.light(x, y, z - 5.4, 9.2, 2.6, GOLD, Math.min(1, tower.gold - f), .3); }
    s.box(x, 60 + b, z - 6, 12.5, 2.2, 1, STONE); s.lamp(x, 24 + 4 * tower.gold, z - 14, GOLD, tower.gold * 26);
  },
};

function gate(s, x, z, ice) {
  const b = -44 * (1 - ease(ice.rise)), face = ice.face, lit = (y, half, at) => { for (let j = 0; j < ice.subs; j++) s.light(x, y - j * 3.7 + b, z + at, half, .75, PALE, Math.min(1, Math.max(0, ice.lit * 1.6 - j * .3))); };
  if (!face) { s.box(x, 9 + b, z, 15, 14, 2.6, DARK); s.both(x, 17.4, 5 + b, z + .6, 1.4, 12, 2.2, DARK); return; }
  if (face === "wall") { s.box(x, 10 + b, z, 15, 15, 3, STONE); s.both(x, 16, 13 + b, z - 1, 4, 17, 3.4, STONE); s.box(x, 25 + b, z - .5, 17, 1.6, 3.6, STONE); lit(11 + 2 * ice.subs, 7.5, -3.4); }
  else if (face === "lotus") { for (const [a, h, w] of [[1.24, 10.5, 3.8], [.84, 12.5, 4.2], [.42, 14.5, 4.6]]) for (const side of [-1, 1]) s.petal(x, 1 + b, z + a, w, h, 1.4, a * side, STONE);
    s.petal(x, 1 + b, z, 5, 15.5, 1.4, 0, STONE); s.petal(x, -3 + b, z - 1.5, 9, 12, 3, 0, STONE); lit(14, 5, -5.2); }
  else { s.hoop(x, 14 + b, z, 12.2, 15, 2.6, STONE); s.both(x, 13, 2 + b, z + .6, 3, 10, 2.4, STONE); s.box(x, 14 + b, z + .8, 9.6, 5, 1, STONE); lit(14 + 1.7 * (ice.subs - 1), 7.5, -.6); }
  s.lamp(x, 11, z - 9, PALE, ice.subs * 16 * ice.lit);
}

// ---- the city

export class Skyline {
  constructor(canvas) {
    this.canvas = canvas; this.towers = []; this.shown = true; this.dive = 0; this.target = null; this.hot = null; this.shade = 1;
    this.aim = { x: 0, y: 0 }; this.lean = { x: 0, y: 0 }; this.eye = null; this.stale = true;
    const gl = this.gl = canvas.getContext("webgl2", { antialias: true, powerPreference: "high-performance" });
    if (gl) { this.programs = { sky: this.program(SKY_V, SKY_F), solid: this.program(SOLID_V, SOLID_F), glow: this.program(GLOW_V, GLOW_F) }; this.buffers = {};
      const far = new Shape(); farCity(far); this.fill("far", far.data); this.fill("sky", [-1, -1, 3, -1, -1, 3]); this.below = { texture: gl.createTexture(), frame: gl.createFramebuffer(), deep: gl.createRenderbuffer() }; }
    addEventListener("pointermove", (e) => { this.aim = { x: e.clientX / innerWidth - .5, y: e.clientY / innerHeight - .5 }; });
    addEventListener("resize", () => this.fit()); this.fit();
  }

  program(vertex, fragment) {
    const gl = this.gl, program = gl.createProgram();
    for (const [kind, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
      const shader = gl.createShader(kind); gl.shaderSource(shader, source); gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader)); gl.attachShader(program, shader);
    }
    gl.linkProgram(program); if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
    return { program, at: new Proxy({}, { get: (known, name) => known[name] ??= gl.getUniformLocation(program, name) }), slot: new Proxy({}, { get: (known, name) => known[name] ??= gl.getAttribLocation(program, name) }) };
  }
  fill(name, data) { const gl = this.gl, b = this.buffers[name] ??= { buffer: gl.createBuffer() }; gl.bindBuffer(gl.ARRAY_BUFFER, b.buffer); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.DYNAMIC_DRAW); b.length = data.length; }

  fit() {
    const w = this.w = innerWidth, h = this.h = innerHeight; this.ratio = Math.min(Math.min(devicePixelRatio || 1, 2), 2000 / Math.max(w, h));
    this.canvas.width = Math.round(w * this.ratio); this.canvas.height = Math.round(h * this.ratio); this.resized = true;
  }

  // Takes the servers as the engine shows them. What is new rises from the
  // water, what is gone sinks, and ice that turned face up lights.
  update(servers, { still = false } = {}) {
    const order = { Archives: 0, "R&D": 1, HQ: 2 }, sorted = servers.map((s, i) => [order[s.name] ?? i + 3, s]).sort((a, b) => a[0] - b[0]).map(([, s]) => s), old = this.towers;
    const towers = sorted.map((server) => {
      const was = old.find((t) => t.name === server.name), advanced = Math.max(0, ...server.root.map((card) => card.advancement));
      const ice = server.ice.map((piece) => { const known = was?.ice.find((p) => p.id === piece.id) ?? { id: piece.id, rise: still ? 1 : 0, lit: 0 };
        const place = piece.ice?.place; known.face = place && (place === "lotus" ? "lotus" : place === "wall" || place === "gatekeeper" ? "wall" : "arch"); known.subs = Math.min(3, piece.ice?.subroutines.length ?? 0); if (still && known.face) known.lit = 1; return known; });
      return { name: server.name, kind: server.remote ? "remote" : server.name === "HQ" ? "hq" : server.name === "R&D" ? "rd" : "archives", ice, advanced, gold: was?.gold ?? (still ? advanced : 0), rise: was?.rise ?? (still || !server.remote ? 1 : 0), x: was?.x, heat: was?.heat ?? 0 };
    });
    const n = towers.length, step = n <= 4 ? 106 : n === 5 ? 95 : n === 6 ? 87 : 80; this.half = (n - 1) / 2 * step + 74;
    towers.forEach((t, i) => { t.goal = (i - (n - 1) / 2) * step; t.x = still || !old.length ? t.goal : t.x ?? t.goal + 60; });
    this.towers = towers; this.stale = true;
  }

  depth(tower, index) { const gap = Math.min(58, 150 / Math.max(1, tower.ice.length - 1)); return NEAREST - gap * index; }

  // Where the camera wants to be when it looks at everything. In a short
  // window the hand covers more of the picture, so the city moves up and back.
  overview() {
    const covered = this.w > this.h ? Math.max(0, 236 / this.h - .262) : 0, away = Math.max(480, this.half / (.5 * this.w / this.h / FOCAL)) * (1 + covered * 1.6);
    return { x: 0, y: 190 + (away - 480) * .1, z: TOWER - away, pitch: -.285 - covered / FOCAL * .85 };
  }

  // Down to the causeway in front of a server, or back up again.
  async fly(name) { this.target = name; if (calm.matches) { this.dive = 1; return; } await this.glide(1, 1500); }
  async rise() { if (calm.matches) { this.dive = 0; this.target = null; return; } await this.glide(0, 1300); this.target = null; }
  glide(to, ms) { return new Promise((done) => { this.glideTo = { from: this.dive, to, ms, t: 0, done }; }); }

  tick(dt, time, hurry = 1) {
    if (!this.shown || !this.towers.length) return;
    const near = (key, object, goal, rate) => { const gap = goal - object[key]; if (Math.abs(gap) < .001) { if (gap) { object[key] = goal; this.stale = true; } return; } object[key] += gap * Math.min(1, dt * rate); this.stale = true; };
    const up = (key, object, goal, rate) => { if (object[key] === goal) return; object[key] = object[key] < goal ? Math.min(goal, object[key] + dt * rate) : Math.max(goal, object[key] - dt * rate); this.stale = true; };
    for (const t of this.towers) { near("x", t, t.goal, 4 * hurry); up("rise", t, 1, .9 * hurry); up("gold", t, t.advanced, 2 * hurry); near("heat", t, this.hot === t.name ? 1 : 0, 9); for (const p of t.ice) { up("rise", p, 1, 1.1 * hurry); up("lit", p, p.face ? 1 : 0, 1.1 * hurry); } }
    const g = this.glideTo; if (g) { g.t = Math.min(1, g.t + dt * 1000 * hurry / g.ms); this.dive = mix(g.from, g.to, ease(g.t)); if (g.t === 1) { this.glideTo = null; g.done(); } }
    const still = calm.matches ? 0 : 1; this.lean.x += (this.aim.x - this.lean.x) * Math.min(1, dt * 2); this.lean.y += (this.aim.y - this.lean.y) * Math.min(1, dt * 2);
    const goal = this.overview(); this.eye ??= { ...goal }; for (const key in goal) this.eye[key] = mix(this.eye[key], goal[key], Math.min(1, dt * 3));
    const to = this.towers.find((t) => t.name === this.target), v = this.view = { ...this.eye };
    v.x += (this.lean.x * 14 + Math.sin(time * .17) * 2) * still * (1 - this.dive); v.y += (-this.lean.y * 8 + Math.sin(time * .23) * 1.2) * still * (1 - this.dive);
    if (to) { const k = this.dive, front = to.ice.length ? this.depth(to, to.ice.length - 1) : TOWER - 10; v.x = mix(v.x, to.x, Math.min(1, k * 1.25)); v.y = mix(v.y, 11, k); v.z = mix(v.z, front - 62, k * k); v.pitch = mix(v.pitch, .06, k * k); }
    this.draw(time);
  }

  build() {
    const s = new Shape();
    for (const t of this.towers) {
      const b = -130 * (1 - ease(t.rise)); s.box(t.x, -5 + Math.min(0, b * .1), 275, 4.2, 1.4, 150, PATH, 3); TOWERS[t.kind](s, t.x, TOWER, b, t);
      const front = TOWER - { archives: 14.5, rd: 11.5, hq: 12.9, remote: 7.5 }[t.kind]; s.light(t.x, 3 + b, front, 3.2, 7, DOOR, .75 + .5 * t.heat, .3); s.lamp(t.x, 34, 372, [3, 2.2, 1.4], t.heat * 90);
      t.ice.forEach((p, i) => gate(s, t.x, this.depth(t, i), p));
    }
    this.fill("city", s.data); this.fill("glow", s.glows); this.lamps = s.lamps; this.stale = false;
  }

  draw(time) {
    const gl = this.gl; if (!gl) return; if (this.stale) this.build();
    const { below } = this, w = this.canvas.width, h = this.canvas.height, hw = w >> 1, hh = h >> 1;
    if (this.resized) {
      this.resized = false; gl.bindTexture(gl.TEXTURE_2D, below.texture); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, hw, hh, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
      gl.bindRenderbuffer(gl.RENDERBUFFER, below.deep); gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT16, hw, hh); gl.bindFramebuffer(gl.FRAMEBUFFER, below.frame);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, below.texture, 0); gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, below.deep);
    }
    gl.activeTexture(gl.TEXTURE0);
    for (const mirror of [1, 0]) {
      gl.bindTexture(gl.TEXTURE_2D, mirror ? null : below.texture); gl.bindFramebuffer(gl.FRAMEBUFFER, mirror ? below.frame : null); const width = mirror ? hw : w, height = mirror ? hh : h;
      gl.viewport(0, 0, width, height); gl.disable(gl.BLEND); gl.depthMask(true); gl.clear(gl.DEPTH_BUFFER_BIT); gl.disable(gl.DEPTH_TEST);
      const use = ({ program, at }) => { gl.useProgram(program); gl.uniform3f(at.eye, this.view.x, this.view.y, this.view.z); gl.uniform1f(at.pitch, this.view.pitch); gl.uniform2f(at.size, width, height); gl.uniform1f(at.time, time % 1000); gl.uniform1f(at.shade, this.shade); gl.uniform1f(at.mirror, mirror); };
      const run = (kind, name, layout, stride) => { const { slot } = this.programs[kind], b = this.buffers[name]; if (!b?.length) return; gl.bindBuffer(gl.ARRAY_BUFFER, b.buffer); let from = 0;
        for (const [key, n] of layout) { if (slot[key] >= 0) { gl.enableVertexAttribArray(slot[key]); gl.vertexAttribPointer(slot[key], n, gl.FLOAT, false, stride * 4, from * 4); } from += n; } gl.drawArrays(gl.TRIANGLES, 0, b.length / stride); };
      use(this.programs.sky); run("sky", "sky", [["at", 2]], 2);
      gl.enable(gl.DEPTH_TEST); const solid = this.programs.solid, u = solid.at; use(solid); gl.uniform1i(u.below, 0); gl.uniform1i(u.count, this.lamps.length);
      if (this.lamps.length) { gl.uniform4fv(u["lamps[0]"], this.lamps.flatMap((l) => l.slice(0, 4))); gl.uniform3fv(u["lights[0]"], this.lamps.flatMap((l) => l.slice(4))); }
      const parts = [["spot", 3], ["normal", 3], ["colour", 3], ["kind", 1]]; run("solid", "city", parts, 10); run("solid", "far", parts, 10);
      if (mirror) continue;
      gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE); gl.depthMask(false); use(this.programs.glow); run("glow", "glow", [["spot", 3], ["colour", 3], ["corner", 2], ["reach", 2]], 10);
    }
  }

  // Where a point in the city falls on the page.
  project(x, y, z) {
    const v = this.view; if (!v) return null; x -= v.x; y -= v.y; z -= v.z; const s = Math.sin(v.pitch), c = Math.cos(v.pitch), deep = Math.max(1, y * s + z * c), k = FOCAL / deep * this.h;
    return { x: this.w / 2 + x * k, y: this.h / 2 - (y * c - z * s) * k, k };
  }
  top(tower) { return this.project(tower.x, { archives: 50, rd: 121, hq: 115, remote: 63 }[tower.kind], TOWER); }
  piece(tower, index) { return this.project(tower.x, 11, this.depth(tower, index)); }

  // The server under the pointer, if any.
  pick(x, y) {
    for (const t of this.towers) {
      const top = this.top(t), foot = this.project(t.x, 0, TOWER); if (!top) return null; if (y > top.y && y < foot.y && Math.abs(x - foot.x) < 22 * foot.k) return t.name;
      for (let i = 0; i < t.ice.length; i++) { const g = this.piece(t, i); if (Math.abs(x - g.x) < 20 * g.k && Math.abs(y - g.y) < 16 * g.k) return t.name; }
    }
    return null;
  }
}
