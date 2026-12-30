//! Which clips a character is playing, how far into them it is, and how the two halves of its body are mixed.
//!
//! The rules' own state drives the clips; nothing here feeds back into play. Only `std` is used and nothing knows of the
//! engine: whoever draws the figure fills an [`Input`] from `wolf_core::world::Enemy` once after every step of the world,
//! and puts what [`Motion::playing`] says on the bones.
//!
//! ```text
//! Input { id: e.id, position: [e.position.x, e.position.z], facing: e.facing.map(|f| [f.x, f.z]), alive: e.alive,
//!         health: e.health, attack_time: e.attack_time, attack_tics: e.attack_tics, pain_time: e.pain_time,
//!         pain_pose: e.pain_pose, death_tics: e.death_tics }
//! ```

use std::f32::consts::{PI, TAU};

/// The rules count in these, and the clips are authored in them.
pub const TICS: f32 = 70.0;
/// Metres of a model that make one tile, the height of a wall as the models are built.
pub const MODEL_TILE: f32 = 2.336;

/// The rules do the damage the moment an attack begins, so its clip is entered this long before the blow shows.
const STRIKE_LEAD: f32 = 2.0 / TICS;
/// Seconds to blend into an attack: short, to be all there when the blow shows.
const ATTACK_FADE: f32 = 0.04;
const PAIN_FADE: f32 = 0.04;
const DEATH_FADE: f32 = 0.06;
const BASE_FADE: f32 = 0.14;
/// The legs go on walking this long after the last step.
const STILL_AFTER: f32 = 0.12;
/// Tiles per second below which a figure stands. The slowest walker does 0.55.
const CREEP: f32 = 0.05;
/// Farther than this in one step is a jump, which the legs do not walk.
const JUMP: f32 = 1.0;
/// The legs walk backwards only when a step goes this much against the facing (the cosine of the angle between them). One
/// who steps sideways, as the other player of a duel does, would else flick between the two.
const BACKWARDS: f32 = -0.25;
/// How fast a figure turns: the share of the rest of the way left after a second is `exp(-TURN)`.
const TURN: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clip {
    Idle,
    Walk,
    Attack,
    /// The attack once more, so that a new one can blend out of the one before it.
    AttackAgain,
    PainA,
    PainB,
    Death,
    Cheer,
    Fly,
}

impl Clip {
    pub const ALL: [Clip; 9] =
        [Clip::Idle, Clip::Walk, Clip::Attack, Clip::AttackAgain, Clip::PainA, Clip::PainB, Clip::Death, Clip::Cheer, Clip::Fly];

    /// The name of the animation in the model's file.
    pub fn track(self) -> &'static str {
        match self {
            Clip::Idle => "Idle",
            Clip::Walk => "Walk",
            Clip::Attack | Clip::AttackAgain => "Attack",
            Clip::PainA => "PainA",
            Clip::PainB => "PainB",
            Clip::Death => "Death",
            Clip::Cheer => "Cheer",
            Clip::Fly => "Fly",
        }
    }
}

const CLIPS: usize = Clip::ALL.len();

/// The two halves of a body. A model that is not split wears the upper half's clips all over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Half {
    /// The `spine` bone and everything that hangs from it.
    Upper,
    /// All other bones: hips and legs.
    Lower,
}

/// Which bones belong to the upper body, given each bone's name and parent. `None` if there is no `spine` to split at, or if
/// paws hang from it: a beast has a spine but no waist, and its leap would lose the hips to the walking legs.
pub fn upper_body(names: &[&str], parents: &[Option<usize>]) -> Option<Vec<bool>> {
    let under_spine = |bone: usize| {
        // No chain of parents is longer than the list, so a broken one ends too.
        std::iter::successors(Some(bone), |bone| parents.get(*bone).copied().flatten())
            .take(names.len())
            .any(|bone| names.get(bone) == Some(&"spine"))
    };
    let beast = (0..names.len()).any(|bone| names[bone].starts_with("paw") && under_spine(bone));
    (names.contains(&"spine") && !beast).then(|| (0..names.len()).map(under_spine).collect())
}

/// The keys of one bone in a model's `Attack` clip, from which the moment of the blow is read.
#[derive(Debug, Clone, Copy)]
pub struct Track<'a> {
    pub bone: &'a str,
    /// Seconds, rising.
    pub times: &'a [f32],
    /// As many as times. For `flash…`, `ember` and `syringe` the bone's scale (the largest of the three); for `jaw` the
    /// angle it has turned from its first key, in radians (see [`turned`]).
    pub values: &'a [f32],
}

impl Track<'_> {
    fn strike(&self) -> Option<f32> {
        /// Bones that are hidden are scaled to almost nothing.
        const SHOWN: f32 = 0.5;
        /// So far back from the widest, in radians, and the jaws are closing.
        const CLOSING: f32 = 0.05;
        let mut keys = self.times.iter().copied().zip(self.values.iter().copied());
        if self.bone.starts_with("flash") || self.bone == "ember" {
            // A muzzle flash or a flame lights up.
            keys.find(|(_, size)| *size > SHOWN).map(|(time, _)| time)
        } else if self.bone == "syringe" {
            // What is thrown leaves the hand.
            keys.skip_while(|(_, size)| *size <= SHOWN).find(|(_, size)| *size <= SHOWN).map(|(time, _)| time)
        } else if self.bone == "jaw" {
            // The bite begins with the jaws at their widest, just before they first close.
            let mut widest = keys.next()?;
            for (time, angle) in keys {
                if angle > widest.1 {
                    widest = (time, angle);
                } else if angle < widest.1 - CLOSING {
                    return Some(widest.0);
                }
            }
            None
        } else {
            None
        }
    }
}

/// Seconds into an attack clip at which its first blow shows, from the keys of whichever bones it has. Bones of other
/// names are passed over. `None` if nothing tells.
pub fn strike_of<'a>(tracks: impl IntoIterator<Item = Track<'a>>) -> Option<f32> {
    tracks.into_iter().filter_map(|track| track.strike()).min_by(f32::total_cmp)
}

/// The angle in radians between two rotations given as unit quaternions.
pub fn turned(from: [f32; 4], to: [f32; 4]) -> f32 {
    let dot: f32 = from.iter().zip(to).map(|(a, b)| a * b).sum();
    2.0 * dot.abs().min(1.0).acos()
}

/// What a model's clips are like, apart from any engine type.
#[derive(Debug, Clone, Default)]
pub struct Timing {
    lengths: [Option<f32>; CLIPS],
    /// Tiles travelled per walk cycle: the model's `stride` in metres over [`MODEL_TILE`]. 0 for those that hover, whose
    /// walk runs on time instead.
    pub stride: f32,
    /// Whether the halves may do different things. Those without a waist commit the whole body to one pose.
    pub split: bool,
    /// Seconds into the attack clip at which the blow shows, as [`strike_of`] finds it. `None` plays it from the start.
    pub strike: Option<f32>,
}

impl Timing {
    /// A model without any clips yet; see the fields, and [`Timing::set_length`] for the clips.
    pub fn new(stride: f32, split: bool, strike: Option<f32>) -> Self {
        Self { stride, split, strike, ..Self::default() }
    }

    /// Tells of a clip the model has, and its length in seconds.
    pub fn set_length(&mut self, clip: Clip, seconds: f32) {
        self.lengths[clip as usize] = Some(seconds);
    }

    pub fn has(&self, clip: Clip) -> bool {
        self.lengths[clip as usize].is_some()
    }

    pub fn length(&self, clip: Clip) -> f32 {
        self.lengths[clip as usize].filter(|seconds| *seconds > 0.0).unwrap_or(1.0)
    }

    /// Seconds into the attack where it is entered: weapon ready, the blow just to come.
    pub fn entry(&self) -> f32 {
        self.strike.map_or(0.0, |strike| (strike - STRIKE_LEAD).max(0.0))
    }
}

/// What the rules say of one character after a step: the fields of `wolf_core::world::Enemy` of the same names.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Input {
    pub id: u32,
    /// `x` and `z`, in tiles.
    pub position: [f64; 2],
    pub facing: Option<[f64; 2]>,
    pub alive: bool,
    pub health: i32,
    /// Seconds left of the current attack, and tics since it began.
    pub attack_time: f64,
    pub attack_tics: f64,
    pub pain_time: f64,
    pub pain_pose: usize,
    pub death_tics: f64,
}

/// One clip to put on one half of the body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Playing {
    pub clip: Clip,
    /// The weights of one half add up to 1.
    pub weight: f32,
    /// Seconds into the clip.
    pub time: f32,
}

/// Which clips a character is playing, how far into them it is, and how they are mixed.
#[derive(Debug, Clone, Default)]
pub struct Motion {
    timing: Timing,
    yaw: f32,
    last: [f64; 2],
    idle: f32,
    /// Whole and part walk cycles since the start.
    walk: f32,
    since_moved: f32,
    attack: Option<(Clip, f32)>,
    pain: Option<(Clip, f32)>,
    last_attack_time: f64,
    last_attack_tics: f64,
    last_pain: f64,
    last_health: i32,
    started: bool,
    dead: bool,
    settled: bool,
    weights: [[f32; CLIPS]; 2],
    /// A clip that is fading out has no clock any more, and keeps its last time here.
    times: [f32; CLIPS],
}

impl Motion {
    pub fn new(timing: &Timing, input: &Input) -> Self {
        Self {
            timing: timing.clone(),
            yaw: input.facing.map_or(0.0, |[x, z]| yaw_of(x as f32, z as f32)),
            last: input.position,
            // Keeps a room full of guards from breathing in unison.
            idle: input.id as f32 * 0.73,
            since_moved: f32::INFINITY,
            last_health: input.health,
            ..Self::default()
        }
    }

    /// A figure that only ever plays one clip, over and over: a projectile in flight, or a cheer. See [`Motion::play`].
    pub fn looping(timing: &Timing, yaw: f32) -> Self {
        Self { timing: timing.clone(), yaw, ..Self::default() }
    }

    pub fn play(&mut self, clip: Clip, delta: f32) {
        self.idle += delta;
        self.times[clip as usize] = self.idle % self.timing.length(clip);
        self.mix([clip, clip], 1.0);
    }

    /// The turn about the upward axis, from facing +Z as the models do at rest.
    pub fn yaw(&self) -> f32 {
        self.yaw
    }

    /// The body lies still: the pose will not change any more.
    pub fn settled(&self) -> bool {
        self.settled
    }

    /// What to put on one half of the body.
    pub fn playing(&self, half: Half) -> impl Iterator<Item = Playing> + '_ {
        let weights = &self.weights[half as usize];
        let total: f32 = weights.iter().sum();
        Clip::ALL.into_iter().filter(|clip| weights[*clip as usize] > 0.0).map(move |clip| Playing {
            clip,
            weight: weights[clip as usize] / total,
            time: self.times[clip as usize],
        })
    }

    /// Takes in one step of the world. `target` is where the player is whom this one attacks; `None` for one who attacks
    /// the way it faces, as the other player of a duel does. `delta` is the step the world took, 0 while it stands still.
    pub fn update(&mut self, input: &Input, target: Option<[f64; 2]>, delta: f32) {
        // One who was dead and lives again begins afresh, without getting up.
        if input.alive && self.dead {
            *self = Self { yaw: self.yaw, ..Self::new(&self.timing, input) };
        }
        let travel = [(input.position[0] - self.last[0]) as f32, (input.position[1] - self.last[1]) as f32];
        self.last = input.position;
        // Time left grows when an attack begins; so soon after another that it has not, the count since starts over. The
        // other player of a duel is counted on in the very step that shows its shot, so two shots in a row can read alike:
        // then a count which has run no longer than this step, after one which was running already, is a new one.
        let restarted = input.attack_tics < self.last_attack_tics
            || self.last_attack_tics > 0.0 && input.attack_tics <= f64::from(delta) * f64::from(TICS) + 1e-3;
        let attacked = input.attack_time > 0.0 && (input.attack_time > self.last_attack_time || restarted);
        // A second wound can leave as much pain as the first had a step ago, but it does cost health.
        let hurt = input.pain_time > 0.0 && (input.pain_time > self.last_pain || input.health < self.last_health);
        (self.last_attack_time, self.last_attack_tics) = (input.attack_time, input.attack_tics);
        (self.last_pain, self.last_health) = (input.pain_time, input.health);
        if input.alive {
            self.turn(input, target, attacked, delta);
            self.stride(travel, delta);
            self.advance_reactions(input, attacked, hurt, delta);
        } else {
            self.dead = true;
            if self.settled {
                return;
            }
            (self.attack, self.pain) = (None, None);
        }
        self.blend(input, delta);
        self.started = true;
    }

    /// Time passes for the figure but not for the world, as after the player has died: what it was doing runs out, a fall
    /// goes on to the ground, and then it stands or lies.
    pub fn linger(&mut self, input: &Input, delta: f32) {
        let mut input = *input;
        if self.dead {
            if self.settled {
                return;
            }
            input.death_tics = f64::from((self.times[Clip::Death as usize] + delta) * TICS);
        } else {
            self.since_moved += delta;
            self.advance_reactions(&input, false, false, delta);
        }
        self.blend(&input, delta);
    }

    /// Bosses that back away report the way they flee, but still aim at the player.
    fn turn(&mut self, input: &Input, target: Option<[f64; 2]>, attacked: bool, delta: f32) {
        let aiming = self.attack.is_some() || attacked;
        let at_target = target.filter(|_| aiming).map(|target| [target[0] - input.position[0], target[1] - input.position[1]]);
        if let Some([x, z]) = at_target.or(input.facing).filter(|goal| *goal != [0.0, 0.0]) {
            let amount = if self.started { 1.0 - (-TURN * delta).exp() } else { 1.0 };
            self.yaw += wrapped(yaw_of(x as f32, z as f32) - self.yaw) * amount;
        }
    }

    fn stride(&mut self, [x, z]: [f32; 2], delta: f32) {
        let travelled = x.hypot(z);
        if travelled <= (CREEP * delta).max(1e-6) || travelled > JUMP {
            self.since_moved += delta;
            return;
        }
        self.since_moved = 0.0;
        if self.timing.stride > 0.0 {
            let forwards = x * self.yaw.sin() + z * self.yaw.cos() >= BACKWARDS * travelled;
            self.walk += if forwards { travelled } else { -travelled } / self.timing.stride;
        }
    }

    fn advance_reactions(&mut self, input: &Input, attacked: bool, hurt: bool, delta: f32) {
        for state in [&mut self.attack, &mut self.pain] {
            *state = state.map(|(clip, time)| (clip, time + delta)).filter(|(clip, time)| *time < self.timing.length(*clip));
        }
        if hurt {
            let clip = if input.pain_pose == 1 && self.timing.has(Clip::PainB) { Clip::PainB } else { Clip::PainA };
            if self.timing.has(clip) {
                self.pain = Some((clip, 0.0));
            }
        }
        if attacked && self.timing.has(Clip::Attack) {
            // Whichever of the two shows less gives way to the new attack.
            let shown = |clip: Clip| self.weights[0][clip as usize] + self.weights[1][clip as usize];
            let clip = if self.timing.has(Clip::AttackAgain) && shown(Clip::Attack) > shown(Clip::AttackAgain) {
                Clip::AttackAgain
            } else {
                Clip::Attack
            };
            // The blow is already dealt, so it is not hidden behind a flinch.
            let time = self.timing.entry() + input.attack_tics as f32 / TICS;
            self.attack = Some((clip, time.min(self.timing.length(clip))));
            self.pain = None;
        }
    }

    fn blend(&mut self, input: &Input, delta: f32) {
        self.idle += delta;
        if self.timing.stride <= 0.0 {
            self.walk += delta / self.timing.length(Clip::Walk);
        }
        self.times[Clip::Idle as usize] = self.idle % self.timing.length(Clip::Idle);
        self.times[Clip::Walk as usize] = self.walk.rem_euclid(1.0) * self.timing.length(Clip::Walk);
        for (clip, time) in self.attack.into_iter().chain(self.pain) {
            self.times[clip as usize] = time;
        }
        let moving = input.alive && self.since_moved < STILL_AFTER && self.timing.has(Clip::Walk);
        let (upper, fade) = if !input.alive && self.timing.has(Clip::Death) {
            let end = self.timing.length(Clip::Death);
            // Dead when first seen, as in a restored game: show the body, not the fall.
            let time = if self.started { (input.death_tics as f32 / TICS).min(end) } else { end };
            self.times[Clip::Death as usize] = time;
            self.settled = time >= end;
            (Clip::Death, DEATH_FADE)
        } else if let Some((clip, _)) = self.pain {
            (clip, PAIN_FADE)
        } else if let Some((clip, _)) = self.attack {
            (clip, ATTACK_FADE)
        } else {
            (if moving { Clip::Walk } else { Clip::Idle }, BASE_FADE)
        };
        let lower = if moving { Clip::Walk } else { upper };
        let step = if self.started && !self.settled { delta / fade } else { 1.0 };
        self.mix([upper, lower], step);
    }

    fn mix(&mut self, targets: [Clip; 2], step: f32) {
        for (weights, target) in self.weights.iter_mut().zip(targets) {
            for (index, weight) in weights.iter_mut().enumerate() {
                *weight = (*weight + if index == target as usize { step } else { -step }).clamp(0.0, 1.0);
            }
        }
    }
}

/// The yaw that looks along `x`, `z`; the figures face +Z at rest.
pub fn yaw_of(x: f32, z: f32) -> f32 {
    x.atan2(z)
}

/// The same angle between half a turn one way and half a turn the other.
pub fn wrapped(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f32 = 0.02;
    const PLAYER: Option<[f64; 2]> = Some([2.5, 6.5]);

    /// Made-up figures, not those of any model.
    fn timing() -> Timing {
        let mut timing = Timing { stride: 0.5, split: true, strike: Some(0.4), ..Timing::default() };
        let lengths = [
            (Clip::Idle, 2.0),
            (Clip::Walk, 1.0),
            (Clip::Attack, 1.2),
            (Clip::AttackAgain, 1.2),
            (Clip::PainA, 0.2),
            (Clip::PainB, 0.2),
            (Clip::Death, 0.5),
        ];
        for (clip, seconds) in lengths {
            timing.set_length(clip, seconds);
        }
        timing
    }

    fn guard() -> Input {
        Input { id: 1, position: [2.5, 2.5], alive: true, health: 25, ..Input::default() }
    }

    /// As the rules begin one.
    fn attack(input: &mut Input) {
        (input.attack_time, input.attack_tics) = (0.6, 0.0);
    }

    /// As the rules let time pass.
    fn pass(motion: &mut Motion, input: &mut Input, steps: usize) {
        for _ in 0..steps {
            input.attack_time = (input.attack_time - f64::from(STEP)).max(0.0);
            input.attack_tics = if input.attack_time > 0.0 { input.attack_tics + f64::from(STEP * TICS) } else { 0.0 };
            input.pain_time = (input.pain_time - f64::from(STEP)).max(0.0);
            motion.update(input, PLAYER, STEP);
        }
    }

    /// The clip each half of the body shows most.
    fn current(motion: &Motion) -> [Clip; 2] {
        [Half::Upper, Half::Lower].map(|half| motion.playing(half).max_by(|a, b| a.weight.total_cmp(&b.weight)).unwrap().clip)
    }

    fn find(motion: &Motion, half: Half, clip: Clip) -> Playing {
        motion.playing(half).find(|playing| playing.clip == clip).unwrap()
    }

    #[test]
    fn an_attack_is_entered_just_before_its_blow() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        attack(&mut input);
        motion.update(&input, PLAYER, STEP);
        assert!((find(&motion, Half::Upper, Clip::Attack).time - (0.4 - 2.0 / TICS)).abs() < 1e-6);
        pass(&mut motion, &mut input, 2);
        let shown = find(&motion, Half::Upper, Clip::Attack);
        assert!(shown.time >= 0.4 && shown.weight == 1.0, "{shown:?}");
    }

    #[test]
    fn an_attack_without_a_known_blow_starts_at_the_beginning() {
        let mut input = guard();
        let timing = Timing { strike: None, ..timing() };
        let mut motion = Motion::new(&timing, &input);
        attack(&mut input);
        motion.update(&input, PLAYER, STEP);
        assert_eq!(find(&motion, Half::Upper, Clip::Attack).time, 0.0);
    }

    #[test]
    fn legs_keep_walking_while_the_arms_attack() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        assert_eq!(current(&motion), [Clip::Idle, Clip::Idle]);
        attack(&mut input);
        for _ in 0..12 {
            input.position[1] += 0.02;
            pass(&mut motion, &mut input, 1);
        }
        assert_eq!(current(&motion), [Clip::Attack, Clip::Walk]);
        // 0.24 tiles of a 0.5 tile cycle of one second.
        assert!((find(&motion, Half::Lower, Clip::Walk).time - 0.48).abs() < 1e-4);
    }

    #[test]
    fn the_attack_ends_with_its_clip_and_the_figure_stands_again() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        attack(&mut input);
        motion.update(&input, PLAYER, STEP);
        pass(&mut motion, &mut input, 60);
        assert_eq!(current(&motion), [Clip::Idle, Clip::Idle]);
        assert_eq!(motion.playing(Half::Upper).count(), 1);
    }

    #[test]
    fn a_second_attack_blends_out_of_the_first() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        attack(&mut input);
        motion.update(&input, PLAYER, STEP);
        pass(&mut motion, &mut input, 20);
        let before = find(&motion, Half::Upper, Clip::Attack).time;
        attack(&mut input);
        motion.update(&input, PLAYER, STEP);
        assert_eq!(
            motion.playing(Half::Upper).map(|playing| playing.clip).collect::<Vec<_>>(),
            [Clip::Attack, Clip::AttackAgain]
        );
        assert_eq!(find(&motion, Half::Upper, Clip::Attack).time, before);
        assert_eq!(find(&motion, Half::Upper, Clip::AttackAgain).time, timing().entry());
        let weights: f32 = motion.playing(Half::Upper).map(|playing| playing.weight).sum();
        assert!((weights - 1.0).abs() < 1e-6);
    }

    #[test]
    fn an_attack_right_on_the_heels_of_another_is_noticed_by_its_count() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        (input.attack_time, input.attack_tics) = (0.58, 1.4);
        motion.update(&input, PLAYER, STEP);
        pass(&mut motion, &mut input, 5);
        // As much time left as the step before, but counted from anew.
        input.attack_tics = 0.0;
        motion.update(&input, PLAYER, STEP);
        assert_eq!(find(&motion, Half::Upper, Clip::AttackAgain).time, timing().entry());
    }

    #[test]
    fn the_second_wound_shows_the_other_pose() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        (input.pain_time, input.pain_pose, input.health) = (0.14, 1, 20);
        motion.update(&input, PLAYER, STEP);
        pass(&mut motion, &mut input, 1);
        assert_eq!(current(&motion)[0], Clip::PainB);
        // The same pain time as a step ago: only the health tells of the next wound.
        (input.pain_pose, input.health) = (0, 10);
        motion.update(&input, PLAYER, STEP);
        assert_eq!(find(&motion, Half::Upper, Clip::PainA).time, 0.0);
    }

    #[test]
    fn an_attack_is_not_hidden_behind_a_flinch() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        (input.pain_time, input.health) = (0.14, 20);
        motion.update(&input, PLAYER, STEP);
        attack(&mut input);
        pass(&mut motion, &mut input, 2);
        assert_eq!(current(&motion)[0], Clip::Attack);
    }

    #[test]
    fn the_dying_fall_once_and_then_rest() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        (input.alive, input.death_tics) = (false, 7.0);
        motion.update(&input, PLAYER, STEP);
        assert!(!motion.settled() && (find(&motion, Half::Upper, Clip::Death).time - 0.1).abs() < 1e-6);
        input.death_tics = 90.0;
        motion.update(&input, PLAYER, STEP);
        assert!(motion.settled());
        for half in [Half::Upper, Half::Lower] {
            assert_eq!(motion.playing(half).collect::<Vec<_>>(), [Playing { clip: Clip::Death, weight: 1.0, time: 0.5 }]);
        }
    }

    #[test]
    fn a_body_first_seen_is_already_down() {
        // As in a restored game, and as the other player of a duel who is found dead.
        for death_tics in [0.0, 1000.0] {
            let input = Input { alive: false, death_tics, ..guard() };
            let mut motion = Motion::new(&timing(), &input);
            motion.update(&input, PLAYER, STEP);
            assert!(motion.settled());
            assert_eq!(find(&motion, Half::Upper, Clip::Death).time, 0.5);
        }
    }

    #[test]
    fn one_who_lives_again_does_not_get_up() {
        let mut input = Input { alive: false, death_tics: 1000.0, ..guard() };
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, None, STEP);
        (input.alive, input.death_tics, input.position) = (true, 0.0, [9.5, 9.5]);
        motion.update(&input, None, STEP);
        assert!(!motion.settled());
        assert_eq!(motion.playing(Half::Upper).map(|playing| playing.clip).collect::<Vec<_>>(), [Clip::Idle]);
        assert_eq!(current(&motion), [Clip::Idle, Clip::Idle]);
    }

    #[test]
    fn standing_still_and_jumping_are_not_walking() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        input.position = [5.5, 2.5];
        motion.update(&input, PLAYER, STEP);
        input.position[0] += 1e-5;
        motion.update(&input, PLAYER, STEP);
        assert_eq!(current(&motion), [Clip::Idle, Clip::Idle]);
        assert_eq!(motion.walk, 0.0);
    }

    #[test]
    fn attackers_face_the_player_and_the_other_of_a_duel_the_way_it_looks() {
        for (target, goal) in [(PLAYER, 0.0), (None, -PI / 2.0)] {
            let mut input = Input { facing: Some([-1.0, 0.0]), ..guard() };
            let mut motion = Motion::new(&timing(), &input);
            assert_eq!(motion.yaw(), -PI / 2.0);
            // Not attacking yet, so the player does not matter.
            motion.update(&input, target, STEP);
            motion.update(&input, target, STEP);
            assert_eq!(motion.yaw(), -PI / 2.0);
            attack(&mut input);
            for _ in 0..30 {
                motion.update(&input, target, STEP);
            }
            assert!((motion.yaw() - goal).abs() < 0.01);
        }
    }

    #[test]
    fn a_looping_figure_goes_round() {
        let mut timing = Timing::default();
        timing.set_length(Clip::Fly, 0.5);
        let mut motion = Motion::looping(&timing, 1.0);
        motion.play(Clip::Fly, 0.4);
        motion.play(Clip::Fly, 0.4);
        let playing: Vec<_> = motion.playing(Half::Upper).collect();
        assert_eq!(playing.len(), 1);
        assert!((playing[0].time - 0.3).abs() < 1e-6 && playing[0].weight == 1.0);
    }

    #[test]
    fn the_body_splits_at_the_spine() {
        let names = ["root", "hips", "spine", "arm", "leg"];
        let parents = [None, Some(0), Some(1), Some(2), Some(1)];
        assert_eq!(upper_body(&names, &parents), Some(vec![false, false, true, true, false]));
        assert_eq!(upper_body(&["root", "sheet"], &[None, Some(0)]), None);
    }

    #[test]
    fn the_blow_is_read_from_the_keys() {
        let times = [0.0, 0.1, 0.2, 0.3, 0.4, 0.5];
        let track = |bone, values: &'static [f32]| Track { bone, times: &times, values };
        let flash = track("flashL", &[0.01, 0.01, 0.01, 0.8, 1.0, 0.01]);
        let other = track("flashR", &[0.01, 0.01, 0.9, 0.01, 0.01, 0.01]);
        assert_eq!(strike_of([flash]), Some(0.3));
        assert_eq!(strike_of([flash, other]), Some(0.2));
        assert_eq!(strike_of([track("ember", &[0.01, 0.4, 1.1, 1.0, 1.0, 0.01])]), Some(0.2));
        assert_eq!(strike_of([track("syringe", &[0.01, 1.0, 1.0, 1.0, 0.01, 0.01])]), Some(0.4));
        assert_eq!(strike_of([track("jaw", &[0.0, 0.3, 0.7, 0.2, 0.9, 0.0])]), Some(0.2));
        // A small waver on the way open is not the bite.
        assert_eq!(strike_of([track("jaw", &[0.0, 0.5, 0.48, 0.7, 0.2, 0.0])]), Some(0.3));
        assert_eq!(strike_of([track("head", &[1.0; 6])]), None);
        assert_eq!(strike_of([]), None);
    }

    #[test]
    fn a_beast_has_no_waist() {
        let names = ["hips", "spine", "leg", "pawF", "pawB"];
        let parents = [None, Some(0), Some(1), Some(2), Some(0)];
        assert_eq!(upper_body(&names, &parents), None);
        // Paws that do not hang from the spine say nothing about the waist.
        assert!(upper_body(&["hips", "spine", "paw"], &[None, Some(0), Some(0)]).is_some());
    }

    #[test]
    fn the_legs_go_backwards_only_when_backing_away() {
        // Facing +Z: ahead, back, and to either side with a hair backwards.
        for (step, phase) in [([0.0, 0.1], 0.2), ([0.0, -0.1], -0.2), ([0.1, -0.001], 0.2), ([-0.1, -0.001], 0.2)] {
            let mut input = Input { facing: Some([0.0, 1.0]), ..guard() };
            let mut motion = Motion::new(&timing(), &input);
            motion.update(&input, None, STEP);
            input.position = [input.position[0] + step[0], input.position[1] + step[1]];
            motion.update(&input, None, STEP);
            assert!((motion.walk - phase).abs() < 1e-3, "{step:?} {}", motion.walk);
        }
    }

    #[test]
    fn the_legs_stop_a_moment_after_the_last_step() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        for _ in 0..10 {
            input.position[1] += 0.02;
            motion.update(&input, PLAYER, STEP);
        }
        pass(&mut motion, &mut input, 4);
        assert_eq!(current(&motion), [Clip::Walk, Clip::Walk]);
        pass(&mut motion, &mut input, 12);
        assert_eq!(current(&motion), [Clip::Idle, Clip::Idle]);
    }

    #[test]
    fn one_who_hovers_walks_by_the_clock() {
        let input = guard();
        let mut hovering = Timing { stride: 0.0, ..timing() };
        hovering.set_length(Clip::Walk, 0.5);
        let mut motion = Motion::new(&hovering, &input);
        for _ in 0..10 {
            motion.update(&input, PLAYER, STEP);
        }
        assert!((motion.walk - 0.4).abs() < 1e-5);
    }

    #[test]
    fn a_model_with_one_pain_pose_shows_it_for_both() {
        let mut one = Timing::new(0.5, true, None);
        one.set_length(Clip::PainA, 0.2);
        let mut input = guard();
        let mut motion = Motion::new(&one, &input);
        (input.pain_time, input.pain_pose, input.health) = (0.14, 1, 20);
        motion.update(&input, PLAYER, STEP);
        assert_eq!(current(&motion)[0], Clip::PainA);
    }

    #[test]
    fn an_attack_already_under_way_is_joined_where_it_is() {
        for (tics, time) in [(7.0, 0.4 - 2.0 / TICS + 0.1), (700.0, 1.2)] {
            let input = Input { attack_time: 0.1, attack_tics: tics, ..guard() };
            let mut motion = Motion::new(&timing(), &input);
            motion.update(&input, PLAYER, STEP);
            assert!((find(&motion, Half::Upper, Clip::Attack).time - time).abs() < 1e-6);
        }
    }

    #[test]
    fn a_third_attack_takes_the_first_place_again() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        for expected in [Clip::Attack, Clip::AttackAgain, Clip::Attack] {
            attack(&mut input);
            motion.update(&input, PLAYER, STEP);
            assert_eq!(find(&motion, Half::Upper, expected).time, timing().entry());
            pass(&mut motion, &mut input, 20);
            assert_eq!(current(&motion)[0], expected);
        }
    }

    #[test]
    fn two_shots_in_two_steps_are_two_attacks() {
        // As the duel fills in its other player: counted on in the very step that shows the shot, and ever after.
        let step = f64::from(STEP);
        let shot = |seconds: f64| Input { attack_time: 0.6 - seconds, attack_tics: seconds * 70.0, ..guard() };
        for second in [step, step * 0.9, step * 1.1] {
            let mut motion = Motion::new(&timing(), &guard());
            motion.update(&guard(), None, STEP);
            motion.update(&shot(step), None, STEP);
            motion.update(&shot(second), None, second as f32);
            assert_eq!(find(&motion, Half::Upper, Clip::AttackAgain).time, timing().entry() + second as f32);
        }
    }

    #[test]
    fn a_count_that_went_down_is_a_new_attack() {
        // As when some steps were never seen: more than one step has passed since the count began anew.
        let mut motion = Motion::new(&timing(), &guard());
        motion.update(&Input { attack_time: 0.2, attack_tics: 30.0, ..guard() }, PLAYER, STEP);
        motion.update(&Input { attack_time: 0.2, attack_tics: 10.0, ..guard() }, PLAYER, STEP);
        assert_eq!(find(&motion, Half::Upper, Clip::AttackAgain).time, timing().entry() + 10.0 / TICS);
    }

    #[test]
    fn one_attack_is_taken_once_however_the_steps_run() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        attack(&mut input);
        motion.update(&input, PLAYER, STEP);
        // Uneven steps, and the world standing still in between.
        for step in [0.02_f32, 0.0, 0.05, 0.01, 0.0, 0.03] {
            input.attack_time -= f64::from(step);
            input.attack_tics += f64::from(step) * 70.0;
            motion.update(&input, PLAYER, step);
        }
        assert!((find(&motion, Half::Upper, Clip::Attack).time - timing().entry() - 0.11).abs() < 1e-6);
        assert!(motion.playing(Half::Upper).all(|playing| playing.clip != Clip::AttackAgain));
    }

    #[test]
    fn a_wound_shows_over_an_attack_already_begun() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        attack(&mut input);
        motion.update(&input, PLAYER, STEP);
        pass(&mut motion, &mut input, 3);
        (input.pain_time, input.health) = (0.14, 20);
        pass(&mut motion, &mut input, 3);
        assert_eq!(current(&motion)[0], Clip::PainA);
        // And the attack shows again when the flinch is over.
        pass(&mut motion, &mut input, 12);
        assert_eq!(current(&motion)[0], Clip::Attack);
    }

    #[test]
    fn the_weights_of_a_half_always_make_one() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        // One thing after another, none of them given the time to fade in.
        for turn in 0..40 {
            match turn % 5 {
                0 => attack(&mut input),
                2 => (input.pain_time, input.health) = (0.14, input.health - 1),
                _ => input.position[0] += 0.02,
            }
            pass(&mut motion, &mut input, 1);
            for half in [Half::Upper, Half::Lower] {
                let total: f32 = motion.playing(half).map(|playing| playing.weight).sum();
                assert!((total - 1.0).abs() < 1e-6, "{turn} {total}");
            }
        }
    }

    #[test]
    fn after_the_player_has_died_what_was_begun_runs_out() {
        let mut input = guard();
        let mut motion = Motion::new(&timing(), &input);
        motion.update(&input, PLAYER, STEP);
        attack(&mut input);
        motion.update(&input, PLAYER, STEP);
        // The world stands still, and the count with it: it is one attack all the same.
        for _ in 0..60 {
            motion.linger(&input, STEP);
        }
        assert_eq!(current(&motion), [Clip::Idle, Clip::Idle]);
        // One who fell in the same step goes on falling.
        let mut motion = Motion::new(&timing(), &guard());
        motion.update(&guard(), PLAYER, STEP);
        let input = Input { alive: false, death_tics: 1.0, ..guard() };
        motion.update(&input, PLAYER, STEP);
        for _ in 0..40 {
            motion.linger(&input, STEP);
        }
        assert!(motion.settled());
        assert_eq!(find(&motion, Half::Upper, Clip::Death).time, 0.5);
    }

    #[test]
    fn rotations_and_angles() {
        let quarter = [0.0, (PI / 4.0).sin(), 0.0, (PI / 4.0).cos()];
        assert!((turned([0.0, 0.0, 0.0, 1.0], quarter) - PI / 2.0).abs() < 1e-3);
        assert!(turned(quarter, quarter.map(|part| -part)) < 1e-3);
        assert!((wrapped(1.5 * PI) + 0.5 * PI).abs() < 1e-6);
        assert!((wrapped(-1.5 * PI) - 0.5 * PI).abs() < 1e-6);
    }
}
