use future_wars::ai::{find_site, Ai};
use future_wars::defs::{Kind, Teams};
use future_wars::map::MapKind;
use future_wars::net::{Hosting, Joined, Joining, Session, TURN_TICKS};
use future_wars::rng::Rng;
use future_wars::world::{Command, Order, World};
use macroquad::math::vec2;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

type Side = (Session, World);

/// Hosts on a free port, lets "guests" people join over the loopback
/// interface, and starts the match. Side 0 is the host.
fn connect(guests: usize, seed: u64, kind: MapKind) -> Vec<Side> {
    connect_with(guests, 0, Teams::FreeForAll, seed, kind)
}

/// The same, with computer players on the sides after the people's.
fn connect_with(guests: usize, computers: usize, teams: Teams, seed: u64, kind: MapKind) -> Vec<Side> {
    let mut hosting = Hosting::open(0).expect("a free port");
    hosting.room = 4 - computers;
    let address = format!("127.0.0.1:{}", hosting.port);
    let mut joining: Vec<Joining> = vec![];
    let deadline = Instant::now() + Duration::from_secs(10);
    // One at a time, so the sides are handed out in a known order.
    for i in 0..guests {
        joining.push(Joining::start(&address));
        loop {
            assert!(Instant::now() < deadline, "guest {i} never got into the lobby");
            hosting.poll();
            let seen: Vec<usize> = joining
                .iter_mut()
                .map(|j| match j.poll().expect("joining works") {
                    Joined::Waiting(n) => n,
                    _ => 0,
                })
                .collect();
            if hosting.players() == i + 2 && seen.iter().all(|n| *n == i + 2) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    let humans = guests + 1;
    let mut world = World::with_players(seed, kind, humans + computers, true);
    world.set_alliances(&teams.alliances(humans, computers));
    let ais = (humans..humans + computers).map(|t| Ai::new(t, seed + t as u64)).collect();
    let print = world.fingerprint();
    let mut sides = vec![(hosting.start(&world, ais), world)];
    for (i, j) in joining.iter_mut().enumerate() {
        loop {
            assert!(Instant::now() < deadline, "the match never started for guest {i}");
            if let Joined::Ready(ready) = j.poll().expect("joining works") {
                let (session, world) = *ready;
                assert_eq!(session.team, i + 1);
                assert_eq!(world.fingerprint(), print, "every guest plays on the host's battlefield");
                sides.push((session, world));
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    sides
}

/// Runs every side like its own frame loop until each has reached "until"
/// ticks, recording a fingerprint of each world at every turn boundary.
fn play(sides: &mut [Side], until: u64, prints: &mut [BTreeMap<u64, u64>], mut each_frame: impl FnMut(usize, &mut Session, &World)) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while sides.iter().any(|s| s.1.tick < until && s.1.winner.is_none()) {
        let ticks: Vec<u64> = sides.iter().map(|s| s.1.tick).collect();
        assert!(Instant::now() < deadline, "stuck at ticks {ticks:?}");
        for (i, (session, world)) in sides.iter_mut().enumerate() {
            assert_eq!(session.closed, None);
            session.receive(world);
            each_frame(i, session, world);
            for _ in 0..4 {
                if world.tick >= until || world.winner.is_some() {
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

fn assert_same(prints: &[BTreeMap<u64, u64>], from: u64, at_least: usize) {
    let shared: Vec<u64> = prints[0].keys().copied().filter(|t| *t >= from && prints.iter().all(|p| p.contains_key(t))).collect();
    assert!(shared.len() >= at_least, "only {} turns to compare", shared.len());
    for t in shared {
        for p in prints {
            assert_eq!(p[&t], prints[0][&t], "the worlds differ at tick {t}");
        }
    }
}

/// Every player nudges their Overseer about, builds now and then, and tries
/// (in vain) to order somebody else's Overseer around.
fn busy_players() -> impl FnMut(usize, &mut Session, &World) {
    let mut rng = Rng::new(9);
    let mut frame = 0u32;
    move |team, session, world| {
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
        if frame % 90 == 1 {
            let other = (team + 1) % world.teams.len();
            if let Some(foe) = world.commander(other) {
                session.issue(Command::Order { ids: vec![foe.id], order: Order::Move(base), queue: false });
            }
        }
    }
}

#[test]
fn two_computers_play_the_same_game() {
    let mut sides = connect(1, 4, MapKind::Islands);
    let mut prints = vec![BTreeMap::new(); 2];
    play(&mut sides, 1500, &mut prints, busy_players());
    assert_same(&prints, 0, 400);
    let (a, b) = (&sides[0].1, &sides[1].1);
    assert!(a.entities.iter().any(|e| e.kind == Kind::Solar), "commands really were carried out");
    for team in 0..2 {
        let com = a.commander(team).unwrap();
        assert!(com.pos.distance(a.map.center(a.map.starts[team])) < 400.0, "nobody moved the other side's Overseer");
        assert_eq!(com.pos, b.commander(team).unwrap().pos);
    }
    assert!(sides.iter().all(|s| s.0.resyncs == 0), "no repair was needed");
}

#[test]
fn four_play_together_and_one_leaving_is_defeated_everywhere() {
    let mut sides = connect(3, 7, MapKind::Continent);
    assert_eq!(sides[0].1.teams.len(), 4);
    let mut prints = vec![BTreeMap::new(); 4];
    play(&mut sides, 600, &mut prints, busy_players());
    assert_same(&prints, 0, 190);
    assert!(sides.iter().all(|s| s.0.resyncs == 0));

    // The purple player (side 2) closes the game.
    let quitter = sides.remove(2);
    drop(quitter);
    let mut later = vec![BTreeMap::new(); 3];
    play(&mut sides, 1500, &mut later, busy_players());
    assert_same(&later, 700, 250);
    for (session, world) in &sides {
        assert!(!world.teams[2].alive, "side 2 is out on every computer");
        assert!(world.commander(2).is_none());
        assert!(world.entities.iter().all(|e| e.team != 2));
        assert_eq!(world.winner, None, "three are still fighting");
        assert_eq!(session.left, vec![2]);
    }

    // The other two guests go as well; the host is the last one standing.
    sides.truncate(1);
    let (session, world) = &mut sides[0];
    let deadline = Instant::now() + Duration::from_secs(20);
    while world.winner.is_none() {
        assert!(Instant::now() < deadline, "the host never noticed");
        session.receive(world);
        session.step(world);
        session.flush();
        std::thread::sleep(Duration::from_micros(300));
    }
    assert_eq!(world.winner, Some(0));
}

#[test]
fn the_last_player_left_wins() {
    let mut sides = connect(1, 3, MapKind::Continent);
    let mut prints = vec![BTreeMap::new(); 2];
    play(&mut sides, 90, &mut prints, |_, _, _| {});
    let guest = sides.remove(1);
    drop(guest);
    let (session, world) = &mut sides[0];
    let deadline = Instant::now() + Duration::from_secs(20);
    while world.winner.is_none() {
        assert!(Instant::now() < deadline, "the host never noticed");
        session.receive(world);
        session.step(world);
        session.flush();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(world.winner, Some(0));
    assert_eq!(session.closed, None);
}

#[test]
fn a_drifted_guest_is_put_right_by_the_host() {
    let mut sides = connect(2, 2, MapKind::Continent);
    let mut prints = vec![BTreeMap::new(); 3];
    play(&mut sides, 200, &mut prints, |_, _, _| {});

    // Something goes wrong on one guest's computer.
    sides[1].1.teams[1].metal = 123.0;
    sides[1].1.entities[0].pos += vec2(5.0, 0.0);
    let mut later = vec![BTreeMap::new(); 3];
    play(&mut sides, 900, &mut later, |team, session, world| {
        // Everybody keeps playing while it is sorted out.
        if world.tick % 60 == 0 {
            if let Some(com) = world.commander(team) {
                let p = com.pos + vec2(30.0, 0.0);
                session.issue(Command::Order { ids: vec![com.id], order: Order::Move(p), queue: false });
            }
        }
    });
    assert_eq!(sides[0].0.resyncs, 1, "the host noticed once");
    assert_eq!(sides[1].0.resyncs, 1, "the drifted guest took the host's world");
    assert_eq!(sides[2].0.resyncs, 0, "the other guest was left alone");
    assert_same(&later, 600, 90);
}

#[test]
fn a_lost_host_a_full_lobby_and_a_wrong_address_are_reported() {
    let mut sides = connect(1, 1, MapKind::Continent);
    let (mut guest, mut guest_world) = sides.remove(1);
    drop(sides);
    let deadline = Instant::now() + Duration::from_secs(10);
    while guest.closed.is_none() {
        assert!(Instant::now() < deadline);
        guest.receive(&mut guest_world);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(!guest.step(&mut guest_world), "a game without its host does not move");

    let wait = |hosting: &mut Option<&mut Hosting>, j: &mut Joining| -> Result<usize, String> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            assert!(Instant::now() < deadline);
            if let Some(h) = hosting {
                h.poll();
            }
            match j.poll()? {
                Joined::Waiting(n) => return Ok(n),
                _ => std::thread::sleep(Duration::from_millis(3)),
            }
        }
    };
    // Three guests fill a lobby; the fourth is turned away.
    let mut hosting = Hosting::open(0).unwrap();
    let address = format!("127.0.0.1:{}", hosting.port);
    let mut inside = vec![];
    for i in 0..3 {
        let mut j = Joining::start(&address);
        assert_eq!(wait(&mut Some(&mut hosting), &mut j), Ok(i + 2));
        inside.push(j);
    }
    let mut late = Joining::start(&address);
    assert_eq!(wait(&mut Some(&mut hosting), &mut late), Err("That game is full.".to_string()));
    // Someone leaves the lobby: the host counts again.
    inside.pop();
    let deadline = Instant::now() + Duration::from_secs(10);
    while hosting.players() != 3 {
        assert!(Instant::now() < deadline);
        hosting.poll();
        std::thread::sleep(Duration::from_millis(2));
    }

    // Nobody listens here: open a port to learn a free number, then close it.
    let port = Hosting::open(0).unwrap().port;
    let mut nowhere = Joining::start(&format!("127.0.0.1:{port}"));
    let why = wait(&mut None, &mut nowhere).unwrap_err();
    assert!(why.contains("Nobody is hosting"), "{why}");
}

#[test]
fn two_people_ally_against_two_computers() {
    let mut sides = connect_with(1, 2, Teams::Coop, 6, MapKind::Continent);
    for (session, world) in &sides {
        assert_eq!(world.teams.len(), 4);
        assert!(world.allied(0, 1) && world.allied(2, 3) && !world.allied(0, 2) && !world.allied(1, 3));
        assert_eq!(session.ais.iter().map(|a| a.team).collect::<Vec<_>>(), vec![2, 3]);
    }
    // Four minutes: long enough for the computers to build bases and send tanks.
    let mut prints = vec![BTreeMap::new(); 2];
    play(&mut sides, 7200, &mut prints, busy_players());
    assert_same(&prints, 0, 2000);
    assert!(sides.iter().all(|s| s.0.resyncs == 0), "the computers play alike on both machines");
    let w = &sides[0].1;
    for team in [2, 3] {
        let built = w.entities.iter().filter(|e| e.team == team).count();
        assert!(built > 8, "computer {team} has only {built} things");
    }

    // One machine goes wrong; the host's world and computer players put it right.
    sides[1].1.teams[2].metal += 400.0;
    let mut later = vec![BTreeMap::new(); 2];
    play(&mut sides, 9000, &mut later, busy_players());
    assert_eq!(sides[1].0.resyncs, 1);
    assert_same(&later, 8400, 150);

    // The guest leaves: the host fights on alone against both computers.
    let guest = sides.remove(1);
    drop(guest);
    let mut alone = vec![BTreeMap::new()];
    play(&mut sides, 9600, &mut alone, |_, _, _| {});
    let (session, world) = &sides[0];
    assert!(!world.teams[1].alive && world.winner.is_none());
    assert_eq!(session.left, vec![1]);
    assert_eq!(session.closed, None);
}

#[test]
fn a_lobby_with_computers_has_fewer_seats() {
    let mut hosting = Hosting::open(0).unwrap();
    hosting.room = 2;
    let address = format!("127.0.0.1:{}", hosting.port);
    let mut first = Joining::start(&address);
    let mut second = Joining::start(&address);
    let deadline = Instant::now() + Duration::from_secs(10);
    let (mut inside, mut refused) = (0, 0);
    let mut done = [false, false];
    while inside + refused < 2 {
        assert!(Instant::now() < deadline);
        hosting.poll();
        for (i, j) in [&mut first, &mut second].into_iter().enumerate() {
            if done[i] {
                continue;
            }
            match j.poll() {
                Ok(Joined::Waiting(_)) => {
                    inside += 1;
                    done[i] = true;
                }
                Err(why) => {
                    assert_eq!(why, "That game is full.");
                    refused += 1;
                    done[i] = true;
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!((inside, refused, hosting.players()), (1, 1, 2));
}
