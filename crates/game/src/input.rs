//! Keyboard and mouse to [`PlayerCommand`], through the action table of `controls.ron`.

use std::f32::consts::{PI, TAU};

use bevy::{
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use sim::{Buttons, PlayerCommand, PlayerId};

use crate::{
    GameState,
    config::{Action, Binding, Config},
};

/// Player controlled on this machine, and what they are asking for.
#[derive(Resource, Debug, Default)]
pub struct LocalPlayer {
    pub id: PlayerId,
    pub command: PlayerCommand,
}

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocalPlayer>().add_systems(
            PreUpdate,
            (grab_mouse, read_input)
                .chain()
                .after(bevy::input::InputSystems)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

struct Held<'a> {
    config: &'a Config,
    keys: &'a ButtonInput<KeyCode>,
    mouse: &'a ButtonInput<MouseButton>,
}

impl Held<'_> {
    fn bindings(&self, action: Action) -> impl Iterator<Item = &Binding> {
        self.config
            .controls
            .bindings
            .get(&action)
            .into_iter()
            .flatten()
    }

    fn pressed(&self, action: Action) -> bool {
        self.bindings(action).any(|binding| match binding {
            Binding::Key(key) => self.keys.pressed(*key),
            Binding::Mouse(button) => self.mouse.pressed(*button),
        })
    }

    fn just_pressed(&self, action: Action) -> bool {
        self.bindings(action).any(|binding| match binding {
            Binding::Key(key) => self.keys.just_pressed(*key),
            Binding::Mouse(button) => self.mouse.just_pressed(*button),
        })
    }
}

/// A click captures the mouse and resumes; Pause releases it and stops the clock.
fn grab_mouse(
    config: Res<Config>,
    keys: Res<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut time: ResMut<Time<Virtual>>,
    mut window: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    let Ok(mut cursor) = window.single_mut() else {
        return;
    };
    let held = Held {
        config: &config,
        keys: &keys,
        mouse: &mouse,
    };
    if held.just_pressed(Action::Pause) {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
        time.pause();
    } else if cursor.grab_mode == CursorGrabMode::None && mouse.just_pressed(MouseButton::Left) {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
        time.unpause();
        // This click is not an action in the game.
        mouse.reset(MouseButton::Left);
    }
}

fn read_input(
    config: Res<Config>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    window: Query<&CursorOptions, With<PrimaryWindow>>,
    mut player: ResMut<LocalPlayer>,
) {
    let held = Held {
        config: &config,
        keys: &keys,
        mouse: &mouse,
    };
    let axis = |positive, negative| {
        f32::from(u8::from(held.pressed(positive))) - f32::from(u8::from(held.pressed(negative)))
    };
    let captured = window
        .single()
        .is_ok_and(|cursor| cursor.grab_mode != CursorGrabMode::None);

    let id = player.id;
    let command = &mut player.command;
    command.player = id;
    command.movement = Vec2::new(
        axis(Action::Right, Action::Left),
        axis(Action::Forward, Action::Back),
    )
    .clamp_length_max(1.0);
    if captured {
        let turn = motion.delta * config.controls.look_sensitivity;
        command.yaw = (command.yaw - turn.x + PI).rem_euclid(TAU) - PI;
        command.pitch = (command.pitch - turn.y).clamp(-1.2, 1.2);
    }
    for (action, button) in [
        (Action::Primary, Buttons::PRIMARY),
        (Action::Secondary, Buttons::SECONDARY),
        (Action::Run, Buttons::RUN),
        (Action::Interact, Buttons::INTERACT),
    ] {
        command.buttons.set(button, held.pressed(action));
    }
}
