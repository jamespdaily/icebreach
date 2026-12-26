#!/usr/bin/env python3
"""Takes the printed facts of every card in a set from Null Signal Games' public
data, and writes them where the engine reads them. The rules text goes next to the
tools, for making pictures of cards.

    git clone --depth 1 https://github.com/Null-Signal-Games/netrunner-cards-json
    python3 -I tools/card_data.py netrunner-cards-json system_gateway elevation

What cards do is not taken from here: that is written in crates/engine/src/cards.
"""

import json
import re
import sys
import unicodedata
from pathlib import Path

SOURCE = Path(sys.argv[1]) / "v2"
DATA = Path(__file__).parent.parent / "crates/engine/data"
TEXT = Path(__file__).parent / "text"
CODES = Path(__file__).parent.parent / "crates/desktop/assets/codes.txt"

# What the engine calls each fact, and what the data does.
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
    "base_link": "base_link",
    "influence_limit": "influence_limit",
    "influence": "influence_cost",
    "deck_limit": "deck_limit",
}


def read(path):
    return json.loads((SOURCE / f"{path}.json").read_text(encoding="utf-8"))


def name_for(title):
    plain = unicodedata.normalize("NFKD", title).encode("ascii", "ignore").decode().lower()
    return "_".join(re.findall("[a-z0-9]+", plain.replace("'", "")))


def printed(printing):
    """The facts on each side of a card. The data has no name of its own for the
    back of an identity, so that is made from its title."""
    front = read(f"cards/{printing['card_id']}")
    sides = [front] + [
        {**front, **face, "id": name_for(face["title"]), "back": True}
        for face in front.get("faces", [])
    ]
    cards = []
    for card in sides:
        facts = {ours: card.get(theirs) for ours, theirs in FACTS.items()}
        if len(sides) > 1:
            # Turned over, any back shows the front. One front has three backs.
            facts["other_side"] = (sides[1] if card is front else front)["id"]
            facts["back"] = card.get("back")
        facts["artist"] = printing["illustrator"]
        facts["text"] = card.get("text")
        cards.append({
            name: fact for name, fact in facts.items()
            if fact not in (None, []) and fact is not False and (name, fact) != ("base_link", 0)
        })
    return cards


for name in sys.argv[2:]:
    # A card printed twice in a set, for the starter decks, counts once.
    printings = {p["card_id"]: p for p in reversed(read(f"printings/{name}"))}
    sides = [side for card in printings.values() for side in printed(card)]
    cards = sorted(sides, key=lambda card: card["id"])
    text = {card["id"]: card.pop("text", "") for card in cards}
    TEXT.mkdir(exist_ok=True)
    written = json.dumps(text, ensure_ascii=False, indent=1)
    (TEXT / f"{name}.json").write_text(f"{written}\n", encoding="utf-8")
    lines = ",\n".join(json.dumps(card, ensure_ascii=False) for card in cards)
    (DATA / f"{name}.json").write_text(f"[\n{lines}\n]\n", encoding="utf-8")
    print(f"{name}: {len(cards)} cards")

# NetrunnerDB's older API calls cards by the codes of their printings, whatever
# the set.
printings = [p for file in (SOURCE / "printings").glob("*.json") for p in read(f"printings/{file.stem}")]
codes = sorted((p["id"], p["card_id"]) for p in printings)
CODES.write_text("".join(f"{code} {card}\n" for code, card in codes), encoding="utf-8")
