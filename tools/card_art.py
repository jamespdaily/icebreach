#!/usr/bin/env python3
"""Cuts the art of ice out of Null Signal's print-and-play sheets, for its
holograms. The art is only cropped, and turned upright, the way it lies on the
table.

    pdftoppm -r 300 -jpeg elevation_a4.pdf sheets/h
    python3 tools/card_art.py sheets elevation
    python3 tools/card_art.py sheets elevation biawak kessleroid

Needs Pillow.
"""

import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).parent.parent
ART = ROOT / "crates/desktop/assets/art"

# Where a card is at 300 dots per inch, and where on it the art is, as left,
# top, width and height.
CARD = (744, 1039)
CORNER = (124, 195)
ICE = (130, 545, 525, 485)

# Page, row and column. The art of the ice that is not here was cut by hand, or
# by `card_fronts.py`.
SYSTEM_GATEWAY = {
    "ansel_1_0": (6, 0, 1),
    "funhouse": (7, 2, 2),
}
ELEVATION = {
    "bumi_1_0": (11, 1, 2),
    "scatter_field": (11, 2, 0),
    "empiricist": (12, 1, 2),
    "mycoweb": (12, 2, 0),
    "semak_samun": (12, 2, 1),
    "doomscroll": (13, 1, 2),
    "n_pot": (13, 2, 0),
    "biawak": (14, 1, 2),
    "kessleroid": (14, 2, 0),
    "syailendra": (14, 2, 1),
    "flyswatter": (15, 0, 1),
    "lamplighter": (15, 0, 2),
}
SETS = {"system_gateway": SYSTEM_GATEWAY, "elevation": ELEVATION}

sheets = Path(sys.argv[1])
cards = SETS[sys.argv[2]]
for name in sys.argv[3:] or cards:
    page, row, column = cards[name]
    x, y, width, height = ICE
    left = CORNER[0] + column * CARD[0] + x
    top = CORNER[1] + row * CARD[1] + y
    sheet = Image.open(sheets / f"h-{page:02d}.jpg")
    art = sheet.crop((left, top, left + width, top + height))
    art = art.transpose(Image.ROTATE_270)
    art.save(ART / f"{name}.jpg", quality=87, optimize=True)
