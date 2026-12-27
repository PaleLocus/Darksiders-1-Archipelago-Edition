from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class DS1OptionSpec:
    key: str
    default: str | int | bool
    description: str


OPTION_SPECS: tuple[DS1OptionSpec, ...] = (
    DS1OptionSpec("goal", "destroyer", "Goal: destroyer, chosen_hearts, or abyssal_armor."),
    DS1OptionSpec("randomize_gear", True, "Randomize Earthcaller, Crossblade, Abyssal Chain, Voidwalker, Tremor Gauntlet, Shadowflight, and Mask of Shadows."),
    DS1OptionSpec("randomize_weapons_and_abilities", True, "Randomize Mercy, Chaos Form, and Blade Geyser."),
    DS1OptionSpec("shuffle_chests", "all", "Chest pool: all, progression_only, or none."),
    DS1OptionSpec("shuffle_artifacts", True, "Shuffle all 27 Soldier, Champion, and Overlord Artifacts."),
    DS1OptionSpec("shuffle_shards", True, "Shuffle Lifestone and Wrath Shard chests."),
    DS1OptionSpec("shuffle_enhancements", True, "Shuffle the 8 Weapon Enhancement chests."),
    DS1OptionSpec("shuffle_abyssal_armor", True, "Shuffle the 9 Abyssal Armor piece chests."),
    DS1OptionSpec("shuffle_dungeon_keys", True, "Shuffle the 10 Dungeon Key chests."),
    DS1OptionSpec("include_vulgrim_shop", False, "Include Vulgrim shop purchases as checks."),
    DS1OptionSpec("starting_shadowflight", False, "Start with Shadowflight unlocked."),
    DS1OptionSpec("starting_souls", 0, "Bonus starting souls (0-50000)."),
    DS1OptionSpec("death_link", False, "Enable Archipelago DeathLink."),
    DS1OptionSpec("killsanity", False, "Create a check every N kills up to killsanity_total."),
    DS1OptionSpec("kills_per_check", 20, "Kills required per Killsanity check (10-100, step 10)."),
    DS1OptionSpec("killsanity_total", 240, "Total kills for Killsanity checks (50-500)."),
    DS1OptionSpec("trap_chance", 0, "Percentage of filler items replaced with traps (0-100)."),
    DS1OptionSpec("trap_soul_drain", True, "Allow Soul Drain traps."),
    DS1OptionSpec("trap_wrath_drain", True, "Allow Wrath Drain traps."),
    DS1OptionSpec("trap_chaos_wipe", True, "Allow Chaos Wipe traps."),
    DS1OptionSpec("trap_damage", True, "Allow Damage traps."),
    DS1OptionSpec("trap_ambush", True, "Allow Ambush enemy spawn traps."),
)

try:
    from Options import Choice, DeathLink, PerGameCommonOptions, Range, Toggle

    class Goal(Choice):
        """Goal required to complete the game."""
        display_name = "Goal"
        option_destroyer = 0
        option_chosen_hearts = 1
        option_abyssal_armor = 2
        default = 0

    class RandomizeGear(Toggle):
        """Randomize Earthcaller, Crossblade, Abyssal Chain, Voidwalker, Tremor Gauntlet, Shadowflight, and Mask of Shadows."""
        display_name = "Randomize Gear"
        default = 1

    class RandomizeWeaponsAndAbilities(Toggle):
        """Randomize Mercy, Chaos Form, and Blade Geyser."""
        display_name = "Randomize Weapons & Abilities"
        default = 1

    class ShuffleChests(Choice):
        """Which regular soul/health/wrath chests are included as checks."""
        display_name = "Shuffle Chests"
        option_all = 0
        option_progression_only = 1
        option_none = 2
        default = 0

    class ShuffleArtifacts(Toggle):
        """Shuffle all 27 Soldier, Champion, and Overlord Artifacts."""
        display_name = "Shuffle Artifacts"
        default = 1

    class ShuffleShards(Toggle):
        """Shuffle Lifestone and Wrath Shard chests."""
        display_name = "Shuffle Shards"
        default = 1

    class ShuffleEnhancements(Toggle):
        """Shuffle the 8 Weapon Enhancement chests."""
        display_name = "Shuffle Enhancements"
        default = 1

    class ShuffleAbyssalArmor(Toggle):
        """Shuffle the 9 Abyssal Armor piece chests."""
        display_name = "Shuffle Abyssal Armor"
        default = 1

    class ShuffleDungeonKeys(Toggle):
        """Shuffle the 10 Dungeon Key chests."""
        display_name = "Shuffle Dungeon Keys"
        default = 1

    class IncludeVulgrimShop(Toggle):
        """Include Vulgrim shop purchases as checks."""
        display_name = "Include Vulgrim Shop"
        default = 0

    class StartingShadowflight(Toggle):
        """Start with Shadowflight unlocked."""
        display_name = "Starting Shadowflight"
        default = 0

    class StartingSouls(Range):
        """Bonus starting souls granted on connection."""
        display_name = "Starting Souls"
        range_start = 0
        range_end = 50_000
        default = 0

    class Killsanity(Toggle):
        """Add AP checks every N enemy kills tracked by PlayerStatTracker."""
        display_name = "Killsanity"
        default = 0

    class KillsPerCheck(Range):
        """Kills required for each Killsanity check."""
        display_name = "Kills Per Check"
        range_start = 10
        range_end = 100
        default = 20

    class KillsanityTotal(Range):
        """Maximum kill count target for Killsanity checks."""
        display_name = "Killsanity Total"
        range_start = 50
        range_end = 500
        default = 240

    class TrapChance(Range):
        """Percentage of filler items replaced with enabled traps."""
        display_name = "Trap Chance (%)"
        range_start = 0
        range_end = 100
        default = 0

    class TrapSoulDrain(Toggle):
        """Allow Soul Drain traps."""
        display_name = "Soul Drain Trap"
        default = 1

    class TrapWrathDrain(Toggle):
        """Allow Wrath Drain traps."""
        display_name = "Wrath Drain Trap"
        default = 1

    class TrapChaosWipe(Toggle):
        """Allow Chaos Wipe traps."""
        display_name = "Chaos Wipe Trap"
        default = 1

    class TrapDamage(Toggle):
        """Allow Damage traps."""
        display_name = "Damage Trap"
        default = 1

    class TrapAmbush(Toggle):
        """Allow Ambush enemy spawn traps."""
        display_name = "Ambush Trap"
        default = 1

    @dataclass
    class DS1Options(PerGameCommonOptions):
        goal: Goal
        randomize_gear: RandomizeGear
        randomize_weapons_and_abilities: RandomizeWeaponsAndAbilities
        shuffle_chests: ShuffleChests
        shuffle_artifacts: ShuffleArtifacts
        shuffle_shards: ShuffleShards
        shuffle_enhancements: ShuffleEnhancements
        shuffle_abyssal_armor: ShuffleAbyssalArmor
        shuffle_dungeon_keys: ShuffleDungeonKeys
        include_vulgrim_shop: IncludeVulgrimShop
        starting_shadowflight: StartingShadowflight
        starting_souls: StartingSouls
        death_link: DeathLink
        killsanity: Killsanity
        kills_per_check: KillsPerCheck
        killsanity_total: KillsanityTotal
        trap_chance: TrapChance
        trap_soul_drain: TrapSoulDrain
        trap_wrath_drain: TrapWrathDrain
        trap_chaos_wipe: TrapChaosWipe
        trap_damage: TrapDamage
        trap_ambush: TrapAmbush

except ImportError:
    DS1Options = None
