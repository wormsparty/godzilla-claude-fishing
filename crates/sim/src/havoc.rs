//! Fourth act: what the creature does to the bay, and what becomes of those who are in it.
//!
//! A director picks each attack from where the players are and from the rhythm: a warning that can
//! be read, the blow, then a respite. Nothing is ever rewound: whoever falls gets up again at the
//! last safe place, in a bay that is a little more ruined.

use bevy_ecs::prelude::*;
use bevy_math::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::{
    Aboard, Act, ActState, Bay, Creature, Mood, PlayerId, Riposte, Rod, SeaState, SimConfig,
    SimEvent, SimRng, Story,
    bay::{Footprint, LIGHTHOUSE, STREET, Solid, SolidKind, TOWN},
    boat::Boat,
    creature::{Rake, SOLES, beat_after},
    fishing::Angler,
    player::{Body, Player},
    story::ticks,
    world::{Events, Tick},
};

/// Height of a floor, and of the pavement under the buildings, in metres.
pub const FLOOR: f32 = 3.3;
const PAVEMENT: f32 = STREET + 0.16;
/// Floors torn from the top, at most: they fall as far as the other side of the street.
const CROWN: u32 = 4;
/// How far they fall from the wall, in metres.
const THROW: f32 = 14.5;
/// Share of the fall after which the top hits the street.
pub const IMPACT: f32 = 0.55;
/// Pieces left in the street.
const PIECES: u32 = 3;
/// Those who reach the lighthouse: on foot, then by boat, in metres.
const ARRIVAL: (f32, f32) = (13.0, 21.0);
/// Water above the feet that carries away those who do not hold on, in metres.
const DROWN: f32 = 1.1;
/// How far a hand can throw what it tears from the bottom, in metres.
const THROWN: f32 = 340.0;
/// Attacks before the pauses are the shortest.
const PEAK: f32 = 14.0;
/// Wreckage floats so long, in seconds.
const FLOATING: f32 = 26.0;
const MAX_CHUNKS: usize = 24;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HavocConfig {
    /// Pause after an attack: the first ones, then the shortest, in seconds.
    pub rest: (f32, f32),
    /// Time to read a line of light before it burns, in seconds.
    pub warning: f32,
    /// How long it burns, its length and its half width, in seconds and metres.
    pub rake_seconds: f32,
    pub rake_length: f32,
    pub rake_radius: f32,
    /// A building cracks, then falls. In seconds.
    pub crack_seconds: f32,
    pub fall_seconds: f32,
    /// A hand rises that high, for so long, and lifts such a wave.
    pub strike_lift: f32,
    pub strike_seconds: f32,
    pub strike_wave: f32,
    /// Stones and wreckage thrown by a blow: how many, time in the air, radius.
    pub chunks: u32,
    pub chunk_seconds: f32,
    pub chunk_radius: f32,
    /// The town falls, even far from everyone: seconds between two buildings.
    pub ruin_every: f32,
    /// From the fall to the last safe place, then without being aimed at, in seconds.
    pub down_seconds: f32,
    pub grace_seconds: f32,
    /// Distance between two safe places, in metres.
    pub refuge_every: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Intact,
    Cracked,
    Falling,
    Ruin,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Building {
    /// Index in [`Bay::solids`].
    pub solid: u16,
    pub phase: Phase,
    pub since_tick: u64,
    /// Side on which its top falls: unit vector along x or z.
    pub towards: Vec2,
}

/// Level rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    pub center: Vec2,
    pub half: Vec2,
}

impl Zone {
    pub fn contains(&self, at: Vec2, margin: f32) -> bool {
        let d = (at - self.center).abs() - self.half;
        d.max_element() < margin
    }
}

fn half(solid: &Solid) -> Vec2 {
    match solid.footprint {
        Footprint::Box(half) => half,
        Footprint::Disc(radius) => Vec2::splat(radius),
    }
}

/// Floors of a building; 0 for anything else.
pub fn floors(solid: &Solid) -> u32 {
    match solid.kind {
        SolidKind::Building { floors } => floors,
        _ => 0,
    }
}

/// Floors that fall in the street, and floors still standing at the end.
pub fn shares(floors: u32) -> (u32, u32) {
    let crown = CROWN.min(floors.div_ceil(2));
    (crown, ((floors - crown) / 2).max(1))
}

impl Building {
    /// Ground on which the top falls.
    pub fn zone(&self, solid: &Solid) -> Zone {
        let half = half(solid);
        let along = self.towards.abs();
        let reach = half.dot(along) + THROW / 2.0;
        Zone {
            center: solid.center + self.towards * reach,
            half: along * (THROW / 2.0) + (Vec2::ONE - along) * (half + 1.5),
        }
    }

    /// What is in the street afterwards. Always the same for the same building.
    pub fn pieces(&self, solid: &Solid) -> impl Iterator<Item = Solid> + use<> {
        let mut random = SimRng::new(u64::from(self.solid) * 977 + 5);
        let zone = self.zone(solid);
        let towards = self.towards;
        let wide = zone.half.dot(towards.perp().abs());
        (0..PIECES).map(move |i| {
            let side = (i as f32 + 0.5) / PIECES as f32 * 2.0 - 1.0;
            let shift = random.range(-0.45, 0.45) * THROW;
            let half = Vec2::new(random.range(1.1, 2.1), random.range(0.8, 1.5));
            Solid {
                kind: SolidKind::Debris {
                    seed: random.next_u64() >> 1,
                },
                footprint: Footprint::Box(half),
                center: zone.center + towards.perp() * side * wide * 0.85 + towards * shift,
                yaw: random.range(-1.5, 1.5),
                bottom: 0.0,
                top: STREET + random.range(1.3, 3.2),
            }
        })
    }

    /// The same bay, once this building is a ruin.
    pub fn settle(&self, bay: &mut Bay) {
        let Some(solid) = bay.solids.get_mut(usize::from(self.solid)) else {
            return;
        };
        let (_, standing) = shares(floors(solid));
        let pieces: Vec<_> = self.pieces(solid).collect();
        solid.top = PAVEMENT + standing as f32 * FLOOR;
        bay.solids.extend(pieces);
    }
}

/// Stone or wreckage thrown by a blow.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Chunk {
    pub from: Vec3,
    pub to: Vec3,
    pub start_tick: u64,
    pub end_tick: u64,
    pub radius: f32,
    /// Wreckage stays on the water until then; stones are gone when they land.
    pub until_tick: u64,
    pub seed: u32,
}

impl Chunk {
    /// In the air, then where it fell. `tick` is fractional between two steps.
    pub fn at(&self, tick: f64) -> Vec3 {
        let length = (self.end_tick - self.start_tick).max(1) as f64;
        let t = ((tick - self.start_tick as f64) / length).clamp(0.0, 1.0) as f32;
        let seconds = length as f32 * crate::TICK_SECONDS;
        let rise = 0.5 * 9.81 * seconds * seconds * t * (1.0 - t);
        self.from.lerp(self.to, t) + Vec3::Y * rise
    }

    pub fn floats(&self) -> bool {
        self.until_tick > self.end_tick
    }
}

/// What put someone down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cause {
    Burned,
    Crushed,
    Swept,
    Capsized,
}

/// State of the disaster.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Havoc {
    pub buildings: Vec<Building>,
    /// Oldest first.
    pub chunks: Vec<Chunk>,
    attacks: u32,
    next_attack: u64,
    next_ruin: u64,
    /// Where the blow being prepared throws its stones.
    aim: Option<Vec2>,
}

impl Havoc {
    pub(crate) fn new(bay: &Bay) -> Self {
        let buildings = (0..)
            .zip(&bay.solids)
            .filter(|(_, solid)| matches!(solid.kind, SolidKind::Building { .. }))
            .map(|(solid, _)| Building {
                solid,
                phase: Phase::Intact,
                since_tick: 0,
                towards: Vec2::NEG_Y,
            })
            .collect();
        Self {
            buildings,
            ..Default::default()
        }
    }

    /// The town after a long attack, for games that start later.
    pub(crate) fn ruined(bay: &mut Bay) -> Self {
        let mut havoc = Self::new(bay);
        for (index, building) in havoc.buildings.iter_mut().enumerate() {
            if !index.is_multiple_of(3) {
                building.phase = Phase::Ruin;
                building.settle(bay);
            }
        }
        havoc
    }

    fn falling(&self) -> usize {
        (self.buildings.iter())
            .filter(|b| matches!(b.phase, Phase::Cracked | Phase::Falling))
            .count()
    }

    /// Cracks the buildings closest to a blast, which fall away from it.
    pub(crate) fn shake(
        &mut self,
        bay: &Bay,
        from: Vec2,
        count: usize,
        tick: u64,
    ) -> Vec<SimEvent> {
        // Their way is known: no chance is needed.
        let mut unused = SimRng::new(0);
        (0..count)
            .filter_map(|_| {
                let (index, _) = closest(self, bay, from)?;
                let solid = bay.solids.get(usize::from(self.buildings[index].solid))?;
                let beyond = solid.center * 2.0 - from;
                self.crack(index, bay, Some(beyond), &mut unused, tick)
            })
            .collect()
    }

    /// Cracks a building; its top will fall towards `near`, or anywhere.
    fn crack(
        &mut self,
        index: usize,
        bay: &Bay,
        near: Option<Vec2>,
        random: &mut SimRng,
        tick: u64,
    ) -> Option<SimEvent> {
        let building = self.buildings.get_mut(index)?;
        if building.phase != Phase::Intact {
            return None;
        }
        let solid = bay.solids.get(usize::from(building.solid))?;
        let d = match near {
            Some(near) => (near - solid.center) / half(solid),
            None => Vec2::new(random.range(-1.0, 1.0), random.range(-1.0, 1.0)),
        };
        building.towards = if d.x.abs() > d.y.abs() {
            Vec2::new(1f32.copysign(d.x), 0.0)
        } else {
            Vec2::new(0.0, 1f32.copysign(d.y))
        };
        building.phase = Phase::Cracked;
        building.since_tick = tick;
        Some(SimEvent::Cracked(building.solid))
    }
}

/// Someone the creature may aim at.
#[derive(Clone, Copy)]
struct Target {
    id: PlayerId,
    at: Vec2,
    velocity: Vec2,
    afloat: bool,
    spared: bool,
    /// Serves a winch.
    busy: bool,
}

fn targets(players: &Query<(&Player, &Body, Option<&Aboard>)>, tick: u64) -> Vec<Target> {
    let mut targets: Vec<_> = players
        .iter()
        .map(|(player, body, aboard)| Target {
            id: player.id,
            at: Vec2::new(body.position.x, body.position.z),
            velocity: Vec2::new(body.velocity.x, body.velocity.z),
            afloat: aboard.is_some(),
            spared: player.downed.is_some() || tick < player.safe_until,
            busy: player.post.is_some(),
        })
        .collect();
    targets.sort_by_key(|target| target.id);
    targets
}

fn in_town(at: Vec2) -> bool {
    let d = (at - TOWN.0).abs() - TOWN.1;
    d.max_element() < 12.0
}

/// Building that is still whole and closest to a place.
fn closest(havoc: &Havoc, bay: &Bay, at: Vec2) -> Option<(usize, f32)> {
    (havoc.buildings.iter().enumerate())
        .filter(|(_, building)| building.phase == Phase::Intact)
        .filter_map(|(index, building)| {
            let solid = bay.solids.get(usize::from(building.solid))?;
            Some((index, solid.center.distance(at)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Chooses the attacks.
#[allow(clippy::too_many_arguments)]
pub(crate) fn direct(
    tick: Res<Tick>,
    act: Res<ActState>,
    story: Res<Story>,
    config: Res<SimConfig>,
    bay: Res<Bay>,
    riposte: Res<Riposte>,
    creature: Option<ResMut<Creature>>,
    mut havoc: ResMut<Havoc>,
    mut random: ResMut<SimRng>,
    mut events: ResMut<Events>,
    players: Query<(&Player, &Body, Option<&Aboard>)>,
) {
    let Some(mut creature) = creature else { return };
    // At the end, it has better to do: see `riposte.rs`.
    if !fights(act.act) {
        return;
    }
    let rules = &config.havoc;
    let (tick, drop) = (tick.0, story.drop_tick.unwrap_or(0));
    let creature = &mut *creature;
    let random = &mut *random;
    let havoc = &mut *havoc;
    if havoc.next_attack == 0 {
        havoc.next_attack = tick + ticks(rules.rest.0);
        havoc.next_ruin = tick + ticks(rules.ruin_every * 0.5);
    }
    if !matches!(creature.mood, Mood::Walking | Mood::Waiting) {
        return;
    }
    let targets = targets(&players, tick);
    let light = |creature: &mut Creature, from: Vec2, to: Vec2, after: f32, horn: u32| {
        let start_tick = beat_after(drop, tick + ticks(rules.warning + after));
        creature.rakes.push(Rake {
            horn: (horn % 6) as u8,
            from,
            to,
            mark_tick: tick,
            start_tick,
            end_tick: start_tick + ticks(rules.rake_seconds),
        });
    };

    // The town, whoever looks.
    if tick >= havoc.next_ruin && havoc.falling() < 2 && creature.rakes.is_empty() {
        havoc.next_ruin = tick + ticks(rules.ruin_every * random.range(0.75, 1.25));
        let far: Vec<_> = (havoc.buildings.iter())
            .filter(|building| building.phase == Phase::Intact)
            .filter_map(|building| bay.solids.get(usize::from(building.solid)))
            .map(|solid| solid.center)
            .filter(|at| targets.iter().all(|t| t.at.distance(*at) > 60.0))
            .collect();
        if !far.is_empty() {
            let at = far[(random.unit() * far.len() as f32) as usize % far.len()];
            let along = Vec2::from_angle(random.range(0.0, 3.1)) * (rules.rake_length * 0.27);
            light(
                creature,
                at - along,
                at + along,
                0.0,
                random.next_u64() as u32 % 6,
            );
        }
    }

    if tick < havoc.next_attack {
        return;
    }
    let count = havoc.attacks;
    let open: Vec<_> = targets.iter().filter(|target| !target.spared).collect();
    if open.is_empty() {
        return;
    }
    let target = *open[count as usize % open.len()];
    havoc.attacks += 1;
    let peak = (count as f32 / PEAK).min(1.0);
    let mut rest = rules.rest.0 + (rules.rest.1 - rules.rest.0) * peak;
    if target.afloat {
        // The crossing is shorter: less time to breathe.
        rest *= 0.6;
    }
    let riposting = act.act == Act::Counterattack;
    if riposting {
        // There is something else to do meanwhile.
        rest *= config.riposte.patience;
    }
    let hooked = riposte.is_hooked();
    let mut pause = |seconds: f32| havoc.next_attack = tick + ticks(seconds + rest);
    let distance = creature.position.distance(target.at);

    // Held, it can only burn.
    if count % 7 == 2 && !hooked {
        pause(config.creature.cry_seconds);
        events.0.push(creature.cry(&config.creature, tick));
        return;
    }
    // On the water, blows first: waves are what one has to face there.
    let strikes = if target.afloat {
        !count.is_multiple_of(3)
    } else {
        count % 3 == 1
    };
    if strikes && distance < THROWN && !hooked {
        pause(rules.strike_seconds + 2.0);
        creature.strike(&bay, rules, target.at, tick);
        let lead = target.velocity * (rules.chunk_seconds * 0.8);
        havoc.aim = Some(target.at + lead);
        return;
    }
    pause(rules.warning + rules.rake_seconds);
    let ahead = target
        .velocity
        .normalize_or(Vec2::from_angle(random.range(0.0, 6.2)));
    let building = (in_town(target.at) && havoc.falling() < 3)
        .then(|| closest(havoc, &bay, target.at + ahead * 17.0))
        .flatten()
        .filter(|(_, distance)| *distance < 40.0)
        .and_then(|(index, _)| bay.solids.get(usize::from(havoc.buildings[index].solid)));
    if let Some(solid) = building {
        // Through the walls, along the street one is in.
        let d = (target.at - solid.center) / half(solid);
        let along = if d.x.abs() > d.y.abs() {
            Vec2::Y
        } else {
            Vec2::X
        };
        let along = along * (rules.rake_length * 0.27);
        light(
            creature,
            solid.center - along,
            solid.center + along,
            0.0,
            count,
        );
        return;
    }
    if target.busy {
        // From it to the winch: one has to step aside, and to come back.
        let along = (target.at - creature.position).normalize_or(Vec2::Y);
        let along = along * (rules.rake_length * 0.5);
        light(creature, target.at - along, target.at + along, 0.0, count);
        return;
    }
    // Across the way, where one will be; later, two or three lines in a row.
    let lines = 1 + (peak * 2.5) as u32;
    for line in 0..lines.min(3) {
        let after = 0.55 * line as f32;
        let reach = rules.warning + after;
        // A boat that leaves sees the first lines in front of it, not on it.
        let speed = (target.velocity.length()).max(if target.afloat { 7.0 } else { 0.0 });
        let at = target.at + ahead * (speed * reach * random.range(0.75, 1.1));
        let slant = Vec2::from_angle(random.range(-0.5, 0.5)).rotate(ahead.perp());
        let side = if line.is_multiple_of(2) { 1.0 } else { -1.0 };
        let half = slant * (side * rules.rake_length * 0.5);
        light(creature, at - half, at + half, after, count + line);
    }
}

/// Walls crack, fall and stay on the ground; stones land.
#[allow(clippy::too_many_arguments)]
pub(crate) fn crumble(
    tick: Res<Tick>,
    config: Res<SimConfig>,
    creature: Option<Res<Creature>>,
    mut bay: ResMut<Bay>,
    mut havoc: ResMut<Havoc>,
    sea: Res<SeaState>,
    mut random: ResMut<SimRng>,
    mut events: ResMut<Events>,
    players: Query<(&Player, &Body, Option<&Aboard>)>,
) {
    let creature = creature.as_deref();
    let rules = &config.havoc;
    let tick = tick.0;
    let havoc = &mut *havoc;
    let targets = targets(&players, tick);
    let near = |at: Vec2| {
        (targets.iter().map(|target| target.at))
            .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
            .filter(|target| target.distance(at) < 45.0)
    };

    // What light goes through.
    for rake in creature.map_or(&[][..], |creature| &creature.rakes) {
        if tick == rake.start_tick {
            events.0.push(SimEvent::Raked {
                from: rake.from,
                to: rake.to,
            });
        }
        let Some(at) = rake.at(tick as f64) else {
            continue;
        };
        let hit = (havoc.buildings.iter()).position(|building| {
            building.phase == Phase::Intact
                && (bay.solids.get(usize::from(building.solid)))
                    .is_some_and(|solid| solid.contains(at))
        });
        if let Some(index) = hit {
            let near = near(at);
            (events.0).extend(havoc.crack(index, &bay, near, &mut random, tick));
        }
    }

    // What a blow shakes and throws.
    if let Some(at) = creature.and_then(|creature| creature.struck_at(tick)) {
        let flat = Vec2::new(at.x, at.z);
        for _ in 0..2 {
            let aim = havoc.aim.unwrap_or(flat);
            if havoc.falling() < 3
                && let Some((index, distance)) = closest(havoc, &bay, aim)
                && distance < 60.0
            {
                let near = near(aim);
                (events.0).extend(havoc.crack(index, &bay, near, &mut random, tick));
            }
        }
        let aim = havoc.aim.take();
        for i in 0..rules.chunks {
            let Some(aim) = aim else { break };
            // One where they will be, the others around.
            let spread = if i == 0 {
                Vec2::ZERO
            } else {
                let angle = random.range(0.0, std::f32::consts::TAU);
                Vec2::from_angle(angle) * random.range(8.0, 24.0)
            };
            let to = aim + spread;
            let wet = bay.is_water(to, sea.level);
            let ground = if wet {
                sea.level
            } else {
                bay.ground(to, 4.0, 0.0)
            };
            let seconds = rules.chunk_seconds * random.range(0.9, 1.25);
            let end_tick = tick + ticks(seconds);
            if havoc.chunks.len() >= MAX_CHUNKS {
                havoc.chunks.remove(0);
            }
            havoc.chunks.push(Chunk {
                from: at + Vec3::Y * 6.0,
                to: Vec3::new(to.x, ground, to.y),
                start_tick: tick,
                end_tick,
                radius: rules.chunk_radius * random.range(0.75, 1.2),
                until_tick: if wet {
                    end_tick + ticks(FLOATING)
                } else {
                    end_tick
                },
                seed: random.next_u64() as u32,
            });
        }
    }
    for chunk in &havoc.chunks {
        if chunk.end_tick == tick {
            events.0.push(SimEvent::Crashed {
                at: chunk.to,
                afloat: chunk.floats(),
            });
        }
    }
    havoc.chunks.retain(|chunk| tick <= chunk.until_tick);

    for building in &mut havoc.buildings {
        let since = tick - building.since_tick.min(tick);
        match building.phase {
            Phase::Cracked if since >= ticks(rules.crack_seconds) => {
                building.phase = Phase::Falling;
                building.since_tick = tick;
                events.0.push(SimEvent::Toppled(building.solid));
            }
            Phase::Falling if since == ticks(rules.fall_seconds * IMPACT) => {
                if let Some(solid) = bay.solids.get(usize::from(building.solid)) {
                    let at = building.zone(solid).center;
                    events.0.push(SimEvent::Crumbled {
                        solid: building.solid,
                        at: Vec3::new(at.x, STREET, at.y),
                    });
                }
            }
            Phase::Falling if since >= ticks(rules.fall_seconds) => {
                building.phase = Phase::Ruin;
                building.since_tick = tick;
                building.settle(&mut bay);
            }
            _ => {}
        }
    }
}

/// What would hurt someone here and now.
fn danger(
    at: Vec2,
    margin: f32,
    tick: u64,
    config: &HavocConfig,
    bay: &Bay,
    havoc: &Havoc,
    creature: &Creature,
) -> Option<Cause> {
    for rake in &creature.rakes {
        if let (Some(a), Some(b)) = (rake.at(tick as f64 - 1.0), rake.at(tick as f64)) {
            let d = b - a;
            let t = ((at - a).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
            if at.distance(a + d * t) < config.rake_radius + margin {
                return Some(Cause::Burned);
            }
        }
    }
    for building in &havoc.buildings {
        if building.phase != Phase::Falling {
            continue;
        }
        let Some(solid) = bay.solids.get(usize::from(building.solid)) else {
            continue;
        };
        let t = (tick - building.since_tick) as f32 / ticks(config.fall_seconds).max(1) as f32;
        let hits = (IMPACT..IMPACT + 0.15).contains(&t);
        let body = Zone {
            center: solid.center,
            half: half(solid) + 1.0,
        };
        if hits && building.zone(solid).contains(at, 0.0) || t > 0.3 && body.contains(at, 0.0) {
            return Some(Cause::Crushed);
        }
    }
    let crushed = (havoc.chunks.iter())
        .any(|chunk| chunk.end_tick == tick && flat(chunk.to).distance(at) < chunk.radius + margin)
        || (creature.feet.iter().zip(SOLES)).any(|(foot, sole)| {
            foot.end_tick == tick && foot.lift > 0.0 && flat(foot.to).distance(at) < sole
        });
    crushed.then_some(Cause::Crushed)
}

/// Whether a place can be given as safe: nothing is about to happen there.
fn threatened(at: Vec2, bay: &Bay, havoc: &Havoc, creature: Option<&Creature>) -> bool {
    let walls = havoc.buildings.iter().any(|building| {
        matches!(building.phase, Phase::Cracked | Phase::Falling)
            && (bay.solids.get(usize::from(building.solid)))
                .is_some_and(|solid| building.zone(solid).contains(at, 4.0))
    });
    let rakes = creature.map_or(&[][..], |creature| &creature.rakes);
    let light = rakes.iter().any(|rake| {
        let d = rake.to - rake.from;
        let t = ((at - rake.from).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0);
        at.distance(rake.from + d * t) < 7.0
    });
    let stones = (havoc.chunks.iter()).any(|chunk| flat(chunk.to).distance(at) < 8.0);
    let feet = (creature.iter().flat_map(|creature| &creature.feet))
        .any(|foot| flat(foot.to).distance(at) < 32.0);
    walls || light || stones || feet
}

/// Acts during which it hurts.
fn fights(act: Act) -> bool {
    matches!(act, Act::Devastation | Act::Counterattack)
}

fn flat(at: Vec3) -> Vec2 {
    Vec2::new(at.x, at.z)
}

/// Puts down those who are hit, and gets them up again.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn harm(
    tick: Res<Tick>,
    config: Res<SimConfig>,
    bay: Res<Bay>,
    mut havoc: ResMut<Havoc>,
    creature: Option<Res<Creature>>,
    sea: Res<SeaState>,
    mut act: ResMut<ActState>,
    mut events: ResMut<Events>,
    mut boats: Query<&mut Boat>,
    mut players: Query<(Entity, &mut Player, &mut Body, &mut Angler, Option<&Aboard>)>,
) {
    let creature = creature.as_deref();
    let rules = &config.havoc;
    let tick = tick.0;
    let frame = sea.frame(&config.sea, tick as f64);
    let wild = !sea.shocks.is_empty();
    let mut respite = false;
    let danger = |at: Vec2, margin: f32| {
        creature
            .filter(|_| fights(act.act))
            .and_then(|creature| danger(at, margin, tick, rules, &bay, &havoc, creature))
    };

    // A boat and those aboard share the same fate.
    let mut lost = Vec::new();
    for mut boat in &mut boats {
        let crew: Vec<_> = (players.iter())
            .filter(|(.., aboard)| aboard.is_some_and(|aboard| aboard.boat == boat.id))
            .map(|(_, player, ..)| (player.downed, player.safe_until))
            .collect();
        if let Some(since) = boat.lost_tick {
            if tick >= since + ticks(rules.down_seconds) {
                let at = boat.refuge.unwrap_or(boat.flat());
                // Bow to what raises the waves.
                let d = creature.map_or(Vec2::NEG_Y, |creature| creature.position - at);
                boat.right(at, bevy_math::ops::atan2(-d.x, -d.y), sea.level);
                boat.lost_tick = None;
                boat.safe_until = tick + ticks(rules.grace_seconds);
            }
            continue;
        }
        let upright = boat.up() > 0.75;
        let spared = !crew.is_empty() && crew.iter().all(|(_, until)| tick < *until);
        let cause = if boat.up() < 0.25 {
            Some(Cause::Capsized)
        } else {
            danger(boat.flat(), 1.0).filter(|_| !crew.is_empty() && !spared)
        };
        if let Some(cause) = cause {
            boat.lost_tick = Some(tick);
            lost.push((boat.id, cause));
            continue;
        }
        let calm = frame.surge(boat.flat()).length() < 0.05;
        let far = (boat.refuge).is_none_or(|at| at.distance(boat.flat()) > rules.refuge_every);
        if upright && calm && far && !threatened(boat.flat(), &bay, &havoc, creature) {
            boat.refuge = Some(boat.flat());
        }
    }

    // Events must not depend on the order of entities.
    let mut order: Vec<_> = players.iter().map(|(e, p, ..)| (p.id, e)).collect();
    order.sort_by_key(|(id, _)| *id);
    let mut arrived = false;
    for (id, entity) in order {
        let Ok((_, mut player, mut body, mut angler, aboard)) = players.get_mut(entity) else {
            continue;
        };
        let at = flat(body.position);
        if let Some((since, _)) = player.downed {
            if tick < since + ticks(rules.down_seconds) {
                continue;
            }
            player.downed = None;
            player.safe_until = tick + ticks(rules.grace_seconds);
            let mut yaw = body.yaw;
            if let Some(boat) = aboard.and_then(|a| boats.iter().find(|boat| boat.id == a.boat)) {
                yaw = boat.heading();
            } else if let Some((place, look)) = player.refuge {
                // Something may have fallen there meanwhile.
                let free = bay.push_out(flat(place), 0.4, place.y + 0.5, place.y + 1.75);
                let ground = bay.ground(free, place.y, 0.6);
                body.position = Vec3::new(free.x, ground, free.y);
                body.velocity = Vec3::ZERO;
                yaw = look;
            }
            body.yaw = yaw;
            respite = true;
            events.0.push(SimEvent::Recovered(id, yaw));
            continue;
        }
        let cause = if let Some(aboard) = aboard {
            (lost.iter())
                .find(|(boat, _)| *boat == aboard.boat)
                .map(|(_, cause)| *cause)
        } else if tick < player.safe_until || !fights(act.act) {
            None
        } else if wild && !player.holds() && frame.height(at) - body.position.y > DROWN {
            Some(Cause::Swept)
        } else {
            danger(at, 0.0)
        };
        if let Some(cause) = cause {
            player.downed = Some((tick, cause));
            player.seat = None;
            player.post = None;
            player.offer = None;
            angler.rod = Rod::Idle;
            body.velocity = Vec3::ZERO;
            events.0.push(SimEvent::Downed(id, cause));
            continue;
        }
        let reach = if aboard.is_some() {
            ARRIVAL.1
        } else {
            ARRIVAL.0
        };
        arrived |= at.distance(LIGHTHOUSE) < reach;
        if aboard.is_none() {
            let far = (player.refuge)
                .is_none_or(|(place, _)| flat(place).distance(at) > rules.refuge_every);
            let dry = body.position.y > 1.0 && body.velocity.y == 0.0;
            if far && (dry && !threatened(at, &bay, &havoc, creature) || player.refuge.is_none()) {
                player.refuge = Some((body.position, body.yaw));
            }
        }
    }
    if arrived && act.act == Act::Devastation {
        events.0.push(act.begin(Act::Counterattack, tick));
        // The one it did not look at has reached the light. A moment to breathe.
        havoc.next_attack = tick + ticks(config.riposte.truce_seconds);
    }
    // It looks elsewhere for a while: nobody falls twice in a row without a chance.
    if respite && havoc.next_attack > 0 {
        let calm = tick + ticks(rules.grace_seconds + 1.0);
        havoc.next_attack = havoc.next_attack.max(calm);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever falls, one can still go through every street.
    #[test]
    fn ruins_leave_a_way_through() {
        let whole = Bay::new();
        for building in Havoc::new(&whole).buildings {
            let solid = whole.solids[usize::from(building.solid)];
            for towards in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
                let building = Building {
                    towards,
                    ..building
                };
                let mut bay = Bay::new();
                building.settle(&mut bay);
                let zone = building.zone(&solid);
                // Some line across the rubble is free, from one side to the other.
                let side = towards.perp();
                let wide = zone.half.dot(side.abs()) + 2.0;
                let free = (-20..=20).any(|i| {
                    let lane = zone.center + towards * (i as f32 * 0.35);
                    (-40..=40).all(|j| {
                        let at = lane + side * (wide * j as f32 / 40.0);
                        bay.push_out(at, 0.35, 2.6, 4.0) == at
                    })
                });
                assert!(free, "building {} towards {towards}", building.solid);
            }
        }
    }

    #[test]
    fn stones_start_and_land_where_they_should() {
        let chunk = Chunk {
            from: Vec3::new(0.0, 6.0, 0.0),
            to: Vec3::new(90.0, 2.0, 40.0),
            start_tick: 100,
            end_tick: 280,
            radius: 2.0,
            until_tick: 280,
            seed: 1,
        };
        assert!(chunk.at(100.0).distance(chunk.from) < 1e-3);
        assert!(chunk.at(280.0).distance(chunk.to) < 1e-3);
        assert!(chunk.at(190.0).y > 10.0);
        assert!(!chunk.floats());
    }
}
