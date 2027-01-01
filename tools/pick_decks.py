"""Sorts fetched decks into ones to practise with and ones to test with.

    python tools/pick_decks.py games/published games/simple/cards.json games/decks.json

The second is written by any run of the `games` example and says which cards
there are. Many decks are published more than once with a few cards changed, so
whatever is much like a deck to test with is not practised with either. That
goes for the decks that come with the game and are kept apart as well. What is
left out is written too, for whoever counts what people play.
"""

import json
import pathlib
import random
import re
import sys
import unicodedata

# How many decks of each side to test with.
TESTED = 150
# The share of its cards two decks have in common before they count as alike.
ALIKE = 0.6


def cards(deck):
    return {card: copies for card, copies in deck["cards"].items() if card != deck["identity"]}


def key(deck):
    """What tells a deck from others, whichever way its cards are written down."""
    return deck["identity"], tuple(sorted(dict(deck["cards"]).items()))


def shared(a, b):
    both = sum(min(copies, b.get(card, 0)) for card, copies in a.items())
    return both / max(sum(a.values()), sum(b.values()), 1)


def plain(title):
    """The letters and digits of a title, without their accents."""
    letters = unicodedata.normalize("NFKD", title.lower())
    return re.sub(r"[^a-z0-9]", "", letters)


def held_out(ours):
    """The decks named in `HELD_OUT`, with their cards by id."""
    play = pathlib.Path(__file__).parent.parent / "crates/play"
    source = (play / "src/decks.rs").read_text(encoding="utf-8")
    names = re.search(r"HELD_OUT.*?=\s*\[(.*?)\];", source, re.S)
    ids = {plain(card): card for card in ours}
    for name in re.findall(r'"([^"]+)"', names[1]):
        text = (play / f"decks/{name}.txt").read_text(encoding="utf-8")
        found = {}
        for copies, title in re.findall(r"^(\d+)x? (.+?)(?: \(.*)?$", text, re.M):
            card = ids[plain(title)]
            found[card] = found.get(card, 0) + int(copies)
        yield found


def main():
    published, known, to = map(pathlib.Path, sys.argv[1:])
    ours = {card for card, _ in json.loads(known.read_text(encoding="utf-8"))["cards"]}
    decks = {}
    for file in sorted(published.glob("*.json")):
        for deck in json.loads(file.read_text(encoding="utf-8")):
            deck = {
                "identity": deck["identity_card_id"],
                "side": deck["side_id"],
                "cards": deck["cards"],
                "legal": deck["follows_basic_deckbuilding_rules"],
            }
            deck["cards"] = cards(deck)
            if deck["legal"] and deck["identity"] in ours and ours.issuperset(deck["cards"]):
                decks[key(deck)] = deck
    decks = list(decks.values())
    random.Random(1).shuffle(decks)
    picked = {"practice": [], "unseen": [], "left": []}
    # What was for testing stays that way when there are more decks, or a network
    # would be tested with decks it has practised with.
    before = json.loads(to.read_text(encoding="utf-8")) if to.exists() else {}
    kept = {name: {key(deck) for deck in some} for name, some in before.items()}
    ours_apart = list(held_out(ours))
    for side in ["corp", "runner"]:
        of_side = [deck for deck in decks if deck["side"] == side]
        tested = [deck for deck in of_side if key(deck) in kept.get("unseen", ())]
        new = [deck for deck in of_side if not any(key(deck) in some for some in kept.values())]
        unseen = tested + new[: max(0, TESTED - len(tested))]
        apart = [deck["cards"] for deck in unseen] + ours_apart
        seen = {key(deck) for deck in unseen}
        for deck in of_side:
            if key(deck) in seen:
                continue
            if any(shared(deck["cards"], other) > ALIKE for other in apart):
                picked["left"].append(deck)
            else:
                picked["practice"].append(deck)
        picked["unseen"] += unseen
    for name, some in picked.items():
        picked[name] = [
            {"identity": deck["identity"], "cards": sorted(deck["cards"].items())} for deck in some
        ]
    to.write_text(json.dumps(picked), encoding="utf-8")
    print(f"{len(picked['practice'])} to practise with, {len(picked['unseen'])} to test with")
    print(f"{len(picked['left'])} left out for being much like one to test with")


if __name__ == "__main__":
    main()
