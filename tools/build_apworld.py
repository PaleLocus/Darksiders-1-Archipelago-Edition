import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PKG_DIR = ROOT / "apworld" / "darksiders1"
OUT_ZIP = ROOT / "dist" / "darksiders1.apworld"


def verify_reachability() -> None:
    sys.path.insert(0, str(ROOT / "apworld"))
    from darksiders1.items import ITEM_TABLE
    from darksiders1.locations import LOCATION_TABLE
    from darksiders1.regions import ALL_REGIONS, REGION_EXITS
    from darksiders1.rules import edge_requirements, has_all, location_requirements

    # Check every location sits in a declared region
    for name, loc in LOCATION_TABLE.items():
        if loc.region not in ALL_REGIONS:
            raise AssertionError(f"Location '{name}' references unknown region '{loc.region}'")

    # Simulate collecting all progression items in logical waves (BFS fixpoint)
    inv: dict[str, int] = {}
    reached = {"Menu"}
    gear_sources = {
        "Crossroads - Earthcaller Pedestal": ("Earthcaller", 1),
        "Crossroads - Shadowflight Reward": ("Shadowflight", 1),
        "Twilight Cathedral - Crossblade": ("Crossblade", 1),
        "Twilight Cathedral - Tiamat (Demon Heart)": ("Demon Heart", 1),
        "The Hollows - Tremor Gauntlet": ("Tremor Gauntlet", 1),
        "The Hollows - Griever (Demon Heart)": ("Demon Heart", 1),
        "Ashlands - Stygian (Demon Heart)": ("Demon Heart", 1),
        "Iron Canopy - Abyssal Chain": ("Abyssal Chain", 1),
        "Iron Canopy - Silitha (Demon Heart)": ("Demon Heart", 1),
        "Black Throne - Voidwalker": ("Voidwalker", 1),
        "Black Throne - Azrael's Mask of Shadows": ("Mask of Shadows", 1),
        "Crossroads - Reforged Armageddon Blade": ("Armageddon Blade", 1),
    }
    claimed: set[str] = set()
    changed = True
    while changed:
        changed = False
        for src in list(reached):
            for dst in REGION_EXITS.get(src, ()):
                if dst not in reached and has_all(inv, edge_requirements(src, dst)):
                    reached.add(dst)
                    changed = True
        for loc_name, (item, count) in gear_sources.items():
            loc = LOCATION_TABLE[loc_name]
            if loc.region in reached and loc_name not in claimed and has_all(inv, location_requirements(loc_name)):
                inv[item] = inv.get(item, 0) + count
                claimed.add(loc_name)
                changed = True
        for loc in LOCATION_TABLE.values():
            if loc.region in reached and loc.name not in claimed and has_all(inv, location_requirements(loc.name)):
                if loc.name.startswith(("Crossroads - Armageddon Blade Shard", "Dry Road - Armageddon Blade Shard", "Ashlands - Armageddon Blade Shard", "The Hollows - Armageddon Blade Shard", "Iron Canopy - Armageddon Blade Shard", "Eden - Armageddon Blade Shard")):
                    inv["Armageddon Blade Shard"] = inv.get("Armageddon Blade Shard", 0) + 1
                    claimed.add(loc.name)
                    changed = True
                elif loc.kind == "key_chest":
                    inv["Beholder's Key"] = inv.get("Beholder's Key", 0) + 1
                    claimed.add(loc.name)
                    changed = True

    missing_regions = set(ALL_REGIONS) - reached
    if missing_regions:
        raise AssertionError(f"Unreachable regions in vanilla-order check: {sorted(missing_regions)}")
    print(f"Logic OK: items={len(ITEM_TABLE)} locations={len(LOCATION_TABLE)} regions={len(ALL_REGIONS)}/{len(ALL_REGIONS)} reachable")
    print(f"  inventory snapshot: Demon Heart={inv.get('Demon Heart', 0)}, Shards={inv.get('Armageddon Blade Shard', 0)}")


def build_zip() -> None:
    OUT_ZIP.parent.mkdir(parents=True, exist_ok=True)
    files = [
        p for p in sorted(PKG_DIR.rglob("*"))
        if p.is_file() and "__pycache__" not in p.parts and p.suffix != ".pyc"
    ]
    with zipfile.ZipFile(OUT_ZIP, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
        for path in files:
            arcname = f"darksiders1/{path.relative_to(PKG_DIR).as_posix()}"
            zf.write(path, arcname)
    print(f"Built {OUT_ZIP} ({OUT_ZIP.stat().st_size:,} bytes, {len(files)} files)")


if __name__ == "__main__":
    verify_reachability()
    build_zip()
