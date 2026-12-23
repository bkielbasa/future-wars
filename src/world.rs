//! The simulation: entities, orders, flow economy, combat, fog of war.
use crate::defs::*;
use crate::map::*;
use crate::rng::Rng;
use macroquad::math::{vec2, Vec2};
use std::collections::{HashMap, VecDeque};

/// Fixed simulation step (seconds).
pub const DT: f32 = 1.0 / 30.0;

#[derive(Clone, Copy, Debug, PartialEq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Order {
    Move(Vec2),
    AttackMove(Vec2),
    Attack(u32),
    /// Place (once in range) and construct a structure. id is set once it exists.
    Build { kind: Kind, tx: i32, ty: i32, id: Option<u32> },
    /// Help finish a structure, or help a factory produce.
    Assist(u32),
    Reclaim(u32),
    /// Attack-move back and forth between two points until told otherwise.
    Patrol { from: Vec2, to: Vec2 },
    /// Stay close to a friendly unit and fight whatever comes near it.
    Guard(u32),
    /// Land units: go to a Landing Barge and get in.
    Board(u32),
    /// Landing Barge: sail to this spot and put everyone ashore.
    Unload(Vec2),
}

/// Everything a player can tell their side to do. Single-player input, and
/// both ends of a network game, go through World::execute with these.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Command {
    Order { ids: Vec<u32>, order: Order, queue: bool },
    Stop { ids: Vec<u32> },
    Enqueue { factory: u32, kind: Kind },
    Dequeue { factory: u32, kind: Kind },
    Rally { factory: u32, at: Vec2 },
    Lance { id: u32, target: Vec2 },
}

#[derive(Clone, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Entity {
    pub id: u32,
    pub team: usize,
    pub kind: Kind,
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub turret: f32,
    pub hp: f32,
    /// Construction progress 0..1 (structures placed by builders start at 0).
    pub progress: f32,
    pub complete: bool,
    pub orders: VecDeque<Order>,
    pub path: VecDeque<Vec2>,
    pub path_goal: Option<Vec2>,
    pub stuck: f32,
    pub stuck_pos: Vec2,
    pub cooldown: f32,
    pub target: Option<u32>,
    /// Factory: production queue, progress of the front item, rally point.
    pub queue: VecDeque<Kind>,
    pub prod: f32,
    pub rally: Option<Vec2>,
    /// Structures: top-left tile.
    pub tile: (i32, i32),
    /// Where this builder's construction beam points this tick (for drawing).
    pub working: Option<Vec2>,
    /// Per team: directly visible / inside radar coverage.
    pub seen: [bool; MAX_TEAMS],
    pub radar: [bool; MAX_TEAMS],
    /// Orbital Lance: 0..1, fires at 1.
    pub charge: f32,
    /// Landing Barge: the units riding in it. They are out of the world until put ashore.
    pub cargo: Vec<Entity>,
}

/// An Orbital Lance shot on its way down.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Strike {
    pub pos: Vec2,
    pub team: usize,
    /// Seconds until impact.
    pub timer: f32,
}

#[derive(Clone, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Wreck {
    pub id: u32,
    pub kind: Kind,
    pub team: usize,
    pub angle: f32,
    pub pos: Vec2,
    pub metal: f32,
    pub radius: f32,
}

#[derive(Clone, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Projectile {
    pub pos: Vec2,
    pub vel: Vec2,
    pub team: usize,
    pub damage: f32,
    pub splash: f32,
    pub shot: Shot,
    pub target: Option<u32>,
    pub dest: Vec2,
    pub life: f32,
    /// Total flight time (shells), for drawing the arc.
    pub total: f32,
    /// Aimed at something in the air; it passes over (or under) the other layer.
    pub air: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Fx {
    Explosion,
    Flash,
    Smoke,
    Spark,
}

/// A laser shot, kept briefly so it can be drawn.
#[derive(Clone, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Beam {
    pub from: Vec2,
    pub to: Vec2,
    pub team: usize,
    pub age: f32,
    pub life: f32,
}

#[derive(Clone, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Effect {
    pub pos: Vec2,
    pub kind: Fx,
    pub age: f32,
    pub life: f32,
    pub size: f32,
}

/// What a listener would hear. The simulation only reports these; the client
/// decides whether and how loudly to play them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Sfx {
    ShotLight,
    ShotHeavy,
    ShotArtillery,
    ShotRocket,
    Hit,
    Explosion,
    BigExplosion,
    BuildDone,
    UnitReady,
    ShotLaser,
}

#[derive(Clone, Copy, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct SoundEvent {
    pub sfx: Sfx,
    pub pos: Vec2,
    pub team: usize,
}

#[derive(Clone, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct TeamState {
    pub metal: f32,
    pub energy: f32,
    pub cap_m: f32,
    pub cap_e: f32,
    pub income_m: f32,
    pub income_e: f32,
    /// Smoothed spending per second.
    pub usage_m: f32,
    pub usage_e: f32,
    /// 1.0 = construction at full speed; lower when resources run short.
    pub stall: f32,
    /// Per tile: 0 unexplored, 1 explored, 2 visible.
    pub fog: Vec<u8>,
    pub radars: Vec<(Vec2, f32)>,
    /// A Research Dome has been finished: advanced units and structures unlock for good.
    pub upgraded: bool,
    /// Income multiplier (1.0 for a fair fight); the AI's difficulty sets it.
    pub bonus: f32,
    /// Still in the match: its Overseer lives.
    pub alive: bool,
    /// Team number: sides with the same number fight together and share what they see.
    pub ally: u8,
}

/// Read-only copy of an entity taken at the start of a step.
#[derive(Clone, Debug)]
struct Snap {
    id: u32,
    team: usize,
    kind: Kind,
    pos: Vec2,
    vel: Vec2,
    radius: f32,
    air: bool,
    alive: bool,
    complete: bool,
    structure: bool,
    tile: (i32, i32),
    producing: Option<Kind>,
    seen: [bool; MAX_TEAMS],
    radar: [bool; MAX_TEAMS],
    cargo: usize,
    /// For each side: is this an enemy of it?
    foe: [bool; MAX_TEAMS],
}

struct Ctx<'a> {
    snaps: &'a [Snap],
    index: &'a HashMap<u32, usize>,
}

impl<'a> Ctx<'a> {
    fn get(&self, id: u32) -> Option<&'a Snap> {
        self.index.get(&id).map(|&i| &self.snaps[i])
    }
}

enum Event {
    Work { team: usize, target: u32, kind: Kind, amount: f32, produce: bool },
    Damage { target: u32, amount: f32 },
    Reclaim { team: usize, wreck: u32, amount: f32 },
    Board { unit: u32, transport: u32 },
    Unload { transport: u32 },
    /// A passenger stuck on the shore asks an idle barge to come closer.
    Hail { transport: u32, from: Vec2 },
}

#[derive(serde::Serialize, serde::Deserialize)]
pub struct World {
    pub map: Map,
    pub entities: Vec<Entity>,
    pub wrecks: Vec<Wreck>,
    pub projectiles: Vec<Projectile>,
    pub effects: Vec<Effect>,
    pub beams: Vec<Beam>,
    /// One per side in the match (two to four).
    pub teams: Vec<TeamState>,
    pub tick: u64,
    pub winner: Option<usize>,
    /// 0..1, drives wind turbine output.
    pub wind: f32,
    /// Sounds raised by the latest step only; read them before stepping again.
    #[serde(skip)]
    pub sounds: Vec<SoundEvent>,
    /// (team, position) of everything damaged in the latest step.
    #[serde(skip)]
    pub alerts: Vec<(usize, Vec2)>,
    pub strikes: Vec<Strike>,
    next_id: u32,
    rng: Rng,
    #[serde(skip)]
    spawned: Vec<Entity>,
    #[serde(skip)]
    events: Vec<Event>,
    #[serde(skip)]
    in_update: bool,
}

pub fn angle_diff(from: f32, to: f32) -> f32 {
    let mut d = (to - from) % std::f32::consts::TAU;
    if d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    } else if d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}

fn turn_toward(cur: f32, want: f32, max: f32) -> f32 {
    cur + angle_diff(cur, want).clamp(-max, max)
}

fn dir(a: f32) -> Vec2 {
    vec2(a.cos(), a.sin())
}

impl World {
    pub fn new(seed: u64) -> World {
        Self::with_map(seed, MapKind::Continent)
    }

    pub fn with_map(seed: u64, kind: MapKind) -> World {
        Self::with_players(seed, kind, 2, false)
    }

    /// A match for two to four sides, every one against all the others. More
    /// than two need a four-way map; two may use one (network games do).
    pub fn with_players(seed: u64, kind: MapKind, players: usize, four_way: bool) -> World {
        let players = players.clamp(2, MAX_TEAMS);
        let map = Map::generate_for(seed, kind, four_way || players > 2);
        let n = (map.w * map.h) as usize;
        let team = || TeamState {
            metal: 500.0,
            energy: 1000.0,
            cap_m: 500.0,
            cap_e: 1000.0,
            income_m: 0.0,
            income_e: 0.0,
            usage_m: 0.0,
            usage_e: 0.0,
            stall: 1.0,
            fog: vec![0; n],
            radars: vec![],
            upgraded: false,
            bonus: 1.0,
            alive: true,
            ally: 0,
        };
        let mut w = World {
            map,
            entities: vec![],
            wrecks: vec![],
            projectiles: vec![],
            effects: vec![],
            beams: vec![],
            // Until set_alliances says otherwise, every side is its own team.
            teams: (0..players).map(|t| TeamState { ally: t as u8, ..team() }).collect(),
            tick: 0,
            winner: None,
            wind: 0.5,
            sounds: vec![],
            alerts: vec![],
            strikes: vec![],
            next_id: 1,
            rng: Rng::new(seed ^ 0xABCD_EF01),
            spawned: vec![],
            events: vec![],
            in_update: false,
        };
        for t in 0..players {
            let p = w.map.center(w.map.starts[t]);
            w.spawn(Kind::Commander, t, p);
        }
        w.update_fog();
        w.update_visibility();
        w
    }

    /// True for a side and itself, and for two sides on the same team.
    pub fn allied(&self, a: usize, b: usize) -> bool {
        a == b || matches!((self.teams.get(a), self.teams.get(b)), (Some(x), Some(y)) if x.ally == y.ally)
    }

    /// Puts the sides into teams: one team number per side. Call before the match starts.
    pub fn set_alliances(&mut self, ally: &[u8]) {
        for (t, a) in self.teams.iter_mut().zip(ally) {
            t.ally = *a;
        }
        self.update_fog();
        self.update_visibility();
    }

    /// The match is over and this side's team has won it (even if the side itself fell).
    pub fn won(&self, team: usize) -> bool {
        self.winner.is_some_and(|w| self.allied(w, team))
    }

    pub fn entity(&self, id: u32) -> Option<&Entity> {
        self.entities.iter().find(|e| e.id == id)
    }

    pub fn entity_mut(&mut self, id: u32) -> Option<&mut Entity> {
        self.entities.iter_mut().find(|e| e.id == id)
    }

    pub fn commander(&self, team: usize) -> Option<&Entity> {
        self.entities.iter().find(|e| e.team == team && e.kind == Kind::Commander)
    }

    fn make(&mut self, kind: Kind, team: usize, pos: Vec2) -> Entity {
        let id = self.next_id;
        self.next_id += 1;
        // Sides that start at the bottom of the map face up it, and the other way round.
        let facing = if team == 0 || team == 3 { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 };
        Entity {
            id,
            team,
            kind,
            pos,
            vel: Vec2::ZERO,
            angle: facing,
            turret: facing,
            hp: kind.def().hp,
            progress: 1.0,
            complete: true,
            orders: VecDeque::new(),
            path: VecDeque::new(),
            path_goal: None,
            stuck: 0.0,
            stuck_pos: pos,
            cooldown: 0.0,
            target: None,
            queue: VecDeque::new(),
            prod: 0.0,
            rally: None,
            tile: (0, 0),
            working: None,
            seen: std::array::from_fn(|t| t == team),
            radar: [false; MAX_TEAMS],
            charge: 0.0,
            cargo: vec![],
        }
    }

    fn add(&mut self, e: Entity) {
        if self.in_update {
            self.spawned.push(e);
        } else {
            self.entities.push(e);
        }
    }

    /// Adds a finished mobile unit.
    pub fn spawn(&mut self, kind: Kind, team: usize, pos: Vec2) -> u32 {
        let e = self.make(kind, team, pos);
        let id = e.id;
        self.add(e);
        id
    }

    /// Adds a structure with its top-left tile at (tx, ty) if the ground allows it.
    pub fn place_structure(&mut self, kind: Kind, team: usize, tx: i32, ty: i32, complete: bool) -> Option<u32> {
        if !self.map.can_place(kind, tx, ty) {
            return None;
        }
        let size = kind.def().size;
        let pos = self.map.footprint_center(tx, ty, size);
        let mut e = self.make(kind, team, pos);
        e.tile = (tx, ty);
        if !complete {
            e.complete = false;
            e.progress = 0.0;
            e.hp = kind.def().hp * 0.05;
        }
        self.map.set_occupied(tx, ty, size, true);
        if complete && kind == Kind::Lab {
            self.teams[team].upgraded = true;
        }
        let id = e.id;
        self.add(e);
        Some(id)
    }

    /// Carries out a player's command, touching only what that team owns.
    /// Commands may come from the other end of a network game, so nothing in
    /// them is trusted: foreign ids are dropped and nonsense positions refused.
    pub fn execute(&mut self, team: usize, cmd: &Command) -> bool {
        if team >= self.teams.len() {
            return false;
        }
        let owned = |w: &World, id: u32| w.entity(id).is_some_and(|e| e.team == team);
        let mine = |w: &World, ids: &[u32]| ids.iter().copied().filter(|id| owned(w, *id)).collect::<Vec<u32>>();
        match cmd {
            Command::Order { ids, order, queue } => {
                let order = match *order {
                    Order::Build { kind, tx, ty, .. } => Order::Build { kind, tx, ty, id: None },
                    o => o,
                };
                let sound = match order {
                    Order::Move(p) | Order::AttackMove(p) | Order::Unload(p) => p.is_finite(),
                    Order::Patrol { from, to } => from.is_finite() && to.is_finite(),
                    _ => true,
                };
                let ids = mine(self, ids);
                if !sound || ids.is_empty() {
                    return false;
                }
                self.command(&ids, order, *queue);
                true
            }
            Command::Stop { ids } => {
                let ids = mine(self, ids);
                self.stop(&ids);
                !ids.is_empty()
            }
            Command::Enqueue { factory, kind } if owned(self, *factory) => {
                self.enqueue(*factory, *kind);
                true
            }
            Command::Dequeue { factory, kind } if owned(self, *factory) => {
                self.dequeue(*factory, *kind);
                true
            }
            Command::Rally { factory, at } if owned(self, *factory) && at.is_finite() => {
                self.set_rally(*factory, *at);
                true
            }
            Command::Lance { id, target } if owned(self, *id) && target.is_finite() => self.fire_lance(*id, *target),
            _ => false,
        }
    }

    /// Whether a world read from a file or from the network is safe to run:
    /// the right size, and nobody on a team that does not exist.
    pub fn sane(&self) -> bool {
        let m = &self.map;
        let tiles = (MAP_SIZE * MAP_SIZE) as usize;
        let n = self.teams.len();
        let on_a_team = |e: &Entity| e.team < n && e.cargo.iter().all(|c| c.team < n);
        m.w == MAP_SIZE
            && m.h == MAP_SIZE
            && [m.terrain.len(), m.occupied.len(), m.shade.len()].iter().all(|n| *n == tiles)
            && self.teams.iter().all(|t| t.fog.len() == tiles)
            && self.entities.iter().all(on_a_team)
            && (2..=MAX_TEAMS).contains(&n)
            && self.teams.iter().all(|t| (t.ally as usize) < MAX_TEAMS)
            && self.wrecks.iter().all(|x| x.team < n)
            && self.projectiles.iter().all(|x| x.team < n)
            && self.beams.iter().all(|x| x.team < n)
            && self.strikes.iter().all(|x| x.team < n)
            && self.winner.map_or(true, |t| t < n)
    }

    /// A fingerprint of the whole simulation state. Two computers playing the
    /// same game must agree on it; when they do not, they have drifted apart.
    pub fn fingerprint(&self) -> u64 {
        let bytes = bincode::serialize(self).unwrap_or_default();
        bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3))
    }

    // ---- commands (used by both the player's input and the AI) ----

    pub fn command(&mut self, ids: &[u32], order: Order, queue: bool) {
        let upgraded: Vec<bool> = self.teams.iter().map(|t| t.upgraded).collect();
        for e in self.entities.iter_mut().filter(|e| ids.contains(&e.id)) {
            let d = e.kind.def();
            let ok = match order {
                Order::Move(_) | Order::AttackMove(_) | Order::Patrol { .. } => d.speed > 0.0,
                Order::Guard(id) => d.speed > 0.0 && id != e.id,
                Order::Attack(_) => d.weapon.is_some(),
                Order::Build { kind, .. } => e.kind.is_builder() && (!kind.def().advanced || upgraded[e.team]),
                Order::Assist(_) | Order::Reclaim(_) => e.kind.is_builder(),
                Order::Board(_) => e.kind.can_board(),
                Order::Unload(_) => e.kind == Kind::Transport,
            };
            // A barge is told where to stop, not where its passengers want to be.
            let order = match order {
                Order::Unload(p) => match self.map.water_landing(e.pos, p) {
                    Some(stop) => Order::Unload(stop),
                    None => continue,
                },
                o => o,
            };
            if !ok || !e.complete {
                continue;
            }
            if !queue {
                e.orders.clear();
                e.path.clear();
                e.path_goal = None;
                e.target = None;
            }
            e.stuck = 0.0;
            e.stuck_pos = e.pos;
            e.orders.push_back(order);
        }
    }

    pub fn stop(&mut self, ids: &[u32]) {
        for e in self.entities.iter_mut().filter(|e| ids.contains(&e.id)) {
            e.orders.clear();
            e.path.clear();
            e.path_goal = None;
            e.target = None;
        }
    }

    pub fn enqueue(&mut self, factory: u32, kind: Kind) {
        let Some(i) = self.entities.iter().position(|e| e.id == factory) else { return };
        let (maker, team) = (self.entities[i].kind, self.entities[i].team);
        let locked = kind.def().advanced && !self.teams[team].upgraded;
        if maker.produces().contains(&kind) && !locked && self.entities[i].queue.len() < 40 {
            self.entities[i].queue.push_back(kind);
        }
    }

    /// Removes the most recently queued unit of this kind.
    pub fn dequeue(&mut self, factory: u32, kind: Kind) {
        if let Some(f) = self.entity_mut(factory) {
            if let Some(i) = f.queue.iter().rposition(|&k| k == kind) {
                f.queue.remove(i);
                if i == 0 {
                    f.prod = 0.0;
                }
            }
        }
    }

    /// Orders a fully charged Orbital Lance to strike a point. The beam lands
    /// LANCE_DELAY seconds later. Returns false if it was not ready.
    pub fn fire_lance(&mut self, id: u32, target: Vec2) -> bool {
        let size = self.map.size_px();
        let Some(e) = self.entities.iter_mut().find(|e| e.id == id) else { return false };
        if e.kind != Kind::Lance || !e.complete || e.charge < 1.0 {
            return false;
        }
        e.charge = 0.0;
        let team = e.team;
        self.strikes.push(Strike { pos: target.clamp(Vec2::ZERO, size), team, timer: LANCE_DELAY });
        true
    }

    pub fn set_rally(&mut self, factory: u32, p: Vec2) {
        if let Some(f) = self.entity_mut(factory) {
            if f.kind.is_factory() {
                f.rally = Some(p);
            }
        }
    }

    // ---- simulation ----

    fn sound(&mut self, sfx: Sfx, pos: Vec2, team: usize) {
        if self.sounds.len() < 64 {
            self.sounds.push(SoundEvent { sfx, pos, team });
        }
    }

    pub fn step(&mut self) {
        self.sounds.clear();
        self.alerts.clear();
        if self.winner.is_some() {
            self.update_effects();
            return;
        }
        self.wind = 0.5 + 0.35 * (self.tick as f32 * 0.004).sin() + 0.15 * (self.tick as f32 * 0.0131).sin();

        let snaps: Vec<Snap> = self
            .entities
            .iter()
            .map(|e| Snap {
                id: e.id,
                team: e.team,
                kind: e.kind,
                pos: e.pos,
                vel: e.vel,
                radius: e.kind.def().radius,
                air: e.kind.is_air(),
                alive: e.hp > 0.0,
                complete: e.complete,
                structure: e.kind.is_structure(),
                tile: e.tile,
                producing: if e.complete { e.queue.front().copied() } else { None },
                seen: e.seen,
                radar: e.radar,
                cargo: e.cargo.len(),
                foe: std::array::from_fn(|t| !self.allied(e.team, t)),
            })
            .collect();
        let index: HashMap<u32, usize> = snaps.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        let ctx = Ctx { snaps: &snaps, index: &index };

        // Income and storage.
        let mut inc = [(0.0f32, 0.0f32); MAX_TEAMS];
        let mut cap = [(0.0f32, 0.0f32); MAX_TEAMS];
        // Passengers still count: an Overseer at sea keeps its reactor running.
        for e in self.entities.iter().flat_map(|e| std::iter::once(e).chain(e.cargo.iter())).filter(|e| e.complete) {
            let d = e.kind.def();
            let mut ie = d.income_e;
            if e.kind == Kind::Wind {
                ie *= 0.3 + 1.2 * self.wind;
            }
            inc[e.team].0 += d.income_m;
            inc[e.team].1 += ie;
            cap[e.team].0 += d.store_m;
            cap[e.team].1 += d.store_e;
        }
        for t in 0..self.teams.len() {
            let ts = &mut self.teams[t];
            ts.cap_m = cap[t].0.max(100.0);
            ts.cap_e = cap[t].1.max(100.0);
            ts.income_m = inc[t].0;
            ts.income_e = inc[t].1;
            ts.income_m *= ts.bonus;
            ts.income_e *= ts.bonus;
            ts.metal = (ts.metal + ts.income_m * DT).min(ts.cap_m);
            ts.energy = (ts.energy + ts.income_e * DT).min(ts.cap_e);
        }

        self.in_update = true;
        let mut ents = std::mem::take(&mut self.entities);
        for e in ents.iter_mut() {
            self.update_entity(e, &ctx);
        }
        self.entities = ents;
        self.entities.append(&mut self.spawned);
        self.in_update = false;

        self.update_projectiles(&ctx);
        self.update_strikes();
        self.apply_events();
        self.reap();
        if self.tick % 4 == 0 {
            self.update_fog();
        }
        self.update_visibility();
        self.update_effects();
        self.tick += 1;
    }

    fn can_hit(w: &Weapon, s: &Snap) -> bool {
        if s.air { w.hits_air } else { w.hits_ground }
    }

    fn valid_target(team: usize, s: &Snap) -> bool {
        s.foe[team] && s.alive && (s.seen[team] || s.radar[team])
    }

    fn update_entity(&mut self, e: &mut Entity, ctx: &Ctx) {
        let def = e.kind.def();
        e.cooldown = (e.cooldown - DT).max(0.0);
        e.working = None;
        let old = e.pos;
        if !e.complete {
            return;
        }

        if e.kind.is_factory() {
            if let Some(&k) = e.queue.front() {
                self.events.push(Event::Work { team: e.team, target: e.id, kind: k, amount: def.build_power * DT, produce: true });
            }
        }

        if e.kind == Kind::Lance && e.charge < 1.0 {
            let cost = LANCE_DRAIN * DT;
            let ts = &mut self.teams[e.team];
            if ts.energy >= cost {
                ts.energy -= cost;
                e.charge = (e.charge + DT / LANCE_CHARGE_SECS).min(1.0);
            }
        }

        let front = e.orders.front().copied();

        // Target selection.
        if let Some(w) = &def.weapon {
            if let Some(Order::Attack(id)) = front {
                e.target = Some(id);
            } else {
                let reach = match front {
                    Some(Order::AttackMove(_) | Order::Patrol { .. } | Order::Guard(_)) => w.range.max(def.sight),
                    _ => w.range,
                };
                let keep = e
                    .target
                    .and_then(|id| ctx.get(id))
                    .filter(|s| Self::valid_target(e.team, s) && Self::can_hit(w, s) && e.pos.distance(s.pos) - s.radius <= reach)
                    .is_some();
                if !keep {
                    e.target = None;
                    if (self.tick + e.id as u64) % 6 == 0 {
                        let mut best: Option<(f32, u32)> = None;
                        for s in ctx.snaps {
                            if !Self::valid_target(e.team, s) || !Self::can_hit(w, s) {
                                continue;
                            }
                            let d = e.pos.distance(s.pos);
                            if d - s.radius > reach || d < w.min_range {
                                continue;
                            }
                            if best.map_or(true, |b| d < b.0) {
                                best = Some((d, s.id));
                            }
                        }
                        e.target = best.map(|b| b.1);
                    }
                }
            }
        }

        // Orders.
        let mut pop = false;
        match front {
            None => {}
            Some(Order::Move(p)) => pop = self.advance(e, p),
            Some(Order::AttackMove(p)) => {
                let tgt = e.target.and_then(|id| ctx.get(id));
                match (tgt, &def.weapon) {
                    (Some(s), Some(w)) => {
                        if e.pos.distance(s.pos) - s.radius > w.range * 0.85 {
                            self.advance(e, s.pos);
                        }
                    }
                    _ => pop = self.advance(e, p),
                }
            }
            Some(Order::Patrol { from, to }) => {
                let tgt = e.target.and_then(|id| ctx.get(id));
                match (tgt, &def.weapon) {
                    (Some(s), Some(w)) => {
                        if e.pos.distance(s.pos) - s.radius > w.range * 0.85 {
                            self.advance(e, s.pos);
                        }
                    }
                    _ => {
                        if self.advance(e, to) {
                            if e.pos.distance(to) < 120.0 {
                                // Reached this end: turn round.
                                if let Some(o) = e.orders.front_mut() {
                                    *o = Order::Patrol { from: to, to: from };
                                }
                                e.path.clear();
                                e.path_goal = None;
                                e.stuck = 0.0;
                                e.stuck_pos = e.pos;
                            } else {
                                // Cannot get there at all.
                                pop = true;
                            }
                        }
                    }
                }
            }
            Some(Order::Guard(id)) => match ctx.get(id) {
                Some(s) if s.team == e.team && s.alive => {
                    // Only chase what threatens the ward, not everything in sight.
                    let tgt = e.target.and_then(|t| ctx.get(t)).filter(|t| t.pos.distance(s.pos) < 320.0);
                    match (tgt, &def.weapon) {
                        (Some(t), Some(w)) => {
                            if e.pos.distance(t.pos) - t.radius > w.range * 0.85 {
                                self.advance(e, t.pos);
                            }
                        }
                        _ => {
                            if e.pos.distance(s.pos) > def.radius + s.radius + 45.0 {
                                self.advance(e, s.pos);
                            }
                        }
                    }
                }
                _ => pop = true,
            },
            Some(Order::Board(id)) => match ctx.get(id) {
                Some(s) if s.team == e.team && s.alive && s.complete && s.kind == Kind::Transport && s.cargo < TRANSPORT_CAPACITY => {
                    let gap = e.pos.distance(s.pos) - s.radius - def.radius;
                    // Looking for a route is costly, so a unit with none only retries now and then.
                    let retry = (self.tick + e.id as u64) % 15 == 0;
                    if gap <= 30.0 {
                        self.events.push(Event::Board { unit: e.id, transport: id });
                    } else if (e.path_goal.is_some() || retry) && self.advance(e, s.pos) {
                        // As close as the shore allows. Near enough: climb in.
                        // Otherwise wait here and call the barge over.
                        if gap <= 130.0 {
                            self.events.push(Event::Board { unit: e.id, transport: id });
                        } else if retry {
                            self.events.push(Event::Hail { transport: id, from: e.pos });
                        }
                    }
                }
                _ => pop = true,
            },
            Some(Order::Unload(p)) => {
                if self.advance(e, p) {
                    self.events.push(Event::Unload { transport: e.id });
                    pop = true;
                }
            }
            Some(Order::Attack(id)) => match (ctx.get(id), &def.weapon) {
                (Some(s), Some(w)) if Self::valid_target(e.team, s) && Self::can_hit(w, s) => {
                    if def.speed > 0.0 && e.pos.distance(s.pos) - s.radius > w.range * 0.9 {
                        self.advance(e, s.pos);
                    }
                }
                _ => {
                    pop = true;
                    e.target = None;
                }
            },
            Some(Order::Build { kind, tx, ty, id }) => {
                let bd = kind.def();
                let center = self.map.footprint_center(tx, ty, bd.size);
                let reach = def.build_range + bd.radius;
                match id {
                    None => {
                        if e.pos.distance(center) > reach {
                            pop = self.advance(e, center);
                        } else {
                            let same = |team: usize, k: Kind, tile: (i32, i32), complete: bool| {
                                team == e.team && k == kind && tile == (tx, ty) && !complete
                            };
                            let existing = ctx
                                .snaps
                                .iter()
                                .find(|s| same(s.team, s.kind, s.tile, s.complete))
                                .map(|s| s.id)
                                .or_else(|| self.spawned.iter().find(|s| same(s.team, s.kind, s.tile, s.complete)).map(|s| s.id));
                            let placed = existing.or_else(|| self.place_structure(kind, e.team, tx, ty, false));
                            match placed {
                                Some(new_id) => {
                                    if let Some(Order::Build { id: slot, .. }) = e.orders.front_mut() {
                                        *slot = Some(new_id);
                                    }
                                }
                                None => pop = true,
                            }
                        }
                    }
                    Some(bid) => match ctx.get(bid) {
                        None => {
                            // Either placed this very tick (not yet snapshotted) or destroyed.
                            if !self.spawned.iter().any(|s| s.id == bid) {
                                pop = true;
                            }
                        }
                        Some(s) if s.complete || !s.alive => pop = true,
                        Some(s) => {
                            if e.pos.distance(s.pos) > reach + 4.0 {
                                pop = self.advance(e, s.pos);
                            } else {
                                self.work(e, s, kind, false);
                            }
                        }
                    },
                }
            }
            Some(Order::Assist(id)) => match ctx.get(id) {
                Some(s) if s.team == e.team && s.alive && s.structure => {
                    let job = if !s.complete {
                        Some((s.kind, false))
                    } else if s.kind.is_factory() {
                        s.producing.map(|k| (k, true))
                    } else {
                        None
                    };
                    if !s.complete || s.kind.is_factory() {
                        if e.pos.distance(s.pos) > def.build_range + s.radius + 4.0 {
                            pop = self.advance(e, s.pos);
                        } else if let Some((k, produce)) = job {
                            self.work(e, s, k, produce);
                        }
                    } else {
                        pop = true;
                    }
                }
                _ => pop = true,
            },
            Some(Order::Reclaim(id)) => match self.wrecks.iter().find(|w| w.id == id).map(|w| w.pos) {
                None => pop = true,
                Some(wp) => {
                    if e.pos.distance(wp) > def.build_range {
                        pop = self.advance(e, wp);
                    } else {
                        e.working = Some(wp);
                        self.events.push(Event::Reclaim { team: e.team, wreck: id, amount: def.build_power * 1.5 * DT });
                    }
                }
            },
        }
        if pop {
            e.orders.pop_front();
            e.path.clear();
            e.path_goal = None;
            e.stuck = 0.0;
            e.stuck_pos = e.pos;
        }

        // Weapons.
        let mut aiming = false;
        if let (Some(w), Some(s)) = (&def.weapon, e.target.and_then(|id| ctx.get(id))) {
            if Self::valid_target(e.team, s) && Self::can_hit(w, s) {
                aiming = true;
                let dist = e.pos.distance(s.pos);
                let aim = if w.shot == Shot::Missile { s.pos } else { s.pos + s.vel * (dist / w.speed) };
                let to = aim - e.pos;
                let want = to.y.atan2(to.x);
                e.turret = turn_toward(e.turret, want, 6.0 * DT);
                let in_range = dist - s.radius <= w.range && dist >= w.min_range;
                if in_range && e.cooldown <= 0.0 && angle_diff(e.turret, want).abs() < 0.2 {
                    self.fire(e, w, s, aim);
                }
            }
        }
        if !aiming && def.speed > 0.0 {
            e.turret = turn_toward(e.turret, e.angle, 3.0 * DT);
        }

        // Keep mobile units from stacking.
        if def.speed > 0.0 {
            let mut push = Vec2::ZERO;
            for s in ctx.snaps {
                if s.id == e.id || s.structure || !s.alive || s.air != e.kind.is_air() {
                    continue;
                }
                let dv = e.pos - s.pos;
                // A little breathing room so sprites do not overlap.
                let r = (def.radius + s.radius) * 1.3;
                let d2 = dv.length_squared();
                if d2 >= r * r {
                    continue;
                }
                if d2 > 0.0001 {
                    let d = d2.sqrt();
                    push += dv / d * (r - d) * 0.5;
                } else {
                    push += dir(e.id as f32 * 2.4);
                }
            }
            if push != Vec2::ZERO {
                self.try_move(e, push.clamp_length_max(2.5));
            }
        }
        e.vel = (e.pos - old) / DT;
    }

    fn work(&mut self, e: &mut Entity, s: &Snap, kind: Kind, produce: bool) {
        let to = s.pos - e.pos;
        e.angle = turn_toward(e.angle, to.y.atan2(to.x), 4.0 * DT);
        e.working = Some(s.pos);
        self.events.push(Event::Work {
            team: e.team,
            target: s.id,
            kind,
            amount: e.kind.def().build_power * DT,
            produce,
        });
    }

    fn fire(&mut self, e: &mut Entity, w: &Weapon, s: &Snap, aim: Vec2) {
        let target = s.id;
        e.cooldown = w.reload;
        let def = e.kind.def();
        let muzzle = e.pos + dir(e.turret) * def.radius;
        if w.shot == Shot::Laser {
            // Light does not travel across the map in ticks: the hit is immediate.
            self.events.push(Event::Damage { target, amount: w.damage });
            if self.beams.len() < 400 {
                self.beams.push(Beam { from: muzzle, to: s.pos, team: e.team, age: 0.0, life: 0.1 + w.damage * 0.001 });
            }
            self.fx(s.pos, Fx::Spark, 0.15, 3.0 + w.damage * 0.04);
            self.sound(Sfx::ShotLaser, muzzle, e.team);
            return;
        }
        let (vel, life, dest) = match w.shot {
            Shot::Bullet => {
                let a = e.turret + self.rng.range(-w.spread, w.spread);
                (dir(a) * w.speed, w.range * 1.15 / w.speed, aim)
            }
            Shot::Shell => {
                let scatter = e.pos.distance(aim) * w.spread;
                let dest = aim + dir(self.rng.range(0.0, std::f32::consts::TAU)) * self.rng.range(0.0, scatter);
                let t = (muzzle.distance(dest) / w.speed).max(0.1);
                ((dest - muzzle) / t, t, dest)
            }
            Shot::Missile => {
                let a = e.turret + self.rng.range(-w.spread, w.spread);
                (dir(a) * w.speed, w.range * 1.6 / w.speed, aim)
            }
            Shot::Laser => return,
        };
        self.projectiles.push(Projectile {
            pos: muzzle,
            vel,
            team: e.team,
            damage: w.damage,
            splash: w.splash,
            shot: w.shot,
            target: Some(target),
            dest,
            life,
            total: life,
            air: s.air,
        });
        self.fx(muzzle, Fx::Flash, 0.08, 5.0 + w.damage * 0.08);
        let sfx = match w.shot {
            Shot::Bullet if w.damage >= 20.0 => Sfx::ShotHeavy,
            Shot::Bullet => Sfx::ShotLight,
            Shot::Shell => Sfx::ShotArtillery,
            Shot::Missile => Sfx::ShotRocket,
            Shot::Laser => Sfx::ShotLaser,
        };
        self.sound(sfx, muzzle, e.team);
    }

    fn fx(&mut self, pos: Vec2, kind: Fx, life: f32, size: f32) {
        if self.effects.len() < 800 {
            self.effects.push(Effect { pos, kind, age: 0.0, life, size });
        }
    }

    /// Moves along a path toward goal. Returns true when the unit has arrived
    /// or cannot get any closer.
    fn advance(&mut self, e: &mut Entity, goal: Vec2) -> bool {
        let def = e.kind.def();
        if def.speed <= 0.0 {
            return true;
        }
        if e.path_goal.map_or(true, |g| g.distance(goal) > 40.0) {
            match self.map.find_path_for(def.domain, e.pos, goal) {
                Some(p) => {
                    e.path = p.into();
                    e.path_goal = Some(goal);
                    e.stuck = 0.0;
                    e.stuck_pos = e.pos;
                }
                None => return true,
            }
        }
        while e.path.len() >= 2 && self.map.line_clear_for(def.domain, e.pos, e.path[1], def.radius * 0.8) {
            e.path.pop_front();
        }
        let (Some(&wp), Some(&end)) = (e.path.front(), e.path.back()) else {
            return true;
        };
        let to = wp - e.pos;
        let d = to.length();
        let last = e.path.len() == 1;
        if d < if last { 4.0 } else { 12.0 } {
            e.path.pop_front();
            return last;
        }
        let heading = to / d;
        e.angle = turn_toward(e.angle, heading.y.atan2(heading.x), 7.0 * DT);
        self.try_move(e, heading * (def.speed * DT).min(d));

        // Stuck = lingering inside a small circle. Near the goal that means a
        // crowd got there first; elsewhere it means the path is obstructed.
        e.stuck += DT;
        if e.pos.distance(e.stuck_pos) > 10.0 {
            e.stuck_pos = e.pos;
            e.stuck = 0.0;
        }
        if e.stuck > 0.8 && e.pos.distance(end) < 90.0 {
            return true;
        }
        if e.stuck > 2.5 {
            e.path_goal = None;
            e.stuck = 0.0;
            e.stuck_pos = e.pos + vec2(100.0, 0.0);
            if e.stuck_pos.x.is_nan() {
                return true;
            }
        }
        false
    }

    fn try_move(&self, e: &mut Entity, d: Vec2) {
        let dom = e.kind.def().domain;
        let ok = |p: Vec2| self.map.passable_world_for(dom, p);
        // A unit that somehow stands on forbidden ground may always leave it.
        let free = !ok(e.pos);
        let n = e.pos + d;
        if free || ok(n) {
            e.pos = n;
        } else if ok(e.pos + vec2(d.x, 0.0)) {
            e.pos.x += d.x;
        } else if ok(e.pos + vec2(0.0, d.y)) {
            e.pos.y += d.y;
        }
        let s = self.map.size_px();
        e.pos = e.pos.clamp(vec2(2.0, 2.0), s - vec2(2.0, 2.0));
    }

    fn update_projectiles(&mut self, ctx: &Ctx) {
        let mut projs = std::mem::take(&mut self.projectiles);
        projs.retain_mut(|p| self.step_projectile(p, ctx));
        self.projectiles = projs;
    }

    /// Returns false when the projectile is spent.
    fn step_projectile(&mut self, p: &mut Projectile, ctx: &Ctx) -> bool {
        p.life -= DT;
        match p.shot {
            Shot::Bullet => {
                p.pos += p.vel * DT;
                for s in ctx.snaps {
                    if s.foe[p.team] && s.alive && s.air == p.air && p.pos.distance(s.pos) < s.radius {
                        self.events.push(Event::Damage { target: s.id, amount: p.damage });
                        self.fx(p.pos, Fx::Spark, 0.15, 4.0);
                        self.sound(Sfx::Hit, p.pos, p.team);
                        return false;
                    }
                }
                p.life > 0.0
            }
            Shot::Shell => {
                p.pos += p.vel * DT;
                if p.life <= 0.0 {
                    self.explode(p.dest, p.team, p.damage, p.splash, p.air, ctx);
                    return false;
                }
                true
            }
            Shot::Missile => {
                if let Some(s) = p.target.and_then(|id| ctx.get(id)).filter(|s| s.alive) {
                    let to = s.pos - p.pos;
                    let speed = p.vel.length();
                    let cur = p.vel.y.atan2(p.vel.x);
                    p.vel = dir(turn_toward(cur, to.y.atan2(to.x), 3.5 * DT)) * speed;
                }
                p.pos += p.vel * DT;
                if (self.tick + p.pos.x as u64) % 2 == 0 {
                    self.fx(p.pos, Fx::Smoke, 0.5, 3.0);
                }
                let hit = ctx
                    .snaps
                    .iter()
                    .any(|s| s.foe[p.team] && s.alive && s.air == p.air && p.pos.distance(s.pos) < s.radius + 2.0);
                if hit || p.life <= 0.0 {
                    self.explode(p.pos, p.team, p.damage, p.splash, p.air, ctx);
                    return false;
                }
                true
            }
            Shot::Laser => false,
        }
    }

    /// Counts down Orbital Lance strikes and lands the ones that are due.
    fn update_strikes(&mut self) {
        let mut landed = vec![];
        self.strikes.retain_mut(|s| {
            s.timer -= DT;
            if s.timer <= 0.0 {
                landed.push((s.pos, s.team));
            }
            s.timer > 0.0
        });
        for (pos, team) in landed {
            let foe: [bool; MAX_TEAMS] = std::array::from_fn(|t| !self.allied(t, team));
            for e in self.entities.iter().filter(|e| foe[e.team]) {
                let d = (pos.distance(e.pos) - e.kind.def().radius).max(0.0);
                if d <= LANCE_RADIUS {
                    self.events.push(Event::Damage { target: e.id, amount: LANCE_DAMAGE * (1.0 - 0.5 * d / LANCE_RADIUS) });
                }
            }
            self.beams.push(Beam { from: pos - vec2(0.0, 1400.0), to: pos, team, age: 0.0, life: 0.8 });
            self.fx(pos, Fx::Explosion, 0.9, LANCE_RADIUS);
            self.fx(pos, Fx::Smoke, 2.5, LANCE_RADIUS * 0.6);
            self.sound(Sfx::BigExplosion, pos, team);
        }
    }

    fn explode(&mut self, pos: Vec2, team: usize, damage: f32, splash: f32, air: bool, ctx: &Ctx) {
        for s in ctx.snaps {
            if !s.foe[team] || !s.alive || s.air != air {
                continue;
            }
            let d = (pos.distance(s.pos) - s.radius).max(0.0);
            if d <= splash {
                let amount = damage * (1.0 - 0.6 * d / splash.max(1.0));
                self.events.push(Event::Damage { target: s.id, amount });
            }
        }
        self.fx(pos, Fx::Explosion, 0.35, splash.max(10.0));
        self.sound(Sfx::Explosion, pos, team);
    }

    fn apply_events(&mut self) {
        let events = std::mem::take(&mut self.events);

        // Everyone who wants to spend this tick shares the same shortfall.
        let mut need = [(0.0f32, 0.0f32); MAX_TEAMS];
        for ev in &events {
            if let Event::Work { team, kind, amount, .. } = ev {
                let d = kind.def();
                let f = amount / d.build_time;
                need[*team].0 += d.cost_m * f;
                need[*team].1 += d.cost_e * f;
            }
        }
        let mut ratio = [1.0f32; MAX_TEAMS];
        for t in 0..self.teams.len() {
            let ts = &mut self.teams[t];
            let rm = if need[t].0 > 0.0 { (ts.metal / need[t].0).min(1.0) } else { 1.0 };
            let re = if need[t].1 > 0.0 { (ts.energy / need[t].1).min(1.0) } else { 1.0 };
            let r = rm.min(re).max(0.0);
            ratio[t] = r;
            ts.metal = (ts.metal - need[t].0 * r).max(0.0);
            ts.energy = (ts.energy - need[t].1 * r).max(0.0);
            ts.usage_m += (need[t].0 * r / DT - ts.usage_m) * 0.08;
            ts.usage_e += (need[t].1 * r / DT - ts.usage_e) * 0.08;
            ts.stall = r;
        }

        let index: HashMap<u32, usize> = self.entities.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
        let mut finished = vec![];
        let mut boards = vec![];
        let mut unloads = vec![];
        for ev in events {
            match ev {
                Event::Work { team, target, kind, amount, produce } => {
                    let Some(&i) = index.get(&target) else { continue };
                    let d = kind.def();
                    let f = amount / d.build_time * ratio[team];
                    let e = &mut self.entities[i];
                    if produce {
                        if e.queue.front() == Some(&kind) {
                            e.prod += f;
                        }
                    } else if !e.complete {
                        e.progress += f;
                        e.hp = (e.hp + d.hp * f).min(d.hp);
                        if e.progress >= 1.0 {
                            e.progress = 1.0;
                            e.complete = true;
                            finished.push((e.pos, e.team, e.kind));
                        }
                    }
                }
                Event::Damage { target, amount } => {
                    if let Some(&i) = index.get(&target) {
                        let e = &mut self.entities[i];
                        e.hp -= amount;
                        if self.alerts.len() < 16 {
                            self.alerts.push((e.team, e.pos));
                        }
                    }
                }
                Event::Board { unit, transport } => boards.push((unit, transport)),
                Event::Unload { transport } => unloads.push(transport),
                Event::Hail { transport, from } => {
                    let Some(&i) = index.get(&transport) else { continue };
                    if self.entities[i].orders.is_empty() {
                        if let Some(stop) = self.map.water_landing(self.entities[i].pos, from) {
                            if stop.distance(self.entities[i].pos) > 20.0 {
                                self.entities[i].orders.push_back(Order::Move(stop));
                            }
                        }
                    }
                }
                Event::Reclaim { team, wreck, amount } => {
                    if let Some(w) = self.wrecks.iter_mut().find(|w| w.id == wreck) {
                        let a = amount.min(w.metal);
                        w.metal -= a;
                        let ts = &mut self.teams[team];
                        ts.metal = (ts.metal + a).min(ts.cap_m);
                    }
                }
            }
        }
        self.wrecks.retain(|w| w.metal > 0.01);
        for (unit, transport) in boards {
            let room = self
                .entities
                .iter()
                .any(|t| t.id == transport && t.hp > 0.0 && t.kind == Kind::Transport && t.cargo.len() < TRANSPORT_CAPACITY);
            let Some(i) = self.entities.iter().position(|e| e.id == unit && e.hp > 0.0).filter(|_| room) else { continue };
            let mut e = self.entities.remove(i);
            e.orders.clear();
            e.path.clear();
            e.path_goal = None;
            e.target = None;
            e.vel = Vec2::ZERO;
            if let Some(t) = self.entities.iter_mut().find(|t| t.id == transport) {
                t.cargo.push(e);
            }
        }
        for transport in unloads {
            let Some(i) = self.entities.iter().position(|e| e.id == transport) else { continue };
            if self.entities[i].cargo.is_empty() {
                continue;
            }
            // Dry ground within a few tiles of the hull, nearest first.
            let (from, c) = (self.entities[i].pos, self.map.tile_of(self.entities[i].pos));
            let mut spots = vec![];
            for dy in -4..=4 {
                for dx in -4..=4 {
                    if self.map.passable(c.0 + dx, c.1 + dy) {
                        spots.push(self.map.center((c.0 + dx, c.1 + dy)));
                    }
                }
            }
            if spots.is_empty() {
                continue;
            }
            spots.sort_by(|a, b| a.distance(from).total_cmp(&b.distance(from)));
            let team = self.entities[i].team;
            let cargo = std::mem::take(&mut self.entities[i].cargo);
            for (n, mut e) in cargo.into_iter().enumerate() {
                e.pos = spots[n % spots.len()];
                e.stuck = 0.0;
                e.stuck_pos = e.pos;
                self.entities.push(e);
            }
            self.sound(Sfx::UnitReady, from, team);
        }
        for (pos, team, kind) in finished {
            if kind == Kind::Lab {
                self.teams[team].upgraded = true;
            }
            self.sound(Sfx::BuildDone, pos, team);
        }

        // Finished factory jobs roll out.
        let mut done = vec![];
        for e in self.entities.iter_mut() {
            if e.kind.is_factory() && e.prod >= 1.0 {
                e.prod = 0.0;
                if let Some(k) = e.queue.pop_front() {
                    done.push((k, e.team, e.tile, e.rally, e.pos));
                }
            }
        }
        for (k, team, tile, rally, center) in done {
            // Vehicles roll out below the building, ships slide into the nearest
            // open water, aircraft lift off from the pad.
            let dom = k.def().domain;
            let (pos, default_dest) = if dom == Domain::Air {
                (center, Some(center + vec2(0.0, 80.0)))
            } else {
                let exit = self.map.nearest_passable_for(dom, tile.0 + 1, tile.1 + 3, 6).unwrap_or((tile.0 + 1, tile.1 + 3));
                let onward = self.map.nearest_passable_for(dom, exit.0, exit.1 + 2, 4).map(|t| self.map.center(t));
                (self.map.center(exit), onward)
            };
            let id = self.spawn(k, team, pos);
            self.sound(Sfx::UnitReady, pos, team);
            let dest = rally.or(default_dest);
            if let (Some(d), Some(e)) = (dest, self.entities.iter_mut().find(|e| e.id == id)) {
                e.orders.push_back(Order::Move(d));
            }
        }
    }

    /// Takes a side out of the match: everything it owns blows up, and when
    /// only one side is left, that side has won.
    pub fn defeat(&mut self, team: usize) {
        if team >= self.teams.len() || !self.teams[team].alive || self.winner.is_some() {
            return;
        }
        self.teams[team].alive = false;
        for e in self.entities.iter_mut().filter(|e| e.team == team) {
            e.hp = 0.0;
        }
        // Over once everyone still standing is on the same team.
        let alive: Vec<usize> = (0..self.teams.len()).filter(|t| self.teams[*t].alive).collect();
        if let Some(&first) = alive.first() {
            if alive.iter().all(|t| self.allied(*t, first)) {
                self.winner = Some(first);
            }
        }
    }

    /// Removes the dead, leaving wrecks; a side whose Overseer dies is out.
    fn reap(&mut self) {
        let mut dead = vec![];
        let mut lost_at_sea = None;
        self.entities.retain(|e| {
            if e.hp > 0.0 {
                return true;
            }
            dead.push((e.kind, e.team, e.pos, e.tile, e.progress, e.angle));
            // Whatever a sinking barge carries goes down with it.
            if e.cargo.iter().any(|c| c.kind == Kind::Commander) {
                lost_at_sea = Some(e.team);
            }
            false
        });
        if let Some(team) = lost_at_sea {
            self.defeat(team);
        }
        for (kind, team, pos, tile, progress, angle) in dead {
            let d = kind.def();
            if d.size > 0 {
                self.map.set_occupied(tile.0, tile.1, d.size, false);
            }
            if kind == Kind::Commander {
                self.defeat(team);
                self.fx(pos, Fx::Explosion, 1.2, 160.0);
            } else {
                let metal = d.cost_m * 0.5 * progress;
                // Aircraft burn up and ships sink; only wrecks on dry land remain.
                let t = self.map.tile_of(pos);
                let on_land = d.domain == Domain::Land && self.map.terrain_at(t.0, t.1) == Terrain::Grass;
                if metal >= 1.0 && on_land {
                    let id = self.next_id;
                    self.next_id += 1;
                    self.wrecks.push(Wreck { id, kind, team, angle, pos, metal, radius: d.radius * 0.8 });
                }
            }
            self.fx(pos, Fx::Explosion, 0.5, d.radius * 2.2);
            let big = d.size > 0 || kind == Kind::Commander;
            self.sound(if big { Sfx::BigExplosion } else { Sfx::Explosion }, pos, team);
        }
    }

    fn update_fog(&mut self) {
        let (w, h) = (self.map.w, self.map.h);
        for t in 0..self.teams.len() {
            let ts = &mut self.teams[t];
            for v in ts.fog.iter_mut() {
                if *v == 2 {
                    *v = 1;
                }
            }
            ts.radars.clear();
        }
        for e in &self.entities {
            let d = e.kind.def();
            let ts = &mut self.teams[e.team];
            if e.complete && d.radar > 0.0 {
                ts.radars.push((e.pos, d.radar));
            }
            let r = d.sight / TILE;
            let (cx, cy) = (e.pos.x / TILE, e.pos.y / TILE);
            let ri = r.ceil() as i32;
            let (tx, ty) = (cx.floor() as i32, cy.floor() as i32);
            for y in (ty - ri).max(0)..=(ty + ri).min(h - 1) {
                for x in (tx - ri).max(0)..=(tx + ri).min(w - 1) {
                    let dx = x as f32 + 0.5 - cx;
                    let dy = y as f32 + 0.5 - cy;
                    if dx * dx + dy * dy <= r * r {
                        ts.fog[(y * w + x) as usize] = 2;
                    }
                }
            }
        }
        self.share_fog();
    }

    /// Team-mates see what each other see (and remember what each other explored).
    fn share_fog(&mut self) {
        for a in 0..self.teams.len() {
            for b in a + 1..self.teams.len() {
                if self.teams[a].ally != self.teams[b].ally {
                    continue;
                }
                let (head, tail) = self.teams.split_at_mut(b);
                let (ta, tb) = (&mut head[a], &mut tail[0]);
                for (x, y) in ta.fog.iter_mut().zip(tb.fog.iter_mut()) {
                    let m = (*x).max(*y);
                    *x = m;
                    *y = m;
                }
                let both: Vec<(Vec2, f32)> = ta.radars.iter().chain(tb.radars.iter()).copied().collect();
                ta.radars = both.clone();
                tb.radars = both;
            }
        }
    }

    fn update_visibility(&mut self) {
        let w = self.map.w;
        for e in self.entities.iter_mut() {
            let t = self.map.tile_of(e.pos);
            let i = (t.1.clamp(0, self.map.h - 1) * w + t.0.clamp(0, w - 1)) as usize;
            for team in 0..self.teams.len() {
                e.seen[team] = team == e.team || self.teams[team].fog[i] == 2;
                e.radar[team] = self.teams[team].radars.iter().any(|(p, r)| p.distance(e.pos) <= *r);
            }
        }
    }

    fn update_effects(&mut self) {
        for f in self.effects.iter_mut() {
            f.age += DT;
        }
        for b in self.beams.iter_mut() {
            b.age += DT;
        }
        self.beams.retain(|b| b.age < b.life);
        self.effects.retain(|f| f.age < f.life);
    }

    /// Fog state of the tile under a world position for a team.
    pub fn fog_at(&self, team: usize, p: Vec2) -> u8 {
        let t = self.map.tile_of(p);
        if !self.map.in_bounds(t.0, t.1) {
            return 0;
        }
        self.teams[team].fog[(t.1 * self.map.w + t.0) as usize]
    }
}
