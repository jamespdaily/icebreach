// The picture: baked places put back together with live lights, fog and camera,
// and the effects drawn over them.

// These match crates/scenes: the camera, and where each place's lights are.
const PITCH = 0.225, FOCAL = 1.34, CENTRE = 0.4, ASPECT = 1.6, EYE = 5.2, LANDMARK = 175;

export const PLACES = {
  gate: { low: [.36, .29, .25], high: [.15, .135, .145], glow: [.95, .75, .55], exposure: .78, door: [2.0, 1.7, 1.3], bars: [], size: [0, 0], shade: "40, 30, 26" },
  lotus: { low: [.20, .30, .22], high: [.07, .13, .12], glow: [.95, .72, .62], exposure: .92, door: [2.3, 1.7, 1.4], bars: [43, 33], size: [8.5, -15.2], shade: "10, 30, 22" },
  gatekeeper: { low: [.33, .40, .44], high: [.17, .23, .29], glow: [.72, .86, .95], exposure: .76, door: [1.9, 2.1, 2.2], bars: [47, 38, 29], size: [10, -12], shade: "18, 28, 37" },
  wall: { low: [.24, .35, .31], high: [.10, .17, .17], glow: [.78, .92, .80], exposure: .84, door: [2.1, 2.0, 1.6], bars: [38], size: [11, -8.6], shade: "12, 28, 24" },
  arch: { low: [.46, .40, .42], high: [.24, .21, .25], glow: [1.0, .88, .88], exposure: .66, door: [2.3, 1.9, 1.8], bars: [43, 34], size: [10, -7], shade: "38, 30, 36" },
  eye: { low: [.33, .17, .16], high: [.11, .07, .09], glow: [1.0, .60, .48], exposure: .86, door: [2.4, 1.6, 1.3], bars: [38.5], size: [11, -9.5], shade: "38, 14, 14" },
  vault: { low: [.42, .23, .15], high: [.14, .085, .10], glow: [1.0, .62, .34], exposure: .86, door: [2.4, 1.6, .9], bars: [], size: [0, 0], shade: "42, 18, 10" },
};
const PALE = [2.5, 3.0, 3.1], ANGRY = [4.2, 1.0, .5];
export const STYLES = {
  anarch: { light: [5, 1.5, .4], ink: "#ff7a3c" },
  criminal: { light: [1.2, 2.8, 4.4], ink: "#bfe6ff" },
  shaper: { light: [2.2, 4.2, 1.2], ink: "#c9f77f" },
  plain: { light: [4, 3.6, 2.8], ink: "#fff1e0" },
};

const VERTEX = `#version 300 es
in vec2 at; void main() { gl_Position = vec4(at, 0., 1.); }`;

const FRAGMENT = `#version 300 es
precision highp float;
uniform sampler2D base, bars, air, depth;
uniform vec2 centre; uniform float scale, height, time, fog, flash, hurt, exposure, door;
uniform vec3 cam, low, high, glow, doorCol, flashCol, barCol[3];
out vec4 colour;
const float PITCH = ${PITCH}, FOCAL = ${FOCAL}, EYE = ${EYE.toFixed(1)};
float rnd(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
float noise(vec2 p) { vec2 i = floor(p), f = fract(p); f = f*f*(3.-2.*f);
  return mix(mix(rnd(i), rnd(i+vec2(1,0)), f.x), mix(rnd(i+vec2(0,1)), rnd(i+vec2(1,1)), f.x), f.y); }
float far(vec2 uv) { return 2. * pow(450., textureLod(depth, uv, 0.).r); }
vec2 toPicture(vec3 p) { float s = sin(PITCH), c = cos(PITCH);
  float z = max(p.y*s + p.z*c, .01); vec2 q = vec2(p.x, p.y*c - p.z*s) / z * FOCAL;
  return clamp(vec2(q.x / ${ASPECT} + ${CENTRE}, .5 - q.y), .001, .999); }
void main() {
  vec2 px = vec2(gl_FragCoord.x, height - gl_FragCoord.y);
  vec2 q = (px - centre) / scale;
  float s = sin(PITCH), c = cos(PITCH);
  vec3 d = normalize(vec3(q.x, -q.y, FOCAL));
  d = vec3(d.x, d.y*c + d.z*s, d.z*c - d.y*s);
  // Walk along the ray until it goes behind the baked picture.
  float t = 6., was = 0.; vec2 uv;
  for (int i = 0; i < 40; i++) {
    uv = toPicture(cam + d*t);
    if (length(cam + d*t) >= far(uv)) break;
    was = t; t *= 1.135;
  }
  for (int i = 0; i < 6; i++) {
    float mid = (was + t) * .5; vec3 p = cam + d*mid;
    if (length(p) >= far(toPicture(p))) t = mid; else was = mid;
  }
  vec3 p = cam + d*t; uv = toPicture(p);
  float wet = smoothstep(.2, -.5, p.y + EYE) * step(p.z, 172.);
  uv.x += wet * (noise(vec2(p.x*.5, p.z*.35 - time*.7)) - .5) * .010 * min(1., 40./t);
  vec3 b = textureLod(base, uv, 0.).rgb, l = textureLod(bars, uv, 0.).rgb, a = textureLod(air, uv, 0.).rgb;
  vec3 col = b*b*2.; l *= l;
  col += l.r*barCol[0] + l.g*barCol[1] + l.b*barCol[2];
  col += a.r*a.r * doorCol * door;
  float drift = .72 + .56*noise(vec2(q.x*5. + time*.05, q.y*1.5 - time*.03));
  col += a.g*a.g * glow * drift;
  // Fog that comes and goes, rolling a little.
  float roll = .75 + .5*noise(vec2(d.x*7. + time*.09, d.y*9. - time*.05)) ;
  float thick = 1. - exp(-max(t - 14., 0.) * fog * .02 * roll);
  vec3 haze = mix(low, high, clamp(d.y*1.4, 0., 1.)) + glow * .22 * exp(-dot(q, q)*5.);
  col = mix(col, haze, thick);
  col = mix(col, flashCol, clamp(flash * (.65 + .7*exp(-dot(q - vec2(0., .28), q - vec2(0., .28))*4.)), 0., 1.));
  float edge = smoothstep(.25, 1.1, length(q));
  col = mix(col, vec3(1.3, .10, .05), hurt * (.12 + .75*edge));
  col *= exposure * (1. - .22*edge);
  col = clamp(col*(2.51*col + .03) / (col*(2.43*col + .59) + .14), 0., 1.);
  col = pow(col, vec3(1.18/2.2)) + (rnd(px + fract(time)*61.) - .5) * .022;
  colour = vec4(col, 1.);
}`;

const ease = (t) => t * t * (3 - 2 * t);
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const calm = matchMedia("(prefers-reduced-motion: reduce)");

export class Stage {
  constructor(picture, effects) {
    this.picture = picture; this.effects = effects; this.ink = effects.getContext("2d");
    this.cam = { x: 0, y: 0, z: 0 }; this.lean = { x: 0, y: 0 }; this.aim = { x: 0, y: 0 };
    this.fog = .15; this.flash = 0; this.hurt = 0; this.shake = 0; this.door = 1; this.walking = 0;
    this.flashColour = [1.6, 1.35, 1.1]; this.place = "vault"; this.lit = [0, 0, 0]; this.tint = [PALE, PALE, PALE];
    this.hidden = true; this.preview = null; this.pieces = []; this.tweens = new Set(); this.hurry = 1; this.places = {};
    this.motes = Array.from({ length: 70 }, () => ({ x: Math.random(), y: Math.random(), z: .3 + Math.random(), p: Math.random() * 9 }));
    const gl = this.gl = picture.getContext("webgl2", { antialias: false, powerPreference: "high-performance" });
    if (gl) this.prepare(gl);
    addEventListener("pointermove", (e) => { this.aim = { x: e.clientX / innerWidth - .5, y: e.clientY / innerHeight - .5 }; });
    addEventListener("resize", () => this.fit());
    this.fit();
  }

  prepare(gl) {
    const program = this.program = gl.createProgram();
    for (const [kind, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
      const shader = gl.createShader(kind); gl.shaderSource(shader, source); gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader));
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program); gl.useProgram(program);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const at = gl.getAttribLocation(program, "at"); gl.enableVertexAttribArray(at); gl.vertexAttribPointer(at, 2, gl.FLOAT, false, 0, 0);
    this.uniform = new Proxy({}, { get: (known, name) => known[name] ??= gl.getUniformLocation(program, name) });
    ["base", "bars", "air", "depth"].forEach((name, unit) => gl.uniform1i(this.uniform[name], unit));
  }

  async load(progress) {
    const names = Object.keys(PLACES); let done = 0;
    await Promise.all(names.map(async (name) => {
      const images = await Promise.all(["base.jpg", "bars.jpg", "air.jpg", "depth.png"].map((layer) => new Promise((ok, fail) => {
        const image = new Image(); image.onload = () => { progress(++done / names.length / 4); ok(image); };
        image.onerror = () => fail(new Error(`${name}-${layer} did not load`)); image.src = `scenes/${name}-${layer}`;
      })));
      this.places[name] = { images, textures: this.gl && images.map((image, i) => this.texture(image, i === 3)) };
    }));
  }

  texture(image, depth) {
    const gl = this.gl, texture = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, texture);
    if (depth) {
      // Two bytes a pixel, joined here because the graphics card would blend them apart.
      const { width, height } = image, canvas = Object.assign(document.createElement("canvas"), { width, height }), ink = canvas.getContext("2d");
      ink.drawImage(image, 0, 0); const { data } = ink.getImageData(0, 0, width, height), depths = new Float32Array(width * height);
      for (let i = 0; i < depths.length; i++) depths[i] = (data[i * 4] * 256 + data[i * 4 + 1]) / 65535;
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.R16F, width, height, 0, gl.RED, gl.FLOAT, depths);
    } else gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, image);
    for (const [key, value] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, key, value);
    return texture;
  }

  fit() {
    const w = this.w = innerWidth, h = this.h = innerHeight, tall = this.tall = w < 900 || w < h;
    const area = tall ? h * .56 : h;
    this.cx = tall ? w * .5 : w * .4; this.cy = area * .5;
    this.scale = Math.max(area, this.cx / (CENTRE * ASPECT), (w - this.cx) / ((1 - CENTRE) * ASPECT)) * 1.03;
    if (!tall) this.cy = Math.max(h * .5, h - this.scale * .5);
    const sharp = Math.min(devicePixelRatio || 1, 2);
    this.ratio = Math.min(sharp, 1700 / Math.max(w, h));
    this.picture.width = w * this.ratio; this.picture.height = h * this.ratio;
    this.effects.width = w * sharp; this.effects.height = h * sharp; this.ink.setTransform(sharp, 0, 0, sharp, 0, 0);
  }

  // Where a point in the place falls on the page. z is measured from the bake's camera.
  project(x, y, z, cam = this.view) {
    const s = Math.sin(PITCH), c = Math.cos(PITCH); x -= cam.x; y -= EYE + cam.y; z -= cam.z;
    const deep = Math.max(y * s + z * c, .01), k = FOCAL / deep * this.scale;
    return { x: this.cx + x * k, y: this.cy - (y * c - z * s) * k, k };
  }

  // The rectangle a subroutine's light covers.
  bar(index) {
    const { bars, size } = PLACES[this.place]; if (bars[index] === undefined) return null;
    const a = this.project(-size[0], bars[index] + .85, LANDMARK + size[1] - .6), b = this.project(size[0], bars[index] - .85, LANDMARK + size[1] - .6);
    return { x: a.x, y: a.y, w: b.x - a.x, h: b.y - a.y };
  }

  tween(ms, step) {
    if (calm.matches) ms = Math.min(ms, 260);
    return new Promise((done) => this.tweens.add({ t: 0, ms, step, done }));
  }
  to(ms, target, object = this) {
    const from = Object.fromEntries(Object.keys(target).map((key) => [key, object[key]]));
    return this.tween(ms, (t) => { for (const key in target) object[key] = from[key] + (target[key] - from[key]) * ease(t); });
  }
  pause(ms) { return this.tween(ms, () => {}); }

  show(place, lit = 0) {
    this.place = place; this.preview = null; this.pieces = [];
    this.lit = [0, 1, 2].map((i) => (i < lit ? 1 : 0)); this.tint = [PALE, PALE, PALE];
    document.documentElement.style.setProperty("--shade", PLACES[place].shade);
  }

  // Through the doorway and out into another place.
  async enter(place, { fog = .15, from = -5 } = {}) {
    this.flashColour = PLACES[this.place].door.map((v) => v * .8); this.walking = 1;
    const deep = calm.matches ? 0 : 92;
    this.to(1500, { z: deep }, this.cam); this.to(1300, { door: 2.2 });
    await this.pause(820); await this.to(680, { flash: 1.5 });
    this.show(place); this.fog = fog; this.cam.z = calm.matches ? 0 : from; this.door = .5;
    this.to(1700, { z: 0 }, this.cam).then(() => { this.walking = 0; });
    this.to(1500, { door: 1 }); await this.to(1000, { flash: 0 });
  }

  // Set down in front of a place, with its lights already on if it has any.
  arrive(place, lit = 0) { this.show(place, lit); Object.assign(this, { fog: 1.1, flash: 0, door: 1 }); this.cam.z = calm.matches ? 0 : -14; this.to(1700, { z: 0 }, this.cam); return this.to(1300, { fog: place === "gate" ? .42 : .1 }); }

  // Thrown or walking back out. The city takes over behind the dark.
  async leave() { this.flashColour = [.10, .07, .06]; this.to(700, { z: calm.matches ? 0 : -16 }, this.cam); await this.to(650, { flash: 1, fog: 1.4 }); }

  // Fog rolls in, and something else is standing there when it clears.
  async reveal(place, count, each) {
    await this.to(800, { fog: 3.4 }); this.show(place);
    this.shake = 1.3; this.to(1500, { fog: .06 }); await this.pause(620);
    for (let i = 0; i < count; i++) { each?.(i); this.shake = Math.max(this.shake, .5); this.tween(420, (t) => { this.lit[i] = t < .25 ? t * 7 : 1.75 - (t - .25); }); await this.pause(230); }
    await this.pause(350);
  }

  // A subroutine breaks in the manner of whatever broke it.
  async crack(index, style) {
    const box = this.bar(index), kind = STYLES[style] ? style : "plain", { light, ink } = STYLES[kind]; if (!box) return;
    this.tint = this.tint.with(index, light);
    this.tween(kind === "criminal" ? 900 : 620, (t) => { this.lit[index] = (1 - t) * (1 - t) * (t < .12 ? 2.6 : 1.3); });
    const add = (piece) => this.pieces.push({ age: 0, life: 1, vx: 0, vy: 0, turn: 0, spin: 0, fall: 0, ink, ...piece });
    const { x, y, w, h } = box, rnd = (a, b) => a + Math.random() * (b - a);
    if (kind === "anarch") {
      this.shake = Math.max(this.shake, .9); let at = 0;
      while (at < w - 1) { const wide = Math.min(rnd(.07, .2) * w, w - at), a = rnd(-4, 4), b = rnd(-4, 4);
        add({ x: x + at + wide / 2, y: y + h / 2, shape: [[-wide / 2 + a, -h / 2], [wide / 2 + b, -h / 2], [wide / 2 - b, h / 2], [-wide / 2 - a, h / 2]], vx: (at / w - .4) * rnd(60, 190), vy: rnd(-130, 20), spin: rnd(-4, 4), fall: 330, life: rnd(1.3, 2.2) }); at += wide; }
      for (let i = 0; i < 46; i++) add({ x: x + Math.random() * w, y: y + h / 2, shape: [[-1.6, -1.6], [1.6, -1], [.4, 2]], vx: rnd(-170, 170), vy: rnd(-230, 60), spin: rnd(-9, 9), fall: 240, life: rnd(.6, 2.2), ink: Math.random() < .5 ? "#ffc18a" : "#ff5a26" });
    } else if (kind === "criminal") {
      for (const side of [-1, 1]) {
        add({ x: x + w / 2 + side * w * .25, y: y + h / 2, shape: [[-w / 4, -h * .2], [w / 4, -h * .2], [w / 4, h * .2], [-w / 4, h * .2]], vx: side * w * .42, drag: 3, life: 1.7 });
        add({ x: x + w / 2, y: y + h / 2, shape: [[-.8, -h * 1.6], [.8, -h * 1.6], [.8, h * 1.6], [-.8, h * 1.6]], vx: side * w * .42, drag: 3, life: 1.9 }); }
    } else if (kind === "shaper") {
      const n = 6, c = w / n, H = c * .86;
      for (let i = 0; i < n; i++) { const up = i % 2 ? -1 : 1; add({ x: x + (i + .5) * c, y: y + h / 2, shape: [[-c * .75, up * H / 2], [c * .75, up * H / 2], [0, -up * H / 2]], line: true, grow: true, wait: i * .06, life: 1.9 }); }
    } else for (let i = 0; i < 34; i++) add({ x: x + Math.random() * w, y: y + rnd(0, h), shape: [[-1.3, -1.3], [1.3, -1.3], [1.3, 1.3], [-1.3, 1.3]], vx: rnd(-14, 14), vy: rnd(-110, -20), drag: .8, life: rnd(.6, 1.7) });
    await this.pause(kind === "criminal" ? 480 : 360);
  }

  async fire(index) {
    this.tint = this.tint.with(index, ANGRY); this.shake = .8;
    await this.tween(520, (t) => { this.lit[index] = t < .2 ? 1 + t * 14 : 3.8 * (1 - t) + .1; });
  }

  async strike(amount) { this.shake = 1.6 + amount * .5; this.hurt = 1; this.to(1300, { hurt: 0 }); await this.pause(500); }

  start() { let last = performance.now(); const frame = (now) => { const dt = Math.min((now - last) / 1000, .05); last = now; this.tick(dt, now / 1000); requestAnimationFrame(frame); }; requestAnimationFrame(frame); }

  tick(dt, time) {
    for (const tween of [...this.tweens]) { tween.t = Math.min(1, tween.t + dt * 1000 * this.hurry / tween.ms); tween.step(tween.t); if (tween.t === 1) { this.tweens.delete(tween); tween.done(); } }
    this.shake *= Math.exp(-dt * 4.2);
    const still = calm.matches ? 0 : 1;
    this.lean.x += (this.aim.x - this.lean.x) * dt * 2; this.lean.y += (this.aim.y - this.lean.y) * dt * 2;
    const j = this.shake * .32 * still, bob = this.walking * still;
    this.view = {
      x: (Math.sin(time * .21) * .35 + this.lean.x * 2.2) * still + (Math.random() - .5) * j,
      y: (Math.sin(time * .33) * .12 - this.lean.y * .7) * still + (Math.random() - .5) * j + Math.abs(Math.sin(time * 6.2)) * .22 * bob, z: this.cam.z,
    };
    if (!this.hidden) { this.draw(time); this.drawEffects(dt, time); } this.onframe?.(dt, time);
  }

  // Lights as they would be if the highlighted option were picked.
  colours(time) {
    const beat = .5 + .5 * Math.sin(time * 5);
    return [0, 1, 2].flatMap((i) => {
      let lit = this.lit[i], tint = this.tint[i];
      if (this.preview && lit > .5) {
        if (this.preview.breaks[i]) { tint = STYLES[this.preview.style].light; lit *= .16 + .22 * beat; }
        else { tint = ANGRY; lit *= .75 + .5 * beat; }
      }
      return tint.map((v) => v * lit);
    });
  }

  draw(time) {
    const gl = this.gl, place = PLACES[this.place], loaded = this.places[this.place]; if (!gl || !loaded) return;
    const u = this.uniform, r = this.ratio;
    gl.viewport(0, 0, this.picture.width, this.picture.height);
    loaded.textures.forEach((texture, unit) => { gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, texture); });
    gl.uniform2f(u.centre, this.cx * r, this.cy * r); gl.uniform1f(u.scale, this.scale * r); gl.uniform1f(u.height, this.picture.height);
    for (const key of ["fog", "flash", "hurt", "door"]) gl.uniform1f(u[key], this[key]);
    gl.uniform1f(u.time, time % 1000); gl.uniform1f(u.exposure, place.exposure);
    gl.uniform3f(u.cam, this.view.x, this.view.y, this.view.z);
    for (const key of ["low", "high", "glow"]) gl.uniform3fv(u[key], place[key]);
    gl.uniform3fv(u.doorCol, place.door); gl.uniform3fv(u.flashCol, this.flashColour); gl.uniform3fv(u["barCol[0]"], this.colours(time));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  drawEffects(dt, time) {
    const g = this.ink; g.clearRect(0, 0, this.w, this.h);
    if (this.flash < .9) this.drawRunner(g, time);
    g.globalCompositeOperation = "lighter";
    for (const m of this.motes) {
      const x = ((m.x + time * .006 * m.z + this.view.z * .004 * (m.x - .4)) % 1 + 1) % 1 * this.w, y = ((m.y - time * .004 * m.z) % 1 + 1) % 1 * this.h;
      g.fillStyle = `rgba(255,236,214,${(.10 + .16 * Math.sin(time * .7 + m.p) ** 2) * m.z})`; g.beginPath(); g.arc(x, y, .7 + m.z, 0, 7); g.fill();
    }
    this.pieces = this.pieces.filter((p) => {
      if (p.wait > 0) { p.wait -= dt; return true; }
      p.age += dt; if (p.age > p.life) return false;
      const drag = Math.exp(-dt * (p.drag ?? .4)); p.vx *= drag; p.vy = p.vy * drag + p.fall * dt; p.x += p.vx * dt; p.y += p.vy * dt; p.turn += p.spin * dt;
      const fade = Math.min(1, (1 - p.age / p.life) * 1.8), size = p.grow ? Math.min(1, p.age * 5) : 1;
      g.save(); g.translate(p.x, p.y); g.rotate(p.turn); g.scale(size, size); g.globalAlpha = fade; g.fillStyle = g.strokeStyle = p.ink; g.shadowColor = p.ink; g.shadowBlur = p.shape.length > 3 || p.line ? 14 : 0;
      g.beginPath(); p.shape.forEach(([x, y]) => g.lineTo(x, y)); g.closePath();
      if (p.line) { g.lineWidth = 2; g.stroke(); g.globalAlpha = fade * .22; } g.fill(); g.restore(); return true;
    });
    g.globalCompositeOperation = "source-over";
  }

  // You, seen from behind: a coat, a hood and a light at your feet.
  drawRunner(g, time) {
    const cam = { x: this.view.x, y: this.view.y, z: 0 }, foot = this.project(-1.7, 0, 47, cam), m = foot.k, step = Math.sin(time * 6.2) * this.walking;
    g.save(); g.translate(foot.x, foot.y);
    const glow = g.createRadialGradient(0, 0, 0, 0, 0, m * 1.9); glow.addColorStop(0, "rgba(255,225,190,.30)"); glow.addColorStop(1, "rgba(255,225,190,0)");
    g.scale(1, .3); g.fillStyle = glow; g.fillRect(-m * 2, -m * 2, m * 4, m * 4); g.scale(1, 1 / .3);
    g.scale(m, -m); g.translate(0, Math.abs(step) * .05); g.fillStyle = "#110c0b"; g.strokeStyle = "#110c0b"; g.lineCap = "round"; g.lineWidth = .19;
    for (const side of [-1, 1]) { g.beginPath(); g.moveTo(side * .12, .75); g.lineTo(side * .14, .06 + Math.max(0, side * step) * .17); g.stroke(); }
    g.beginPath(); g.moveTo(-.19, 1.60); g.quadraticCurveTo(-.40, 1.52, -.39, 1.2); g.lineTo(-.47, .52); g.quadraticCurveTo(0, .40 + step * .03, .47, .52); g.lineTo(.39, 1.2); g.quadraticCurveTo(.40, 1.52, .19, 1.60); g.fill();
    g.beginPath(); g.ellipse(0, 1.73, .185, .225, 0, 0, 7); g.fill();
    g.strokeStyle = "rgba(255,232,205,.5)"; g.lineWidth = .025; g.beginPath(); g.ellipse(0, 1.73, .18, .22, 0, .5, 2.6); g.stroke();
    g.restore();
  }
}
export { wait };
