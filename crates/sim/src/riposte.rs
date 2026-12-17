//! Last two acts: three harpoon winches, a creature hauled towards the fuel depot, then fire.
//!
//! It is the fishing of the first act, the other way round: hook it, give line when it pulls,
//! reel in when it tires. Each winch holds it once its cable is in; the third one holds it above
//! the tanks. When everyone is far along the breakwater, its own fire does the rest.

use bevy_ecs::{prelude::*, system::Commands as Spawner};
use bevy_math::{Quat, Vec2, Vec3, ops};
use serde::{Deserialize, Serialize};

use crate::{
    Act, ActState, Bay, Buttons, Creature, Havoc, Mood, PlayerId, SeaState, Shock, SimConfig,
    SimEvent, SimRng, Story, TICK_SECONDS,
    bay::{DEPOT, TANKS},
    creature::{Rake, beat_after, beat_tick, next_bar},
    fishing::Angler,
    player::{Body, Commands, Player, wrap_angle},
    story::ticks,
    world::{Events, Tick},
};

/// Harpoon winches of the bay, in the order in which they are used.
pub const WINCHES: usize = 3;
/// Height of the barrel above the floor, and its length from the axis, in metres.
pub const BARREL: (f32, f32) = (1.32, 1.5);
/// Where the cables bring it: out of the town, across the bay, above the depot.
const STOPS: [Vec2; WINCHES] = [
    Vec2::new(0.0, -50.0),
    Vec2::new(45.0, -45.0),
    Vec2::new(62.0, 44.0),
];
/// How far a barrel turns on each side, and its elevation, in radians.
const ARC: f32 = 1.6;
const ELEVATION: (f32, f32) = (-0.12, 0.75);
/// rad/s
const TRAVERSE: f32 = 2.2;
/// Distance between the axis of a winch and the one who serves it, in metres.
pub const STAND: f32 = 1.02;
/// Harpoons fall more slowly than stones: one aims at what one sees. In m/s².
const DROP: f32 = 3.0;
/// Trunk of the creature, in its own frame: centre, half sizes. Cables hold on its surface.
const TRUNK: (Vec3, Vec3) = (Vec3::new(0.0, 72.0, 8.0), Vec3::new(23.0, 18.0, 30.0));
/// A harpoon that passes this close, as a share of the trunk, finds something to bite.
const BITE: f32 = 1.4;
/// What the tension tends to: at rest, then added by the winch and by the creature.
const TENSION: (f32, f32, f32) = (0.16, 0.42, 0.46);
/// Above this, the cable suffers.
const LIMIT: f32 = 0.86;
/// Share of the cable lost each second while it pulls, and when nobody holds the winch.
const LOSS: f32 = 0.016;
/// Once everyone is this far along the breakwater, the depot can burn (z, in metres).
pub const SAFE: f32 = -92.0;
/// Beats between the first fire and each tank, then the last blast.
const BURSTS: [f32; 4] = [0.0, 1.0, 2.0, 4.0];
/// Between two lines of fire around the depot, in seconds.
const FIRES: f32 = 2.6;
/// Lines of fire never come closer to anyone in the last act, in metres.
const CLEAR: f32 = 42.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RiposteConfig {
    /// Speed of a harpoon in m/s, and length of the cable in metres.
    pub speed: f32,
    pub range: f32,
    pub reload_seconds: f32,
    /// Time to bring in a whole cable, if it did not resist.
    pub reel_seconds: f32,
    /// How long it pulls, then how long it tires: shortest and longest, in seconds.
    pub pull: (f32, f32),
    pub rest: (f32, f32),
    /// How long a cable holds above its limit, in seconds.
    pub strain_seconds: f32,
    /// Respite when the act begins, and pauses between attacks compared to the fourth act.
    pub truce_seconds: f32,
    pub patience: f32,
    /// How long it takes to go down, and how long before the end title, in seconds.
    pub sink_seconds: f32,
    pub after_seconds: f32,
    /// Height of the wave of the last blast, in metres.
    pub blast_wave: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Cable {
    #[default]
    Idle,
    Flying {
        from: Vec3,
        velocity: Vec3,
        start_tick: u64,
    },
    Hooked {
        /// Where it holds, in the frame of the creature.
        hold: Vec3,
        /// 0 to 1.
        reeled: f32,
        /// 1 is about to break.
        tension: f32,
        /// Seconds spent above the limit.
        strain: f32,
        pulling: bool,
        until_tick: u64,
        /// Someone is winding it.
        winding: bool,
    },
    Anchored {
        hold: Vec3,
        since_tick: u64,
    },
    /// Torn away by the last blast.
    Gone,
}

impl Cable {
    /// Where a harpoon is in the air.
    pub fn flight(&self, tick: f64) -> Option<(Vec3, Vec3)> {
        let Cable::Flying {
            from,
            velocity,
            start_tick,
        } = *self
        else {
            return None;
        };
        let t = (tick - start_tick as f64).max(0.0) as f32 * TICK_SECONDS;
        let fall = Vec3::NEG_Y * DROP * t;
        Some((from + (velocity + fall * 0.5) * t, velocity + fall))
    }

    pub fn hold(&self) -> Option<Vec3> {
        match *self {
            Cable::Hooked { hold, .. } | Cable::Anchored { hold, .. } => Some(hold),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Winch {
    /// Where the barrel points.
    pub yaw: f32,
    pub pitch: f32,
    pub gunner: Option<PlayerId>,
    /// A harpoon is in place from this tick on.
    pub ready_tick: u64,
    pub cable: Cable,
}

impl Winch {
    pub fn direction(&self) -> Vec3 {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch) * Vec3::NEG_Z
    }

    /// End of the barrel, for a winch whose foot is there.
    pub fn muzzle(&self, foot: Vec3) -> Vec3 {
        foot + Vec3::Y * BARREL.0 + self.direction() * BARREL.1
    }

    pub fn is_loaded(&self, tick: u64) -> bool {
        self.cable == Cable::Idle && tick >= self.ready_tick
    }
}

#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Riposte {
    pub winches: [Winch; WINCHES],
    /// Where the cable being reeled in found the creature.
    from: Vec2,
    next_fire: u64,
}

impl Riposte {
    pub(crate) fn new(bay: &Bay) -> Self {
        Self {
            winches: std::array::from_fn(|i| Winch {
                yaw: bay.winches[i].1,
                pitch: 0.2,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// Every cable is in: the last act begins.
    pub(crate) fn complete(bay: &Bay) -> Self {
        let mut riposte = Self::new(bay);
        for (i, winch) in riposte.winches.iter_mut().enumerate() {
            let side = [-0.8, 0.2, 0.9][i];
            winch.cable = Cable::Anchored {
                hold: TRUNK.0 + TRUNK.1 * Vec3::new(side, 0.5, -0.3),
                since_tick: 0,
            };
        }
        riposte
    }

    /// The winch to use now, if any is left.
    pub fn next(&self) -> Option<usize> {
        self.winches
            .iter()
            .position(|winch| !matches!(winch.cable, Cable::Anchored { .. } | Cable::Gone))
    }

    pub fn is_hooked(&self) -> bool {
        (self.winches.iter()).any(|winch| matches!(winch.cable, Cable::Hooked { .. }))
    }
}

impl Creature {
    /// Frame of the body: feet at 0, looking towards -Z.
    fn frame(&self) -> (Quat, Vec3) {
        let floor = self.feet.iter().map(|foot| foot.to.y).sum::<f32>() / 4.0;
        (
            Quat::from_rotation_y(self.yaw),
            Vec3::new(self.position.x, floor, self.position.y),
        )
    }

    /// Where a harpoon that passes there would hold, if it bites.
    fn bitten(&self, at: Vec3) -> Option<Vec3> {
        let (turn, foot) = self.frame();
        let away = (turn.inverse() * (at - foot) - TRUNK.0) / TRUNK.1;
        (away.length() < BITE).then(|| TRUNK.0 + TRUNK.1 * away.normalize_or(Vec3::Y))
    }

    /// Middle of what a harpoon can hold.
    pub fn trunk(&self) -> Vec3 {
        let (turn, foot) = self.frame();
        foot + turn * TRUNK.0
    }
}

/// Aims, shoots and winds. One can leave a winch at any time: the cable stays, and slips.
#[allow(clippy::too_many_arguments)]
pub(crate) fn serve(
    tick: Res<Tick>,
    act: Res<ActState>,
    config: Res<SimConfig>,
    bay: Res<Bay>,
    commands: Res<Commands>,
    creature: Option<Res<Creature>>,
    mut riposte: ResMut<Riposte>,
    mut random: ResMut<SimRng>,
    mut events: ResMut<Events>,
    mut players: Query<(&mut Player, &Angler, &mut Body)>,
) {
    let rules = &config.riposte;
    let tick = tick.0;
    let riposte = &mut *riposte;
    for (index, winch) in riposte.winches.iter_mut().enumerate() {
        let (foot, base) = bay.winches[index];
        winch.gunner = None;
        let mut winding = false;
        for (mut player, angler, mut body) in &mut players {
            if player.post != Some(index as u8) {
                continue;
            }
            let done = matches!(winch.cable, Cable::Anchored { .. } | Cable::Gone);
            if act.act != Act::Counterattack || done {
                player.post = None;
                continue;
            }
            winch.gunner = Some(player.id);
            let command = commands.0.get(&player.id).copied().unwrap_or_default();
            let most = TRAVERSE * TICK_SECONDS;
            // Once hooked, the barrel follows the cable by itself.
            let (yaw, pitch) = match (&creature, winch.cable.hold()) {
                (Some(creature), Some(_)) => {
                    let d = creature.trunk() - (foot + Vec3::Y * BARREL.0);
                    let flat = Vec2::new(d.x, d.z).length();
                    (ops::atan2(-d.x, -d.z), ops::atan2(d.y, flat))
                }
                _ => (command.yaw, command.pitch),
            };
            let aside = wrap_angle(yaw - base).clamp(-ARC, ARC);
            let now = wrap_angle(winch.yaw - base);
            winch.yaw = wrap_angle(base + now + (aside - now).clamp(-most, most));
            let pitch = pitch.clamp(ELEVATION.0, ELEVATION.1);
            winch.pitch += (pitch - winch.pitch).clamp(-most, most);

            let back = Quat::from_rotation_y(winch.yaw) * Vec3::Z;
            let place = foot + back * STAND;
            let step = (place - body.position).clamp_length_max(4.5 * TICK_SECONDS);
            body.position += step;
            body.velocity = Vec3::ZERO;
            body.yaw = winch.yaw;

            let held = command.buttons.contains(Buttons::PRIMARY);
            winding = held;
            let pressed = held && !angler.held.contains(Buttons::PRIMARY);
            if pressed && winch.is_loaded(tick) {
                let from = winch.muzzle(foot);
                winch.cable = Cable::Flying {
                    from,
                    velocity: winch.direction() * rules.speed,
                    start_tick: tick,
                };
                events.0.push(SimEvent::Fired(index as u8));
            }
        }

        let flight = winch.cable.flight(tick as f64);
        match &mut winch.cable {
            Cable::Flying { from, .. } => {
                let Some((at, _)) = flight else { continue };
                let bite = creature.as_ref().and_then(|creature| creature.bitten(at));
                let flat = Vec2::new(at.x, at.z);
                if let (Some(hold), Some(creature)) = (bite, &creature) {
                    riposte.from = creature.leash.unwrap_or(creature.position);
                    winch.cable = Cable::Hooked {
                        hold,
                        reeled: 0.0,
                        tension: 0.5,
                        strain: 0.0,
                        pulling: false,
                        until_tick: tick + ticks(random.range(rules.rest.0, rules.rest.1)),
                        winding: false,
                    };
                    events.0.push(SimEvent::Harpooned(index as u8));
                } else if at.y < bay.terrain(flat).max(0.0) || at.distance(*from) > rules.range {
                    winch.cable = Cable::Idle;
                    winch.ready_tick = tick + ticks(rules.reload_seconds);
                    events.0.push(SimEvent::HarpoonLost(at));
                }
            }
            Cable::Hooked {
                hold,
                reeled,
                tension,
                strain,
                pulling,
                until_tick,
                winding: shown,
            } => {
                *shown = winding;
                if tick >= *until_tick {
                    *pulling = !*pulling;
                    let (least, most) = if *pulling { rules.pull } else { rules.rest };
                    *until_tick = tick + ticks(random.range(least, most));
                    if *pulling {
                        events.0.push(SimEvent::Pulled(index as u8));
                    }
                }
                let wanted = TENSION.0
                    + if winding { TENSION.1 } else { 0.0 }
                    + if *pulling { TENSION.2 } else { 0.0 };
                *tension += (wanted - *tension) * (2.6 * TICK_SECONDS);
                *strain = if *tension > LIMIT {
                    *strain + TICK_SECONDS
                } else {
                    (*strain - 0.8 * TICK_SECONDS).max(0.0)
                };
                let change = match (winding, *pulling) {
                    (true, false) => 1.0 / rules.reel_seconds,
                    (true, true) => 0.15 / rules.reel_seconds,
                    (false, true) => -LOSS,
                    (false, false) => -0.3 * LOSS,
                };
                *reeled = (*reeled + change * TICK_SECONDS).clamp(0.0, 1.0);
                if *strain > rules.strain_seconds {
                    winch.cable = Cable::Idle;
                    winch.ready_tick = tick + ticks(rules.reload_seconds);
                    events.0.push(SimEvent::CableBroke(index as u8));
                } else if *reeled >= 1.0 {
                    winch.cable = Cable::Anchored {
                        hold: *hold,
                        since_tick: tick,
                    };
                    events.0.push(SimEvent::Anchored(index as u8));
                }
            }
            _ => {}
        }
    }
}

fn flat(at: Vec3) -> Vec2 {
    Vec2::new(at.x, at.z)
}

/// Leads the creature to the depot, then everything to its end.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lead(
    mut spawner: Spawner,
    tick: Res<Tick>,
    config: Res<SimConfig>,
    bay: Res<Bay>,
    creature: Option<ResMut<Creature>>,
    mut act: ResMut<ActState>,
    mut story: ResMut<Story>,
    mut riposte: ResMut<Riposte>,
    mut havoc: ResMut<Havoc>,
    mut sea: ResMut<SeaState>,
    mut random: ResMut<SimRng>,
    mut events: ResMut<Events>,
    players: Query<(&Player, &Body)>,
) {
    if act.act < Act::Counterattack {
        return;
    }
    let rules = &config.riposte;
    let tick = tick.0;
    if let Some(blast) = story.blast_tick {
        let sunk = blast + ticks(rules.sink_seconds);
        if tick == sunk {
            spawner.remove_resource::<Creature>();
        }
        if tick == sunk + ticks(rules.after_seconds) {
            story.over_tick = Some(tick);
            events.0.push(SimEvent::Ended);
        }
        return;
    }
    let Some(mut creature) = creature else { return };
    let drop = story.drop_tick.unwrap_or(0);

    // Hauled, little by little.
    let next = riposte.next();
    if let Some(index) = next
        && let Cable::Hooked { reeled, .. } = riposte.winches[index].cable
    {
        creature.leash = Some(riposte.from.lerp(STOPS[index], reeled));
    } else if next.is_none() {
        creature.leash = Some(STOPS[WINCHES - 1]);
    }
    let struggle = match next.map(|index| riposte.winches[index].cable) {
        None => 0.75,
        Some(Cable::Hooked { pulling: true, .. }) => 1.0,
        Some(Cable::Hooked { .. }) => 0.3,
        _ => 0.0,
    };
    creature.struggle += (struggle - creature.struggle) * (1.8 * TICK_SECONDS);

    // For the first time, it looks at someone.
    let mut crowd: Vec<_> = (players.iter())
        .map(|(player, body)| (player.id, flat(body.position)))
        .collect();
    crowd.sort_by_key(|(id, _)| *id);
    let at = creature.position;
    creature.sight = if act.act == Act::Exit {
        Some(DEPOT.0)
    } else {
        (crowd.iter().map(|(_, place)| *place))
            .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
    };

    if act.act == Act::Counterattack {
        if next.is_none() {
            riposte.next_fire = tick + ticks(1.5);
            events.0.push(act.begin(Act::Exit, tick));
        }
        return;
    }

    let Some(burn) = story.burn_tick else {
        // It throws its light everywhere, and the fuel runs on the ground.
        if tick >= riposte.next_fire {
            riposte.next_fire = tick + ticks(FIRES * random.range(0.8, 1.2));
            let middle = DEPOT.0 + Vec2::new(random.range(-46.0, 26.0), random.range(-34.0, 46.0));
            let along = Vec2::from_angle(random.range(0.0, 3.1)) * random.range(12.0, 22.0);
            let start_tick = beat_after(drop, tick + ticks(config.havoc.warning * 0.6));
            if crowd
                .iter()
                .all(|(_, place)| place.distance(middle) > CLEAR)
            {
                creature.rakes.push(Rake {
                    horn: (random.next_u64() % 6) as u8,
                    from: middle - along,
                    to: middle + along,
                    mark_tick: tick,
                    start_tick,
                    end_tick: start_tick + ticks(config.havoc.rake_seconds),
                });
            }
        }
        if crowd.iter().all(|(_, place)| place.y < SAFE) {
            story.burn_tick = Some(next_bar(drop, tick + ticks(0.6)));
        }
        return;
    };
    for (index, beats) in BURSTS.into_iter().enumerate() {
        if tick != beat_tick(burn, f64::from(beats)) {
            continue;
        }
        let Some(tank) = TANKS.get(index) else {
            // The last one takes everything.
            let at = Vec3::new(DEPOT.0.x, 6.0, DEPOT.0.y);
            events.0.push(SimEvent::Burst { at, great: true });
            story.blast_tick = Some(tick);
            creature.sink(tick, rules.sink_seconds);
            for winch in &mut riposte.winches {
                winch.cable = Cable::Gone;
            }
            sea.strike(Shock {
                origin: creature.position,
                start_tick: tick,
                amplitude: rules.blast_wave,
                speed: config.creature.wave_speed,
            });
            events.0.extend(havoc.shake(&bay, DEPOT.0, 4, tick));
            continue;
        };
        let at = Vec3::new(tank.x, 8.0, tank.y);
        events.0.push(SimEvent::Burst { at, great: false });
    }
}

/// Tanks of the depot that have already exploded, in the order of [`TANKS`].
pub fn burst_tanks(story: &Story, tick: u64) -> usize {
    let Some(burn) = story.burn_tick else {
        return 0;
    };
    (BURSTS[..3].iter())
        .filter(|beats| tick >= beat_tick(burn, f64::from(**beats)))
        .count()
}

impl Creature {
    /// At the end of the cables, before the last act.
    pub(crate) fn bound(bay: &Bay, tick: u64) -> Self {
        let mut creature = Self::arrived(bay, tick);
        creature.settle(bay, tick, STOPS[WINCHES - 1], DEPOT.0);
        creature.leash = Some(STOPS[WINCHES - 1]);
        creature
    }

    fn sink(&mut self, tick: u64, seconds: f32) {
        self.mood = Mood::Sinking;
        self.since_tick = tick;
        self.until_tick = tick + ticks(seconds);
        self.rakes.clear();
        self.lances.clear();
        self.striker = None;
    }
}
