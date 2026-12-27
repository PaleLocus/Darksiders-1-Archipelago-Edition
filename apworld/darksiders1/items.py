from __future__ import annotations

from dataclasses import dataclass

GAME_NAME = "Darksiders Warmastered Edition"
BASE_ID = 462_780_000


@dataclass(frozen=True)
class DS1ItemData:
    code: int | None
    name: str
    item_class: str
    classification: str


ITEM_TABLE: dict[str, DS1ItemData] = {
    "Earthcaller": DS1ItemData(BASE_ID + 1, "Earthcaller", "gear_horn/playergearhorn", "progression"),
    "Shadowflight": DS1ItemData(BASE_ID + 2, "Shadowflight", "gear_tempestcloak/playergeartempestcloak", "progression"),
    "Crossblade": DS1ItemData(BASE_ID + 3, "Crossblade", "gear_crossblade/playergearcrossblade", "progression"),
    "Abyssal Chain": DS1ItemData(BASE_ID + 4, "Abyssal Chain", "gear_ghosthook/playergearghosthook", "progression"),
    "Voidwalker": DS1ItemData(BASE_ID + 5, "Voidwalker", "gear_voidwalker/playergearvoidwalker", "progression"),
    "Tremor Gauntlet": DS1ItemData(BASE_ID + 6, "Tremor Gauntlet", "gauntlets/weapon_gauntlets", "progression"),
    "Mask of Shadows": DS1ItemData(BASE_ID + 7, "Mask of Shadows", "gear_eyeoflilith/playergeareyeoflilith", "progression"),
    "Armageddon Blade": DS1ItemData(BASE_ID + 8, "Armageddon Blade", "items/item_armageddonsword", "progression"),
    "Armageddon Blade Shard": DS1ItemData(BASE_ID + 9, "Armageddon Blade Shard", "items/Item_SwordPiece", "progression"),
    "Demon Heart": DS1ItemData(BASE_ID + 10, "Demon Heart", "items/Item_DemonHeart", "progression"),
    "Mercy": DS1ItemData(BASE_ID + 11, "Mercy", "weapon_strifesgun/strifes_gun", "useful"),
    "Chaos Form": DS1ItemData(BASE_ID + 12, "Chaos Form", "item_havocform/item_havocform", "useful"),
    "Blade Geyser": DS1ItemData(BASE_ID + 13, "Blade Geyser", "wrath_bladegeyser/wrath_bladegeyser", "useful"),
    "Scythe": DS1ItemData(BASE_ID + 16, "Scythe", "hellraiser/hellraiser", "useful"),
    "Harvester": DS1ItemData(BASE_ID + 17, "Harvester", "harvester/harvester", "useful"),
    "Stoneskin": DS1ItemData(BASE_ID + 18, "Stoneskin", "wrath_stoneskin/wrath_stoneskin", "useful"),
    "Immolation": DS1ItemData(BASE_ID + 19, "Immolation", "wrath_immolation/wrath_immolation", "useful"),
    "Affliction": DS1ItemData(BASE_ID + 28, "Affliction", "wrath_affliction/wrath_affliction", "useful"),
    "Abyssal Armor Piece": DS1ItemData(BASE_ID + 14, "Abyssal Armor Piece", "armor/item_armorpiece", "progression"),
    "Inventory Slot": DS1ItemData(BASE_ID + 15, "Inventory Slot", "items/item_consumableslot", "useful"),
    "Lifestone Shard": DS1ItemData(BASE_ID + 20, "Lifestone Shard", "items/item_healthshard", "useful"),
    "Wrath Shard": DS1ItemData(BASE_ID + 21, "Wrath Shard", "items/item_wrathshard", "useful"),
    "Wrath Core": DS1ItemData(BASE_ID + 22, "Wrath Core", "items/item_wrathstone", "useful"),
    "Ruin Shard": DS1ItemData(BASE_ID + 23, "Ruin Shard", "items/item_ruinshard", "useful"),
    "Chronomancer Ability": DS1ItemData(BASE_ID + 24, "Chronomancer Ability", "items/item_teleportability", "useful"),
    "Weapon Enhancement (Bane)": DS1ItemData(BASE_ID + 25, "Weapon Enhancement (Bane)", "weapon_enhancements/common_bane", "useful"),
    "Weapon Enhancement (Desecration)": DS1ItemData(BASE_ID + 26, "Weapon Enhancement (Desecration)", "weapon_enhancements/common_desecration", "useful"),
    "Weapon Enhancement (Divination)": DS1ItemData(BASE_ID + 27, "Weapon Enhancement (Divination)", "weapon_enhancements/common_divination", "useful"),
    "Weapon Enhancement (Transfixion)": DS1ItemData(BASE_ID + 29, "Weapon Enhancement (Transfixion)", "weapon_enhancements/common_transfixion", "useful"),
    "Weapon Enhancement (Death's Blessing)": DS1ItemData(BASE_ID + 38, "Weapon Enhancement (Death's Blessing)", "weapon_enhancements/legendary_deathsblessing", "useful"),
    "Weapon Enhancement (Fury's Madness)": DS1ItemData(BASE_ID + 39, "Weapon Enhancement (Fury's Madness)", "weapon_enhancements/legendary_furysmadness", "useful"),
    "Weapon Enhancement (Strife's Prowess)": DS1ItemData(BASE_ID + 41, "Weapon Enhancement (Strife's Prowess)", "weapon_enhancements/legendary_strifesprowess", "useful"),
    "Weapon Enhancement (War's Wrath)": DS1ItemData(BASE_ID + 42, "Weapon Enhancement (War's Wrath)", "weapon_enhancements/legendary_warswrath", "useful"),
    "Chaos Form Duration": DS1ItemData(BASE_ID + 33, "Chaos Form Duration", "items/item_havokformduration", "useful"),
    "Crossblade Ricochet Lv1": DS1ItemData(BASE_ID + 34, "Crossblade Ricochet Lv1", "items/item_crossbladericochetlv1", "useful"),
    "Crossblade Ricochet Lv2": DS1ItemData(BASE_ID + 35, "Crossblade Ricochet Lv2", "items/item_crossbladericochetlv2", "useful"),
    "Crossblade Shredder": DS1ItemData(BASE_ID + 36, "Crossblade Shredder", "items/item_crossbladeshredder", "useful"),
    "Mercy Upgrade": DS1ItemData(BASE_ID + 37, "Mercy Upgrade", "items/item_mercygundamage", "useful"),
    "Soldier Artifact": DS1ItemData(BASE_ID + 30, "Soldier Artifact", "items/artifact_pawn", "useful"),
    "Champion Artifact": DS1ItemData(BASE_ID + 31, "Champion Artifact", "items/artifact_general", "useful"),
    "Overlord Artifact": DS1ItemData(BASE_ID + 32, "Overlord Artifact", "items/artifact_master", "useful"),
    "Beholder's Key": DS1ItemData(BASE_ID + 40, "Beholder's Key", "items/item_dungeonkey", "progression"),
    "Dungeon Map": DS1ItemData(BASE_ID + 50, "Dungeon Map", "map/dungeon", "filler"),
    "Hoardchaser": DS1ItemData(BASE_ID + 51, "Hoardchaser", "map/hoardchaser", "useful"),
    "Soul Cache (Small)": DS1ItemData(BASE_ID + 60, "Soul Cache (Small)", "souls/250", "filler"),
    "Soul Cache (Medium)": DS1ItemData(BASE_ID + 61, "Soul Cache (Medium)", "souls/500", "filler"),
    "Soul Cache (Large)": DS1ItemData(BASE_ID + 62, "Soul Cache (Large)", "souls/1000", "filler"),
    "Health Refill": DS1ItemData(BASE_ID + 63, "Health Refill", "consumables/consume_minorrevitalize", "filler"),
    "Wrath Refill": DS1ItemData(BASE_ID + 64, "Wrath Refill", "consumables/wrath_refill", "filler"),
    "Soul Drain Trap": DS1ItemData(BASE_ID + 80, "Soul Drain Trap", "trap/soul_drain", "trap"),
    "Wrath Drain Trap": DS1ItemData(BASE_ID + 81, "Wrath Drain Trap", "trap/wrath_drain", "trap"),
    "Chaos Wipe Trap": DS1ItemData(BASE_ID + 82, "Chaos Wipe Trap", "trap/chaos_wipe", "trap"),
    "Damage Trap": DS1ItemData(BASE_ID + 83, "Damage Trap", "trap/damage", "trap"),
    "Ambush Trap": DS1ItemData(BASE_ID + 86, "Ambush Trap", "trap/ambush", "trap"),
    "Victory": DS1ItemData(None, "Victory", "event/victory", "progression"),
}

ITEM_NAME_TO_ID: dict[str, int] = {
    name: data.code for name, data in ITEM_TABLE.items() if data.code is not None
}

FILLER_ITEMS: tuple[str, ...] = (
    "Soul Cache (Small)",
    "Soul Cache (Medium)",
    "Soul Cache (Large)",
    "Health Refill",
    "Wrath Refill",
)

TRAP_OPTION_TO_ITEM: tuple[tuple[str, str], ...] = (
    ("trap_soul_drain", "Soul Drain Trap"),
    ("trap_wrath_drain", "Wrath Drain Trap"),
    ("trap_chaos_wipe", "Chaos Wipe Trap"),
    ("trap_damage", "Damage Trap"),
    ("trap_ambush", "Ambush Trap"),
)
