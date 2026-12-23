//! Network play for two to four people.
//!
//! Every computer runs the same deterministic simulation and exchange only the
//! players' commands ("lockstep"). Time is cut into turns of TURN_TICKS steps;
//! a command given during one turn is carried out DELAY turns later everywhere,
//! and nobody starts a turn before having everyone's commands for it. Guests
//! talk only to the host, who passes their commands on to the others. Every
//! few seconds each guest sends the host a fingerprint of its world; if it
//! ever differs from the host's, the host sends that guest its whole world.
//! A player who leaves is defeated on the same turn on every computer.
//! Computer players run on every computer alike and travel with the world.
use crate::ai::Ai;
use crate::defs::MAX_TEAMS;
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
const PROTOCOL: u32 = 3;
const MAX_FRAME: usize = 32 << 20;

#[derive(Serialize, Deserialize, Clone, Debug)]
enum Msg {
    Hello { protocol: u32, version: String },
    /// Host to a waiting guest: how many players are in the lobby now.
    Lobby { players: u8 },
    /// Host to guest: the battlefield, the computer players, and which side the guest plays.
    Start { world: Vec<u8>, ais: Vec<u8>, team: u8 },
    Refuse(String),
    /// A side's commands for one turn. Guests' "team" is ignored by the host,
    /// which knows who is on the other end of each connection.
    Turn { team: u8, turn: u64, cmds: Vec<Command> },
    /// Host to guests: this side has left and is defeated at the start of "turn".
    Gone { team: u8, turn: u64 },
    Check { turn: u64, epoch: u32, fingerprint: u64 },
    Sync { world: Vec<u8>, ais: Vec<u8> },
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

fn pack_ais(ais: &[Ai]) -> Vec<u8> {
    codec().serialize(ais).unwrap_or_default()
}

/// The computer players that came with "world"; each must play one of its sides.
fn unpack_ais(bytes: &[u8], world: &World) -> Result<Vec<Ai>, String> {
    let ais: Vec<Ai> = codec().deserialize(bytes).map_err(|_| "The battlefield arrived damaged.".to_string())?;
    if ais.len() < MAX_TEAMS && ais.iter().all(|a| a.team < world.teams.len()) {
        Ok(ais)
    } else {
        Err("The battlefield arrived damaged.".to_string())
    }
}

/// A connection that sends and receives whole messages without ever blocking.
struct Link {
    stream: TcpStream,
    inbox: Vec<u8>,
    outbox: Vec<u8>,
    /// The other end has hung up; reported once everything it sent has been read.
    ended: bool,
}

impl Link {
    fn new(stream: TcpStream) -> Result<Link, String> {
        stream.set_nonblocking(true).map_err(|e| e.to_string())?;
        let _ = stream.set_nodelay(true);
        Ok(Link { stream, inbox: vec![], outbox: vec![], ended: false })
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
        while !self.ended {
            match self.stream.read(&mut buf) {
                Ok(0) => self.ended = true,
                Ok(n) => self.inbox.extend(&buf[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => self.ended = true,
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
        // Last words (a refusal, a goodbye) are delivered before the hang-up is.
        if self.ended && msgs.is_empty() {
            return Err("The other player disconnected.".to_string());
        }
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

/// The host's lobby: guests connect and wait until the host starts the match.
pub struct Hosting {
    listener: TcpListener,
    /// Connected, but have not said hello yet.
    strangers: Vec<Link>,
    guests: Vec<Link>,
    pub port: u16,
    /// How many people fit, the host included (fewer than four when computers play).
    pub room: usize,
}

impl Hosting {
    pub fn open(port: u16) -> Result<Hosting, String> {
        let listener = TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("Cannot listen on port {port}: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
        Ok(Hosting { listener, strangers: vec![], guests: vec![], port, room: MAX_TEAMS })
    }

    /// Everyone in the lobby, the host included.
    pub fn players(&self) -> usize {
        self.guests.len() + 1
    }

    /// Call every frame: lets people in and notices the ones who leave.
    pub fn poll(&mut self) {
        while let Ok((stream, _)) = self.listener.accept() {
            if let Ok(link) = Link::new(stream) {
                if self.strangers.len() < 16 {
                    self.strangers.push(link);
                }
            }
        }
        let before = self.guests.len();
        let mut i = 0;
        while i < self.strangers.len() {
            match self.strangers[i].poll() {
                Err(_) => {
                    self.strangers.remove(i);
                }
                Ok(msgs) if msgs.is_empty() => i += 1,
                Ok(msgs) => {
                    let mut link = self.strangers.remove(i);
                    match &msgs[0] {
                        // (Refusals wait for the hello, so that it is read before we hang up.)
                        Msg::Hello { .. } if self.guests.len() + 1 >= self.room.min(MAX_TEAMS) => {
                            link.send(&Msg::Refuse("That game is full.".to_string()));
                            let _ = link.flush();
                        }
                        Msg::Hello { protocol, version: theirs } if *protocol == PROTOCOL && *theirs == version() => self.guests.push(link),
                        Msg::Hello { version: theirs, .. } => {
                            link.send(&Msg::Refuse(format!("The host runs version {}, you run {}.", version(), theirs)));
                            let _ = link.flush();
                        }
                        _ => {}
                    }
                }
            }
        }
        // A guest has nothing to say while waiting, so any read error means they left.
        let mut left = false;
        self.guests.retain_mut(|g| {
            let ok = g.poll().is_ok_and(|msgs| msgs.is_empty()) && g.flush().is_ok();
            left |= !ok;
            ok
        });
        if left || self.guests.len() != before {
            let players = self.players() as u8;
            for g in self.guests.iter_mut() {
                g.send(&Msg::Lobby { players });
                let _ = g.flush();
            }
        }
    }

    /// Starts the match with everyone now in the lobby. The people play sides
    /// 0..players() of "world"; "ais" play the rest. Each guest gets a copy.
    pub fn start(self, world: &World, ais: Vec<Ai>) -> Session {
        let bytes = pack_world(world);
        let ai_bytes = pack_ais(&ais);
        let mut peers = vec![];
        for (i, mut link) in self.guests.into_iter().enumerate() {
            let team = i + 1;
            link.send(&Msg::Start { world: bytes.clone(), ais: ai_bytes.clone(), team: team as u8 });
            let _ = link.flush();
            peers.push(Peer { team, link, epoch: 0, needs_sync: false, checks: BTreeMap::new() });
        }
        Session::new(0, world.teams.len(), peers, ais)
    }
}

/// How far a guest has got.
pub enum Joined {
    Connecting,
    /// In the host's lobby with this many players, waiting for the host to start.
    Waiting(usize),
    /// The match has begun.
    Ready(Box<(Session, World)>),
}

/// The guest, connecting to a host and waiting in its lobby.
pub struct Joining {
    connecting: Option<Receiver<Result<TcpStream, String>>>,
    link: Option<Link>,
    players: usize,
}

impl Joining {
    /// "address" is a name or IP, optionally followed by ":port".
    pub fn start(address: &str) -> Joining {
        let address = address.trim().to_string();
        let (tx, rx) = channel();
        // Looking up a name and connecting can take seconds; do it off the frame loop.
        std::thread::spawn(move || {
            let has_port = address.rsplit_once(':').is_some_and(|(_, p)| p.parse::<u16>().is_ok());
            let target = if has_port { address.clone() } else { format!("{address}:{DEFAULT_PORT}") };
            let result = match target.to_socket_addrs().ok().and_then(|mut a| a.next()) {
                None => Err(format!("Cannot find \"{address}\".")),
                Some(addr) => TcpStream::connect_timeout(&addr, Duration::from_secs(6))
                    .map_err(|_| format!("Nobody is hosting at {target}.")),
            };
            let _ = tx.send(result);
        });
        Joining { connecting: Some(rx), link: None, players: 0 }
    }

    /// Call every frame.
    pub fn poll(&mut self) -> Result<Joined, String> {
        if let Some(rx) = &self.connecting {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return Ok(Joined::Connecting),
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
        let Some(link) = self.link.as_mut() else { return Ok(Joined::Connecting) };
        link.flush()?;
        let msgs = link.poll().map_err(|_| "The host closed the game.".to_string())?;
        for msg in msgs {
            match msg {
                Msg::Lobby { players } => self.players = players as usize,
                Msg::Start { world, ais, team } => {
                    let world = unpack_world(&world)?;
                    let ais = unpack_ais(&ais, &world)?;
                    let team = team as usize;
                    if team == 0 || team >= world.teams.len() {
                        return Err("The host answered with something unexpected.".to_string());
                    }
                    let link = self.link.take().ok_or("Could not connect.")?;
                    let host = Peer { team: 0, link, epoch: 0, needs_sync: false, checks: BTreeMap::new() };
                    let session = Session::new(team, world.teams.len(), vec![host], ais);
                    return Ok(Joined::Ready(Box::new((session, world))));
                }
                Msg::Refuse(why) => return Err(why),
                _ => return Err("The host answered with something unexpected.".to_string()),
            }
        }
        Ok(if self.players == 0 { Joined::Connecting } else { Joined::Waiting(self.players) })
    }
}

/// The other end of one connection: for the host, a guest; for a guest, the host.
struct Peer {
    team: usize,
    link: Link,
    /// How many times this guest has been handed the host's world.
    epoch: u32,
    needs_sync: bool,
    /// Fingerprints this guest has reported, by turn.
    checks: BTreeMap<u64, u64>,
}

/// A network game in progress, seen from one computer.
pub struct Session {
    /// The side this computer plays: the host is 0, guests 1 to 3.
    pub team: usize,
    players: usize,
    peers: Vec<Peer>,
    /// Commands given locally that have not been scheduled yet.
    pending: Vec<Command>,
    /// Every side's commands by turn (our own included).
    turns: Vec<BTreeMap<u64, Vec<Command>>>,
    /// For a side that has left: the turn at whose start it is defeated.
    gone: Vec<Option<u64>>,
    /// The first turn we have not yet sent our commands for.
    next_to_send: u64,
    my_checks: BTreeMap<u64, u64>,
    /// How many times a world has been handed over to repair a drift
    /// (as host: to anyone; as guest: to us).
    pub resyncs: u32,
    /// Set when the game cannot go on (a guest that lost its host), with the reason.
    pub closed: Option<String>,
    /// The last attempt to step found somebody's commands missing.
    pub waiting: bool,
    /// Sides that have just left, for the client to announce.
    pub left: Vec<usize>,
    /// The computer players. Every computer runs them, step for step alike.
    pub ais: Vec<Ai>,
}

impl Session {
    fn new(team: usize, players: usize, peers: Vec<Peer>, ais: Vec<Ai>) -> Session {
        // Nobody can have given a command for the first DELAY turns.
        let empty: BTreeMap<u64, Vec<Command>> = (0..DELAY).map(|t| (t, vec![])).collect();
        Session {
            team,
            players,
            peers,
            pending: vec![],
            turns: vec![empty; players],
            gone: vec![None; players],
            next_to_send: DELAY,
            my_checks: BTreeMap::new(),
            resyncs: 0,
            closed: None,
            waiting: false,
            left: vec![],
            ais,
        }
    }

    pub fn is_host(&self) -> bool {
        self.team == 0
    }

    fn is_computer(&self, team: usize) -> bool {
        self.ais.iter().any(|a| a.team == team)
    }

    /// One simulation step: the computer players think, then the world moves.
    fn advance(&mut self, world: &mut World) {
        for ai in self.ais.iter_mut() {
            ai.update(world);
        }
        world.step();
    }

    /// Hands in a command; everyone carries it out a couple of turns from now.
    pub fn issue(&mut self, cmd: Command) {
        if self.pending.len() < 256 {
            self.pending.push(cmd);
        }
    }

    /// How many turns of everybody else's commands are already here, beyond
    /// the current one. A big number means this computer is lagging behind.
    pub fn lead(&self, world: &World) -> u64 {
        let turn = world.tick / TURN_TICKS;
        (0..self.players)
            .filter(|t| *t != self.team && self.gone[*t].is_none() && !self.is_computer(*t))
            .map(|t| self.turns[t].keys().next_back().map_or(0, |last| last.saturating_sub(turn)))
            .min()
            .unwrap_or(0)
    }

    fn broadcast(&mut self, msg: &Msg, except: usize) {
        for p in self.peers.iter_mut().filter(|p| p.team != except) {
            p.link.send(msg);
        }
    }

    /// Host only: a guest is gone. Everyone defeats that side on the first
    /// turn it sent no commands for.
    fn drop_guest(&mut self, team: usize) {
        self.peers.retain(|p| p.team != team);
        if self.gone[team].is_some() {
            return;
        }
        let turn = self.turns[team].keys().next_back().map_or(0, |t| t + 1);
        self.gone[team] = Some(turn);
        self.left.push(team);
        self.broadcast(&Msg::Gone { team: team as u8, turn }, team);
    }

    /// Reads what has arrived. Call once a frame before stepping.
    pub fn receive(&mut self, world: &mut World) {
        if self.closed.is_some() {
            return;
        }
        let mut i = 0;
        while i < self.peers.len() {
            let from = self.peers[i].team;
            let msgs = match self.peers[i].link.poll() {
                Ok(m) => m,
                Err(e) if self.is_host() => {
                    let _ = e;
                    self.drop_guest(from);
                    continue;
                }
                Err(_) => {
                    self.closed = Some("The host left the game.".to_string());
                    return;
                }
            };
            let mut dropped = false;
            for msg in msgs {
                if self.is_host() {
                    match msg {
                        Msg::Turn { turn, cmds, .. } if cmds.len() <= 256 => {
                            if !self.turns[from].contains_key(&turn) {
                                self.broadcast(&Msg::Turn { team: from as u8, turn, cmds: cmds.clone() }, from);
                                self.turns[from].insert(turn, cmds);
                            }
                        }
                        Msg::Check { turn, epoch, fingerprint } => {
                            let p = &mut self.peers[i];
                            if epoch == p.epoch {
                                p.checks.insert(turn, fingerprint);
                                if self.my_checks.get(&turn).is_some_and(|mine| *mine != fingerprint) {
                                    p.needs_sync = true;
                                }
                            }
                        }
                        _ => {
                            // Bye, or something a guest has no business sending.
                            self.drop_guest(from);
                            dropped = true;
                            break;
                        }
                    }
                } else {
                    match msg {
                        Msg::Turn { team, turn, cmds } if (team as usize) < self.players && team as usize != self.team && cmds.len() <= 256 => {
                            self.turns[team as usize].entry(turn).or_insert(cmds);
                        }
                        Msg::Gone { team, turn } if (team as usize) < self.players && team as usize != self.team => {
                            self.gone[team as usize] = Some(turn);
                            self.left.push(team as usize);
                        }
                        Msg::Sync { world: bytes, ais } => match unpack_world(&bytes).and_then(|w| Ok((unpack_ais(&ais, &w)?, w))) {
                            Ok((ais, w)) if w.teams.len() == self.players => {
                                *world = w;
                                self.ais = ais;
                                self.resyncs += 1;
                                self.peers[i].epoch += 1;
                            }
                            _ => {
                                self.closed = Some("The battlefield arrived damaged.".to_string());
                                return;
                            }
                        },
                        _ => {
                            self.closed = Some("The host left the game.".to_string());
                            return;
                        }
                    }
                }
            }
            if !dropped {
                i += 1;
            }
        }
    }

    /// Advances the world by one step if everyone's commands allow it.
    /// Returns false (and sets "waiting") when it has to wait for them.
    pub fn step(&mut self, world: &mut World) -> bool {
        if self.closed.is_some() {
            return false;
        }
        if world.winner.is_some() {
            // The match is decided; only explosions are still playing out.
            self.advance(world);
            return true;
        }
        if world.tick % TURN_TICKS == 0 {
            let turn = world.tick / TURN_TICKS;
            if turn + DELAY >= self.next_to_send {
                let cmds = std::mem::take(&mut self.pending);
                let me = self.team;
                self.broadcast(&Msg::Turn { team: me as u8, turn: turn + DELAY, cmds: cmds.clone() }, me);
                self.turns[me].insert(turn + DELAY, cmds);
                self.next_to_send = turn + DELAY + 1;
            }
            let ready = (0..self.players)
                .all(|t| self.turns[t].contains_key(&turn) || self.gone[t].is_some_and(|g| turn >= g) || self.is_computer(t));
            if !ready {
                self.waiting = true;
                return false;
            }
            if self.is_host() {
                // Anyone who drifted gets the world as it stands at the start of this turn.
                let mut bytes = None;
                for p in self.peers.iter_mut().filter(|p| p.needs_sync) {
                    p.needs_sync = false;
                    p.epoch += 1;
                    p.checks.clear();
                    self.resyncs += 1;
                    let (world, ais) = bytes.get_or_insert_with(|| (pack_world(world), pack_ais(&self.ais))).clone();
                    p.link.send(&Msg::Sync { world, ais });
                }
            }
            if turn % CHECK_EVERY == 0 {
                let fingerprint = world.fingerprint();
                if self.is_host() {
                    self.my_checks.insert(turn, fingerprint);
                    for p in self.peers.iter_mut() {
                        if p.checks.get(&turn).is_some_and(|theirs| *theirs != fingerprint) {
                            p.needs_sync = true;
                        }
                    }
                } else if let Some(host) = self.peers.first_mut() {
                    host.link.send(&Msg::Check { turn, epoch: host.epoch, fingerprint });
                }
            }
            // Always in the same order on every computer: side 0 first.
            for team in 0..self.players {
                match self.gone[team] {
                    Some(g) if turn == g => world.defeat(team),
                    Some(g) if turn > g => {}
                    _ => {
                        for cmd in self.turns[team].get(&turn).into_iter().flatten() {
                            world.execute(team, cmd);
                        }
                    }
                }
            }
            // Keep a little history: after a repair a guest may replay a few turns.
            let keep = turn.saturating_sub(64);
            for t in self.turns.iter_mut() {
                t.retain(|k, _| *k >= keep);
            }
            let old = keep.saturating_sub(4 * CHECK_EVERY);
            self.my_checks.retain(|k, _| *k >= old);
            for p in self.peers.iter_mut() {
                p.checks.retain(|k, _| *k >= old);
            }
        }
        self.waiting = false;
        self.advance(world);
        true
    }

    /// Sends what has piled up. Call once a frame after stepping.
    pub fn flush(&mut self) {
        let mut failed = vec![];
        for p in self.peers.iter_mut() {
            if p.link.flush().is_err() {
                failed.push(p.team);
            }
        }
        for team in failed {
            if self.is_host() {
                self.drop_guest(team);
            } else if self.closed.is_none() {
                self.closed = Some("The host left the game.".to_string());
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Best effort: tell the others we are going.
        for p in self.peers.iter_mut() {
            p.link.send(&Msg::Bye);
            let _ = p.link.flush();
        }
    }
}
