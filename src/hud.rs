//! Screen-space interface: resource bar, minimap, command panel, overlays.
use crate::render::{Sprites, TEAM_COLORS};
use crate::View;
use future_wars::defs::*;
use future_wars::world::*;
use macroquad::prelude::*;

pub const TOP_H: f32 = 34.0;
const MINI: f32 = 196.0;
const PANEL_H: f32 = 92.0;
const BG: Color = Color::new(0.05, 0.06, 0.08, 0.92);
const EDGE: Color = Color::new(0.3, 0.36, 0.42, 1.0);
const TEXT: Color = Color::new(0.85, 0.9, 0.93, 1.0);
const DIM: Color = Color::new(0.55, 0.6, 0.65, 1.0);
/// Menu buttons, in order: top row then bottom row.
pub const HOTKEYS: [(KeyCode, &str); 12] = [
    (KeyCode::Q, "Q"),
    (KeyCode::W, "W"),
    (KeyCode::E, "E"),
    (KeyCode::R, "R"),
    (KeyCode::T, "T"),
    (KeyCode::Y, "Y"),
    (KeyCode::Z, "Z"),
    (KeyCode::X, "X"),
    (KeyCode::C, "C"),
    (KeyCode::V, "V"),
    (KeyCode::B, "B"),
    (KeyCode::G, "G"),
];

#[derive(Clone, Copy, PartialEq)]
pub enum Menu {
    None,
    /// A builder is selected: structures to place.
    Build,
    /// One production building is selected: units to queue.
    Factory(u32),
}

pub fn menu(w: &World, selection: &[u32]) -> Menu {
    let mut factory = None;
    for e in w.entities.iter().filter(|e| selection.contains(&e.id) && e.complete) {
        if e.kind.is_builder() {
            return Menu::Build;
        }
        if e.kind.is_factory() {
            factory = Some(e.id);
        }
    }
    match factory {
        Some(id) if selection.len() == 1 => Menu::Factory(id),
        _ => Menu::None,
    }
}

pub fn minimap_rect() -> Rect {
    Rect::new(8.0, screen_height() - MINI - 8.0, MINI, MINI)
}

pub fn panel_rect() -> Rect {
    Rect::new(MINI + 16.0, screen_height() - PANEL_H - 8.0, screen_width() - MINI - 24.0, PANEL_H)
}

pub fn buttons(menu: Menu, w: &World) -> Vec<(Rect, Kind)> {
    let kinds: &[Kind] = match menu {
        Menu::None => &[],
        Menu::Build => &STRUCTURES,
        Menu::Factory(id) => w.entity(id).map_or(&[], |e| e.kind.produces()),
    };
    let p = panel_rect();
    kinds
        .iter()
        .enumerate()
        .map(|(i, &k)| {
            let (col, row) = ((i % 6) as f32, (i / 6) as f32);
            (Rect::new(p.x + 236.0 + col * 146.0, p.y + 6.0 + row * 41.0, 142.0, 38.0), k)
        })
        .collect()
}

/// Advanced things stay locked until the player's Research Dome is finished.
pub fn locked(w: &World, kind: Kind) -> bool {
    kind.def().advanced && !w.teams[crate::me()].upgraded
}

pub fn over_ui(m: Vec2) -> bool {
    m.y < TOP_H || minimap_rect().contains(m) || panel_rect().contains(m)
}

pub fn world_to_minimap(w: &World, p: Vec2) -> Vec2 {
    let r = minimap_rect();
    vec2(r.x, r.y) + p / w.map.size_px() * vec2(r.w, r.h)
}

pub fn minimap_to_world(w: &World, m: Vec2) -> Vec2 {
    let r = minimap_rect();
    vec2((m.x - r.x) / r.w, (m.y - r.y) / r.h) * w.map.size_px()
}

fn meter(x: f32, label: &str, col: Color, stock: f32, cap: f32, income: f32, usage: f32) {
    draw_text(label, x, 22.0, 18.0, col);
    let bx = x + 62.0;
    draw_rectangle(bx, 9.0, 150.0, 14.0, Color::new(0.0, 0.0, 0.0, 0.8));
    draw_rectangle(bx, 9.0, 150.0 * (stock / cap).clamp(0.0, 1.0), 14.0, col);
    draw_rectangle_lines(bx, 9.0, 150.0, 14.0, 1.0, EDGE);
    draw_text(&format!("{:.0}/{:.0}", stock, cap), bx + 158.0, 22.0, 18.0, TEXT);
    draw_text(&format!("+{:.1}", income), bx + 252.0, 15.0, 15.0, Color::new(0.5, 1.0, 0.5, 1.0));
    draw_text(&format!("-{:.1}", usage), bx + 252.0, 29.0, 15.0, Color::new(1.0, 0.5, 0.45, 1.0));
}

#[allow(clippy::too_many_arguments)]
pub fn draw(w: &World, v: &View, sp: &Sprites, terrain: &Texture2D, fog: &Texture2D, selection: &[u32], menu: Menu, speed: f32, paused: bool) {
    let (sw, sh) = (screen_width(), screen_height());
    let ts = &w.teams[crate::me()];

    // Resource bar.
    draw_rectangle(0.0, 0.0, sw, TOP_H, BG);
    draw_line(0.0, TOP_H, sw, TOP_H, 1.0, EDGE);
    meter(12.0, "METAL", Color::new(0.62, 0.68, 0.76, 1.0), ts.metal, ts.cap_m, ts.income_m, ts.usage_m);
    meter(400.0, "ENERGY", Color::new(0.98, 0.83, 0.25, 1.0), ts.energy, ts.cap_e, ts.income_e, ts.usage_e);
    if ts.stall < 0.98 {
        draw_text(&format!("STALLED {:.0}%", ts.stall * 100.0), 790.0, 22.0, 18.0, Color::new(1.0, 0.45, 0.35, 1.0));
    }
    let secs = (w.tick as f32 * DT) as u32;
    let status = format!("{:02}:{:02}  x{}{}   F1 help", secs / 60, secs % 60, speed, if paused { "  PAUSED" } else { "" });
    let dim = measure_text(&status, None, 18, 1.0);
    draw_text(&status, sw - dim.width - 12.0, 22.0, 18.0, DIM);

    // Minimap.
    let r = minimap_rect();
    draw_rectangle(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0, BG);
    let params = || DrawTextureParams { dest_size: Some(vec2(r.w, r.h)), ..Default::default() };
    draw_texture_ex(terrain, r.x, r.y, WHITE, params());
    let scale = r.w / w.map.size_px().x;
    for &t in &w.map.metal {
        let p = w.map.center(t) * scale;
        draw_rectangle(r.x + p.x - 1.0, r.y + p.y - 1.0, 2.0, 2.0, Color::new(0.8, 0.85, 0.95, 0.8));
    }
    draw_texture_ex(fog, r.x, r.y, WHITE, params());
    for e in &w.entities {
        if !(e.seen[crate::me()] || e.radar[crate::me()]) {
            continue;
        }
        let p = e.pos * scale;
        let s = if e.kind.is_structure() || e.kind == Kind::Commander { 4.0 } else { 2.5 };
        let col = if selection.contains(&e.id) { WHITE } else { TEAM_COLORS[e.team] };
        draw_rectangle(r.x + p.x - s / 2.0, r.y + p.y - s / 2.0, s, s, col);
    }
    let a = (v.to_world(vec2(0.0, TOP_H)) * scale).clamp(Vec2::ZERO, vec2(r.w, r.h));
    let b = (v.to_world(vec2(sw, sh)) * scale).clamp(Vec2::ZERO, vec2(r.w, r.h));
    draw_rectangle_lines(r.x + a.x, r.y + a.y, b.x - a.x, b.y - a.y, 1.5, WHITE);
    draw_rectangle_lines(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0, 2.0, EDGE);

    // Command panel.
    let p = panel_rect();
    draw_rectangle(p.x, p.y, p.w, p.h, BG);
    draw_rectangle_lines(p.x, p.y, p.w, p.h, 2.0, EDGE);
    let sel: Vec<&Entity> = w.entities.iter().filter(|e| selection.contains(&e.id)).collect();
    match sel.len() {
        0 => {
            draw_text("Nothing selected", p.x + 12.0, p.y + 26.0, 18.0, DIM);
            draw_text("Drag a box or click a unit", p.x + 12.0, p.y + 48.0, 15.0, DIM);
        }
        1 => {
            let e = sel[0];
            let d = e.kind.def();
            draw_text(d.name, p.x + 12.0, p.y + 26.0, 20.0, TEAM_COLORS[crate::me()]);
            draw_text(&format!("Armour {:.0} / {:.0}", e.hp.max(0.0), d.hp), p.x + 12.0, p.y + 46.0, 15.0, TEXT);
            let line = if !e.complete {
                format!("Under construction {:.0}%", e.progress * 100.0)
            } else if e.kind.is_factory() {
                match e.queue.front() {
                    Some(k) => format!("Building {} {:.0}%  (+{} queued)", k.def().name, e.prod * 100.0, e.queue.len() - 1),
                    None => "Idle. Right-click sets rally".to_string(),
                }
            } else if e.kind == Kind::Lance {
                if e.charge >= 1.0 {
                    "READY. Right-click a target".to_string()
                } else {
                    format!("Charging {:.0}%  (uses {:.0} energy/s)", e.charge * 100.0, LANCE_DRAIN)
                }
            } else if e.kind == Kind::Transport {
                format!("Carrying {} of {}.  U then click: unload", e.cargo.len(), TRANSPORT_CAPACITY)
            } else if d.income_m > 0.0 || d.income_e > 0.0 {
                format!("Makes +{:.1} metal  +{:.0} energy", d.income_m, d.income_e)
            } else if let Some(wp) = &d.weapon {
                format!("Damage {:.0}  range {:.0}", wp.damage, wp.range)
            } else {
                String::new()
            };
            draw_text(&line, p.x + 12.0, p.y + 64.0, 15.0, DIM);
            if e.kind.is_builder() || d.weapon.is_some() || e.kind == Kind::Transport {
                let what = match e.orders.front() {
                    None => "Idle",
                    Some(Order::Move(_)) => "Moving",
                    Some(Order::AttackMove(_)) | Some(Order::Attack(_)) => "Attacking",
                    Some(Order::Build { .. }) => "Building",
                    Some(Order::Assist(_)) => "Assisting",
                    Some(Order::Reclaim(_)) => "Reclaiming",
                    Some(Order::Patrol { .. }) => "Patrolling",
                    Some(Order::Guard(_)) => "Guarding",
                    Some(Order::Board(_)) => "Boarding",
                    Some(Order::Unload(_)) => "Landing",
                };
                draw_text(what, p.x + 12.0, p.y + 82.0, 15.0, DIM);
            }
        }
        n => {
            draw_text(&format!("{} units selected", n), p.x + 12.0, p.y + 26.0, 20.0, TEAM_COLORS[crate::me()]);
            let mut y = p.y + 44.0;
            let mut shown = 0;
            for k in MOBILE_UNITS.iter() {
                let c = sel.iter().filter(|e| e.kind == *k).count();
                if c > 0 && shown < 3 {
                    draw_text(&format!("{} x {}", c, k.def().name), p.x + 12.0, y, 15.0, TEXT);
                    y += 16.0;
                    shown += 1;
                }
            }
        }
    }
    let m: Vec2 = mouse_position().into();
    for (i, (rect, kind)) in buttons(menu, w).into_iter().enumerate() {
        let d = kind.def();
        let hot = rect.contains(m);
        let is_locked = locked(w, kind);
        draw_rectangle(rect.x, rect.y, rect.w, rect.h, if hot { Color::new(0.16, 0.2, 0.25, 1.0) } else { Color::new(0.1, 0.12, 0.15, 1.0) });
        draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, 1.5, if hot && !is_locked { TEAM_COLORS[crate::me()] } else { EDGE });
        let icon = sp.body(kind, crate::me());
        let k = 28.0 / icon.width().max(icon.height());
        let size = vec2(icon.width(), icon.height()) * k;
        let at = vec2(rect.x + 19.0, rect.y + 19.0) - size / 2.0;
        let tint = if is_locked { Color::new(0.4, 0.4, 0.4, 0.7) } else { WHITE };
        draw_texture_ex(icon, at.x, at.y, tint, DrawTextureParams { dest_size: Some(size), ..Default::default() });
        draw_text(d.name, rect.x + 38.0, rect.y + 15.0, 14.0, if is_locked { DIM } else { TEXT });
        if is_locked {
            draw_text("needs Research Dome", rect.x + 38.0, rect.y + 31.0, 11.0, Color::new(0.8, 0.5, 0.4, 1.0));
        } else {
            draw_text(&format!("M{:.0}", d.cost_m), rect.x + 38.0, rect.y + 31.0, 14.0, Color::new(0.7, 0.76, 0.85, 1.0));
            draw_text(&format!("E{:.0}", d.cost_e), rect.x + 78.0, rect.y + 31.0, 14.0, Color::new(0.98, 0.83, 0.25, 1.0));
        }
        draw_text(HOTKEYS[i].1, rect.x + rect.w - 13.0, rect.y + 14.0, 14.0, DIM);
        if let Menu::Factory(fid) = menu {
            let queued = w.entity(fid).map_or(0, |f| f.queue.iter().filter(|k| **k == kind).count());
            if queued > 0 {
                draw_text(&format!("x{}", queued), rect.x + rect.w - 26.0, rect.y + 32.0, 16.0, TEAM_COLORS[crate::me()]);
            }
        }
    }
}

pub fn draw_center(lines: &[(&str, f32, Color)]) {
    let (sw, sh) = (screen_width(), screen_height());
    let total: f32 = lines.iter().map(|l| l.1 * 1.35).sum();
    let width = lines.iter().map(|l| measure_text(l.0, None, l.1 as u16, 1.0).width).fold(0.0, f32::max);
    let (x, mut y) = (sw / 2.0, sh / 2.0 - total / 2.0);
    draw_rectangle(x - width / 2.0 - 28.0, y - 24.0, width + 56.0, total + 40.0, BG);
    draw_rectangle_lines(x - width / 2.0 - 28.0, y - 24.0, width + 56.0, total + 40.0, 2.0, EDGE);
    for (text, size, col) in lines {
        y += size * 1.35;
        let d = measure_text(text, None, *size as u16, 1.0);
        draw_text(text, x - d.width / 2.0, y - size * 0.4, *size, *col);
    }
}

pub fn help_lines() -> Vec<(&'static str, f32, Color)> {
    let h = Color::new(0.25, 0.68, 1.0, 1.0);
    let mut v = vec![("FUTURE WARS", 34.0, h), ("Destroy the enemy Overseer. Protect your own.", 18.0, TEXT), ("", 8.0, TEXT)];
    for s in [
        "Left click / drag ........ select            Right click ........ move, attack, assist, reclaim",
        "Shift + order ............ queue orders      A then left click .. attack-move",
        "F then left click ........ patrol            Right click own unit  guard it",
        "Q W E R T Y / Z X C V B G  build menu        S .................. stop",
        "Ctrl+1-9 / 1-9 ........... control groups    Space / Tab ........ jump to Overseer / last alert",
        "Arrows or middle-drag .... scroll            Mouse wheel ........ zoom",
        "P pause   M mute all   N music   + / - speed   Esc cancel   F11 fullscreen (edge scroll)",
        "F5 save   F9 load   F10 back to the main menu   (no saving or pausing in network games)",
        "Factory buttons: click to queue, Shift-click for five, right-click to unqueue",
        "",
        "Metal and energy flow continuously: income per second vs what your builders spend.",
        "Extractors go on the glinting ore boulders. Run dry and all construction slows down.",
        "Shipyards float on shore water. Landing Barges carry eight land units: right-click a barge",
        "to board it, then select it, press U and click a shore to put everyone off there.",
        "A Research Dome unlocks mechs, the Airfield, warships and Beam Towers.",
        "The Orbital Lance charges slowly, then strikes anywhere: select it and right-click a target.",
    ] {
        v.push((s, 16.0, DIM));
    }
    v.push(("", 8.0, TEXT));
    v.push(("Press F1 or click to start", 18.0, TEXT));
    v
}
