"""Cuts Null Signal Games' card backs out of the pictures on their site.

Their print-and-play files leave the backs out, but an announcement and a set
page each show one card whole, only tilted. Each is turned upright and
otherwise left as it is. From the folder the other scripts are run in:

    curl -O https://nullsignal.games/wp-content/uploads/2022/07/New-Backs-Spread.png
    curl -O https://nullsignal.games/wp-content/uploads/2022/07/Corp-Backs-Fan.png
"""

import numpy as np
from PIL import Image

SIZE = (786, 1098)


def upright(path):
    """The front card of a fan, which has nothing behind its left side."""
    fan = Image.open(path).convert("RGBA")
    solid = np.array(fan.getchannel("A")) > 128
    columns = np.flatnonzero(solid.any(axis=0))
    left, middle = columns[0], (columns[0] + columns[-1]) // 2
    wide = middle - left

    # The top, bottom and left edges are straight lines away from the corners.
    across = np.arange(left + wide // 3, left + wide * 3 // 4)
    top = np.polyfit(across, [np.argmax(solid[:, x]) for x in across], 1)
    ends = [len(solid) - np.argmax(solid[::-1, x]) for x in across]
    bottom = np.polyfit(across, ends, 1)
    rows = np.flatnonzero(solid.any(axis=1))
    tall = rows[-1] - rows[0]
    down = np.arange(rows[0] + tall // 3, rows[0] + tall * 3 // 4)
    side = np.polyfit(down, [np.argmax(solid[y]) for y in down], 1)

    def corner(edge):
        y = (edge[0] * side[1] + edge[1]) / (1 - edge[0] * side[0])
        return np.array([side[0] * y + side[1], y])

    start, end = corner(top), corner(bottom)
    y = (end - start) / SIZE[1]
    x = np.array([y[1], -y[0]])
    place = (x[0], y[0], start[0], x[1], y[1], start[1])
    card = fan.transform(SIZE, Image.AFFINE, place, Image.BICUBIC)

    # Something of the card's own colour goes under its rounded corners.
    grown = card.resize((round(SIZE[0] * 1.06), round(SIZE[1] * 1.06)))
    under = Image.new("RGBA", SIZE, grown.getpixel((40, 40)))
    under.alpha_composite(grown.crop((24, 33, 24 + SIZE[0], 33 + SIZE[1])))
    under.alpha_composite(card)
    return under


upright("Corp-Backs-Fan.png").save("tex/back-corp.png")
upright("New-Backs-Spread.png").save("tex/back-run.png")
