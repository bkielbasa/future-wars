//! The start screens: a short main menu, then one page per way of playing.
use crate::render::{self, TEAM_COLORS};
use crate::Setup;
use future_wars::ai::Difficulty;
use future_wars::defs::Teams;
use future_wars::map::{Map, MapKind};
use macroquad::prelude::*;

const EDGE: Color = Color::new(0.3, 0.36, 0.42, 1.0);
const TEXT: Color = Color::new(0.85, 0.9, 0.93, 1.0);
const DIM: Color = Color::new(0.55, 0.6, 0.65, 1.0);
const ACCENT: Color = Color::new(0.25, 0.68, 1.0, 1.0);

#[derive(Clone, PartialEq)]
pub enum Choice {
    None,
    /// Single player with the chosen setup.
    Start,
    Load,
    /// Host a network game on the chosen map.
    Host,
    /// Join the network game at this address.
    Join(String),
    /// Host: start the match with whoever is in the lobby.
    Begin,
    /// Stop waiting for the network.
    Cancel,
    Quit,
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Main,
    Single,
    Host,
    Join,
}

#[derive(Clone, Copy, PartialEq)]
enum Row {
    Map,
    Enemies,
    Computers,
    Teams,
    Opponent,
    Seed,
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Go(Page),
    Map(usize),
    Difficulty(usize),
    Enemies(u8),
    Computers(u8),
    Teams(usize),
    SeedDown,
    SeedUp,
    SeedRandom,
    Start,
    Load,
    Host,
    Join,
    Quit,
}

pub struct MenuScreen {
    pub setup: Setup,
    /// One line of bad news, e.g. why joining failed.
    pub message: Option<String>,
    /// While the network is being waited on: what to tell the player.
    pub busy: Option<Vec<String>>,
    /// While busy as a host: enough players are in the lobby to start.
    pub can_begin: bool,
    page: Page,
    cursor: usize,
    has_save: bool,
    address: String,
    preview: Option<(Texture2D, Map)>,
    preview_for: Option<(MapKind, u64, bool)>,
}

fn random_seed() -> u64 {
    (macroquad::miniquad::date::now() * 1000.0) as u64 % 1_000_000
}

fn button(r: Rect, label: &str, size: f32, lit: bool, strong: bool) {
    let m: Vec2 = mouse_position().into();
    let hot = r.contains(m);
    let fill = if strong {
        Color::new(0.1, 0.3, 0.5, 1.0)
    } else if hot {
        Color::new(0.16, 0.2, 0.25, 1.0)
    } else {
        Color::new(0.1, 0.12, 0.15, 1.0)
    };
    draw_rectangle(r.x, r.y, r.w, r.h, fill);
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, if hot || lit { ACCENT } else { EDGE });
    let d = measure_text(label, None, size as u16, 1.0);
    draw_text(label, r.x + (r.w - d.width) / 2.0, r.y + r.h / 2.0 + size * 0.3, size, TEXT);
}

impl MenuScreen {
    pub fn new(setup: Setup, has_save: bool) -> MenuScreen {
        MenuScreen {
            setup,
            message: None,
            busy: None,
            can_begin: false,
            page: Page::Main,
            cursor: 0,
            has_save,
            address: String::new(),
            preview: None,
            preview_for: None,
        }
    }

    /// Debug hook: jump straight to a page ("single", "host" or "join").
    pub fn open(&mut self, page: &str) {
        self.page = match page {
            "single" => Page::Single,
            "host" => Page::Host,
            "join" => Page::Join,
            _ => Page::Main,
        };
    }

    fn origin() -> Vec2 {
        vec2((screen_width() / 2.0 - 480.0).max(20.0), (screen_height() / 2.0 - 250.0).max(10.0))
    }

    fn rows(&self) -> &'static [Row] {
        match self.page {
            Page::Single => &[Row::Map, Row::Enemies, Row::Opponent, Row::Seed],
            Page::Host => &[Row::Map, Row::Computers, Row::Teams, Row::Opponent, Row::Seed],
            _ => &[],
        }
    }

    /// Distance from one row of options to the next.
    fn pitch(&self) -> f32 {
        if self.rows().len() > 4 { 64.0 } else { 76.0 }
    }

    fn main_items(&self) -> Vec<(&'static str, Action)> {
        let mut v = vec![
            ("Single player", Action::Go(Page::Single)),
            ("Host a network game", Action::Go(Page::Host)),
            ("Join a network game", Action::Go(Page::Join)),
        ];
        if self.has_save {
            v.push(("Continue saved game", Action::Load));
        }
        v.push(("Quit", Action::Quit));
        v
    }

    /// The page's main button and what Enter does.
    fn primary(&self) -> (&'static str, Action) {
        match self.page {
            Page::Single => ("Start battle", Action::Start),
            Page::Host => ("Host game", Action::Host),
            _ => ("Connect", Action::Join),
        }
    }

    /// Every clickable thing on the current page.
    fn layout(&self) -> Vec<(Rect, Action, String)> {
        let o = Self::origin();
        let mut v = vec![];
        if self.page == Page::Main {
            let x = screen_width() / 2.0 - 170.0;
            for (i, (label, action)) in self.main_items().into_iter().enumerate() {
                v.push((Rect::new(x, o.y + 170.0 + i as f32 * 58.0, 340.0, 46.0), action, label.to_string()));
            }
            return v;
        }
        for (i, row) in self.rows().iter().enumerate() {
            let y = o.y + 90.0 + i as f32 * self.pitch();
            match row {
                Row::Map => {
                    for (k, kind) in MapKind::ALL.iter().enumerate() {
                        v.push((Rect::new(o.x + 130.0 + k as f32 * 108.0, y, 102.0, 38.0), Action::Map(k), kind.name().to_string()));
                    }
                }
                Row::Enemies => {
                    for k in 1..=3u8 {
                        v.push((Rect::new(o.x + 130.0 + (k - 1) as f32 * 108.0, y, 102.0, 38.0), Action::Enemies(k), format!("{k}")));
                    }
                }
                Row::Computers => {
                    for k in 0..=3u8 {
                        v.push((Rect::new(o.x + 130.0 + k as f32 * 108.0, y, 102.0, 38.0), Action::Computers(k), format!("{k}")));
                    }
                }
                Row::Teams => {
                    for (k, t) in Teams::ALL.iter().enumerate() {
                        v.push((Rect::new(o.x + 130.0 + k as f32 * 144.0, y, 138.0, 38.0), Action::Teams(k), t.name().to_string()));
                    }
                }
                Row::Opponent => {
                    for (k, d) in Difficulty::ALL.iter().enumerate() {
                        v.push((Rect::new(o.x + 130.0 + k as f32 * 108.0, y, 102.0, 38.0), Action::Difficulty(k), d.name().to_string()));
                    }
                }
                Row::Seed => {
                    v.push((Rect::new(o.x + 130.0, y, 38.0, 38.0), Action::SeedDown, "-".to_string()));
                    v.push((Rect::new(o.x + 286.0, y, 38.0, 38.0), Action::SeedUp, "+".to_string()));
                    v.push((Rect::new(o.x + 346.0, y, 102.0, 38.0), Action::SeedRandom, "Random".to_string()));
                }
            }
        }
        let (label, action) = self.primary();
        v.push((Rect::new(o.x, o.y + 400.0, 240.0, 48.0), action, label.to_string()));
        v.push((Rect::new(o.x + 252.0, o.y + 400.0, 120.0, 48.0), Action::Go(Page::Main), "Back".to_string()));
        v
    }

    fn apply(&mut self, a: Action) -> Choice {
        self.message = None;
        match a {
            Action::Go(page) => {
                self.page = page;
                self.cursor = 0;
            }
            Action::Map(i) => self.setup.map = MapKind::ALL[i],
            Action::Difficulty(i) => self.setup.difficulty = Difficulty::ALL[i],
            Action::Enemies(k) => self.setup.opponents = k,
            Action::Computers(k) => self.setup.computers = k,
            Action::Teams(k) => self.setup.teams = Teams::ALL[k],
            Action::SeedDown => self.setup.seed = self.setup.seed.wrapping_sub(1),
            Action::SeedUp => self.setup.seed = self.setup.seed.wrapping_add(1),
            Action::SeedRandom => self.setup.seed = random_seed(),
            Action::Start => return Choice::Start,
            Action::Load => return Choice::Load,
            Action::Host => return Choice::Host,
            Action::Join => {
                if self.address.trim().is_empty() {
                    self.message = Some("Type the host's address first.".to_string());
                } else {
                    return Choice::Join(self.address.trim().to_string());
                }
            }
            Action::Quit => return Choice::Quit,
        }
        Choice::None
    }

    /// Handles input; tells the caller when the player has made up their mind.
    pub fn update(&mut self) -> Choice {
        if self.busy.is_some() {
            while get_char_pressed().is_some() {}
            let enter = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
            return if is_key_pressed(KeyCode::Escape) {
                self.can_begin = false;
                Choice::Cancel
            } else if enter && self.can_begin {
                Choice::Begin
            } else {
                Choice::None
            };
        }
        let m: Vec2 = mouse_position().into();
        if is_mouse_button_pressed(MouseButton::Left) {
            if let Some((_, a, _)) = self.layout().into_iter().find(|(r, _, _)| r.contains(m)) {
                return self.apply(a);
            }
        }
        if is_key_pressed(KeyCode::Escape) {
            return if self.page == Page::Main { Choice::Quit } else { self.apply(Action::Go(Page::Main)) };
        }
        let enter = is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter);
        let down = is_key_pressed(KeyCode::Down) as i32 - is_key_pressed(KeyCode::Up) as i32;
        let side = is_key_pressed(KeyCode::Right) as i32 - is_key_pressed(KeyCode::Left) as i32;
        let wrap = |i: usize, by: i32, n: usize| (i as i32 + by).rem_euclid(n.max(1) as i32) as usize;
        match self.page {
            Page::Main => {
                let items = self.main_items();
                self.cursor = wrap(self.cursor, down, items.len());
                if enter {
                    return self.apply(items[self.cursor].1);
                }
            }
            Page::Join => {
                while let Some(c) = get_char_pressed() {
                    if (c.is_ascii_alphanumeric() || ".:-_[]".contains(c)) && self.address.len() < 60 {
                        self.address.push(c);
                        self.message = None;
                    }
                }
                if is_key_pressed(KeyCode::Backspace) {
                    self.address.pop();
                }
                if enter {
                    return self.apply(Action::Join);
                }
            }
            Page::Single | Page::Host => {
                let rows = self.rows();
                self.cursor = wrap(self.cursor, down, rows.len());
                if side != 0 {
                    let map = MapKind::ALL.iter().position(|k| *k == self.setup.map).unwrap_or(0);
                    let diff = Difficulty::ALL.iter().position(|d| *d == self.setup.difficulty).unwrap_or(1);
                    let action = match rows[self.cursor] {
                        Row::Map => Action::Map(wrap(map, side, MapKind::ALL.len())),
                        Row::Opponent => Action::Difficulty(wrap(diff, side, Difficulty::ALL.len())),
                        Row::Enemies => Action::Enemies(wrap(self.setup.opponents.clamp(1, 3) as usize - 1, side, 3) as u8 + 1),
                        Row::Computers => Action::Computers(wrap(self.setup.computers.min(3) as usize, side, 4) as u8),
                        Row::Teams => {
                            let now = Teams::ALL.iter().position(|t| *t == self.setup.teams).unwrap_or(0);
                            Action::Teams(wrap(now, side, Teams::ALL.len()))
                        }
                        Row::Seed if side > 0 => Action::SeedUp,
                        Row::Seed => Action::SeedDown,
                    };
                    self.apply(action);
                }
                if enter {
                    return self.apply(self.primary().1);
                }
            }
        }
        if self.page != Page::Join {
            while get_char_pressed().is_some() {}
        }
        Choice::None
    }

    pub fn draw(&mut self) {
        clear_background(Color::new(0.03, 0.04, 0.055, 1.0));
        let o = Self::origin();
        let (sw, sh) = (screen_width(), screen_height());
        let centred = |text: &str, y: f32, size: f32, col: Color| {
            let d = measure_text(text, None, size as u16, 1.0);
            draw_text(text, (sw - d.width) / 2.0, y, size, col);
        };

        if self.page == Page::Main {
            centred("FUTURE WARS", o.y + 80.0, 76.0, ACCENT);
            centred("Destroy the enemy Overseer. Protect your own.", o.y + 116.0, 20.0, DIM);
        } else {
            let title = match self.page {
                Page::Single => "Single player",
                Page::Host => "Host a network game",
                _ => "Join a network game",
            };
            draw_text(title, o.x, o.y + 50.0, 40.0, ACCENT);
        }

        // Rows of options, each with one line saying what the current choice means.
        for (i, row) in self.rows().iter().enumerate() {
            let y = o.y + 90.0 + i as f32 * self.pitch();
            let focus = self.cursor == i;
            let (label, note) = match row {
                Row::Map => (
                    "Map",
                    match self.setup.map {
                        MapKind::Continent => "Mostly land: a ground war.",
                        MapKind::Channel => "A waterway links the two bases.",
                        MapKind::InlandSea => "Armies go round the sea, fleets across.",
                        MapKind::Islands => "No way across without Landing Barges.",
                    },
                ),
                Row::Enemies => (
                    "Enemies",
                    if self.setup.opponents > 1 { "Everyone fights everyone, from the four corners." } else { "" },
                ),
                Row::Computers => (
                    "Computers",
                    match self.setup.computers {
                        0 => "People only: up to three can join you.",
                        1 => "One computer player; up to two people can join you.",
                        2 => "Two computer players; one person can join you.",
                        _ => "Three computer players: you against them, or alone with them.",
                    },
                ),
                Row::Teams => (
                    "Teams",
                    match (self.setup.teams, self.setup.computers) {
                        (Teams::FreeForAll, _) => "Everyone against everyone.",
                        (Teams::Coop, 0) => "Needs a computer player; without one, everyone fights everyone.",
                        (Teams::Coop, _) => "All the people together against the computers.",
                        (Teams::Pairs, _) => "Left against right: blue and purple against red and yellow.",
                    },
                ),
                Row::Opponent if self.page == Page::Host && self.setup.computers == 0 => ("Skill", "Of the computer players, if there are any."),
                Row::Opponent => (
                    "Skill",
                    match self.setup.difficulty {
                        Difficulty::Easy => "Earns less and attacks late.",
                        Difficulty::Normal => "An even match.",
                        Difficulty::Hard => "Earns more and attacks in force.",
                    },
                ),
                Row::Seed => ("Seed", ""),
            };
            draw_text(label, o.x, y + 26.0, 22.0, if focus { ACCENT } else { DIM });
            draw_text(note, o.x + 130.0, y + 55.0, 16.0, DIM);
            if *row == Row::Seed {
                let seed = format!("{}", self.setup.seed);
                let d = measure_text(&seed, None, 22, 1.0);
                draw_text(&seed, o.x + 227.0 - d.width / 2.0, y + 26.0, 22.0, TEXT);
            }
        }

        if self.page == Page::Join {
            draw_text("Host's address", o.x, o.y + 136.0, 22.0, DIM);
            let r = Rect::new(o.x, o.y + 152.0, 420.0, 44.0);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.07, 0.085, 0.11, 1.0));
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, ACCENT);
            let blink = if (get_time() * 2.0) as i64 % 2 == 0 { "_" } else { "" };
            if self.address.is_empty() {
                draw_text("for example 192.168.1.20", r.x + 12.0, r.y + 29.0, 22.0, Color::new(0.35, 0.4, 0.45, 1.0));
            }
            draw_text(&format!("{}{}", self.address, blink), r.x + 12.0, r.y + 29.0, 22.0, TEXT);
            draw_text("The host sees this address after choosing Host game.", o.x, o.y + 226.0, 16.0, DIM);
        }

        for (i, (r, a, label)) in self.layout().into_iter().enumerate() {
            let chosen = match a {
                Action::Map(k) => MapKind::ALL[k] == self.setup.map,
                Action::Difficulty(k) => Difficulty::ALL[k] == self.setup.difficulty,
                Action::Enemies(k) => k == self.setup.opponents,
                Action::Computers(k) => k == self.setup.computers,
                Action::Teams(k) => Teams::ALL[k] == self.setup.teams,
                _ => false,
            };
            let main_focus = self.page == Page::Main && self.cursor == i;
            let strong = chosen || main_focus || a == self.primary().1 && self.page != Page::Main;
            button(r, &label, if r.h > 40.0 { 20.0 } else { 18.0 }, chosen || main_focus, strong);
        }

        if let Some(msg) = &self.message {
            let y = if self.page == Page::Main { o.y + 490.0 } else { o.y + 480.0 };
            if self.page == Page::Main {
                centred(msg, y, 18.0, Color::new(1.0, 0.55, 0.4, 1.0));
            } else {
                draw_text(msg, o.x, y, 18.0, Color::new(1.0, 0.55, 0.4, 1.0));
            }
        }

        // Battlefield preview.
        if !self.rows().is_empty() {
            // Network games and matches with several enemies use a four-cornered map.
            let four_way = self.page == Page::Host || self.setup.opponents > 1;
            let key = (self.setup.map, self.setup.seed, four_way);
            if self.preview_for != Some(key) {
                let map = Map::generate_for(self.setup.seed, self.setup.map, four_way);
                self.preview = Some((render::minimap_texture(&map), map));
                self.preview_for = Some(key);
            }
        }
        if let (Some((tex, map)), false) = (&self.preview, self.rows().is_empty()) {
            let r = Rect::new(o.x + 600.0, o.y + 90.0, 360.0, 360.0);
            draw_texture_ex(tex, r.x, r.y, WHITE, DrawTextureParams { dest_size: Some(vec2(r.w, r.h)), ..Default::default() });
            draw_rectangle_lines(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 2.0, EDGE);
            let scale = r.w / map.size_px().x;
            for &t in &map.metal {
                let p = map.center(t) * scale;
                draw_rectangle(r.x + p.x - 1.5, r.y + p.y - 1.5, 3.0, 3.0, Color::new(0.85, 0.9, 1.0, 0.9));
            }
            let seats = if self.page == Page::Host { 4 } else { self.setup.opponents.clamp(1, 3) as usize + 1 };
            for (team, &s) in map.starts.iter().enumerate().take(seats) {
                let p = map.center(s) * scale;
                draw_circle(r.x + p.x, r.y + p.y, 7.0, TEAM_COLORS[team]);
                draw_circle_lines(r.x + p.x, r.y + p.y, 7.0, 2.0, WHITE);
                let label = match (self.page, team) {
                    (Page::Host, 0) => "You",
                    (Page::Host, 1) => "2nd",
                    (Page::Host, 2) => "3rd",
                    (Page::Host, _) => "4th",
                    (_, 0) => "You",
                    _ => "Enemy",
                };
                // Keep the label inside the frame when the base is near its right edge.
                let lw = measure_text(label, None, 16, 1.0).width;
                let lx = if p.x + 11.0 + lw > r.w { p.x - 11.0 - lw } else { p.x + 11.0 };
                draw_text(label, r.x + lx, r.y + p.y + 5.0, 16.0, WHITE);
            }
        }

        // While waiting for the network, everything else steps back.
        if let Some(lines) = &self.busy {
            draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.7));
            let h = 70.0 + lines.len() as f32 * 28.0;
            let r = Rect::new(sw / 2.0 - 330.0, sh / 2.0 - h / 2.0, 660.0, h);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.05, 0.06, 0.08, 1.0));
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, EDGE);
            for (i, line) in lines.iter().enumerate() {
                let (size, col) = if i == 0 { (24.0, TEXT) } else { (18.0, DIM) };
                centred(line, r.y + 40.0 + i as f32 * 28.0, size, col);
            }
            let keys = if self.can_begin { "Enter starts the match     Esc cancels" } else { "Esc cancels" };
            centred(keys, r.y + r.h - 16.0, 16.0, if self.can_begin { TEXT } else { DIM });
        }
    }
}
