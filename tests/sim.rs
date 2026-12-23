use future_wars::ai::{find_site, find_water_site, Ai, Difficulty};
use future_wars::defs::{Domain, Kind, Teams, LANCE_CHARGE_SECS, LANCE_DELAY, TRANSPORT_CAPACITY};
use future_wars::map::{Map, MapKind, Terrain};
use macroquad::math::vec2;
use future_wars::world::{Order, Sfx, World, DT};

fn run(w: &mut World, seconds: f32) {
    for _ in 0..(seconds / DT) as u32 {
        w.step();
    }
}

fn solar_order(w: &World) -> Order {
    let base = w.map.center(w.map.starts[0]);
    let (tx, ty) = find_site(&w.map, Kind::Solar, base, &[]).unwrap();
    Order::Build { kind: Kind::Solar, tx, ty, id: None }
}

fn has_complete(w: &World, team: usize, kind: Kind) -> bool {
    w.entities.iter().any(|e| e.team == team && e.kind == kind && e.complete)
}

#[test]
fn map_is_deterministic_and_connected() {
    for seed in 0..12 {
        let a = Map::generate(seed);
        let b = Map::generate(seed);
        assert_eq!(a.terrain, b.terrain);
        assert_eq!(a.metal, b.metal);
        assert!(a.metal.len() >= 12, "seed {seed}: only {} deposits", a.metal.len());
        assert!(a.find_path(a.center(a.starts[0]), a.center(a.starts[1])).is_some());
    }
}

#[test]
fn commander_builds_a_solar_array() {
    let mut w = World::new(1);
    let com = w.commander(0).unwrap().id;
    w.command(&[com], solar_order(&w), false);
    run(&mut w, 25.0);
    assert!(has_complete(&w, 0, Kind::Solar));
    assert!(w.teams[0].income_e > 40.0);
    assert!(w.commander(0).unwrap().orders.is_empty());
}

#[test]
fn construction_stalls_without_metal_and_never_goes_negative() {
    let mut w = World::new(1);
    let com = w.commander(0).unwrap().id;
    w.teams[0].metal = 0.0;
    w.command(&[com], solar_order(&w), false);
    for _ in 0..(22.0 / DT) as u32 {
        w.step();
        assert!(w.teams[0].metal >= 0.0 && w.teams[0].energy >= 0.0);
    }
    // 60 metal at 1.5/s income needs ~40 s; unstalled it takes ~12 s.
    assert!(!has_complete(&w, 0, Kind::Solar));
    run(&mut w, 40.0);
    assert!(has_complete(&w, 0, Kind::Solar));
}

#[test]
fn tank_destroys_scout_and_leaves_a_wreck() {
    let mut w = World::new(1);
    let base = w.map.center(w.map.starts[0]);
    w.spawn(Kind::LightTank, 0, base + macroquad::math::vec2(60.0, 0.0));
    let scout = w.spawn(Kind::Scout, 1, base + macroquad::math::vec2(160.0, 0.0));
    run(&mut w, 20.0);
    assert!(w.entity(scout).is_none());
    assert_eq!(w.wrecks.len(), 1);
}

#[test]
fn combat_and_construction_report_sounds() {
    let mut w = World::new(1);
    let base = w.map.center(w.map.starts[0]);
    w.spawn(Kind::LightTank, 0, base + macroquad::math::vec2(60.0, 0.0));
    w.spawn(Kind::Scout, 1, base + macroquad::math::vec2(160.0, 0.0));
    let com = w.commander(0).unwrap().id;
    w.command(&[com], solar_order(&w), false);
    let mut heard = vec![];
    for _ in 0..(25.0 / DT) as u32 {
        w.step();
        assert!(w.sounds.len() <= 64);
        heard.extend(w.sounds.iter().map(|s| (s.sfx, s.team)));
    }
    for expected in [(Sfx::ShotLight, 0), (Sfx::Hit, 0), (Sfx::Explosion, 1), (Sfx::BuildDone, 0)] {
        assert!(heard.contains(&expected), "missing {expected:?}");
    }
    // Sounds belong to one step only.
    w.step();
    assert!(w.sounds.iter().all(|s| s.sfx != Sfx::BuildDone));
}

#[test]
fn factory_produces_and_dequeue_gives_nothing_free() {
    let mut w = World::new(1);
    let base = w.map.center(w.map.starts[0]);
    let (tx, ty) = find_site(&w.map, Kind::Factory, base, &[]).unwrap();
    let f = w.place_structure(Kind::Factory, 0, tx, ty, true).unwrap();
    w.enqueue(f, Kind::LightTank);
    run(&mut w, 5.0);
    w.dequeue(f, Kind::LightTank);
    assert_eq!(w.entity(f).unwrap().prod, 0.0);
    run(&mut w, 20.0);
    assert!(!has_complete(&w, 0, Kind::LightTank));
    w.enqueue(f, Kind::LightTank);
    run(&mut w, 30.0);
    assert!(has_complete(&w, 0, Kind::LightTank));
}

#[test]
fn fog_reveals_around_units_only() {
    let w = World::new(1);
    let (sx, sy) = w.map.starts[0];
    assert_eq!(w.teams[0].fog[(sy * w.map.w + sx) as usize], 2);
    let (ex, ey) = w.map.starts[1];
    assert_eq!(w.teams[0].fog[(ey * w.map.w + ex) as usize], 0);
    assert!(!w.commander(1).unwrap().seen[0]);
}

#[test]
fn unreachable_and_dead_targets_drop_the_order() {
    let mut w = World::new(1);
    let com = w.commander(0).unwrap().id;
    // Far outside the map, a dead attack target and a missing wreck.
    w.command(&[com], Order::Attack(9999), false);
    w.command(&[com], Order::Reclaim(9999), true);
    w.command(&[com], Order::Assist(9999), true);
    run(&mut w, 1.0);
    assert!(w.commander(0).unwrap().orders.is_empty());
}

#[test]
fn crowd_sent_to_one_point_settles() {
    let mut w = World::new(1);
    let base = w.map.center(w.map.starts[0]);
    let ids: Vec<u32> = (0..12)
        .map(|i| w.spawn(Kind::LightTank, 0, base + macroquad::math::vec2(40.0 + 14.0 * i as f32, 60.0)))
        .collect();
    w.command(&ids, Order::Move(base + macroquad::math::vec2(0.0, -150.0)), false);
    run(&mut w, 30.0);
    for id in ids {
        assert!(w.entity(id).unwrap().orders.is_empty());
    }
}

#[test]
fn ai_defeats_a_passive_player() {
    let mut w = World::new(3);
    let mut ai = Ai::new(1, 3);
    for _ in 0..(40.0 * 60.0 / DT) as u32 {
        ai.update(&mut w);
        w.step();
        if w.winner.is_some() {
            break;
        }
    }
    let army = w.entities.iter().filter(|e| e.team == 1).count();
    assert_eq!(w.winner, Some(1), "after {:.1} min, AI owns {army} things", w.tick as f32 * DT / 60.0);
}

#[test]
fn advanced_things_need_the_research_dome() {
    let mut w = World::new(1);
    let base = w.map.center(w.map.starts[0]);
    let com = w.commander(0).unwrap().id;
    let (fx, fy) = find_site(&w.map, Kind::Factory, base, &[]).unwrap();
    let factory = w.place_structure(Kind::Factory, 0, fx, fy, true).unwrap();
    let taken = [(fx, fy, 3)];
    let (ax, ay) = find_site(&w.map, Kind::Airfield, base, &taken).unwrap();
    let airfield = Order::Build { kind: Kind::Airfield, tx: ax, ty: ay, id: None };

    w.command(&[com], airfield, false);
    w.enqueue(factory, Kind::Mech);
    assert!(w.commander(0).unwrap().orders.is_empty());
    assert!(w.entity(factory).unwrap().queue.is_empty());

    // The commander builds the dome himself; finishing it unlocks everything.
    let (lx, ly) = find_site(&w.map, Kind::Lab, base, &[(fx, fy, 3), (ax, ay, 3)]).unwrap();
    w.teams[0].cap_m = 5000.0;
    w.command(&[com], Order::Build { kind: Kind::Lab, tx: lx, ty: ly, id: None }, false);
    for _ in 0..(200.0 / DT) as u32 {
        w.teams[0].metal = 500.0;
        w.teams[0].energy = 1000.0;
        w.step();
    }
    assert!(w.teams[0].upgraded);
    assert!(!w.teams[1].upgraded);
    w.command(&[com], airfield, false);
    w.enqueue(factory, Kind::Mech);
    assert_eq!(w.commander(0).unwrap().orders.len(), 1);
    assert_eq!(w.entity(factory).unwrap().queue.len(), 1);
    // Tanks cannot be ordered from a shipyard's list, nor ships from a foundry.
    w.enqueue(factory, Kind::Gunboat);
    assert_eq!(w.entity(factory).unwrap().queue.len(), 1);
}

#[test]
fn aircraft_fly_straight_over_everything() {
    let mut w = World::new(3);
    let (a, b) = (w.map.center(w.map.starts[0]), w.map.center(w.map.starts[1]));
    let target = a + (b - a) * 0.6;
    let plane = w.spawn(Kind::Fighter, 0, a);
    w.command(&[plane], Order::Move(target), false);
    let seconds = a.distance(target) / Kind::Fighter.def().speed + 3.0;
    run(&mut w, seconds);
    let e = w.entity(plane).unwrap();
    assert!(e.orders.is_empty());
    assert!(e.pos.distance(target) < 10.0);
}

#[test]
fn ships_are_built_on_the_shore_and_stay_on_water() {
    let seed = (0..20u64).find(|s| {
        let m = Map::generate(*s);
        find_water_site(&m, m.center(m.starts[0]), &[]).is_some()
    });
    let mut w = World::new(seed.expect("some map has shoreline water"));
    let base = w.map.center(w.map.starts[0]);
    let (tx, ty) = find_water_site(&w.map, base, &[]).unwrap();
    assert!(w.map.can_place(Kind::Shipyard, tx, ty));
    assert!(!w.map.can_place(Kind::Shipyard, w.map.starts[0].0, w.map.starts[0].1));
    assert!(!w.map.can_place(Kind::Factory, tx, ty));

    let yard = w.place_structure(Kind::Shipyard, 0, tx, ty, true).unwrap();
    w.place_structure(Kind::Lab, 0, w.map.starts[0].0 + 3, w.map.starts[0].1 - 6, true);
    assert!(w.teams[0].upgraded);
    w.enqueue(yard, Kind::Gunboat);
    w.set_rally(yard, base);
    for _ in 0..(90.0 / DT) as u32 {
        w.teams[0].metal = 500.0;
        w.teams[0].energy = 1000.0;
        w.step();
    }
    let boat = w.entities.iter().find(|e| e.kind == Kind::Gunboat).expect("gunboat launched");
    assert_eq!(boat.kind.def().domain, Domain::Water);
    let t = w.map.tile_of(boat.pos);
    assert_eq!(w.map.terrain_at(t.0, t.1), Terrain::Water);
    assert!(boat.orders.is_empty(), "a ship ordered ashore gives up instead of trying forever");
}

#[test]
fn lasers_hit_instantly_and_shells_cannot_reach_aircraft() {
    let mut w = World::new(1);
    let base = w.map.center(w.map.starts[0]);
    // Artillery under a hovering enemy fighter that is out of its own laser range.
    w.spawn(Kind::Artillery, 0, base + vec2(0.0, -40.0));
    let plane = w.spawn(Kind::Fighter, 1, base + vec2(260.0, -40.0));
    run(&mut w, 12.0);
    assert_eq!(w.entity(plane).unwrap().hp, Kind::Fighter.def().hp);

    // A laser mech kills a scout without ever launching a projectile.
    let mut w = World::new(1);
    // (Far enough from the commander that only the mech is shooting.)
    w.spawn(Kind::Mech, 0, base + vec2(215.0, 0.0));
    let scout = w.spawn(Kind::Scout, 1, base + vec2(245.0, 0.0));
    let mut beams = 0;
    for _ in 0..(8.0 / DT) as u32 {
        w.step();
        beams += w.beams.len();
        assert!(w.projectiles.iter().all(|p| p.team != 0));
    }
    assert!(beams > 0);
    assert!(w.entity(scout).is_none());
}

#[test]
fn water_maps_are_fair_connected_and_navigable() {
    for kind in [MapKind::Channel, MapKind::InlandSea] {
        for seed in [1u64, 2, 3] {
            let m = Map::generate_kind(seed, kind);
            assert_eq!(m.terrain, Map::generate_kind(seed, kind).terrain);
            let (a, b) = (m.center(m.starts[0]), m.center(m.starts[1]));
            assert!(m.find_path(a, b).is_some(), "{kind:?} {seed}: armies can still march");
            // Point symmetry: neither side gets the better ground.
            for y in 0..m.h {
                for x in 0..m.w {
                    assert_eq!(m.terrain_at(x, y), m.terrain_at(m.w - 1 - x, m.h - 1 - y));
                }
            }
            let water = m.terrain.iter().filter(|t| **t == Terrain::Water).count() as f32 / m.terrain.len() as f32;
            assert!(water > 0.08, "{kind:?} {seed}: only {water} water");
            // A shipyard fits near each base, and a ship can sail from one to the other.
            let ya = find_water_site(&m, a, &[]).expect("shore near base 0");
            let yb = find_water_site(&m, b, &[]).expect("shore near base 1");
            assert!(m.center(ya).distance(a) < 800.0, "{kind:?} {seed}: water is {} away", m.center(ya).distance(a));
            assert!(m.find_path_for(Domain::Water, m.center(ya), m.center(yb)).is_some(), "{kind:?} {seed}: one sea");
        }
    }
}

#[test]
fn patrol_goes_back_and_forth_until_stopped() {
    let mut w = World::new(1);
    let a = w.map.center(w.map.starts[0]);
    let b = a + vec2(200.0, 0.0);
    let tank = w.spawn(Kind::Scout, 0, a);
    w.command(&[tank], Order::Patrol { from: a, to: b }, false);
    let (mut near_b, mut back_at_a) = (false, false);
    for _ in 0..(20.0 / DT) as u32 {
        w.step();
        let p = w.entity(tank).unwrap().pos;
        near_b |= p.distance(b) < 30.0;
        back_at_a |= near_b && p.distance(a) < 30.0;
    }
    assert!(near_b && back_at_a);
    assert!(matches!(w.entity(tank).unwrap().orders.front(), Some(Order::Patrol { .. })));
    w.stop(&[tank]);
    assert!(w.entity(tank).unwrap().orders.is_empty());
}

#[test]
fn guard_follows_its_ward_and_ends_when_it_dies() {
    let mut w = World::new(1);
    let a = w.map.center(w.map.starts[0]);
    let ward = w.spawn(Kind::Builder, 0, a + vec2(40.0, 0.0));
    let guard = w.spawn(Kind::LightTank, 0, a + vec2(-40.0, 0.0));
    w.command(&[guard], Order::Guard(guard), false);
    assert!(w.entity(guard).unwrap().orders.is_empty(), "nothing guards itself");
    w.command(&[guard], Order::Guard(ward), false);
    let dest = a + vec2(40.0, -230.0);
    w.command(&[ward], Order::Move(dest), false);
    run(&mut w, 12.0);
    let (g, x) = (w.entity(guard).unwrap(), w.entity(ward).unwrap());
    assert!(x.pos.distance(dest) < 20.0);
    assert!(g.pos.distance(x.pos) < 110.0, "guard is {} away", g.pos.distance(x.pos));
    assert_eq!(g.orders.front(), Some(&Order::Guard(ward)));
    w.entity_mut(ward).unwrap().hp = 0.0;
    run(&mut w, 0.2);
    assert!(w.entity(guard).unwrap().orders.is_empty());
}

#[test]
fn orbital_lance_charges_then_strikes_after_a_warning() {
    let mut w = World::new(1);
    let base = w.map.center(w.map.starts[0]);
    let foe_base = w.map.center(w.map.starts[1]);
    let (lx, ly) = find_site(&w.map, Kind::Lance, base, &[]).unwrap();
    let lance = w.place_structure(Kind::Lance, 0, lx, ly, true).unwrap();
    let (tx, ty) = find_site(&w.map, Kind::Turret, foe_base + vec2(-150.0, 150.0), &[]).unwrap();
    let turret = w.place_structure(Kind::Turret, 1, tx, ty, true).unwrap();
    let target = w.entity(turret).unwrap().pos;

    assert!(!w.fire_lance(lance, target), "not charged yet");
    // Without energy it does not charge at all.
    w.teams[0].energy = 0.0;
    run(&mut w, 1.0);
    let trickle = w.entity(lance).unwrap().charge;
    for _ in 0..((LANCE_CHARGE_SECS + 2.0) / DT) as u32 {
        w.teams[0].energy = 1000.0;
        w.step();
    }
    assert!(trickle < 0.02 && w.entity(lance).unwrap().charge >= 1.0);

    assert!(w.fire_lance(lance, target));
    assert_eq!(w.entity(lance).unwrap().charge, 0.0);
    assert!(!w.fire_lance(lance, target), "one shot per charge");
    run(&mut w, LANCE_DELAY - 0.5);
    assert_eq!(w.strikes.len(), 1);
    assert_eq!(w.entity(turret).unwrap().hp, Kind::Turret.def().hp, "the warning comes first");
    let mut alerted = false;
    for _ in 0..30 {
        w.step();
        alerted |= w.alerts.iter().any(|a| a.0 == 1);
    }
    assert!(w.strikes.is_empty());
    assert!(w.entity(turret).is_none(), "a direct hit destroys a turret");
    assert!(alerted, "the victim is told it was hit");
    assert!(w.commander(1).is_some() && w.commander(0).unwrap().hp == Kind::Commander.def().hp);
}

#[test]
fn difficulty_sets_the_computers_income() {
    for (d, bonus) in [(Difficulty::Easy, 0.65), (Difficulty::Normal, 1.0), (Difficulty::Hard, 1.3)] {
        let mut w = World::new(2);
        let mut ai = Ai::with_difficulty(1, 2, d);
        for _ in 0..90 {
            ai.update(&mut w);
            w.step();
        }
        assert_eq!(w.teams[1].bonus, bonus);
        assert_eq!(w.teams[0].bonus, 1.0);
        assert!((w.teams[1].income_m - w.teams[0].income_m * bonus).abs() < 1e-4);
    }
}

#[test]
fn a_saved_game_continues_exactly_like_the_original() {
    let mut w = World::with_map(5, MapKind::InlandSea);
    let mut ai = Ai::with_difficulty(1, 5, Difficulty::Hard);
    let mut other = Ai::new(0, 77);
    let play = |w: &mut World, a: &mut Ai, b: &mut Ai, secs: f32| {
        for _ in 0..(secs / DT) as u32 {
            a.update(w);
            b.update(w);
            w.step();
        }
    };
    play(&mut w, &mut ai, &mut other, 240.0);
    assert!(w.entities.len() > 15, "there is something worth saving");

    let bytes = bincode::serialize(&(&w, &ai, &other)).unwrap();
    let (mut w2, mut ai2, mut other2): (World, Ai, Ai) = bincode::deserialize(&bytes).unwrap();
    play(&mut w, &mut ai, &mut other, 120.0);
    play(&mut w2, &mut ai2, &mut other2, 120.0);
    assert_eq!(w.tick, w2.tick);
    assert!(bincode::serialize(&w).unwrap() == bincode::serialize(&w2).unwrap(), "the two timelines diverged");
    assert!(bincode::deserialize::<(World, Ai, Ai)>(&bytes[..bytes.len() / 2]).is_err(), "a truncated file is refused");
}

fn region(m: &Map, regions: &[u16], p: macroquad::math::Vec2) -> u16 {
    let t = m.tile_of(p);
    regions[(t.1 * m.w + t.0) as usize]
}

#[test]
fn islands_keep_the_bases_apart_on_one_shared_sea() {
    for seed in [1u64, 2, 3, 4, 5, 6] {
        let m = Map::generate_kind(seed, MapKind::Islands);
        assert_eq!(m.terrain, Map::generate_kind(seed, MapKind::Islands).terrain);
        let (a, b) = (m.center(m.starts[0]), m.center(m.starts[1]));
        assert!(m.find_path(a, b).is_none(), "seed {seed}: no way across on foot");
        for y in 0..m.h {
            for x in 0..m.w {
                assert_eq!(m.terrain_at(x, y), m.terrain_at(m.w - 1 - x, m.h - 1 - y));
            }
        }
        let regions = m.land_regions();
        let (ra, rb) = (region(&m, &regions, a), region(&m, &regions, b));
        assert!(ra != 0 && rb != 0 && ra != rb);
        for home in [ra, rb] {
            let ore = m.metal.iter().filter(|t| region(&m, &regions, m.center(**t)) == home).count();
            assert!(ore >= 6, "seed {seed}: a home island with only {ore} deposits");
        }
        let elsewhere = m.metal.iter().filter(|t| ![ra, rb].contains(&region(&m, &regions, m.center(**t)))).count();
        assert!(elsewhere >= 2, "seed {seed}: nothing worth sailing for");
        let ya = find_water_site(&m, a, &[]).expect("shore near base 0");
        let yb = find_water_site(&m, b, &[]).expect("shore near base 1");
        assert!(m.center(ya).distance(a) < 900.0);
        assert!(m.find_path_for(Domain::Water, m.center(ya), m.center(yb)).is_some(), "seed {seed}: one sea");
        // A barge sent to the enemy base stops at that island's shore.
        let stop = m.water_landing(m.center(ya), b).unwrap();
        let t = m.tile_of(stop);
        let ashore = (-4..=4).any(|dy| (-4..=4).any(|dx| regions[((t.1 + dy).clamp(0, m.h - 1) * m.w + (t.0 + dx).clamp(0, m.w - 1)) as usize] == rb));
        assert!(ashore, "seed {seed}: the landing is not on the enemy island");
    }
}

#[test]
fn a_barge_ferries_eight_units_to_the_enemy_island() {
    let mut w = World::with_map(2, MapKind::Islands);
    let regions = w.map.land_regions();
    let (a, b) = (w.map.center(w.map.starts[0]), w.map.center(w.map.starts[1]));
    let (yx, yy) = find_water_site(&w.map, a, &[]).unwrap();
    let barge = w.spawn(Kind::Transport, 0, w.map.center((yx + 1, yy + 1)));
    let tanks: Vec<u32> = (0..9).map(|i| w.spawn(Kind::LightTank, 0, a + vec2(-60.0 + 30.0 * (i % 3) as f32, 40.0 + 30.0 * (i / 3) as f32))).collect();

    // Only land units board, and only barges carry.
    w.command(&[barge], Order::Board(barge), false);
    w.command(&tanks, Order::Unload(b), false);
    assert!(w.entity(barge).unwrap().orders.is_empty());
    assert!(tanks.iter().all(|t| w.entity(*t).unwrap().orders.is_empty()));

    w.command(&tanks, Order::Board(barge), false);
    run(&mut w, 90.0);
    assert_eq!(w.entity(barge).unwrap().cargo.len(), TRANSPORT_CAPACITY);
    let left: Vec<u32> = tanks.iter().copied().filter(|t| w.entity(*t).is_some()).collect();
    assert_eq!(left.len(), 1, "eight fit, the ninth stays ashore");
    assert!(w.entity(left[0]).unwrap().orders.is_empty(), "and stops trying once the barge is full");

    // Passengers survive a save.
    let copy: World = bincode::deserialize(&bincode::serialize(&w).unwrap()).unwrap();
    assert_eq!(copy.entity(barge).unwrap().cargo.len(), TRANSPORT_CAPACITY);

    w.command(&[barge], Order::Unload(b), false);
    let mut landed = false;
    for _ in 0..(180.0 / DT) as u32 {
        w.step();
        let e = w.entity(barge).unwrap();
        let t = w.map.tile_of(e.pos);
        assert_eq!(w.map.terrain_at(t.0, t.1), Terrain::Water, "the barge never leaves the water");
        if e.cargo.is_empty() {
            landed = true;
            break;
        }
    }
    assert!(landed, "the barge reached the far shore and emptied");
    assert!(w.entity(barge).unwrap().orders.is_empty());
    let enemy_island = region(&w.map, &regions, b);
    let ashore = tanks.iter().filter(|t| w.entity(**t).is_some_and(|e| region(&w.map, &regions, e.pos) == enemy_island)).count();
    assert_eq!(ashore, TRANSPORT_CAPACITY);
    // Once ashore they can drive to the enemy base, which they could not before.
    let one = tanks.iter().find(|t| **t != left[0]).unwrap();
    assert!(w.map.find_path(w.entity(*one).unwrap().pos, b).is_some());
}

#[test]
fn a_sunk_barge_takes_its_passengers_down() {
    let mut w = World::with_map(2, MapKind::Islands);
    let a = w.map.center(w.map.starts[0]);
    let (yx, yy) = find_water_site(&w.map, a, &[]).unwrap();
    let barge = w.spawn(Kind::Transport, 0, w.map.center((yx + 1, yy + 1)));
    let com = w.commander(0).unwrap().id;
    let (m0, cap0) = (w.teams[0].income_m, w.teams[0].cap_m);
    w.command(&[com], Order::Board(barge), false);
    run(&mut w, 90.0);
    assert!(w.commander(0).is_none(), "the Overseer is aboard");
    assert_eq!(w.entity(barge).unwrap().cargo.len(), 1);
    assert_eq!(w.winner, None);
    run(&mut w, 1.0);
    assert!(w.teams[0].income_m >= m0.max(1.0) && w.teams[0].cap_m >= cap0, "its reactor and stores still count");
    w.entity_mut(barge).unwrap().hp = 0.0;
    run(&mut w, 0.2);
    assert_eq!(w.winner, Some(1), "losing the Overseer at sea loses the war");
}

#[test]
fn ai_invades_across_the_sea() {
    let mut w = World::with_map(3, MapKind::Islands);
    let mut ai = Ai::new(1, 3);
    let regions = w.map.land_regions();
    let home = region(&w.map, &regions, w.map.center(w.map.starts[0]));
    let mut landed_at = None;
    for _ in 0..(45.0 * 60.0 / DT) as u32 {
        ai.update(&mut w);
        w.step();
        if landed_at.is_none() && w.entities.iter().any(|e| e.team == 1 && e.kind.can_board() && region(&w.map, &regions, e.pos) == home) {
            landed_at = Some(w.tick as f32 * DT / 60.0);
        }
        if w.winner.is_some() {
            break;
        }
    }
    let army = w.entities.iter().filter(|e| e.team == 1).count();
    assert!(landed_at.is_some(), "the AI never put anyone ashore (it owns {army} things)");
    assert_eq!(w.winner, Some(1), "landed at {landed_at:?} min; after {:.1} min, AI owns {army} things", w.tick as f32 * DT / 60.0);
}

#[test]
fn four_way_maps_treat_every_corner_alike() {
    for kind in MapKind::ALL {
        for seed in [1u64, 2, 3] {
            let m = Map::generate_for(seed, kind, true);
            assert!(m.four_way);
            assert_eq!(m.terrain, Map::generate_for(seed, kind, true).terrain);
            for y in 0..m.h {
                for x in 0..m.w {
                    let here = m.terrain_at(x, y);
                    assert_eq!(here, m.terrain_at(m.w - 1 - x, y));
                    assert_eq!(here, m.terrain_at(x, m.h - 1 - y));
                }
            }
            let regions = m.land_regions();
            let at = |i: usize| m.center(m.starts[i]);
            for i in 1..4 {
                let walkable = m.find_path(at(0), at(i)).is_some();
                assert_eq!(walkable, kind != MapKind::Islands, "{kind:?} {seed}: corner 0 to corner {i}");
            }
            for i in 0..4 {
                let home = region(&m, &regions, at(i));
                let ore = m.metal.iter().filter(|t| region(&m, &regions, m.center(**t)) == home).count();
                assert!(home != 0 && ore >= 5, "{kind:?} {seed}: corner {i} has {ore} deposits");
                if kind != MapKind::Continent {
                    let yard = find_water_site(&m, at(i), &[]).expect("a shore near every base");
                    assert!(m.center(yard).distance(at(i)) < 900.0, "{kind:?} {seed}: corner {i}");
                }
            }
        }
    }
}

#[test]
fn with_four_sides_the_last_one_standing_wins() {
    let mut w = World::with_players(5, MapKind::Continent, 4, true);
    assert_eq!(w.teams.len(), 4);
    for t in 0..4 {
        assert_eq!(w.map.tile_of(w.commander(t).unwrap().pos), w.map.starts[t]);
    }
    // Everyone is everyone's enemy: a red tank beside the purple Overseer gets shot at.
    let purple = w.commander(2).unwrap().pos;
    let tank = w.spawn(Kind::LightTank, 1, purple + vec2(90.0, 0.0));
    let turret = find_site(&w.map, Kind::Turret, w.map.center(w.map.starts[3]), &[]).unwrap();
    w.place_structure(Kind::Turret, 3, turret.0, turret.1, true).unwrap();
    run(&mut w, 30.0);
    assert!(w.entity(tank).is_none(), "the purple Overseer dealt with the intruder");

    // Yellow loses its Overseer: its turret goes with it, and the war goes on.
    let yellow = w.commander(3).unwrap().id;
    w.entity_mut(yellow).unwrap().hp = 0.0;
    run(&mut w, 0.5);
    assert!(!w.teams[3].alive);
    assert!(w.entities.iter().all(|e| e.team != 3));
    assert_eq!(w.winner, None);
    assert!(!w.execute(3, &future_wars::world::Command::Stop { ids: vec![yellow] }));

    w.defeat(1);
    assert_eq!(w.winner, None);
    w.defeat(2);
    assert_eq!(w.winner, Some(0));
    // Once decided, nothing changes the result.
    w.defeat(0);
    assert_eq!(w.winner, Some(0));
    assert!(w.teams[0].alive);
}

#[test]
fn three_computers_fight_it_out() {
    let mut w = World::with_players(8, MapKind::Continent, 4, true);
    let mut ais: Vec<Ai> = (1..4).map(|t| Ai::new(t, 8 + t as u64)).collect();
    let mut first_out = None;
    for _ in 0..(60.0 * 60.0 / DT) as u32 {
        for ai in ais.iter_mut() {
            ai.update(&mut w);
        }
        w.step();
        if first_out.is_none() && w.teams.iter().any(|t| !t.alive) {
            first_out = Some(w.tick as f32 * DT / 60.0);
        }
        if w.winner.is_some() {
            break;
        }
    }
    let alive: Vec<bool> = w.teams.iter().map(|t| t.alive).collect();
    assert!(w.winner.is_some_and(|t| t != 0), "after {:.0} min: alive {alive:?}, first out at {first_out:?}", w.tick as f32 * DT / 60.0);
}

#[test]
fn teams_are_dealt_out_as_asked() {
    assert_eq!(Teams::FreeForAll.alliances(2, 2), vec![0, 1, 2, 3]);
    assert_eq!(Teams::Coop.alliances(2, 2), vec![0, 0, 1, 1]);
    assert_eq!(Teams::Coop.alliances(1, 3), vec![0, 1, 1, 1]);
    assert_eq!(Teams::Pairs.alliances(4, 0), vec![0, 1, 0, 1]);
    assert_eq!(Teams::Pairs.alliances(2, 1), vec![0, 1, 0]);
    // Nobody to fight: everyone for themselves instead.
    assert_eq!(Teams::Coop.alliances(3, 0), vec![0, 1, 2]);
}

#[test]
fn allies_spare_each_other_share_sight_and_win_together() {
    let mut w = World::with_players(5, MapKind::Continent, 4, true);
    w.set_alliances(&[0, 0, 1, 1]);
    assert!(w.allied(0, 1) && w.allied(2, 3) && !w.allied(0, 2) && !w.allied(1, 2));

    // Blue sees what red sees, but not what purple sees.
    let red_base = w.commander(1).unwrap().pos;
    let purple_base = w.commander(2).unwrap().pos;
    assert_eq!(w.fog_at(0, red_base), 2);
    assert_eq!(w.fog_at(0, purple_base), 0);
    assert!(w.commander(1).unwrap().seen[0] && !w.commander(2).unwrap().seen[0]);

    // A blue tank parked beside the red Overseer is left alone, and rockets
    // fired past it at an enemy do not hurt it.
    let friend = w.spawn(Kind::LightTank, 0, red_base + vec2(60.0, 0.0));
    let rocket = w.spawn(Kind::Rocket, 1, red_base + vec2(-40.0, 0.0));
    let enemy = w.spawn(Kind::Builder, 2, red_base + vec2(95.0, 0.0));
    w.execute(2, &future_wars::world::Command::Stop { ids: vec![enemy] });
    run(&mut w, 25.0);
    assert!(w.entity(enemy).is_none(), "the purple builder was destroyed");
    assert!(w.entity(rocket).is_some());
    let tank = w.entity(friend).expect("the blue tank is alive");
    assert_eq!(tank.hp, Kind::LightTank.def().hp, "and unharmed");

    // An order to attack a team-mate is not carried out either.
    let red = w.commander(1).unwrap().id;
    let hp = w.commander(1).unwrap().hp;
    w.execute(0, &future_wars::world::Command::Order { ids: vec![friend], order: Order::Attack(red), queue: false });
    run(&mut w, 8.0);
    assert_eq!(w.commander(1).unwrap().hp, hp);

    // Blue falls; red fights on and wins it for both.
    w.defeat(0);
    assert_eq!(w.winner, None);
    w.defeat(2);
    assert_eq!(w.winner, None, "yellow still stands");
    w.defeat(3);
    assert_eq!(w.winner, Some(1));
    assert!(w.won(0) && w.won(1) && !w.won(2) && !w.won(3));
}

#[test]
fn allied_computers_leave_each_other_alone_and_beat_the_rest() {
    // Sides 1 and 3 (the right of the map) together; 0 sits idle, 2 plays alone.
    let mut w = World::with_players(8, MapKind::Continent, 4, true);
    w.set_alliances(&Teams::Pairs.alliances(1, 3));
    let mut ais: Vec<Ai> = (1..4).map(|t| Ai::new(t, 8 + t as u64)).collect();
    for _ in 0..(70.0 * 60.0 / DT) as u32 {
        for ai in ais.iter_mut() {
            ai.update(&mut w);
        }
        w.step();
        if w.winner.is_some() {
            break;
        }
    }
    let alive: Vec<bool> = w.teams.iter().map(|t| t.alive).collect();
    assert!(w.won(1) && w.won(3), "after {:.0} min: alive {alive:?}", w.tick as f32 * DT / 60.0);
    assert!(alive[1] && alive[3], "team-mates never turned on each other: {alive:?}");
}
