//! Keyboard and mouse to [`PlayerCommand`], through the action table of `controls.ron`.

use std::f32::consts::{PI, TAU};

use bevy::{
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use sim::{Buttons, PlayerCommand, PlayerId};

use crate::{
    GameState,
    config::{Action, Binding, Config},
    options::Options,
};

/// Player controlled on this machine, and what they are asking for.
#[derive(Resource, Debug, Default)]
pub struct LocalPlayer {
    pub id: PlayerId,
    pub command: PlayerCommand,
}

/// Distance of the camera asked for with the wheel, relative to the usual one.
#[derive(Resource, Debug)]
pub struct Zoom(pub f32);

/// The command of the local player is read from the keyboard and the mouse in this set.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct InputRead;

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        let zoom = (app.world().get_resource::<Options>()).map_or(1.0, |options| options.zoom);
        app.init_resource::<LocalPlayer>()
            .insert_resource(Zoom(zoom))
            .add_systems(
                PreUpdate,
                (grab_mouse, read_input, read_wheel)
                    .chain()
                    .in_set(InputRead)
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
    fn pressed(&self, action: Action) -> bool {
        self.config.bindings(action).any(|binding| match binding {
            Binding::Key(key) => self.keys.pressed(*key),
            Binding::Mouse(button) => self.mouse.pressed(*button),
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
    if config.just_pressed(Action::Pause, &keys, &mouse) {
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

/// Forward brings the camera closer.
fn read_wheel(
    config: Res<Config>,
    scroll: Res<AccumulatedMouseScroll>,
    window: Query<&CursorOptions, With<PrimaryWindow>>,
    mut zoom: ResMut<Zoom>,
) {
    let captured = window
        .single()
        .is_ok_and(|cursor| cursor.grab_mode != CursorGrabMode::None);
    if !captured || scroll.delta.y == 0.0 {
        return;
    }
    let notches = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        // Browsers and touchpads.
        MouseScrollUnit::Pixel => scroll.delta.y / 100.0,
    };
    let (notch, closest, furthest) = config.controls.zoom;
    // Some browsers count three lines for a notch.
    let change = (-notch * notches.clamp(-2.0, 2.0)).exp();
    zoom.0 = (zoom.0 * change).clamp(closest, furthest);
}
