//! Static stat tables for every unit and structure.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Commander,
    Builder,
    Scout,
    LightTank,
    HeavyTank,
    Artillery,
    Rocket,
    Extractor,
    Solar,
    Wind,
    Storage,
    Factory,
    Turret,
    Radar,
    // Most of what follows needs a finished Research Dome (see Def::advanced).
    Mech,
    HeavyMech,
    Fighter,
    Bomber,
    Gunboat,
    Battleship,
    Lab,
    LaserTower,
    Airfield,
    Shipyard,
    Lance,
    Transport,
}

/// Where a unit can travel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Domain {
    Land,
    Water,
    Air,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Shot {
    /// Fast straight round; hits whatever enemy it touches.
    Bullet,
    /// Lobbed shell that lands on a point and splashes.
    Shell,
    /// Guided rocket with a limited turn rate.
    Missile,
    /// Instant beam: no travel time, cannot miss.
    Laser,
}

#[derive(Clone, Copy, Debug)]
pub struct Weapon {
    pub range: f32,
    pub min_range: f32,
    pub damage: f32,
    pub reload: f32,
    pub speed: f32,
    pub splash: f32,
    /// Bullet/Missile: aim error in radians. Shell: scatter as a fraction of distance.
    pub spread: f32,
    pub shot: Shot,
    pub hits_air: bool,
    pub hits_ground: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Def {
    pub name: &'static str,
    pub hp: f32,
    pub speed: f32,
    pub radius: f32,
    pub sight: f32,
    pub cost_m: f32,
    pub cost_e: f32,
    /// Work units needed; a builder contributes `build_power` per second.
    pub build_time: f32,
    pub build_power: f32,
    pub build_range: f32,
    pub weapon: Option<Weapon>,
    /// Footprint in tiles (0 for mobile units).
    pub size: i32,
    pub radar: f32,
    pub income_m: f32,
    pub income_e: f32,
    pub store_m: f32,
    pub store_e: f32,
    pub domain: Domain,
    /// Needs the team's Research Dome before it can be built.
    pub advanced: bool,
}

const NONE: Def = Def {
    name: "",
    hp: 100.0,
    speed: 0.0,
    radius: 10.0,
    sight: 200.0,
    cost_m: 0.0,
    cost_e: 0.0,
    build_time: 100.0,
    build_power: 0.0,
    build_range: 0.0,
    weapon: None,
    size: 0,
    radar: 0.0,
    income_m: 0.0,
    income_e: 0.0,
    store_m: 0.0,
    store_e: 0.0,
    domain: Domain::Land,
    advanced: false,
};

const fn gun(range: f32, damage: f32, reload: f32, spread: f32) -> Weapon {
    Weapon { range, min_range: 0.0, damage, reload, speed: 420.0, splash: 0.0, spread, shot: Shot::Bullet, hits_air: true, hits_ground: true }
}

const fn laser(range: f32, damage: f32, reload: f32) -> Weapon {
    Weapon { range, min_range: 0.0, damage, reload, speed: 100_000.0, splash: 0.0, spread: 0.0, shot: Shot::Laser, hits_air: true, hits_ground: true }
}

/// Lobbed explosive: ground targets only.
const fn shell(range: f32, min_range: f32, damage: f32, reload: f32, speed: f32, splash: f32) -> Weapon {
    Weapon { range, min_range, damage, reload, speed, splash, spread: 0.06, shot: Shot::Shell, hits_air: false, hits_ground: true }
}

static COMMANDER: Def = Def {
    name: "Overseer", hp: 3000.0, speed: 38.0, radius: 14.0, sight: 330.0,
    cost_m: 2000.0, cost_e: 5000.0, build_time: 5000.0, build_power: 10.0, build_range: 110.0,
    weapon: Some(gun(190.0, 30.0, 0.7, 0.03)),
    income_m: 1.5, income_e: 25.0, store_m: 500.0, store_e: 1000.0, ..NONE
};
static BUILDER: Def = Def {
    name: "Fabricator", hp: 300.0, speed: 55.0, radius: 10.0, sight: 230.0,
    cost_m: 90.0, cost_e: 300.0, build_time: 150.0, build_power: 6.0, build_range: 80.0, ..NONE
};
static SCOUT: Def = Def {
    name: "Gnat", hp: 110.0, speed: 110.0, radius: 7.0, sight: 380.0,
    cost_m: 30.0, cost_e: 150.0, build_time: 60.0,
    weapon: Some(gun(130.0, 4.0, 0.35, 0.06)), ..NONE
};
static LIGHT: Def = Def {
    name: "Lancer", hp: 420.0, speed: 62.0, radius: 10.0, sight: 260.0,
    cost_m: 70.0, cost_e: 300.0, build_time: 130.0,
    weapon: Some(gun(170.0, 18.0, 1.0, 0.04)), ..NONE
};
static HEAVY: Def = Def {
    name: "Bastion", hp: 1400.0, speed: 40.0, radius: 13.0, sight: 260.0,
    cost_m: 180.0, cost_e: 700.0, build_time: 320.0,
    weapon: Some(gun(200.0, 55.0, 1.6, 0.03)), ..NONE
};
static ARTILLERY: Def = Def {
    name: "Thunderhead", hp: 320.0, speed: 36.0, radius: 11.0, sight: 220.0,
    cost_m: 150.0, cost_e: 800.0, build_time: 300.0,
    weapon: Some(shell(520.0, 120.0, 90.0, 4.0, 210.0, 42.0)),
    ..NONE
};
static ROCKET: Def = Def {
    name: "Stinger", hp: 300.0, speed: 50.0, radius: 10.0, sight: 260.0,
    cost_m: 110.0, cost_e: 500.0, build_time: 200.0,
    weapon: Some(Weapon { range: 330.0, min_range: 40.0, damage: 45.0, reload: 2.6, speed: 190.0, splash: 18.0, spread: 0.25, shot: Shot::Missile, hits_air: true, hits_ground: true }),
    ..NONE
};
static EXTRACTOR: Def = Def {
    name: "Metal Extractor", hp: 500.0, radius: 14.0, sight: 150.0,
    cost_m: 50.0, cost_e: 150.0, build_time: 100.0, size: 1, income_m: 2.0, ..NONE
};
static SOLAR: Def = Def {
    name: "Solar Array", hp: 450.0, radius: 28.0, sight: 150.0,
    cost_m: 60.0, cost_e: 0.0, build_time: 120.0, size: 2, income_e: 20.0, ..NONE
};
static WIND: Def = Def {
    name: "Wind Turbine", hp: 250.0, radius: 14.0, sight: 150.0,
    cost_m: 35.0, cost_e: 0.0, build_time: 70.0, size: 1, income_e: 14.0, ..NONE
};
static STORAGE: Def = Def {
    name: "Storage Depot", hp: 900.0, radius: 28.0, sight: 150.0,
    cost_m: 120.0, cost_e: 300.0, build_time: 200.0, size: 2, store_m: 500.0, store_e: 1000.0, ..NONE
};
static FACTORY: Def = Def {
    name: "Vehicle Foundry", hp: 1800.0, radius: 43.0, sight: 200.0,
    cost_m: 250.0, cost_e: 500.0, build_time: 350.0, build_power: 10.0, size: 3, ..NONE
};
static TURRET: Def = Def {
    name: "Sentinel Turret", hp: 900.0, radius: 14.0, sight: 300.0,
    cost_m: 120.0, cost_e: 400.0, build_time: 220.0, size: 1,
    weapon: Some(gun(260.0, 22.0, 0.6, 0.03)), ..NONE
};
static RADAR: Def = Def {
    name: "Radar Mast", hp: 250.0, radius: 14.0, sight: 200.0,
    cost_m: 60.0, cost_e: 300.0, build_time: 120.0, size: 1, radar: 750.0, ..NONE
};

static MECH: Def = Def {
    name: "Strider", hp: 900.0, speed: 70.0, radius: 11.0, sight: 280.0,
    cost_m: 160.0, cost_e: 600.0, build_time: 280.0,
    weapon: Some(laser(200.0, 16.0, 0.35)), advanced: true, ..NONE
};
static HEAVY_MECH: Def = Def {
    name: "Titan", hp: 3200.0, speed: 30.0, radius: 15.0, sight: 280.0,
    cost_m: 420.0, cost_e: 1600.0, build_time: 700.0,
    weapon: Some(laser(250.0, 130.0, 2.0)), advanced: true, ..NONE
};
static FIGHTER: Def = Def {
    name: "Kestrel", hp: 260.0, speed: 150.0, radius: 10.0, sight: 340.0,
    cost_m: 90.0, cost_e: 500.0, build_time: 180.0,
    weapon: Some(laser(180.0, 9.0, 0.25)), domain: Domain::Air, advanced: true, ..NONE
};
static BOMBER: Def = Def {
    name: "Vulture", hp: 520.0, speed: 95.0, radius: 12.0, sight: 300.0,
    cost_m: 200.0, cost_e: 900.0, build_time: 320.0,
    weapon: Some(shell(60.0, 0.0, 160.0, 3.5, 120.0, 50.0)), domain: Domain::Air, advanced: true, ..NONE
};
static GUNBOAT: Def = Def {
    name: "Corsair", hp: 700.0, speed: 75.0, radius: 12.0, sight: 300.0,
    cost_m: 120.0, cost_e: 400.0, build_time: 220.0,
    weapon: Some(gun(210.0, 20.0, 0.5, 0.03)), domain: Domain::Water, advanced: true, ..NONE
};
static BATTLESHIP: Def = Def {
    name: "Leviathan", hp: 3500.0, speed: 32.0, radius: 18.0, sight: 320.0,
    cost_m: 500.0, cost_e: 1800.0, build_time: 800.0,
    weapon: Some(shell(620.0, 100.0, 150.0, 3.5, 230.0, 50.0)), domain: Domain::Water, advanced: true, ..NONE
};
static LAB: Def = Def {
    name: "Research Dome", hp: 1200.0, radius: 28.0, sight: 200.0,
    cost_m: 400.0, cost_e: 1500.0, build_time: 600.0, size: 2, ..NONE
};
static LASER_TOWER: Def = Def {
    name: "Beam Tower", hp: 1100.0, radius: 14.0, sight: 340.0,
    cost_m: 220.0, cost_e: 1200.0, build_time: 380.0, size: 1,
    weapon: Some(laser(320.0, 75.0, 1.4)), advanced: true, ..NONE
};
static AIRFIELD: Def = Def {
    name: "Airfield", hp: 1500.0, radius: 43.0, sight: 220.0,
    cost_m: 300.0, cost_e: 800.0, build_time: 400.0, build_power: 10.0, size: 3, advanced: true, ..NONE
};
static SHIPYARD: Def = Def {
    name: "Shipyard", hp: 1800.0, radius: 43.0, sight: 220.0,
    cost_m: 280.0, cost_e: 600.0, build_time: 380.0, build_power: 10.0, size: 3, ..NONE
};

static LANCE: Def = Def {
    name: "Orbital Lance", hp: 2500.0, radius: 43.0, sight: 250.0,
    cost_m: 1200.0, cost_e: 6000.0, build_time: 1500.0, size: 3, advanced: true, ..NONE
};

/// Unarmed ferry: carries land units across water (see World: Board / Unload).
static TRANSPORT: Def = Def {
    name: "Landing Barge", hp: 1600.0, speed: 58.0, radius: 15.0, sight: 280.0,
    cost_m: 140.0, cost_e: 400.0, build_time: 240.0, domain: Domain::Water, ..NONE
};
/// How many land units one Landing Barge holds.
pub const TRANSPORT_CAPACITY: usize = 8;

/// Orbital Lance: seconds to charge, energy drained per second while charging,
/// delay between the order and the strike, and what the strike does.
pub const LANCE_CHARGE_SECS: f32 = 100.0;
pub const LANCE_DRAIN: f32 = 30.0;
pub const LANCE_DELAY: f32 = 3.0;
pub const LANCE_RADIUS: f32 = 110.0;
pub const LANCE_DAMAGE: f32 = 2200.0;

/// Structures a builder can place, in menu order.
pub const STRUCTURES: [Kind; 12] = [
    Kind::Extractor, Kind::Solar, Kind::Wind, Kind::Storage, Kind::Factory, Kind::Turret, Kind::Radar,
    Kind::Lab, Kind::LaserTower, Kind::Airfield, Kind::Shipyard, Kind::Lance,
];
/// What each production building makes, in menu order.
pub const FACTORY_UNITS: [Kind; 8] = [
    Kind::Builder, Kind::Scout, Kind::LightTank, Kind::HeavyTank, Kind::Rocket, Kind::Artillery,
    Kind::Mech, Kind::HeavyMech,
];
pub const AIRFIELD_UNITS: [Kind; 2] = [Kind::Fighter, Kind::Bomber];
pub const SHIPYARD_UNITS: [Kind; 3] = [Kind::Transport, Kind::Gunboat, Kind::Battleship];
/// Every mobile unit, for listings.
pub const MOBILE_UNITS: [Kind; 14] = [
    Kind::Commander, Kind::Builder, Kind::Scout, Kind::LightTank, Kind::HeavyTank, Kind::Rocket, Kind::Artillery,
    Kind::Mech, Kind::HeavyMech, Kind::Fighter, Kind::Bomber, Kind::Gunboat, Kind::Battleship, Kind::Transport,
];

impl Kind {
    pub fn def(self) -> &'static Def {
        match self {
            Kind::Commander => &COMMANDER,
            Kind::Builder => &BUILDER,
            Kind::Scout => &SCOUT,
            Kind::LightTank => &LIGHT,
            Kind::HeavyTank => &HEAVY,
            Kind::Artillery => &ARTILLERY,
            Kind::Rocket => &ROCKET,
            Kind::Extractor => &EXTRACTOR,
            Kind::Solar => &SOLAR,
            Kind::Wind => &WIND,
            Kind::Storage => &STORAGE,
            Kind::Factory => &FACTORY,
            Kind::Turret => &TURRET,
            Kind::Radar => &RADAR,
            Kind::Mech => &MECH,
            Kind::HeavyMech => &HEAVY_MECH,
            Kind::Fighter => &FIGHTER,
            Kind::Bomber => &BOMBER,
            Kind::Gunboat => &GUNBOAT,
            Kind::Battleship => &BATTLESHIP,
            Kind::Lab => &LAB,
            Kind::LaserTower => &LASER_TOWER,
            Kind::Airfield => &AIRFIELD,
            Kind::Shipyard => &SHIPYARD,
            Kind::Lance => &LANCE,
            Kind::Transport => &TRANSPORT,
        }
    }

    pub fn is_structure(self) -> bool {
        self.def().size > 0
    }

    /// Mobile and able to construct.
    pub fn is_builder(self) -> bool {
        let d = self.def();
        d.build_power > 0.0 && d.speed > 0.0
    }

    pub fn is_combat(self) -> bool {
        let d = self.def();
        d.speed > 0.0 && d.weapon.is_some() && self != Kind::Commander
    }

    /// Units this building produces (empty for everything that is not a factory).
    pub fn produces(self) -> &'static [Kind] {
        match self {
            Kind::Factory => &FACTORY_UNITS,
            Kind::Airfield => &AIRFIELD_UNITS,
            Kind::Shipyard => &SHIPYARD_UNITS,
            _ => &[],
        }
    }

    pub fn is_factory(self) -> bool {
        !self.produces().is_empty()
    }

    /// Land units that can ride in a Landing Barge.
    pub fn can_board(self) -> bool {
        let d = self.def();
        d.speed > 0.0 && d.domain == Domain::Land
    }

    pub fn is_air(self) -> bool {
        self.def().domain == Domain::Air
    }
}

/// The most sides a match can have.
pub const MAX_TEAMS: usize = 4;
pub const TEAM_NAMES: [&str; MAX_TEAMS] = ["Meridian Compact", "Ashen Legion", "Violet Accord", "Gilded Host"];
/// What a player would call each side.
pub const TEAM_COLOUR_NAMES: [&str; MAX_TEAMS] = ["blue", "red", "purple", "yellow"];

/// Who fights whom in a match with several sides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[derive(serde::Serialize, serde::Deserialize)]
pub enum Teams {
    /// Everyone against everyone.
    FreeForAll,
    /// All the people on one team, all the computers on the other.
    Coop,
    /// Left side of the map against the right side.
    Pairs,
}

impl Teams {
    pub const ALL: [Teams; 3] = [Teams::FreeForAll, Teams::Coop, Teams::Pairs];

    pub fn name(self) -> &'static str {
        match self {
            Teams::FreeForAll => "Free for all",
            Teams::Coop => "Vs computers",
            Teams::Pairs => "Two teams",
        }
    }

    /// The team number of every side, people first (sides 0..humans), then
    /// computers. If that would leave nobody to fight, everyone fights everyone.
    pub fn alliances(self, humans: usize, computers: usize) -> Vec<u8> {
        let n = humans + computers;
        let v: Vec<u8> = match self {
            Teams::FreeForAll => (0..n as u8).collect(),
            Teams::Coop => (0..n).map(|t| (t >= humans) as u8).collect(),
            // Sides 0 and 2 start on the left of the map, 1 and 3 on the right.
            Teams::Pairs => (0..n).map(|t| (t % 2) as u8).collect(),
        };
        if v.iter().all(|a| *a == v[0]) { (0..n as u8).collect() } else { v }
    }
}
