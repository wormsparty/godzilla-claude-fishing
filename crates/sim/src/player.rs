use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use bevy_math::{Vec2, Vec3, ops};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

use crate::{
    Bay, BoatId, Buttons, PlayerCommand, PlayerId, SimConfig, SimEvent, TICK_SECONDS,
    bay::{WADING, around},
    boat::{Boat, SEATS},
    world::Events,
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

#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct Player {
    pub id: PlayerId,
    pub held: Buttons,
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

/// Boards the closest boat, or leaves it where there is ground to stand on.
pub(crate) fn interact(
    mut entities: bevy_ecs::system::Commands,
    commands: Res<Commands>,
    config: Res<SimConfig>,
    bay: Res<Bay>,
    mut events: ResMut<Events>,
    boats: Query<&Boat>,
    mut players: Query<(Entity, &mut Player, &mut Body, Option<&Aboard>)>,
) {
    let mut taken: Vec<Aboard> = players
        .iter()
        .filter_map(|(.., aboard)| aboard.copied())
        .collect();
    // Seats and events must not depend on entity order.
    let mut order: Vec<_> = players.iter().map(|(e, p, ..)| (p.id, e)).collect();
    order.sort_by_key(|(id, _)| *id);
    let reach = config.boat.reach;

    for (id, entity) in order {
        let Ok((_, mut player, mut body, aboard)) = players.get_mut(entity) else {
            continue;
        };
        let Some(command) = commands.0.get(&id) else {
            continue;
        };
        let pressed =
            command.buttons.contains(Buttons::INTERACT) && !player.held.contains(Buttons::INTERACT);
        player.held = command.buttons;
        if !pressed {
            continue;
        }
        if let Some(aboard) = aboard {
            let Some(boat) = boats.iter().find(|boat| boat.id == aboard.boat) else {
                continue;
            };
            let Some(landing) = landing(&bay, boat, command.yaw, reach) else {
                continue;
            };
            taken.retain(|other| other != aboard);
            entities.entity(entity).remove::<Aboard>();
            body.position = landing;
            body.velocity = Vec3::ZERO;
            events.0.push(SimEvent::Landed(id, boat.id));
            continue;
        }
        let closest = boats
            .iter()
            .map(|boat| (boat, boat_distance(boat, body.position)))
            .filter(|(_, distance)| *distance < reach)
            .min_by(|(a, x), (b, y)| x.total_cmp(y).then(a.id.cmp(&b.id)));
        if let Some((boat, _)) = closest {
            let free = (0..SEATS.len() as u8)
                .map(|seat| Aboard {
                    boat: boat.id,
                    seat,
                })
                .find(|seat| !taken.contains(seat));
            if let Some(seat) = free {
                taken.push(seat);
                entities.entity(entity).insert(seat);
                events.0.push(SimEvent::Boarded(id, boat.id));
                continue;
            }
        }
        events.0.push(SimEvent::Interacted(id));
    }
}

/// Horizontal distance to the centre line of the hull.
fn boat_distance(boat: &Boat, from: Vec3) -> f32 {
    let local = boat.rotation.inverse() * (from - boat.position);
    let along = local.z.clamp(-2.2, 2.2);
    Vec2::new(local.x, local.z - along).length()
}

/// Closest place to stand, preferring where the player looks.
fn landing(bay: &Bay, boat: &Boat, yaw: f32, reach: f32) -> Option<Vec3> {
    let (sin, cos) = ops::sin_cos(yaw);
    let look = Vec2::new(-sin, -cos);
    let center = boat.flat();
    [0.45, 0.6, 0.75, 0.9, 1.05, 1.2]
        .into_iter()
        .flat_map(|share| around(center, reach * share, 24))
        .filter_map(|at| {
            let ground = bay.ground(at, boat.position.y + 1.8, 0.0);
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
    mut players: Query<(&Player, &mut Body), Without<Aboard>>,
) {
    let config = &config.player;
    for (player, mut body) in &mut players {
        let command = commands.0.get(&player.id).copied().unwrap_or_default();
        let speed = if command.buttons.contains(Buttons::RUN) {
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
        let velocity = Vec2::new(body.velocity.x, body.velocity.z);
        let velocity = velocity + (wanted - velocity) * blend;
        let from = Vec2::new(body.position.x, body.position.z);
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

        if wanted.length_squared() > 1e-4 {
            let target = ops::atan2(-wanted.x, -wanted.y);
            let max_turn = config.turn_speed * TICK_SECONDS;
            let turn = wrap_angle(target - body.yaw).clamp(-max_turn, max_turn);
            body.yaw = wrap_angle(body.yaw + turn);
        }
    }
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
pub(crate) fn ride(boats: Query<&Boat>, mut players: Query<(&Aboard, &mut Body)>) {
    for (aboard, mut body) in &mut players {
        if let Some(boat) = boats.iter().find(|boat| boat.id == aboard.boat) {
            let seat = SEATS[usize::from(aboard.seat) % SEATS.len()];
            body.position = boat.position + boat.rotation * seat;
            body.velocity = boat.velocity;
            body.yaw = boat.heading();
        }
    }
}

pub(crate) fn wrap_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}
