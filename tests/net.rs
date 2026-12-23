use future_wars::ai::find_site;
use future_wars::defs::Kind;
use future_wars::map::MapKind;
use future_wars::net::{Hosting, Joining, Session, TURN_TICKS};
use future_wars::rng::Rng;
use future_wars::world::{Command, Order, World};
use macroquad::math::vec2;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Hosts on a free port and joins it over the loopback interface.
fn connect(world: &World) -> (Session, Session, World) {
    let mut hosting = Hosting::open(0).expect("a free port");
    let mut joining = Joining::start(&format!("127.0.0.1:{}", hosting.port));
    let deadline = Instant::now() + Duration::from_secs(10);
    let (mut host, mut guest) = (None, None);
    while host.is_none() || guest.is_none() {
        assert!(Instant::now() < deadline, "the two sides never met");
        if host.is_none() {
            host = hosting.poll(world);
        }
        if guest.is_none() {
            guest = joining.poll().expect("joining works");
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let (guest, guest_world) = guest.unwrap();
    (host.unwrap(), guest, guest_world)
}

/// Runs both sides like two frame loops until each has reached "until" ticks,
/// recording a fingerprint of each world at every turn boundary on the way.
fn play(
    sides: &mut [(Session, World); 2],
    until: u64,
    prints: &mut [BTreeMap<u64, u64>; 2],
    mut each_frame: impl FnMut(usize, &mut Session, &World),
) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while sides.iter().any(|s| s.1.tick < until) {
        assert!(Instant::now() < deadline, "stuck at ticks {} and {}", sides[0].1.tick, sides[1].1.tick);
        for (i, (session, world)) in sides.iter_mut().enumerate() {
            assert_eq!(session.closed, None);
            session.receive(world);
            each_frame(i, session, world);
            for _ in 0..4 {
                if world.tick >= until {
                    break;
                }
                if world.tick % TURN_TICKS == 0 {
                    prints[i].insert(world.tick, world.fingerprint());
                }
                if !session.step(world) {
                    break;
                }
            }
            session.flush();
        }
        std::thread::sleep(Duration::from_micros(300));
    }
}

#[test]
fn two_computers_play_the_same_game() {
    let world = World::with_map(4, MapKind::Islands);
    let (host, guest, guest_world) = connect(&world);
    assert_eq!((host.team, guest.team), (0, 1));
    assert_eq!(world.fingerprint(), guest_world.fingerprint(), "the guest plays on the host's battlefield");

    let mut sides = [(host, world), (guest, guest_world)];
    let mut prints = [BTreeMap::new(), BTreeMap::new()];
    let mut rng = Rng::new(9);
    let mut frame = 0u32;
    play(&mut sides, 1500, &mut prints, |team, session, world| {
        frame += 1;
        let Some(com) = world.commander(team) else { return };
        let base = world.map.center(world.map.starts[team]);
        if frame % 40 == 7 {
            let p = base + vec2(rng.range(-200.0, 200.0), rng.range(-200.0, 200.0));
            session.issue(Command::Order { ids: vec![com.id], order: Order::Move(p), queue: false });
        }
        if frame % 300 == 150 {
            if let Some((tx, ty)) = find_site(&world.map, Kind::Solar, base, &[]) {
                session.issue(Command::Order { ids: vec![com.id], order: Order::Build { kind: Kind::Solar, tx, ty, id: None }, queue: false });
            }
        }
        // Trying to boss the other side's Overseer around does nothing.
        if frame % 90 == 1 {
            if let Some(foe) = world.commander(1 - team) {
                session.issue(Command::Order { ids: vec![foe.id], order: Order::Move(base), queue: false });
            }
        }
    });
    let shared: Vec<u64> = prints[0].keys().copied().filter(|t| prints[1].contains_key(t)).collect();
    assert!(shared.len() > 400);
    for t in &shared {
        assert_eq!(prints[0][t], prints[1][t], "the two worlds differ at tick {t}");
    }
    let (a, b) = (&sides[0].1, &sides[1].1);
    assert!(a.entities.iter().any(|e| e.kind == Kind::Solar), "commands really were carried out");
    for team in 0..2 {
        let com = a.commander(team).unwrap();
        assert!(com.pos.distance(a.map.center(a.map.starts[team])) < 400.0, "nobody moved the other side's Overseer");
        assert_eq!(com.pos, b.commander(team).unwrap().pos);
    }
    assert_eq!((sides[0].0.resyncs, sides[1].0.resyncs), (0, 0), "no repair was needed");
}

#[test]
fn a_drifted_guest_is_put_right_by_the_host() {
    let world = World::with_map(2, MapKind::Continent);
    let (host, guest, guest_world) = connect(&world);
    let mut sides = [(host, world), (guest, guest_world)];
    let mut prints = [BTreeMap::new(), BTreeMap::new()];
    play(&mut sides, 200, &mut prints, |_, _, _| {});

    // Something goes wrong on the guest's computer.
    sides[1].1.teams[1].metal = 123.0;
    sides[1].1.entities[0].pos += vec2(5.0, 0.0);
    let mut later = [BTreeMap::new(), BTreeMap::new()];
    play(&mut sides, 900, &mut later, |team, session, world| {
        // Both keep playing while it is sorted out.
        if world.tick % 60 == 0 {
            if let Some(com) = world.commander(team) {
                let p = com.pos + vec2(30.0, 0.0);
                session.issue(Command::Order { ids: vec![com.id], order: Order::Move(p), queue: false });
            }
        }
    });
    assert_eq!(sides[0].0.resyncs, 1, "the host noticed once");
    assert_eq!(sides[1].0.resyncs, 1, "and the guest took the host's world");
    for t in (600..900).step_by(TURN_TICKS as usize) {
        assert_eq!(later[0][&t], later[1][&t], "still apart at tick {t}");
    }
    assert_eq!(sides[0].1.fingerprint(), sides[1].1.fingerprint());
}

#[test]
fn leaving_and_wrong_addresses_are_reported() {
    let world = World::new(1);
    let (host, mut guest, mut guest_world) = connect(&world);
    drop(host);
    let deadline = Instant::now() + Duration::from_secs(10);
    while guest.closed.is_none() {
        assert!(Instant::now() < deadline);
        guest.receive(&mut guest_world);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!guest.step(&mut guest_world), "a closed game does not move");

    // Nobody listens here: open a port to learn a free number, then close it.
    let port = Hosting::open(0).unwrap().port;
    let mut joining = Joining::start(&format!("127.0.0.1:{port}"));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline);
        match joining.poll() {
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Ok(Some(_)) => panic!("joined a game nobody hosts"),
            Err(why) => {
                assert!(why.contains("Nobody is hosting"), "{why}");
                break;
            }
        }
    }
}
