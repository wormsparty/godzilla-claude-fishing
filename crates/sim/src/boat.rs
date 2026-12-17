//! Small motor boat: floats on six points of the hull, driven from the stern.

use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec2, Vec3, ops};
use serde::{Deserialize, Serialize};

use crate::{
    Bay, Havoc, PlayerId, SeaState, SimConfig, TICK_SECONDS,
    bay::SEA_LIMIT,
    player::{Aboard, Commands, Player},
    sea::SeaFrame,
    world::Tick,
};

/// Stable boat identifier, shared by every machine of a game.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct BoatId(pub u8);

/// Feet of those aboard, in the boat's frame: -Z is the bow. The first seat holds the tiller.
pub const SEATS: [Vec3; 4] = [
    Vec3::new(0.0, 0.12, 1.45),
    Vec3::new(0.0, 0.12, -0.95),
    Vec3::new(-0.45, 0.12, 0.25),
    Vec3::new(0.45, 0.12, 0.25),
];

/// Bottom of the hull, where buoyancy acts.
const FLOATS: [Vec3; 6] = [
    Vec3::new(-0.55, -DRAUGHT, -2.1),
    Vec3::new(0.55, -DRAUGHT, -2.1),
    Vec3::new(-0.85, -DRAUGHT, 0.0),
    Vec3::new(0.85, -DRAUGHT, 0.0),
    Vec3::new(-0.75, -DRAUGHT, 2.1),
    Vec3::new(0.75, -DRAUGHT, 2.1),
];
/// At rest, the origin of the boat is at the surface.
const DRAUGHT: f32 = 0.26;
const GRAVITY: f32 = 9.81;
/// How hard the slope of a wave turns the hull aside, and rolls it once it is steep enough.
const SWERVE: f32 = 1.6;
const CAPSIZE: f32 = 150.0;
const STEEP: f32 = 0.2;
/// How fast the hull follows the water, in 1/s.
const HEAVE_DAMPING: f32 = 8.0;
/// Squared radii of gyration: pitch, yaw, roll.
const GYRATION: Vec3 = Vec3::new(2.3, 2.4, 0.5);
/// Discs standing for the hull against obstacles: position along z.
const BUMPERS: [f32; 3] = [-1.8, 0.0, 1.8];
const BUMPER_RADIUS: f32 = 0.9;

#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct Boat {
    pub id: BoatId,
    pub position: Vec3,
    pub rotation: Quat,
    pub velocity: Vec3,
    /// rad/s, in world axes.
    pub spin: Vec3,
    /// -1 to 1.
    pub throttle: f32,
    /// Where it was left, when nobody holds the tiller.
    pub mooring: Option<(Vec2, f32)>,
    /// When it capsized or was hit.
    pub lost_tick: Option<u64>,
    /// Waves cannot roll it over before this tick.
    pub safe_until: u64,
    /// Last safe place.
    pub refuge: Option<Vec2>,
}

impl Boat {
    pub fn new(id: BoatId, at: Vec2, yaw: f32) -> Self {
        Self {
            id,
            position: Vec3::new(at.x, 0.0, at.y),
            rotation: Quat::from_rotation_y(yaw),
            velocity: Vec3::ZERO,
            spin: Vec3::ZERO,
            throttle: 0.0,
            mooring: Some((at, yaw)),
            lost_tick: None,
            safe_until: 0,
            refuge: None,
        }
    }

    /// 1 upright, 0 on its side.
    pub fn up(&self) -> f32 {
        (self.rotation * Vec3::Y).y
    }

    /// Puts it back on the water, at rest.
    pub fn right(&mut self, at: Vec2, yaw: f32, level: f32) {
        self.position = Vec3::new(at.x, level, at.y);
        self.rotation = Quat::from_rotation_y(yaw);
        self.velocity = Vec3::ZERO;
        self.spin = Vec3::ZERO;
        self.throttle = 0.0;
        if self.mooring.is_some() {
            self.mooring = Some((at, yaw));
        }
    }

    pub fn flat(&self) -> Vec2 {
        Vec2::new(self.position.x, self.position.z)
    }

    pub fn heading(&self) -> f32 {
        let bow = self.rotation * Vec3::NEG_Z;
        ops::atan2(-bow.x, -bow.z)
    }

    fn advance(
        &mut self,
        config: &SimConfig,
        drive: Option<Vec2>,
        safe: bool,
        before: &SeaFrame,
        now: &SeaFrame,
        bay: &Bay,
    ) {
        let dt = TICK_SECONDS;
        let rules = &config.boat;
        let mut push = Vec3::NEG_Y * GRAVITY;
        let mut twist = Vec3::ZERO;

        // Each point carries its share of the weight when it is at its draught.
        let share = 1.0 / FLOATS.len() as f32;
        let mut wet = 0.0;
        let mut stern_wet = 0.0f32;
        for point in FLOATS {
            let arm = self.rotation * point;
            let at = self.position + arm;
            let flat = Vec2::new(at.x, at.z);
            let surface = now.height(flat);
            let depth = surface - at.y;
            if depth <= 0.0 {
                continue;
            }
            let rise = (surface - before.height(flat)) / dt;
            let speed = self.velocity + self.spin.cross(arm);
            let lift = (GRAVITY / DRAUGHT * depth.min(0.8) - HEAVE_DAMPING * (speed.y - rise))
                .max(-GRAVITY)
                * share;
            push.y += lift;
            twist += arm.cross(Vec3::Y * lift);
            wet += share;
            if point.z > 1.0 {
                stern_wet += 0.5;
            }
        }

        let bow = (self.rotation * Vec3::NEG_Z)
            .with_y(0.0)
            .normalize_or(Vec3::NEG_Z);
        let starboard = Vec3::new(-bow.z, 0.0, bow.x);
        let wanted = drive.unwrap_or_default();
        self.throttle += (wanted.y - self.throttle) * (rules.throttle_rate * dt).min(1.0);
        let thrust = self.throttle
            * rules.thrust
            * if self.throttle < 0.0 {
                rules.reverse
            } else {
                1.0
            };
        let (ahead, aside) = (self.velocity.dot(bow), self.velocity.dot(starboard));
        push += bow * (thrust * stern_wet);
        push -= bow * (ahead * (rules.drag + rules.drag_squared * ahead.abs()) * wet);
        push -= starboard * (aside * rules.keel * wet);

        // A wave pushes back, turns the hull along its crest, and rolls it over from the side.
        let surge = now.surge(self.flat());
        let surge = Vec3::new(surge.x, 0.0, surge.y);
        push += surge * (GRAVITY * 0.7 * wet);
        twist.y += bow.cross(surge).y * SWERVE;
        let side = surge.dot(starboard);
        if !safe {
            twist += bow * ((side.abs() - STEEP).max(0.0).copysign(side) * CAPSIZE);
        }

        // The tiller bites with speed, and a little with the wash of the propeller.
        let bite = (ahead / 4.5).clamp(-0.7, 1.0) + self.throttle * 0.3;
        let turn = -wanted.x * rules.turn_rate * bite;
        twist.y += (turn - self.spin.y) * 2.6 * GYRATION.y * wet;
        // Leans into the turn and lifts the bow when accelerating.
        twist += bow * (-self.spin.y * ahead * 0.22 * wet);
        twist += starboard * (thrust * 0.18 * stern_wet);

        if let Some((at, yaw)) = self.mooring {
            let pull = (at - self.flat()) * 0.6;
            push += Vec3::new(pull.x, 0.0, pull.y) - self.velocity.with_y(0.0) * 0.8;
            twist.y += crate::player::wrap_angle(yaw - self.heading()) * 0.8 * GYRATION.y;
        }
        // The open sea ends with a current that brings back.
        let flat = self.flat();
        let back = flat.clamp(SEA_LIMIT.0, SEA_LIMIT.1) - flat;
        push += Vec3::new(back.x, 0.0, back.y) * 0.4;

        self.velocity += push * dt;
        let local = self.rotation.inverse() * twist / GYRATION;
        self.spin += self.rotation * local * dt;
        self.spin *= 1.0 - 0.6 * dt;
        self.position += self.velocity * dt;
        self.rotation = (Quat::from_scaled_axis(self.spin * dt) * self.rotation).normalize();
        self.collide(bay, now);
    }

    /// Wreckage on the way stops the hull, more or less.
    fn bump(&mut self, at: Vec2, radius: f32) {
        for z in BUMPERS {
            let arm = self.rotation * Vec3::new(0.0, 0.0, z);
            let d = self.flat() + Vec2::new(arm.x, arm.z) - at;
            let gap = radius + BUMPER_RADIUS - d.length();
            if gap > 0.0 {
                let out = d.normalize_or(Vec2::X);
                let out = Vec3::new(out.x, 0.0, out.y);
                self.position += out * gap;
                let speed = self.velocity.dot(out);
                if speed < 0.0 {
                    self.velocity -= out * (speed * 1.2);
                    self.spin.y -= arm.cross(out).y * speed * 0.15;
                }
            }
        }
    }

    fn collide(&mut self, bay: &Bay, sea: &SeaFrame) {
        for z in BUMPERS {
            let arm = self.rotation * Vec3::new(0.0, 0.0, z);
            let at = Vec2::new(self.position.x + arm.x, self.position.z + arm.z);
            let low = self.position.y - DRAUGHT;
            let mut push = bay.push_out(at, BUMPER_RADIUS, low, low + 1.6) - at;
            // Shallows: back towards deeper water.
            let floor = bay.terrain(at + push);
            let excess = floor - (sea.shape.x - 0.35);
            if excess > 0.0 {
                let slope = Vec2::new(
                    bay.terrain(at + push + Vec2::X) - bay.terrain(at + push - Vec2::X),
                    bay.terrain(at + push + Vec2::Y) - bay.terrain(at + push - Vec2::Y),
                ) * 0.5;
                push -= slope.normalize_or_zero() * (excess / slope.length().max(0.05)).min(0.3);
            }
            if push == Vec2::ZERO {
                continue;
            }
            self.position += Vec3::new(push.x, 0.0, push.y);
            let normal = push.normalize();
            let normal = Vec3::new(normal.x, 0.0, normal.y);
            let speed = (self.velocity + self.spin.cross(arm)).dot(normal);
            if speed < 0.0 {
                let lever = arm.cross(normal).y;
                let impulse = -speed * 1.1 / (1.0 + lever * lever / GYRATION.y);
                self.velocity += normal * impulse;
                self.spin.y += lever * impulse / GYRATION.y;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sail(
    tick: Res<Tick>,
    config: Res<SimConfig>,
    bay: Res<Bay>,
    sea: Res<SeaState>,
    commands: Res<Commands>,
    crew: Query<(&Player, &Aboard)>,
    havoc: Res<Havoc>,
    mut boats: Query<&mut Boat>,
) {
    let before = sea.frame(&config.sea, tick.0 as f64 - 1.0);
    let now = sea.frame(&config.sea, tick.0 as f64);
    for mut boat in &mut boats {
        let pilot: Option<PlayerId> = crew
            .iter()
            .find(|(_, aboard)| aboard.boat == boat.id && aboard.seat == 0)
            .map(|(player, _)| player.id);
        let drive = pilot.map(|id| {
            (commands.0.get(&id))
                .filter(|_| boat.lost_tick.is_none())
                .map_or(Vec2::ZERO, |c| c.movement)
        });
        if drive.is_some() {
            boat.mooring = None;
        } else if boat.mooring.is_none() {
            boat.mooring = Some((boat.flat(), boat.heading()));
        }
        let safe = tick.0 < boat.safe_until;
        boat.advance(&config, drive, safe, &before, &now, &bay);
        for chunk in &havoc.chunks {
            if chunk.floats() && tick.0 > chunk.end_tick {
                boat.bump(Vec2::new(chunk.to.x, chunk.to.z), chunk.radius);
            }
        }
    }
}
