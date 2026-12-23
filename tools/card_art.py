#!/usr/bin/env python3
"""Cuts card art out of Null Signal's print-and-play sheets. The art is only
cropped, and ice is turned upright, the way it lies on the table.

    pdftoppm -r 300 -jpeg elevation_a4.pdf sheets/h
    python3 tools/card_art.py sheets elevation
    python3 tools/card_art.py sheets elevation biawak sang_kancil

Needs Pillow. The art goes to `web/cards`, and that of ice to the desktop
version too, for its holograms.
"""

import sys
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).parent.parent
ART = ROOT / "web/cards"
ICE_ART = ROOT / "crates/desktop/assets/art"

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

# Page, row, column and kind. The first cards' art was cut by hand: they have no
# kind here, and are left alone.
SYSTEM_GATEWAY = {
    "rene_loup_arcemont_party_animal": (2, 0, 0, None),
    "wildcat_strike": (2, 0, 1, None),
    "carnivore": (2, 0, 2, None),
    "botulus": (2, 1, 0, None),
    "buzzsaw": (2, 1, 1, None),
    "cleaver": (2, 1, 2, None),
    "fermenter": (2, 2, 0, None),
    "leech": (2, 2, 1, None),
    "cookbook": (2, 2, 2, None),
    "zahya_sadeghi_versatile_smuggler": (3, 0, 0, RUNNER),
    "mutual_favor": (3, 0, 1, EVENT),
    "tread_lightly": (3, 0, 2, None),
    "docklands_pass": (3, 1, 0, None),
    "pennyshaver": (3, 1, 1, None),
    "carmen": (3, 1, 2, None),
    "marjanah": (3, 2, 0, PROGRAM),
    "tranquilizer": (3, 2, 1, PROGRAM),
    "red_team": (3, 2, 2, None),
    "tao_salonga_telepresence_magician": (4, 0, 0, RUNNER),
    "creative_commission": (4, 0, 1, None),
    "vrcation": (4, 0, 2, None),
    "dzmz_optimizer": (4, 1, 0, HARDWARE),
    "pantograph": (4, 1, 1, HARDWARE),
    "conduit": (4, 1, 2, PROGRAM),
    "echelon": (4, 2, 0, PROGRAM),
    "unity": (4, 2, 1, None),
    "telework_contract": (4, 2, 2, None),
    "jailbreak": (5, 0, 0, None),
    "overclock": (5, 0, 1, None),
    "sure_gamble": (5, 0, 2, None),
    "t400_memory_diamond": (5, 1, 0, HARDWARE),
    "mayfly": (5, 1, 1, None),
    "smartware_distributor": (5, 1, 2, None),
    "verbal_plasticity": (5, 2, 0, None),
    "haas_bioroid_precision_design": (5, 2, 1, CORP),
    "luminal_transubstantiation": (5, 2, 2, AGENDA),
    "nico_campaign": (6, 0, 0, None),
    "ansel_1_0": (6, 0, 1, ICE),
    "bran_1_0": (6, 0, 2, None),
    "seamless_launch": (6, 1, 0, None),
    "sprint": (6, 1, 1, OPERATION),
    "manegarm_skunkworks": (6, 1, 2, None),
    "jinteki_restoring_humanity": (6, 2, 0, CORP),
    "longevity_serum": (6, 2, 1, AGENDA),
    "urtica_cipher": (6, 2, 2, None),
    "diviner": (7, 0, 0, None),
    "karuna": (7, 0, 1, None),
    "hansei_review": (7, 0, 2, OPERATION),
    "neurospike": (7, 1, 0, OPERATION),
    "anoetic_void": (7, 1, 1, ASSET),
    "nbn_reality_plus": (7, 1, 2, CORP),
    "tomorrows_headline": (7, 2, 0, AGENDA),
    "spin_doctor": (7, 2, 1, ASSET),
    "funhouse": (7, 2, 2, ICE),
    "ping": (8, 0, 0, None),
    "predictive_planogram": (8, 0, 1, OPERATION),
    "public_trail": (8, 0, 2, OPERATION),
    "amaze_amusements": (8, 1, 0, ASSET),
    "weyland_consortium_built_to_last": (8, 1, 1, None),
    "above_the_law": (8, 1, 2, None),
    "clearinghouse": (8, 2, 0, None),
    "ballista": (8, 2, 1, None),
    "pharos": (8, 2, 2, None),
    "government_subsidy": (9, 0, 0, None),
    "retribution": (9, 0, 1, None),
    "malapert_data_vault": (9, 0, 2, None),
    "offworld_office": (9, 1, 0, None),
    "orbital_superiority": (9, 1, 1, AGENDA),
    "send_a_message": (9, 1, 2, None),
    "superconducting_hub": (9, 2, 0, None),
    "regolith_mining_license": (9, 2, 1, None),
    "palisade": (9, 2, 2, None),
    "tithe": (10, 0, 0, None),
    "whitespace": (10, 0, 1, None),
    "hedge_fund": (10, 0, 2, None),
    "the_catalyst_convention_breaker": (10, 1, 0, None),
    "the_syndicate_profit_over_principle": (10, 1, 1, None),
}
ELEVATION = {
    "ryo_phoenix_ono_out_of_the_ashes": (4, 0, 0, TALL_RUNNER),
    "topan_ormas_leader": (4, 0, 1, TALL_RUNNER),
    "barry_baz_wong_tri_maf_veteran": (4, 0, 2, TALL_RUNNER),
    "muslihat_multifarious_marketeer": (4, 1, 0, TALL_RUNNER),
    "dewi_subrotoputri_pedagogical_dhalang": (4, 1, 1, TALL_RUNNER),
    "dewi_subrotoputri_shadow_guide": (4, 1, 2, TALL_RUNNER),
    "magdalene_keino_chemutai_cryptarchitect": (4, 2, 0, TALL_RUNNER),
    "leo_construction_labor_solutions": (4, 2, 1, CORP),
    "poetri_luxury_brands_all_the_rage": (4, 2, 2, CORP),
    "au_co_the_gold_standard_in_clones": (5, 0, 0, CORP),
    "pt_untaian_lifes_building_blocks": (5, 0, 1, CORP),
    "nebula_talent_management_making_stars": (5, 0, 2, CORP),
    "gemilang_arena_burning_bright": (5, 1, 0, CORP),
    "synapse_global_faster_than_thought": (5, 1, 1, CORP),
    "bangun_when_disaster_strikes": (5, 1, 2, CORP),
    "the_zwicky_group_invisible_hands": (5, 2, 0, CORP),
    "charm_offensive": (8, 0, 0, LOW_EVENT),
    "scrounge": (8, 0, 1, LOW_EVENT),
    "shred": (8, 0, 2, LOW_EVENT),
    "bling": (8, 1, 0, HARDWARE),
    "gourmand": (8, 1, 1, PROGRAM),
    "hantu": (8, 1, 2, PROGRAM),
    "rising_tide": (8, 2, 0, PROGRAM),
    "cacophony": (8, 2, 1, RESOURCE),
    "rent_rioters": (8, 2, 2, RESOURCE),
    "clean_getaway": (9, 0, 0, LOW_EVENT),
    "lie_low": (9, 0, 1, LOW_EVENT),
    "maintenance_access": (9, 0, 2, LOW_EVENT),
    "transfer_of_wealth": (9, 1, 0, LOW_EVENT),
    "detente": (9, 1, 1, HARDWARE),
    "maglectric_rapid_748_mod": (9, 1, 2, HARDWARE),
    "sang_kancil": (9, 2, 0, PROGRAM),
    "fransofia_ward": (9, 2, 1, RESOURCE),
    "open_market": (9, 2, 2, RESOURCE),
    "illumination": (10, 0, 0, LOW_EVENT),
    "ritual": (10, 0, 1, LOW_EVENT),
    "gamedragon_pro": (10, 0, 2, HARDWARE),
    "madani": (10, 1, 0, HARDWARE),
    "azimat": (10, 1, 1, PROGRAM),
    "chromatophores": (10, 1, 2, PROGRAM),
    "devadatta_drone": (10, 2, 0, PROGRAM),
    "principia": (10, 2, 1, PROGRAM),
    "knickknack_obrian": (10, 2, 2, RESOURCE),
    "side_hustle": (11, 0, 0, RESOURCE),
    "aggressive_trendsetting": (11, 0, 1, AGENDA),
    "project_ingatan": (11, 0, 2, AGENDA),
    "humanoid_resources": (11, 1, 0, ASSET),
    "otto_campaign": (11, 1, 1, ASSET),
    "bumi_1_0": (11, 1, 2, ICE),
    "scatter_field": (11, 2, 0, ICE),
    "nanomanagement": (11, 2, 1, LOW_OPERATION),
    "top_down_solutions": (11, 2, 2, LOW_OPERATION),
    "mercia_b4ll4rd": (12, 0, 0, UPGRADE),
    "proprionegation": (12, 0, 1, AGENDA),
    "sericulture_expansion": (12, 0, 2, AGENDA),
    "byte": (12, 1, 0, ASSET),
    "phat_gioan_baotixita": (12, 1, 1, ASSET),
    "empiricist": (12, 1, 2, ICE),
    "mycoweb": (12, 2, 0, ICE),
    "semak_samun": (12, 2, 1, ICE),
    "peer_review": (12, 2, 2, LOW_OPERATION),
    "mitra_aman": (13, 0, 0, UPGRADE),
    "embedded_reporting": (13, 0, 1, AGENDA),
    "next_big_thing": (13, 0, 2, AGENDA),
    "idiosyncresis": (13, 1, 0, ASSET),
    "public_access_plaza": (13, 1, 1, ASSET),
    "doomscroll": (13, 1, 2, ICE),
    "n_pot": (13, 2, 0, ICE),
    "bigger_picture": (13, 2, 1, LOW_OPERATION),
    "ip_enforcement": (13, 2, 2, LOW_OPERATION),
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
    page, row, column, box = cards[name]
    left = CORNER[0] + column * CARD[0]
    top = CORNER[1] + row * CARD[1]
    sheet = Image.open(sheets / f"h-{page:02d}.jpg")
    front = sheet.crop((left, top, left + CARD[0], top + CARD[1]))
    if box:
        x, y, width, height = box
        art = front.crop((x, y, x + width, y + height))
        if box == ICE:
            art = art.transpose(Image.ROTATE_270)
        for folder in (ART, ICE_ART) if box == ICE else (ART,):
            art.save(folder / f"{name}.jpg", quality=87, optimize=True)
