# Future Wars — design

## Intent
An original 2D top-down real-time strategy game in the spirit of late-90s
flow-economy RTS games (large armies, streaming resources, simulated
projectiles). Original factions, names and look; not a copy of any existing game.
First playable version: one skirmish, player versus computer.

## Goals
- **Match:** player vs one AI on a randomly generated map (grass, rock, water,
  metal deposits). A side loses when its command unit dies.
- **Economy:** metal and energy as flows (income/drain per second, storage caps).
  Extractors on metal deposits; solar collectors and wind turbines for energy.
  Construction slows proportionally when resources run short. Wrecks remain and
  can be reclaimed for metal.
- **Building:** command unit and builder vehicles place structures; several
  builders can assist one project. Factories have a build queue and rally point.
- **Units:** scout, light tank, heavy tank, artillery, rocket vehicle, builder,
  command unit; structures: extractor, solar, wind, storage, factory, gun turret,
  radar.
- **Combat:** shells and rockets are simulated objects that fly and can miss;
  artillery outranges its own sight.
- **Vision:** fog of war (unexplored / explored / visible); radar shows unseen
  enemies as blips.
- **Controls:** drag-select, right-click move/attack, shift-queue, control
  groups, edge scroll, WASD/arrow pan, wheel zoom, minimap.
- **Look:** everything drawn in code, no art files: dark metallic units, team
  colours, tracers, explosions.
- **AI:** expands onto metal, builds energy, factories and an army, attacks in waves.

## Non-goals (first version)
Multiplayer, campaign, air/naval units, save/load, sound, 3D terrain height.

## Anti-goals
Reusing names, units, art or maps of an existing game.

## Approaches
1. **macroquad, hand-rolled simulation (picked).** Small dependency, already in
   the local cargo cache, immediate-mode drawing suits code-drawn art, fast builds.
2. **Bevy ECS.** Scales better to a very large project, but heavy compile times
   and far more ceremony for a single-skirmish game.
3. **ggez / raw wgpu.** No advantage over macroquad here; more setup.

## Constraints / builder's calls
- Rust stable, macroquad 0.4, Linux/X11 first.
- Simulation separated from rendering and input so it can run headless in tests
  (fixed timestep, deterministic RNG seeded per match).
- Grid map with A* pathfinding and local unit separation.
