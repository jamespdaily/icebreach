"""Turns the pictures made by the other scripts here into the game's textures.

Only needed when a card or the table is redrawn. From an empty folder, with
Playwright, Pillow and numpy installed:

    node  <here>/cards.js     every card's face, from the web page's design
    node  <here>/backs.js     the card backs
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


def ice_back(upright):
    """The Corp's back lying on its side, widened to the shape of ice."""
    size = (1758, 930)
    side = upright.rotate(90, expand=True)
    side = side.resize((round(side.width * size[1] / side.height), size[1]))
    cut = round(side.width * 0.27)
    gap = (size[0] - side.width) // 2
    right = side.width - cut
    back = Image.new("RGB", size)
    back.paste(side.crop((0, 0, cut, size[1])), (0, 0))
    back.paste(side.crop((cut, 0, cut + 1, size[1])).resize((gap, size[1])), (cut, 0))
    back.paste(side.crop((cut, 0, right, size[1])), (cut + gap, 0))
    rest = size[0] - side.width - gap
    back.paste(side.crop((right, 0, right + 1, size[1])).resize((rest, size[1])), (right + gap, 0))
    back.paste(side.crop((right, 0, side.width, size[1])), (size[0] - cut, 0))
    return back


for path in glob.glob("tex/*.png"):
    name = os.path.basename(path)[:-4]
    back = name.startswith("back-")
    card = flat(Image.open(path), (6, 8, 14) if back else (240, 232, 220))
    save(card, f"cards/{name}.jpg", 90 if back else 88)
    if name == "back-corp":
        save(ice_back(card), "cards/back-ice.jpg", 90)
for name in ("pcb", "pcb-glow", "hex", "emblem", "steel", "bench"):
    save(Image.open(f"dtex/{name}.png").convert("RGB"), f"table/{name}.jpg", 86)
# How rough the steel is goes in the green channel, and how bare in the blue.
bare = Image.open("dtex/steel-bare.png").convert("L")
rough = bare.point(lambda v: int(150 - 70 * v / 255))
save(Image.merge("RGB", (Image.new("L", bare.size), rough, bare)), "table/steel-mr.jpg", 88)
for name in ("s1", "s5", "s6"):
    Image.open(f"dtex/{name}.png").save(os.path.join(ASSETS, f"table/{name}.png"))
