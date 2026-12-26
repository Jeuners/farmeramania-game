#!/usr/bin/env python3
"""Erzeugt den eigenen Start-Katalog (crates/farm-core/data/starter/*.json).

Alles hier ist eigene Arbeit: Auswahl der Pflanzen, Bäume und Tiere (gewöhnliche Wörter), Kennungen, Werte aus Formeln,
Level-Kurve, Garten-Raster, Mühlen- und Zuchtrezepte. Nichts stammt aus dem Katalog eines anderen Spiels.
Aufruf: python3 tools/make_starter_pack.py   (schreibt deterministisch; zweimal ausführen ergibt dieselben Dateien)
"""
import json, math, os

OUT = os.path.join(os.path.dirname(__file__), "..", "crates", "farm-core", "data", "starter")
ALL_LAYOUTS = []  # leer = überall erlaubt (Feld `gardens`)

# ---------- Formeln ----------
def plant_price(growth_min):
    return max(1.0, float(math.ceil(0.33 * growth_min ** 0.82)))

def plant_yield(growth_min):
    return 2.0 + min(4.0, growth_min // 150)

def sell_each(price, units):
    # ein Zyklus bringt ca. 1,5x die Saat: Gewinn, aber kein Selbstläufer
    return round(price * 1.5 / units, 2)

def xp_of(price):
    return round(price * 0.11, 3)

# ---------- Pflanzen: (Kennung, Level, Wachstum in Minuten) ----------
PLANTS = [
    ("cress", 1, 1), ("salad", 1, 5), ("wheat", 1, 10), ("carrot", 1, 12),
    ("radish", 2, 15), ("spinach", 3, 20), ("daisy", 4, 30), ("hay", 4, 25), ("mint", 5, 40), ("oats", 5, 45),
    ("peas", 6, 60), ("maize", 6, 90), ("tulip", 7, 60), ("onion", 7, 75), ("basil", 8, 60), ("leek", 8, 100),
    ("potato", 9, 120), ("dill", 9, 50), ("cabbage", 10, 150), ("parsley", 10, 60), ("beetroot", 11, 150),
    ("chives", 12, 60), ("pumpkin", 12, 240), ("tomato", 13, 180), ("cucumber", 14, 150), ("thyme", 14, 90),
    ("rose", 15, 200), ("zucchini", 15, 200), ("broccoli", 16, 240), ("cauliflower", 17, 260), ("celery", 18, 240),
    ("rosemary", 18, 150), ("garlic", 19, 300), ("lily", 20, 300), ("eggplant", 20, 360), ("pepper", 21, 360),
    ("sage", 21, 150), ("barley", 22, 300), ("rye", 23, 300), ("buckwheat", 24, 360), ("iris", 25, 360),
    ("sunflower", 25, 480), ("strawberry", 26, 420), ("raspberry", 28, 480), ("blueberry", 30, 540),
    ("melon", 32, 600), ("asparagus", 34, 720), ("artichoke", 36, 720), ("lavender", 38, 480),
]

# ---------- Bäume: (Kennung, Level, Erntezeit in Stunden); Stufen 0..2 ----------
TREES = [
    ("apple", 3, 12), ("pear", 6, 14), ("cherry", 9, 16), ("plum", 12, 18), ("peach", 16, 20), ("apricot", 20, 22),
    ("walnut", 24, 24), ("hazelnut", 28, 26), ("olive", 32, 28), ("fig", 36, 30), ("lemon", 40, 32), ("orange", 44, 34),
]

# ---------- Tiere: (Kennung, Level, Zeit in Minuten, Kind-Rasse) ----------
ANIMALS = [
    ("chicken", 2, 90, "brownChicken"), ("rabbit", 4, 120, "whiteRabbit"), ("sheep", 6, 180, "blackSheep"),
    ("cow", 8, 240, "spottedCow"), ("goat", 10, 300, "dwarfGoat"), ("pig", 12, 360, "pinkPig"),
    ("duck", 14, 150, "mallardDuck"), ("goose", 16, 210, "greyGoose"), ("turkey", 18, 270, "bronzeTurkey"),
    ("horse", 20, 420, "chestnutHorse"), ("llama", 22, 480, "woollyLlama"), ("donkey", 24, 540, "greyDonkey"),
]

# ---------- Deko: (Kennung, Preis, Breite, Höhe) ----------
DECO = [
    ("fountain", 150, 1, 1), ("bench", 60, 1, 1), ("lantern", 40, 1, 1), ("scarecrow", 90, 1, 1), ("flowerpot", 30, 1, 1),
    ("birdhouse", 70, 1, 1), ("haybale", 25, 1, 1), ("hedge", 45, 1, 1), ("statue", 260, 1, 1), ("well", 180, 1, 1),
    ("windmill", 520, 2, 2), ("gazebo", 640, 2, 2), ("greenhouse", 780, 2, 2), ("fence", 20, 1, 1),
]

ITEM_FIELDS = ["id", "uid", "level", "price", "sell_price", "currency", "buyable", "sellable", "event_only", "dev_only", "kind",
               "subtype", "growth_secs", "production_secs", "yield_count", "yield_item", "xp", "dung", "width", "height", "layer", "gardens",
               "upgrade_of", "upgrade_step", "feed", "materials"]

_uid = [0]
def item(**kw):
    _uid[0] += 1
    base = dict(uid=_uid[0], level=1, price=0.0, sell_price=0.0, currency="coins", buyable=False, sellable=False, event_only=False,
                dev_only=False, kind="other", subtype="", growth_secs=0.0, production_secs=0.0, yield_count=0.0, yield_item="", xp=0.0, dung=0,
                width=1, height=1, layer=0, gardens=list(ALL_LAYOUTS), upgrade_of="", upgrade_step=0, feed="", materials=[])
    base.update(kw)
    return {k: base[k] for k in ITEM_FIELDS}

def build_items():
    items = []
    for pid, level, g in PLANTS:
        price = plant_price(g)
        units = plant_yield(g)
        items.append(item(id=pid, level=level, price=price, sell_price=sell_each(price, units), buyable=True, sellable=True,
                          kind="plant", subtype="plant", growth_secs=g * 60.0, yield_count=units, yield_item=pid, xp=xp_of(price)))
    for tid, level, hours in TREES:
        base = float(40 * level + 120)
        for stage in range(3):
            fruit = 4.0 + 2.0 * stage
            items.append(item(id=tid if stage == 0 else f"{tid}_{stage}", level=level, price=base * (1, 4, 12)[stage],
                              sell_price=round(base / 4, 1) if stage == 0 else 0.0, buyable=True, sellable=(stage == 0),
                              kind="tree", subtype="upgrade", growth_secs=hours * 3600.0 * (1.0, 0.9, 0.8)[stage], yield_count=fruit, yield_item=tid,
                              xp=round(base * 0.04, 2), upgrade_of=tid, upgrade_step=stage))
    for aid, level, minutes, child in ANIMALS:
        base = float(30 * level + 120)
        for stage in range(3):
            items.append(item(id=f"{aid}_upgrade_{stage}", level=level, price=base * (1, 4, 10)[stage], buyable=True,
                              kind="animal", subtype="upgrade", growth_secs=minutes * 60.0 * (1.0, 0.9, 0.8)[stage], yield_count=1.0 + stage,
                              yield_item=aid, xp=round(base * 0.05 * (1 + stage), 2), dung=1, width=2, height=2, upgrade_of=f"{aid}_upgrade_0",
                              upgrade_step=stage, feed=aid))
        # das Stallprodukt (Lagerware) und das Zuchtkind
        items.append(item(id=aid, level=level, sell_price=round(base * 0.22, 1), sellable=True, kind="animal", subtype="stable",
                          growth_secs=minutes * 60.0, yield_count=1.0, yield_item=aid, xp=1.0, feed=aid))
        items.append(item(id=child, level=max(level, 21), sell_price=round(base * 0.9, 1), sellable=True, kind="breeding", xp=4.0))
    for did, price, w, h in DECO:
        items.append(item(id=did, price=float(price), sell_price=round(price / 5, 1), buyable=True, kind="vanity", width=w, height=h))
    # Verbrauchsgüter, die der Kern fest kennt: Wasser (Markt), Dünger (aus dem Stall), Superfutter (Zucht)
    items.append(item(id="water", price=1.0, sell_price=1.0, buyable=True, kind="other"))
    items.append(item(id="dung", price=100.0, sell_price=100.0, sellable=True, kind="other", subtype="consumable"))
    items.append(item(id="superfutter", level=2, price=1.0, sell_price=1.0, buyable=False, kind="other", subtype="consumable"))
    return items

def build_levels(count=100):
    out = [0]
    for n in range(1, count):
        out.append(int(round(40 * n ** 2.05 / 5.0) * 5))
    return out

# ---------- Garten-Raster: 15 eigene Formen, jeweils in Zonen von innen nach außen ----------
N = 22

def zones_from_mask(mask, steps):
    cx = sum(x for y in range(N) for x in range(N) if mask(x, y)) / max(1, sum(1 for y in range(N) for x in range(N) if mask(x, y)))
    cy = sum(y for y in range(N) for x in range(N) if mask(x, y)) / max(1, sum(1 for y in range(N) for x in range(N) if mask(x, y)))
    cells = [(x, y) for y in range(N) for x in range(N) if mask(x, y)]
    dist = {c: math.hypot(c[0] - cx, (c[1] - cy) * 1.0) for c in cells}
    order = sorted(cells, key=lambda c: (dist[c], c[1], c[0]))
    grid = [[0] * N for _ in range(N)]
    per = max(1, math.ceil(len(order) / steps))
    for i, (x, y) in enumerate(order):
        grid[y][x] = 1 + min(steps - 1, i // per)
    return grid

def shapes():
    c = (N - 1) / 2.0
    def rect(x0, y0, x1, y1):
        return lambda x, y: x0 <= x <= x1 and y0 <= y <= y1
    def ellipse(rx, ry):
        return lambda x, y: ((x - c) / rx) ** 2 + ((y - c) / ry) ** 2 <= 1.0
    def diamond(r):
        return lambda x, y: abs(x - c) + abs(y - c) <= r
    def ring(ro, ri):
        return lambda x, y: ri <= math.hypot(x - c, y - c) <= ro
    def cross(w):
        return lambda x, y: abs(x - c) <= w or abs(y - c) <= w
    def l_shape():
        return lambda x, y: (3 <= x <= 9 and 3 <= y <= 18) or (3 <= x <= 18 and 12 <= y <= 18)
    def t_shape():
        return lambda x, y: (3 <= y <= 8 and 2 <= x <= 19) or (8 <= y <= 19 and 8 <= x <= 13)
    def islands():
        return lambda x, y: math.hypot(x - 6, y - 6) <= 5 or math.hypot(x - 15, y - 15) <= 5.5 or (abs(x - y) <= 1 and 5 <= x <= 16)
    def stripes():
        return lambda x, y: 2 <= x <= 19 and 3 <= y <= 18 and (y % 6 != 5)
    def blob(seed):
        def f(x, y):
            a = math.atan2(y - c, x - c)
            r = 8.2 + 2.3 * math.sin(3 * a + seed) + 1.2 * math.cos(5 * a - seed)
            return math.hypot(x - c, y - c) <= r
        return f
    return [
        (rect(4, 5, 17, 16), 6), (blob(0.4), 8), (ellipse(9, 6), 6), (diamond(9), 7), (rect(2, 2, 19, 19), 9),
        (blob(1.7), 7), (cross(3), 7), (ring(10, 4), 8), (l_shape(), 6), (ellipse(6, 9), 6), (t_shape(), 6),
        (islands(), 7), (blob(2.9), 9), (stripes(), 6), (diamond(7), 5),
    ]

def build_layouts():
    return [zones_from_mask(mask, steps) for mask, steps in shapes()]

# ---------- Mühle: Futter aus Pflanzen ----------
# Plätze im Mühlen-Stapel (laufender Auftrag + wartende); das Mühlen-Fenster plant ganze Stapel.
MILL_QUEUE_SIZE = 12

def build_mill():
    plants = {p[0]: p for p in PLANTS}
    recipes = []
    # Tier -> Zutaten (Pflanzen, die zum Level passen)
    wants = {
        "chicken": [("wheat", 2)], "rabbit": [("carrot", 2), ("salad", 1)], "sheep": [("hay", 2), ("oats", 1)], "cow": [("hay", 3), ("maize", 1)],
        "goat": [("oats", 2), ("spinach", 2)], "pig": [("potato", 3), ("beetroot", 1)], "duck": [("peas", 2), ("wheat", 2)],
        "goose": [("cabbage", 2), ("oats", 2)], "turkey": [("maize", 3), ("pumpkin", 1)], "horse": [("hay", 4), ("carrot", 3)],
        "llama": [("barley", 3), ("hay", 2)], "donkey": [("rye", 3), ("hay", 2)],
    }
    for i, (aid, level, _, _) in enumerate(ANIMALS):
        ing = [[p, q] for p, q in wants[aid]]
        recipes.append({"id": 1 + i, "feed": aid, "amount": 1, "ingredients": ing, "seconds": 120 + 30 * i, "min_level": level})
    recipes.append({"id": 100, "feed": "superfutter", "amount": 1, "ingredients": [["carrot", 4], ["oats", 3], ["pumpkin", 1]], "seconds": 600, "min_level": 8})
    for aid, ing in wants.items():
        for p, _ in ing:
            assert p in plants, f"Zutat {p} fehlt in den Pflanzen"
    return {"queue_size": MILL_QUEUE_SIZE, "recipes": recipes}

def build_breeding():
    return {"min_level": 12, "seconds": 3600, "base_xp": 40, "superfeed": 2,
            "recipes": [{"parent": a, "child": child, "min_level": max(level, 12)} for a, level, _, child in ANIMALS]}

def write(name, data):
    path = os.path.join(OUT, name)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, separators=(",", ":"))
        f.write("\n")
    print(name, os.path.getsize(path), "Bytes")

if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    items = build_items()
    write("game_data.json", {"items": items, "levels": build_levels(), "garden_layouts": build_layouts()})
    write("mill.json", build_mill())
    write("breeding.json", build_breeding())
    print(len(items), "Items,", len(PLANTS), "Pflanzen,", len(TREES), "Bäume,", len(ANIMALS), "Tiere,", len(DECO), "Deko")
