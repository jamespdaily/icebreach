// Draws cards: the original art and printed words, in a frame of our own, with
// everything where it sits on the printed card.
import { CARDS } from "./cards.js";

export const el = (tag, props = {}, ...children) => { const node = Object.assign(document.createElement(tag), props); node.append(...children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== "" && c !== false)); return node; };
export const symbol = (name) => el("i", { className: `s ${name}` });
export const artOf = (name) => `cards/${name}.jpg`;
export const thumbOf = (name) => `cards/small/${name}.jpg`;
const picture = (src) => el("img", { src, alt: "", draggable: false });
export const art = (name) => picture(thumbOf(name));

const FACTIONS = { anarch: "svg", criminal: "svg", shaper: "svg", weyland: "svg", nbn: "svg", hb: "png", jinteki: "png" };

// Card text is our own data, so its tags can be trusted.
function rules(text) {
  return text.split("\n").map((line) => { const p = el("p"); p.innerHTML = line.replaceAll("&", "&amp;").replace(/\[(credit|click|mu|subroutine|trash_ability)\]/g, (_, name) => `<i class="s ${name}"></i>`); return p; });
}

// `now` holds what has changed since the card was printed: cost and strength.
export function cardFace(name, { big = false, now = {}, tag = "div" } = {}) {
  const card = CARDS[name], agenda = card.type === "Agenda", ice = card.type === "Ice", cost = agenda ? card.requirement : now.cost ?? card.cost, strength = now.strength ?? card.strength;
  const stats = el("span", { className: "stats" },
    !ice && strength !== undefined && strength !== null && el("span", {}, el("b", { textContent: strength }), big && "strength"),
    card.trash !== undefined && el("span", {}, `${card.trash}`, symbol("trash")));
  const emblem = FACTIONS[card.faction] && el("img", { src: `symbols/${card.faction}.${FACTIONS[card.faction]}`, alt: card.faction, className: "emblem" });
  // The pictures are nearly the whole printed picture. The badges sit where the
  // printed ones do, and cover them. Ice lies on its side, as it does when it is
  // installed: strength top left, cost top right.
  const badge = (kind, ...inside) => el("span", { className: `badge ${kind}` }, ...inside);
  const node = el(tag, { className: `card ${big ? "big" : "small"} ${card.faction} ${agenda ? "agenda" : ice ? "ice" : ""}` },
    el("span", { className: "title", textContent: card.unique ? `◆\u00a0${card.title}` : card.title }),
    el("span", { className: "art" }, picture(artOf(name)),
      cost !== undefined && badge(agenda ? "need" : now.cost !== undefined && now.cost < card.cost ? "cost less" : "cost", `${cost}`),
      ice && badge("strength", `${strength}`),
      card.memory && badge("memory", `${card.memory}`, symbol("mu")),
      agenda && badge("points", `${card.points}`, symbol("agenda"))),
    el("span", { className: "kind" }, el("b", { textContent: card.type }), big && card.subtypes && `: ${card.subtypes}`),
    big && el("span", { className: "rules" }, rules(card.text)),
    el("span", { className: "foot" }, !big && !stats.childNodes.length && el("span", { className: "sub", textContent: card.subtypes ?? "" }), stats, el("span", { className: "faction" }, big && card.influence > 0 && el("span", { className: "dots" }, Array.from({ length: card.influence }, () => el("i"))), emblem)),
    big && el("span", { className: "artist", textContent: `Art: ${card.artist}` }));
  if (tag === "button") node.type = "button"; node.dataset.card = name; return node;
}

export { CARDS };
