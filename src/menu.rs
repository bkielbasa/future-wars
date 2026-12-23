//! The start screen: choose a battlefield and an opponent.
use crate::render::{self, TEAM_COLORS};
use crate::Setup;
use future_wars::ai::Difficulty;
use future_wars::map::{Map, MapKind};
use macroquad::prelude::*;

const EDGE: Color = Color::new(0.3, 0.36, 0.42, 1.0);
const TEXT: Color = Color::new(0.85, 0.9, 0.93, 1.0);
const DIM: Color = Color::new(0.55, 0.6, 0.65, 1.0);
const ACCENT: Color = Color::new(0.25, 0.68, 1.0, 1.0);

#[derive(Clone, Copy, PartialEq)]
pub enum Choice {
    None,
    Start,
    Load,
    Quit,
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Map(usize),
    Difficulty(usize),
    SeedDown,
    SeedUp,
    SeedRandom,
    Start,
    Load,
}

pub struct MenuScreen {
    pub setup: Setup,
    /// Shown under the buttons, e.g. why a saved game could not be loaded.
    pub message: Option<String>,
    row: usize,
    has_save: bool,
    preview: Option<(Texture2D, Map)>,
    preview_for: Option<(MapKind, u64)>,
}

fn random_seed() -> u64 {
    (macroquad::miniquad::date::now() * 1000.0) as u64 % 1_000_000
}

impl MenuScreen {
    pub fn new(setup: Setup, has_save: bool) -> MenuScreen {
        MenuScreen { setup, message: None, row: 0, has_save, preview: None, preview_for: None }
    }

    fn origin() -> Vec2 {
        vec2((screen_width() / 2.0 - 500.0).max(20.0), (screen_height() / 2.0 - 300.0).max(10.0))
    }

    fn layout(&self) -> Vec<(Rect, Action, String)> {
        let o = Self::origin();
        let mut v = vec![];
        for (i, k) in MapKind::ALL.iter().enumerate() {
            v.push((Rect::new(o.x + 150.0 + i as f32 * 114.0, o.y + 150.0, 108.0, 40.0), Action::Map(i), k.name().to_string()));
        }
        for (i, d) in Difficulty::ALL.iter().enumerate() {
            v.push((Rect::new(o.x + 150.0 + i as f32 * 136.0, o.y + 250.0, 128.0, 40.0), Action::Difficulty(i), d.name().to_string()));
        }
        v.push((Rect::new(o.x + 150.0, o.y + 350.0, 40.0, 40.0), Action::SeedDown, "-".to_string()));
        v.push((Rect::new(o.x + 330.0, o.y + 350.0, 40.0, 40.0), Action::SeedUp, "+".to_string()));
        v.push((Rect::new(o.x + 382.0, o.y + 350.0, 168.0, 40.0), Action::SeedRandom, "Random".to_string()));
        v.push((Rect::new(o.x, o.y + 450.0, 270.0, 52.0), Action::Start, "START BATTLE   [Enter]".to_string()));
        if self.has_save {
            v.push((Rect::new(o.x + 282.0, o.y + 450.0, 270.0, 52.0), Action::Load, "CONTINUE SAVED GAME   [L]".to_string()));
        }
        v
    }

    fn apply(&mut self, a: Action) -> Choice {
        match a {
            Action::Map(i) => self.setup.map = MapKind::ALL[i],
            Action::Difficulty(i) => self.setup.difficulty = Difficulty::ALL[i],
            Action::SeedDown => self.setup.seed = self.setup.seed.wrapping_sub(1),
            Action::SeedUp => self.setup.seed = self.setup.seed.wrapping_add(1),
            Action::SeedRandom => self.setup.seed = random_seed(),
            Action::Start => return Choice::Start,
            Action::Load => return Choice::Load,
        }
        Choice::None
    }

    /// Handles input; tells the caller when the player has made up their mind.
    pub fn update(&mut self) -> Choice {
        let m: Vec2 = mouse_position().into();
        if is_mouse_button_pressed(MouseButton::Left) {
            if let Some((_, a, _)) = self.layout().into_iter().find(|(r, _, _)| r.contains(m)) {
                return self.apply(a);
            }
        }
        if is_key_pressed(KeyCode::Up) {
            self.row = (self.row + 2) % 3;
        }
        if is_key_pressed(KeyCode::Down) {
            self.row = (self.row + 1) % 3;
        }
        let step = is_key_pressed(KeyCode::Right) as i32 - is_key_pressed(KeyCode::Left) as i32;
        if step != 0 {
            let cycle = |i: usize, n: usize| ((i as i32 + step).rem_euclid(n as i32)) as usize;
            let map = MapKind::ALL.iter().position(|k| *k == self.setup.map).unwrap_or(0);
            let diff = Difficulty::ALL.iter().position(|d| *d == self.setup.difficulty).unwrap_or(1);
            let action = match self.row {
                0 => Action::Map(cycle(map, MapKind::ALL.len())),
                1 => Action::Difficulty(cycle(diff, Difficulty::ALL.len())),
                _ if step > 0 => Action::SeedUp,
                _ => Action::SeedDown,
            };
            self.apply(action);
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            return Choice::Start;
        }
        if is_key_pressed(KeyCode::L) && self.has_save {
            return Choice::Load;
        }
        if is_key_pressed(KeyCode::Escape) {
            return Choice::Quit;
        }
        Choice::None
    }

    pub fn draw(&mut self) {
        clear_background(Color::new(0.03, 0.04, 0.055, 1.0));
        let o = Self::origin();
        let key = (self.setup.map, self.setup.seed);
        if self.preview_for != Some(key) {
            let map = Map::generate_kind(self.setup.seed, self.setup.map);
            self.preview = Some((render::minimap_texture(&map), map));
            self.preview_for = Some(key);
        }

        draw_text("FUTURE WARS", o.x, o.y + 60.0, 72.0, ACCENT);
        draw_text("Destroy the enemy Overseer. Protect your own.", o.x + 2.0, o.y + 92.0, 20.0, DIM);

        let labels = ["MAP", "OPPONENT", "SEED"];
        for (i, label) in labels.iter().enumerate() {
            let y = o.y + 176.0 + i as f32 * 100.0;
            let col = if self.row == i { ACCENT } else { DIM };
            if self.row == i {
                draw_text(">", o.x, y, 22.0, col);
            }
            draw_text(label, o.x + 18.0, y, 22.0, col);
        }
        let map_note = match self.setup.map {
            MapKind::Continent => "Mostly land with scattered ponds. A ground war.",
            MapKind::Channel => "A waterway runs from base to base.
Fleets can sail right up to the enemy.",
            MapKind::InlandSea => "A sea fills the middle. Armies march round it,
ships and aircraft cut across.",
            MapKind::Islands => "Every base has an island to itself. Build a Shipyard
and ferry your army across in Landing Barges.",
        };
        let diff_note = match self.setup.difficulty {
            Difficulty::Easy => "Earns 35% less, thinks slowly, leaves you alone for
six minutes, never builds the Orbital Lance.",
            Difficulty::Normal => "Same income as you.
It always knows where your nearest buildings are.",
            Difficulty::Hard => "Earns 30% more, researches sooner,
builds more factories and sends bigger waves.",
        };
        for (note, y) in [(map_note, 212.0), (diff_note, 312.0)] {
            for (i, line) in note.lines().enumerate() {
                draw_text(line, o.x + 150.0, o.y + y + i as f32 * 18.0, 16.0, DIM);
            }
        }
        let seed = format!("{}", self.setup.seed);
        let d = measure_text(&seed, None, 22, 1.0);
        draw_text(&seed, o.x + 260.0 - d.width / 2.0, o.y + 377.0, 22.0, TEXT);
        draw_text("The same seed and map type always give the same battlefield.", o.x + 150.0, o.y + 412.0, 16.0, DIM);

        let m: Vec2 = mouse_position().into();
        for (r, a, label) in self.layout() {
            let chosen = match a {
                Action::Map(i) => MapKind::ALL[i] == self.setup.map,
                Action::Difficulty(i) => Difficulty::ALL[i] == self.setup.difficulty,
                _ => false,
            };
            let big = matches!(a, Action::Start | Action::Load);
            let hot = r.contains(m);
            let fill = if chosen || (a == Action::Start) {
                Color::new(0.1, 0.3, 0.5, 1.0)
            } else if hot {
                Color::new(0.16, 0.2, 0.25, 1.0)
            } else {
                Color::new(0.1, 0.12, 0.15, 1.0)
            };
            draw_rectangle(r.x, r.y, r.w, r.h, fill);
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, if hot || chosen { ACCENT } else { EDGE });
            let size = if big || matches!(a, Action::Map(_)) { 18.0 } else { 20.0 };
            let d = measure_text(&label, None, size as u16, 1.0);
            draw_text(&label, r.x + (r.w - d.width) / 2.0, r.y + r.h / 2.0 + size * 0.3, size, TEXT);
        }
        if let Some(msg) = &self.message {
            draw_text(msg, o.x, o.y + 532.0, 18.0, Color::new(1.0, 0.55, 0.4, 1.0));
        }
        draw_text("Up / Down choose a row    Left / Right change it    Enter start    M mute    N music    Esc quit", o.x, o.y + 580.0, 16.0, DIM);

        // Battlefield preview.
        if let Some((tex, map)) = &self.preview {
            let r = Rect::new(o.x + 620.0, o.y + 130.0, 380.0, 380.0);
            draw_texture_ex(tex, r.x, r.y, WHITE, DrawTextureParams { dest_size: Some(vec2(r.w, r.h)), ..Default::default() });
            draw_rectangle_lines(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 2.0, EDGE);
            let scale = r.w / map.size_px().x;
            for &t in &map.metal {
                let p = map.center(t) * scale;
                draw_rectangle(r.x + p.x - 1.5, r.y + p.y - 1.5, 3.0, 3.0, Color::new(0.85, 0.9, 1.0, 0.9));
            }
            for (team, &s) in map.starts.iter().enumerate() {
                let p = map.center(s) * scale;
                draw_circle(r.x + p.x, r.y + p.y, 7.0, TEAM_COLORS[team]);
                draw_circle_lines(r.x + p.x, r.y + p.y, 7.0, 2.0, WHITE);
                let label = if team == 0 { "You" } else { "Enemy" };
                // Keep the label inside the frame when the base is near its right edge.
                let lw = measure_text(label, None, 16, 1.0).width;
                let lx = if p.x + 11.0 + lw > r.w { p.x - 11.0 - lw } else { p.x + 11.0 };
                draw_text(label, r.x + lx, r.y + p.y + 5.0, 16.0, WHITE);
            }
            draw_text("White dots are metal deposits.", r.x, r.y + r.h + 22.0, 16.0, DIM);
        }
    }
}
