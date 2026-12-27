from __future__ import annotations

from .items import FILLER_ITEMS, GAME_NAME, ITEM_NAME_TO_ID, ITEM_TABLE, TRAP_OPTION_TO_ITEM
from .locations import LOCATION_NAME_TO_ID, LOCATION_TABLE
from .options import DS1Options
from .regions import ALL_REGIONS, REGION_EXITS
from .rules import edge_requirements, location_requirements, make_ap_rule

try:
    from BaseClasses import Item, ItemClassification, Location, Region
    from worlds.AutoWorld import WebWorld, World

    _CLASS_MAP = {
        "progression": ItemClassification.progression,
        "useful": ItemClassification.useful,
        "filler": ItemClassification.filler,
        "trap": ItemClassification.trap,
    }

    class DS1Item(Item):
        game = GAME_NAME

    class DS1Location(Location):
        game = GAME_NAME

    class DS1WebWorld(WebWorld):
        theme = "stone"

    class DS1World(World):
        """Play Darksiders Warmastered Edition in Archipelago with live runtime hooking."""

        game = GAME_NAME
        options_dataclass = DS1Options
        options: DS1Options
        web = DS1WebWorld()
        item_name_to_id = ITEM_NAME_TO_ID
        location_name_to_id = LOCATION_NAME_TO_ID

        def create_item(self, name: str) -> DS1Item:
            data = ITEM_TABLE[name]
            return DS1Item(name, _CLASS_MAP[data.classification], data.code, self.player)

        def _location_enabled(self, kind: str) -> bool:
            if kind == "event":
                return True
            if kind in ("chest_soul", "chest_health", "chest_wrath"):
                return self.options.shuffle_chests.value == 0
            if kind == "artifact":
                return bool(self.options.shuffle_artifacts.value)
            if kind in ("shard_health", "shard_wrath", "wrath_core"):
                return bool(self.options.shuffle_shards.value)
            if kind == "enhancement":
                return bool(self.options.shuffle_enhancements.value)
            if kind == "abyssal_armor":
                return bool(self.options.shuffle_abyssal_armor.value) or self.options.goal.value == 2
            if kind == "key_chest":
                return bool(self.options.shuffle_dungeon_keys.value)
            if kind == "shop":
                return bool(self.options.include_vulgrim_shop.value)
            if kind == "gear":
                return bool(self.options.randomize_gear.value)
            if kind == "weapon":
                return bool(self.options.randomize_weapons_and_abilities.value)
            if kind == "killsanity":
                return False
            return True

        def _active_killsanity_targets(self) -> list[int]:
            if not self.options.killsanity.value:
                return []
            raw_step = int(self.options.kills_per_check.value)
            step = max(10, min(100, round(raw_step / 10) * 10))
            total = max(step, min(500, int(self.options.killsanity_total.value)))
            return list(range(step, total + 1, step))

        def create_regions(self) -> None:
            regions: dict[str, Region] = {}
            for region_name in ALL_REGIONS:
                region = Region(region_name, self.player, self.multiworld)
                self.multiworld.regions.append(region)
                regions[region_name] = region

            for loc in LOCATION_TABLE.values():
                if not self._location_enabled(loc.kind):
                    continue
                location = DS1Location(self.player, loc.name, loc.code, regions[loc.region])
                regions[loc.region].locations.append(location)

            for target in self._active_killsanity_targets():
                loc_name = f"Killsanity - {target} Kills"
                if loc_name in LOCATION_TABLE:
                    loc = LOCATION_TABLE[loc_name]
                    regions["Crossroads"].locations.append(
                        DS1Location(self.player, loc.name, loc.code, regions["Crossroads"])
                    )

            for source, targets in REGION_EXITS.items():
                for target in targets:
                    reqs = edge_requirements(source, target)
                    if not self.options.shuffle_dungeon_keys.value:
                        reqs = {k: v for k, v in reqs.items() if not k.endswith(" Key")}
                    regions[source].connect(
                        regions[target],
                        f"{source} -> {target}",
                        make_ap_rule(reqs, self.player),
                    )

            victory = self.multiworld.get_location("Defeat the Destroyer", self.player)
            victory.place_locked_item(DS1Item("Victory", ItemClassification.progression, None, self.player))

        def create_items(self) -> None:
            pool: list[DS1Item] = []

            def add(name: str, count: int = 1) -> None:
                for _ in range(count):
                    pool.append(self.create_item(name))

            if self.options.starting_shadowflight.value:
                self.multiworld.push_precollected(self.create_item("Shadowflight"))
            elif self.options.randomize_gear.value:
                add("Shadowflight")

            if self.options.randomize_gear.value:
                for gear in ("Earthcaller", "Crossblade", "Abyssal Chain", "Voidwalker", "Tremor Gauntlet", "Mask of Shadows"):
                    add(gear)
            else:
                for gear in ("Earthcaller", "Crossblade", "Abyssal Chain", "Voidwalker", "Tremor Gauntlet", "Mask of Shadows"):
                    self.multiworld.push_precollected(self.create_item(gear))

            if self.options.randomize_weapons_and_abilities.value:
                for ability in ("Mercy", "Chaos Form", "Blade Geyser"):
                    add(ability)

            if self.options.include_vulgrim_shop.value:
                for shop_item in (
                    "Scythe",
                    "Harvester",
                    "Stoneskin",
                    "Immolation",
                    "Affliction",
                    "Chaos Form Duration",
                    "Crossblade Ricochet Lv1",
                    "Crossblade Ricochet Lv2",
                    "Crossblade Shredder",
                    "Mercy Upgrade",
                ):
                    add(shop_item)

            add("Demon Heart", 4)
            add("Armageddon Blade", 1)
            add("Armageddon Blade Shard", 7)

            if self.options.shuffle_abyssal_armor.value or self.options.goal.value == 2:
                add("Abyssal Armor Piece", 9)

            if self.options.shuffle_dungeon_keys.value:
                add("Beholder's Key", 10)

            if self.options.shuffle_enhancements.value:
                add("Weapon Enhancement (Bane)", 3)
                add("Weapon Enhancement (Desecration)", 3)
                add("Weapon Enhancement (Divination)", 2)
                if self.options.include_vulgrim_shop.value:
                    add("Weapon Enhancement (Transfixion)", 1)
                add("Weapon Enhancement (Death's Blessing)", 1)
                add("Weapon Enhancement (Fury's Madness)", 1)
                add("Weapon Enhancement (Strife's Prowess)", 1)
                add("Weapon Enhancement (War's Wrath)", 1)

            if self.options.shuffle_artifacts.value:
                add("Soldier Artifact", 20)
                add("Champion Artifact", 6)
                add("Overlord Artifact", 1)

            if self.options.shuffle_shards.value:
                add("Lifestone Shard", 14)
                add("Wrath Shard", 19)
                add("Wrath Core", 1)

            total_locations = len(self.multiworld.get_unfilled_locations(self.player))
            if len(pool) > total_locations:
                raise ValueError(
                    f"Darksiders Warmastered Edition generated {len(pool)} items for only "
                    f"{total_locations} locations; enable more check categories in your YAML."
                )
            enabled_traps = [
                item_name
                for opt_name, item_name in TRAP_OPTION_TO_ITEM
                if bool(getattr(self.options, opt_name).value)
            ]
            trap_chance = int(self.options.trap_chance.value)
            while len(pool) < total_locations:
                if enabled_traps and trap_chance > 0 and self.random.randint(1, 100) <= trap_chance:
                    pool.append(self.create_item(self.random.choice(enabled_traps)))
                else:
                    pool.append(self.create_item(self.random.choice(FILLER_ITEMS)))

            self.multiworld.itempool.extend(pool)

        def set_rules(self) -> None:
            for loc in self.multiworld.get_locations(self.player):
                reqs = location_requirements(loc.name)
                if reqs:
                    loc.access_rule = make_ap_rule(reqs, self.player)
            goal = self.options.goal.value
            if goal == 1:
                self.multiworld.completion_condition[self.player] = lambda state: state.has("Demon Heart", self.player, 4)
            elif goal == 2:
                self.multiworld.completion_condition[self.player] = lambda state: state.has("Abyssal Armor Piece", self.player, 9)
            else:
                self.multiworld.completion_condition[self.player] = lambda state: state.has("Victory", self.player)

        def fill_slot_data(self) -> dict[str, object]:
            return {
                "goal": self.options.goal.current_key,
                "starting_souls": int(self.options.starting_souls.value),
                "death_link": bool(self.options.death_link.value),
                "killsanity": bool(self.options.killsanity.value),
                "killsanity_targets": self._active_killsanity_targets(),
                "locations": {
                    loc.name: {
                        "id": loc.code,
                        "region": loc.region,
                        "rid": loc.rid,
                        "lid": loc.lid,
                        "oid": loc.oid,
                        "kind": loc.kind,
                    }
                    for loc in LOCATION_TABLE.values()
                    if loc.code is not None
                },
            }

except ImportError:
    DS1World = None
