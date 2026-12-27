# Darksiders 1: Archipelago Edition

> *War rides again — this time for the whole multiworld.*

Live-hook Archipelago randomizer for **Darksiders Warmastered Edition** (Steam x64 Vulkan `cs:4334`).

## Quick Start
1. Download `ds1-launcher.exe` and `darksiders1.apworld` from **Releases**, and put `darksiders1.apworld` in Archipelago's `custom_worlds/` folder.
2. Run `ds1-launcher.exe` *(fully self-contained — `dinput8.dll`, banner, icon, and chime are embedded)*, generate a player YAML in **CREATE PLAYER YAML**, and generate your seed in Archipelago.
3. Click **Install Proxy** (writes managed `dinput8.dll` + `.ds1_ap_proxy`; refuses to overwrite foreign DLLs).
4. Click **Launch Game**, load a save, wait for `Core: Online`, then **Connect AP**.

## Features
- **Core (`crates/ds1-core/`):** Rust `dinput8.dll` proxy with 10 prologue-verified main-thread hooks (`Player::update`), Vulgrim shop check/label overrides, ambush spawns, autosave, and DeathLink.
- **Launcher (`crates/ds1-launcher/`):** Live Tracker, chat bar (`!hint`, `!help`), YAML generator, and HUD overlay (`F8` toggle, `F9` debug, `F10` move mode — Arrows/`Shift`/`Enter`).
- **APWorld (`apworld/darksiders1/`):** 17 regions, 348 locations, 55 items — Destroyer / Chosen Hearts / Abyssal Armor goals, Vulgrim shop, killsanity, and adaptive traps.

## Build From Source
```powershell
cargo build --release -p ds1-core
cargo test --workspace
cargo build --release -p ds1-launcher
python tools\build_apworld.py
```
*(Build `ds1-core` before `ds1-launcher` — `ds1_core.dll` is embedded via `include_bytes!`.)*
