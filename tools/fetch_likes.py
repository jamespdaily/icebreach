#!/usr/bin/env python3
"""Fetches how much the decks on NetrunnerDB are liked, a day at a time, for the
deck browser. Only the site's older API says so.

    git clone --depth 1 https://github.com/Null-Signal-Games/netrunner-cards-json
    python3 -I tools/fetch_likes.py netrunner-cards-json games/likes

Every day that was fetched is kept, and only asked for again if it was still
recent then. What is written for the game says nothing of who made a deck, what
it is called or what is in it. The game itself asks for what is new since then.
"""

import datetime
import json
import sys
import time
import urllib.request
from pathlib import Path

SITE = "https://netrunnerdb.com/api/2.0/public/decklists/by_date/{}"
ASSETS = Path(__file__).parent.parent / "crates/desktop/assets"
ENGINE = Path(__file__).parent.parent / "crates/engine/data"
# When the first of the cards in the game came out.
FIRST = datetime.date(2024, 3, 1)
# For this long after a deck is published its likes still change.
SETTLED = datetime.timedelta(21)
PAUSE = 0.5
KEPT = [
    "uuid", "date_creation", "votes_count", "favorites_count", "comments_count",
    "tournament_badge",
]


def fetch(day):
    asked = urllib.request.Request(SITE.format(day), headers={"User-Agent": "deck-fetcher/1.0"})
    for wait in (1, 5, 20):
        try:
            with urllib.request.urlopen(asked, timeout=30) as answer:
                return json.load(answer)["data"]
        except (OSError, ValueError, KeyError) as error:
            print(day, error, flush=True)
            time.sleep(wait)
    sys.exit(f"NetrunnerDB did not answer for {day}")


def days(folder, whos):
    """Every day's decks, fetched if they are not there yet."""
    today = datetime.datetime.now(datetime.timezone.utc).date()
    for number in range((today - FIRST).days + 1):
        day = FIRST + datetime.timedelta(number)
        file = folder / f"{day}.json"
        if file.exists():
            written = datetime.date.fromtimestamp(file.stat().st_mtime)
            if written - day >= SETTLED or written == today:
                yield json.loads(file.read_text())
                continue
        decks = [
            {name: deck[name] for name in KEPT}
            | {"who": next((code for code in deck["cards"] if code in whos), None)}
            for deck in fetch(day)
        ]
        file.write_text(json.dumps(decks))
        time.sleep(PAUSE)
        yield decks


def main():
    source, folder = Path(sys.argv[1]) / "v2", Path(sys.argv[2])
    folder.mkdir(parents=True, exist_ok=True)
    printings = [
        printing
        for file in sorted((source / "printings").glob("*.json"))
        for printing in json.loads(file.read_text(encoding="utf-8"))
    ]
    codes = {printing["id"]: printing["card_id"] for printing in printings}
    lines = [f"{code} {card}\n" for code, card in sorted(codes.items())]
    (ASSETS / "codes.txt").write_text("".join(lines))

    ours = {
        card["id"]
        for file in ENGINE.glob("*.json")
        for card in json.loads(file.read_text(encoding="utf-8"))
        if card["kind"].endswith("_identity")
    }
    whos = {code: card for code, card in codes.items() if card in ours}
    lines = []
    for decks in days(folder, whos):
        for deck in decks:
            counts = [deck["votes_count"], deck["favorites_count"], deck["comments_count"]]
            cup = int(deck["tournament_badge"])
            who = whos.get(deck["who"])
            if who and (any(counts) or cup):
                number = deck["uuid"].replace("-", "")
                about = [number, deck["date_creation"], *counts, cup, who]
                lines.append(" ".join(map(str, about)) + "\n")
    until = datetime.datetime.now(datetime.timezone.utc).date()
    (ASSETS / "likes.txt").write_text(f"{until}\n" + "".join(lines))
    print(f"{len(lines)} decks")


if __name__ == "__main__":
    main()
