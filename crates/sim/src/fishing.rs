//! Fishing: cast, wait, strike, fight. One rod per player, shared shoals.

use bevy_ecs::prelude::*;
use bevy_math::{Vec2, Vec3, ops};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

use crate::{
    Aboard, Act, ActState, Bay, Buttons, FishingConfig, PlayerId, SeaState, SimConfig, SimEvent,
    SimRng, SpeciesConfig, TICK_RATE, TICK_SECONDS,
    bay::DEEP,
    boat::Boat,
    player::{Body, Commands, Player, wrap_angle},
    sea::SeaFrame,
    story,
    world::{Events, Tick},
};

/// Falls faster than real: casts stay short.
const GRAVITY: f32 = 14.0;
/// Closer than this, the line is in.
const LANDING: f32 = 3.0;
/// Same, when a pier or a shore is in between.
const LANDING_BLOCKED: f32 = 7.5;
/// Longest time a tired fish stays behind an obstacle, in seconds.
const STUCK: f32 = 3.0;
/// A press shorter than this strikes without reeling in.
const TAP: f32 = 0.25;
/// m/s, with nothing on the hook.
const RETRIEVE_SPEED: f32 = 5.0;
/// Distance at which a shoal no longer notices the bait.
const SHOAL_REACH: f32 = 12.0;
/// How fast what holds the line goes away, in m/s.
const SNAG_SPEED: f32 = 1.6;
/// The fish only pulls in earnest after this time, in seconds: enough to understand.
const SETTLING: f32 = 3.0;

/// The fish of the bay. The last two come from further down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Species {
    Mackerel,
    Bass,
    Bream,
    Dab,
    Pollack,
    Conger,
    Scabbard,
    Gurnard,
}

impl Species {
    pub const ALL: [Species; 8] = [
        Species::Mackerel,
        Species::Bass,
        Species::Bream,
        Species::Dab,
        Species::Pollack,
        Species::Conger,
        Species::Scabbard,
        Species::Gurnard,
    ];

    /// Bears the marks of what lies below.
    pub fn is_burned(self) -> bool {
        matches!(self, Species::Scabbard | Species::Gurnard)
    }
}

/// A line of the notebook.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Catch {
    pub player: PlayerId,
    pub species: Species,
    /// In centimetres.
    pub length: f32,
    pub tick: u64,
}

/// Everything caught so far, by everyone.
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct Notebook(pub Vec<Catch>);

/// What a float on the water is going through.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Lure {
    /// Nothing yet. `left`: seconds of patience still needed.
    Quiet { left: f32, age: f32 },
    /// A fish tastes the bait: `touches` left before the real bite.
    Nibble {
        touches: u8,
        timer: f32,
        touching: bool,
    },
    /// The float is under: strike now.
    Bite { left: f32 },
}

/// A fish on the hook.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fight {
    pub species: Species,
    /// In centimetres.
    pub length: f32,
    pub at: Vec2,
    /// Where it flees, seen by the player: 1 left, -1 right.
    pub side: f32,
    pub running: bool,
    /// Seconds before it changes its mind.
    timer: f32,
    /// 1 to 0.
    pub stamina: f32,
    /// The line breaks above 1 and lets go near 0.
    pub tension: f32,
    /// Where the player leans the rod: 1 left, -1 right.
    pub lean: f32,
    /// Seconds spent too tight or too loose.
    pub strain: f32,
    pub slack: f32,
    /// Seconds since the strike.
    pub age: f32,
    /// Share of its strength: the first fish of a game are easy.
    ease: f32,
    /// Seconds spent behind an obstacle.
    stuck: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Rod {
    #[default]
    Idle,
    /// 0 to 1.
    Charging {
        power: f32,
    },
    Flying {
        at: Vec3,
        velocity: Vec3,
    },
    Waiting {
        at: Vec2,
        lure: Lure,
        /// Above 1, fish leave.
        wariness: f32,
        reeling: bool,
    },
    Fighting(Fight),
    /// Something holds the line. It cannot be brought in.
    Snagged {
        at: Vec2,
        /// As in [`Fight::tension`].
        tension: f32,
    },
    /// The catch is in hand, for everyone to see.
    Showing {
        species: Species,
        length: f32,
        left: f32,
    },
}

impl Rod {
    pub fn is_idle(&self) -> bool {
        matches!(self, Rod::Idle)
    }

    /// Where the line meets the water. `None` without a line on the water.
    pub fn float(&self) -> Option<Vec2> {
        match self {
            Rod::Waiting { at, .. } | Rod::Fighting(Fight { at, .. }) | Rod::Snagged { at, .. } => {
                Some(*at)
            }
            _ => None,
        }
    }

    /// Between two ticks.
    pub fn lerp(self, next: Rod, t: f32) -> Rod {
        match (self, next) {
            (Rod::Charging { power: a }, Rod::Charging { power: b }) => Rod::Charging {
                power: a + (b - a) * t,
            },
            (Rod::Flying { at: a, .. }, Rod::Flying { at: b, velocity }) => Rod::Flying {
                at: a.lerp(b, t),
                velocity,
            },
            (
                Rod::Waiting { at: a, .. },
                Rod::Waiting {
                    at: b,
                    lure,
                    wariness,
                    reeling,
                },
            ) => Rod::Waiting {
                at: a.lerp(b, t),
                lure,
                wariness,
                reeling,
            },
            (Rod::Fighting(a), Rod::Fighting(b)) => Rod::Fighting(Fight {
                at: a.at.lerp(b.at, t),
                tension: a.tension + (b.tension - a.tension) * t,
                lean: a.lean + (b.lean - a.lean) * t,
                ..b
            }),
            (Rod::Snagged { at: a, tension: s }, Rod::Snagged { at: b, tension: t2 }) => {
                Rod::Snagged {
                    at: a.lerp(b, t),
                    tension: s + (t2 - s) * t,
                }
            }
            (_, next) => next,
        }
    }
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct Angler {
    pub rod: Rod,
    pub held: Buttons,
    /// Seconds since the main button went down.
    pressed_for: f32,
    /// Seconds since the last pull on the bait.
    since_tug: f32,
    /// Tranquillity, 0 to 1: the finest fish come to those who stay still.
    pub calm: f32,
    yaw: f32,
    /// Fish already chosen by a nibble.
    next: Option<(Species, f32)>,
}

impl Angler {
    /// Where the body turns while fishing.
    pub fn facing(&self, from: Vec3, look: f32) -> Option<f32> {
        let from = Vec2::new(from.x, from.z);
        match self.rod {
            Rod::Idle => None,
            Rod::Charging { .. } => Some(look),
            Rod::Flying { at, .. } => Some(yaw_towards(Vec2::new(at.x, at.z) - from)),
            // Turned towards whoever looks over the shoulder.
            Rod::Showing { .. } => Some(look + PI),
            Rod::Waiting { at, .. } | Rod::Fighting(Fight { at, .. }) | Rod::Snagged { at, .. } => {
                Some(yaw_towards(at - from))
            }
        }
    }
}

fn yaw_towards(d: Vec2) -> f32 {
    ops::atan2(-d.x, -d.y)
}

/// Fish under the surface: shadows, rings and gulls give it away.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shoal {
    pub at: Vec2,
    pub velocity: Vec2,
    /// 0.5 to 1.
    pub size: f32,
    target: Vec2,
    /// Leaves, and bites no more.
    pub fleeing: bool,
}

impl Shoal {
    /// How much it notices a bait: 1 above it, 0 out of reach.
    pub fn interest(&self, bait: Vec2) -> f32 {
        if self.fleeing {
            return 0.0;
        }
        (1.0 - self.at.distance(bait) / SHOAL_REACH).max(0.0)
    }
}

#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct Shoals(pub Vec<Shoal>);

/// Haunts of the shoals. Two more follow the glow.
const HAUNTS: [Vec2; 5] = [
    // Within reach of the pier.
    Vec2::new(-72.0, 34.0),
    Vec2::new(-62.0, 44.0),
    // The port, the breakwater, the rocks of the west.
    Vec2::new(30.0, 98.0),
    Vec2::new(88.0, -138.0),
    Vec2::new(-112.0, -40.0),
];
const FOLLOWERS: usize = 2;
/// Where everything that swims goes when the omens begin, and at which speed in m/s.
const FLIGHT: Vec2 = Vec2::new(-0.18, 1.0);
const FLIGHT_SPEED: f32 = 4.6;
/// Newcomers, in ticks: until when, and how often.
const FLIGHT_TICKS: u64 = 24 * TICK_RATE as u64;
const FLIGHT_EVERY: u64 = 60;

fn haunt(index: usize, tick: u64) -> Vec2 {
    HAUNTS
        .get(index)
        .copied()
        .unwrap_or_else(|| story::wander(tick as f64))
}

impl Shoals {
    pub fn new(random: &mut SimRng) -> Self {
        Self(
            (0..HAUNTS.len() + FOLLOWERS)
                .map(|index| {
                    let at = haunt(index, 0);
                    Shoal {
                        at,
                        velocity: Vec2::ZERO,
                        size: random.range(0.5, 1.0),
                        target: at,
                        fleeing: false,
                    }
                })
                .collect(),
        )
    }

    /// How good a place is, 0 to 1. At 0, no fish will ever come.
    fn quality(&self, at: Vec2) -> f32 {
        self.0
            .iter()
            .map(|shoal| shoal.size * shoal.interest(at))
            .fold(0.0, f32::max)
    }
}

pub(crate) fn swim(
    tick: Res<Tick>,
    act: Res<ActState>,
    sea: Res<SeaState>,
    bay: Res<Bay>,
    mut random: ResMut<SimRng>,
    mut shoals: ResMut<Shoals>,
    anglers: Query<(&Player, &Angler)>,
) {
    if act.act != Act::Calm {
        flee(
            &mut shoals,
            &mut random,
            &bay,
            sea.level,
            act.as_ref(),
            tick.0,
        );
        return;
    }
    let mut baits: Vec<(PlayerId, Vec2)> = anglers
        .iter()
        .filter_map(|(player, angler)| match angler.rod {
            Rod::Waiting { at, .. } => Some((player.id, at)),
            _ => None,
        })
        .collect();
    baits.sort_by_key(|(id, _)| *id);
    for (index, shoal) in shoals.0.iter_mut().enumerate() {
        // A bait within reach draws them: one sees them coming.
        let bait = baits
            .iter()
            .map(|(_, at)| *at)
            .filter(|at| shoal.interest(*at) > 0.0)
            .min_by(|a, b| a.distance(shoal.at).total_cmp(&b.distance(shoal.at)));
        if let Some(bait) = bait {
            shoal.target = bait;
            if shoal.at.distance(bait) < 1.5 {
                shoal.velocity *= 1.0 - TICK_SECONDS;
                continue;
            }
        }
        let d = shoal.target - shoal.at;
        if d.length() < 1.0 {
            let angle = random.range(0.0, TAU);
            let (sin, cos) = ops::sin_cos(angle);
            let wanted = haunt(index, tick.0) + Vec2::new(sin, cos) * random.range(2.0, 11.0);
            if bay.is_water(wanted, 0.0) {
                shoal.target = wanted;
            }
            continue;
        }
        let pace = if d.length() > 25.0 { 1.4 } else { 0.4 };
        let wanted = d.normalize_or_zero() * pace;
        shoal.velocity += (wanted - shoal.velocity) * (0.6 * TICK_SECONDS);
        let to = shoal.at + shoal.velocity * TICK_SECONDS;
        if bay.is_water(to, 0.0) {
            shoal.at = to;
        } else {
            shoal.velocity = Vec2::ZERO;
            shoal.target = shoal.at;
        }
    }
}

/// All in the same direction: away from the deep. Others come from the open sea, then no more.
fn flee(
    shoals: &mut Shoals,
    random: &mut SimRng,
    bay: &Bay,
    level: f32,
    act: &ActState,
    tick: u64,
) {
    let since = tick - act.since_tick;
    if act.act == Act::Omens && since < FLIGHT_TICKS && since.is_multiple_of(FLIGHT_EVERY) {
        // They pass around the pier, where one looks.
        let at = Vec2::new(random.range(-125.0, 45.0), random.range(-75.0, -35.0));
        if bay.is_water(at, level) {
            shoals.0.push(Shoal {
                at,
                velocity: Vec2::ZERO,
                size: random.range(0.7, 1.0),
                target: at,
                fleeing: true,
            });
        }
    }
    let wanted = FLIGHT.normalize() * FLIGHT_SPEED;
    shoals.0.retain_mut(|shoal| {
        shoal.fleeing = true;
        shoal.velocity += (wanted - shoal.velocity) * (1.5 * TICK_SECONDS);
        shoal.at += shoal.velocity * TICK_SECONDS;
        bay.terrain(shoal.at) < level - 0.5
    });
}

/// What surrounds a rod during a tick.
struct Waters<'a> {
    rules: &'a FishingConfig,
    bay: &'a Bay,
    sea: &'a SeaFrame,
    shoals: &'a Shoals,
    glow: Option<Vec2>,
    caught: usize,
}

impl Waters<'_> {
    fn is_water(&self, at: Vec2) -> bool {
        self.bay.is_water(at, self.sea.shape.x)
    }

    fn patience(&self, random: &mut SimRng) -> Lure {
        Lure::Quiet {
            left: random.range(self.rules.wait.0, self.rules.wait.1),
            age: 0.0,
        }
    }

    /// Which fish comes, and how long it is.
    fn choose(&self, at: Vec2, calm: f32, random: &mut SimRng) -> Option<(Species, f32)> {
        let depth = self.sea.shape.x - self.bay.terrain(at);
        let near_glow = self
            .glow
            .map_or(0.0, |glow| (1.0 - at.distance(glow) / 30.0).max(0.0));
        let weight = |fish: &SpeciesConfig| {
            if self.caught < fish.after as usize {
                return 0.0;
            }
            // Out of its depth, a fish is rare but not impossible.
            let outside = (fish.depth.0 - depth).max(depth - fish.depth.1).max(0.0);
            let burned = if fish.species.is_burned() {
                1.0 + 2.0 * near_glow
            } else {
                1.0
            };
            fish.weight * (1.0 - outside / 3.0).max(0.05) * (1.0 + calm * fish.calm) * burned
        };
        let total: f32 = self.rules.species.iter().map(weight).sum();
        let mut pick = random.unit() * total;
        let fish = self.rules.species.iter().find(|fish| {
            pick -= weight(fish);
            pick < 0.0
        });
        let fish = fish.or(self.rules.species.first())?;
        // Small ones are common; stillness brings larger ones.
        let share = ops::powf(random.unit(), 2.0 - 1.2 * calm);
        let length = fish.length.0 + (fish.length.1 - fish.length.0) * share;
        Some((fish.species, length))
    }
}

/// Where the float leaves the rod, and how fast.
fn throw(rules: &FishingConfig, from: Vec3, yaw: f32, power: f32) -> (Vec3, Vec3) {
    let (sin, cos) = ops::sin_cos(yaw);
    let ahead = Vec3::new(-sin, 0.0, -cos);
    let distance = rules.cast.0 + (rules.cast.1 - rules.cast.0) * power;
    // Thrown at 40 degrees; the height of the rod adds a little.
    let speed = (distance * GRAVITY / 0.985).sqrt();
    (
        from + ahead * 1.0 + Vec3::Y * 2.4,
        (ahead * 0.766 + Vec3::Y * 0.643) * speed,
    )
}

/// Where a cast would meet a flat sea at this height, to show where one aims.
pub fn aim(rules: &FishingConfig, from: Vec3, yaw: f32, power: f32, level: f32) -> Vec2 {
    let (at, velocity) = throw(rules, from, yaw, power);
    let drop = (at.y - level).max(0.0);
    let time = (velocity.y + (velocity.y * velocity.y + 2.0 * GRAVITY * drop).sqrt()) / GRAVITY;
    let end = at + velocity * time;
    Vec2::new(end.x, end.z)
}

/// One step of one rod.
struct Turn<'a> {
    id: PlayerId,
    from: Vec3,
    yaw: f32,
    primary: bool,
    /// The main button went down or up during this tick.
    pressed: bool,
    tug: bool,
    angler: &'a mut Angler,
    events: &'a mut Vec<SimEvent>,
}

impl Turn<'_> {
    fn flat(&self) -> Vec2 {
        Vec2::new(self.from.x, self.from.z)
    }

    fn step(&mut self, waters: &Waters, random: &mut SimRng) -> Rod {
        let rules = waters.rules;
        let dt = TICK_SECONDS;
        match self.angler.rod {
            Rod::Idle if self.pressed => Rod::Charging { power: 0.0 },
            Rod::Idle => Rod::Idle,
            Rod::Charging { power } if self.primary => Rod::Charging {
                power: (power + dt / rules.charge_seconds).min(1.0),
            },
            Rod::Charging { power } => self.cast(rules, power),
            Rod::Flying { at, velocity } => {
                let velocity = velocity - Vec3::Y * GRAVITY * dt;
                let at = at + velocity * dt;
                let flat = Vec2::new(at.x, at.z);
                if waters.is_water(flat) {
                    if at.y > waters.sea.height(flat) {
                        return Rod::Flying { at, velocity };
                    }
                    self.events.push(SimEvent::FloatLanded(self.id));
                    self.angler.since_tug = 0.0;
                    return Rod::Waiting {
                        at: flat,
                        lure: waters.patience(random),
                        wariness: 0.0,
                        reeling: false,
                    };
                }
                if waters.bay.is_solid(at) {
                    self.events.push(SimEvent::Retrieved(self.id));
                    return Rod::Idle;
                }
                Rod::Flying { at, velocity }
            }
            Rod::Waiting {
                at, lure, wariness, ..
            } => self.wait(waters, random, at, lure, wariness),
            Rod::Fighting(fight) => self.fight(waters, random, fight),
            Rod::Snagged { at, tension } => {
                // Towards the deep, slowly, whatever one does.
                let out = Vec2::new(DEEP.x, DEEP.z) - at;
                let to = at + out.normalize_or_zero() * SNAG_SPEED * dt;
                let free = (to - self.flat()).length() < rules.line_max && waters.is_water(to);
                Rod::Snagged {
                    at: if free { to } else { at },
                    tension: (tension + 0.16 * dt + if self.primary { 0.1 * dt } else { 0.0 })
                        .min(1.1),
                }
            }
            Rod::Showing { left, .. }
                if left <= dt || (self.pressed && left < rules.show_seconds - 0.8) =>
            {
                Rod::Idle
            }
            Rod::Showing {
                species,
                length,
                left,
            } => Rod::Showing {
                species,
                length,
                left: left - dt,
            },
        }
    }

    fn cast(&mut self, rules: &FishingConfig, power: f32) -> Rod {
        self.events.push(SimEvent::Cast(self.id));
        let (at, velocity) = throw(rules, self.from, self.yaw, power);
        Rod::Flying { at, velocity }
    }

    fn wait(
        &mut self,
        waters: &Waters,
        random: &mut SimRng,
        mut at: Vec2,
        lure: Lure,
        wariness: f32,
    ) -> Rod {
        let rules = waters.rules;
        let dt = TICK_SECONDS;
        let mut wariness = (wariness - dt * 0.12).max(0.0);
        let mut lure = lure;
        let home = self.flat() - at;
        let distance = home.length();
        if distance > rules.line_max + 5.0 {
            // Left behind.
            self.events.push(SimEvent::Retrieved(self.id));
            return Rod::Idle;
        }

        let busy = !matches!(lure, Lure::Quiet { .. });
        if self.tug {
            let to = at + home.normalize_or_zero() * 0.35;
            if waters.is_water(to) {
                at = to;
            }
            self.events.push(SimEvent::Tugged(self.id));
            // A pull now and then looks alive; more than that looks wrong.
            let spaced = self.angler.since_tug > 2.5;
            self.angler.since_tug = 0.0;
            wariness += if busy {
                1.2
            } else if spaced {
                0.1
            } else {
                0.4
            };
            if let Lure::Quiet { left, .. } = &mut lure
                && spaced
            {
                *left -= rules.tug_gain;
            }
        }

        let reeling = self.primary && self.angler.pressed_for > TAP && !busy;
        if reeling {
            let to = at + home.normalize_or_zero() * RETRIEVE_SPEED * dt;
            if distance < LANDING || !waters.is_water(to) {
                self.events.push(SimEvent::Retrieved(self.id));
                return Rod::Idle;
            }
            at = to;
        }

        let flee = |this: &mut Self, random: &mut SimRng, event: SimEvent| {
            this.events.push(event);
            this.angler.next = None;
            waters.patience(random)
        };
        lure = match lure {
            _ if wariness > 1.0 => {
                wariness = 0.0;
                flee(self, random, SimEvent::Spooked(self.id))
            }
            Lure::Quiet { left, age } => {
                let quality = waters.shoals.quality(at);
                let left = if reeling || quality == 0.0 {
                    left
                } else {
                    left - dt * (1.0 + 0.8 * quality)
                };
                let age = age + dt;
                if left <= 0.0 && age >= rules.wait.0 && !reeling && quality > 0.0 {
                    self.angler.next = waters.choose(at, self.angler.calm, random);
                    Lure::Nibble {
                        touches: 1 + (random.unit() * 3.0) as u8,
                        timer: 0.0,
                        touching: false,
                    }
                } else {
                    Lure::Quiet { left, age }
                }
            }
            // Struck too early.
            Lure::Nibble { .. } if self.pressed => flee(self, random, SimEvent::Spooked(self.id)),
            Lure::Nibble {
                touches,
                timer,
                touching,
            } => {
                let timer = timer - dt;
                if timer > 0.0 {
                    Lure::Nibble {
                        touches,
                        timer,
                        touching,
                    }
                } else if touching {
                    // Silence between two touches: the longest before the real one.
                    Lure::Nibble {
                        touches,
                        timer: random.range(0.7, 2.4),
                        touching: false,
                    }
                } else if touches > 0 {
                    self.events.push(SimEvent::Nibbled(self.id));
                    Lure::Nibble {
                        touches: touches - 1,
                        timer: random.range(0.25, 0.5),
                        touching: true,
                    }
                } else {
                    self.events.push(SimEvent::Bit(self.id));
                    Lure::Bite {
                        left: rules.bite_window,
                    }
                }
            }
            Lure::Bite { .. } if self.pressed => {
                if let Some((species, length)) = self.angler.next.take() {
                    self.events.push(SimEvent::Hooked(self.id));
                    return Rod::Fighting(Fight {
                        species,
                        length,
                        at,
                        side: if random.unit() < 0.5 { 1.0 } else { -1.0 },
                        running: true,
                        timer: random.range(1.0, 2.0),
                        stamina: 1.0,
                        tension: 0.35,
                        lean: 0.0,
                        strain: 0.0,
                        slack: 0.0,
                        stuck: 0.0,
                        age: 0.0,
                        ease: rules.ease.get(waters.caught).copied().unwrap_or(1.0),
                    });
                }
                waters.patience(random)
            }
            Lure::Bite { left } if left <= dt => flee(self, random, SimEvent::MissedBite(self.id)),
            Lure::Bite { left } => Lure::Bite { left: left - dt },
        };
        Rod::Waiting {
            at,
            lure,
            wariness,
            reeling,
        }
    }

    fn fight(&mut self, waters: &Waters, random: &mut SimRng, mut fight: Fight) -> Rod {
        let rules = waters.rules;
        let dt = TICK_SECONDS;
        let Some(fish) = rules.species.iter().find(|s| s.species == fight.species) else {
            return Rod::Idle;
        };
        let size = ((fight.length - fish.length.0) / (fish.length.1 - fish.length.0).max(1.0))
            .clamp(0.0, 1.0);
        fight.age += dt;
        let settling = (fight.age / SETTLING).min(1.0);
        let pull = fish.strength * (0.85 + 0.3 * size) * fight.ease * (0.4 + 0.6 * settling);

        fight.timer -= dt;
        if fight.timer <= 0.0 {
            fight.running = !fight.running && fight.stamina > 0.0;
            fight.timer = if fight.running {
                fight.side = if random.unit() < 0.5 { 1.0 } else { -1.0 };
                random.range(1.5, 3.4) * (0.4 + 0.6 * fight.stamina)
            } else {
                random.range(1.1, 2.4)
            };
        }

        let out = fight.at - self.flat();
        let distance = out.length();
        let away = out.normalize_or(Vec2::NEG_Y);
        let left = Vec2::new(away.y, -away.x);
        fight.lean = (wrap_angle(self.yaw - yaw_towards(away)) / 0.6).clamp(-1.0, 1.0);
        // 1 when the rod opposes the flight.
        let against = if fight.running {
            -fight.lean * fight.side
        } else {
            0.0
        };
        let effort = if fight.running {
            pull * (0.6 + 0.4 * fight.stamina)
        } else {
            pull * 0.2
        };
        let wanted = effort * (1.0 - 0.3 * against)
            + if self.primary {
                rules.reel_tension
            } else {
                0.0
            }
            + (distance - rules.line_max).max(0.0) * 0.3;
        fight.tension += (wanted - fight.tension) * (5.0 * dt);

        let count = |over: bool, time: f32| {
            if over {
                time + dt
            } else {
                (time - dt).max(0.0)
            }
        };
        fight.strain = count(fight.tension > 1.0 && settling >= 1.0, fight.strain);
        fight.slack = count(
            fight.tension < rules.slack_tension && settling >= 1.0,
            fight.slack,
        );
        if fight.strain > rules.break_seconds {
            self.events.push(SimEvent::LineBroke(self.id));
            return Rod::Idle;
        }
        if fight.slack > rules.slack_seconds {
            self.events.push(SimEvent::Unhooked(self.id));
            return Rod::Waiting {
                at: fight.at,
                lure: waters.patience(random),
                wariness: 0.0,
                reeling: false,
            };
        }

        let tiring = if fight.tension > 0.3 { 0.45 } else { 0.1 }
            + 0.5 * against.max(0.0)
            + if self.primary { 0.25 } else { 0.0 };
        fight.stamina = (fight.stamina - tiring * dt / fish.stamina).max(0.0);

        let mut radial = if fight.running {
            1.5 * effort * (1.0 - 0.6 * against)
        } else {
            0.0
        };
        if self.primary {
            radial -= rules.reel_speed * (1.0 - 0.6 * effort).max(0.1);
        }
        let lateral = fight.side * if fight.running { 2.4 * effort } else { 0.2 };
        let step = (away * radial + left * lateral) * dt;
        let blocked = !waters.is_water(fight.at + step);
        if blocked {
            fight.side = -fight.side;
            fight.stuck += dt;
            // Around the piles, on the side it is drawn to.
            let around = [0.7f32, -0.7, 1.4, -1.4]
                .into_iter()
                .map(|angle| fight.at + turned(step, angle))
                .find(|to| waters.is_water(*to));
            fight.at = around.unwrap_or(fight.at);
        } else {
            fight.stuck = (fight.stuck - dt * 0.5).max(0.0);
            fight.at += step;
        }
        // Tired and held by an obstacle for too long, it is lifted over: no endless fight.
        let lifted = fight.stuck > STUCK && fight.stamina <= 0.0;
        if distance < LANDING || (blocked && distance < LANDING_BLOCKED) || lifted {
            if fight.stamina < 0.2 {
                self.events.push(SimEvent::Caught {
                    player: self.id,
                    species: fight.species,
                    length: fight.length,
                });
                return Rod::Showing {
                    species: fight.species,
                    length: fight.length,
                    left: rules.show_seconds,
                };
            }
            // It sees the hull or the piles, and dives again.
            fight.running = true;
            fight.timer = fight.timer.max(1.2);
            let to = fight.at + away * 1.5 * dt;
            if waters.is_water(to) {
                fight.at = to;
            }
        }
        Rod::Fighting(fight)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fish(
    tick: Res<Tick>,
    act: Res<ActState>,
    config: Res<SimConfig>,
    bay: Res<Bay>,
    sea: Res<SeaState>,
    shoals: Res<Shoals>,
    commands: Res<Commands>,
    mut random: ResMut<SimRng>,
    mut notebook: ResMut<Notebook>,
    mut events: ResMut<Events>,
    boats: Query<&Boat>,
    mut players: Query<(Entity, &Player, &Body, Option<&Aboard>, &mut Angler)>,
) {
    let frame = sea.frame(&config.sea, tick.0 as f64);
    // The generator is shared: the order must not depend on entities.
    let mut order: Vec<_> = players.iter().map(|(e, p, ..)| (p.id, e)).collect();
    order.sort_by_key(|(id, _)| *id);
    for (id, entity) in order {
        let Ok((_, player, body, aboard, mut angler)) = players.get_mut(entity) else {
            continue;
        };
        if player.downed.is_some() {
            continue;
        }
        let command = commands.0.get(&id).copied().unwrap_or_default();
        let primary = command.buttons.contains(Buttons::PRIMARY);
        let went_down = |button| command.buttons.contains(button) && !angler.held.contains(button);
        let (pressed, tug) = (went_down(Buttons::PRIMARY), went_down(Buttons::SECONDARY));
        angler.pressed_for = if primary && !pressed {
            angler.pressed_for + TICK_SECONDS
        } else {
            0.0
        };
        angler.since_tug += TICK_SECONDS;
        angler.held = command.buttons;

        // Stillness: feet, boat and look.
        let turned = wrap_angle(command.yaw - angler.yaw).abs() / TICK_SECONDS;
        angler.yaw = command.yaw;
        let drifting = aboard
            .and_then(|aboard| boats.iter().find(|boat| boat.id == aboard.boat))
            .map_or(0.0, |boat| {
                (boat.velocity.with_y(0.0).length() - 0.6).max(0.0)
            });
        let walking = if aboard.is_none() {
            body.velocity.with_y(0.0).length()
        } else {
            drifting
        };
        let restless = walking * 0.12 + (turned - 1.5).clamp(0.0, 2.0) * 0.05;
        let seated = player.seat.is_some() || aboard.is_some();
        let rise = if seated { 1.6 } else { 1.0 } / config.fishing.calm_seconds;
        let change = if restless > 0.01 { -restless } else { rise };
        angler.calm = (angler.calm + change * TICK_SECONDS).clamp(0.0, 1.0);

        // Both hands are on something else.
        if player.post.is_some() {
            continue;
        }
        let waters = Waters {
            rules: &config.fishing,
            bay: &bay,
            sea: &frame,
            shoals: &shoals,
            glow: (act.act == Act::Calm).then(|| story::wander(tick.0 as f64)),
            caught: notebook.0.len(),
        };
        let mut turn = Turn {
            id,
            from: body.position,
            yaw: command.yaw,
            primary,
            pressed,
            tug,
            angler: &mut angler,
            events: &mut events.0,
        };
        let was_showing = matches!(turn.angler.rod, Rod::Showing { .. });
        let next = turn.step(&waters, &mut random);
        angler.rod = next;
        if let Rod::Showing {
            species, length, ..
        } = next
            && !was_showing
        {
            notebook.0.push(Catch {
                player: id,
                species,
                length,
                tick: tick.0,
            });
        }
    }
}

fn turned(v: Vec2, angle: f32) -> Vec2 {
    let (sin, cos) = ops::sin_cos(angle);
    Vec2::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
}
