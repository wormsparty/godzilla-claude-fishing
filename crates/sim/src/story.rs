//! Leads the game from one act to the next: calm, omens, emergence.
//!
//! Everything is told by the world, never by words: the sea withdraws, a light leaves the bay, the
//! line is taken, then silence. What comes next is the creature's own business.

use bevy_ecs::{prelude::*, system::Commands};
use bevy_math::{Vec2, ops};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

use crate::{
    Act, ActState, Bay, Creature, Mood, Rod, SeaState, Shock, SimConfig, SimEvent, TICK_RATE,
    bay::DEEP,
    fishing::{Angler, Notebook},
    player::Player,
    world::{Events, Tick},
};

/// Seconds before the sea begins to withdraw, then to come back.
const EBB_AFTER: f32 = 10.0;
const RETURN_AFTER: f32 = 3.0;
const RETURN_SECONDS: f32 = 13.0;
/// The glow swells, then leaves for the open sea. In seconds.
const SWELL_SECONDS: f32 = 16.0;
const LEAVE_SECONDS: f32 = 42.0;
/// A catch is never interrupted, but the story does not wait forever, in seconds.
const PATIENCE: f32 = 40.0;
/// Way of the light once everything is over, and how long it takes, in seconds.
const LAIR: (Vec2, Vec2) = (Vec2::new(44.0, -8.0), Vec2::new(-46.0, -190.0));
const HOME_SECONDS: f32 = 70.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoryConfig {
    /// Catches that lead to the omens, once the shortest calm is over.
    pub catches: u32,
    /// Shortest and longest calm, in seconds.
    pub calm: (f32, f32),
    /// Shortest and longest omens, in seconds: between both, as soon as a line is in the water.
    pub omens: (f32, f32),
    /// How far the sea goes down, in metres, and for how long, in seconds.
    pub ebb: f32,
    pub ebb_seconds: f32,
    /// How long something pulls on the line before taking it, in seconds.
    pub snag_seconds: f32,
    pub silence_seconds: f32,
    pub rise_seconds: f32,
    /// Height of the wave raised by the creature as it comes out, in metres.
    pub rise_wave: f32,
    /// From the beginning of the first cry to the first beat of the music, in seconds.
    pub drop_after: f32,
}

/// Great moments already reached.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Story {
    /// The line is gone, everything is silent.
    pub hush_tick: Option<u64>,
    pub rise_tick: Option<u64>,
    /// First beat of the music of danger. Everything that follows keeps its time.
    pub drop_tick: Option<u64>,
    /// The depot begins to burn, then takes the creature away.
    pub burn_tick: Option<u64>,
    pub blast_tick: Option<u64>,
    /// Nothing is left but the sea.
    pub over_tick: Option<u64>,
}

/// Light under the surface. Followed by the fish, and by those who look at the water.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    pub at: Vec2,
    /// Radius, in metres.
    pub reach: f32,
    /// 0 to 1.
    pub strength: f32,
}

pub(crate) fn ticks(seconds: f32) -> u64 {
    (seconds * TICK_RATE as f32).round() as u64
}

fn seconds(since: u64, tick: f64) -> f32 {
    ((tick - since as f64) / f64::from(TICK_RATE)).max(0.0) as f32
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where the light wanders while nothing happens.
pub(crate) fn wander(tick: f64) -> Vec2 {
    let t = (tick / f64::from(TICK_RATE) / 420.0).fract() as f32 * TAU;
    Vec2::new(
        -22.0 + 42.0 * ops::sin(t + 3.6),
        -22.0 + 34.0 * ops::sin(2.0 * t + 0.4),
    )
}

/// The light at a given time. It is gone once the creature rises.
pub fn glow(act: ActState, story: &Story, tick: f64) -> Option<Glow> {
    let breath = 0.5 + 0.5 * ops::sin((tick / f64::from(TICK_RATE) / 13.0).fract() as f32 * TAU);
    let deep = Vec2::new(DEEP.x, DEEP.z);
    let t = seconds(act.since_tick, tick);
    match act.act {
        Act::Calm => Some(Glow {
            at: wander(tick),
            reach: 7.0 + 2.5 * breath,
            strength: 0.15 + 0.85 * breath,
        }),
        Act::Omens => {
            let swollen = smooth(t / SWELL_SECONDS);
            // Past the pier, through the mouth of the bay, towards what it belongs to.
            let path = [
                wander(act.since_tick as f64),
                Vec2::new(-58.0, 6.0),
                Vec2::new(-28.0, -165.0),
                deep,
            ];
            let way = smooth((t - SWELL_SECONDS) / LEAVE_SECONDS) * 3.0;
            let leg = (way as usize).min(2);
            let point = |i: isize| path[(leg as isize + i).clamp(0, 3) as usize];
            Some(Glow {
                at: curve([point(-1), point(0), point(1), point(2)], way - leg as f32),
                reach: 7.0 + 2.5 * breath * (1.0 - swollen) + 17.0 * swollen,
                strength: (0.15 + 0.85 * breath).max(swollen),
            })
        }
        Act::Emergence if story.rise_tick.is_none() => Some(Glow {
            at: deep,
            reach: 24.0 + 2.0 * t,
            strength: 1.0,
        }),
        // It goes back where it came from.
        Act::Exit => {
            let t = seconds(story.over_tick?, tick);
            let way = smooth(t / HOME_SECONDS);
            Some(Glow {
                at: LAIR.0.lerp(LAIR.1, way),
                reach: 12.0 + 4.0 * breath,
                strength: smooth(t / 6.0) * (0.35 + 0.65 * breath),
            })
        }
        _ => None,
    }
}

/// Catmull-Rom: passes through the two points in the middle.
fn curve([a, b, c, d]: [Vec2; 4], t: f32) -> Vec2 {
    let (t2, t3) = (t * t, t * t * t);
    (b * 2.0
        + (c - a) * t
        + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t2
        + (b * 3.0 - a - c * 3.0 + d) * t3)
        * 0.5
}

/// Mean level of the sea, in metres.
pub(crate) fn level(config: &StoryConfig, act: ActState, story: &Story, tick: u64) -> f32 {
    let out = match (act.act, story.rise_tick) {
        (Act::Omens, _) => {
            let t = seconds(act.since_tick, tick as f64);
            smooth((t - EBB_AFTER) / config.ebb_seconds)
        }
        (Act::Emergence, None) => 1.0,
        (Act::Emergence, Some(rise)) => {
            1.0 - smooth((seconds(rise, tick as f64) - RETURN_AFTER) / RETURN_SECONDS)
        }
        _ => 0.0,
    };
    -config.ebb * out
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn direct(
    mut commands: Commands,
    tick: Res<Tick>,
    config: Res<SimConfig>,
    bay: Res<Bay>,
    notebook: Res<Notebook>,
    creature: Option<Res<Creature>>,
    mut act: ResMut<ActState>,
    mut story: ResMut<Story>,
    mut sea: ResMut<SeaState>,
    mut events: ResMut<Events>,
    mut anglers: Query<(&Player, &mut Angler)>,
) {
    let rules = &config.story;
    let tick = tick.0;
    let since = seconds(act.since_tick, tick as f64);
    match act.act {
        Act::Calm => {
            let (shortest, longest) = rules.calm;
            let satisfied = notebook.0.len() >= rules.catches as usize && since >= shortest;
            let busy = anglers
                .iter()
                .any(|(_, angler)| matches!(angler.rod, Rod::Fighting(_) | Rod::Showing { .. }));
            if ((satisfied || since >= longest) && !busy) || since >= longest + PATIENCE {
                events.0.push(act.begin(Act::Omens, tick));
            }
        }
        Act::Omens => {
            let (shortest, longest) = rules.omens;
            let fishing = anglers
                .iter()
                .any(|(_, angler)| angler.rod.float().is_some());
            if (since >= shortest && fishing) || since >= longest {
                events.0.push(act.begin(Act::Emergence, tick));
                // At once: the line must not be brought in meanwhile.
                snag(&mut anglers);
            }
        }
        Act::Emergence => {
            let hush = act.since_tick + ticks(rules.snag_seconds);
            let rise = hush + ticks(rules.silence_seconds);
            if tick < hush {
                snag(&mut anglers);
            } else if story.hush_tick.is_none() {
                story.hush_tick = Some(tick);
                // Events must not depend on the order of entities.
                let mut taken: Vec<_> = anglers
                    .iter_mut()
                    .filter(|(_, angler)| angler.rod.float().is_some())
                    .map(|(player, mut angler)| {
                        angler.rod = Rod::Idle;
                        player.id
                    })
                    .collect();
                taken.sort();
                events.0.extend(taken.into_iter().map(SimEvent::LineTaken));
                events.0.push(SimEvent::Hushed);
            }
            if tick >= rise && story.rise_tick.is_none() {
                story.rise_tick = Some(tick);
                commands.insert_resource(Creature::rising(&bay, tick, ticks(rules.rise_seconds)));
                events.0.push(SimEvent::Rose(DEEP));
            }
            if let Some(rise) = story.rise_tick {
                // The sea swells above it, then is torn when the shoulders come out.
                for (at, share) in [(0.5, 0.45), (0.42 * rules.rise_seconds, 1.0)] {
                    if tick == rise + ticks(at) {
                        sea.strike(Shock {
                            origin: Vec2::new(DEEP.x, DEEP.z),
                            start_tick: tick,
                            amplitude: rules.rise_wave * share,
                            speed: config.creature.wave_speed,
                        });
                    }
                }
            }
            if let Some(creature) = &creature
                && creature.mood == Mood::Crying
                && story.drop_tick.is_none()
                && tick >= creature.since_tick + ticks(rules.drop_after)
            {
                story.drop_tick = Some(tick);
                events.0.push(SimEvent::Unleashed);
            }
            // The sky has been torn: it sets off for the town.
            if story.drop_tick.is_some()
                && creature.is_some_and(|creature| creature.mood == Mood::Walking)
            {
                events.0.push(act.begin(Act::Devastation, tick));
            }
        }
        _ => {}
    }
    sea.level = level(rules, *act, &story, tick);
}

/// Holds every line that is in the water.
fn snag(anglers: &mut Query<(&Player, &mut Angler)>) {
    for (_, mut angler) in anglers {
        if let Some(at) = angler.rod.float()
            && !matches!(angler.rod, Rod::Snagged { .. })
        {
            angler.rod = Rod::Snagged { at, tension: 0.3 };
        }
    }
}
