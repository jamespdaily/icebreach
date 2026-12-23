#!/usr/bin/env python3
"""Cuts card art out of Null Signal's print-and-play sheets. The art is only
cropped, and ice is turned upright, the way it lies on the table.

    pdftoppm -r 300 -jpeg elevation_a4.pdf sheets/h
    python3 tools/card_art.py sheets elevation
    python3 tools/card_art.py sheets elevation biawak sang_kancil

Needs Pillow. The pictures go to `web/cards`; `tools/card_faces.mjs` then makes
the cards that the desktop version shows.
"""

import sys
from pathlib import Path

from PIL import Image

OUT = Path(__file__).parent.parent / "web/cards"

# Where a card is at 300 dots per inch, and where on it the art is, as left,
# top, width and height.
CARD = (744, 1039)
CORNER = (124, 195)
PROGRAM = (56, 118, 608, 380)
HARDWARE = (20, 112, 680, 425)
EVENT = (10, 110, 724, 452)
RUNNER = (100, 170, 560, 350)
CORP = (10, 160, 724, 452)
AGENDA = (60, 100, 624, 390)
ASSET = (60, 112, 640, 400)
OPERATION = (10, 112, 632, 395)
ICE = (130, 545, 525, 485)
RESOURCE = (30, 110, 660, 412)
UPGRADE = (40, 110, 640, 400)
# Elevation's costs are printed further down, and its Runners stand taller.
LOW_EVENT = (10, 140, 724, 440)
LOW_OPERATION = (10, 150, 640, 400)
TALL_RUNNER = (100, 135, 560, 350)

# Page, row, column and kind.
SYSTEM_GATEWAY = {
    "zahya_sadeghi_versatile_smuggler": (3, 0, 0, RUNNER),
    "mutual_favor": (3, 0, 1, EVENT),
    "marjanah": (3, 2, 0, PROGRAM),
    "tranquilizer": (3, 2, 1, PROGRAM),
    "tao_salonga_telepresence_magician": (4, 0, 0, RUNNER),
    "dzmz_optimizer": (4, 1, 0, HARDWARE),
    "pantograph": (4, 1, 1, HARDWARE),
    "conduit": (4, 1, 2, PROGRAM),
    "echelon": (4, 2, 0, PROGRAM),
    "t400_memory_diamond": (5, 1, 0, HARDWARE),
    "haas_bioroid_precision_design": (5, 2, 1, CORP),
    "luminal_transubstantiation": (5, 2, 2, AGENDA),
    "ansel_1_0": (6, 0, 1, ICE),
    "sprint": (6, 1, 1, OPERATION),
    "jinteki_restoring_humanity": (6, 2, 0, CORP),
    "longevity_serum": (6, 2, 1, AGENDA),
    "hansei_review": (7, 0, 2, OPERATION),
    "neurospike": (7, 1, 0, OPERATION),
    "anoetic_void": (7, 1, 1, ASSET),
    "nbn_reality_plus": (7, 1, 2, CORP),
    "tomorrows_headline": (7, 2, 0, AGENDA),
    "spin_doctor": (7, 2, 1, ASSET),
    "funhouse": (7, 2, 2, ICE),
    "predictive_planogram": (8, 0, 1, OPERATION),
    "public_trail": (8, 0, 2, OPERATION),
    "amaze_amusements": (8, 1, 0, ASSET),
    "orbital_superiority": (9, 1, 1, AGENDA),
}
ELEVATION = {
    "barry_baz_wong_tri_maf_veteran": (4, 0, 2, TALL_RUNNER),
    "muslihat_multifarious_marketeer": (4, 1, 0, TALL_RUNNER),
    "bangun_when_disaster_strikes": (5, 1, 2, CORP),
    "the_zwicky_group_invisible_hands": (5, 2, 0, CORP),
    "clean_getaway": (9, 0, 0, LOW_EVENT),
    "lie_low": (9, 0, 1, LOW_EVENT),
    "maintenance_access": (9, 0, 2, LOW_EVENT),
    "transfer_of_wealth": (9, 1, 0, LOW_EVENT),
    "detente": (9, 1, 1, HARDWARE),
    "maglectric_rapid_748_mod": (9, 1, 2, HARDWARE),
    "sang_kancil": (9, 2, 0, PROGRAM),
    "fransofia_ward": (9, 2, 1, RESOURCE),
    "open_market": (9, 2, 2, RESOURCE),
    "side_hustle": (11, 0, 0, RESOURCE),
    "bumi_1_0": (11, 1, 2, ICE),
    "touch_ups": (14, 0, 0, LOW_OPERATION),
    "greenmail": (14, 0, 1, AGENDA),
    "off_the_books": (14, 0, 2, AGENDA),
    "anthill_excavation_contract": (14, 1, 0, ASSET),
    "plutus": (14, 1, 1, ASSET),
    "biawak": (14, 1, 2, ICE),
    "kessleroid": (14, 2, 0, ICE),
    "syailendra": (14, 2, 1, ICE),
    "key_performance_indicators": (14, 2, 2, LOW_OPERATION),
    "measured_response": (15, 0, 0, LOW_OPERATION),
    "flyswatter": (15, 0, 1, ICE),
    "lamplighter": (15, 0, 2, ICE),
    "petty_cash": (15, 1, 0, LOW_OPERATION),
    "mahkota_langit_grid": (15, 1, 1, UPGRADE),
}
SETS = {"system_gateway": SYSTEM_GATEWAY, "elevation": ELEVATION}

sheets = Path(sys.argv[1])
cards = SETS[sys.argv[2]]
for name in sys.argv[3:] or cards:
    page, row, column, (x, y, width, height) = cards[name]
    left = CORNER[0] + column * CARD[0] + x
    top = CORNER[1] + row * CARD[1] + y
    sheet = Image.open(sheets / f"h-{page:02d}.jpg")
    art = sheet.crop((left, top, left + width, top + height))
    if (x, y, width, height) == ICE:
        art = art.transpose(Image.ROTATE_270)
    art.save(OUT / f"{name}.jpg", quality=87, optimize=True)
