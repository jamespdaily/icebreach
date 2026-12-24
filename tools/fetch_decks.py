"""Fetches the decks published on NetrunnerDB, to train on.

    python tools/fetch_decks.py games/published

They have agreed to this. It asks for 100 decks at a time with a pause after
each, keeps every page, and only asks for what it does not have yet. Who made a
deck and what they wrote about it are left out.
"""

import json
import pathlib
import sys
import time
import urllib.request

SITE = "https://api-preview.netrunnerdb.com/api/v3/public/decklists"
# Oldest first, so that new decks do not move the others to another page.
PAGE = SITE + "?sort=created_at&page%5Bsize%5D=100&page%5Bnumber%5D={}"
PAUSE = 5
KEPT = ["identity_card_id", "side_id", "created_at", "follows_basic_deckbuilding_rules"]


def main():
    folder = pathlib.Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    number, decks = 1, 0
    while True:
        file = folder / f"{number:04}.json"
        if file.exists():
            page = json.loads(file.read_text())
        else:
            asked = urllib.request.Request(
                PAGE.format(number), headers={"User-Agent": "deck-fetcher/1.0"}
            )
            with urllib.request.urlopen(asked, timeout=60) as answer:
                found = json.load(answer)["data"]
            page = [
                {"id": deck["id"], "cards": deck["attributes"]["card_slots"]}
                | {name: deck["attributes"][name] for name in KEPT}
                for deck in found
            ]
            # There may be more decks on the last page another time.
            if len(page) == 100:
                file.write_text(json.dumps(page))
            time.sleep(PAUSE)
        decks += len(page)
        if len(page) < 100:
            (folder / "last.json").write_text(json.dumps(page))
            break
        if number % 20 == 0:
            print(f"{decks} decks", flush=True)
        number += 1
    print(f"{decks} decks in all")


if __name__ == "__main__":
    main()
