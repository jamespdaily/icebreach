#!/usr/bin/env python3
"""Cuts the small portraits for the screen where decks are picked out of the
printed fronts of identities.

    python3 tools/portraits.py

Needs Pillow. It is the same part of the art that shows on the table.
"""

import json
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).parent.parent
ASSETS = ROOT / "crates/desktop/assets"
# Around its middle, as parts of the card's width and height.
MIDDLE = (0.5, 0.33)
REACH = {"runner": 0.27, "corp": 0.32}
SIZE = 160


def cut(front, reach):
    x, y = MIDDLE[0] * front.width, MIDDLE[1] * front.height
    reach *= front.width
    box = tuple(round(side) for side in (x - reach, y - reach, x + reach, y + reach))
    return front.crop(box).resize((SIZE, SIZE), Image.Resampling.LANCZOS)


out = ASSETS / "portraits"
out.mkdir(exist_ok=True)
for file in sorted((ROOT / "crates/engine/data").glob("*.json")):
    for card in json.loads(file.read_text(encoding="utf-8")):
        front = ASSETS / f"fronts/{card['id']}.jpg"
        if card["kind"].endswith("_identity") and front.exists():
            portrait = cut(Image.open(front).convert("RGB"), REACH[card["side"]])
            portrait.save(out / f"{card['id']}.jpg", quality=88, optimize=True)
back = Image.open(ASSETS / "backs/corp.jpg").convert("RGB")
cut(back, 0.36).save(out / "corp_back.jpg", quality=88, optimize=True)
