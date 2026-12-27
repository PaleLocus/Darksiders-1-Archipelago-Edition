from __future__ import annotations

from collections.abc import Callable


def has_all(inv: dict[str, int], reqs: dict[str, int]) -> bool:
    return all(inv.get(item, 0) >= count for item, count in reqs.items())


def edge_requirements(source: str, target: str) -> dict[str, int]:
    if source == "Menu" and target == "Crossroads":
        return {}
    if source == "Crossroads":
        if target == "Crossroads (Library)":
            return {"Earthcaller": 1}
        if target == "Crossroads (East)":
            return {"Earthcaller": 1, "Shadowflight": 1}
        if target == "Crossroads (Anvil's Gate)":
            return {"Earthcaller": 1, "Shadowflight": 1, "Crossblade": 1}
        if target == "Dry Road":
            return {"Earthcaller": 1, "Shadowflight": 1, "Crossblade": 1}
        if target == "Twilight Cathedral":
            return {"Earthcaller": 1, "Shadowflight": 1}
        if target == "The Hollows":
            return {"Earthcaller": 1, "Shadowflight": 1, "Crossblade": 1}
        if target == "Ashlands":
            return {"Earthcaller": 1, "Shadowflight": 1, "Crossblade": 1, "Tremor Gauntlet": 1}
        if target == "Iron Canopy":
            return {"Earthcaller": 1, "Shadowflight": 1, "Crossblade": 1, "Tremor Gauntlet": 1}
        if target == "Black Throne":
            return {"Demon Heart": 4, "Shadowflight": 1, "Crossblade": 1}
        if target == "Eden":
            return {"Demon Heart": 4, "Mask of Shadows": 1}
        if target == "Final Boss":
            return {"Armageddon Blade": 1, "Armageddon Blade Shard": 7}
    if source == "Twilight Cathedral" and target == "Twilight Cathedral (Inner)":
        return {"Crossblade": 1, "Beholder's Key": 2}
    if source == "The Hollows" and target == "The Hollows (Inner)":
        return {"Tremor Gauntlet": 1, "Beholder's Key": 5}
    if source == "Iron Canopy" and target == "Iron Canopy (Inner)":
        return {"Abyssal Chain": 1, "Beholder's Key": 3}
    if source == "Black Throne" and target == "Black Throne (Inner)":
        return {"Voidwalker": 1, "Beholder's Key": 9}
    return {}


LOCATION_REQUIREMENTS: dict[str, dict[str, int]] = {
    "Crossroads - Shadowflight Reward": {"Earthcaller": 1},
    "CI_02 - C2_Chest_AbyssalArmor (754975128)": {"Earthcaller": 1, "Shadowflight": 1},
    "CI_02 - C2_Chest_Rare_AbyssalArmor_01 (167)": {"Earthcaller": 1, "Shadowflight": 1, "Crossblade": 1},
    "AL_02 - RareChest_AbyssalArmor (788531046)": {"Shadowflight": 1, "Abyssal Chain": 1},
    "Crossroads - Armageddon Blade Shard 1": {"Mask of Shadows": 1},
    "Crossroads - Armageddon Blade Shard 2": {"Earthcaller": 1, "Shadowflight": 1, "Mask of Shadows": 1},
    "Dry Road - Armageddon Blade Shard 3": {"Earthcaller": 1, "Shadowflight": 1, "Mask of Shadows": 1},
    "Ashlands - Armageddon Blade Shard 4": {"Mask of Shadows": 1, "Abyssal Chain": 1, "Crossblade": 1},
    "The Hollows - Armageddon Blade Shard 5": {"Mask of Shadows": 1, "Abyssal Chain": 1},
    "Iron Canopy - Armageddon Blade Shard 6": {"Mask of Shadows": 1, "Abyssal Chain": 1},
    "Crossroads - Reforged Armageddon Blade": {"Earthcaller": 1, "Shadowflight": 1, "Crossblade": 1, "Armageddon Blade Shard": 7},
}


def location_requirements(name: str) -> dict[str, int]:
    return LOCATION_REQUIREMENTS.get(name, {})


def make_ap_rule(reqs: dict[str, int], player: int) -> Callable[[object], bool]:
    if not reqs:
        return lambda state: True

    def rule(state: object) -> bool:
        return all(state.has(item, player, count) for item, count in reqs.items())

    return rule
