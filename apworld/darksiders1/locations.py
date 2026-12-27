from __future__ import annotations

import json
import pkgutil
from dataclasses import dataclass

from .items import BASE_ID


@dataclass(frozen=True)
class DS1LocationData:
    code: int | None
    name: str
    region: str
    kind: str
    subregion: str = ""
    rid: int | None = None
    lid: int | None = None
    oid: int | None = None


STORY_LOCATIONS: tuple[DS1LocationData, ...] = (
    DS1LocationData(BASE_ID + 20_001, "Crossroads - Earthcaller Pedestal", "Crossroads", "gear"),
    DS1LocationData(BASE_ID + 20_002, "Crossroads - Shadowflight Reward", "Crossroads", "gear"),
    DS1LocationData(BASE_ID + 20_003, "Crossroads - Mercy Reward", "Crossroads", "weapon"),
    DS1LocationData(BASE_ID + 20_004, "Crossroads - Chaos Form Awakening", "Crossroads", "weapon"),
    DS1LocationData(BASE_ID + 20_005, "Council - Blade Geyser", "Crossroads", "weapon"),
    DS1LocationData(BASE_ID + 20_006, "Twilight Cathedral - Crossblade", "Twilight Cathedral", "gear"),
    DS1LocationData(BASE_ID + 20_007, "Twilight Cathedral - Tiamat (Demon Heart)", "Twilight Cathedral (Inner)", "boss"),
    DS1LocationData(BASE_ID + 20_008, "The Hollows - Tremor Gauntlet", "The Hollows", "gear"),
    DS1LocationData(BASE_ID + 20_009, "The Hollows - Griever (Demon Heart)", "The Hollows (Inner)", "boss"),
    DS1LocationData(BASE_ID + 20_010, "Ashlands - Stygian (Demon Heart)", "Ashlands", "boss"),
    DS1LocationData(BASE_ID + 20_011, "Iron Canopy - Abyssal Chain", "Iron Canopy", "gear"),
    DS1LocationData(BASE_ID + 20_012, "Iron Canopy - Silitha (Demon Heart)", "Iron Canopy (Inner)", "boss"),
    DS1LocationData(BASE_ID + 20_013, "Black Throne - Voidwalker", "Black Throne", "gear"),
    DS1LocationData(BASE_ID + 20_014, "Black Throne - Straga", "Black Throne (Inner)", "boss"),
    DS1LocationData(BASE_ID + 20_015, "Black Throne - Azrael's Mask of Shadows", "Black Throne (Inner)", "gear"),
    DS1LocationData(BASE_ID + 20_016, "Crossroads - Armageddon Blade Shard 1", "Crossroads", "story"),
    DS1LocationData(BASE_ID + 20_017, "Crossroads - Armageddon Blade Shard 2", "Crossroads", "story"),
    DS1LocationData(BASE_ID + 20_018, "Dry Road - Armageddon Blade Shard 3", "Dry Road", "story"),
    DS1LocationData(BASE_ID + 20_019, "Ashlands - Armageddon Blade Shard 4", "Ashlands", "story"),
    DS1LocationData(BASE_ID + 20_020, "The Hollows - Armageddon Blade Shard 5", "Crossroads (East)", "story"),
    DS1LocationData(BASE_ID + 20_021, "Iron Canopy - Armageddon Blade Shard 6", "Crossroads (Anvil's Gate)", "story"),
    DS1LocationData(BASE_ID + 20_022, "Eden - Armageddon Blade Shard 7", "Eden", "story"),
    DS1LocationData(BASE_ID + 20_023, "Crossroads - Reforged Armageddon Blade", "Crossroads", "story"),
    DS1LocationData(BASE_ID + 20_030, "Vulgrim - Scythe Purchase", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_031, "Vulgrim - Harvester Purchase", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_032, "Vulgrim - Wrath Core Purchase", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_034, "Vulgrim - Wrath Shard Purchase", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_035, "Vulgrim - Stoneskin Purchase", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_036, "Vulgrim - Immolation Purchase", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_037, "Vulgrim - Affliction Purchase", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_038, "Vulgrim - Weapon Master (Divination)", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_039, "Vulgrim - Combat Lore (Transfixion)", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_040, "Vulgrim - Bane Purchase", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_041, "Vulgrim - Inventory Slot Purchase", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_042, "Vulgrim - Chaos Form Duration", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_043, "Vulgrim - Crossblade Ricochet Lv1", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_044, "Vulgrim - Crossblade Ricochet Lv2", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_045, "Vulgrim - Crossblade Shredder", "Crossroads", "shop"),
    DS1LocationData(BASE_ID + 20_046, "Vulgrim - Mercy Damage Upgrade", "Crossroads", "shop"),
    DS1LocationData(None, "Defeat the Destroyer", "Final Boss", "event"),
)


def _load_baked_chests() -> list[DS1LocationData]:
    raw_bytes = pkgutil.get_data(__package__ or "darksiders1", "data/locations.json")
    if raw_bytes is None:
        return []
    raw = json.loads(raw_bytes.decode("utf-8"))
    return [
        DS1LocationData(
            code=BASE_ID + 10_000 + int(entry["offset"]),
            name=entry["name"],
            region=entry["region"],
            kind=entry["kind"],
            subregion=entry.get("subregion", ""),
            rid=entry.get("rid"),
            lid=entry.get("lid"),
            oid=entry.get("oid"),
        )
        for entry in raw
    ]


KILLSANITY_TARGETS: tuple[int, ...] = tuple(range(10, 501, 10))


def build_location_table() -> dict[str, DS1LocationData]:
    table: dict[str, DS1LocationData] = {}
    for loc in _load_baked_chests():
        table[loc.name] = loc
    for loc in STORY_LOCATIONS:
        table[loc.name] = loc
    for target in KILLSANITY_TARGETS:
        name = f"Killsanity - {target} Kills"
        table[name] = DS1LocationData(
            code=BASE_ID + 30_000 + target,
            name=name,
            region="Crossroads",
            kind="killsanity",
        )
    return table


LOCATION_TABLE: dict[str, DS1LocationData] = build_location_table()
LOCATION_NAME_TO_ID: dict[str, int] = {
    name: data.code for name, data in LOCATION_TABLE.items() if data.code is not None
}
