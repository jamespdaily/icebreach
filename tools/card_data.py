#!/usr/bin/env python3
"""Fetches the printed facts of every card in a set from NetrunnerDB's public
data, and writes them where the engine reads them. The rules text goes next to the
tools, for making pictures of cards.

    python3 -I tools/card_data.py system_gateway elevation

What cards do is not taken from here: that is written in crates/engine/src/cards.
"""

import json
import sys
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

SOURCE = "https://raw.githubusercontent.com/NetrunnerDB/netrunner-cards-json/main/v2"
DATA = Path(__file__).parent.parent / "crates/engine/data"
TEXT = Path(__file__).parent / "text"

# What the engine calls each fact, and what NetrunnerDB does.
FACTS = {
    "id": "id",
    "title": "title",
    "side": "side_id",
    "faction": "faction_id",
    "kind": "card_type_id",
    "subtypes": "subtypes",
    "unique": "is_unique",
    "cost": "cost",
    "memory": "memory_cost",
    "strength": "strength",
    "trash_cost": "trash_cost",
    "requirement": "advancement_requirement",
    "points": "agenda_points",
    "minimum_deck_size": "minimum_deck_size",
    "influence_limit": "influence_limit",
    "influence": "influence_cost",
    "deck_limit": "deck_limit",
}


def fetch(path):
    with urllib.request.urlopen(f"{SOURCE}/{path}.json", timeout=30) as answer:
        return json.load(answer)


def printed(printing):
    card = fetch(f"cards/{printing['card_id']}")
    facts = {ours: card.get(theirs) for ours, theirs in FACTS.items()}
    facts["artist"] = printing["illustrator"]
    facts["text"] = card.get("text")
    return {name: fact for name, fact in facts.items() if fact not in (None, []) and fact is not False}


for name in sys.argv[1:]:
    # A card printed twice in a set, for the starter decks, counts once.
    printings = {p["card_id"]: p for p in reversed(fetch(f"printings/{name}"))}
    with ThreadPoolExecutor(8) as pool:
        cards = sorted(pool.map(printed, printings.values()), key=lambda card: card["id"])
    text = {card["id"]: card.pop("text", "") for card in cards}
    TEXT.mkdir(exist_ok=True)
    written = json.dumps(text, ensure_ascii=False, indent=1)
    (TEXT / f"{name}.json").write_text(f"{written}\n", encoding="utf-8")
    lines = ",\n".join(json.dumps(card, ensure_ascii=False) for card in cards)
    (DATA / f"{name}.json").write_text(f"[\n{lines}\n]\n", encoding="utf-8")
    print(f"{name}: {len(cards)} cards")
