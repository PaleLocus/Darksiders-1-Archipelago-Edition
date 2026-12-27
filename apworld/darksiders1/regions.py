from __future__ import annotations

ALL_REGIONS: tuple[str, ...] = (
    "Menu",
    "Crossroads",
    "Crossroads (Library)",
    "Crossroads (East)",
    "Crossroads (Anvil's Gate)",
    "Dry Road",
    "Twilight Cathedral",
    "Twilight Cathedral (Inner)",
    "The Hollows",
    "The Hollows (Inner)",
    "Ashlands",
    "Iron Canopy",
    "Iron Canopy (Inner)",
    "Black Throne",
    "Black Throne (Inner)",
    "Eden",
    "Final Boss",
)

REGION_EXITS: dict[str, tuple[str, ...]] = {
    "Menu": ("Crossroads",),
    "Crossroads": (
        "Crossroads (Library)",
        "Crossroads (East)",
        "Crossroads (Anvil's Gate)",
        "Dry Road",
        "Twilight Cathedral",
        "The Hollows",
        "Ashlands",
        "Iron Canopy",
        "Black Throne",
        "Eden",
        "Final Boss",
    ),
    "Twilight Cathedral": ("Twilight Cathedral (Inner)",),
    "The Hollows": ("The Hollows (Inner)",),
    "Iron Canopy": ("Iron Canopy (Inner)",),
    "Black Throne": ("Black Throne (Inner)",),
}
