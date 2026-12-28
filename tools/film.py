"""Makes a moving picture of what the game filmed, with the mouse drawn in.

    cargo run -p icebreach-desktop -- --script "pace 60;film frames;...;cut"
    python tools/film.py frames docs/pictures/run.webp

`crates/desktop/src/check.rs` says what else a script can do. Two more numbers
say how wide the picture is and how many milliseconds each frame stays. Needs
`pip install pillow`.
"""

import pathlib
import sys

from PIL import Image, ImageDraw

# The arrow, from its tip, on a screen 1080 high.
ARROW = [(0, 0), (0, 41), (9.5, 32.5), (16, 47), (23, 44), (16.5, 30), (29, 29)]
# How many frames the ring of a click is seen for, and how far it grows.
RING = 7
REACH = 46
LIME = (200, 255, 61)
# Everything is drawn this much larger first, so that edges are smooth.
FINER = 4


def pointed(picture, x, y, since):
    """The picture with the mouse there, this many frames after a click."""
    scale = picture.height / 1080 * FINER
    reach = round(REACH * 1.2 * scale / FINER)
    left, top = round(x) - reach, round(y) - reach
    sheet = Image.new("RGBA", (2 * reach * FINER,) * 2)
    draw = ImageDraw.Draw(sheet)
    middle = ((x - left) * FINER, (y - top) * FINER)
    if since < RING:
        part = (since + 1) / RING
        far = REACH * scale * part**0.5
        box = [middle[0] - far, middle[1] - far, middle[0] + far, middle[1] + far]
        draw.ellipse(box, outline=(*LIME, round(255 * (1 - part * 0.8))), width=round(5 * scale))
    corners = [(middle[0] + a * scale, middle[1] + b * scale) for a, b in ARROW]
    draw.line([*corners, *corners[:2]], fill=(8, 8, 16, 255), width=round(7 * scale), joint="curve")
    draw.polygon(corners, fill=(255, 255, 255, 255))
    sheet = sheet.resize((2 * reach,) * 2, Image.LANCZOS)
    picture.paste(sheet, (left, top), sheet)
    return picture


def main():
    folder, out = map(pathlib.Path, sys.argv[1:3])
    width, stays = [int(given) for given in sys.argv[3:5]] + [960, 60][len(sys.argv[3:5]) :]
    mouse = [line.split() for line in (folder / "mouse.txt").read_text().splitlines()]
    frames, since, held = [], RING, False
    for file, (x, y, pressed) in zip(sorted(folder.glob("*.png")), mouse):
        picture = Image.open(file).convert("RGB")
        picture = picture.resize((width, round(width * picture.height / picture.width)), Image.LANCZOS)
        since = 0 if pressed == "1" and not held else since + 1
        held = pressed == "1"
        frames.append(pointed(picture, float(x) * width, float(y) * picture.height, since))
    # The end can be looked at before it begins again.
    lasts = [stays] * (len(frames) - 1) + [1500]
    frames[0].save(out, save_all=True, append_images=frames[1:], duration=lasts, loop=0, quality=32, method=4)
    print(f"{len(frames)} frames, {out.stat().st_size / 1e6:.1f} MB")


main()
