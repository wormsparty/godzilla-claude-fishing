use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use bevy_math::{Vec2, Vec3, ops};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

use crate::{
    Act, ActState, Bay, BoatId, Buttons, Cause, PlayerCommand, PlayerId, Riposte, Rod, SeaState,
    SimConfig, SimEvent, TICK_SECONDS,
    bay::{WADING, around},
    boat::{Boat, SEATS},
    fishing::Angler,
    world::{Events, Tick},
};

const RADIUS: f32 = 0.3;
const HEIGHT: f32 = 1.75;
/// Highest step climbed without a jump, in metres.
const STEP: f32 = 0.5;
/// m/s
const CLIMB_SPEED: f32 = 3.5;
/// Steepest natural slope one can climb: rise over run.
const SLOPE: f32 = 0.85;
const GRAVITY: f32 = 9.81;
/// How hard a wave takes those it reaches, in m/s² for each metre of water.
const CURRENT: f32 = 24.0;
/// Standing still for so long, one holds on when a wave passes over. In seconds.
const HOLD: f32 = 0.3;
/// From how far one can sit, pour coffee or tune the radio, in metres.
const ARM: f32 = 1.9;
/// The same for a winch, from any side.
const GRASP: f32 = 2.6;
/// Largest angle between the look and the thing to use, in radians.
const GLANCE: f32 = 1.1;
/// Seconds a cup of coffee lasts.
const CUP: f32 = 7.0;
/// Tranquillity brought by a cup of coffee.
const COMFORT: f32 = 0.15;
/// Stations of the radio, silence included.
pub const STATIONS: u8 = 4;
/// Looking for a landing place is slow: ticks between two searches.
const OFFER_EVERY: u64 = 8;

#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct Player {
    pub id: PlayerId,
    pub held: Buttons,
    /// Place on the bench of the pier.
    pub seat: Option<u8>,
    /// Harpoon winch one serves.
    pub post: Option<u8>,
    /// Seconds before the cup is put down.
    pub sip: f32,
    /// What the interaction button would do.
    pub offer: Option<Offer>,
    /// Since when, and why, one is down.
    pub downed: Option<(u64, Cause)>,
    /// Nothing hurts before this tick.
    pub safe_until: u64,
    /// Seconds without taking a step.
    pub still: f32,
    /// Last safe place, and where one was looking.
    pub refuge: Option<(Vec3, f32)>,
}

impl Player {
    /// Feet apart, holding on: waves pass.
    pub fn holds(&self) -> bool {
        self.still > HOLD
    }
}

/// Station of the radio on the pier; 0 is silence.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub(crate) struct Radio(pub u8);

/// What the interaction button does here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Offer {
    Board(BoatId),
    Land,
    Sit(u8),
    Stand,
    Radio,
    Coffee,
    /// Serve a harpoon winch, or leave it.
    Winch(u8),
    Leave,
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct Body {
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw: f32,
}

/// Seat taken in a boat.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Aboard {
    pub boat: BoatId,
    /// Index in [`SEATS`]. Whoever has seat 0 drives.
    pub seat: u8,
}

/// Latest command of each player. A player whose command is missing keeps the previous one.
#[derive(Resource, Default)]
pub(crate) struct Commands(pub BTreeMap<PlayerId, PlayerCommand>);

/// Seats already taken, in boats and on the bench.
struct Taken {
    aboard: Vec<Aboard>,
    bench: Vec<u8>,
}

/// What a player could do now, and where a landing would lead.
#[allow(clippy::too_many_arguments)]
fn offer(
    bay: &Bay,
    boats: &Query<&Boat>,
    taken: &Taken,
    reach: f32,
    level: f32,
    player: &Player,
    body: &Body,
    aboard: Option<&Aboard>,
    look: f32,
    winch: Option<u8>,
) -> Option<(Offer, Vec3)> {
    if player.post.is_some() {
        return Some((Offer::Leave, body.position));
    }
    if let Some(aboard) = aboard {
        let boat = boats.iter().find(|boat| boat.id == aboard.boat)?;
        return landing(bay, boat, look, reach, level).map(|at| (Offer::Land, at));
    }
    if let Some(index) = winch {
        let (at, _) = bay.winches[usize::from(index)];
        if at.distance(body.position) < GRASP {
            return Some((Offer::Winch(index), at));
        }
    }
    let comforts = &bay.comforts;
    let mut things = vec![
        (Offer::Radio, comforts.radio),
        (Offer::Coffee, comforts.coffee),
    ];
    if player.seat.is_none() {
        for (seat, at) in (0..).zip(comforts.seats) {
            if !taken.bench.contains(&seat) {
                things.push((Offer::Sit(seat), at));
            }
        }
    }
    let seen = things
        .into_iter()
        .filter(|(offer, _)| *offer != Offer::Coffee || player.sip <= 0.0)
        .filter_map(|(offer, at)| {
            let d = Vec2::new(at.x - body.position.x, at.z - body.position.z);
            let angle = wrap_angle(ops::atan2(-d.x, -d.y) - look).abs();
            let near = d.length() < ARM && (at.y - body.position.y).abs() < 1.2;
            (near && angle < GLANCE).then_some((offer, at, angle + d.length() * 0.3))
        })
        .min_by(|(.., a), (.., b)| a.total_cmp(b))
        .map(|(offer, at, _)| (offer, at));
    if seen.is_some() {
        return seen;
    }
    if player.seat.is_some() {
        return Some((Offer::Stand, body.position));
    }
    boats
        .iter()
        .filter(|boat| {
            (0..SEATS.len() as u8).any(|seat| {
                !taken.aboard.contains(&Aboard {
                    boat: boat.id,
                    seat,
                })
            })
        })
        .map(|boat| (boat, boat_distance(boat, body.position)))
        .filter(|(_, distance)| *distance < reach)
        .min_by(|(a, x), (b, y)| x.total_cmp(y).then(a.id.cmp(&b.id)))
        .map(|(boat, _)| (Offer::Board(boat.id), boat.position))
}

/// Uses what is within reach: boat, bench, radio, coffee.
#[allow(clippy::too_many_arguments)]
pub(crate) fn interact(
    mut entities: bevy_ecs::system::Commands,
    tick: Res<Tick>,
    commands: Res<Commands>,
    config: Res<SimConfig>,
    bay: Res<Bay>,
    sea: Res<SeaState>,
    act: Res<ActState>,
    riposte: Res<Riposte>,
    mut radio: ResMut<Radio>,
    mut events: ResMut<Events>,
    boats: Query<&Boat>,
    mut players: Query<(Entity, &mut Player, &mut Body, &mut Angler, Option<&Aboard>)>,
) {
    let mut taken = Taken {
        aboard: players
            .iter()
            .filter_map(|(.., aboard)| aboard.copied())
            .collect(),
        bench: players.iter().filter_map(|(_, p, ..)| p.seat).collect(),
    };
    // Seats and events must not depend on entity order.
    let mut order: Vec<_> = players.iter().map(|(e, p, ..)| (p.id, e)).collect();
    order.sort_by_key(|(id, _)| *id);
    let reach = config.boat.reach;

    for (id, entity) in order {
        let Ok((_, mut player, mut body, mut angler, aboard)) = players.get_mut(entity) else {
            continue;
        };
        player.sip = (player.sip - TICK_SECONDS).max(0.0);
        let Some(command) = commands.0.get(&id) else {
            continue;
        };
        let pressed =
            command.buttons.contains(Buttons::INTERACT) && !player.held.contains(Buttons::INTERACT);
        player.held = command.buttons;

        let was_still = player.still > 0.05;
        player.still = if command.movement.length_squared() > 0.01 {
            0.0
        } else {
            player.still + TICK_SECONDS
        };
        if player.downed.is_some() {
            continue;
        }
        // Both hands are busy. Nobody gets up either: the fish would win.
        if matches!(angler.rod, Rod::Fighting(_) | Rod::Snagged { .. }) {
            player.offer = None;
            continue;
        }
        if player.seat.is_some() && command.movement.length_squared() > 0.1 {
            stand_up(&bay, &mut player, &mut body, &mut taken);
            events.0.push(SimEvent::Stood(id));
        }
        // Whoever arrives running does not leave at once.
        if player.post.is_some() && was_still && player.still == 0.0 {
            player.post = None;
        }
        if !pressed && !tick.0.is_multiple_of(OFFER_EVERY) {
            continue;
        }
        // One at a time, and only once there is something to hold.
        let winch = (riposte.next().filter(|_| act.act == Act::Counterattack))
            .filter(|index| riposte.winches[*index].gunner.is_none())
            .map(|index| index as u8);
        let found = offer(
            &bay,
            &boats,
            &taken,
            reach,
            sea.level,
            &player,
            &body,
            aboard,
            command.yaw,
            winch,
        );
        player.offer = found.map(|(offer, _)| offer);
        if !pressed {
            continue;
        }
        let Some((offer, at)) = found else {
            events.0.push(SimEvent::Interacted(id));
            continue;
        };
        player.offer = None;
        match offer {
            Offer::Land => {
                let Some(aboard) = aboard else { continue };
                taken.aboard.retain(|other| other != aboard);
                entities.entity(entity).remove::<Aboard>();
                body.position = at;
                body.velocity = Vec3::ZERO;
                angler.rod = Rod::Idle;
                events.0.push(SimEvent::Landed(id, aboard.boat));
            }
            Offer::Board(boat) => {
                let free = (0..SEATS.len() as u8)
                    .map(|seat| Aboard { boat, seat })
                    .find(|seat| !taken.aboard.contains(seat));
                let Some(seat) = free else { continue };
                taken.aboard.push(seat);
                entities.entity(entity).insert(seat);
                angler.rod = Rod::Idle;
                events.0.push(SimEvent::Boarded(id, boat));
            }
            Offer::Sit(seat) => {
                taken.bench.push(seat);
                player.seat = Some(seat);
                body.position = at;
                body.velocity = Vec3::ZERO;
                body.yaw = bay.comforts.yaw;
                events.0.push(SimEvent::Sat(id));
            }
            Offer::Stand => {
                stand_up(&bay, &mut player, &mut body, &mut taken);
                events.0.push(SimEvent::Stood(id));
            }
            Offer::Winch(index) => {
                player.post = Some(index);
                body.velocity = Vec3::ZERO;
                angler.rod = Rod::Idle;
                events.0.push(SimEvent::Manned(id, index));
            }
            Offer::Leave => player.post = None,
            Offer::Radio => {
                radio.0 = (radio.0 + 1) % STATIONS;
                events.0.push(SimEvent::RadioTuned(id, radio.0));
            }
            Offer::Coffee => {
                player.sip = CUP;
                angler.calm = (angler.calm + COMFORT).min(1.0);
                events.0.push(SimEvent::Sipped(id));
            }
        }
    }
}

/// One step forward, off the bench.
fn stand_up(bay: &Bay, player: &mut Player, body: &mut Body, taken: &mut Taken) {
    taken.bench.retain(|seat| Some(*seat) != player.seat);
    player.seat = None;
    let (sin, cos) = ops::sin_cos(bay.comforts.yaw);
    body.position += Vec3::new(-sin, 0.0, -cos) * 0.6;
}

/// Horizontal distance to the centre line of the hull.
fn boat_distance(boat: &Boat, from: Vec3) -> f32 {
    let local = boat.rotation.inverse() * (from - boat.position);
    let along = local.z.clamp(-2.2, 2.2);
    Vec2::new(local.x, local.z - along).length()
}

/// Closest place to stand, preferring where the player looks.
fn landing(bay: &Bay, boat: &Boat, yaw: f32, reach: f32, level: f32) -> Option<Vec3> {
    // At low tide, one climbs along the piles.
    let arm = boat.position.y + 1.8 - level.min(0.0);
    let (sin, cos) = ops::sin_cos(yaw);
    let look = Vec2::new(-sin, -cos);
    let center = boat.flat();
    [0.45, 0.6, 0.75, 0.9, 1.05, 1.2]
        .into_iter()
        .flat_map(|share| around(center, reach * share, 24))
        .filter_map(|at| {
            let ground = bay.ground(at, arm, 0.0);
            let position = Vec3::new(at.x, ground, at.y);
            let distance = boat_distance(boat, position);
            let free = bay.push_out(at, RADIUS, ground + STEP, ground + HEIGHT) == at;
            (ground > WADING * 0.5 && free && distance > 1.0 && distance < reach).then(|| {
                let cost = distance - (at - center).normalize_or_zero().dot(look) * 1.2;
                (cost, position)
            })
        })
        .min_by(|(a, _), (b, _)| a.total_cmp(b))
        .map(|(_, position)| position)
}

pub(crate) fn walk(
    commands: Res<Commands>,
    config: Res<SimConfig>,
    bay: Res<Bay>,
    tick: Res<Tick>,
    act: Res<ActState>,
    sea: Res<SeaState>,
    mut players: Query<(&Player, &Angler, &mut Body), Without<Aboard>>,
) {
    let wild = act.act >= Act::Devastation && !sea.shocks.is_empty();
    let frame = wild.then(|| sea.frame(&config.sea, tick.0 as f64));
    let config = &config.player;
    for (player, angler, mut body) in &mut players {
        if player.downed.is_some() || player.post.is_some() {
            continue;
        }
        let command = commands.0.get(&player.id).copied().unwrap_or_default();
        let facing = angler.facing(body.position, command.yaw);
        let max_turn = config.turn_speed * TICK_SECONDS;
        if player.seat.is_some() {
            let target = facing.unwrap_or(bay.comforts.yaw);
            body.yaw =
                wrap_angle(body.yaw + wrap_angle(target - body.yaw).clamp(-max_turn, max_turn));
            continue;
        }
        // Nobody runs with a line in the water.
        let speed = if command.buttons.contains(Buttons::RUN) && angler.rod.is_idle() {
            config.run_speed
        } else {
            config.walk_speed
        };
        let (sin, cos) = ops::sin_cos(command.yaw);
        let Vec2 {
            x: right,
            y: forward,
        } = command.movement;
        let wanted = Vec2::new(right * cos - forward * sin, -right * sin - forward * cos) * speed;

        let blend = (config.acceleration * TICK_SECONDS).min(1.0);
        let from = Vec2::new(body.position.x, body.position.z);
        let now = Vec2::new(body.velocity.x, body.velocity.z);
        // Water up to the knees slows down, and takes away.
        let flood = (frame.as_ref())
            .map(|frame| (frame, frame.height(from) - body.position.y))
            .filter(|(_, depth)| *depth > 0.15);
        let velocity = if let Some((frame, depth)) = flood {
            let depth = depth.min(1.5);
            let grip = if player.holds() { 0.12 } else { 1.0 };
            // What the wave gives is not steered.
            (now + (wanted - now) * blend) * (1.0 - 0.055 * depth)
                + frame.surge(from) * (grip * depth * CURRENT * TICK_SECONDS)
        } else {
            steer(now, wanted, blend)
        };
        let to = stride(&bay, from, body.position.y, velocity * TICK_SECONDS);

        let ground = bay.ground(to, body.position.y, STEP);
        let mut fall = body.velocity.y - GRAVITY * TICK_SECONDS;
        let mut height = body.position.y + fall * TICK_SECONDS;
        if height <= ground {
            height = ground.min(body.position.y + CLIMB_SPEED * TICK_SECONDS);
            fall = 0.0;
        } else if body.velocity.y == 0.0 && body.position.y - ground < 0.12 {
            // Walking downhill is not falling.
            height = ground;
            fall = 0.0;
        }
        let moved = (to - from) / TICK_SECONDS;
        // Being pushed out of a wall must not launch the body.
        let moved = moved.clamp_length_max(velocity.length());
        body.velocity = Vec3::new(moved.x, fall, moved.y);
        body.position = Vec3::new(to.x, height, to.y);

        let heading = (wanted.length_squared() > 1e-4).then(|| ops::atan2(-wanted.x, -wanted.y));
        if let Some(target) = facing.or(heading) {
            let turn = wrap_angle(target - body.yaw).clamp(-max_turn, max_turn);
            body.yaw = wrap_angle(body.yaw + turn);
        }
    }
}

/// Goes from a velocity to another. Turning does not slow down: the speed and the direction
/// change apart, otherwise whoever turns around while running would stop halfway.
fn steer(velocity: Vec2, wanted: Vec2, blend: f32) -> Vec2 {
    let (now, then) = (velocity.length(), wanted.length());
    // Starting, stopping.
    if now < 0.5 || then < 0.01 {
        return velocity + (wanted - velocity) * blend;
    }
    let turn = Vec2::from_angle(velocity.angle_to(wanted) * blend);
    turn.rotate(velocity) * ((now + (then - now) * blend) / now)
}

/// Where a step leads: around walls, along the edges of deep water and steep slopes.
fn stride(bay: &Bay, from: Vec2, feet: f32, step: Vec2) -> Vec2 {
    if step.length_squared() < 1e-10 {
        return from;
    }
    for degrees in [0.0f32, 20.0, -20.0, 40.0, -40.0, 60.0, -60.0, 80.0, -80.0] {
        let (sin, cos) = ops::sin_cos(degrees.to_radians());
        let turned = Vec2::new(step.x * cos - step.y * sin, step.x * sin + step.y * cos) * cos;
        let to = bay.push_out(from + turned, RADIUS, feet + STEP, feet + HEIGHT);
        let to = Bay::inside_land(to);
        let ground = bay.ground(to, feet, STEP);
        let run = (to - from).length();
        let too_steep = ground - bay.ground(from, feet, STEP) > SLOPE * run
            && ground == bay.terrain(to)
            && ground > feet;
        if ground >= WADING && !too_steep {
            return to;
        }
    }
    from
}

/// Those aboard move with their seat.
pub(crate) fn ride(
    commands: Res<Commands>,
    config: Res<SimConfig>,
    boats: Query<&Boat>,
    mut players: Query<(&Player, &Angler, &Aboard, &mut Body)>,
) {
    for (player, angler, aboard, mut body) in &mut players {
        if let Some(boat) = boats.iter().find(|boat| boat.id == aboard.boat) {
            let seat = SEATS[usize::from(aboard.seat) % SEATS.len()];
            body.position = boat.position + boat.rotation * seat;
            body.velocity = boat.velocity;
            let look = commands.0.get(&player.id).map_or(0.0, |c| c.yaw);
            let target = angler
                .facing(body.position, look)
                .unwrap_or_else(|| boat.heading());
            let max_turn = config.player.turn_speed * TICK_SECONDS;
            body.yaw =
                wrap_angle(body.yaw + wrap_angle(target - body.yaw).clamp(-max_turn, max_turn));
        }
    }
}

pub(crate) fn wrap_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}
