//! World drawing: sprites for terrain, units, structures, projectiles and explosions.
use crate::View;
use future_wars::defs::*;
use future_wars::map::*;
use future_wars::world::*;
use macroquad::prelude::*;

pub const TEAM_COLORS: [Color; 4] = [
    Color::new(0.25, 0.68, 1.0, 1.0),
    Color::new(1.0, 0.36, 0.2, 1.0),
    Color::new(0.74, 0.47, 1.0, 1.0),
    Color::new(1.0, 0.84, 0.22, 1.0),
];
const PX: u32 = 8;
const QUARTER: f32 = std::f32::consts::FRAC_PI_2;

/// Team-coloured sprites, indexed by Kind as usize, then team. The art is
/// embedded in the binary; see assets/CREDITS.md for where it comes from.
pub struct Sprites {
    body: Vec<[Texture2D; 4]>,
    /// The part that turns with the weapon (or sits on top of the hull).
    top: Vec<Option<[Texture2D; 4]>>,
    /// Five frames each, played over an effect's lifetime.
    explosion: Vec<Texture2D>,
    smoke: Vec<Texture2D>,
    /// Projectiles, drawn facing up in the art. Bullets and rockets are per team.
    bullet: [Texture2D; 4],
    rocket: [Texture2D; 4],
    shell: Texture2D,
    flame: Texture2D,
    deposit: Texture2D,
    /// Laser beam (stretched between muzzle and target) and impact flare, per team.
    laser: [Texture2D; 4],
    flare: [Texture2D; 4],
}

fn load(bytes: &[u8]) -> Texture2D {
    let t = Texture2D::from_file_with_format(bytes, None);
    t.set_filter(FilterMode::Linear);
    t
}

macro_rules! pair {
    ($name:literal) => {
        [
            load(include_bytes!(concat!("../assets/sprites/", $name, "_0.png"))),
            load(include_bytes!(concat!("../assets/sprites/", $name, "_1.png"))),
            load(include_bytes!(concat!("../assets/sprites/", $name, "_2.png"))),
            load(include_bytes!(concat!("../assets/sprites/", $name, "_3.png"))),
        ]
    };
}

impl Sprites {
    pub fn load() -> Sprites {
        // Order must match the Kind enum.
        Sprites {
            body: vec![
                pair!("commander_body"),
                pair!("builder_body"),
                pair!("scout_body"),
                pair!("light_body"),
                pair!("heavy_body"),
                pair!("artillery_body"),
                pair!("rocket_body"),
                pair!("extractor_body"),
                pair!("solar_body"),
                pair!("wind_body"),
                pair!("storage_body"),
                pair!("factory_body"),
                pair!("turret_body"),
                pair!("radar_body"),
                pair!("mech_body"),
                pair!("heavymech_body"),
                pair!("fighter_body"),
                pair!("bomber_body"),
                pair!("gunboat_body"),
                pair!("battleship_body"),
                pair!("lab_body"),
                pair!("lasertower_body"),
                pair!("airfield_body"),
                pair!("shipyard_body"),
                pair!("lance_body"),
                pair!("transport_body"),
            ],
            top: vec![
                Some(pair!("commander_top")),
                Some(pair!("builder_top")),
                Some(pair!("scout_top")),
                Some(pair!("light_top")),
                Some(pair!("heavy_top")),
                Some(pair!("artillery_top")),
                Some(pair!("rocket_top")),
                None,
                None,
                Some(pair!("wind_top")),
                None,
                None,
                Some(pair!("turret_top")),
                None,
                None,
                None,
                None,
                None,
                Some(pair!("gunboat_top")),
                Some(pair!("battleship_top")),
                None,
                None,
                None,
                None,
                None,
                None,
            ],
            laser: [
                load(include_bytes!("../assets/fx/laser_0.png")),
                load(include_bytes!("../assets/fx/laser_1.png")),
                load(include_bytes!("../assets/fx/laser_2.png")),
                load(include_bytes!("../assets/fx/laser_3.png")),
            ],
            flare: [
                load(include_bytes!("../assets/fx/flare_0.png")),
                load(include_bytes!("../assets/fx/flare_1.png")),
                load(include_bytes!("../assets/fx/flare_2.png")),
                load(include_bytes!("../assets/fx/flare_3.png")),
            ],
            explosion: vec![
                load(include_bytes!("../assets/fx/explosion_0.png")),
                load(include_bytes!("../assets/fx/explosion_1.png")),
                load(include_bytes!("../assets/fx/explosion_2.png")),
                load(include_bytes!("../assets/fx/explosion_3.png")),
                load(include_bytes!("../assets/fx/explosion_4.png")),
            ],
            smoke: vec![
                load(include_bytes!("../assets/fx/smoke_0.png")),
                load(include_bytes!("../assets/fx/smoke_1.png")),
                load(include_bytes!("../assets/fx/smoke_2.png")),
                load(include_bytes!("../assets/fx/smoke_3.png")),
                load(include_bytes!("../assets/fx/smoke_4.png")),
            ],
            bullet: [
                load(include_bytes!("../assets/fx/bullet_0.png")),
                load(include_bytes!("../assets/fx/bullet_1.png")),
                load(include_bytes!("../assets/fx/bullet_2.png")),
                load(include_bytes!("../assets/fx/bullet_3.png")),
            ],
            rocket: [
                load(include_bytes!("../assets/fx/rocket_0.png")),
                load(include_bytes!("../assets/fx/rocket_1.png")),
                load(include_bytes!("../assets/fx/rocket_2.png")),
                load(include_bytes!("../assets/fx/rocket_3.png")),
            ],
            shell: load(include_bytes!("../assets/fx/shell.png")),
            flame: load(include_bytes!("../assets/fx/flame.png")),
            deposit: load(include_bytes!("../assets/terrain/deposit.png")),
        }
    }

    pub fn body(&self, kind: Kind, team: usize) -> &Texture2D {
        &self.body[kind as usize][team]
    }

    /// Screen size of a kind's body sprite at the given zoom.
    pub fn body_size(&self, kind: Kind, z: f32) -> Vec2 {
        let t = self.body(kind, 0);
        let d = kind.def();
        let k = if d.size > 0 {
            let foot = d.size as f32 * TILE;
            (foot * 0.95 / t.width()).min(foot * 1.35 / t.height())
        } else {
            // Long hulls and wide wings read smaller than a tank of the same radius.
            let span = match (kind, d.domain) {
                (Kind::Mech | Kind::HeavyMech, _) => 2.7,
                (_, Domain::Water) => 4.2,
                (_, Domain::Air) => 3.4,
                _ => 2.8,
            };
            d.radius * span / t.width().max(t.height())
        };
        vec2(t.width(), t.height()) * k * z
    }
}

/// Draws a texture centred on c. Vehicle art faces down, so a heading of
/// a radians needs a rotation of a minus a quarter turn.
fn sprite(t: &Texture2D, c: Vec2, size: Vec2, rotation: f32, col: Color) {
    let params = DrawTextureParams { dest_size: Some(size), rotation, ..Default::default() };
    draw_texture_ex(t, c.x - size.x / 2.0, c.y - size.y / 2.0, col, params);
}

fn hash(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

fn fade(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, c.a * a)
}

fn dirv(a: f32) -> Vec2 {
    vec2(a.cos(), a.sin())
}

/// Small flat-colour picture of the map for the minimap (8 px per tile).
pub fn minimap_texture(map: &Map) -> Texture2D {
    let (w, h) = (map.w as u32 * PX, map.h as u32 * PX);
    let mut img = Image::gen_image_color(w as u16, h as u16, BLACK);
    for y in 0..h {
        for x in 0..w {
            let (tx, ty) = ((x / PX) as i32, (y / PX) as i32);
            let k = 0.8 + 0.4 * map.shade[(ty * map.w + tx) as usize] + (hash(x, y) - 0.5) * 0.08;
            let c = match map.terrain_at(tx, ty) {
                Terrain::Grass => Color::new(0.16 * k, 0.5 * k, 0.3 * k, 1.0),
                Terrain::Rock => Color::new(0.42 * k, 0.4 * k, 0.38 * k, 1.0),
                Terrain::Water => Color::new(0.15 * k, 0.42 * k, 0.72 * k, 1.0),
            };
            img.set_pixel(x, y, c);
        }
    }
    let t = Texture2D::from_image(&img);
    t.set_filter(FilterMode::Linear);
    t
}

fn png(bytes: &[u8]) -> Image {
    Image::from_file_with_format(bytes, None).expect("embedded png")
}

/// Bakes the whole battlefield from ground tiles into one texture (32 px per
/// tile): grass, water with a foam line at the shore, and boulder-strewn rock.
pub fn terrain_texture(map: &Map) -> Texture2D {
    const T: usize = 32;
    let grass = [png(include_bytes!("../assets/terrain/grass_0.png")), png(include_bytes!("../assets/terrain/grass_1.png"))];
    let water = [png(include_bytes!("../assets/terrain/water_0.png")), png(include_bytes!("../assets/terrain/water_1.png"))];
    let rock = [png(include_bytes!("../assets/terrain/rock_0.png")), png(include_bytes!("../assets/terrain/rock_1.png"))];
    let boulders = [
        png(include_bytes!("../assets/terrain/boulder_0.png")),
        png(include_bytes!("../assets/terrain/boulder_1.png")),
        png(include_bytes!("../assets/terrain/boulder_2.png")),
    ];
    let (mw, mh) = (map.w as usize, map.h as usize);
    let (w, h) = (mw * T, mh * T);
    let mut out = vec![255u8; w * h * 4];

    for ty in 0..mh {
        for tx in 0..mw {
            let (ux, uy) = (tx as u32, ty as u32);
            let terrain = map.terrain_at(tx as i32, ty as i32);
            let shade = map.shade[ty * mw + tx];
            let variant = (hash(ux, uy) * 2.0) as usize % 2;
            let (tile, k) = match terrain {
                Terrain::Grass => (&grass[variant], 0.84 + 0.3 * shade),
                Terrain::Water => (&water[variant], 0.72 + 0.9 * shade),
                Terrain::Rock => (&rock[variant], 0.55 + 0.6 * shade),
            };
            let (flip_x, flip_y) = (hash(ux + 131, uy) > 0.5, hash(ux, uy + 977) > 0.5);
            // Which neighbours are a different kind of ground (left, right, up, down).
            let (ix, iy) = (tx as i32, ty as i32);
            let differs = [
                map.terrain_at(ix - 1, iy) != terrain,
                map.terrain_at(ix + 1, iy) != terrain,
                map.terrain_at(ix, iy - 1) != terrain,
                map.terrain_at(ix, iy + 1) != terrain,
            ];
            for ly in 0..T {
                for lx in 0..T {
                    let sx = if flip_x { T - 1 - lx } else { lx };
                    let sy = if flip_y { T - 1 - ly } else { ly };
                    let s = &tile.bytes[(sy * T + sx) * 4..(sy * T + sx) * 4 + 3];
                    let mut c = [s[0] as f32 * k, s[1] as f32 * k, s[2] as f32 * k];
                    // Distance in pixels to the nearest border with other ground.
                    let mut edge = usize::MAX;
                    for (side, dist) in [lx, T - 1 - lx, ly, T - 1 - ly].into_iter().enumerate() {
                        if differs[side] {
                            edge = edge.min(dist);
                        }
                    }
                    if edge < 4 {
                        let t = [0.7, 0.45, 0.25, 0.1][edge];
                        match terrain {
                            Terrain::Water => c = [c[0] + (215.0 - c[0]) * t, c[1] + (235.0 - c[1]) * t, c[2] + (240.0 - c[2]) * t],
                            Terrain::Rock => c = [c[0] * (1.0 - 0.6 * t), c[1] * (1.0 - 0.6 * t), c[2] * (1.0 - 0.6 * t)],
                            Terrain::Grass => {}
                        }
                    }
                    let o = ((ty * T + ly) * w + tx * T + lx) * 4;
                    for i in 0..3 {
                        out[o + i] = c[i].clamp(0.0, 255.0) as u8;
                    }
                }
            }
            if terrain == Terrain::Rock && hash(ux + 7, uy + 3) < 0.8 {
                let b = &boulders[(hash(ux + 57, uy + 91) * 3.0) as usize % 3];
                let (bw, bh) = (b.width as usize, b.height as usize);
                let ox = ((T - bw) as f32 * hash(ux + 11, uy + 5)) as usize;
                let oy = ((T - bh) as f32 * hash(ux + 23, uy + 17)) as usize;
                for by in 0..bh {
                    for bx in 0..bw {
                        let s = &b.bytes[(by * bw + bx) * 4..(by * bw + bx) * 4 + 4];
                        let a = s[3] as f32 / 255.0;
                        let o = ((ty * T + oy + by) * w + tx * T + ox + bx) * 4;
                        for i in 0..3 {
                            out[o + i] = (out[o + i] as f32 * (1.0 - a) + s[i] as f32 * 0.82 * a) as u8;
                        }
                    }
                }
            }
        }
    }
    let t = Texture2D::from_image(&Image { bytes: out, width: w as u16, height: h as u16 });
    t.set_filter(FilterMode::Linear);
    t
}

pub fn update_fog_image(img: &mut Image, fog: &[u8]) {
    for (i, &f) in fog.iter().enumerate() {
        let a = match f {
            0 => 255,
            1 => 135,
            _ => 0,
        };
        img.bytes[i * 4..i * 4 + 4].copy_from_slice(&[5, 7, 11, a]);
    }
}

fn bar(c: Vec2, y_off: f32, half: f32, frac: f32, col: Color) {
    let (x, y) = (c.x - half, c.y + y_off);
    draw_rectangle(x - 1.0, y - 1.0, half * 2.0 + 2.0, 5.0, Color::new(0.0, 0.0, 0.0, 0.7));
    draw_rectangle(x, y, half * 2.0 * frac.clamp(0.0, 1.0), 3.0, col);
}

pub fn draw_world(w: &World, v: &View, sp: &Sprites, terrain: &Texture2D, fog: &Texture2D, time: f32, selection: &[u32]) {
    let z = v.zoom;
    let origin = v.to_screen(Vec2::ZERO);
    let size = w.map.size_px() * z;
    draw_texture_ex(terrain, origin.x, origin.y, WHITE, DrawTextureParams { dest_size: Some(size), ..Default::default() });

    // Metal deposits.
    for &t in &w.map.metal {
        let p = w.map.center(t);
        if w.fog_at(crate::me(), p) == 0 {
            continue;
        }
        let c = v.to_screen(p);
        draw_circle(c.x + 1.5 * z, c.y + 3.0 * z, 13.0 * z, Color::new(0.0, 0.0, 0.0, 0.25));
        sprite(&sp.deposit, c, vec2(sp.deposit.width(), sp.deposit.height()) * z, 0.0, WHITE);
    }

    for wr in &w.wrecks {
        if w.fog_at(crate::me(), wr.pos) != 2 {
            continue;
        }
        let c = v.to_screen(wr.pos);
        let rot = if wr.kind.is_structure() { 0.0 } else { wr.angle - QUARTER };
        draw_circle(c.x, c.y, wr.radius * 1.2 * z, Color::new(0.03, 0.03, 0.03, 0.45));
        sprite(sp.body(wr.kind, wr.team), c, sp.body_size(wr.kind, z), rot, Color::new(0.3, 0.27, 0.25, 1.0));
    }

    // Structures below vehicles.
    // Structures first, then ground and sea units, aircraft on top.
    for pass in 0..3 {
        for e in &w.entities {
            let layer = if e.kind.is_structure() { 0 } else if e.kind.is_air() { 2 } else { 1 };
            if layer != pass {
                continue;
            }
            if e.seen[crate::me()] {
                draw_entity(w, sp, e, v, time);
            } else if e.radar[crate::me()] && pass >= 1 {
                let c = v.to_screen(e.pos);
                let pulse = 0.5 + 0.5 * (time * 5.0).sin();
                draw_poly_lines(c.x, c.y, 4, (7.0 + 2.0 * pulse) * z.max(0.6), 0.0, 1.5, fade(TEAM_COLORS[e.team], 0.6 + 0.4 * pulse));
            }
        }
    }

    // Construction beams.
    for e in &w.entities {
        if let (Some(t), true) = (e.working, e.seen[crate::me()]) {
            let (a, b) = (v.to_screen(e.pos), v.to_screen(t));
            let flick = 0.5 + 0.5 * (time * 30.0 + e.id as f32).sin();
            let j = dirv(time * 9.0 + e.id as f32) * 6.0 * z;
            draw_line(a.x, a.y, b.x + j.x, b.y + j.y, 2.5 * z, Color::new(0.4, 1.0, 0.6, 0.35 + 0.4 * flick));
            draw_circle(b.x + j.x, b.y + j.y, 3.0 * z, Color::new(0.8, 1.0, 0.8, 0.8));
        }
    }

    for p in &w.projectiles {
        if w.fog_at(crate::me(), p.pos) != 2 {
            continue;
        }
        let c = v.to_screen(p.pos);
        let d = p.vel.normalize_or_zero();
        // Projectile art points up, so a heading needs a quarter turn added.
        let rot = d.y.atan2(d.x) + QUARTER;
        let dims = |t: &Texture2D, k: f32| vec2(t.width(), t.height()) * k * z;
        match p.shot {
            Shot::Bullet => {
                let t = &sp.bullet[p.team];
                sprite(t, c, dims(t, 1.4), rot, WHITE);
            }
            Shot::Shell => {
                // Lobbed: it rises off its shadow and looks bigger at the top of the arc.
                let k = 1.0 - (p.life / p.total.max(0.01)).clamp(0.0, 1.0);
                let lift = (k * std::f32::consts::PI).sin();
                draw_circle(c.x, c.y, 3.0 * z, Color::new(0.0, 0.0, 0.0, 0.35));
                sprite(&sp.shell, c - vec2(0.0, lift * 40.0 * z), dims(&sp.shell, 1.0 + 0.6 * lift), rot, WHITE);
            }
            Shot::Missile => {
                let t = &sp.rocket[p.team];
                let body = dims(t, 1.5);
                let flicker = 0.55 + 0.12 * (time * 40.0 + p.pos.x).sin();
                let flame = dims(&sp.flame, flicker);
                sprite(&sp.flame, c - d * (body.y + flame.y) * 0.45, flame, rot, WHITE);
                sprite(t, c, body, rot, WHITE);
            }
            Shot::Laser => {}
        }
    }

    // Laser beams: one sprite stretched from muzzle to target, fading fast.
    for b in &w.beams {
        if w.fog_at(crate::me(), b.from) != 2 && w.fog_at(crate::me(), b.to) != 2 {
            continue;
        }
        let (from, to) = (v.to_screen(b.from), v.to_screen(b.to));
        let d = to - from;
        let len = d.length();
        if len < 1.0 {
            continue;
        }
        let fade_out = Color::new(1.0, 1.0, 1.0, (1.0 - b.age / b.life).clamp(0.0, 1.0));
        // Stronger lasers linger longer, so lifetime doubles as beam width.
        let width = (3.0 + 32.0 * b.life) * z;
        sprite(&sp.laser[b.team], (from + to) * 0.5, vec2(width, len), d.y.atan2(d.x) + QUARTER, fade_out);
        sprite(&sp.flare[b.team], to, vec2(width, width) * 2.4, time * 9.0, fade_out);
    }

    for f in &w.effects {
        if w.fog_at(crate::me(), f.pos) != 2 {
            continue;
        }
        let c = v.to_screen(f.pos);
        let k = (f.age / f.life).clamp(0.0, 1.0);
        // Each effect gets its own fixed rotation so blasts do not look stamped.
        let rot = hash(f.pos.x as u32, f.pos.y as u32) * std::f32::consts::TAU;
        let frame = ((k * 5.0) as usize).min(4);
        let square = |px: f32| vec2(px, px);
        match f.kind {
            Fx::Explosion => {
                let fade_out = if k > 0.8 { (1.0 - k) / 0.2 } else { 1.0 };
                let size = f.size * (2.0 + 1.2 * k) * z;
                sprite(&sp.explosion[frame], c, square(size), rot, Color::new(1.0, 1.0, 1.0, fade_out));
            }
            Fx::Flash => sprite(&sp.explosion[0], c, square(f.size * 3.2 * z), rot, Color::new(1.0, 0.95, 0.7, 1.0 - k)),
            Fx::Smoke => sprite(&sp.smoke[3], c, square(f.size * (2.5 + 3.0 * k) * z), rot, Color::new(1.0, 1.0, 1.0, 0.55 * (1.0 - k))),
            Fx::Spark => sprite(&sp.explosion[1], c, square(f.size * 4.0 * (1.0 - 0.5 * k) * z), rot, Color::new(1.0, 1.0, 1.0, 1.0 - k)),
        }
    }

    draw_texture_ex(fog, origin.x, origin.y, WHITE, DrawTextureParams { dest_size: Some(size), ..Default::default() });

    // Incoming Orbital Lance strikes light up the sky: both sides see them coming.
    for s in &w.strikes {
        let c = v.to_screen(s.pos);
        let col = TEAM_COLORS[s.team];
        let k = (s.timer / LANCE_DELAY).clamp(0.0, 1.0);
        let r = LANCE_RADIUS * z;
        draw_circle(c.x, c.y, r, Color::new(col.r, col.g, col.b, 0.10 + 0.12 * (time * 18.0).sin().abs()));
        draw_circle_lines(c.x, c.y, r, 2.0, col);
        draw_circle_lines(c.x, c.y, r * k, 2.0, WHITE);
        draw_line(c.x, c.y - r, c.x, c.y + r, 1.0, col);
        draw_line(c.x - r, c.y, c.x + r, c.y, 1.0, col);
    }

    // Overlays for the selection.
    for e in w.entities.iter().filter(|e| selection.contains(&e.id)) {
        let d = e.kind.def();
        let c = v.to_screen(e.pos);
        draw_circle_lines(c.x, c.y, (d.radius + 4.0) * z, 1.5, Color::new(0.4, 1.0, 0.5, 0.9));
        let mut from = e.pos;
        for o in &e.orders {
            let (to, col) = match *o {
                Order::Move(p) => (p, Color::new(0.4, 1.0, 0.5, 0.5)),
                Order::AttackMove(p) => (p, Color::new(1.0, 0.4, 0.3, 0.5)),
                Order::Build { kind, tx, ty, .. } => (w.map.footprint_center(tx, ty, kind.def().size), Color::new(1.0, 0.9, 0.3, 0.5)),
                Order::Patrol { to, .. } => (to, Color::new(1.0, 0.65, 0.2, 0.5)),
                Order::Unload(p) => (p, Color::new(0.4, 0.8, 1.0, 0.6)),
                Order::Attack(id) | Order::Assist(id) | Order::Guard(id) | Order::Board(id) => match w.entity(id) {
                    Some(t) => (t.pos, if t.team == crate::me() { Color::new(1.0, 0.9, 0.3, 0.5) } else { Color::new(1.0, 0.4, 0.3, 0.5) }),
                    None => continue,
                },
                Order::Reclaim(id) => match w.wrecks.iter().find(|x| x.id == id) {
                    Some(t) => (t.pos, Color::new(1.0, 0.9, 0.3, 0.5)),
                    None => continue,
                },
            };
            let (a, b) = (v.to_screen(from), v.to_screen(to));
            draw_line(a.x, a.y, b.x, b.y, 1.0, col);
            draw_circle(b.x, b.y, 3.0, col);
            if let Order::Build { kind, tx, ty, id: None } = *o {
                let s = kind.def().size as f32 * TILE * z;
                let tl = v.to_screen(vec2(tx as f32 * TILE, ty as f32 * TILE));
                draw_rectangle_lines(tl.x, tl.y, s, s, 1.5, col);
            }
            from = to;
        }
        if e.kind == Kind::Lance && e.complete {
            let ready = e.charge >= 1.0;
            let col = if ready { Color::new(0.4, 1.0, 0.5, 0.9) } else { Color::new(0.98, 0.83, 0.25, 0.9) };
            let (bw, by) = (d.radius * 2.0 * z, c.y + (d.radius + 12.0) * z);
            draw_rectangle(c.x - bw / 2.0, by, bw, 4.0, Color::new(0.0, 0.0, 0.0, 0.7));
            draw_rectangle(c.x - bw / 2.0, by, bw * e.charge.clamp(0.0, 1.0), 4.0, col);
        }
        if let Some(r) = e.rally {
            let (a, b) = (c, v.to_screen(r));
            draw_line(a.x, a.y, b.x, b.y, 1.0, Color::new(0.4, 0.8, 1.0, 0.5));
            draw_line(b.x, b.y, b.x, b.y - 14.0, 2.0, WHITE);
            draw_triangle(vec2(b.x, b.y - 14.0), vec2(b.x + 9.0, b.y - 10.5), vec2(b.x, b.y - 7.0), TEAM_COLORS[crate::me()]);
        }
        if selection.len() == 1 {
            if let Some(wp) = &d.weapon {
                draw_circle_lines(c.x, c.y, wp.range * z, 1.0, Color::new(1.0, 0.4, 0.3, 0.3));
            }
            if d.radar > 0.0 {
                draw_circle_lines(c.x, c.y, d.radar * z, 1.0, Color::new(0.4, 1.0, 0.6, 0.25));
            }
        }
    }

    // Health and progress bars.
    for e in w.entities.iter().filter(|e| e.seen[crate::me()]) {
        let d = e.kind.def();
        let c = v.to_screen(e.pos);
        let half = (d.radius * z).max(8.0);
        let top = -(d.radius + 9.0) * z;
        if !e.complete {
            bar(c, top, half, e.progress, Color::new(1.0, 0.85, 0.3, 1.0));
        } else if e.hp < d.hp || selection.contains(&e.id) {
            let f = e.hp / d.hp;
            bar(c, top, half, f, Color::new(1.0 - f, 0.25 + 0.75 * f, 0.2, 1.0));
        }
        // One pip per passenger, shown to the owner only.
        if e.team == crate::me() && !e.cargo.is_empty() {
            let n = e.cargo.len() as f32;
            for i in 0..e.cargo.len() {
                let x = c.x + (i as f32 - (n - 1.0) / 2.0) * 6.0;
                draw_rectangle(x - 2.5, c.y + top - 8.0, 5.0, 5.0, BLACK);
                draw_rectangle(x - 1.5, c.y + top - 7.0, 3.0, 3.0, Color::new(0.4, 0.8, 1.0, 1.0));
            }
        }
        if e.kind == Kind::Factory && e.complete && e.team == crate::me() && !e.queue.is_empty() {
            bar(c, top + 6.0, half, e.prod, Color::new(0.4, 0.8, 1.0, 1.0));
        }
    }
}

fn draw_entity(w: &World, sp: &Sprites, e: &Entity, v: &View, time: f32) {
    let d = e.kind.def();
    let z = v.zoom;
    let c = v.to_screen(e.pos);
    let al = if e.complete { 1.0 } else { 0.3 + 0.5 * e.progress };
    let tint = Color::new(1.0, 1.0, 1.0, al);
    let team = fade(TEAM_COLORS[e.team], al);
    let body = sp.body(e.kind, e.team);
    let size = sp.body_size(e.kind, z);
    let scale = size.x / body.width();
    let top = sp.top[e.kind as usize].as_ref().map(|t| &t[e.team]);

    if d.size > 0 {
        // Footprint pad in the team colour, then the building standing on it.
        let foot = d.size as f32 * TILE * z;
        let half = foot / 2.0 - 1.5 * z;
        draw_rectangle(c.x - half, c.y - half, half * 2.0, half * 2.0, Color::new(0.07, 0.08, 0.09, 0.6 * al));
        draw_rectangle_lines(c.x - half, c.y - half, half * 2.0, half * 2.0, 2.0 * z, fade(team, 0.85));
        let mid = if size.y > foot { vec2(c.x, c.y + foot / 2.0 - size.y / 2.0) } else { c };
        sprite(body, mid, size, 0.0, tint);
        match e.kind {
            Kind::Wind => {
                // The rotor sits on the mast head and spins with the wind.
                if let Some(rotor) = top {
                    let hub = mid - vec2(0.0, size.y * 0.3);
                    let spin = if e.complete { time * (1.0 + 7.0 * w.wind) } else { 0.0 };
                    sprite(rotor, hub, vec2(rotor.width(), rotor.height()) * scale * 1.15, spin, tint);
                }
                return;
            }
            Kind::Factory if e.complete && !e.queue.is_empty() => {
                let glow = 0.5 + 0.5 * (time * 6.0).sin();
                draw_circle(c.x, c.y + half * 0.45, 5.0 * z, Color::new(1.0, 0.85, 0.3, 0.35 + 0.5 * glow));
            }
            _ => {}
        }
        if let Some(t) = top {
            sprite(t, c, vec2(t.width(), t.height()) * scale, e.turret - QUARTER, tint);
        }
        return;
    }

    if matches!(e.kind, Kind::Mech | Kind::HeavyMech) {
        // Walkers are drawn upright, with a little bounce in their step.
        let walking = e.vel.length_squared() > 4.0;
        let bob = if walking { (time * 14.0 + e.id as f32).sin() * 1.3 * z } else { 0.0 };
        draw_circle(c.x, c.y + size.y * 0.3, d.radius * 0.8 * z, Color::new(0.0, 0.0, 0.0, 0.3));
        sprite(body, c + vec2(0.0, bob - size.y * 0.12), size, 0.0, tint);
        return;
    }
    match d.domain {
        // Aircraft cast their shadow well below themselves.
        Domain::Air => sprite(body, c + vec2(9.0, 16.0) * z, size * 0.85, e.angle - QUARTER, Color::new(0.0, 0.0, 0.0, 0.28)),
        Domain::Water => {}
        Domain::Land => draw_circle(c.x + 2.0 * z, c.y + 3.0 * z, d.radius * z, Color::new(0.0, 0.0, 0.0, 0.3)),
    }
    sprite(body, c, size, e.angle - QUARTER, tint);    if let Some(t) = top {
        let a = if d.weapon.is_some() { e.turret } else { e.angle };
        sprite(t, c, vec2(t.width(), t.height()) * scale, a - QUARTER, tint);
    }
}
