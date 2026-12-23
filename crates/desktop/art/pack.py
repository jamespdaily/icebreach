"""Turns the pictures made by the other scripts here into the game's textures.

Only needed when a card or the table is redrawn. From an empty folder, with
Playwright, two fonts that cards.mjs names, Pillow and numpy installed:

    node  <here>/cards.mjs    every card's face, and the table's symbols
    python <here>/backs.py    the card backs, from pictures it names
    python <here>/table.py    the surfaces of the table
    python <here>/pack.py     all of them into ../assets
"""

import glob
import os

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
ASSETS = os.path.join(HERE, "..", "assets")


def flat(picture, colour):
    """Fills in the see-through corners, which the card's own shape cuts off."""
    picture = picture.convert("RGBA")
    page = Image.new("RGB", picture.size, colour)
    page.paste(picture, (0, 0), picture)
    return page


def save(picture, name, quality):
    picture.save(os.path.join(ASSETS, name), quality=quality)


for path in glob.glob("tex/*.png"):
    name = os.path.basename(path)[:-4]
    back = name.startswith("back-")
    card = flat(Image.open(path), (6, 8, 14) if back else (20, 26, 38))
    save(card, f"cards/{name}.jpg", 90)
for name in ("hq", "rd", "archives", "core"):
    Image.open(f"symbols/{name}.png").save(os.path.join(ASSETS, f"symbols/{name}.png"))
# The virus counter is drawn small within its margins, so those are cut off.
virus = Image.open("symbols/virus.png")
left, top, right, bottom = virus.getbbox()
side = max(right - left, bottom - top)
left, top = (left + right - side) // 2, (top + bottom - side) // 2
virus = virus.crop((left, top, left + side, top + side))
virus.save(os.path.join(ASSETS, "symbols/virus.png"))
save(Image.open("symbols/tag.png").convert("RGB"), "table/tag.jpg", 92)
plain = ("pcb", "pcb-glow", "hex", "emblem", "steel", "bench")
anarch = ("pcb-anarch", "pcb-anarch-glow", "steel-anarch")
weyland = ("rails", "emblem-weyland")
for name in plain + anarch + weyland:
    save(Image.open(f"dtex/{name}.png").convert("RGB"), f"table/{name}.jpg", 86)
# How rough the steel is goes in the green channel, and how bare in the blue.
bare = Image.open("dtex/steel-bare.png").convert("L")
rough = bare.point(lambda v: int(150 - 70 * v / 255))
save(Image.merge("RGB", (Image.new("L", bare.size), rough, bare)), "table/steel-mr.jpg", 88)
Image.open("dtex/stencil-anarch.png").save(os.path.join(ASSETS, "table/stencil-anarch.png"))
