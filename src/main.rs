//! Future Wars client: window, camera, input and the frame loop.
// No console window behind the game on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use future_wars::ai::{Ai, Difficulty};
use future_wars::defs::*;
use future_wars::map::*;
use future_wars::net::{self, Hosting, Joined, Joining, Session};
use future_wars::world::*;
use macroquad::prelude::*;

mod audio;
mod hud;
mod menu;
mod render;

use audio::{Audio, Cue};

use hud::Menu;

/// The side this computer plays: 0, except for the guest of a network game.
static ME: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn me() -> usize {
    ME.load(std::sync::atomic::Ordering::Relaxed)
}

fn set_me(team: usize) {
    ME.store(team, std::sync::atomic::Ordering::Relaxed);
}

/// What the player chose on the start screen.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Setup {
    pub map: MapKind,
    pub difficulty: Difficulty,
    pub seed: u64,
    /// Computer opponents in a single-player match (1 to 3).
    pub opponents: u8,
    /// Computer players in a network game being hosted (0 to 3).
    pub computers: u8,
    /// Who fights whom in a network game being hosted.
    pub teams: Teams,
}

const SAVE_VERSION: u32 = 4;

#[derive(serde::Serialize)]
struct SaveRef<'a> {
    version: u32,
    setup: Setup,
    world: &'a World,
    ais: &'a [Ai],
}

#[derive(serde::Deserialize)]
struct SaveGame {
    version: u32,
    setup: Setup,
    world: World,
    ais: Vec<Ai>,
}

/// One save slot, in the user's data directory (FUTURE_WARS_SAVE overrides it).
fn save_path() -> std::path::PathBuf {
    use std::path::PathBuf;
    if let Ok(p) = std::env::var("FUTURE_WARS_SAVE") {
        return p.into();
    }
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var("HOME").ok().map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("future-wars").join("save.bin")
}

fn read_save() -> Result<SaveGame, String> {
    let bytes = std::fs::read(save_path()).map_err(|_| "No saved game found.".to_string())?;
    let stale = || "The saved game is from a different version and cannot be loaded.".to_string();
    // The version comes first, so a stale file is recognised before anything else is read.
    let version: u32 = bincode::deserialize(&bytes).map_err(|_| stale())?;
    if version != SAVE_VERSION {
        return Err(stale());
    }
    let save: SaveGame = bincode::deserialize(&bytes).map_err(|_| stale())?;
    let sound = save.world.sane();
    if !sound || save.version != SAVE_VERSION {
        return Err("The saved game is damaged and cannot be loaded.".to_string());
    }
    Ok(save)
}

pub struct View {
    pub cam: Vec2,
    pub zoom: f32,
}

impl View {
    pub fn to_screen(&self, p: Vec2) -> Vec2 {
        (p - self.cam) * self.zoom + vec2(screen_width(), screen_height()) * 0.5
    }

    pub fn to_world(&self, s: Vec2) -> Vec2 {
        (s - vec2(screen_width(), screen_height()) * 0.5) / self.zoom + self.cam
    }
}

fn window_conf() -> Conf {
    Conf {
        window_title: "Future Wars".to_owned(),
        window_width: 1360,
        window_height: 840,
        ..Default::default()
    }
}

struct App {
    world: World,
    /// The computer opponents (none in a network game).
    ais: Vec<Ai>,
    /// Only used by the screenshot/demo mode, where the computer plays both sides.
    demo_ai: Option<Ai>,
    /// A network game: the other side is a person, and there is no computer opponent.
    net: Option<Session>,
    /// Seconds the network game has been held up waiting for the other side.
    stalled: f32,
    view: View,
    selection: Vec<u32>,
    groups: Vec<Vec<u32>>,
    drag_start: Option<Vec2>,
    placing: Option<Kind>,
    attack_mode: bool,
    paused: bool,
    speed: u32,
    show_help: bool,
    acc: f32,
    setup: Setup,
    patrol_mode: bool,
    /// U was pressed with a Landing Barge selected: the next click says where to land.
    unload_mode: bool,
    /// Set by F10: the frame loop goes back to the start screen.
    to_menu: bool,
    /// A short message at the top of the screen, with the time it was raised.
    toast: Option<(String, f64)>,
    /// Minimap pings (where, when).
    pings: Vec<(Vec2, f64)>,
    last_alert: f64,
    alert_pos: Option<Vec2>,
    /// Raised by the simulation this frame: (where, is an orbital strike).
    attacked: Option<(Vec2, bool)>,
    last_mouse: Vec2,
    fullscreen: bool,
    /// Sounds waiting to be played by the frame loop.
    heard: Vec<SoundEvent>,
    cues: Vec<Cue>,
    toggle_mute: bool,
    toggle_music: bool,
    announced: bool,
    sprites: render::Sprites,
    terrain: Texture2D,
    minimap: Texture2D,
    fog_img: Image,
    fog: Texture2D,
}

impl App {
    fn new(setup: Setup) -> App {
        let players = setup.opponents.clamp(1, 3) as usize + 1;
        let world = World::with_players(setup.seed, setup.map, players, false);
        let ais = (1..players).map(|t| Ai::with_difficulty(t, setup.seed.wrapping_add(t as u64 - 1), setup.difficulty)).collect();
        Self::from_parts(setup, world, ais)
    }

    fn from_parts(setup: Setup, world: World, ais: Vec<Ai>) -> App {
        let terrain = render::terrain_texture(&world.map);
        let minimap = render::minimap_texture(&world.map);
        let fog_img = Image::gen_image_color(world.map.w as u16, world.map.h as u16, BLACK);
        let fog = Texture2D::from_image(&fog_img);
        fog.set_filter(FilterMode::Linear);
        let cam = world.commander(me()).map_or(world.map.center(world.map.starts[me()]), |c| c.pos);
        App {
            world,
            ais,
            demo_ai: None,
            net: None,
            stalled: 0.0,
            view: View { cam, zoom: 1.0 },
            selection: vec![],
            groups: vec![vec![]; 10],
            drag_start: None,
            placing: None,
            attack_mode: false,
            paused: false,
            speed: 1,
            show_help: true,
            acc: 0.0,
            setup,
            patrol_mode: false,
            unload_mode: false,
            to_menu: false,
            toast: None,
            pings: vec![],
            last_alert: -100.0,
            alert_pos: None,
            attacked: None,
            last_mouse: mouse_position().into(),
            fullscreen: false,
            heard: vec![],
            cues: vec![],
            toggle_mute: false,
            toggle_music: false,
            announced: false,
            sprites: render::Sprites::load(),
            terrain,
            minimap,
            fog_img,
            fog,
        }
    }

    /// Gives a command to the player's own side: at once when playing alone,
    /// a moment later (on both computers together) in a network game.
    fn issue(&mut self, cmd: Command) {
        match &mut self.net {
            Some(session) => session.issue(cmd),
            None => {
                self.world.execute(me(), &cmd);
            }
        }
    }

    fn order(&mut self, ids: &[u32], order: Order, queue: bool) {
        if !ids.is_empty() {
            self.issue(Command::Order { ids: ids.to_vec(), order, queue });
        }
    }

    /// One frame of a network game: read the wire, step as far as the other
    /// side's commands allow (a little faster when behind), send our own.
    fn simulate_net(&mut self, dt: f32) {
        let Some(session) = &mut self.net else { return };
        session.receive(&mut self.world);
        self.acc = (self.acc + dt).min(0.5);
        let mut steps = (self.acc / DT) as u32;
        self.acc -= steps as f32 * DT;
        if session.lead(&self.world) > 4 {
            steps += 2;
        }
        self.simulate(steps);
        if let Some(session) = &mut self.net {
            if session.waiting {
                self.acc = 0.0;
                self.stalled += dt;
            } else {
                self.stalled = 0.0;
            }
            session.flush();
        }
    }

    fn simulate(&mut self, steps: u32) {
        for _ in 0..steps {
            if let Some(session) = &mut self.net {
                if !session.step(&mut self.world) {
                    break;
                }
            } else {
                for ai in self.ais.iter_mut() {
                    ai.update(&mut self.world);
                }
                if let Some(ai) = &mut self.demo_ai {
                    ai.update(&mut self.world);
                }
                self.world.step();
            }
            self.heard.extend(self.world.sounds.iter().copied());
            if let Some(s) = self.world.strikes.iter().find(|s| !self.world.allied(s.team, me()) && s.timer > LANCE_DELAY - 1.5 * DT) {
                self.attacked = Some((s.pos, true));
            } else if let (Some(a), None) = (self.world.alerts.iter().find(|a| a.0 == me()), self.attacked) {
                self.attacked = Some((a.1, false));
            }
        }
        self.heard.truncate(128);
        // Told once: either the match is decided, or this side is out of it.
        let out = !self.world.teams[me()].alive;
        if (self.world.winner.is_some() || out) && !self.announced {
            self.announced = true;
            self.cues.push(if self.world.won(me()) { Cue::Victory } else { Cue::Defeat });
            if out && self.world.winner.is_none() && self.net.is_some() {
                self.say("Your Overseer is lost. You can keep watching");
            }
        }
        if let Some(session) = &mut self.net {
            for team in std::mem::take(&mut session.left) {
                let text = format!("The {} player has left the game", TEAM_COLOUR_NAMES[team]);
                self.toast = Some((text, get_time()));
            }
        }
    }

    fn say(&mut self, text: &str) {
        self.toast = Some((text.to_string(), get_time()));
    }

    /// Tells the player about attacks they cannot see. Ordinary attacks are
    /// announced at most every ten seconds; an orbital strike always is.
    fn notify(&mut self) {
        let Some((pos, strike)) = self.attacked.take() else { return };
        let now = get_time();
        let s = self.view.to_screen(pos);
        let visible = s.x >= 0.0 && s.y >= hud::TOP_H && s.x <= screen_width() && s.y <= screen_height();
        if strike {
            self.say("Orbital strike incoming!  Tab to look");
        } else if visible || now - self.last_alert < 10.0 {
            return;
        } else {
            self.say("Under attack!  Tab to look");
        }
        self.last_alert = now;
        self.alert_pos = Some(pos);
        self.pings.push((pos, now));
        self.cues.push(Cue::Alert);
    }

    fn save(&mut self) {
        let path = save_path();
        let data = SaveRef { version: SAVE_VERSION, setup: self.setup, world: &self.world, ais: &self.ais };
        let result = bincode::serialize(&data).map_err(|e| e.to_string()).and_then(|bytes| {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            // Write beside the old save, then swap, so a failed write keeps the old one.
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
        });
        match result {
            Ok(()) => self.say("Game saved  (F9 loads it)"),
            Err(e) => {
                self.say(&format!("Could not save: {}", e));
                self.cues.push(Cue::Error);
            }
        }
    }

    fn from_save(save: SaveGame) -> App {
        let mut app = App::from_parts(save.setup, save.world, save.ais);
        app.show_help = false;
        app.announced = app.world.winner.is_some() || !app.world.teams[me()].alive;
        app
    }

    fn load(&mut self) {
        match read_save() {
            Ok(save) => {
                let fullscreen = self.fullscreen;
                *self = App::from_save(save);
                self.fullscreen = fullscreen;
                self.paused = true;
                self.say("Game loaded. Paused: press P to continue");
            }
            Err(e) => {
                self.say(&e);
                self.cues.push(Cue::Error);
            }
        }
    }

    fn entity_at(&self, wm: Vec2, pred: impl Fn(&Entity) -> bool) -> Option<u32> {
        self.world
            .entities
            .iter()
            .filter(|e| pred(e) && e.pos.distance(wm) <= e.kind.def().radius + 5.0)
            .min_by(|a, b| a.pos.distance(wm).total_cmp(&b.pos.distance(wm)))
            .map(|e| e.id)
    }

    /// Movers in the selection, each with its own spot in a loose block around p.
    fn formation(&self, p: Vec2) -> Vec<(u32, Vec2)> {
        let movers: Vec<(u32, Domain)> = self
            .world
            .entities
            .iter()
            .filter(|e| self.selection.contains(&e.id) && e.kind.def().speed > 0.0)
            .map(|e| (e.id, e.kind.def().domain))
            .collect();
        let cols = (movers.len() as f32).sqrt().ceil().max(1.0) as usize;
        let rows = movers.len().div_ceil(cols);
        movers
            .iter()
            .enumerate()
            .map(|(i, &(id, domain))| {
                let off = vec2((i % cols) as f32 - (cols as f32 - 1.0) / 2.0, (i / cols) as f32 - (rows as f32 - 1.0) / 2.0) * 30.0;
                let spot = p + off;
                (id, if self.world.map.passable_world_for(domain, spot) { spot } else { p })
            })
            .collect()
    }

    fn order_move(&mut self, p: Vec2, attack: bool, queue: bool) {
        for (id, spot) in self.formation(p) {
            let order = if attack { Order::AttackMove(spot) } else { Order::Move(spot) };
            self.order(&[id], order, queue);
        }
    }

    /// Each unit patrols between where it stands now and its spot around p.
    fn order_patrol(&mut self, p: Vec2, queue: bool) {
        for (id, spot) in self.formation(p) {
            if let Some(from) = self.world.entity(id).map(|e| e.pos) {
                self.order(&[id], Order::Patrol { from, to: spot }, queue);
            }
        }
    }

    fn right_click(&mut self, wm: Vec2, queue: bool) {
        if self.selection.is_empty() {
            return;
        }
        let sel = self.selection.clone();
        let any_mover = self.world.entities.iter().any(|e| sel.contains(&e.id) && e.kind.def().speed > 0.0);
        // A selected Orbital Lance (and nothing that moves) fires where you point.
        let lances: Vec<(u32, bool)> =
            self.world.entities.iter().filter(|e| sel.contains(&e.id) && e.kind == Kind::Lance && e.complete).map(|e| (e.id, e.charge >= 1.0)).collect();
        if !any_mover && !lances.is_empty() {
            match lances.iter().find(|l| l.1) {
                Some(&(id, _)) => {
                    self.issue(Command::Lance { id, target: wm });
                    self.cues.push(Cue::Order);
                    self.say("Orbital Lance fired");
                }
                None => {
                    self.cues.push(Cue::Error);
                    self.say("The Orbital Lance is still charging");
                }
            }
            return;
        }
        self.cues.push(Cue::Order);
        if let Some(id) = self.entity_at(wm, |e| !self.world.allied(e.team, me()) && e.seen[me()]) {
            self.order(&sel, Order::Attack(id), queue);
            return;
        }
        let has_builder = self.world.entities.iter().any(|e| sel.contains(&e.id) && e.kind.is_builder());
        if has_builder {
            let job = self.entity_at(wm, |e| e.team == me() && e.kind.is_structure() && (!e.complete || e.kind.is_factory()));
            if let Some(id) = job {
                self.order(&sel, Order::Assist(id), queue);
                return;
            }
            let wreck = self.world.wrecks.iter().find(|w| w.pos.distance(wm) <= w.radius + 6.0).map(|w| w.id);
            if let Some(id) = wreck {
                self.order(&sel, Order::Reclaim(id), queue);
                return;
            }
        }
        if any_mover {
            // Right-clicking one of your own units means "guard it".
            if let Some(id) = self.entity_at(wm, |e| e.team == me() && e.kind.def().speed > 0.0) {
                // Land units climb into a Landing Barge; everything else escorts it.
                let barge = self.world.entity(id).is_some_and(|e| e.kind == Kind::Transport && e.complete);
                let (riders, rest): (Vec<u32>, Vec<u32>) =
                    sel.iter().partition(|s| barge && self.world.entity(**s).is_some_and(|e| e.kind.can_board()));
                if !riders.is_empty() {
                    self.order(&riders, Order::Board(id), queue);
                }
                if rest.iter().any(|s| *s != id) {
                    self.order(&rest, Order::Guard(id), queue);
                }
                if !riders.is_empty() || rest.iter().any(|s| *s != id) {
                    return;
                }
            }
            self.order_move(wm, false, queue);
        } else {
            for id in sel {
                self.issue(Command::Rally { factory: id, at: wm });
            }
        }
    }

    fn press_button(&mut self, kind: Kind, menu: Menu, shift: bool) {
        if menu == Menu::None {
            return;
        }
        if hud::locked(&self.world, kind) {
            self.cues.push(Cue::Error);
            return;
        }
        self.cues.push(Cue::Click);
        match menu {
            Menu::Build => {
                self.placing = Some(kind);
                self.attack_mode = false;
                self.patrol_mode = false;
                self.unload_mode = false;
            }
            Menu::Factory(id) => {
                for _ in 0..if shift { 5 } else { 1 } {
                    self.issue(Command::Enqueue { factory: id, kind });
                }
            }
            Menu::None => {}
        }
    }

    fn placement_tile(&self, kind: Kind, wm: Vec2) -> (i32, i32) {
        let s = kind.def().size as f32;
        ((wm.x / TILE - s / 2.0 + 0.5).floor() as i32, (wm.y / TILE - s / 2.0 + 0.5).floor() as i32)
    }

    fn input(&mut self, dt: f32) {
        let m: Vec2 = mouse_position().into();
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl);

        if is_key_pressed(KeyCode::F1) || is_key_pressed(KeyCode::H) {
            self.show_help = !self.show_help;
        }
        if self.show_help {
            if is_mouse_button_pressed(MouseButton::Left) || is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Escape) {
                self.show_help = false;
            }
            self.last_mouse = m;
            return;
        }
        if is_key_pressed(KeyCode::F10) {
            self.to_menu = true;
            return;
        }
        let solo = self.net.is_none();
        if !solo && [KeyCode::F5, KeyCode::F9, KeyCode::P, KeyCode::Equal, KeyCode::Minus].iter().any(|k| is_key_pressed(*k)) {
            self.say("Saving, pausing and speed are for single-player games");
            self.cues.push(Cue::Error);
        }
        if solo && is_key_pressed(KeyCode::F5) {
            self.save();
        }
        if solo && is_key_pressed(KeyCode::F9) {
            self.load();
            return;
        }
        let over = self.world.winner.is_some() || !self.world.teams[me()].alive;
        if solo && over && is_key_pressed(KeyCode::R) {
            let fullscreen = self.fullscreen;
            *self = App::new(Setup { seed: self.setup.seed.wrapping_add(1), ..self.setup });
            self.show_help = false;
            self.fullscreen = fullscreen;
            return;
        }

        // Camera. Edge scrolling only in fullscreen, where the pointer cannot leave.
        if is_key_pressed(KeyCode::F11) {
            self.fullscreen = !self.fullscreen;
            set_fullscreen(self.fullscreen);
        }
        let mut pan = Vec2::ZERO;
        let (sw, sh) = (screen_width(), screen_height());
        let edge = self.fullscreen;
        if is_key_down(KeyCode::Left) || (edge && m.x <= 2.0) {
            pan.x -= 1.0;
        }
        if is_key_down(KeyCode::Right) || (edge && m.x >= sw - 3.0) {
            pan.x += 1.0;
        }
        if is_key_down(KeyCode::Up) || (edge && m.y <= 2.0) {
            pan.y -= 1.0;
        }
        if is_key_down(KeyCode::Down) || (edge && m.y >= sh - 3.0) {
            pan.y += 1.0;
        }
        self.view.cam += pan * 700.0 * dt / self.view.zoom;
        if is_mouse_button_down(MouseButton::Middle) {
            self.view.cam -= (m - self.last_mouse) / self.view.zoom;
        }
        self.last_mouse = m;
        let wheel = mouse_wheel().1;
        if wheel != 0.0 {
            let before = self.view.to_world(m);
            self.view.zoom = (self.view.zoom * if wheel > 0.0 { 1.12 } else { 1.0 / 1.12 }).clamp(0.3, 2.5);
            self.view.cam += before - self.view.to_world(m);
        }
        if is_key_pressed(KeyCode::Space) {
            if let Some(c) = self.world.commander(me()) {
                self.view.cam = c.pos;
            }
        }
        if is_key_pressed(KeyCode::Tab) {
            if let Some(p) = self.alert_pos {
                self.view.cam = p;
            }
        }
        self.view.cam = self.view.cam.clamp(Vec2::ZERO, self.world.map.size_px());

        // Selection only ever holds the player's living things.
        let world = &self.world;
        self.selection.retain(|id| world.entity(*id).is_some_and(|e| e.team == me()));
        let menu = hud::menu(&self.world, &self.selection);
        if menu != Menu::Build {
            self.placing = None;
        }

        // Keys.
        if is_key_pressed(KeyCode::M) {
            self.toggle_mute = true;
        }
        if is_key_pressed(KeyCode::N) {
            self.toggle_music = true;
        }
        if solo && is_key_pressed(KeyCode::P) {
            self.paused = !self.paused;
        }
        if !solo {
            // One shared clock: nobody pauses or fast-forwards a network game.
        } else if is_key_pressed(KeyCode::Equal) || is_key_pressed(KeyCode::KpAdd) {
            self.speed = (self.speed + 1).min(4);
        }
        if solo && (is_key_pressed(KeyCode::Minus) || is_key_pressed(KeyCode::KpSubtract)) {
            self.speed = (self.speed - 1).max(1);
        }
        if is_key_pressed(KeyCode::Escape) {
            if self.placing.is_some() || self.attack_mode || self.patrol_mode || self.unload_mode {
                self.placing = None;
                self.attack_mode = false;
                self.patrol_mode = false;
                self.unload_mode = false;
            } else {
                self.selection.clear();
            }
        }
        if is_key_pressed(KeyCode::S) {
            self.issue(Command::Stop { ids: self.selection.clone() });
        }
        if is_key_pressed(KeyCode::A) && !self.selection.is_empty() {
            self.attack_mode = true;
            self.patrol_mode = false;
            self.unload_mode = false;
            self.placing = None;
        }
        if is_key_pressed(KeyCode::F) && !self.selection.is_empty() {
            self.patrol_mode = true;
            self.attack_mode = false;
            self.unload_mode = false;
            self.placing = None;
        }
        if is_key_pressed(KeyCode::U) {
            let world = &self.world;
            let barges = self.selection.iter().filter_map(|id| world.entity(*id)).filter(|e| e.kind == Kind::Transport);
            if barges.clone().any(|e| !e.cargo.is_empty()) {
                self.unload_mode = true;
                self.attack_mode = false;
                self.patrol_mode = false;
                self.placing = None;
            } else if barges.count() > 0 {
                self.say("The barge is empty");
                self.cues.push(Cue::Error);
            }
        }
        for ((_, kind), hot) in hud::buttons(menu, &self.world).into_iter().zip(hud::HOTKEYS) {
            if is_key_pressed(hot.0) {
                self.press_button(kind, menu, shift);
            }
        }
        const DIGITS: [KeyCode; 9] = [
            KeyCode::Key1, KeyCode::Key2, KeyCode::Key3, KeyCode::Key4, KeyCode::Key5,
            KeyCode::Key6, KeyCode::Key7, KeyCode::Key8, KeyCode::Key9,
        ];
        for (i, key) in DIGITS.iter().enumerate() {
            if is_key_pressed(*key) {
                if ctrl {
                    self.groups[i] = self.selection.clone();
                } else if !self.groups[i].is_empty() {
                    self.selection = self.groups[i].clone();
                    self.placing = None;
                }
            }
        }

        // Mouse.
        let wm = self.view.to_world(m);
        let on_ui = hud::over_ui(m);
        let on_map = hud::minimap_rect().contains(m);
        if is_mouse_button_pressed(MouseButton::Left) {
            if on_ui {
                if let Some((_, kind)) = hud::buttons(menu, &self.world).into_iter().find(|(r, _)| r.contains(m)) {
                    self.press_button(kind, menu, shift);
                }
            } else if let Some(kind) = self.placing {
                let (tx, ty) = self.placement_tile(kind, wm);
                if self.world.map.can_place(kind, tx, ty) {
                    let sel = self.selection.clone();
                    self.order(&sel, Order::Build { kind, tx, ty, id: None }, shift);
                    self.cues.push(Cue::Order);
                    if !shift {
                        self.placing = None;
                    }
                } else {
                    self.cues.push(Cue::Error);
                }
            } else if self.attack_mode {
                self.order_move(wm, true, shift);
                self.cues.push(Cue::Order);
                self.attack_mode = false;
            } else if self.patrol_mode {
                self.order_patrol(wm, shift);
                self.cues.push(Cue::Order);
                self.patrol_mode = false;
            } else if self.unload_mode {
                let sel = self.selection.clone();
                self.order(&sel, Order::Unload(wm), shift);
                self.cues.push(Cue::Order);
                self.unload_mode = false;
            } else {
                self.drag_start = Some(m);
            }
        }
        if on_map && is_mouse_button_down(MouseButton::Left) && self.drag_start.is_none() {
            self.view.cam = hud::minimap_to_world(&self.world, m);
        }
        if is_mouse_button_released(MouseButton::Left) {
            if let Some(start) = self.drag_start.take() {
                let mut picked: Vec<u32> = vec![];
                if start.distance(m) < 6.0 {
                    picked.extend(self.entity_at(wm, |e| e.team == me()));
                } else {
                    let rect = Rect::new(start.x.min(m.x), start.y.min(m.y), (start.x - m.x).abs(), (start.y - m.y).abs());
                    let inside = |e: &&Entity| e.team == me() && rect.contains(self.view.to_screen(e.pos));
                    picked = self.world.entities.iter().filter(inside).filter(|e| !e.kind.is_structure()).map(|e| e.id).collect();
                    if picked.is_empty() {
                        picked.extend(self.world.entities.iter().find(inside).map(|e| e.id));
                    }
                }
                if !picked.is_empty() {
                    self.cues.push(Cue::Click);
                }
                if shift {
                    for id in picked {
                        if !self.selection.contains(&id) {
                            self.selection.push(id);
                        }
                    }
                } else {
                    self.selection = picked;
                }
            }
        }
        if is_mouse_button_pressed(MouseButton::Right) {
            if self.placing.is_some() || self.attack_mode || self.patrol_mode || self.unload_mode {
                self.placing = None;
                self.attack_mode = false;
                self.patrol_mode = false;
                self.unload_mode = false;
            } else if on_map {
                let p = hud::minimap_to_world(&self.world, m);
                self.order_move(p, false, shift);
                if !self.selection.is_empty() {
                    self.cues.push(Cue::Order);
                }
            } else if on_ui {
                if let (Menu::Factory(id), Some((_, kind))) = (menu, hud::buttons(menu, &self.world).into_iter().find(|(r, _)| r.contains(m))) {
                    self.issue(Command::Dequeue { factory: id, kind });
                }
            } else {
                self.right_click(wm, shift);
            }
        }
    }

    fn draw(&mut self) {
        clear_background(Color::new(0.02, 0.025, 0.035, 1.0));
        let time = get_time() as f32;
        render::update_fog_image(&mut self.fog_img, &self.world.teams[me()].fog);
        self.fog.update(&self.fog_img);
        render::draw_world(&self.world, &self.view, &self.sprites, &self.terrain, &self.fog, time, &self.selection);

        let m: Vec2 = mouse_position().into();
        let wm = self.view.to_world(m);
        if let Some(kind) = self.placing {
            let (tx, ty) = self.placement_tile(kind, wm);
            let ok = self.world.map.can_place(kind, tx, ty);
            let s = kind.def().size as f32 * TILE * self.view.zoom;
            let tl = self.view.to_screen(vec2(tx as f32 * TILE, ty as f32 * TILE));
            let col = if ok { Color::new(0.3, 1.0, 0.4, 1.0) } else { Color::new(1.0, 0.3, 0.25, 1.0) };
            draw_rectangle(tl.x, tl.y, s, s, Color::new(col.r, col.g, col.b, 0.25));
            draw_rectangle_lines(tl.x, tl.y, s, s, 2.0, col);
            draw_text(kind.def().name, tl.x, tl.y - 6.0, 16.0, col);
        }
        if self.attack_mode {
            draw_circle_lines(m.x, m.y, 10.0, 2.0, RED);
            draw_line(m.x - 14.0, m.y, m.x + 14.0, m.y, 1.5, RED);
            draw_line(m.x, m.y - 14.0, m.x, m.y + 14.0, 1.5, RED);
        }
        if self.patrol_mode {
            let col = Color::new(1.0, 0.65, 0.2, 1.0);
            draw_circle_lines(m.x, m.y, 10.0, 2.0, col);
            draw_text("patrol", m.x + 14.0, m.y - 8.0, 16.0, col);
        }
        if self.unload_mode {
            let col = Color::new(0.4, 0.8, 1.0, 1.0);
            draw_circle_lines(m.x, m.y, 10.0, 2.0, col);
            draw_text("land here", m.x + 14.0, m.y - 8.0, 16.0, col);
        }
        if let Some(start) = self.drag_start {
            if start.distance(m) >= 6.0 {
                let (x, y) = (start.x.min(m.x), start.y.min(m.y));
                let (w, h) = ((start.x - m.x).abs(), (start.y - m.y).abs());
                draw_rectangle(x, y, w, h, Color::new(0.4, 1.0, 0.5, 0.12));
                draw_rectangle_lines(x, y, w, h, 1.5, Color::new(0.4, 1.0, 0.5, 0.9));
            }
        }

        let menu = hud::menu(&self.world, &self.selection);
        hud::draw(&self.world, &self.view, &self.sprites, &self.minimap, &self.fog, &self.selection, menu, self.speed as f32, self.paused);

        // Minimap pings and the message line.
        let now = get_time();
        self.pings.retain(|p| now - p.1 < 6.0);
        for (pos, at) in &self.pings {
            let c = hud::world_to_minimap(&self.world, *pos);
            let k = ((now - at) % 1.0) as f32;
            draw_circle_lines(c.x, c.y, 4.0 + 14.0 * k, 2.0, Color::new(1.0, 0.3, 0.25, 1.0 - k));
            draw_circle(c.x, c.y, 3.0, Color::new(1.0, 0.3, 0.25, 1.0));
        }
        if let Some((text, at)) = &self.toast {
            let age = now - at;
            if age < 4.0 {
                let d = measure_text(text, None, 20, 1.0);
                let x = (screen_width() - d.width) / 2.0;
                let y = hud::TOP_H + 14.0;
                draw_rectangle(x - 12.0, y, d.width + 24.0, 30.0, Color::new(0.05, 0.06, 0.08, 0.85));
                draw_text(text, x, y + 21.0, 20.0, Color::new(1.0, 0.9, 0.6, (4.0 - age).min(1.0) as f32));
            }
        }

        let beaten = self.net.is_none() && !self.world.teams[me()].alive;
        // Alone against computers there is nothing to watch once you are out.
        if let Some(winner) = self.world.winner.or(beaten.then_some(usize::MAX)) {
            let (title, col) = if self.world.won(me()) {
                ("VICTORY", Color::new(0.4, 1.0, 0.5, 1.0))
            } else {
                ("DEFEAT", Color::new(1.0, 0.4, 0.3, 1.0))
            };
            let friends = (0..self.world.teams.len()).filter(|t| self.world.allied(*t, winner)).count();
            let line = match TEAM_NAMES.get(winner) {
                Some(_) if friends > 1 && self.world.won(me()) => "Your team holds the field.".to_string(),
                Some(_) if friends > 1 => "The enemy team holds the field.".to_string(),
                Some(name) => format!("The {} holds the field.", name),
                None => "Your Overseer is lost.".to_string(),
            };
            let keys = if self.net.is_some() { "F10 main menu" } else { "R new battlefield    F10 main menu" };
            hud::draw_center(&[(title, 54.0, col), (&line, 20.0, WHITE), (keys, 18.0, GRAY)]);
        } else if let Some(why) = self.net.as_ref().and_then(|s| s.closed.clone()) {
            hud::draw_center(&[("GAME OVER", 40.0, WHITE), (&why, 20.0, WHITE), ("F10 main menu", 18.0, GRAY)]);
        } else if self.net.as_ref().is_some_and(|s| s.waiting) && self.stalled > 0.7 {
            hud::draw_center(&[("Waiting for the other players...", 22.0, WHITE)]);
        } else if self.show_help {
            hud::draw_center(&hud::help_lines());
        }
    }
}

fn main() {
    // The window is an X11 window. Without DISPLAY (an SSH session, a bare
    // console) there is nowhere to open it, so say so instead of crashing.
    if cfg!(target_os = "linux") && std::env::var("DISPLAY").map_or(true, |d| d.is_empty()) {
        eprintln!("Future Wars needs a graphical session, but DISPLAY is not set in this shell.");
        eprintln!("If a desktop is running on this machine, try:  DISPLAY=:0 cargo run --release");
        eprintln!("(the window opens on that machine's own screen).");
        std::process::exit(1);
    }
    macroquad::Window::from_config(window_conf(), run());
}

/// What the start screen is waiting for, if anything.
enum Lobby {
    Idle,
    /// Hosting: people gather here until the host starts the match.
    Host(Hosting),
    /// Joining, with the address for the status line.
    Join(Joining, String),
}

fn env_setup(seed: u64) -> Setup {
    let map = match std::env::var("FUTURE_WARS_MAP").as_deref() {
        Ok("channel") => MapKind::Channel,
        Ok("sea") => MapKind::InlandSea,
        Ok("islands") => MapKind::Islands,
        _ => MapKind::Continent,
    };
    let difficulty = match std::env::var("FUTURE_WARS_DIFFICULTY").as_deref() {
        Ok("easy") => Difficulty::Easy,
        Ok("hard") => Difficulty::Hard,
        _ => Difficulty::Normal,
    };
    let opponents = std::env::var("FUTURE_WARS_OPPONENTS").ok().and_then(|s| s.parse().ok()).unwrap_or(1u8).clamp(1, 3);
    let computers = std::env::var("FUTURE_WARS_COMPUTERS").ok().and_then(|s| s.parse().ok()).unwrap_or(0u8).min(3);
    let teams = match std::env::var("FUTURE_WARS_TEAMS").as_deref() {
        Ok("coop") => Teams::Coop,
        Ok("pairs") => Teams::Pairs,
        _ => Teams::FreeForAll,
    };
    Setup { map, difficulty, seed, opponents, computers, teams }
}

/// The first thing a network player is told: their colour and who is on their team.
fn side_note(world: &World, team: usize) -> String {
    let friends: Vec<&str> = (0..world.teams.len()).filter(|t| *t != team && world.allied(*t, team)).map(|t| TEAM_COLOUR_NAMES[t]).collect();
    let mut note = format!("The match begins. You are the {} side", TEAM_COLOUR_NAMES[team]);
    if !friends.is_empty() {
        note += &format!(", allied with {}", friends.join(" and "));
    }
    note
}

async fn run() {
    // An optional first argument fixes the seed offered on the start screen.
    let seed = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| (macroquad::miniquad::date::now() * 1000.0) as u64 % 1_000_000);
    let mut audio = Audio::load().await;
    let mut screen = menu::MenuScreen::new(env_setup(seed), save_path().exists());
    let mut app: Option<App> = None;
    if let Ok(page) = std::env::var("FUTURE_WARS_SHOT_MENU") {
        screen.open(&page);
    }
    let mut lobby = Lobby::Idle;
    // Debug hooks for trying a network game on one machine:
    // FUTURE_WARS_AUTOHOST=1 hosts at once, FUTURE_WARS_AUTOJOIN=<address> joins,
    // FUTURE_WARS_SNAP=<file.png> saves a frame after FUTURE_WARS_SNAP_SECS and quits.
    // FUTURE_WARS_AUTOHOST=<n> starts the match once n players are in the lobby.
    let autostart: Option<usize> = std::env::var("FUTURE_WARS_AUTOHOST").ok().map(|s| s.parse().unwrap_or(2));
    let mut auto = if autostart.is_some() {
        menu::Choice::Host
    } else if let Ok(addr) = std::env::var("FUTURE_WARS_AUTOJOIN") {
        menu::Choice::Join(addr)
    } else {
        menu::Choice::None
    };
    let snap = std::env::var("FUTURE_WARS_SNAP").ok();
    let snap_at: f64 = std::env::var("FUTURE_WARS_SNAP_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(5.0);

    // Debug hook: FUTURE_WARS_SHOT=<file.png> plays AI against AI for
    // FUTURE_WARS_SHOT_SECS seconds, saves one frame and quits. FUTURE_WARS_MAP
    // (channel, sea, islands) and FUTURE_WARS_DIFFICULTY choose the match; FUTURE_WARS_SHOT_MENU
    // captures the start screen instead; FUTURE_WARS_SHOT_RELOAD saves the
    // match and loads it back before drawing.
    let shot = std::env::var("FUTURE_WARS_SHOT").ok();
    if shot.is_some() {
        audio.self_test();
        audio.toggle_mute();
    }
    if shot.is_some() && std::env::var("FUTURE_WARS_SHOT_MENU").is_err() {
        let mut a = App::new(screen.setup);
        let secs: f32 = std::env::var("FUTURE_WARS_SHOT_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(240.0);
        a.demo_ai = Some(Ai::new(me(), seed.wrapping_add(99)));
        a.show_help = false;
        a.simulate((secs / DT) as u32);
        if std::env::var("FUTURE_WARS_SHOT_RELOAD").is_ok() {
            a.save();
            a.load();
            a.paused = false;
        }
        a.heard.clear();
        a.cues.clear();
        a.selection = a.world.entities.iter().filter(|e| e.team == me() && e.kind.is_builder()).map(|e| e.id).take(1).collect();
        if let Ok(z) = std::env::var("FUTURE_WARS_SHOT_ZOOM") {
            a.view.zoom = z.parse().unwrap_or(1.0);
        }
        if std::env::var("FUTURE_WARS_SHOT_CENTER").is_ok() {
            a.view.cam = a.world.map.size_px() / 2.0;
        }
        // FUTURE_WARS_SHOT_BARGE: look at (and select) the player's fullest Landing Barge.
        if std::env::var("FUTURE_WARS_SHOT_BARGE").is_ok() {
            let barge = a.world.entities.iter().filter(|e| e.team == me() && e.kind == Kind::Transport).max_by_key(|e| e.cargo.len());
            if let Some(e) = barge {
                a.view.cam = e.pos;
                a.selection = vec![e.id];
            }
        }
        app = Some(a);
    }
    if shot.is_none() {
        audio.start_music();
    }
    let mut frame = 0u32;

    loop {
        let dt = get_frame_time().min(0.1);
        match &mut app {
            None => {
                // Waiting on the network: keep the lobby going and the status lines current.
                let mut begin = false;
                match &mut lobby {
                    Lobby::Idle => {}
                    Lobby::Host(hosting) => {
                        hosting.poll();
                        let n = hosting.players();
                        let computers = screen.setup.computers.min(3) as usize;
                        hosting.room = MAX_TEAMS - computers;
                        let here = net::local_address().unwrap_or_else(|| "this computer's address".to_string());
                        screen.can_begin = n + computers >= 2;
                        let with = match computers {
                            0 => String::new(),
                            1 => "   (plus 1 computer)".to_string(),
                            k => format!("   (plus {k} computers)"),
                        };
                        screen.busy = Some(vec![
                            format!("Players in the lobby: {n} of {}{with}", hosting.room),
                            format!("On your network they join:  {here}"),
                            format!("Over the internet: forward TCP port {} to this computer", hosting.port),
                            "and give them your public address.".to_string(),
                        ]);
                        begin = autostart.is_some_and(|want| n >= want);
                    }
                    Lobby::Join(joining, address) => match joining.poll() {
                        Ok(Joined::Connecting) => screen.busy = Some(vec![format!("Connecting to {address}")]),
                        Ok(Joined::Waiting(n)) => {
                            screen.busy = Some(vec![format!("In the lobby: {n} of {MAX_TEAMS} players"), "Waiting for the host to start the match.".to_string()]);
                        }
                        Ok(Joined::Ready(ready)) => {
                            let (session, world) = *ready;
                            lobby = Lobby::Idle;
                            set_me(session.team);
                            let setup = Setup { map: world.map.kind, ..screen.setup };
                            let mut a = App::from_parts(setup, world, vec![]);
                            let note = side_note(&a.world, session.team);
                            a.say(&note);
                            a.net = Some(session);
                            a.show_help = false;
                            screen.busy = None;
                            audio.cue(Cue::Click);
                            app = Some(a);
                            continue;
                        }
                        Err(why) => {
                            lobby = Lobby::Idle;
                            screen.busy = None;
                            screen.message = Some(why);
                            audio.cue(Cue::Error);
                        }
                    },
                }
                let choice = match std::mem::replace(&mut auto, menu::Choice::None) {
                    _ if begin => menu::Choice::Begin,
                    menu::Choice::None if shot.is_none() => screen.update(),
                    forced => forced,
                };
                if is_key_pressed(KeyCode::M) {
                    audio.toggle_mute();
                }
                if is_key_pressed(KeyCode::N) {
                    audio.toggle_music();
                }
                screen.draw();
                match choice {
                    menu::Choice::None => {}
                    menu::Choice::Quit => break,
                    menu::Choice::Start => {
                        audio.cue(Cue::Click);
                        set_me(0);
                        app = Some(App::new(screen.setup));
                    }
                    menu::Choice::Host => match Hosting::open(net::DEFAULT_PORT) {
                        Ok(hosting) => {
                            audio.cue(Cue::Click);
                            lobby = Lobby::Host(hosting);
                        }
                        Err(why) => {
                            audio.cue(Cue::Error);
                            screen.message = Some(why);
                        }
                    },
                    menu::Choice::Begin => {
                        if let Lobby::Host(hosting) = std::mem::replace(&mut lobby, Lobby::Idle) {
                            let humans = hosting.players();
                            let computers = (screen.setup.computers as usize).min(MAX_TEAMS - humans);
                            if humans + computers < 2 {
                                lobby = Lobby::Host(hosting);
                            } else {
                                // Network games always use a four-cornered map, whoever turns up.
                                // People take the first sides, computers the rest.
                                let s = screen.setup;
                                let mut world = World::with_players(s.seed, s.map, humans + computers, true);
                                world.set_alliances(&s.teams.alliances(humans, computers));
                                let ais = (humans..humans + computers).map(|t| Ai::with_difficulty(t, s.seed.wrapping_add(t as u64), s.difficulty)).collect();
                                let session = hosting.start(&world, ais);
                                set_me(0);
                                let mut a = App::from_parts(screen.setup, world, vec![]);
                                a.net = Some(session);
                                a.show_help = false;
                                let note = side_note(&a.world, 0);
                                a.say(&note);
                                screen.busy = None;
                                audio.cue(Cue::Click);
                                app = Some(a);
                                continue;
                            }
                        }
                    }
                    menu::Choice::Join(address) => {
                        audio.cue(Cue::Click);
                        lobby = Lobby::Join(Joining::start(&address), address);
                    }
                    menu::Choice::Cancel => {
                        lobby = Lobby::Idle;
                        screen.busy = None;
                    }
                    menu::Choice::Load => match read_save() {
                        Ok(save) => {
                            audio.cue(Cue::Click);
                            set_me(0);
                            app = Some(App::from_save(save));
                        }
                        Err(e) => {
                            audio.cue(Cue::Error);
                            screen.message = Some(e);
                        }
                    },
                }
            }
            Some(a) => {
                if shot.is_none() {
                    a.input(dt);
                }
                if a.net.is_some() {
                    a.simulate_net(dt);
                } else if !a.paused && !a.show_help {
                    a.acc += dt * a.speed as f32;
                    let steps = ((a.acc / DT) as u32).min(12);
                    a.acc -= steps as f32 * DT;
                    a.simulate(steps);
                }
                a.notify();
                if std::mem::take(&mut a.toggle_mute) {
                    audio.toggle_mute();
                }
                if std::mem::take(&mut a.toggle_music) {
                    audio.toggle_music();
                }
                for ev in std::mem::take(&mut a.heard) {
                    audio.world(&ev, &a.world, &a.view);
                }
                for cue in std::mem::take(&mut a.cues) {
                    audio.cue(cue);
                }
                a.draw();
                if a.to_menu {
                    screen = menu::MenuScreen::new(a.setup, save_path().exists());
                    app = None;
                    set_me(0);
                }
            }
        }
        audio.update();
        frame += 1;
        if let (Some(path), true) = (&shot, frame == 6) {
            let mut img = get_screen_data();
            img.bytes.chunks_exact_mut(4).for_each(|p| p[3] = 255);
            img.export_png(path);
            break;
        }
        if let (Some(path), true) = (&snap, get_time() >= snap_at) {
            let mut img = get_screen_data();
            img.bytes.chunks_exact_mut(4).for_each(|p| p[3] = 255);
            img.export_png(path);
            break;
        }
        next_frame().await
    }
}
