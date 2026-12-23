//! Two-player network play.
//!
//! Both computers run the same deterministic simulation and exchange only the
//! players' commands ("lockstep"). Time is cut into turns of TURN_TICKS steps;
//! a command given during one turn is carried out DELAY turns later on both
//! sides, and neither side starts a turn before it has the other's commands
//! for it. Every few seconds the two compare a fingerprint of their worlds;
//! if they ever differ, the host sends its whole world and the guest adopts it.
use crate::world::{Command, World};
use bincode::Options;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;

pub const DEFAULT_PORT: u16 = 7777;
/// Simulation steps per turn (3 steps = a tenth of a second).
pub const TURN_TICKS: u64 = 3;
/// Turns between giving a command and both sides carrying it out.
const DELAY: u64 = 2;
/// Turns between fingerprint comparisons.
const CHECK_EVERY: u64 = 30;
/// Bump when messages change shape.
const PROTOCOL: u32 = 1;
const MAX_FRAME: usize = 32 << 20;

#[derive(Serialize, Deserialize, Clone, Debug)]
enum Msg {
    Hello { protocol: u32, version: String },
    /// The host's answer: the battlefield to play on.
    Start { world: Vec<u8> },
    Refuse(String),
    Turn { turn: u64, cmds: Vec<Command> },
    Check { turn: u64, epoch: u32, fingerprint: u64 },
    Sync { world: Vec<u8> },
    Bye,
}

fn codec() -> impl Options {
    bincode::DefaultOptions::new().with_limit(MAX_FRAME as u64)
}

fn pack_world(w: &World) -> Vec<u8> {
    codec().serialize(w).unwrap_or_default()
}

fn unpack_world(bytes: &[u8]) -> Result<World, String> {
    let w: World = codec().deserialize(bytes).map_err(|_| "The battlefield arrived damaged.".to_string())?;
    if w.sane() { Ok(w) } else { Err("The battlefield arrived damaged.".to_string()) }
}

/// A connection that sends and receives whole messages without ever blocking.
struct Link {
    stream: TcpStream,
    inbox: Vec<u8>,
    outbox: Vec<u8>,
}

impl Link {
    fn new(stream: TcpStream) -> Result<Link, String> {
        stream.set_nonblocking(true).map_err(|e| e.to_string())?;
        let _ = stream.set_nodelay(true);
        Ok(Link { stream, inbox: vec![], outbox: vec![] })
    }

    fn send(&mut self, msg: &Msg) {
        if let Ok(bytes) = codec().serialize(msg) {
            self.outbox.extend((bytes.len() as u32).to_le_bytes());
            self.outbox.extend(bytes);
        }
    }

    /// Pushes out as much as the socket takes right now.
    fn flush(&mut self) -> Result<(), String> {
        while !self.outbox.is_empty() {
            match self.stream.write(&self.outbox) {
                Ok(0) => return Err("The connection was closed.".to_string()),
                Ok(n) => {
                    self.outbox.drain(..n);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return Err("The connection was lost.".to_string()),
            }
        }
        Ok(())
    }

    /// Every complete message that has arrived.
    fn poll(&mut self) -> Result<Vec<Msg>, String> {
        let mut buf = [0u8; 16384];
        loop {
            match self.stream.read(&mut buf) {
                Ok(0) => return Err("The other player disconnected.".to_string()),
                Ok(n) => self.inbox.extend(&buf[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return Err("The other player disconnected.".to_string()),
            }
        }
        let mut msgs = vec![];
        let mut at = 0;
        while self.inbox.len() - at >= 4 {
            let len = u32::from_le_bytes([self.inbox[at], self.inbox[at + 1], self.inbox[at + 2], self.inbox[at + 3]]) as usize;
            if len > MAX_FRAME {
                return Err("The other side sent something that is not Future Wars.".to_string());
            }
            if self.inbox.len() - at - 4 < len {
                break;
            }
            let msg = codec()
                .deserialize(&self.inbox[at + 4..at + 4 + len])
                .map_err(|_| "The other side sent something that is not Future Wars.".to_string())?;
            msgs.push(msg);
            at += 4 + len;
        }
        self.inbox.drain(..at);
        Ok(msgs)
    }
}

fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// This computer's address on the local network, for telling the other player.
/// (Asks the system which interface it would use to reach the internet;
/// nothing is actually sent.)
pub fn local_address() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then(|| ip.to_string())
}

/// The host, waiting for the other player to connect.
pub struct Hosting {
    listener: TcpListener,
    guest: Option<Link>,
    pub port: u16,
}

impl Hosting {
    pub fn open(port: u16) -> Result<Hosting, String> {
        let listener = TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("Cannot listen on port {port}: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
        Ok(Hosting { listener, guest: None, port })
    }

    /// Call every frame. Returns the session once a compatible guest has
    /// joined; the guest is sent "world" to play on.
    pub fn poll(&mut self, world: &World) -> Option<Session> {
        if self.guest.is_none() {
            if let Ok((stream, _)) = self.listener.accept() {
                self.guest = Link::new(stream).ok();
            }
        }
        let link = self.guest.as_mut()?;
        let msgs = match link.poll() {
            Ok(m) => m,
            Err(_) => {
                self.guest = None;
                return None;
            }
        };
        for msg in msgs {
            match msg {
                Msg::Hello { protocol, version: theirs } if protocol == PROTOCOL && theirs == version() => {
                    let mut link = self.guest.take()?;
                    link.send(&Msg::Start { world: pack_world(world) });
                    let _ = link.flush();
                    return Some(Session::new(link, 0));
                }
                Msg::Hello { version: theirs, .. } => {
                    link.send(&Msg::Refuse(format!("The host runs version {}, you run {}.", version(), theirs)));
                    let _ = link.flush();
                    self.guest = None;
                    return None;
                }
                _ => {
                    self.guest = None;
                    return None;
                }
            }
        }
        None
    }
}

/// The guest, connecting to a host.
pub struct Joining {
    connecting: Option<Receiver<Result<TcpStream, String>>>,
    link: Option<Link>,
}

impl Joining {
    /// "address" is a name or IP, optionally followed by ":port".
    pub fn start(address: &str) -> Joining {
        let address = address.trim().to_string();
        let (tx, rx) = channel();
        // Looking up a name and connecting can take seconds; do it off the frame loop.
        std::thread::spawn(move || {
            let target = if address.rsplit(':').next().is_some_and(|p| p.parse::<u16>().is_ok()) && address.contains(':') {
                address.clone()
            } else {
                format!("{address}:{DEFAULT_PORT}")
            };
            let result = match target.to_socket_addrs().ok().and_then(|mut a| a.next()) {
                None => Err(format!("Cannot find \"{address}\".")),
                Some(addr) => TcpStream::connect_timeout(&addr, Duration::from_secs(6))
                    .map_err(|_| format!("Nobody is hosting at {target}.")),
            };
            let _ = tx.send(result);
        });
        Joining { connecting: Some(rx), link: None }
    }

    /// Call every frame. Ok(None) while still trying; then the session and
    /// the battlefield, or the reason it failed.
    pub fn poll(&mut self) -> Result<Option<(Session, World)>, String> {
        if let Some(rx) = &self.connecting {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return Ok(None),
                Err(TryRecvError::Disconnected) => return Err("Could not connect.".to_string()),
                Ok(Err(e)) => return Err(e),
                Ok(Ok(stream)) => {
                    let mut link = Link::new(stream)?;
                    link.send(&Msg::Hello { protocol: PROTOCOL, version: version() });
                    link.flush()?;
                    self.link = Some(link);
                    self.connecting = None;
                }
            }
        }
        let Some(link) = self.link.as_mut() else { return Ok(None) };
        link.flush()?;
        for msg in link.poll()? {
            match msg {
                Msg::Start { world } => {
                    let world = unpack_world(&world)?;
                    let link = self.link.take().ok_or("Could not connect.")?;
                    return Ok(Some((Session::new(link, 1), world)));
                }
                Msg::Refuse(why) => return Err(why),
                _ => return Err("The host answered with something unexpected.".to_string()),
            }
        }
        Ok(None)
    }
}

/// A network game in progress, seen from one side.
pub struct Session {
    link: Link,
    /// The side this computer plays: the host is 0, the guest 1.
    pub team: usize,
    /// Commands given locally that have not been scheduled yet.
    pending: Vec<Command>,
    mine: BTreeMap<u64, Vec<Command>>,
    theirs: BTreeMap<u64, Vec<Command>>,
    /// The first turn we have not yet sent our commands for.
    next_to_send: u64,
    my_checks: BTreeMap<u64, u64>,
    their_checks: BTreeMap<u64, u64>,
    needs_sync: bool,
    /// How many times the guest has been handed the host's world.
    pub resyncs: u32,
    /// Set when the game cannot go on, with the reason.
    pub closed: Option<String>,
    /// The last attempt to step found the other side's commands missing.
    pub waiting: bool,
}

impl Session {
    fn new(link: Link, team: usize) -> Session {
        // Nobody can have given a command for the first DELAY turns.
        let empty: BTreeMap<u64, Vec<Command>> = (0..DELAY).map(|t| (t, vec![])).collect();
        Session {
            link,
            team,
            pending: vec![],
            mine: empty.clone(),
            theirs: empty,
            next_to_send: DELAY,
            my_checks: BTreeMap::new(),
            their_checks: BTreeMap::new(),
            needs_sync: false,
            resyncs: 0,
            closed: None,
            waiting: false,
        }
    }

    /// Hands in a command; both sides carry it out a couple of turns from now.
    pub fn issue(&mut self, cmd: Command) {
        if self.pending.len() < 256 {
            self.pending.push(cmd);
        }
    }

    /// How many turns of the other side's commands are already here, beyond
    /// the current one. A big number means this side is lagging behind.
    pub fn lead(&self, world: &World) -> u64 {
        let turn = world.tick / TURN_TICKS;
        self.theirs.keys().next_back().map_or(0, |last| last.saturating_sub(turn))
    }

    fn fail(&mut self, why: String) {
        if self.closed.is_none() {
            self.closed = Some(why);
        }
    }

    /// Reads what has arrived. Call once a frame before stepping.
    pub fn receive(&mut self, world: &mut World) {
        if self.closed.is_some() {
            return;
        }
        let msgs = match self.link.poll() {
            Ok(m) => m,
            Err(e) => return self.fail(e),
        };
        for msg in msgs {
            match msg {
                Msg::Turn { turn, cmds } => {
                    if cmds.len() <= 256 {
                        self.theirs.entry(turn).or_insert(cmds);
                    }
                }
                Msg::Check { turn, epoch, fingerprint } => {
                    if epoch == self.resyncs {
                        self.their_checks.insert(turn, fingerprint);
                        self.compare(turn);
                    }
                }
                Msg::Sync { world: bytes } if self.team == 1 => match unpack_world(&bytes) {
                    Ok(w) => {
                        *world = w;
                        self.resyncs += 1;
                        self.my_checks.clear();
                        self.their_checks.clear();
                    }
                    Err(e) => return self.fail(e),
                },
                Msg::Bye => return self.fail("The other player left the game.".to_string()),
                _ => return self.fail("The other side sent something unexpected.".to_string()),
            }
        }
    }

    fn compare(&mut self, turn: u64) {
        if let (Some(a), Some(b)) = (self.my_checks.get(&turn), self.their_checks.get(&turn)) {
            if a != b {
                self.needs_sync = true;
            }
        }
    }

    /// Advances the world by one step if the other side's commands allow it.
    /// Returns false (and sets "waiting") when it has to wait for them.
    pub fn step(&mut self, world: &mut World) -> bool {
        if self.closed.is_some() {
            return false;
        }
        if world.winner.is_some() {
            // The match is decided; only explosions are still playing out.
            world.step();
            return true;
        }
        if world.tick % TURN_TICKS == 0 {
            let turn = world.tick / TURN_TICKS;
            if turn + DELAY >= self.next_to_send {
                let cmds = std::mem::take(&mut self.pending);
                self.link.send(&Msg::Turn { turn: turn + DELAY, cmds: cmds.clone() });
                self.mine.insert(turn + DELAY, cmds);
                self.next_to_send = turn + DELAY + 1;
            }
            if !self.theirs.contains_key(&turn) || !self.mine.contains_key(&turn) {
                self.waiting = true;
                return false;
            }
            if self.team == 0 && self.needs_sync {
                self.needs_sync = false;
                self.resyncs += 1;
                self.my_checks.clear();
                self.their_checks.clear();
                self.link.send(&Msg::Sync { world: pack_world(world) });
            }
            if turn % CHECK_EVERY == 0 {
                let fingerprint = world.fingerprint();
                self.my_checks.insert(turn, fingerprint);
                self.link.send(&Msg::Check { turn, epoch: self.resyncs, fingerprint });
                self.compare(turn);
            }
            // Always in the same order on both computers: host first.
            let (host, guest) = if self.team == 0 { (&self.mine, &self.theirs) } else { (&self.theirs, &self.mine) };
            for (team, cmds) in [(0, host.get(&turn)), (1, guest.get(&turn))] {
                for cmd in cmds.into_iter().flatten() {
                    world.execute(team, cmd);
                }
            }
            // Keep a little history: after a resync the guest may replay a few turns.
            let keep = turn.saturating_sub(64);
            self.mine.retain(|t, _| *t >= keep);
            self.theirs.retain(|t, _| *t >= keep);
            self.my_checks.retain(|t, _| *t >= keep.saturating_sub(4 * CHECK_EVERY));
            self.their_checks.retain(|t, _| *t >= keep.saturating_sub(4 * CHECK_EVERY));
        }
        self.waiting = false;
        world.step();
        true
    }

    /// Sends what has piled up. Call once a frame after stepping.
    pub fn flush(&mut self) {
        if self.closed.is_none() {
            if let Err(e) = self.link.flush() {
                self.fail(e);
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Best effort: tell the other side we are going.
        if self.closed.is_none() {
            self.link.send(&Msg::Bye);
            let _ = self.link.flush();
        }
    }
}
