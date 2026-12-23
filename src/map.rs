//! Tile map: terrain generation, occupancy, placement rules and pathfinding.
use crate::defs::{Domain, Kind};
use crate::rng::Rng;
use macroquad::math::{vec2, Vec2};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub const TILE: f32 = 32.0;
pub const MAP_SIZE: i32 = 96;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Terrain {
    Grass,
    Rock,
    Water,
}

/// The overall shape of the battlefield.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum MapKind {
    /// Mostly land with scattered ponds.
    #[default]
    Continent,
    /// A wide waterway running from one base to the other.
    Channel,
    /// A sea in the middle; armies go round, fleets go across.
    InlandSea,
    /// Every base on its own island: nothing crosses without a ship or wings.
    Islands,
}

impl MapKind {
    pub const ALL: [MapKind; 4] = [MapKind::Continent, MapKind::Channel, MapKind::InlandSea, MapKind::Islands];

    pub fn name(self) -> &'static str {
        match self {
            MapKind::Continent => "Continent",
            MapKind::Channel => "Channel",
            MapKind::InlandSea => "Inland Sea",
            MapKind::Islands => "Islands",
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Map {
    pub kind: MapKind,
    pub w: i32,
    pub h: i32,
    pub terrain: Vec<Terrain>,
    /// Tiles covered by a structure.
    pub occupied: Vec<bool>,
    pub metal: Vec<(i32, i32)>,
    /// Where each side begins. A two-sided map uses the first two (opposite
    /// corners); a four-cornered map can seat up to four.
    pub starts: [(i32, i32); 4],
    /// Built the same from all four corners, so up to four sides get equal ground.
    pub four_way: bool,
    /// Height noise in 0..1, kept for rendering variation.
    pub shade: Vec<f32>,
}

fn lattice(rng: &mut Rng, n: usize) -> Vec<f32> {
    (0..n * n).map(|_| rng.f32()).collect()
}

fn sample(l: &[f32], n: usize, x: f32, y: f32) -> f32 {
    let x0 = (x.floor() as usize).min(n - 2);
    let y0 = (y.floor() as usize).min(n - 2);
    let fx = (x - x0 as f32).clamp(0.0, 1.0);
    let fy = (y - y0 as f32).clamp(0.0, 1.0);
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let a = l[y0 * n + x0];
    let b = l[y0 * n + x0 + 1];
    let c = l[(y0 + 1) * n + x0];
    let d = l[(y0 + 1) * n + x0 + 1];
    (a + (b - a) * sx) * (1.0 - sy) + (c + (d - c) * sx) * sy
}

impl Map {
    /// Generates a point-mirrored map; retries with a derived seed until the
    /// two start positions are connected by land (on Islands: until they are
    /// not, and each has a deposit-bearing island of its own).
    pub fn generate(seed: u64) -> Map {
        Self::generate_kind(seed, MapKind::Continent)
    }

    /// A two-sided map: the same ground for both, mirrored through the centre.
    pub fn generate_kind(seed: u64, kind: MapKind) -> Map {
        Self::generate_for(seed, kind, false)
    }

    /// "four_way" maps are the same from every corner and seat up to four sides.
    pub fn generate_for(seed: u64, kind: MapKind, four_way: bool) -> Map {
        let mut s = seed;
        loop {
            let m = Self::try_generate(s, kind, four_way);
            let at = |i: usize| m.center(m.starts[i]);
            let linked = m.find_path(at(0), at(1)).is_some();
            // On a four-way map the neighbouring corner matters as much as the opposite one.
            let linked_side = four_way && m.find_path(at(0), at(2)).is_some();
            let ok = if kind == MapKind::Islands {
                let regions = m.land_regions();
                let home = regions[(m.starts[0].1 * m.w + m.starts[0].0) as usize];
                let deposits = m.metal.iter().filter(|t| regions[(t.1 * m.w + t.0) as usize] == home).count();
                !linked && !linked_side && deposits >= if four_way { 5 } else { 6 }
            } else {
                linked && (linked_side || !four_way)
            };
            if ok {
                return m;
            }
            s = s.wrapping_add(7919);
        }
    }

    fn try_generate(seed: u64, kind: MapKind, four_way: bool) -> Map {
        let mut rng = Rng::new(seed);
        let (w, h) = (MAP_SIZE, MAP_SIZE);
        let (n1, n2) = (10usize, 21usize);
        let l1 = lattice(&mut rng, n1);
        let l2 = lattice(&mut rng, n2);
        let mut terrain = vec![Terrain::Grass; (w * h) as usize];
        let mut shade = vec![0.0; (w * h) as usize];
        let starts = [(10, h - 11), (w - 11, 10), (10, 10), (w - 11, h - 11)];
        let seats = if four_way { 4 } else { 2 };
        for y in 0..h {
            for x in 0..w {
                // Mirror through the centre so both sides get the same ground.
                // (Four-way maps fold every corner onto the top-left one instead.)
                let (sx, sy) = if four_way {
                    (x.min(w - 1 - x), y.min(h - 1 - y))
                } else if (y, x) > (h - 1 - y, w - 1 - x) {
                    (w - 1 - x, h - 1 - y)
                } else {
                    (x, y)
                };
                let a = sample(&l1, n1, sx as f32 / w as f32 * (n1 - 1) as f32, sy as f32 / h as f32 * (n1 - 1) as f32);
                let b = sample(&l2, n2, sx as f32 / w as f32 * (n2 - 1) as f32, sy as f32 / h as f32 * (n2 - 1) as f32);
                let v = a * 0.7 + b * 0.3;
                let i = (y * w + x) as usize;
                shade[i] = v;
                terrain[i] = if v < 0.30 {
                    Terrain::Water
                } else if v > 0.71 {
                    Terrain::Rock
                } else {
                    Terrain::Grass
                };
                // Position relative to the centre: along the line joining the two
                // bases, and across it (in tiles).
                let (cx, cy) = (sx as f32 - (w - 1) as f32 / 2.0, sy as f32 - (h - 1) as f32 / 2.0);
                let (along, across) = if four_way { ((cx + cy) * 0.7071, (cx - cy) * 0.7071) } else { ((cx - cy) * 0.7071, (cx + cy) * 0.7071) };
                let big_water = match kind {
                    MapKind::Continent | MapKind::Islands => false,
                    MapKind::Channel => along.abs() < 50.0 && (across + (b - 0.5) * 8.0).abs() < 4.5,
                    MapKind::InlandSea => (along / 38.0).powi(2) + (across / 21.0).powi(2) + (b - 0.5) * 0.5 < 1.0,
                };
                if big_water {
                    terrain[i] = Terrain::Water;
                }
                if kind == MapKind::Islands {
                    // Land only inside a few ragged blobs (given for the mirrored
                    // half): the enemy's home island, the middle one, a corner one.
                    let mid = (w - 1) as f32 / 2.0;
                    let blobs = if four_way {
                        // A home island in the corner, the middle one, an islet on each edge.
                        [(11.0, 11.0, 19.0), (mid, mid, 12.0), (mid, 9.0, 8.5), (9.0, mid, 8.5)]
                    } else {
                        [(w as f32 - 11.0, 10.0, 21.0), (mid, mid, 13.0), (13.0, 13.0, 12.5), (13.0, 13.0, 12.5)]
                    };
                    let inside = blobs.iter().any(|&(bx, by, r)| {
                        let d = ((sx as f32 - bx).powi(2) + (sy as f32 - by).powi(2)).sqrt();
                        d / r + (b - 0.5) * 0.4 < 1.0
                    });
                    if !inside {
                        terrain[i] = Terrain::Water;
                    }
                }
            }
        }
        for &(sx, sy) in &starts[..seats] {
            for y in sy - 8..=sy + 8 {
                for x in sx - 8..=sx + 8 {
                    if x >= 0 && y >= 0 && x < w && y < h && (x - sx).pow(2) + (y - sy).pow(2) <= 64 {
                        terrain[(y * w + x) as usize] = Terrain::Grass;
                    }
                }
            }
        }
        if kind != MapKind::Continent {
            // Keep only the largest body of water, so every shipyard opens onto
            // the same sea; stray ponds become meadow.
            let n = (w * h) as usize;
            let mut body = vec![0u32; n];
            let mut sizes = vec![0usize];
            for start in 0..n {
                if terrain[start] != Terrain::Water || body[start] != 0 {
                    continue;
                }
                let id = sizes.len() as u32;
                let mut stack = vec![start];
                body[start] = id;
                let mut size = 0;
                while let Some(i) = stack.pop() {
                    size += 1;
                    let (x, y) = (i as i32 % w, i as i32 / w);
                    for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                        if nx < 0 || ny < 0 || nx >= w || ny >= h {
                            continue;
                        }
                        let j = (ny * w + nx) as usize;
                        if terrain[j] == Terrain::Water && body[j] == 0 {
                            body[j] = id;
                            stack.push(j);
                        }
                    }
                }
                sizes.push(size);
            }
            let largest = (1..sizes.len()).max_by_key(|i| sizes[*i]).unwrap_or(0) as u32;
            for i in 0..n {
                if terrain[i] == Terrain::Water && body[i] != largest {
                    terrain[i] = Terrain::Grass;
                }
            }
        }
        let mut map = Map { kind, w, h, terrain, occupied: vec![false; (w * h) as usize], metal: vec![], starts, four_way, shade };
        // Every deposit has a twin for each side.
        let twins = |(x, y): (i32, i32)| -> Vec<(i32, i32)> {
            if four_way {
                vec![(x, y), (w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)]
            } else {
                vec![(x, y), (w - 1 - x, h - 1 - y)]
            }
        };
        for (dx, dy) in [(5, -2), (-4, -4), (3, 5)] {
            map.metal.extend(twins((starts[0].0 + dx, starts[0].1 + dy)));
        }
        let wanted = map.metal.len() + 28;
        let mut tries = 0;
        while map.metal.len() < wanted && tries < 4000 {
            tries += 1;
            let t = (2 + rng.below(w as u32 - 4) as i32, 2 + rng.below(h as u32 - 4) as i32);
            let open = (-1..=1).all(|dy| (-1..=1).all(|dx| map.terrain_at(t.0 + dx, t.1 + dy) == Terrain::Grass));
            let far = |a: (i32, i32), b: (i32, i32), d: i32| (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2) >= d * d;
            let set = twins(t);
            if !open
                || !map.metal.iter().all(|&m| far(m, t, 7))
                || !set[1..].iter().all(|&o| far(o, t, 7))
                || !starts[..seats].iter().all(|&s| far(s, t, 11))
            {
                continue;
            }
            map.metal.extend(set);
        }
        map
    }

    /// Labels every grass tile with the landmass it belongs to (1, 2, ...);
    /// everything else is 0. Structures are ignored: they come and go.
    pub fn land_regions(&self) -> Vec<u16> {
        let n = (self.w * self.h) as usize;
        let mut region = vec![0u16; n];
        let mut next = 0u16;
        for start in 0..n {
            if self.terrain[start] != Terrain::Grass || region[start] != 0 {
                continue;
            }
            next += 1;
            region[start] = next;
            let mut stack = vec![start];
            while let Some(i) = stack.pop() {
                let (x, y) = (i as i32 % self.w, i as i32 / self.w);
                for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                    if !self.in_bounds(nx, ny) {
                        continue;
                    }
                    let j = (ny * self.w + nx) as usize;
                    if self.terrain[j] == Terrain::Grass && region[j] == 0 {
                        region[j] = next;
                        stack.push(j);
                    }
                }
            }
        }
        region
    }

    /// Where a ship at "from" should stop to put troops ashore near "target":
    /// the open water it can actually sail to that lies closest to the target.
    pub fn water_landing(&self, from: Vec2, target: Vec2) -> Option<Vec2> {
        let f = self.tile_of(from);
        let s = if self.passable_for(Domain::Water, f.0, f.1) { f } else { self.nearest_passable_for(Domain::Water, f.0, f.1, 3)? };
        let goal = self.tile_of(target);
        let mut seen = vec![false; (self.w * self.h) as usize];
        seen[self.idx(s.0, s.1)] = true;
        let mut stack = vec![s];
        let mut best = (i32::MAX, s);
        while let Some((x, y)) = stack.pop() {
            let d = (x - goal.0).pow(2) + (y - goal.1).pow(2);
            if (d, (y, x)) < (best.0, (best.1 .1, best.1 .0)) {
                best = (d, (x, y));
            }
            for (nx, ny) in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                if self.passable_for(Domain::Water, nx, ny) && !seen[self.idx(nx, ny)] {
                    seen[self.idx(nx, ny)] = true;
                    stack.push((nx, ny));
                }
            }
        }
        Some(self.center(best.1))
    }

    pub fn in_bounds(&self, tx: i32, ty: i32) -> bool {
        tx >= 0 && ty >= 0 && tx < self.w && ty < self.h
    }

    fn idx(&self, tx: i32, ty: i32) -> usize {
        (ty * self.w + tx) as usize
    }

    /// Out-of-bounds counts as rock.
    pub fn terrain_at(&self, tx: i32, ty: i32) -> Terrain {
        if self.in_bounds(tx, ty) { self.terrain[self.idx(tx, ty)] } else { Terrain::Rock }
    }

    pub fn is_occupied(&self, tx: i32, ty: i32) -> bool {
        self.in_bounds(tx, ty) && self.occupied[self.idx(tx, ty)]
    }

    pub fn passable(&self, tx: i32, ty: i32) -> bool {
        self.in_bounds(tx, ty) && self.terrain[self.idx(tx, ty)] == Terrain::Grass && !self.occupied[self.idx(tx, ty)]
    }

    /// Whether a unit of the given domain may stand on a tile.
    pub fn passable_for(&self, dom: Domain, tx: i32, ty: i32) -> bool {
        match dom {
            Domain::Land => self.passable(tx, ty),
            Domain::Water => {
                self.in_bounds(tx, ty) && self.terrain[self.idx(tx, ty)] == Terrain::Water && !self.occupied[self.idx(tx, ty)]
            }
            Domain::Air => self.in_bounds(tx, ty),
        }
    }

    pub fn passable_world_for(&self, dom: Domain, p: Vec2) -> bool {
        let t = self.tile_of(p);
        self.passable_for(dom, t.0, t.1)
    }

    pub fn tile_of(&self, p: Vec2) -> (i32, i32) {
        ((p.x / TILE).floor() as i32, (p.y / TILE).floor() as i32)
    }

    pub fn center(&self, t: (i32, i32)) -> Vec2 {
        vec2((t.0 as f32 + 0.5) * TILE, (t.1 as f32 + 0.5) * TILE)
    }

    pub fn footprint_center(&self, tx: i32, ty: i32, size: i32) -> Vec2 {
        vec2((tx as f32 + size as f32 / 2.0) * TILE, (ty as f32 + size as f32 / 2.0) * TILE)
    }

    pub fn passable_world(&self, p: Vec2) -> bool {
        let t = self.tile_of(p);
        self.passable(t.0, t.1)
    }

    pub fn size_px(&self) -> Vec2 {
        vec2(self.w as f32 * TILE, self.h as f32 * TILE)
    }

    pub fn is_metal(&self, tx: i32, ty: i32) -> bool {
        self.metal.contains(&(tx, ty))
    }

    /// Whether a structure of `kind` may be placed with its top-left tile at (tx, ty).
    pub fn can_place(&self, kind: Kind, tx: i32, ty: i32) -> bool {
        let size = kind.def().size;
        if size <= 0 {
            return false;
        }
        if kind == Kind::Shipyard {
            // Floats on open water, but must touch the shore so builders can reach it.
            let all_water = (ty..ty + size).all(|y| (tx..tx + size).all(|x| self.passable_for(Domain::Water, x, y)));
            let shore = (ty - 1..=ty + size)
                .any(|y| (tx - 1..=tx + size).any(|x| self.terrain_at(x, y) == Terrain::Grass && self.in_bounds(x, y)));
            return all_water && shore;
        }
        for y in ty..ty + size {
            for x in tx..tx + size {
                if !self.passable(x, y) {
                    return false;
                }
                if self.is_metal(x, y) != (kind == Kind::Extractor) {
                    return false;
                }
            }
        }
        true
    }

    /// Open, deposit-free ground for a `size` footprint plus a margin of free tiles.
    pub fn area_free(&self, tx: i32, ty: i32, size: i32, margin: i32) -> bool {
        for y in ty - margin..ty + size + margin {
            for x in tx - margin..tx + size + margin {
                if !self.passable(x, y) || self.is_metal(x, y) {
                    return false;
                }
            }
        }
        true
    }

    pub fn set_occupied(&mut self, tx: i32, ty: i32, size: i32, value: bool) {
        for y in ty..ty + size {
            for x in tx..tx + size {
                if self.in_bounds(x, y) {
                    let i = self.idx(x, y);
                    self.occupied[i] = value;
                }
            }
        }
    }

    pub fn nearest_passable(&self, tx: i32, ty: i32, max_r: i32) -> Option<(i32, i32)> {
        self.nearest_passable_for(Domain::Land, tx, ty, max_r)
    }

    /// Closest passable tile within `max_r` rings of (tx, ty).
    pub fn nearest_passable_for(&self, dom: Domain, tx: i32, ty: i32, max_r: i32) -> Option<(i32, i32)> {
        for r in 0..=max_r {
            let mut best: Option<((i32, i32), i32)> = None;
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dy.abs()) != r {
                        continue;
                    }
                    let t = (tx + dx, ty + dy);
                    let d = dx * dx + dy * dy;
                    if self.passable_for(dom, t.0, t.1) && best.map_or(true, |b| d < b.1) {
                        best = Some((t, d));
                    }
                }
            }
            if let Some((t, _)) = best {
                return Some(t);
            }
        }
        None
    }

    /// True when a body of half-width `r` can travel straight from a to b.
    pub fn line_clear_for(&self, dom: Domain, a: Vec2, b: Vec2, r: f32) -> bool {
        let d = b - a;
        let len = d.length();
        if len < 0.001 {
            return self.passable_world_for(dom, b);
        }
        let dir = d / len;
        let side = vec2(-dir.y, dir.x) * r;
        let steps = (len / 8.0).ceil() as i32;
        for i in 1..=steps {
            let p = a + dir * (len * i as f32 / steps as f32);
            if !self.passable_world_for(dom, p) || !self.passable_world_for(dom, p + side) || !self.passable_world_for(dom, p - side) {
                return false;
            }
        }
        true
    }

    /// Land path (see find_path_for).
    pub fn find_path(&self, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
        self.find_path_for(Domain::Land, from, to)
    }

    /// A* over tiles. Returns waypoints (excluding the start). If the goal tile is
    /// blocked the path ends at the nearest passable tile. None when unreachable.
    pub fn find_path_for(&self, dom: Domain, from: Vec2, to: Vec2) -> Option<Vec<Vec2>> {
        if dom == Domain::Air {
            return Some(vec![to.clamp(Vec2::ZERO, self.size_px())]);
        }
        let clamp = |t: (i32, i32)| (t.0.clamp(0, self.w - 1), t.1.clamp(0, self.h - 1));
        let s = clamp(self.tile_of(from));
        let mut g = clamp(self.tile_of(to));
        let exact = self.passable_for(dom, g.0, g.1) && self.tile_of(to) == g;
        if !self.passable_for(dom, g.0, g.1) {
            g = self.nearest_passable_for(dom, g.0, g.1, 8)?;
        }
        let end = if exact { to } else { self.center(g) };
        if s == g {
            return Some(vec![end]);
        }
        let n = (self.w * self.h) as usize;
        let mut cost = vec![u32::MAX; n];
        let mut came = vec![u32::MAX; n];
        let mut heap = BinaryHeap::new();
        let si = self.idx(s.0, s.1);
        let gi = self.idx(g.0, g.1);
        let heur = |x: i32, y: i32| {
            let dx = (x - g.0).abs();
            let dy = (y - g.1).abs();
            (10 * (dx + dy) - 6 * dx.min(dy)) as u32
        };
        cost[si] = 0;
        heap.push((Reverse(heur(s.0, s.1)), si as u32));
        let mut found = false;
        while let Some((Reverse(f), ci)) = heap.pop() {
            let ci = ci as usize;
            if ci == gi {
                found = true;
                break;
            }
            let (cx, cy) = (ci as i32 % self.w, ci as i32 / self.w);
            if f > cost[ci] + heur(cx, cy) {
                continue;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (nx, ny) = (cx + dx, cy + dy);
                if !self.passable_for(dom, nx, ny) {
                    continue;
                }
                if dx != 0 && dy != 0 && (!self.passable_for(dom, cx + dx, cy) || !self.passable_for(dom, cx, cy + dy)) {
                    continue;
                }
                let ni = self.idx(nx, ny);
                let nc = cost[ci] + if dx != 0 && dy != 0 { 14 } else { 10 };
                if nc < cost[ni] {
                    cost[ni] = nc;
                    came[ni] = ci as u32;
                    heap.push((Reverse(nc + heur(nx, ny)), ni as u32));
                }
            }
        }
        if !found {
            return None;
        }
        let mut path = vec![end];
        let mut cur = came[gi] as usize;
        while cur != si {
            path.push(self.center((cur as i32 % self.w, cur as i32 / self.w)));
            cur = came[cur] as usize;
        }
        path.reverse();
        Some(path)
    }
}
