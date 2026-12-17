//! The creature: where it goes, where it puts its feet, when it cries out.
//!
//! Its limbs are posed by those who draw it. Here, it is a body moving above four feet that never
//! slip. It comes into the bay and stops before the town; `havoc.rs` chooses its attacks.

use bevy_ecs::prelude::*;
use bevy_math::{Vec2, Vec3, ops};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

use crate::{
    Bay, HavocConfig, SeaState, Shock, SimConfig, SimEvent, SimRng, Story, TICK_RATE, TICK_SECONDS,
    bay::{DEEP, SolidKind},
    boat::Boat,
    player::wrap_angle,
    story::ticks,
    world::{Events, Tick},
};

/// Soles under the body at rest: right, then backwards. Left hand, right hand, left foot, right foot.
pub const STANCE: [Vec2; 4] = [
    Vec2::new(-55.0, -14.0),
    Vec2::new(55.0, -14.0),
    Vec2::new(-22.0, 48.0),
    Vec2::new(22.0, 48.0),
];
/// Room taken by each of them, in metres.
pub(crate) const SOLES: [f32; 4] = [19.0, 19.0, 12.0, 12.0];
/// Where it goes: around the lighthouse, through the mouth of the bay, to the town. It crushes
/// neither the breakwater nor the pier on its way.
const WAY: [Vec2; 4] = [
    Vec2::new(-52.0, -335.0),
    Vec2::new(-72.0, -215.0),
    Vec2::new(-42.0, -95.0),
    Vec2::new(-18.0, -12.0),
];
/// What it looks at when it stops: the bay, then the town.
const SIGHT: Vec2 = Vec2::new(-30.0, 60.0);
const PREY: Vec2 = Vec2::new(14.0, 200.0);
/// A foot this far from its place at rest takes a step.
const SETTLED: f32 = 7.0;
/// How far a foot can be from its place at rest, in metres.
const REACH: f32 = 30.0;
/// How deep it crouches before it rises, in metres: nothing of it is seen.
const CROUCH: f32 = 152.0;
/// Room taken by the body while it comes out, in metres.
const BODY: f32 = 62.0;
/// Beats per minute of the music of danger. Lances keep its time.
pub const BPM: f32 = 108.0;
/// Beats of a bar at which lances leave, one per horn.
const PATTERN: [(f32, u8); 6] = [(0.0, 2), (0.75, 5), (1.5, 0), (2.5, 3), (3.0, 1), (3.5, 4)];
const BARS: u64 = 4;
/// Shortest time to load the crown, in seconds.
const LOAD: f32 = 1.6;
/// Seconds a lance is seen.
const LANCE_SECONDS: f32 = 1.5;
/// Seconds it leans on a hand after a blow.
const LEAN: f32 = 1.4;
/// Longest step ahead of that place.
const STRIDE: f32 = 25.0;
/// Closer than this to where cables pull it, it is dragged; further, it still walks. In metres.
const HAUL: f32 = 75.0;
/// How fast it is dragged, in m/s, and how it slows down at the end, in 1/s.
const DRAGGED: f32 = 3.2;
const DRAG_EASE: f32 = 0.35;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreatureConfig {
    /// m/s
    pub speed: f32,
    /// rad/s
    pub turn_speed: f32,
    /// How long a foot is in the air, and how long between two steps, in seconds.
    pub step_seconds: f32,
    pub step_every: f32,
    /// How high hands and feet rise, in metres.
    pub lift: (f32, f32),
    /// Height of the wave raised by a hand, in metres, and its speed in m/s.
    pub wave: f32,
    pub wave_speed: f32,
    pub cry_seconds: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mood {
    /// Comes out of the sea, once.
    Rising,
    Waiting,
    Walking,
    Crying,
    /// Loads its crown, then throws lances across the sky.
    Lancing,
    /// Stops, raises a hand, and brings it down.
    Striking,
    /// Goes back under the sea, once and for all.
    Sinking,
}

/// Lance that comes down and burns a line.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rake {
    /// 0 to 5.
    pub horn: u8,
    pub from: Vec2,
    pub to: Vec2,
    /// The line is seen from this tick, and burns between the two others.
    pub mark_tick: u64,
    pub start_tick: u64,
    pub end_tick: u64,
}

impl Rake {
    /// What burns now, if anything does.
    pub fn at(&self, tick: f64) -> Option<Vec2> {
        let length = (self.end_tick - self.start_tick).max(1) as f64;
        let t = (tick - self.start_tick as f64) / length;
        (0.0..=1.0)
            .contains(&t)
            .then(|| self.from.lerp(self.to, t as f32))
    }
}

/// Beam of light thrown by a horn.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lance {
    /// 0 to 5.
    pub horn: u8,
    pub start_tick: u64,
    /// Unit vector.
    pub towards: Vec3,
}

/// One sole, on the ground or on its way between two places.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Foot {
    pub from: Vec3,
    pub to: Vec3,
    pub start_tick: u64,
    pub end_tick: u64,
    /// Height of the step, in metres.
    pub lift: f32,
}

impl Foot {
    /// `tick` is fractional between two steps of the simulation.
    pub fn at(&self, tick: f64) -> Vec3 {
        let length = (self.end_tick - self.start_tick).max(1) as f64;
        let t = ((tick - self.start_tick as f64) / length).clamp(0.0, 1.0) as f32;
        let along = t * t * (3.0 - 2.0 * t);
        // Rises slowly, falls fast.
        let height = ops::sin(PI * ops::powf(t, 1.5)).max(0.0);
        self.from.lerp(self.to, along) + Vec3::Y * (height * self.lift)
    }

    pub fn is_down(&self, tick: u64) -> bool {
        tick >= self.end_tick
    }
}

/// State of the creature, as seen from outside. It is absent until it rises, in the third act.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Creature {
    /// Middle of the body, seen from above.
    pub position: Vec2,
    pub yaw: f32,
    pub velocity: Vec2,
    /// rad/s
    pub spin: f32,
    pub mood: Mood,
    pub since_tick: u64,
    pub until_tick: u64,
    pub feet: [Foot; 4],
    /// Tick of the first lance of the volley, while [`Mood::Lancing`].
    pub volley_tick: u64,
    /// Those still seen, oldest first.
    pub lances: Vec<Lance>,
    /// Lines being burned, or about to be.
    pub rakes: Vec<Rake>,
    /// Hand of the blow, while [`Mood::Striking`], once it is raised.
    pub striker: Option<u8>,
    /// Where the blow will fall.
    aim: Vec2,
    /// Where cables hold it, and what it looks at.
    pub leash: Option<Vec2>,
    pub(crate) sight: Option<Vec2>,
    /// How much it fights against them, 0 to 1.
    pub struggle: f32,
    goal: u8,
    next_step: u64,
}

fn turned(v: Vec2, yaw: f32) -> Vec2 {
    let (sin, cos) = ops::sin_cos(yaw);
    Vec2::new(v.x * cos + v.y * sin, -v.x * sin + v.y * cos)
}

/// Ticks from one beat to another, rounded once only: no drift, however long the music plays.
pub(crate) fn beat_tick(drop: u64, beats: f64) -> u64 {
    drop + (beats * 60.0 / f64::from(BPM) * f64::from(TICK_RATE)).round() as u64
}

/// First half beat at `tick` or later.
pub(crate) fn beat_after(drop: u64, tick: u64) -> u64 {
    let half = 0.5 * 60.0 / f64::from(BPM) * f64::from(TICK_RATE);
    let count = (tick.saturating_sub(drop) as f64 / half).ceil();
    beat_tick(drop, count * 0.5)
}

/// First beat of the first bar that begins at `tick` or later.
pub(crate) fn next_bar(drop: u64, tick: u64) -> u64 {
    let bar = 4.0 * 60.0 / f64::from(BPM) * f64::from(TICK_RATE);
    let count = (tick.saturating_sub(drop) as f64 / bar).ceil();
    beat_tick(drop, count * 4.0)
}

fn bearing(d: Vec2) -> f32 {
    ops::atan2(-d.x, -d.y)
}

impl Creature {
    pub(crate) fn new(bay: &Bay, tick: u64) -> Self {
        Self::standing(bay, tick, Vec2::new(DEEP.x, DEEP.z), SIGHT)
    }

    /// At the end of its way, before the town.
    pub(crate) fn arrived(bay: &Bay, tick: u64) -> Self {
        let mut creature = Self::standing(bay, tick, WAY[WAY.len() - 1], PREY);
        creature.goal = WAY.len() as u8;
        creature.until_tick = u64::MAX;
        // The sky was torn long ago.
        creature.volley_tick = tick.max(1);
        creature
    }

    /// Put somewhere else, whole.
    pub(crate) fn settle(&mut self, bay: &Bay, tick: u64, position: Vec2, sight: Vec2) {
        let there = Self::standing(bay, tick, position, sight);
        self.position = there.position;
        self.yaw = there.yaw;
        self.feet = there.feet;
    }

    /// What cables pull it to, once it is in the bay.
    fn hauled(&self) -> Option<Vec2> {
        self.leash
            .filter(|_| usize::from(self.goal) + 1 >= WAY.len())
    }

    fn standing(bay: &Bay, tick: u64, position: Vec2, sight: Vec2) -> Self {
        let yaw = bearing(sight - position);
        let feet = STANCE.map(|stance| {
            let flat = position + turned(stance, yaw);
            let at = Vec3::new(flat.x, bay.terrain(flat), flat.y);
            Foot {
                from: at,
                to: at,
                start_tick: tick,
                end_tick: tick,
                lift: 0.0,
            }
        });
        Self {
            position,
            yaw,
            velocity: Vec2::ZERO,
            mood: Mood::Waiting,
            since_tick: tick,
            until_tick: tick + ticks(5.0),
            feet,
            volley_tick: 0,
            lances: Vec::new(),
            rakes: Vec::new(),
            striker: None,
            aim: Vec2::ZERO,
            leash: None,
            sight: None,
            struggle: 0.0,
            goal: 0,
            spin: 0.0,
            next_step: tick,
        }
    }

    /// Still under the sea, about to come out.
    pub(crate) fn rising(bay: &Bay, tick: u64, length: u64) -> Self {
        let mut creature = Self::new(bay, tick);
        creature.mood = Mood::Rising;
        creature.until_tick = tick + length;
        creature
    }

    /// How far it is under its place, in metres: 0 once it stands.
    pub fn sunk(&self, tick: f64) -> f32 {
        if !matches!(self.mood, Mood::Rising | Mood::Sinking) {
            return 0.0;
        }
        let length = (self.until_tick - self.since_tick).max(1) as f64;
        let t = ((tick - self.since_tick as f64) / length).clamp(0.0, 1.0) as f32;
        if self.mood == Mood::Sinking {
            // Stands for a moment, gives way, then nothing holds it any more.
            let down = ((t - 0.10) / 0.90).max(0.0);
            return CROUCH * (0.35 * down * down + 0.65 * down * down * (3.0 - 2.0 * down));
        }
        // The horns first, slowly; then the mass, that never seems to end.
        let up = 0.30 * t + 0.70 * t * t * (3.0 - 2.0 * t);
        CROUCH * (1.0 - up)
    }

    fn enter(&mut self, mood: Mood, tick: u64, seconds: f32) {
        self.mood = mood;
        self.since_tick = tick;
        self.until_tick = tick + ticks(seconds);
    }

    /// Where a sole belongs under the body.
    fn place(&self, foot: usize) -> Vec2 {
        self.position + turned(STANCE[foot], self.yaw)
    }

    /// Goes on with its way, or stays at its end.
    fn resume(&mut self, tick: u64) {
        if usize::from(self.goal) < WAY.len() {
            self.enter(Mood::Walking, tick, 0.0);
        } else {
            self.enter(Mood::Waiting, tick, 0.0);
            self.until_tick = u64::MAX;
        }
    }

    pub(crate) fn cry(&mut self, config: &CreatureConfig, tick: u64) -> SimEvent {
        self.enter(Mood::Crying, tick, config.cry_seconds);
        SimEvent::CriedOut(Vec3::new(self.position.x, 90.0, self.position.y))
    }

    /// Prepares a blow in this direction: it stops first.
    pub(crate) fn strike(&mut self, bay: &Bay, rules: &HavocConfig, at: Vec2, tick: u64) {
        self.enter(Mood::Striking, tick, rules.strike_seconds + 6.0);
        self.striker = None;
        let hand = usize::from(self.hand_towards(at) == 1);
        let place = self.place(hand);
        let mut aim = place + (at - place).clamp_length_max(STRIDE);
        // What will still be needed is spared.
        for solid in &bay.solids {
            if matches!(
                solid.kind,
                SolidKind::Pier | SolidKind::Breakwater | SolidKind::LighthouseBase
            ) && let Some(push) = solid.push_out(aim, SOLES[0] + 4.0)
            {
                aim += push;
            }
        }
        self.aim = place + (aim - place).clamp_length_max(STRIDE);
    }

    fn hand_towards(&self, at: Vec2) -> usize {
        usize::from(self.place(1).distance(at) < self.place(0).distance(at))
    }

    /// Where a blow falls at this very tick.
    pub(crate) fn struck_at(&self, tick: u64) -> Option<Vec3> {
        let foot = self.feet[usize::from(self.striker?)];
        (self.mood == Mood::Striking && foot.end_tick == tick).then_some(foot.to)
    }

    fn think(
        &mut self,
        config: &CreatureConfig,
        random: &mut SimRng,
        drop: Option<u64>,
        tick: u64,
    ) -> Option<SimEvent> {
        let goal = WAY[usize::from(self.goal).min(WAY.len() - 1)];
        match self.mood {
            Mood::Waiting | Mood::Rising if tick >= self.until_tick && self.is_settled(tick) => {
                return Some(self.cry(config, tick));
            }
            Mood::Crying if tick >= self.until_tick => match drop {
                // Across the whole sky, once.
                Some(drop) if self.volley_tick == 0 => {
                    self.enter(Mood::Lancing, tick, 0.0);
                    self.volley_tick = next_bar(drop, tick + ticks(LOAD));
                    let bars = (4 * BARS) as f64;
                    self.until_tick = beat_tick(self.volley_tick, bars);
                }
                _ => self.resume(tick),
            },
            Mood::Lancing | Mood::Striking if tick >= self.until_tick => {
                self.striker = None;
                self.resume(tick);
            }
            Mood::Lancing if tick >= self.volley_tick => {
                let horn = (0..BARS).find_map(|bar| {
                    PATTERN.iter().find_map(|(beat, horn)| {
                        let beats = (4 * bar) as f64 + f64::from(*beat);
                        (beat_tick(self.volley_tick, beats) == tick).then_some(*horn)
                    })
                })?;
                // Over the bay and the town, wider on the side of the horn.
                let side = (f32::from(horn) - 2.5) / 2.5;
                let towards = Vec3::new(
                    side * 0.75 + random.range(-0.16, 0.16),
                    random.range(0.16, 0.42),
                    -1.0,
                );
                let flat = turned(Vec2::new(towards.x, towards.z), self.yaw);
                let towards = Vec3::new(flat.x, towards.y, flat.y).normalize();
                self.lances.push(Lance {
                    horn,
                    start_tick: tick,
                    towards,
                });
                return Some(SimEvent::Lanced { horn, towards });
            }
            Mood::Walking if self.hauled().is_none() && self.position.distance(goal) < 6.0 => {
                self.goal += 1;
                if usize::from(self.goal) >= WAY.len() {
                    self.resume(tick);
                }
            }
            _ => {}
        }
        None
    }

    fn is_settled(&self, tick: u64) -> bool {
        (0..4).all(|i| {
            let to = self.feet[i].to;
            self.feet[i].is_down(tick) && Vec2::new(to.x, to.z).distance(self.place(i)) < SETTLED
        })
    }

    fn advance(&mut self, config: &CreatureConfig) {
        let end = usize::from(self.goal) >= WAY.len();
        let goal = WAY[usize::from(self.goal).min(WAY.len() - 1)];
        let free = matches!(self.mood, Mood::Walking | Mood::Waiting);
        let leash = self.hauled().filter(|_| free);
        let hauled = leash.filter(|leash| leash.distance(self.position) < HAUL);
        let goal = leash.unwrap_or(goal);
        let (heading, speed) = match self.mood {
            _ if hauled.is_some() => (
                self.sight
                    .map_or(self.yaw, |at| bearing(at - self.position)),
                0.0,
            ),
            Mood::Walking | Mood::Waiting if leash.is_some() || self.mood == Mood::Walking => {
                let d = goal - self.position;
                let heading = bearing(d);
                // Turns first: such a mass does not walk sideways.
                let ahead = ops::cos(wrap_angle(heading - self.yaw)).max(0.0);
                (heading, config.speed * ahead * ahead)
            }
            Mood::Waiting => {
                let sight = self.sight.unwrap_or(if end { PREY } else { SIGHT });
                (bearing(sight - self.position), 0.0)
            }
            _ => (self.yaw, 0.0),
        };
        // The body waits for a foot left too far behind.
        let stretch = (0..4)
            .map(|i| Vec2::new(self.feet[i].to.x, self.feet[i].to.z).distance(self.place(i)))
            .fold(0.0, f32::max);
        let ease = ((REACH - stretch) / 8.0).clamp(0.0, 1.0);
        let speed = speed * ease;
        let haste = if self.sight.is_some() { 1.5 } else { 1.0 };
        let most = config.turn_speed * haste * ease.max(0.1) * TICK_SECONDS;
        let turn = wrap_angle(heading - self.yaw).clamp(-most, most);
        self.spin = turn / TICK_SECONDS;
        self.yaw = wrap_angle(self.yaw + turn);
        let mut wanted = turned(Vec2::NEG_Y, self.yaw) * speed;
        if let Some(leash) = hauled {
            // Backwards or sideways: it does not choose.
            let d = leash - self.position;
            wanted = d.clamp_length_max(DRAGGED / DRAG_EASE) * DRAG_EASE * ease;
        }
        self.velocity += (wanted - self.velocity) * (0.5 * TICK_SECONDS);
        self.position += self.velocity * TICK_SECONDS;
    }

    /// Raises the hand as soon as the whole weight is on the ground.
    fn raise(&mut self, rules: &HavocConfig, bay: &Bay, tick: u64) {
        if self.striker.is_some() || !self.feet.iter().all(|foot| foot.is_down(tick)) {
            return;
        }
        let hand = self.hand_towards(self.aim);
        let place = self.place(hand);
        let to = place + (self.aim - place).clamp_length_max(STRIDE);
        let end_tick = tick + ticks(rules.strike_seconds);
        self.feet[hand] = Foot {
            from: self.feet[hand].to,
            to: Vec3::new(to.x, bay.terrain(to), to.y),
            start_tick: tick,
            end_tick,
            lift: rules.strike_lift,
        };
        self.striker = Some(hand as u8);
        self.until_tick = end_tick + ticks(LEAN);
        self.next_step = self.until_tick;
    }

    fn step(&mut self, config: &CreatureConfig, bay: &Bay, tick: u64) {
        if tick < self.next_step {
            return;
        }
        // Lands ahead of its place, so as to be behind it when it leaves.
        let cycle = 4.0 * config.step_every;
        let lead = config.step_seconds + (cycle - config.step_seconds) * 0.5;
        let position = self.position + self.velocity * lead;
        let yaw = self.yaw + self.spin * lead;
        // The foot with the longest way to go.
        let next = (0..4)
            .filter(|i| self.feet[*i].is_down(tick))
            .map(|i| {
                let place = self.place(i);
                let ahead = position + turned(STANCE[i], yaw) - place;
                let target = place + ahead.clamp_length_max(STRIDE);
                let from = self.feet[i].to;
                (i, target, target.distance(Vec2::new(from.x, from.z)))
            })
            .max_by(|a, b| a.2.total_cmp(&b.2));
        let Some((index, target, distance)) = next else {
            return;
        };
        if distance < SETTLED {
            return;
        }
        self.feet[index] = Foot {
            from: self.feet[index].to,
            to: Vec3::new(target.x, bay.terrain(target), target.y),
            start_tick: tick,
            end_tick: tick + ticks(config.step_seconds),
            lift: if index < 2 {
                config.lift.0
            } else {
                config.lift.1
            },
        };
        self.next_step = tick + ticks(config.step_every);
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn live(
    tick: Res<Tick>,
    config: Res<SimConfig>,
    story: Res<Story>,
    bay: Res<Bay>,
    creature: Option<ResMut<Creature>>,
    mut random: ResMut<SimRng>,
    mut sea: ResMut<SeaState>,
    mut events: ResMut<Events>,
    mut boats: Query<&mut Boat>,
) {
    let Some(mut creature) = creature else { return };
    let rules = &config.creature;
    let tick = tick.0;
    let event = creature.think(rules, &mut random, story.drop_tick, tick);
    events.0.extend(event);
    creature
        .lances
        .retain(|lance| tick < lance.start_tick + ticks(LANCE_SECONDS));
    // Lines stay a little, for those who draw them.
    creature
        .rakes
        .retain(|rake| tick < rake.end_tick + ticks(0.5));
    creature.advance(rules);
    if creature.mood == Mood::Striking {
        creature.raise(&config.havoc, &bay, tick);
    } else if creature.mood != Mood::Sinking {
        creature.step(rules, &bay, tick);
    }

    if matches!(creature.mood, Mood::Rising | Mood::Sinking) {
        // The sea it pushes aside carries boats away.
        for mut boat in &mut boats {
            let d = boat.flat() - creature.position;
            let gap = BODY + 8.0 - d.length();
            if gap > 0.0 {
                let push = d.normalize_or(Vec2::Y) * (gap * 0.05).min(0.4);
                boat.position += Vec3::new(push.x, 0.0, push.y);
            }
        }
        return;
    }

    let blow = creature.struck_at(tick);
    for (index, foot) in creature.feet.iter().enumerate() {
        if foot.end_tick == tick && foot.lift > 0.0 {
            let blow = blow == Some(foot.to);
            events.0.push(if blow {
                SimEvent::Struck(foot.to)
            } else {
                SimEvent::FootFell {
                    foot: index as u8,
                    at: foot.to,
                }
            });
            // Only hands raise waves: the sea remembers few of them.
            if index < 2 {
                sea.strike(Shock {
                    origin: Vec2::new(foot.to.x, foot.to.z),
                    start_tick: tick,
                    amplitude: if blow {
                        config.havoc.strike_wave
                    } else {
                        rules.wave
                    },
                    speed: rules.wave_speed,
                });
            }
        }
        // Boats do not go through limbs.
        let at = foot.at(tick as f64);
        if at.y > 6.0 {
            continue;
        }
        for mut boat in &mut boats {
            let d = boat.flat() - Vec2::new(at.x, at.z);
            let gap = SOLES[index] + 2.0 - d.length();
            if gap > 0.0 {
                let out = d.normalize_or(Vec2::X);
                let push = out * gap.min(0.6);
                boat.position += Vec3::new(push.x, 0.0, push.y);
                let inwards = Vec2::new(boat.velocity.x, boat.velocity.z)
                    .dot(out)
                    .min(0.0);
                boat.velocity -= Vec3::new(out.x, 0.0, out.y) * inwards;
            }
        }
    }
}
