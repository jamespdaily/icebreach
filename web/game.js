import init, { WebSession } from "./engine/icebreach_web.js";
import bytes from "./engine/bytes.js";
import { Stage, STYLES, wait } from "./stage.js";
import * as sound from "./sound.js";

const $ = (selector) => document.querySelector(selector);
const el = (tag, props = {}, ...children) => { const node = Object.assign(document.createElement(tag), props); node.append(...children.filter((c) => c !== null && c !== undefined && c !== "")); return node; };
const plural = (n, word) => (n === 1 ? word : word + "s");

const stage = new Stage($("#picture"), $("#effects"));
let session, scene, options = [], busy = true, counts = {}, picks = [], over = false;

// ---- drawing what the engine says

function render() {
  scene = JSON.parse(session.scene());
  counts = { credits: scene.credits, clicks: scene.clicks, corp: scene.corp_credits };
  const at = scene.run?.ice;
  if (at) heading(at.title, `${at.kind}. Strength ${at.strength}`);
  else if (scene.run) heading(scene.run.server, scene.run.at_ice ? "Something is standing in the fog" : "You're at the server");
  else heading("Remote 1", remoteStory());
  drawSubroutines(at, scene.run?.broken);
  drawCounts(); drawRig(); drawHand(); drawPrompt();
  $("#undo").disabled = !scene.can_undo || over;
}

function remoteStory() {
  const remote = scene.servers.find((s) => s.remote); if (!remote) return "";
  const known = remote.ice.toReversed().flatMap((ice) => ice?.title ?? []), hidden = remote.ice.length - known.length;
  if (hidden) known.push(`${hidden} hidden ${plural(hidden, "piece")} of ice`);
  return `Behind ${known.join(", ").replace(/, ([^,]*)$/, " and $1")}`;
}
function heading(title, detail) { $("#where h1").textContent = title; $("#where p").textContent = detail; }

function drawCounts(next = {}) {
  const value = (key, now) => (next[key] ? `${now}→${now - next[key]}` : `${now}`);
  const rows = [["credits", counts.credits], ["clicks", counts.clicks]];
  $("#you").replaceChildren(...rows.map(([key, now]) => el("div", { id: `count-${key}`, className: next[key] ? "maybe" : "" }, el("dt", { textContent: plural(now, key.slice(0, -1)) }), el("dd", { textContent: value(key, now) }))));
  if (scene.run_credits) $("#you").append(el("div", {}, el("dt", { textContent: "for this run" }), el("dd", { textContent: `+${scene.run_credits}` })));
  $("#corp").textContent = `Corp has ${counts.corp} ${plural(counts.corp, "credit")}`;
}

const tone = (card) => STYLES[card.style]?.ink ?? "#fff1e0";
function optionFor(card, group) { return options.findIndex((o) => o.group === group && o.card === card.id); }

function drawRig() {
  options = scene.prompt?.options ?? [];
  $("#rig").replaceChildren(...scene.rig.map((card) => {
    const index = optionFor(card, "rig"), detail = card.strength !== null ? `Strength ${card.strength}` : `${card.credits} credits`;
    const node = el(index >= 0 ? "button" : "div", { title: card.text }, card.title, el("small", { textContent: detail }));
    node.style.setProperty("--tone", tone(card)); if (index >= 0) node.onclick = () => pick(index); return node;
  }));
}

function drawHand() {
  $("#hand").replaceChildren(...scene.hand.map((card) => {
    const index = optionFor(card, "hand"), option = options[index];
    const credits = option?.costs.find(([, unit]) => unit === "credit")?.[0] ?? (option ? 0 : card.cost);
    const node = el("button", { type: "button", title: card.text }, el("b", { textContent: card.title }), el("span", {}, el("i", { textContent: card.kind, style: "font-style:normal" }), el("i", { textContent: `${credits}`, style: "font-style:normal;font-weight:600" })));
    node.style.setProperty("--tone", tone(card)); node.dataset.title = card.title;
    if (option) { node.onclick = () => pick(index); hint(node, option, card); }
    else { node.setAttribute("aria-disabled", "true"); node.onpointerenter = () => explain(`${card.title}. ${card.text}`); node.onpointerleave = () => explain(); }
    return node;
  }));
}

let detail = "";
function explain(text) { $("#prompt > p").textContent = text ?? detail; }

function drawPrompt() {
  const prompt = scene.prompt; $("#prompt").hidden = !prompt; if (!prompt) return;
  detail = prompt.detail; $("#prompt h2").textContent = prompt.title; explain();
  const row = (option) => {
    const index = options.indexOf(option);
    const cost = el("span", { className: "cost" }, ...option.costs.map(([n, unit]) => el("span", {}, el("em", { textContent: n }), el("small", { textContent: plural(n, unit) }))));
    const node = el("button", { type: "button" }, el("span", {}, el("b", { textContent: option.label }), option.detail), option.costs.length ? cost : "");
    node.onclick = () => pick(index); hint(node, option); return node;
  };
  const inPanel = options.filter((o) => !["hand", "rig"].includes(o.group));
  const order = (o) => (o.label.startsWith("Run Remote") ? 0 : 1);
  const runs = inPanel.filter((o) => o.group === "run").sort((a, b) => order(a) - order(b)), basic = inPanel.filter((o) => o.group === "basic"), rest = inPanel.filter((o) => !["run", "basic"].includes(o.group));
  const small = (list) => (list.length ? el("div", { className: "two" }, ...list.map(row)) : "");
  const cards = options.filter((o) => o.group === "hand" || o.group === "rig");
  $("#options").replaceChildren(...rest.map(row), ...runs.map(row), small(basic), ...(cards.length && !inPanel.length ? cards.map(row) : []));
  if (basic.length) detail += " Or use a card from your hand."; explain();
  $("#prompt").scrollTop = 0;
}

// While an option is highlighted, show what picking it would do.
function hint(node, option, card) {
  const on = () => {
    if (busy) return; const cost = {}; for (const [n, unit] of option.costs) cost[unit + "s"] = n; drawCounts(cost);
    if (card) explain(`${option.label}. ${card.text}`);
    if (option.breaks) { stage.preview = { breaks: option.breaks, style: styleOf(option) }; markSubroutines(option.breaks); }
  };
  const off = () => { if (busy) return; stage.preview = null; drawCounts(); markSubroutines(); if (card) explain(); };
  node.onpointerenter = on; node.onpointerleave = off; node.onfocus = on; node.onblur = off;
}
function styleOf(option) { return scene.rig.find((card) => option.detail.startsWith(card.title))?.style ?? "plain"; }

function drawSubroutines(ice, broken = []) {
  $("#subroutines").replaceChildren(...(ice?.subroutines ?? []).map(([main, more], i) => {
    const node = el("li", { className: `${stage.lit[i] > .3 ? "on" : ""} ${broken[i] ? "gone on" : ""}` }, el("b", { textContent: main }), el("span", { textContent: more }), el("i")); return node;
  })); place();
}
function markSubroutines(breaks) { [...$("#subroutines").children].forEach((li, i) => { li.classList.toggle("breaks", !!breaks?.[i]); li.classList.toggle("fires", !!breaks && !breaks[i] && !li.classList.contains("gone")); }); }
function place() {
  [...$("#subroutines").children].forEach((li, i) => {
    const bar = stage.bar(i); if (!bar) return; li.style.top = `${bar.y + bar.h / 2 - (stage.tall ? 9 : 13)}px`;
    const line = li.lastChild, left = li.offsetLeft, text = li.firstChild; const range = document.createRange(); range.selectNodeContents(text);
    const start = range.getBoundingClientRect().width + 14, width = bar.x - left - start - 12; line.style.left = `${start}px`; line.style.width = `${Math.max(0, width)}px`;
  });
}
stage.onframe = place;

// ---- playing out what happened

let hush;
function say(text, ms = 1700) { if (!text) return; const c = $("#caption"); c.textContent = text; c.classList.add("on"); clearTimeout(hush); hush = setTimeout(() => c.classList.remove("on"), ms); }
function count(key, change) {
  counts[key] += change; drawCounts(); if (key === "corp") return;
  const node = $(`#count-${key}`); node?.classList.add("changed"); setTimeout(() => node?.classList.remove("changed"), 350);
}
let iceAhead = null, inRun = false;

const PLAY = {
  async credits_gained(b) { count(b.runner ? "credits" : "corp", b.amount); sound.play("coin"); await stage.pause(160); },
  async credits_spent(b) { count(b.runner ? "credits" : "corp", -b.amount); sound.play("tick"); await stage.pause(b.runner ? 140 : 60); },
  async clicks_spent(b) { if (b.runner) { count("clicks", -b.amount); await stage.pause(120); } },
  async played(b) { say(b.say); await stage.pause(650); },
  async installed(b) { say(b.say); sound.play("boost"); await stage.pause(900); },
  async advanced(b) { say(b.say); sound.play("tick"); await stage.pause(900); },
  async drew(b) { if (b.runner) { say(`You drew ${b.titles.join(", ")}`); await stage.pause(900); } },
  async run_began(b) { inRun = true; heading(b.server, "Going in"); say(`Running ${b.server}`, 1300); },
  async ice_approached() { iceAhead = true; heading("Hidden ice", "Something is standing in the fog"); drawSubroutines(); sound.play("walk"); sound.mood("gate"); await stage.enter("gate", { fog: .42 }); await stage.pause(300); },
  async rezzed(b) {
    if (!b.ice) { say(`${b.titles[0]} turns up`); return stage.pause(900); }
    say(`The Corp rezzes ${b.ice.title}`, 2600); sound.mood(b.ice.place); await stage.pause(500); setTimeout(() => sound.play("rez"), 500);
    const lit = (i) => { sound.play("ignite", i); $("#subroutines").children[i]?.classList.add("on"); };
    setTimeout(() => { heading(b.ice.title, `${b.ice.kind}. Strength ${b.ice.strength}`); drawSubroutines(b.ice); }, 820 / stage.hurry);
    await stage.reveal(b.ice.place, b.ice.subroutines.length, lit);
  },
  // Ice met before in the same turn is already face up.
  async ice_encountered(b) {
    if (stage.place === b.ice.place) return; heading(b.ice.title, `${b.ice.kind}. Strength ${b.ice.strength}`); sound.mood(b.ice.place); sound.play("rez");
    await stage.reveal(b.ice.place, b.ice.subroutines.length, (i) => sound.play("ignite", i)); drawSubroutines(b.ice); [...$("#subroutines").children].forEach((li) => li.classList.add("on"));
  },
  async strength_gained(b) { say(`${b.titles[0]} gets stronger`, 700); sound.play("boost"); await stage.pause(170); },
  async subroutine_broken(b) { sound.play(STYLES[b.style] ? b.style : "plain"); $("#subroutines").children[b.index]?.classList.add("gone"); await stage.crack(b.index, b.style); },
  async subroutine_fired(b) { say(b.say, 1100); sound.play("fire"); await stage.fire(b.index); },
  async damage(b) {
    sound.play("damage"); $("#game").classList.add("showhand"); const cards = [...$("#hand").children]; const lost = b.titles.slice();
    $("#hand").style.cssText = "opacity:1;transform:none"; for (const card of cards) { const i = lost.indexOf(card.dataset.title); if (i >= 0 && !card.classList.contains("lost")) { lost.splice(i, 1); card.classList.add("lost"); } }
    say(b.say, 2200); await stage.strike(b.amount); await stage.pause(900); $("#hand").style.cssText = "";
  },
  async ice_passed(b) { if (!b.amount) { say(b.say, 1500); await stage.pause(1100); } drawSubroutines(); },
  async server_approached(b) { heading(b.server, "You're at the server"); drawSubroutines(); sound.play("walk"); sound.mood("vault"); await stage.enter("vault", { fog: .05 }); },
  async run_succeeded(b) { if (stage.place !== "vault") await PLAY.server_approached(b); say(b.say, 1500); sound.play("door"); await stage.to(1100, { door: 3.2 }); },
  async accessed(b) { if (!b.titles.length) return; const box = $("#reveal"); box.hidden = false; box.replaceChildren(el("div", {}, el("b", { textContent: b.titles[0] }), el("i"), el("span", { textContent: "You found this" }))); sound.play("ignite", 1); await stage.pause(1500); if (!scene.stealing) box.hidden = true; },
  async stolen(b) { const box = $("#reveal"); box.hidden = false; box.replaceChildren(el("div", {}, el("b", { textContent: b.titles[0] }), el("i"), el("span", { textContent: "Agenda. Yours now." }))); sound.play("steal"); stage.flashColour = [1.8, 1.2, .6]; await stage.to(260, { flash: .9 }); stage.to(1800, { flash: 0, door: 4 }); await stage.pause(2300); box.hidden = true; },
  async jacked_out() { say("You pull the plug", 1300); sound.play("out"); },
  async run_ended(b) { inRun = false; $("#reveal").hidden = true; if (b.amount) { await stage.to(600, { door: 1 }); return; } say(b.say, 1500); drawSubroutines(); sound.play("out"); sound.mood("vault"); await stage.leave(); },
  async trashed(b) { if (b.titles.length && !b.runner) { say(`${b.titles[0]} is trashed`); await stage.pause(700); } },
  async turn(b) { say(b.say, 1500); await stage.pause(1300); },
  async scored(b) { say(b.say, 2200); sound.play("lose"); stage.shake = 1; await stage.pause(1900); },
};

async function pick(index) {
  if (busy || over || !options[index]) return;
  setBusy(true); stage.preview = null; markSubroutines(); drawCounts(); picks.push(index);
  const beats = JSON.parse(session.choose(index));
  for (const beat of beats) await PLAY[beat.kind]?.(beat);
  stage.hurry = 1; render();
  if (scene.ending) return finish(scene.ending);
  setBusy(false); $("#prompt h2").focus({ preventScroll: true });
}
function setBusy(value) { busy = value; document.body.classList.toggle("busy", value); }

function finish({ won, title, detail }) {
  over = true; if (!won) { sound.play("lose"); stage.to(1500, { fog: 1.5, door: .1 }); }
  const cover = $("#cover"); cover.firstElementChild.replaceChildren(el("h1", { textContent: title }), el("p", { textContent: detail }), el("p", { textContent: won ? "There is more than one way in. Can you do it and keep more?" : "Same cards, same server. Try something else." }));
  const again = el("button", { type: "button", textContent: "Play it again" }); again.onclick = begin; cover.firstElementChild.append(again); cover.classList.remove("away"); $("#game").style.opacity = 0; again.focus({ preventScroll: true });
}

function begin() {
  session = new WebSession(); picks = []; over = false; sound.wake(); sound.mood("vault");
  stage.show("vault"); Object.assign(stage, { fog: .15, door: 1, flash: 0, hurry: 1 }); stage.cam.z = 0;
  $("#cover").classList.add("away"); $("#game").hidden = false; $("#game").style.opacity = 1; setBusy(false); render();
}

$("#undo").onclick = () => { if (busy || !session.undo()) return; picks.push(-1); sound.play("tick"); render(); restage(); };
// Undo never crosses a reveal, so the place can only change back to the avenue.
function restage() { const at = scene.run?.ice?.place ?? (scene.run?.at_ice ? "gate" : "vault"); if (stage.place !== at) stage.show(at); stage.lit = [0, 1, 2].map((i) => (scene.run?.ice?.subroutines[i] && !scene.run.broken[i] ? 1 : 0)); stage.tint = stage.tint.map(() => [2.5, 3, 3.1]); drawSubroutines(scene.run?.ice, scene.run?.broken); }

let on = true; try { on = localStorage.getItem("sound") !== "off"; } catch {}
const showSound = () => { sound.setMuted(!on); $("#sound").textContent = on ? "Sound on" : "Sound off"; $("#sound").setAttribute("aria-pressed", on); };
$("#sound").onclick = () => { on = !on; showSound(); try { localStorage.setItem("sound", on ? "on" : "off"); } catch {} };
addEventListener("pointerdown", () => { if (busy && !over) stage.hurry = 3.5; }, true);
addEventListener("keydown", (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey) return; if (busy && e.key === " ") stage.hurry = 3.5;
  if (e.key === "u") $("#undo").click(); if (e.key === "m") $("#sound").click();
  if (e.key >= "1" && e.key <= "9") $("#options").querySelectorAll("button")[e.key - 1]?.click();
});
showSound();

// A new version reloads the page: play the same choices again to get back here.
const hot = window.claude?.hot; hot?.snapshot?.(() => ({ picks, over }));
async function boot(saved) {
  stage.show("vault"); stage.start(); const button = $("#begin");
  try { await Promise.all([init({ module_or_path: Uint8Array.from(atob(bytes), (c) => c.charCodeAt(0)) }), stage.load((part) => { button.textContent = `Loading ${Math.round(part * 100)}%`; })]); }
  catch (error) { button.textContent = "Could not load. Reload to try again."; console.error(error); return; }
  button.textContent = "Start"; button.disabled = false; button.onclick = begin;
  if (saved?.picks?.length && !saved.over) { begin(); for (const p of saved.picks) p < 0 ? session.undo() : session.choose(p); picks = saved.picks; render(); if (scene.ending) finish(scene.ending); else restage(); }
}
hot?.ready ? hot.ready(boot) : boot(hot?.data);
