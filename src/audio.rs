//! Sound playback. Clips are embedded in the binary; see assets/CREDITS.md.
use crate::View;
use future_wars::world::{Sfx, SoundEvent, World};
use macroquad::audio::{load_sound_from_bytes, play_sound, set_sound_volume, PlaySoundParams, Sound};
use macroquad::prelude::get_time;

/// Interface sounds that do not come from the battlefield.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Click,
    Order,
    Error,
    Victory,
    Defeat,
    /// Something of yours is under attack off-screen.
    Alert,
}

const MUSIC_VOLUME: f32 = 0.22;

pub struct Audio {
    /// Silences everything, music included.
    muted: bool,
    music_on: bool,
    music_started: bool,
    /// Playlist: each track with its length in seconds; they alternate.
    tracks: Vec<(Sound, f64)>,
    current: usize,
    next_at: f64,
    laser: Vec<Sound>,
    light: Vec<Sound>,
    heavy: Vec<Sound>,
    artillery: Sound,
    rocket: Sound,
    hit: Vec<Sound>,
    explosion: Vec<Sound>,
    big_explosion: Sound,
    build_done: Sound,
    unit_ready: Sound,
    click: Sound,
    order: Sound,
    error: Sound,
    victory: Sound,
    defeat: Sound,
    alert: Sound,
    /// When each battlefield sound last played, to keep big fights from
    /// turning into one continuous roar.
    last: [f64; 10],
    counter: usize,
}

macro_rules! clip {
    ($name:literal) => {
        load_sound_from_bytes(include_bytes!(concat!("../assets/sounds/", $name, ".wav")))
            .await
            .expect(concat!("embedded sound ", $name))
    };
}

impl Audio {
    pub async fn load() -> Audio {
        Audio {
            muted: false,
            music_on: true,
            music_started: false,
            tracks: vec![
                (
                    load_sound_from_bytes(include_bytes!("../assets/music/determined_pursuit.ogg")).await.expect("embedded music"),
                    108.0,
                ),
                (
                    load_sound_from_bytes(include_bytes!("../assets/music/qazijamjam.ogg")).await.expect("embedded music"),
                    234.1,
                ),
            ],
            current: 0,
            next_at: 0.0,
            laser: vec![clip!("shot_laser_0"), clip!("shot_laser_1")],
            light: vec![clip!("shot_light_0"), clip!("shot_light_1"), clip!("shot_light_2")],
            heavy: vec![clip!("shot_heavy_0"), clip!("shot_heavy_1")],
            artillery: clip!("shot_artillery"),
            rocket: clip!("shot_rocket"),
            hit: vec![clip!("hit_0"), clip!("hit_1")],
            explosion: vec![clip!("explosion_0"), clip!("explosion_1"), clip!("explosion_2")],
            big_explosion: clip!("big_explosion"),
            build_done: clip!("build_done"),
            unit_ready: clip!("unit_ready"),
            click: clip!("click"),
            order: clip!("order"),
            error: clip!("error"),
            victory: clip!("victory"),
            defeat: clip!("defeat"),
            alert: clip!("alert"),
            last: [f64::MIN; 10],
            counter: 0,
        }
    }

    /// Starts the background music (once).
    pub fn start_music(&mut self) {
        if !self.music_started {
            self.music_started = true;
            self.play_track(0);
        }
    }

    fn play_track(&mut self, index: usize) {
        self.current = index;
        let (track, length) = &self.tracks[index];
        play_sound(track, PlaySoundParams { looped: false, volume: self.music_volume() });
        // A short breath of silence between tracks.
        self.next_at = get_time() + length + 2.0;
    }

    /// Call every frame: moves on to the next track when the current one ends.
    pub fn update(&mut self) {
        if self.music_started && get_time() >= self.next_at {
            self.play_track((self.current + 1) % self.tracks.len());
        }
    }

    fn music_volume(&self) -> f32 {
        if self.muted || !self.music_on { 0.0 } else { MUSIC_VOLUME }
    }

    fn apply_music_volume(&self) {
        for (track, _) in &self.tracks {
            set_sound_volume(track, self.music_volume());
        }
    }

    /// M: everything on or off.
    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.apply_music_volume();
    }

    /// N: music on or off, effects stay.
    pub fn toggle_music(&mut self) {
        self.music_on = !self.music_on;
        self.apply_music_volume();
    }

    fn play(&self, sound: &Sound, volume: f32) {
        if !self.muted {
            play_sound(sound, PlaySoundParams { looped: false, volume });
        }
    }

    /// Plays a battlefield sound if the player could perceive it: combat must
    /// be in view of their forces, and gets quieter away from the camera.
    pub fn world(&mut self, ev: &SoundEvent, w: &World, view: &View) {
        let own_notice = matches!(ev.sfx, Sfx::BuildDone | Sfx::UnitReady);
        let (base, gap) = match ev.sfx {
            Sfx::ShotLight => (0.22, 0.07),
            Sfx::ShotHeavy => (0.3, 0.09),
            Sfx::ShotArtillery => (0.6, 0.12),
            Sfx::ShotRocket => (0.32, 0.1),
            Sfx::Hit => (0.14, 0.11),
            Sfx::Explosion => (0.5, 0.09),
            Sfx::BigExplosion => (0.85, 0.15),
            Sfx::BuildDone => (0.45, 0.25),
            Sfx::UnitReady => (0.4, 0.25),
            Sfx::ShotLaser => (0.26, 0.07),
        };
        let volume = if own_notice {
            if ev.team != crate::me() {
                return;
            }
            base
        } else {
            if w.fog_at(crate::me(), ev.pos) != 2 {
                return;
            }
            let reach = 350.0 + 700.0 / view.zoom;
            base * (1.0 - view.cam.distance(ev.pos) / reach).clamp(0.0, 1.0)
        };
        let slot = ev.sfx as usize;
        let now = get_time();
        if volume < 0.02 || now - self.last[slot] < gap {
            return;
        }
        self.last[slot] = now;
        self.counter = self.counter.wrapping_add(1);
        let pick = |v: &Vec<Sound>| v[self.counter % v.len()].clone();
        let sound = match ev.sfx {
            Sfx::ShotLight => pick(&self.light),
            Sfx::ShotHeavy => pick(&self.heavy),
            Sfx::ShotArtillery => self.artillery.clone(),
            Sfx::ShotRocket => self.rocket.clone(),
            Sfx::Hit => pick(&self.hit),
            Sfx::Explosion => pick(&self.explosion),
            Sfx::BigExplosion => self.big_explosion.clone(),
            Sfx::BuildDone => self.build_done.clone(),
            Sfx::UnitReady => self.unit_ready.clone(),
            Sfx::ShotLaser => pick(&self.laser),
        };
        self.play(&sound, volume);
    }

    pub fn cue(&self, cue: Cue) {
        let (sound, volume) = match cue {
            Cue::Click => (&self.click, 0.35),
            Cue::Order => (&self.order, 0.3),
            Cue::Error => (&self.error, 0.4),
            Cue::Victory => (&self.victory, 0.7),
            Cue::Defeat => (&self.defeat, 0.7),
            Cue::Alert => (&self.alert, 0.5),
        };
        self.play(sound, volume);
    }

    /// Pushes every clip through the mixer silently (used by the screenshot mode
    /// to prove they all decode and play).
    pub fn self_test(&self) {
        let groups = [&self.light, &self.heavy, &self.hit, &self.explosion, &self.laser];
        let singles = [
            &self.artillery, &self.rocket, &self.big_explosion, &self.build_done, &self.unit_ready,
            &self.click, &self.order, &self.error, &self.victory, &self.defeat, &self.tracks[0].0, &self.tracks[1].0,
        ];
        for s in groups.into_iter().flatten().chain(singles) {
            play_sound(s, PlaySoundParams { looped: false, volume: 0.0 });
        }
    }
}
