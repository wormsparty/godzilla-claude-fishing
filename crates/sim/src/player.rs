use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use bevy_math::{Vec2, Vec3, ops};
use std::f32::consts::{PI, TAU};

use crate::{Buttons, PlayerCommand, PlayerId, SimConfig, SimEvent, TICK_SECONDS, world::Events};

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

/// Latest command of each player. A player whose command is missing keeps the previous one.
#[derive(Resource, Default)]
pub(crate) struct Commands(pub BTreeMap<PlayerId, PlayerCommand>);

pub(crate) fn interact(
    commands: Res<Commands>,
    mut events: ResMut<Events>,
    mut players: Query<&mut Player>,
) {
    // Event order must not depend on entity order.
    let mut pressed = Vec::new();
    for mut player in &mut players {
        let Some(command) = commands.0.get(&player.id) else {
            continue;
        };
        if command.buttons.contains(Buttons::INTERACT) && !player.held.contains(Buttons::INTERACT) {
            pressed.push(player.id);
        }
        player.held = command.buttons;
    }
    pressed.sort();
    events
        .0
        .extend(pressed.into_iter().map(SimEvent::Interacted));
}

pub(crate) fn walk(
    commands: Res<Commands>,
    config: Res<SimConfig>,
    mut players: Query<(&Player, &mut Body)>,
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
        let wanted = Vec3::new(
            right * cos - forward * sin,
            0.0,
            -right * sin - forward * cos,
        ) * speed;

        let blend = (config.acceleration * TICK_SECONDS).min(1.0);
        let velocity = body.velocity + (wanted - body.velocity) * blend;
        body.velocity = velocity;
        let limit = Vec3::new(config.area_half_extent, 0.0, config.area_half_extent);
        body.position = (body.position + velocity * TICK_SECONDS).clamp(-limit, limit);

        if wanted.length_squared() > 1e-4 {
            let target = ops::atan2(-wanted.x, -wanted.z);
            let max_turn = config.turn_speed * TICK_SECONDS;
            let turn = wrap_angle(target - body.yaw).clamp(-max_turn, max_turn);
            body.yaw = wrap_angle(body.yaw + turn);
        }
    }
}

fn wrap_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}
