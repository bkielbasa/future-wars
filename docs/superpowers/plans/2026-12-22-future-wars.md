# Future Wars Implementation Plan

**Goal:** A playable single-skirmish, flow-economy RTS (player vs AI) in Rust.

**Architecture:** A library crate holds a deterministic, headless simulation
(fixed 30 Hz step, own RNG); the binary holds input, rendering and HUD on
macroquad. The AI drives the same command API the player's input uses.

**Tech Stack:** Rust stable, macroquad 0.4 (no audio feature).

**Spec:** docs/superpowers/specs/2026-12-22-future-wars-design.md

## Global Constraints
- No art/sound files; everything drawn in code. Original names only.
- Simulation code must not touch the window (tests run headless).

## Review Focus
- Unit ordered to an unreachable/blocked point: must give up, not spin or hang.
- Building with zero metal/energy: slows proportionally, never goes negative.
- Order target dies mid-order (build site, attack target, wreck): order is dropped.
- Many units sent to one point: they settle instead of jostling forever.
- Factory queue edited while producing: no free units, no stuck progress.

## Tasks
1. `src/rng.rs`, `src/defs.rs` — RNG; `Kind`, `Def`, `Weapon` stat tables.
2. `src/map.rs` — mirrored noise map, metal deposits, occupancy, A* `find_path`,
   `can_place`. Test: deterministic per seed, starts connected.
3. `src/world.rs` — `World::step`, entities, orders (Move, AttackMove, Attack,
   Build, Assist, Reclaim), flow economy with stall ratio, projectiles, wrecks,
   fog + radar, win condition. Tests: build completes, stall slows, combat kills,
   factory produces, fog reveals.
4. `src/ai.rs` — economy build order, factory queues, defence, attack waves.
   Test: AI defeats a passive player.
5. `src/main.rs`, `src/render.rs`, `src/hud.rs` — camera, selection, orders,
   build placement, minimap, resource bar, code-drawn art, fog overlay.
   Verify: run with `FUTURE_WARS_SHOT=<png>` (AI-vs-AI demo frame) and inspect.
