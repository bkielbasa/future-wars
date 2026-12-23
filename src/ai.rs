//! Computer opponent. It plays through the same command API as the player.
use crate::defs::*;
use crate::map::{Map, MapKind, MAP_SIZE, TILE};
use crate::rng::Rng;
use crate::world::*;
use macroquad::math::Vec2;
use std::collections::{HashMap, HashSet};

/// How hard the computer opponent plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Difficulty {
    /// Thinks slowly, earns less, and only attacks what it has found.
    Easy,
    #[default]
    Normal,
    /// Earns more, techs up sooner and attacks in bigger waves.
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard];

    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Easy => "Easy",
            Difficulty::Normal => "Normal",
            Difficulty::Hard => "Hard",
        }
    }

    /// Income multiplier for the computer's side.
    pub fn income(self) -> f32 {
        match self {
            Difficulty::Easy => 0.65,
            Difficulty::Normal => 1.0,
            Difficulty::Hard => 1.3,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Ai {
    pub team: usize,
    pub difficulty: Difficulty,
    timer: u32,
    wave: u32,
    attackers: HashSet<u32>,
    rng: Rng,
    /// Tick of the last order to board the barges.
    embarked: u64,
    /// Landmass of every tile (see Map::land_regions); rebuilt after a load.
    #[serde(skip)]
    regions: Vec<u16>,
    /// The two bases are on different landmasses: armies must be ferried.
    #[serde(skip)]
    separated: bool,
}

/// The landmass under a point (0 for water, rock and off the map).
fn region_at(regions: &[u16], p: Vec2) -> u16 {
    let (x, y) = ((p.x / TILE).floor() as i32, (p.y / TILE).floor() as i32);
    if x < 0 || y < 0 || x >= MAP_SIZE || y >= MAP_SIZE {
        return 0;
    }
    regions.get((y * MAP_SIZE + x) as usize).copied().unwrap_or(0)
}

enum Decision {
    Build(Kind, i32, i32),
    Assist(u32),
    Nothing,
}

/// Finds open ground near a point for a structure, leaving a one-tile lane around it.
pub fn find_site(map: &Map, kind: Kind, near: Vec2, taken: &[(i32, i32, i32)]) -> Option<(i32, i32)> {
    let size = kind.def().size;
    let c = map.tile_of(near);
    for r in 2..20i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let (tx, ty) = (c.0 + dx - size / 2, c.1 + dy - size / 2);
                let clash = taken.iter().any(|&(ox, oy, os)| {
                    tx - 1 < ox + os && ox < tx + size + 1 && ty - 1 < oy + os && oy < ty + size + 1
                });
                if !clash && map.area_free(tx, ty, size, 1) {
                    return Some((tx, ty));
                }
            }
        }
    }
    None
}

/// Finds a patch of shoreline water for a shipyard.
pub fn find_water_site(map: &Map, near: Vec2, taken: &[(i32, i32, i32)]) -> Option<(i32, i32)> {
    let size = Kind::Shipyard.def().size;
    let c = map.tile_of(near);
    for r in 2..24i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx.abs().max(dy.abs()) != r {
                    continue;
                }
                let (tx, ty) = (c.0 + dx - size / 2, c.1 + dy - size / 2);
                let clash = taken.iter().any(|&(ox, oy, os)| tx < ox + os && ox < tx + size && ty < oy + os && oy < ty + size);
                if !clash && map.can_place(Kind::Shipyard, tx, ty) {
                    return Some((tx, ty));
                }
            }
        }
    }
    None
}

impl Ai {
    pub fn new(team: usize, seed: u64) -> Ai {
        Self::with_difficulty(team, seed, Difficulty::Normal)
    }

    pub fn with_difficulty(team: usize, seed: u64, difficulty: Difficulty) -> Ai {
        Ai {
            team,
            difficulty,
            timer: 0,
            wave: 0,
            attackers: HashSet::new(),
            rng: Rng::new(seed ^ 0x5EED_0000 ^ team as u64),
            embarked: 0,
            regions: vec![],
            separated: false,
        }
    }

    /// Call once per simulation step; thinks once a second.
    pub fn update(&mut self, w: &mut World) {
        self.timer += 1;
        let period = if self.difficulty == Difficulty::Easy { 60 } else { 30 };
        if self.timer % period != 0 || w.winner.is_some() {
            return;
        }
        let team = self.team;
        let easy = self.difficulty == Difficulty::Easy;
        if team >= w.teams.len() || !w.teams[team].alive {
            return;
        }
        w.teams[team].bonus = self.difficulty.income();
        let base = w.map.center(w.map.starts[team]);
        // With several enemies, the campaign goes round the map: each side
        // marches on the next enemy clockwise that still stands, so that nobody
        // is everybody's first target. (Anyone who comes near is fought anyway.)
        const CLOCKWISE: [usize; 4] = [2, 3, 1, 0];
        let mut foe = CLOCKWISE[team % 4];
        while foe != team && (foe >= w.teams.len() || !w.teams[foe].alive || w.allied(foe, team)) {
            foe = CLOCKWISE[foe];
        }
        if foe == team {
            return;
        }
        let foe_base = w.map.center(w.map.starts[foe]);
        let minutes = w.tick as f32 * DT / 60.0;
        if self.regions.is_empty() {
            self.regions = w.map.land_regions();
        }
        let regions = std::mem::take(&mut self.regions);
        let home = region_at(&regions, base);
        self.separated = home != region_at(&regions, foe_base);
        let separated = self.separated;

        let mut count: HashMap<Kind, u32> = HashMap::new();
        let mut claimed: Vec<(i32, i32, i32)> = vec![];
        let mut idle_builders: Vec<(u32, Vec2, bool)> = vec![];
        let mut factories: Vec<(u32, usize, bool, Kind)> = vec![];
        let mut unfinished: Vec<(u32, Vec2)> = vec![];
        // (id, position, idle, landmass, flies)
        let mut army: Vec<(u32, Vec2, bool, u16, bool)> = vec![];
        // (id, position, known, landmass)
        let mut foes: Vec<(u32, Vec2, bool, u16)> = vec![];
        // (id, position, passengers, idle)
        let mut barges: Vec<(u32, Vec2, usize, bool)> = vec![];
        // Units on their way to a barge, and how many each barge is expecting.
        let mut boarding: Vec<(u32, u32)> = vec![];
        let mut dock: Option<Vec2> = None;
        let mut foe_structures: Vec<Vec2> = vec![];
        let mut lances: Vec<u32> = vec![];
        let mut idle_ships: Vec<u32> = vec![];
        for e in &w.entities {
            if e.team != team {
                if w.allied(e.team, team) {
                    continue;
                }
                foes.push((e.id, e.pos, e.seen[team] || e.radar[team], region_at(&regions, e.pos)));
                // On Easy it only knows of buildings on ground it has explored.
                if e.kind.is_structure() && (!easy || w.fog_at(team, e.pos) >= 1) {
                    foe_structures.push(e.pos);
                }
                continue;
            }
            if e.kind == Kind::Lance && e.complete && e.charge >= 1.0 {
                lances.push(e.id);
            }
            if e.kind.is_combat() && e.kind.def().domain == Domain::Water && e.orders.is_empty() {
                idle_ships.push(e.id);
            }
            *count.entry(e.kind).or_insert(0) += 1;
            if e.kind == Kind::Transport && e.complete {
                barges.push((e.id, e.pos, e.cargo.len(), e.orders.is_empty()));
            }
            if e.kind == Kind::Shipyard && e.complete && dock.is_none() {
                dock = w.map.nearest_passable_for(Domain::Water, e.tile.0 + 1, e.tile.1 + 3, 6).map(|t| w.map.center(t));
            }
            for o in &e.orders {
                if let Order::Board(b) = *o {
                    boarding.push((e.id, b));
                }
                if let Order::Build { kind, tx, ty, id } = *o {
                    claimed.push((tx, ty, kind.def().size));
                    if id.is_none() {
                        *count.entry(kind).or_insert(0) += 1;
                    }
                }
            }
            if !e.complete {
                unfinished.push((e.id, e.pos));
                continue;
            }
            // Helping a factory is what builders do when there is nothing better;
            // they are asked again every time, or they would help forever.
            let helping = matches!(e.orders.front(), Some(Order::Assist(id)) if e.orders.len() == 1
                && w.entity(*id).is_some_and(|f| f.complete && f.kind.is_factory()));
            if e.kind.is_builder() && (e.orders.is_empty() || helping) {
                idle_builders.push((e.id, e.pos, e.kind == Kind::Commander));
            }
            if e.kind.is_factory() {
                factories.push((e.id, e.queue.len(), e.rally.is_some(), e.kind));
            }
            // Ships cannot leave their lake, so they are not part of the land army.
            if e.kind.is_combat() && e.kind.def().domain != Domain::Water {
                army.push((e.id, e.pos, e.orders.is_empty(), region_at(&regions, e.pos), e.kind.is_air()));
            }
        }

        // Construction.
        for (id, pos, is_com) in idle_builders {
            let near_job = unfinished
                .iter()
                .filter(|(_, p)| p.distance(pos) < 500.0)
                .min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos)));
            let decision = match near_job {
                Some(&(job, _)) => Decision::Assist(job),
                None => self.decide(w, &regions, base, foe_base, pos, is_com, minutes, &count, &claimed, &factories),
            };
            match decision {
                Decision::Build(kind, tx, ty) => {
                    *count.entry(kind).or_insert(0) += 1;
                    claimed.push((tx, ty, kind.def().size));
                    w.command(&[id], Order::Build { kind, tx, ty, id: None }, false);
                }
                Decision::Assist(target) => w.command(&[id], Order::Assist(target), false),
                Decision::Nothing => {}
            }
        }

        // Production.
        let n = |k: Kind| *count.get(&k).unwrap_or(&0);
        let upgraded = w.teams[team].upgraded;
        let mut builders = n(Kind::Builder);
        let aircraft = n(Kind::Fighter) + n(Kind::Bomber);
        let ships = n(Kind::Gunboat) + n(Kind::Battleship);
        let barges_wanted = match self.difficulty {
            Difficulty::Easy => 1,
            Difficulty::Normal => 2,
            Difficulty::Hard => 3,
        };
        let mut barges_queued = 0;
        for &(fid, queued, has_rally, maker) in &factories {
            if !has_rally && maker != Kind::Shipyard {
                let toward = (foe_base - base).normalize_or_zero();
                let t = w.map.tile_of(base + toward * 260.0);
                if let Some(t) = w.map.nearest_passable(t.0, t.1, 8) {
                    let p = w.map.center(t);
                    w.set_rally(fid, p);
                }
            }
            if queued > 0 {
                continue;
            }
            let roll = self.rng.f32();
            let kind = match maker {
                Kind::Airfield => {
                    if aircraft >= 8 {
                        continue;
                    }
                    if roll < 0.55 { Kind::Fighter } else { Kind::Bomber }
                }
                Kind::Shipyard if separated && n(Kind::Transport) + barges_queued < barges_wanted => {
                    barges_queued += 1;
                    Kind::Transport
                }
                Kind::Shipyard => {
                    if !upgraded {
                        continue;
                    }
                    if ships >= if w.map.kind == MapKind::Continent { 3 } else { 6 } {
                        continue;
                    }
                    if roll < 0.5 { Kind::Gunboat } else { Kind::Battleship }
                }
                _ => {
                    let want_builders = if minutes > 6.0 && !easy { 3 } else { 2 };
                    if builders < want_builders {
                        builders += 1;
                        Kind::Builder
                    } else if upgraded && roll < 0.22 {
                        Kind::Mech
                    } else if upgraded && roll < 0.32 {
                        Kind::HeavyMech
                    } else if roll < 0.38 {
                        Kind::Scout
                    } else if roll < 0.62 || minutes < 3.0 {
                        Kind::LightTank
                    } else if roll < 0.78 {
                        Kind::HeavyTank
                    } else if roll < 0.92 || minutes < 5.0 {
                        Kind::Rocket
                    } else {
                        Kind::Artillery
                    }
                }
            };
            w.enqueue(fid, kind);
        }

        // Army.
        self.attackers.retain(|id| army.iter().any(|a| a.0 == *id));
        if separated {
            // Whoever has been put ashore away from home is on the attack.
            self.attackers.extend(army.iter().filter(|a| !a.4 && a.3 != home).map(|a| a.0));
        }
        let nearest_foe = |from: Vec2, known_only: bool| {
            foes.iter()
                .filter(|f| !known_only || f.2)
                .min_by(|a, b| a.1.distance(from).total_cmp(&b.1.distance(from)))
                .map(|f| f.1)
        };
        // For troops that cannot leave their island: the closest enemy standing on it.
        let nearest_on = |from: Vec2, region: u16| {
            foes.iter()
                .filter(|f| f.3 == region)
                .min_by(|a, b| a.1.distance(from).total_cmp(&b.1.distance(from)))
                .map(|f| f.1)
        };
        let wave_size = match self.difficulty {
            Difficulty::Easy => (6 + 2 * self.wave).min(12),
            Difficulty::Normal => (5 + 2 * self.wave).min(16),
            Difficulty::Hard => (6 + 3 * self.wave).min(22),
        };
        let is_boarding = |id: u32| boarding.iter().any(|b| b.0 == id);
        let reserve: Vec<u32> = army
            .iter()
            .filter(|a| !self.attackers.contains(&a.0) && !is_boarding(a.0) && (!separated || a.4))
            .map(|a| a.0)
            .collect();
        let threat = foes.iter().find(|f| f.2 && f.1.distance(base) < 650.0).map(|f| f.1);
        let may_attack = !easy || minutes > 6.0;
        if let Some(p) = threat {
            let idle: Vec<u32> = army.iter().filter(|a| a.2 && !self.attackers.contains(&a.0)).map(|a| a.0).collect();
            w.command(&idle, Order::AttackMove(p), false);
        } else if !separated && reserve.len() as u32 >= wave_size && may_attack {
            // Above Easy, the AI is allowed to know where the player's nearest holdings are.
            let target = nearest_foe(base, easy).unwrap_or(foe_base);
            w.command(&reserve, Order::AttackMove(target), false);
            self.attackers.extend(reserve);
            self.wave += 1;
        } else if separated && reserve.len() >= 4 && may_attack {
            // Across water only the air wing can simply go.
            let target = nearest_foe(base, easy).unwrap_or(foe_base);
            w.command(&reserve, Order::AttackMove(target), false);
            self.attackers.extend(reserve);
        }
        for &(id, pos, idle, region, air) in &army {
            if idle && self.attackers.contains(&id) {
                let target = if separated && !air {
                    nearest_on(pos, region)
                } else {
                    nearest_foe(pos, easy).or(easy.then_some(foe_base))
                };
                if let Some(p) = target {
                    if p.distance(pos) > 60.0 {
                        w.command(&[id], Order::AttackMove(p), false);
                    }
                }
            }
        }

        // Invasion by sea: fill the barges waiting at the dock, send them to the
        // enemy shore, bring them back empty for the next load.
        if let (true, Some(dock)) = (separated, dock) {
            let expected = |b: u32| boarding.iter().filter(|x| x.1 == b).count();
            let waited = (w.tick - self.embarked) as f32 * DT;
            let mut free: Vec<(u32, Vec2, usize)> = vec![];
            for &(id, pos, cargo, idle) in &barges {
                // "At the dock" means anywhere on the home side: a barge may have
                // been called along the shore by the troops it is collecting.
                let at_dock = pos.distance(base) < pos.distance(foe_base);
                if !idle {
                    continue;
                }
                if cargo > 0 && (!at_dock || cargo >= TRANSPORT_CAPACITY || expected(id) == 0 || waited > 50.0) {
                    w.command(&[id], Order::Unload(foe_base), false);
                } else if cargo == 0 && !at_dock {
                    w.command(&[id], Order::Move(dock), false);
                } else if at_dock && cargo + expected(id) < TRANSPORT_CAPACITY {
                    free.push((id, pos, TRANSPORT_CAPACITY - cargo - expected(id)));
                }
            }
            let mut troops: Vec<(u32, Vec2)> = army
                .iter()
                .filter(|a| !a.4 && a.3 == home && !self.attackers.contains(&a.0) && !is_boarding(a.0))
                .map(|a| (a.0, a.1))
                .collect();
            let seats: usize = free.iter().map(|f| f.2).sum();
            let enough = troops.len() >= (wave_size as usize).min(seats).max(4);
            if enough && seats > 0 && may_attack && threat.is_none() {
                for (barge, pos, room) in free {
                    troops.sort_by(|a, b| b.1.distance(pos).total_cmp(&a.1.distance(pos)));
                    for _ in 0..room {
                        if let Some((id, _)) = troops.pop() {
                            w.command(&[id], Order::Board(barge), false);
                        }
                    }
                }
                self.embarked = w.tick;
                self.wave += 1;
            }
        }

        // Fleet: every so often, sail for the water closest to the enemy base.
        // If the two bases do not share a sea the order is simply dropped.
        if idle_ships.len() >= 2 && self.timer % 600 == 0 {
            let t = w.map.tile_of(foe_base);
            if let Some(t) = w.map.nearest_passable_for(Domain::Water, t.0, t.1, 24) {
                let p = w.map.center(t);
                w.command(&idle_ships, Order::AttackMove(p), false);
            }
        }

        // Orbital Lance: hit the densest cluster of enemy buildings it knows of.
        for id in lances {
            let crowd = |p: Vec2| foes.iter().filter(|f| f.1.distance(p) < LANCE_RADIUS).count();
            let best = foe_structures.iter().copied().max_by_key(|p| crowd(*p));
            if let Some(p) = best {
                w.fire_lance(id, p);
            }
        }
        self.regions = regions;
    }

    #[allow(clippy::too_many_arguments)]
    fn decide(
        &mut self,
        w: &World,
        regions: &[u16],
        base: Vec2,
        foe_base: Vec2,
        pos: Vec2,
        is_com: bool,
        minutes: f32,
        count: &HashMap<Kind, u32>,
        claimed: &[(i32, i32, i32)],
        factories: &[(u32, usize, bool, Kind)],
    ) -> Decision {
        let n = |k: Kind| *count.get(&k).unwrap_or(&0);
        let ts = &w.teams[self.team];
        let (lab_at, lance_at, max_factories) = match self.difficulty {
            Difficulty::Easy => (8.0, f32::INFINITY, 2),
            Difficulty::Normal => (4.5, 13.0, 3),
            Difficulty::Hard => (3.5, 10.0, 4),
        };
        let reach = if is_com { 650.0 } else { 900.0 + minutes * 250.0 };
        let spot = w
            .map
            .metal
            .iter()
            .filter(|t| w.map.passable(t.0, t.1) && !claimed.iter().any(|c| (c.0, c.1) == **t))
            .map(|&t| (t, w.map.center(t)))
            // Only ore this builder can drive to.
            .filter(|(_, c)| region_at(regions, *c) == region_at(regions, pos))
            .filter(|(_, c)| c.distance(base) < reach)
            .min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos)))
            .map(|(t, _)| Decision::Build(Kind::Extractor, t.0, t.1));
        let site = |k: Kind, near: Vec2| find_site(&w.map, k, near, claimed).map(|(x, y)| Decision::Build(k, x, y));

        if n(Kind::Extractor) < 2 {
            if let Some(d) = spot {
                return d;
            }
        }
        if n(Kind::Solar) + n(Kind::Wind) < 1 {
            if let Some(d) = site(Kind::Solar, base) {
                return d;
            }
        }
        if n(Kind::Factory) < 1 {
            if let Some(d) = site(Kind::Factory, base) {
                return d;
            }
        }
        let wanted_e = 25.0 + 24.0 * n(Kind::Factory) as f32 + 8.0 * n(Kind::Builder) as f32;
        if ts.income_e < wanted_e || ts.energy < 0.2 * ts.cap_e {
            let k = if self.rng.f32() < 0.35 { Kind::Wind } else { Kind::Solar };
            if let Some(d) = site(k, base) {
                return d;
            }
        }
        if ts.metal > 0.7 * ts.cap_m && n(Kind::Factory) < max_factories {
            if let Some(d) = site(Kind::Factory, base) {
                return d;
            }
        }
        // Cut off by water: nothing gets across without a shipyard and its barges.
        let yard_at = if self.difficulty == Difficulty::Easy { 5.0 } else { 2.5 };
        if self.separated && n(Kind::Shipyard) < 1 && n(Kind::Factory) >= 1 && minutes > yard_at {
            let limit = if is_com { 700.0 } else { 1100.0 };
            let near = find_water_site(&w.map, base, claimed).filter(|t| w.map.center(*t).distance(pos) < limit);
            if let Some((x, y)) = near {
                return Decision::Build(Kind::Shipyard, x, y);
            }
        }
        // Tech up once the economy can carry it, then use what it unlocks.
        if n(Kind::Lab) < 1 && n(Kind::Factory) >= 1 && minutes > lab_at && ts.income_m > 7.0 {
            if let Some(d) = site(Kind::Lab, base) {
                return d;
            }
        }
        if ts.upgraded {
            if n(Kind::Airfield) < 1 {
                if let Some(d) = site(Kind::Airfield, base) {
                    return d;
                }
            }
            if n(Kind::LaserTower) < 2 {
                let front = base + (foe_base - base).normalize_or_zero() * 200.0;
                if let Some(d) = site(Kind::LaserTower, front) {
                    return d;
                }
            }
            if n(Kind::Lance) < 1 && minutes > lance_at && ts.income_m > 10.0 && !is_com {
                if let Some(d) = site(Kind::Lance, base) {
                    return d;
                }
            }
            if n(Kind::Shipyard) < 1 && !is_com {
                let near = find_water_site(&w.map, base, claimed).filter(|t| w.map.center(*t).distance(base) < 800.0);
                if let Some((x, y)) = near {
                    return Decision::Build(Kind::Shipyard, x, y);
                }
            }
        }
        if let Some(d) = spot {
            return d;
        }
        if n(Kind::Radar) < 1 && n(Kind::Factory) >= 1 && minutes > 2.0 {
            if let Some(d) = site(Kind::Radar, base) {
                return d;
            }
        }
        if minutes > 1.5 && (n(Kind::Turret) as f32) < (1.0 + minutes / 3.0).min(5.0) {
            let front = base + (foe_base - base).normalize_or_zero() * 230.0;
            if let Some(d) = site(Kind::Turret, front) {
                return d;
            }
        }
        if ts.metal > 0.9 * ts.cap_m && n(Kind::Storage) < 2 {
            if let Some(d) = site(Kind::Storage, base) {
                return d;
            }
        }
        match factories.iter().find(|f| f.1 > 0) {
            Some(f) => Decision::Assist(f.0),
            None => Decision::Nothing,
        }
    }
}
