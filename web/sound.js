// Every sound is made here, from oscillators and noise. Nothing is a recording.
let audio, out, hiss, drone, muted = false;
const NOTES = { gate: 49, lotus: 55, gatekeeper: 41.2, vault: 46.2, wall: 43.65, arch: 58.27, eye: 51.91, city: 36.7 };

export function setMuted(value) { muted = value; if (out) out.gain.linearRampToValueAtTime(muted ? 0 : .5, audio.currentTime + .1); }

// Browsers only allow sound after a click, so this runs on the first one.
export function wake() {
  if (audio) return void audio.resume();
  try { audio = new AudioContext(); } catch { return; }
  out = audio.createGain(); out.gain.value = muted ? 0 : .5; const limit = audio.createDynamicsCompressor(); out.connect(limit).connect(audio.destination);
  const buffer = audio.createBuffer(1, audio.sampleRate * 2, audio.sampleRate), data = buffer.getChannelData(0);
  for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
  hiss = buffer;
  const filter = audio.createBiquadFilter(), level = audio.createGain(); filter.type = "lowpass"; filter.frequency.value = 170; level.gain.value = 0; level.gain.linearRampToValueAtTime(.20, audio.currentTime + 4);
  drone = [1, 1.004, 1.5, 2.003].map((ratio) => { const o = audio.createOscillator(); o.type = "sawtooth"; o.frequency.value = NOTES.city * ratio; o.connect(filter); o.start(); return { o, ratio }; });
  filter.connect(level).connect(out);
  const sway = audio.createOscillator(), depth = audio.createGain(); sway.frequency.value = .07; depth.gain.value = 70; sway.connect(depth).connect(filter.frequency); sway.start();
}

export function mood(place) { if (audio) for (const { o, ratio } of drone) o.frequency.exponentialRampToValueAtTime(NOTES[place] * ratio, audio.currentTime + 1.6); }

function tone(from, to, length, { type = "sine", level = .3, delay = 0 } = {}) {
  const at = audio.currentTime + delay, o = audio.createOscillator(), g = audio.createGain(); o.type = type;
  o.frequency.setValueAtTime(from, at); o.frequency.exponentialRampToValueAtTime(to, at + length);
  g.gain.setValueAtTime(0, at); g.gain.linearRampToValueAtTime(level, at + .008); g.gain.exponentialRampToValueAtTime(.0008, at + length);
  o.connect(g).connect(out); o.start(at); o.stop(at + length + .05);
}
function burst(from, to, length, { type = "bandpass", level = .3, delay = 0, q = 1, rise = .005 } = {}) {
  const at = audio.currentTime + delay, s = audio.createBufferSource(), f = audio.createBiquadFilter(), g = audio.createGain(); s.buffer = hiss; f.type = type; f.Q.value = q;
  f.frequency.setValueAtTime(from, at); f.frequency.exponentialRampToValueAtTime(to, at + length);
  g.gain.setValueAtTime(0, at); g.gain.linearRampToValueAtTime(level, at + rise); g.gain.exponentialRampToValueAtTime(.0008, at + length);
  s.connect(f).connect(g).connect(out); s.start(at, Math.random()); s.stop(at + length + .05);
}
const chord = (notes, length, level) => notes.forEach((n, i) => tone(n, n, length, { type: "triangle", level, delay: i * .07 }));

const SOUNDS = {
  tick: () => tone(900, 700, .05, { level: .06 }),
  card: () => burst(2600, 900, .12, { level: .10 }),
  coin: () => { tone(1300, 1250, .07, { type: "triangle", level: .07 }); tone(1950, 1900, .1, { type: "triangle", level: .05, delay: .05 }); },
  walk: () => { burst(300, 1500, 1.5, { level: .16, rise: 1.1, q: .6 }); tone(70, 150, 1.5, { level: .16 }); },
  rez: () => { tone(120, 28, 1.7, { level: .8 }); burst(900, 60, 1.6, { type: "lowpass", level: .5 }); tone(62, 58, 2.4, { type: "sawtooth", level: .10 }); },
  ignite: (i = 0) => { tone(330 * (1 + i * .19), 320 * (1 + i * .19), .7, { type: "triangle", level: .15 }); burst(3000, 900, .16, { level: .14 }); },
  boost: () => tone(220, 660, .22, { type: "sawtooth", level: .06 }),
  anarch: () => { burst(5200, 700, .5, { type: "highpass", level: .34 }); tone(170, 40, .4, { type: "square", level: .16 }); for (let i = 0; i < 7; i++) tone(2000 + Math.random() * 3200, 1500, .12, { level: .05, delay: .06 + Math.random() * .5 }); },
  criminal: () => { burst(700, 4200, .5, { level: .16, q: 6, rise: .2 }); tone(1760, 1760, .5, { level: .07, delay: .32 }); },
  shaper: () => [523, 659, 784, 988, 1175, 1568].forEach((n, i) => tone(n, n, .35, { type: "triangle", level: .08, delay: i * .055 })),
  plain: () => { burst(2400, 300, .6, { level: .16 }); tone(440, 110, .6, { level: .12 }); },
  fire: () => { tone(95, 50, .6, { type: "sawtooth", level: .28 }); burst(500, 120, .5, { type: "lowpass", level: .4 }); },
  damage: () => { burst(4000, 90, .9, { type: "lowpass", level: .7 }); tone(210, 34, .8, { type: "square", level: .24 }); },
  door: () => { chord([185, 277, 370, 554], 2.4, .08); burst(200, 2200, 1.4, { level: .10, rise: .9 }); },
  steal: () => { chord([277, 370, 466, 554, 740, 932], 3, .12); tone(60, 40, 1.4, { level: .5 }); },
  lose: () => { tone(98, 46, 2.4, { type: "sawtooth", level: .18 }); tone(103, 47, 2.4, { type: "sawtooth", level: .14 }); },
  out: () => { burst(1800, 160, .9, { level: .22 }); tone(240, 60, .8, { level: .18 }); },
};
export function play(name, ...args) { if (audio && !muted) SOUNDS[name]?.(...args); }
