//! Two players over a network. Each program runs the floor for its own player and tells the other where that one is, what
//! it did to the doors and what it hit; see docs/DUEL.md for the packet. The one who shoots says what is hit, and the one
//! who is hit keeps count of its own health. Everything is sent as running totals, so a lost packet costs nothing.
use std::io::ErrorKind;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::Arc;

use wolf_core::definition::ActorDefinition;
use wolf_core::world::{Cue, Enemy, EnemyKind, Event, Point, TICS, Used, World};

pub const PORT: u16 = 19_920;
pub const SIZE: usize = 35;
const MAGIC: [u8; 4] = *b"BWDL";
const VERSION: u8 = 1;
const EVERY: f64 = 1.0 / 30.0;
/// So long without a word and the other one is taken to be gone.
const SILENCE: f64 = 3.0;
/// Nobody can be hurt this long after beginning.
const SHELTER: f64 = 2.0;
const ALIVE: u8 = 1;
const MOVING: u8 = 2;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Packet {
    pub flags: u8,
    pub map: u8,
    pub weapon: u8,
    /// How many floors the sender's files have: both need the same game.
    pub maps: u8,
    /// Other each time a program is started.
    pub session: u16,
    pub number: u16,
    /// In 256ths of a tile.
    pub x: u16,
    pub z: u16,
    /// 1024 to the turn; 0 looks north, a quarter more looks west.
    pub angle: u16,
    pub health: u8,
    pub life: u8,
    pub shots: u8,
    pub deaths: u8,
    /// Which life of the receiver's the damage is for, and all of it so far.
    pub hit_life: u8,
    pub hit_total: u16,
    /// Doors and walls worked so far, and the last four of them, the newest first, as (code, index).
    pub seq: u8,
    pub used: [(u8, u8); 4],
}

impl Packet {
    pub fn bytes(&self) -> [u8; SIZE] {
        let mut out = [0; SIZE];
        out[..4].copy_from_slice(&MAGIC);
        out[4..9].copy_from_slice(&[VERSION, self.flags, self.map, self.weapon, self.maps]);
        for (at, word) in [(9, self.session), (11, self.number), (13, self.x), (15, self.z), (17, self.angle), (24, self.hit_total)] {
            out[at..at + 2].copy_from_slice(&word.to_le_bytes());
        }
        out[19..24].copy_from_slice(&[self.health, self.life, self.shots, self.deaths, self.hit_life]);
        out[26] = self.seq;
        for (place, (code, index)) in out[27..].chunks_mut(2).zip(self.used) {
            place.copy_from_slice(&[code, index]);
        }
        out
    }

    pub fn read(data: &[u8]) -> Option<Self> {
        if data.len() != SIZE || data[..4] != MAGIC || data[4] != VERSION {
            return None;
        }
        let word = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
        Some(Self {
            flags: data[5],
            map: data[6],
            weapon: data[7],
            maps: data[8],
            session: word(9),
            number: word(11),
            x: word(13),
            z: word(15),
            angle: word(17),
            health: data[19],
            life: data[20],
            shots: data[21],
            deaths: data[22],
            hit_life: data[23],
            hit_total: word(24),
            seq: data[26],
            used: std::array::from_fn(|i| (data[27 + i * 2], data[28 + i * 2])),
        })
    }
}

fn code(used: Used) -> (u8, u8) {
    match used {
        Used::Door { index, open } => (if open { 1 } else { 2 }, index),
        Used::Wall { index, east, south } => {
            let code = match (east, south) {
                (1, _) => 3,
                (-1, _) => 4,
                (_, 1) => 5,
                _ => 6,
            };
            (code, index)
        }
    }
}

fn used((code, index): (u8, u8)) -> Option<Used> {
    let wall = |east, south| Some(Used::Wall { index, east, south });
    match code {
        1 | 2 => Some(Used::Door { index, open: code == 1 }),
        3 => wall(1, 0),
        4 => wall(-1, 0),
        5 => wall(0, 1),
        6 => wall(0, -1),
        _ => None,
    }
}

/// What has been taken in from the other program.
struct Theirs {
    last: Packet,
    seq: u8,
    /// Damage of theirs already taken from this life.
    taken: u16,
}

pub struct Duel {
    socket: UdpSocket,
    pub host: bool,
    peer: Option<SocketAddr>,
    mine: Packet,
    theirs: Option<Theirs>,
    silent: f64,
    since_sent: f64,
    shelter: f64,
    /// The other player as it is drawn.
    figure: Option<Enemy>,
    /// Seconds left in which someone with other game files was just heard from.
    mismatch: f64,
    /// Seconds left in which a second Escape leaves the duel.
    pub leaving: f64,
}

impl Duel {
    /// Waits on `port` for whoever comes.
    pub fn host(port: u16) -> std::io::Result<Self> {
        Self::open(UdpSocket::bind(("0.0.0.0", port))?, true, None)
    }

    /// Calls on the host, named with or without a port.
    pub fn join(host: &str) -> std::io::Result<Self> {
        let named = if host.contains(':') { host.to_owned() } else { format!("{host}:{PORT}") };
        let peer = named.to_socket_addrs()?.find(SocketAddr::is_ipv4);
        let peer = peer.ok_or_else(|| std::io::Error::new(ErrorKind::NotFound, format!("no address for {host}")))?;
        Self::open(UdpSocket::bind(("0.0.0.0", 0))?, false, Some(peer))
    }

    fn open(socket: UdpSocket, host: bool, peer: Option<SocketAddr>) -> std::io::Result<Self> {
        socket.set_nonblocking(true)?;
        let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |time| time.subsec_nanos());
        let port = socket.local_addr()?.port();
        let mine = Packet { session: (clock as u16) ^ (clock >> 16) as u16 ^ port, ..Packet::default() };
        Ok(Self { socket, host, peer, mine, theirs: None, silent: f64::MAX, since_sent: EVERY, shelter: SHELTER, figure: None, mismatch: 0.0, leaving: 0.0 })
    }

    pub fn port(&self) -> u16 {
        self.socket.local_addr().map_or(0, |address| address.port())
    }

    pub fn connected(&self) -> bool {
        self.silent < SILENCE
    }

    pub fn mismatched(&self) -> bool {
        self.mismatch > 0.0
    }

    pub fn figure(&self) -> Option<&Enemy> {
        self.figure.as_ref().filter(|_| self.connected())
    }

    /// How many times each has got the other: this player first.
    pub fn score(&self) -> (u8, u8) {
        (self.theirs.as_ref().map_or(0, |theirs| theirs.last.deaths), self.mine.deaths)
    }

    pub fn shot(&mut self) {
        self.mine.shots = self.mine.shots.wrapping_add(1);
    }

    pub fn hit(&mut self, damage: i32) {
        self.mine.hit_total = self.mine.hit_total.saturating_add(damage.clamp(0, 1000) as u16);
    }

    pub fn used(&mut self, what: Used) {
        self.mine.used.rotate_right(1);
        self.mine.used[0] = code(what);
        self.mine.seq = self.mine.seq.wrapping_add(1);
    }

    pub fn died(&mut self) {
        self.mine.deaths = self.mine.deaths.wrapping_add(1);
    }

    pub fn respawned(&mut self) {
        self.mine.life = self.mine.life.wrapping_add(1);
        self.shelter = SHELTER;
        if let Some(theirs) = &mut self.theirs {
            theirs.taken = 0;
        }
    }

    /// Takes in what has come and moves the other player on. `Some` is a floor to begin anew: somebody has just come, or
    /// the host is on another floor than this program.
    pub fn receive(&mut self, world: &mut World, maps: usize, heard: &mut Vec<Event>, seconds: f64) -> Option<usize> {
        self.silent += seconds;
        self.shelter -= seconds;
        self.leaving -= seconds;
        self.mismatch -= seconds;
        let mut change = None;
        let mut buffer = [0; 64];
        for _ in 0..64 {
            let (length, from) = match self.socket.recv_from(&mut buffer) {
                Ok(received) => received,
                // Windows reports here that an earlier packet found nobody; there may be more behind it.
                Err(error) if error.kind() == ErrorKind::ConnectionReset => continue,
                Err(_) => break,
            };
            let Some(packet) = Packet::read(&buffer[..length]) else { continue };
            // The one already here keeps the place while it is heard from. A host that has not been heard yet may answer
            // from another of its addresses than the one called.
            let answer = !self.host && self.theirs.is_none() && self.peer.is_some_and(|peer| peer.port() == from.port());
            if self.peer.is_some_and(|peer| peer != from) && !answer && (!self.host || self.connected()) {
                continue;
            }
            if usize::from(packet.maps) != maps || usize::from(packet.map) >= maps {
                // The host answers all the same, so that the other one is told too.
                if !self.connected() {
                    self.peer = Some(from);
                }
                self.mismatch = SILENCE;
                continue;
            }
            if usize::from(packet.x >> 8) >= world.map.width || usize::from(packet.z >> 8) >= world.map.depth {
                continue;
            }
            self.peer = Some(from);
            let new = self.take(packet, world, heard);
            let floor = if self.host { world.map.number } else { usize::from(packet.map) };
            if new || floor != world.map.number {
                change = Some(floor);
            }
        }
        self.walk(seconds);
        world.rival = self.figure().filter(|figure| figure.alive).map(|figure| figure.position);
        change
    }

    /// `true` for the first packet from a program not heard before.
    fn take(&mut self, packet: Packet, world: &mut World, heard: &mut Vec<Event>) -> bool {
        let live = self.connected();
        let new = self.theirs.as_ref().is_none_or(|theirs| theirs.last.session != packet.session);
        if new {
            // Another program in the other one's place: the score starts over.
            if self.theirs.is_some() {
                self.mine.deaths = 0;
            }
            self.theirs = Some(Theirs { last: packet, seq: packet.seq, taken: 0 });
            self.mine.hit_total = 0;
            self.figure = Some(figure(world, &packet));
            heard.push(Event::Message("The other player is here".into()));
        }
        let Some(theirs) = &mut self.theirs else { return new };
        // A packet that has been overtaken says nothing new. After a long silence the numbers mean nothing.
        if !new && live && packet.number.wrapping_sub(theirs.last.number) as i16 <= 0 {
            return new;
        }
        self.silent = 0.0;
        let before = theirs.last;
        theirs.last = packet;
        // Their doors and walls, the oldest first.
        let behind = packet.seq.wrapping_sub(theirs.seq);
        if behind > 0 && behind < 128 {
            for place in (0..usize::from(behind).min(4)).rev() {
                if let Some(what) = used(packet.used[place]) {
                    world.apply_used(what);
                }
            }
            theirs.seq = packet.seq;
        }
        if packet.hit_life == self.mine.life && packet.hit_total > theirs.taken {
            let damage = i32::from(packet.hit_total - theirs.taken);
            theirs.taken = packet.hit_total;
            if self.shelter <= 0.0 {
                world.hurt_by_rival(damage);
            }
        }
        if packet.life != before.life {
            self.mine.hit_total = 0;
            self.figure = Some(figure(world, &packet));
        }
        let Some(shown) = &mut self.figure else { return new };
        if packet.shots != before.shots {
            shown.attack_time = shown.profile.attack_frames.iter().map(|frame| f64::from(frame.tics)).sum::<f64>() / TICS;
            shown.attack_tics = 0.0;
            let weapon = world.definition.as_ref().and_then(|definition| definition.weapons.get(&packet.weapon));
            let sound = weapon.and_then(|weapon| weapon.fire_sound.clone()).unwrap_or_else(|| "ATKPISTOLSND".into());
            heard.push(Event::Sound { cue: Cue::Named(sound), at: Some(shown.position) });
        }
        if packet.flags & ALIVE == 0 && shown.alive {
            shown.alive = false;
            shown.death_tics = 0.0;
            heard.push(Event::Sound { cue: Cue::Named("LEBENSND".into()), at: Some(shown.position) });
        }
        new
    }

    /// The figure goes after the last place heard of, without jumping.
    fn walk(&mut self, seconds: f64) {
        let Some((theirs, figure)) = self.theirs.as_ref().zip(self.figure.as_mut()) else { return };
        let there = place(&theirs.last);
        let gap = figure.position.distance(there);
        let way = figure.position.towards(there);
        figure.position = if gap > 1.5 { there } else { Point::new(figure.position.x + way.x * (seconds * 15.0).min(1.0), figure.position.z + way.z * (seconds * 15.0).min(1.0)) };
        let yaw = f64::from(theirs.last.angle) / 1024.0 * std::f64::consts::TAU;
        figure.facing = Some(Point::new(-yaw.sin(), -yaw.cos()));
        figure.moving = theirs.last.flags & MOVING != 0;
        figure.walk_tics += seconds * TICS;
        figure.attack_tics += seconds * TICS;
        figure.attack_time = (figure.attack_time - seconds).max(0.0);
        if !figure.alive {
            figure.death_tics += seconds * TICS;
        }
    }

    /// Tells the other program how things stand here, some thirty times a second.
    pub fn send(&mut self, world: &World, maps: usize, at: Point, yaw: f64, seconds: f64) {
        self.since_sent += seconds;
        let Some(peer) = self.peer else { return };
        if self.since_sent < EVERY {
            return;
        }
        self.since_sent = 0.0;
        let part = |value: f64| (value * 256.0).clamp(0.0, 65_535.0) as u16;
        let alive = world.player.health > 0;
        // Walking is being somewhere else than in the packet before, however one got there.
        let moving = self.mine.number > 0 && (part(at.x), part(at.z)) != (self.mine.x, self.mine.z);
        self.mine.flags = if alive { ALIVE } else { 0 } | if moving && alive { MOVING } else { 0 };
        self.mine.map = world.map.number as u8;
        self.mine.maps = maps as u8;
        self.mine.weapon = world.player.weapon;
        self.mine.number = self.mine.number.wrapping_add(1);
        (self.mine.x, self.mine.z) = (part(at.x), part(at.z));
        self.mine.angle = ((yaw / std::f64::consts::TAU).rem_euclid(1.0) * 1024.0) as u16 % 1024;
        self.mine.health = world.player.health.clamp(0, 255) as u8;
        self.mine.hit_life = self.theirs.as_ref().map_or(0, |theirs| theirs.last.life);
        // A packet that cannot be sent now is as good as one lost on the way.
        let _ = self.socket.send_to(&self.mine.bytes(), peer);
    }
}

fn place(packet: &Packet) -> Point {
    Point::new(f64::from(packet.x) / 256.0, f64::from(packet.z) / 256.0)
}

/// The other player looks like a man of the SS.
fn figure(world: &World, packet: &Packet) -> Enemy {
    let authored = world.definition.as_ref().and_then(|definition| definition.actors.get("ss")).cloned();
    let profile = authored.unwrap_or_else(|| ActorDefinition { sprite_page: Some(244), rotates: true, ..ActorDefinition::default() });
    let mut figure = Enemy::new(0, EnemyKind::Ss, "ss", place(packet), Arc::new(profile));
    figure.alive = packet.flags & ALIVE != 0;
    // Found dead, it has been lying there.
    figure.death_tics = 1000.0;
    figure
}

#[cfg(test)]
mod tests {
    use super::*;
    use wolf_core::definition::Difficulty;
    use wolf_core::rng::Rng;

    struct Side {
        duel: Duel,
        world: World,
        at: Point,
        heard: Vec<Event>,
    }

    impl Side {
        fn new(duel: Duel) -> Self {
            let mut world = World::training(Difficulty::default(), Rng::seeded(7));
            world.prepare_duel();
            let at = world.spawn.position;
            Self { duel, world, at, heard: Vec::new() }
        }
    }

    /// A tenth of a second on both sides.
    fn pass(a: &mut Side, b: &mut Side) -> [Option<usize>; 2] {
        for side in [&mut *a, &mut *b] {
            side.duel.send(&side.world, 1, side.at, 0.0, 0.1);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        [a, b].map(|side| side.duel.receive(&mut side.world, 1, &mut side.heard, 0.1))
    }

    fn pair() -> (Side, Side) {
        let host = Duel::host(0).unwrap();
        let port = host.port();
        (Side::new(host), Side::new(Duel::join(&format!("127.0.0.1:{port}")).unwrap()))
    }

    #[test]
    fn a_packet_reads_as_written() {
        let packet = Packet { flags: 3, map: 9, weapon: 2, maps: 60, session: 0xbeef, number: 513, x: 7552, z: 14720, angle: 1023, health: 88, life: 2, shots: 250, deaths: 3, hit_life: 1, hit_total: 300, seq: 9, used: [(1, 2), (2, 3), (3, 4), (6, 0)] };
        let bytes = packet.bytes();
        assert_eq!(Packet::read(&bytes), Some(packet));
        assert_eq!(Packet::read(&bytes[1..]), None);
    }

    #[test]
    fn the_two_meet_and_a_hit_is_counted_once() {
        let (mut a, mut b) = pair();
        for _ in 0..4 {
            pass(&mut a, &mut b);
        }
        assert!(a.duel.connected() && b.duel.connected());
        assert!(a.world.rival.is_some() && b.duel.figure().is_some());
        // Past the shelter.
        for _ in 0..25 {
            pass(&mut a, &mut b);
        }
        a.duel.hit(30);
        for _ in 0..5 {
            pass(&mut a, &mut b);
        }
        assert_eq!(b.world.player.health, 70);
        a.duel.hit(70);
        for _ in 0..3 {
            pass(&mut a, &mut b);
        }
        assert_eq!(b.world.player.health, 0);
        b.duel.died();
        for _ in 0..3 {
            pass(&mut a, &mut b);
        }
        assert_eq!((a.duel.score(), b.duel.score()), ((1, 0), (0, 1)));
        assert_eq!(a.world.rival, None);
        // A new life is not hurt by what was said about the old one.
        b.world.respawn_duellist();
        b.duel.respawned();
        for _ in 0..30 {
            pass(&mut a, &mut b);
        }
        assert_eq!(b.world.player.health, 100);
        assert!(a.world.rival.is_some());
    }

    #[test]
    fn the_floor_begins_anew_when_somebody_comes() {
        let (mut a, mut b) = pair();
        let mut begun = [0, 0];
        for _ in 0..6 {
            for (count, floor) in begun.iter_mut().zip(pass(&mut a, &mut b)) {
                *count += usize::from(floor.is_some());
            }
        }
        assert_eq!(begun, [1, 1]);
        // Another program in the joiner's place, once the first one has been silent long enough.
        let port = a.duel.port();
        let mut c = Side::new(Duel::join(&format!("127.0.0.1:{port}")).unwrap());
        a.duel.died();
        a.duel.silent = SILENCE;
        let mut begun = 0;
        for _ in 0..6 {
            begun += usize::from(pass(&mut a, &mut c)[0].is_some());
        }
        assert_eq!(begun, 1);
        assert_eq!(a.duel.score(), (0, 0));
    }

    #[test]
    fn a_door_worked_on_one_side_opens_on_the_other() {
        let (mut a, mut b) = pair();
        for _ in 0..3 {
            pass(&mut a, &mut b);
        }
        a.duel.used(Used::Door { index: 0, open: true });
        for _ in 0..3 {
            pass(&mut a, &mut b);
        }
        b.world.update(2.0, b.at);
        assert_eq!(b.world.doors[0].openness, 1.0);
    }
}
