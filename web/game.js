import init, { WebSession } from "./engine/icebreach_web.js";
import bytes from "./engine/bytes.js";
import { CARDS, art, artOf, thumbOf, cardFace, el, symbol } from "./cardface.js";
import { Skyline } from "./skyline.js";
import { PLACES, Stage, STYLES } from "./stage.js";
import * as sound from "./sound.js";

const $ = (selector) => document.querySelector(selector);
const plural = (n, word) => (n === 1 ? word : word + "s");
const press = () => (matchMedia("(hover: none)").matches ? "Tap again" : "Click");

const stage = new Stage($("#picture"), $("#effects")), skyline = new Skyline($("#city"));
let session, scene, board, options = [], busy = true, over = true, counts = {}, open = null, log = [];

const remember = { get(key) { try { return localStorage.getItem(key); } catch { return null; } }, set(key, value) { try { value === null ? localStorage.removeItem(key) : localStorage.setItem(key, value); } catch {} } };

// ---- drawing what the engine says

function render() {
  scene = JSON.parse(session.scene()); options = scene.prompt?.options ?? []; counts = { credits: scene.credits, clicks: scene.clicks };
  $("#turn").textContent = scene.yours ? "Your turn" : "The Corp's turn";
  drawBoard(scene.board); drawMe(); drawHand(); drawRig(); drawRun(); drawPrompt();
  $("#undo").disabled = !scene.can_undo || over;
}

function drawBoard(next, still) {
  board = next; skyline.update(board.servers, { still }); drawCorp(); drawLabels(); if (open) openServer(open, true);
}

function drawCorp() {
  const stat = (value, label) => el("span", { className: "stat" }, el("b", { textContent: value }), label);
  $("#corp").replaceChildren(art("the_syndicate_profit_over_principle"), el("strong", { textContent: "The Syndicate" }), stat(board.credits, symbol("credit")), stat(board.hand, "in HQ"), stat(board.deck, "in R&D"));
  const track = (who, points, cards, tone) => { const node = el("span", { className: `track ${tone}` }, el("span", { textContent: `${who} ${points}` }), el("span", { className: "pips" }, Array.from({ length: scene.points_to_win }, (_, i) => el("i", { className: i < points ? "on" : "" })))); node.title = cards.map((name) => CARDS[name].title).join(", ") || "Nothing yet"; return node; };
  $("#score").replaceChildren(track("You", scene.points, scene.stolen, "you"), track("Corp", board.points, board.scored, "them"));
}

const tone = (card) => STYLES[card.style]?.ink ?? "#d8c3ad";
const optionFor = (card, group) => options.findIndex((o) => o.group === group && o.card === card.id);
const optionNamed = (group, test = () => true) => options.findIndex((o) => o.group === group && test(o));
const amount = (option, unit) => option?.costs.find(([, u]) => u === unit)?.[0] ?? 0;
const costOf = (costs) => el("span", { className: "price" }, costs.map(([n, unit]) => el("span", {}, `${n}`, symbol(unit))));

function drawMe(next = {}) {
  const { credits, clicks } = counts, spent = next.clicks ?? 0;
  const act = (index, ...inside) => { const node = el("button", { type: "button", disabled: index < 0 }, ...inside); node.onclick = () => pick(index); if (index >= 0) hint(node, options[index]); return node; };
  const end = optionNamed("turn"), basic = (word) => optionNamed("basic", (o) => o.label.includes(word));
  $("#me").replaceChildren(
    el("div", { className: "line" }, el("span", { id: "money", className: next.credits ? "maybe" : "" }, `${next.credits ? credits - next.credits : credits}`, symbol("credit"), scene.run_credits ? el("small", { textContent: `+${scene.run_credits} this run` }) : null),
      el("span", { id: "time" }, el("span", { className: "clicks" }, Array.from({ length: Math.max(4, clicks) }, (_, i) => { const s = symbol("click"); s.classList.add(i < clicks - spent ? "left" : i < clicks ? "maybe" : "spent"); return s; })), el("small", { textContent: `${clicks} ${plural(clicks, "click")} left` }))),
    el("p", {}, `${scene.deck} in stack, `, heap()),
    end >= 0 ? el("div", { className: "acts" }, Object.assign(act(end, "End turn"), { className: "main" })) : el("div", { className: "acts" }, act(basic("credit"), "Gain 1", symbol("credit")), act(basic("Draw"), "Draw 1 card")));
}
function heap() { const node = el("button", { type: "button", className: "plain", textContent: `${scene.heap.length} in heap`, disabled: !scene.heap.length }); node.onclick = () => pile("Your heap", scene.heap); return node; }

function drawHand() {
  $("#hand").replaceChildren(...scene.hand.map((card) => {
    const index = optionFor(card, "hand"), option = options[index], discard = scene.prompt?.kind === "Discard";
    const node = cardFace(card.name, { tag: "button", now: { cost: option && !discard ? amount(option, "credit") : undefined } }), slot = el("div", { className: "slot" }, node);
    if (option) { node.onclick = () => pick(index); hint(node, option); } else if (scene.prompt?.kind !== "Mulligan") node.setAttribute("aria-disabled", "true");
    if (discard) node.classList.add(option ? "toss" : "tossed"); inspectable(node, card.name, "hand", option); return slot;
  }));
}

function drawRig() {
  const cells = scene.rig.map((card) => {
    const index = optionFor(card, "rig"), node = el(index >= 0 ? "button" : "div", { className: `cell ${index >= 0 ? "ready" : ""}` }, art(card.name), el("span", { textContent: CARDS[card.name].title }), card.credits ? el("b", {}, `${card.credits}`, symbol("credit")) : card.strength !== null ? el("b", { textContent: card.strength }) : null);
    node.style.setProperty("--tone", tone(card)); if (index >= 0) { node.type = "button"; node.onclick = () => pick(index); hint(node, options[index]); } inspectable(node, card.name, "rig", options[index]); return node;
  });
  $("#rig").replaceChildren(el("p", {}, el("span", { textContent: "Your rig" }), el("span", {}, `${scene.memory[0]} of ${scene.memory[1]}`, symbol("mu"))),
    cells.length ? el("div", { className: "grid" }, cells) : el("div", { className: "empty", textContent: "Nothing installed yet. Programs, hardware and resources you play will sit here." }));
}

// ---- the skyline's labels

const ICONS = { Archives: "archives", "R&D": "rd", HQ: "hq" };
let tags = [], chips = [];
function drawLabels() {
  const inside = (server) => {
    if (server.name === "HQ") return `${board.hand} ${plural(board.hand, "card")}`; if (server.name === "R&D") return `${board.deck} ${plural(board.deck, "card")}`;
    if (server.name === "Archives") { const n = board.archives[0].length + board.archives[1]; return n ? `${n} ${plural(n, "card")}` : "Empty"; }
    return "";
  };
  tags = board.servers.map((server) => {
    const target = scene.prompt?.kind === "Server" ? optionNamed("run", (o) => o.server === server.name) : -1, text = inside(server);
    const root = server.root.map((card) => el("span", { className: "root" }, card.name && art(card.name), el("small", {}, card.name ? CARDS[card.name].title : "Facedown card", card.credits > 0 && [` ${card.credits}`, symbol("credit")], card.advancement > 0 && [` ${card.advancement}`, symbol("advancement")])));
    const node = el("button", { type: "button", className: `tag ${target >= 0 ? "target" : ""}` }, root.filter(() => server.root.length), el("strong", {}, ICONS[server.name] && symbol(ICONS[server.name]), server.name), text && el("small", { textContent: text }), target >= 0 && el("em", { textContent: "Run" }));
    node.onclick = () => { if (target >= 0) return pick(target); openServer(server.name); $("#server button")?.focus({ preventScroll: true }); }; node.onpointerenter = () => openServer(server.name);
    node.dataset.server = server.name; return node;
  });
  chips = board.servers.flatMap((server) => server.ice.map((piece, index) => piece.ice && { server: server.name, index, node: iceChip(piece.ice) }).filter(Boolean));
  $("#labels").replaceChildren(...tags, ...chips.map((chip) => chip.node));
}
function iceChip(ice) { const node = el("span", { className: "chip" }, el("span", { textContent: ice.title }), el("b", { textContent: ice.strength })); inspectable(node, ice.name, "near"); return node; }

// What the Runner knows about a server, and the button to run it.
function openServer(name, again) {
  if (!again && (busy || over || scene.run || name === open)) return; const server = board.servers.find((s) => s.name === name); if (!server) return closeServer();
  if (!again) sound.play("tick"); open = name; skyline.hot = name;
  const run = optionNamed("run", (o) => o.server === name), tolls = run >= 0 ? JSON.parse(session.forecast(name)) : [], total = { credit: 0, click: 0 }; let certain = true;
  const rows = server.ice.toReversed().map((piece) => {
    if (!piece.ice) { certain = false; return el("li", {}, el("strong", { textContent: "Unrezzed ice" }), el("span", { textContent: "Could be anything" }), el("b", { textContent: "?" })); }
    const toll = tolls.find((t) => t.id === piece.id), row = (text, cost) => { const node = el("li", {}, el("strong", { textContent: piece.ice.title }), el("span", { textContent: text }), cost); inspectable(node, piece.ice.name, "near"); return node; };
    if (toll?.costs) { for (const [n, unit] of toll.costs) total[unit] += n; return row(toll.with.map((n) => CARDS[n].title).join(", ") || "Losing clicks", costOf(toll.costs)); }
    certain = false; return row(run < 0 ? piece.ice.kind : toll ? "Can't break every subroutine" : "Behind ice you can't break", el("b", { textContent: run < 0 ? piece.ice.strength : "!" }));
  });
  const root = server.root.map((card) => { const node = el("li", {}, el("strong", { textContent: card.name ? CARDS[card.name].title : "Facedown card" }), el("span", { textContent: card.name ? CARDS[card.name].type : card.advancement ? "Advanced" : "In the root" }), el("span", { className: "price" }, card.credits > 0 && el("span", {}, `${card.credits}`, symbol("credit")), card.advancement > 0 && el("span", {}, `${card.advancement}`, symbol("advancement")))); if (card.name) inspectable(node, card.name, "near"); return node; });
  const about = { HQ: "The Corp's hand. Access 1 card at random.", "R&D": "The Corp's deck. Access the top card.", Archives: "The Corp's discard pile. Access all of it." }[name] ?? (root.length ? "Remote server. Access every card in its root." : "Remote server. Its root is empty.");
  const costs = total.credit ? [`${certain ? "" : "at least "}${total.credit} of your ${counts.credits + scene.run_credits}`, symbol("credit")] : server.ice.length ? [] : ["No ice"];
  const go = el("button", { type: "button", disabled: run < 0 }, el("span", {}, scene.prompt?.kind === "Action" && symbol("click"), `Run ${name}`), el("small", {}, ...(run < 0 ? ["Not now"] : costs))); go.onclick = () => pick(run);
  const seen = board.archives[0]; const look = name === "Archives" && seen.length ? el("button", { type: "button", className: "plain", textContent: `Look at ${seen.length} face up` }) : null; if (look) look.onclick = () => pile("Archives, face up", seen);
  $("#server").replaceChildren(el("h2", { textContent: name }), el("p", {}, about, look && " ", look), rows.length + root.length ? el("ol", {}, rows, root) : "", go); $("#server").hidden = false; placeServer();
}
function closeServer() { open = null; skyline.hot = null; $("#server").hidden = true; }

function placeServer() {
  const box = $("#server"), tower = skyline.towers.find((t) => t.name === open), at = tower && skyline.top(tower); if (!at) return;
  const { offsetWidth: w, offsetHeight: h } = box, x = Math.max(12, Math.min(innerWidth - w - 12, at.x - w / 2)), y = Math.max(72, Math.min(at.y - h + 6, innerHeight - 250 - h)); box.style.transform = `translate(${x}px, ${y}px)`;
}
function placeLabels() {
  for (const node of tags) { const tower = skyline.towers.find((t) => t.name === node.dataset.server), at = tower && skyline.top(tower); if (!at) continue; const drop = (1 - tower.rise) * 90; node.style.transform = `translate(-50%, -100%) translate(${at.x}px, ${Math.max(66 + node.offsetHeight, at.y - 6) + drop}px)`; node.style.opacity = open === tower.name ? 0 : tower.rise; }
  for (const { node, server, index } of chips) { const tower = skyline.towers.find((t) => t.name === server), at = tower?.ice[index] && skyline.project(tower.x, -1, skyline.depth(tower, index) - 6); if (at) { node.style.transform = `translate(-50%, -50%) translate(${at.x}px, ${at.y}px)`; node.style.opacity = tower.ice[index].lit; } }
  if (open) placeServer();
}

let leaving;
addEventListener("pointermove", (e) => {
  if (busy || over || scene?.run || view() !== "city") return; const over_ = e.target.closest?.("#server, .tag, #inspect");
  const name = over_ ? open ?? over_.dataset?.server : e.target.closest?.("footer, header, #prompt, dialog, #log") ? null : skyline.pick(e.clientX, e.clientY);
  clearTimeout(leaving); if (name) openServer(name); else if (open) leaving = setTimeout(closeServer, 260);
});
$("#city").addEventListener("click", (e) => { if (busy || over) return; const name = skyline.pick(e.clientX, e.clientY); if (!name) return closeServer(); const target = scene.prompt?.kind === "Server" ? optionNamed("run", (o) => o.server === name) : -1; if (target >= 0) pick(target); else openServer(name); });

// ---- looking at a card up close

function inspectable(node, name, where, option) {
  const on = () => inspect(name, where, node, option), off = () => { $("#inspect").hidden = true; };
  node.addEventListener("pointerenter", on); node.addEventListener("pointerleave", off); node.addEventListener("focus", on); node.addEventListener("blur", off);
  // With a finger there is no pointing without pressing, so the first tap on
  // one of your cards only shows it. A second tap plays it.
  if (!option) return; const act = node.onclick;
  node.onpointerdown = (e) => { node.touched = e.pointerType === "touch"; };
  node.onclick = (e) => { if (node.touched && read !== node) { read = node; on(); return; } read = null; act(e); };
}
let read = null;
function inspect(name, where, node, option) {
  if ((busy && where === "hand") || node.classList.contains("gone")) return; const box = $("#inspect"), at = node.getBoundingClientRect();
  const face = cardFace(name, { big: true, now: { cost: option && where === "hand" && scene.prompt.kind === "Action" ? amount(option, "credit") : undefined } });
  if (where === "hand" && scene.prompt?.kind !== "Mulligan") face.append(el("span", { className: "verb", textContent: option ? { Play: `${press()} to play`, Install: `${press()} to install`, Discard: `${press()} to discard` }[option.label.split(" ")[0]] ?? "" : { Action: "You can't play this now", Discard: "Going to your heap" }[scene.prompt?.kind] ?? "Not now" }));
  if (where === "rig" && option) face.append(el("span", { className: "verb", textContent: `${press()} to use` }));
  box.replaceChildren(face); box.hidden = false; const w = box.offsetWidth, h = box.offsetHeight;
  let x = at.left + at.width / 2 - w / 2, y = where === "hand" ? innerHeight - h - 14 : at.top - h - 12;
  if (where === "near") { x = at.right + 14; if (x + w > innerWidth - 12) x = at.left - w - 14; y = at.top - 40; }
  box.style.transform = `translate(${Math.max(12, Math.min(innerWidth - w - 12, x))}px, ${Math.max(68, Math.min(innerHeight - h - 14, y))}px)`;
}
function pile(title, names) { const box = $("#about"); const close = el("button", { type: "button", textContent: "Close" }); close.onclick = () => box.close(); box.replaceChildren(el("h2", { textContent: title }), el("div", { className: "pile" }, names.map((name) => cardFace(name, { big: true }))), close); box.showModal(); }

// A card held up in the middle for everyone to see.
async function show(name, note, ms) { const box = $("#show"); box.replaceChildren(cardFace(name, { big: true }), note ? el("p", { textContent: note }) : ""); box.hidden = false; box.classList.remove("glow"); $("#caption").classList.remove("on"); if (ms) { await stage.pause(ms); box.hidden = true; } }

// ---- a run

const view = () => document.body.dataset.view;
function setView(name) { document.body.dataset.view = name; stage.hidden = name !== "run"; skyline.shown = name !== "run"; if (name === "run") { closeServer(); } }

function heading(title, detail) { $("#where h1").textContent = title; $("#where p").textContent = detail; }
function drawRun() {
  const run = scene.run, at = run?.ice; if (!run) return;
  if (at) heading(at.title, `${at.kind}. Strength ${at.strength}`); else heading(run.server, run.at_ice ? "Unrezzed ice ahead" : ["Access", "TrashAccessed"].includes(scene.prompt?.kind) ? "Breaching the server" : "Approaching the server");
  drawSubroutines(at, run.broken);
}
function drawSubroutines(ice, broken = []) {
  $("#subroutines").replaceChildren(...(ice?.subroutines ?? []).map(([main, more], i) => el("li", { className: `${stage.lit[i] > .3 ? "on" : ""} ${broken[i] ? "gone on" : ""}` }, el("b", { textContent: main }), el("span", { textContent: more }), el("i")))); placeSubroutines();
}
function markSubroutines(breaks) { [...$("#subroutines").children].forEach((li, i) => { li.classList.toggle("breaks", !!breaks?.[i]); li.classList.toggle("fires", !!breaks && !breaks[i] && !li.classList.contains("gone")); }); }
function placeSubroutines() {
  [...$("#subroutines").children].forEach((li, i) => {
    const bar = stage.bar(i); if (!bar) return; li.style.top = `${bar.y + bar.h / 2 - (stage.tall ? 9 : 13)}px`;
    const line = li.lastChild, range = document.createRange(); range.selectNodeContents(li.firstChild);
    const start = range.getBoundingClientRect().width + 14; line.style.left = `${start}px`; line.style.width = `${Math.max(0, bar.x - li.offsetLeft - start - 12)}px`;
  });
}

// ---- asking the player

function drawPrompt() {
  const prompt = scene.prompt, box = $("#prompt"), kind = prompt?.kind; box.hidden = !prompt || kind === "Action" || kind === "EndTurn"; if (box.hidden) { if (view() === "city") $("#show").hidden = true; return; }
  $("#prompt h2").textContent = prompt.title; $("#prompt > p").textContent = prompt.detail;
  const row = (option) => {
    const card = [...scene.hand, ...scene.rig].find((c) => c.id === option.card)?.name, index = options.indexOf(option);
    const node = el("button", { type: "button" }, el("span", {}, el("b", { textContent: option.label }), option.detail), option.costs.length ? costOf(option.costs) : ""); node.onclick = () => pick(index); hint(node, option); if (card) inspectable(node, card, "near"); return node;
  };
  const inPlace = kind === "Discard" || kind === "Server"; $("#options").replaceChildren(...(inPlace ? [] : options.map(row))); $("#options").classList.toggle("many", options.length > 5); box.scrollTop = 0;
}

// While an option is highlighted, show what picking it would do.
function hint(node, option) {
  const on = () => { if (busy) return; drawCounts({ credits: amount(option, "credit"), clicks: amount(option, "click") }); if (option.breaks) { stage.preview = { breaks: option.breaks, style: styleOf(option) }; markSubroutines(option.breaks); } };
  const off = () => { if (busy) return; stage.preview = null; drawCounts(); markSubroutines(); };
  node.addEventListener("pointerenter", on); node.addEventListener("pointerleave", off); node.addEventListener("focus", on); node.addEventListener("blur", off);
}
// Only the numbers: redrawing the buttons would drop the one being pressed.
function drawCounts(next = {}) {
  const money = $("#money"), left = counts.credits - Math.max(0, (next.credits ?? 0) - scene.run_credits); if (!money) return; money.firstChild.textContent = left; money.classList.toggle("maybe", left !== counts.credits);
  [...$("#time").querySelectorAll(".s")].forEach((s, i) => { s.className = `s click ${i < counts.clicks - (next.clicks ?? 0) ? "left" : i < counts.clicks ? "maybe" : "spent"}`; }); $("#time small").textContent = `${counts.clicks} ${plural(counts.clicks, "click")} left`;
}
function styleOf(option) { return scene.rig.find((card) => option.detail.startsWith(CARDS[card.name].title))?.style ?? "plain"; }

// ---- playing out what happened

let hush;
function say(text, ms = 1700) { if (!text) return; const c = $("#caption"); c.textContent = text; c.classList.add("on"); clearTimeout(hush); hush = setTimeout(() => c.classList.remove("on"), ms); }
function note(text) { if (!text) return; log.push(text); if (log.length > 60) log.shift(); $("#log").replaceChildren(...log.map((line) => el("li", { textContent: line, className: / turn$/.test(line) ? "new" : "" }))); $("#log").scrollTop = 1e6; }
function change(key, by) { counts[key] += by; drawCounts(); $("#money")?.classList.toggle("changed", key === "credits"); setTimeout(() => $("#money")?.classList.remove("changed"), 350); }
const inHand = (name) => [...$("#hand").querySelectorAll(".card:not(.gone)")].find((node) => node.dataset.card === name);
function leaveHand(name, how = "gone") { const node = inHand(name); node?.classList.add("gone", how); $("#inspect").hidden = true; }
function dark(ice) { return ice?.place ?? "gate"; }

const PLAY = {
  async credits_gained(b) { if (b.runner) change("credits", b.amount); else if (!b.board) { board.credits += b.amount; drawCorp(); } sound.play("coin"); if (!b.runner && b.say) say(b.say); await stage.pause(b.say ? 800 : 200); },
  async credits_spent(b) { if (b.runner) change("credits", -b.amount); else { board.credits -= b.amount; drawCorp(); } sound.play("tick"); await stage.pause(b.runner ? 140 : 60); },
  async clicks_gained(b) { if (b.runner) { counts.clicks = b.amount; drawCounts(); } },
  async clicks_spent(b) { if (b.runner) { change("clicks", -b.amount); await stage.pause(100); } },
  async mulliganed(b) { if (b.runner) $("#hand").replaceChildren(); say(b.say); await stage.pause(700); },
  async played(b) { if (b.runner) leaveHand(b.cards[0]); sound.play("card"); await show(b.cards[0], b.runner ? "" : b.say, b.runner ? 620 : 1500); },
  async installed(b) { sound.play("boost"); if (b.runner) { leaveHand(b.cards[0]); await show(b.cards[0], "", 520); } else { say(b.say); await stage.pause(1050); } },
  async advanced(b) { say(b.say); sound.play("ignite"); await stage.pause(950); },
  async drew(b) {
    if (!b.runner) return stage.pause(120);
    for (const name of b.cards) { const slot = el("div", { className: "slot new" }, cardFace(name)); $("#hand").append(slot); sound.play("card"); await stage.pause(180); } await stage.pause(320);
  },
  async discarded(b) { if (b.runner) { for (const name of b.cards) leaveHand(name, "lost"); await stage.pause(500); } else { say(b.say); await stage.pause(700); } },
  async run_began(b) { closeServer(); $("#prompt").hidden = true; heading(b.server, "Jacking in"); say(`Jacking in. Running ${b.server}`, 1300); sound.play("walk"); arriving = true; await skyline.fly(b.server); },
  async ice_approached(b) {
    const place = dark(b.ice), lit = b.ice?.subroutines.length ?? 0; if (b.ice) heading(b.ice.title, `${b.ice.kind}. Strength ${b.ice.strength}`); else heading("Unrezzed ice", "The Corp may rez it as you approach"); $("#subroutines").replaceChildren(); sound.mood(place);
    if (arriving) await arrive(place, lit); else { sound.play("walk"); await stage.enter(place, { fog: b.ice ? .08 : .42 }); }
    if (b.ice) { stage.lit = [0, 1, 2].map((i) => (i < lit ? 1 : 0)); drawSubroutines(b.ice); } await stage.pause(300);
  },
  async rezzed(b) {
    if (view() !== "run" || !b.ice || !scene.run && !arrived) { sound.play("ignite", 1); return show(b.cards[0], b.say, 1500); }
    say(`The Corp rezzes ${b.ice.title}`, 2600); sound.mood(b.ice.place); await stage.pause(500); setTimeout(() => sound.play("rez"), 500);
    const lit = (i) => { sound.play("ignite", i); $("#subroutines").children[i]?.classList.add("on"); };
    setTimeout(() => { heading(b.ice.title, `${b.ice.kind}. Strength ${b.ice.strength}`); drawSubroutines(b.ice); }, 820 / stage.hurry);
    await stage.reveal(b.ice.place, b.ice.subroutines.length, lit);
  },
  async strength_gained(b) { say(`${CARDS[b.cards[0]]?.title ?? "Your breaker"} gains strength`, 700); sound.play("boost"); await stage.pause(170); },
  async subroutine_broken(b) { sound.play(STYLES[b.style] ? b.style : "plain"); $("#subroutines").children[b.index]?.classList.add("gone"); await stage.crack(b.index, b.style); },
  async subroutine_fired(b) { say(b.say, 1100); sound.play("fire"); await stage.fire(b.index); },
  async damage(b) { sound.play("damage"); for (const name of b.cards) leaveHand(name, "lost"); say(b.say, 2200); await stage.strike(b.amount); await stage.pause(900); },
  async ice_passed(b) { if (!b.amount) { say(b.say, 1500); await stage.pause(1100); } $("#subroutines").replaceChildren(); },
  async server_approached(b) { heading(b.server, "Approaching the server"); $("#subroutines").replaceChildren(); sound.mood("vault"); if (arriving) return arrive("vault"); sound.play("walk"); await stage.enter("vault", { fog: .05 }); },
  async run_succeeded(b) { heading(b.server, "Breaching the server"); say(b.say, 1200); sound.play("door"); await stage.to(900, { door: 3.2 }); },
  async archives(b) { say(b.say, 2200); await stage.pause(1400); },
  async accessed(b) { if (!b.cards.length) return; sound.play("ignite", 1); await show(b.cards[0], "Accessed", 0); await stage.pause(1300); },
  async stolen(b) { scene.points += CARDS[b.cards[0]].points; scene.stolen.push(b.cards[0]); drawCorp(); await show(b.cards[0], "Stolen", 0); $("#show").classList.add("glow"); sound.play("steal"); stage.flashColour = [1.8, 1.2, .6]; await stage.to(260, { flash: .9 }); stage.to(1500, { flash: 0, door: 4 }); await stage.pause(1900); $("#show").hidden = true; },
  async jacked_out() { say("You jack out", 1300); sound.play("out"); },
  async run_ended(b) { $("#show").hidden = true; if (!b.amount) { say(b.say, 1500); sound.play("out"); } $("#subroutines").replaceChildren(); sound.mood("city"); arriving = arrived = false; if (view() === "run") { await stage.leave(); setView("city"); } await skyline.rise(); },
  async trashed(b) { if (!b.cards.length) return; const title = CARDS[b.cards[0]].title; if (b.amount || !b.runner) { say(`${title} is trashed`); await stage.pause(700); } },
  async turn(b) { $("#turn").textContent = b.runner ? "Your turn" : "The Corp's turn"; say(b.say, 1500); note(b.say); await stage.pause(900); },
  async scored(b) { sound.play("lose"); await show(b.cards[0], b.say, 2200); },
};
let arriving = false, arrived = false;
async function arrive(place, lit) { arriving = false; arrived = true; setView("run"); await stage.arrive(place, lit); }

async function pick(index) {
  if (busy || over || !options[index]) return;
  setBusy(true); closeServer(); stage.preview = null; markSubroutines(); drawCounts(); $("#inspect").hidden = true; $("#prompt").hidden = true;
  const beats = JSON.parse(session.choose(index)); remember.set("icebreach", session.save());
  if (!beats.some((beat) => ["accessed", "stolen"].includes(beat.kind))) $("#show").hidden = true;
  for (const beat of beats) { if (beat.board) { drawBoard(beat.board); } if (beat.kind !== "turn") note(beat.say); await PLAY[beat.kind]?.(beat); }
  stage.hurry = 1; setBusy(false); render(); if (scene.ending) finish(scene.ending);
}
function setBusy(value) { busy = value; document.body.classList.toggle("busy", value); }

function finish({ won, title, detail }) {
  over = true; remember.set("icebreach", null); sound.play(won ? "steal" : "lose"); $("#show").hidden = true;
  cover(title, [detail, `You ${scene.points}, Corp ${board.points}.`], [["Play again", () => begin()]]);
}

function cover(title, lines, buttons) {
  $("#cover h1").textContent = title; $("#story").replaceChildren(...lines.map((line) => el("p", { textContent: line })));
  $("#start").replaceChildren(...buttons.map(([text, act], i) => { const node = el("button", { type: "button", textContent: text, className: i ? "second" : "" }); node.onclick = act; return node; }));
  $("#cover").classList.remove("away"); $("#cover").inert = false; $("#game").classList.add("away"); $("#start button").focus({ preventScroll: true });
}

// Begins a new game, or carries on with one already in hand.
function begin(ready) {
  session = ready ?? new WebSession(new URLSearchParams(location.search).get("deal") >>> 0 || crypto.getRandomValues(new Uint32Array(1))[0]);
  over = false; log = []; $("#log").replaceChildren(); sound.wake(); arriving = arrived = false; skyline.towers = [];
  $("#cover").classList.add("away"); $("#cover").inert = true; $("#game").hidden = false; $("#game").classList.remove("away"); $("#show").hidden = true; setBusy(false);
  scene = JSON.parse(session.scene()); drawBoard(scene.board, true); render(); restage(); if (scene.ending) finish(scene.ending);
}

// Puts the picture where the game is, without playing how it got there.
function restage() {
  const run = scene.run; setView(run ? "run" : "city"); arrived = !!run; skyline.dive = run ? 1 : 0; skyline.target = run?.server ?? null; sound.mood(run ? dark(run.ice) : "city"); if (!run) return;
  const place = run.at_ice ? dark(run.ice) : "vault"; stage.show(place); Object.assign(stage, { fog: place === "gate" ? .42 : .1, flash: 0, door: 1 }); stage.cam.z = 0;
  stage.lit = [0, 1, 2].map((i) => (run.ice?.subroutines[i] && !run.broken[i] ? 1 : 0)); drawRun();
}

$("#undo").onclick = () => { if (busy || over || !session.undo()) return; remember.set("icebreach", session.save()); sound.play("tick"); render(); restage(); };
$("#history").onclick = () => { const box = $("#log"); box.hidden = !box.hidden; $("#history").setAttribute("aria-expanded", !box.hidden); box.scrollTop = 1e6; };
const PRIMER = [
  ["The Runner", "Corporations own the worlds, their governments and the Net itself. A runner is a hacker who breaks into their servers. Anarchs run to tear the system down, Criminals for profit, and Shapers because they can. You are the Catalyst, about to start something big."],
  ["The Corp", "The Syndicate is a megacorporation. Its agendas are the secret projects that would tighten its grip on everyone. It installs them face down, pays to advance them, and scores them. Ice, assets and upgrades keep you away until then."],
  ["The Net", "The towers are the Corp's servers, as your console draws them. HQ is the Corp's hand, R&D its deck and Archives its discard pile. Remote servers hold whatever it is working on now."],
  ["A run", "You approach each piece of ice in turn. If the Corp rezzes it, you encounter it: break its subroutines with icebreakers, or they fire. Once you pass the last ice you breach the server and access cards. Agendas you access are stolen. Between pieces of ice you may jack out."],
];
const TERMS = { Stack: "your deck", Grip: "your hand. Damage trashes cards from it", Heap: "your discard pile", Rig: "your installed programs, hardware and resources", Click: "one action's worth of time. You have 4 each turn", Rez: "to pay for a facedown Corp card and turn it face up", Barrier: "ice broken by a fracter, such as Cleaver", "Code gate": "ice broken by a decoder, such as Unity", Sentry: "ice broken by a killer, such as Carmen", Flatline: "to die from damage, and lose the game" };
$("#primer").onclick = () => {
  const box = $("#about"), close = el("button", { type: "button", textContent: "Close" }); close.onclick = () => box.close();
  box.replaceChildren(el("h2", { textContent: "Briefing" }), el("div", { className: "primer" }, PRIMER.map(([title, text]) => el("section", {}, el("h3", { textContent: title }), el("p", { textContent: text })))), el("dl", {}, Object.entries(TERMS).map(([word, meaning]) => [el("dt", { textContent: word }), el("dd", { textContent: meaning })])), close); box.showModal(); box.scrollTop = 0;
};
$("#credits").onclick = () => {
  const artists = Object.groupBy(Object.values(CARDS), (card) => card.artist), box = $("#about"), close = el("button", { type: "button", textContent: "Close" }); close.onclick = () => box.close();
  box.replaceChildren(el("h2", { textContent: "Credits" }), el("p", { textContent: "Card art, names and text are from System Gateway. They belong to Null Signal Games and the artists below, and are used with permission in this non-commercial project." }),
    el("dl", {}, Object.keys(artists).sort().map((name) => [el("dt", { textContent: name }), el("dd", { textContent: artists[name].map((card) => card.title).join(", ") })])),
    el("p", { textContent: "Game symbols and faction glyphs are by Null Signal Games, CC BY-ND 4.0, some shown in one flat colour. This is an unofficial fan project, not made or endorsed by Null Signal Games." }), close); box.showModal();
};

let on = remember.get("sound") !== "off";
const showSound = () => { sound.setMuted(!on); $("#sound").textContent = on ? "Sound on" : "Sound off"; };
$("#sound").onclick = () => { on = !on; showSound(); remember.set("sound", on ? "on" : "off"); };
addEventListener("pointerdown", (e) => { if (busy && !over && !e.target.closest("header")) stage.hurry = 3.5; }, true);
addEventListener("keydown", (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey || over || $("#about").open) return; if (busy) { if (e.key === " ") stage.hurry = 3.5; return; }
  const take = (index) => index >= 0 && pick(index);
  if (e.key === "Escape") closeServer(); if (e.key === "u") $("#undo").click(); if (e.key === "m") $("#sound").click(); if (e.key === "l") $("#history").click();
  if (e.key === "c") take(optionNamed("basic", (o) => o.label.includes("credit"))); if (e.key === "d") take(optionNamed("basic", (o) => o.label.includes("Draw"))); if (e.key === "e") take(optionNamed("turn"));
  if (e.key >= "1" && e.key <= "9" && !$("#prompt").hidden) $("#options").querySelectorAll("button")[e.key - 1]?.click();
});
showSound();

stage.onframe = (dt, time) => { if (view() === "run") placeSubroutines(); else { skyline.tick(dt, time, stage.hurry); if (!over) placeLabels(); } };

// The city stands behind the cover too.
const CITY = ["HQ", "R&D", "Archives"].map((name) => ({ name, remote: false, root: [], ice: name === "Archives" ? [] : [{ id: name, ice: null }] })).concat({ name: "Server 1", remote: true, root: [{ advancement: 2 }], ice: [{ id: "x", ice: { place: "lotus", subroutines: ["", ""] } }] });

// A new version of the page carries on with the same game.
const hot = window.claude?.hot; hot?.snapshot?.(() => ({ saved: session && !over ? session.save() : null }));
async function boot(data) {
  skyline.update(CITY, { still: true }); stage.start(); const button = $("#start button"); let parts = 0;
  const pictures = Object.keys(CARDS).flatMap((name) => (CARDS[name].type === "Ice" ? [artOf(name)] : [artOf(name), thumbOf(name)])).map((src) => new Promise((done) => { const image = new Image(); image.onload = image.onerror = done; image.src = src; }));
  try { await Promise.all([init({ module_or_path: Uint8Array.from(atob(bytes), (c) => c.charCodeAt(0)) }), stage.load((part) => { parts = part; button.textContent = `Loading ${Math.round(parts * 100)}%`; }), ...pictures]); }
  catch (error) { button.textContent = "Could not load. Reload to try again."; console.error(error); return; }
  const carried = data?.saved && WebSession.resume(data.saved); if (carried) return begin(carried);
  const saved = remember.get("icebreach"), kept = saved && WebSession.resume(saved);
  cover("Icebreach", ["You're a runner: an illegal hacker with a console, a rig and a cable to your neck. The Syndicate is a megacorporation, and its agendas sit in servers guarded by ice.", "Jack in, break the ice and steal 6 agenda points before the Corp scores 6. Take more damage than you have cards in your grip, and you're flatlined."], kept ? [["Jack back in", () => begin(kept)], ["New game", () => begin()]] : [["Jack in", () => begin()]]);
}
hot?.ready ? hot.ready(boot) : boot(hot?.data);
