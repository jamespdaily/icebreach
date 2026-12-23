#!/usr/bin/env python3
"""Fetches the printed fronts of cards from NetrunnerDB, Null Signal's card
database, for the table of the desktop version.

    python3 tools/card_fronts.py system_gateway
    python3 tools/card_fronts.py elevation biawak sang_kancil

With no names it fetches every card of the set that has art in `web/cards`.
Needs Pillow. The fronts are only saved in another format.
"""

import io
import json
import re
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.request import Request, urlopen

from PIL import Image

ROOT = Path(__file__).parent.parent
FRONTS = ROOT / "crates/desktop/assets/fronts"
API = "https://api-preview.netrunnerdb.com/api/v3/public/printings"


def fetch(url):
    # The site refuses Python's own name.
    request = Request(url, headers={"User-Agent": "card-fronts/1.0"})
    with urlopen(request, timeout=30) as answer:
        return answer.read()


def save(name):
    front = Image.open(io.BytesIO(fetch(pictures[name]))).convert("RGB")
    front.save(FRONTS / f"{name}.jpg", quality=95, subsampling=0, optimize=True)


card_set, *names = sys.argv[1:]
found = json.loads(fetch(f"{API}?filter[card_set_id]={card_set}&page[size]=200"))
pictures = {
    card["attributes"]["card_id"]: card["attributes"]["images"]["nrdb_classic"]["xlarge"]
    for card in found["data"]
}
# The other side of a card has a name of its own, but no id.
for card in found["data"]:
    for face in card["attributes"].get("faces") or []:
        name = re.sub(r"[^a-z0-9]+", "_", face["stripped_title"].lower())
        pictures[name] = face["images"]["nrdb_classic"]["xlarge"]
names = names or [n for n in pictures if (ROOT / f"web/cards/{n}.jpg").exists()]
with ThreadPoolExecutor(4) as pool:
    list(pool.map(save, names))
print(f"{len(names)} fronts of {card_set}")
