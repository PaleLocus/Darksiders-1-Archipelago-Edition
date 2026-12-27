import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RAW = ROOT / "re" / "catalog_raw.json"
OUT = ROOT / "apworld" / "darksiders1" / "data" / "locations.json"

REGION_MAP = {
    "CI": "Crossroads",
    "SH": "Crossroads",
    "SR": "Ashlands",
    "Ch": "Twilight Cathedral",
    "ch": "Twilight Cathedral",
    "SW": "The Hollows",
    "AL": "Ashlands",
    "SM": "Dry Road",
    "IC": "Iron Canopy",
    "OT": "Black Throne",
    "Eden": "Eden",
}

CLASS_KIND = {
    "special_casket/chest_soulchest": "chest_soul",
    "special_casket/chest_healthchest": "chest_health",
    "special_casket/chest_wrathchest": "chest_wrath",
    "special_casket/chest_wrathshard": "shard_wrath",
    "special_casket/chest_healthshard": "shard_health",
    "level_casket/chest_keychest": "key_chest",
    "level_casket/chest_dungeonmap": "dungeon_map",
    "level_casket/chest_hoardchaser": "hoardchaser",
    "rare_casket/rarechest_abyssalarmor": "abyssal_armor",
    "rare_casket/rarechest_weapenhancement": "enhancement",
    "rare_casket/rarechest_inventoryslot": "inventory_slot",
    "rare_casket/rarechest_slotmaterial": "slot_material",
    "rare_casket/rarechest_wrathcore": "wrath_core",
    "ItemActor": "artifact",
}

DEEP_PREFIXES = (
    "Ch_Cat_Rm06", "Ch_Cat_Rm07", "Ch_Cat_Rm08", "Ch_Cat_Rm09", "Ch_Cat_Rm10",
    "SW_Rm08", "SW_Rm09", "SW_Rm10", "SW_Rm11", "SW_Rm12", "SW_Rm13", "SW_Rm14", "SW_Rm15",
    "IC_Rm05", "IC_Rm06", "IC_Rm07", "IC_Rm08", "IC_Rm09", "IC_Rm10",
    "OT_Ext_Rm05", "OT_Ext_Rm06", "OT_Ext_Rm07", "OT_Ext_Rm08", "OT_Ext_Rm09",
    "OT_Int_Rm04", "OT_Int_Rm05", "OT_Int_Rm06", "OT_Int_Rm07", "OT_Boss",
)


def classify_region(raw_region: str) -> str:
    if raw_region == "CI_Library":
        return "Crossroads (Library)"
    if raw_region == "CI_04":
        return "Crossroads (East)"
    if raw_region == "CI_06":
        return "Crossroads (Anvil's Gate)"
    prefix = raw_region.split("_", 1)[0]
    base = REGION_MAP.get(prefix, "Crossroads")
    if base in ("Twilight Cathedral", "The Hollows", "Iron Canopy", "Black Throne"):
        if raw_region.startswith(DEEP_PREFIXES):
            return f"{base} (Inner)"
    return base


def main() -> None:
    raw = json.loads(RAW.read_text(encoding="utf-8"))
    entries = []
    seen: set[str] = set()
    for idx, entry in enumerate(raw.get("checks", []), start=1):
        sub = entry.get("region") or "Unknown"
        cls = entry.get("class") or "Unknown"
        name = entry.get("name") or f"{cls.rsplit('/', 1)[-1]}_{idx}"
        oid = entry.get("oid")
        loc_name = f"{sub} - {name} ({oid})" if oid is not None else f"{sub} - {name}"
        if loc_name in seen:
            loc_name = f"{loc_name} #{idx}"
        seen.add(loc_name)
        entries.append({
            "offset": idx,
            "name": loc_name,
            "subregion": sub,
            "region": classify_region(sub),
            "kind": CLASS_KIND.get(cls, "chest_soul"),
            "rid": entry.get("rid"),
            "lid": entry.get("lid"),
            "oid": oid,
        })
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(entries, indent=2) + "\n", encoding="utf-8")
    print(f"Wrote {len(entries)} locations to {OUT}")


if __name__ == "__main__":
    main()
