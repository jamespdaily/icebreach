#!/usr/bin/env python3
"""Fetches the printed fronts of cards from NetrunnerDB, Null Signal's card
database, for the table of the desktop version.

    python3 tools/card_fronts.py system_gateway
    python3 tools/card_fronts.py elevation biawak sang_kancil

With no names it fetches every card of the set. Needs Pillow. The fronts are
only saved in another format. The art of ice is also cropped out of them and
turned upright for its hologram, unless `card_art.py` has cut it already.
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
ICE_ART = ROOT / "crates/desktop/assets/art"
# Where the art of ice is on its front: left, top, right and bottom.
ART = (131, 551, 660, 1041)
API = "https://api-preview.netrunnerdb.com/api/v3/public/printings"


def fetch(url):
    # The site refuses Python's own name.
    request = Request(url, headers={"User-Agent": "card-fronts/1.0"})
    with urlopen(request, timeout=30) as answer:
        return answer.read()


def save(name):
    front = Image.open(io.BytesIO(fetch(pictures[name]))).convert("RGB")
    front.save(FRONTS / f"{name}.jpg", quality=95, subsampling=0, optimize=True)
    art = ICE_ART / f"{name}.jpg"
    if name in ice and not art.exists():
        art_only = front.crop(ART).transpose(Image.Transpose.ROTATE_270)
        art_only.save(art, quality=87, optimize=True)


card_set, *names = sys.argv[1:]
cards = json.loads((ROOT / f"crates/engine/data/{card_set}.json").read_text(encoding="utf-8"))
ice = {card["id"] for card in cards if card["kind"] == "ice"}
found = json.loads(fetch(f"{API}?filter[card_set_id]={card_set}&page[size]=200"))
pictures = {
    card["attributes"]["card_id"]: card["attributes"]["images"]["nrdb_classic"]["xlarge"]
    for card in found["data"]
}
# The other side of a card has a name of its own, but no id. One that is only
# another picture of the same card has neither.
for card in found["data"]:
    for face in card["attributes"].get("faces") or []:
        if "stripped_title" not in face:
            continue
        name = re.sub(r"[^a-z0-9]+", "_", face["stripped_title"].lower())
        pictures[name] = face["images"]["nrdb_classic"]["xlarge"]
names = names or [card["id"] for card in cards]
with ThreadPoolExecutor(4) as pool:
    list(pool.map(save, names))
print(f"{len(names)} fronts of {card_set}")
