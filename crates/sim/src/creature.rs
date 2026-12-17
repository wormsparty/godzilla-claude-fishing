//! The creature: where it goes, where it puts its feet, when it cries out.
//!
//! Its limbs are posed by those who draw it. Here, it is a body moving above four feet that never
//! slip. For now it only waits and wanders offshore: attacks come with the acts that need them.

use bevy_ecs::prelude::*;
use bevy_math::{Vec2, Vec3, ops};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

use crate::{
    Bay, SeaState, Shock, SimConfig, SimEvent, SimRng, Story, TICK_RATE, TICK_SECONDS,
    bay::DEEP,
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
const SOLES: [f32; 4] = [19.0, 19.0, 12.0, 12.0];
/// Places it goes to, always behind the breakwater.
const ROUND: [Vec2; 3] = [
    Vec2::new(-95.0, -345.0),
    Vec2::new(95.0, -350.0),
    Vec2::new(DEEP.x, DEEP.z),
];
/// What it looks at when it stops: the bay.
const SIGHT: Vec2 = Vec2::new(-30.0, 60.0);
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
/// Longest step ahead of that place.
const STRIDE: f32 = 25.0;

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
    /// Shortest and longest waits, in seconds.
    pub rest: (f32, f32),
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
    goal: u8,
    next_step: u64,
}

fn turned(v: Vec2, yaw: f32) -> Vec2 {
    let (sin, cos) = ops::sin_cos(yaw);
    Vec2::new(v.x * cos + v.y * sin, -v.x * sin + v.y * cos)
}

/// Ticks from one beat to another, rounded once only: no drift, however long the music plays.
fn beat_tick(drop: u64, beats: f64) -> u64 {
    drop + (beats * 60.0 / f64::from(BPM) * f64::from(TICK_RATE)).round() as u64
}

/// First beat of the first bar that begins at `tick` or later.
fn next_bar(drop: u64, tick: u64) -> u64 {
    let bar = 4.0 * 60.0 / f64::from(BPM) * f64::from(TICK_RATE);
    let count = (tick.saturating_sub(drop) as f64 / bar).ceil();
    beat_tick(drop, count * 4.0)
}

fn bearing(d: Vec2) -> f32 {
    ops::atan2(-d.x, -d.y)
}

impl Creature {
    pub(crate) fn new(bay: &Bay, tick: u64) -> Self {
        let position = Vec2::new(DEEP.x, DEEP.z);
        let yaw = bearing(SIGHT - position);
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
        if self.mood != Mood::Rising {
            return 0.0;
        }
        let length = (self.until_tick - self.since_tick).max(1) as f64;
        let t = ((tick - self.since_tick as f64) / length).clamp(0.0, 1.0) as f32;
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

    fn think(
        &mut self,
        config: &CreatureConfig,
        random: &mut SimRng,
        drop: Option<u64>,
        tick: u64,
    ) -> Option<SimEvent> {
        let goal = ROUND[usize::from(self.goal) % ROUND.len()];
        match self.mood {
            Mood::Waiting | Mood::Rising if tick >= self.until_tick && self.is_settled(tick) => {
                self.enter(Mood::Crying, tick, config.cry_seconds);
                return Some(SimEvent::CriedOut(Vec3::new(
                    self.position.x,
                    90.0,
                    self.position.y,
                )));
            }
            Mood::Crying if tick >= self.until_tick => match drop {
                Some(drop) => {
                    self.enter(Mood::Lancing, tick, 0.0);
                    self.volley_tick = next_bar(drop, tick + ticks(LOAD));
                    let bars = (4 * BARS) as f64;
                    self.until_tick = beat_tick(self.volley_tick, bars);
                }
                None => self.enter(Mood::Walking, tick, 0.0),
            },
            Mood::Lancing if tick >= self.until_tick => self.enter(Mood::Walking, tick, 0.0),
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
            Mood::Walking if self.position.distance(goal) < 4.0 => {
                self.goal = (self.goal + 1) % ROUND.len() as u8;
                let (short, long) = config.rest;
                self.enter(Mood::Waiting, tick, random.range(short, long));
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
        let goal = ROUND[usize::from(self.goal) % ROUND.len()];
        let (heading, speed) = match self.mood {
            Mood::Walking => {
                let d = goal - self.position;
                let heading = bearing(d);
                // Turns first: such a mass does not walk sideways.
                let ahead = ops::cos(wrap_angle(heading - self.yaw)).max(0.0);
                (heading, config.speed * ahead * ahead)
            }
            Mood::Waiting => (bearing(SIGHT - self.position), 0.0),
            Mood::Crying | Mood::Rising | Mood::Lancing => (self.yaw, 0.0),
        };
        // The body waits for a foot left too far behind.
        let stretch = (0..4)
            .map(|i| Vec2::new(self.feet[i].to.x, self.feet[i].to.z).distance(self.place(i)))
            .fold(0.0, f32::max);
        let ease = ((REACH - stretch) / 8.0).clamp(0.0, 1.0);
        let speed = speed * ease;
        let most = config.turn_speed * ease.max(0.1) * TICK_SECONDS;
        let turn = wrap_angle(heading - self.yaw).clamp(-most, most);
        self.spin = turn / TICK_SECONDS;
        self.yaw = wrap_angle(self.yaw + turn);
        let wanted = turned(Vec2::NEG_Y, self.yaw) * speed;
        self.velocity += (wanted - self.velocity) * (0.5 * TICK_SECONDS);
        self.position += self.velocity * TICK_SECONDS;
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
    creature.advance(rules);
    creature.step(rules, &bay, tick);

    if creature.mood == Mood::Rising {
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

    for (index, foot) in creature.feet.iter().enumerate() {
        if foot.end_tick == tick && foot.lift > 0.0 {
            events.0.push(SimEvent::FootFell {
                foot: index as u8,
                at: foot.to,
            });
            // Only hands raise waves: the sea remembers few of them.
            if index < 2 {
                sea.strike(Shock {
                    origin: Vec2::new(foot.to.x, foot.to.z),
                    start_tick: tick,
                    amplitude: rules.wave,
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
