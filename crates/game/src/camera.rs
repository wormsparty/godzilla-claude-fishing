use bevy::{camera::RenderTarget, prelude::*};
use render_ink::{InkComposite, ink_camera};

use crate::{
    GameState,
    input::LocalPlayer,
    options::Options,
    scene::{self, VIEWS},
    shot::ShotTarget,
    simulation::View,
};

/// Height of the point the camera looks at, above the player's feet.
const EYE_HEIGHT: f32 = 1.5;
const DISTANCE: f32 = 4.2;

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::Playing), spawn)
            .add_systems(
                Update,
                place
                    .after(scene::SceneSystems)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

fn spawn(mut commands: Commands, target: Option<Res<ShotTarget>>) {
    let mut camera = commands.spawn((
        Camera3d::default(),
        ink_camera(),
        Projection::from(PerspectiveProjection {
            fov: 50f32.to_radians(),
            near: 0.1,
            far: 5000.0,
            ..default()
        }),
    ));
    if let Some(target) = target {
        camera.insert(RenderTarget::Image(target.0.clone().into()));
    }
}

fn place(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    options: Res<Options>,
    view: Res<View>,
    local: Res<LocalPlayer>,
    mut camera: Query<&mut Transform, With<InkComposite>>,
) {
    let Ok(mut transform) = camera.single_mut() else {
        return;
    };
    if let Some(number) = options.view {
        let (eye, target) = VIEWS[number % VIEWS.len()];
        let turn = Quat::from_rotation_y((options.orbit * time.elapsed_secs()).to_radians());
        *transform =
            Transform::from_translation(target + turn * (eye - target)).looking_at(target, Vec3::Y);
        return;
    }
    let index = usize::from(local.id.0);
    if let Some(player) = view.player(index, fixed.overstep_fraction()) {
        let rotation = Quat::from_euler(
            EulerRot::YXZ,
            local.command.yaw,
            local.command.pitch - 0.08,
            0.0,
        );
        let focus = player.position + Vec3::Y * EYE_HEIGHT + rotation * Vec3::X * 0.5;
        let mut eye = focus + rotation * Vec3::Z * DISTANCE;
        eye.y = eye.y.max(player.position.y + 0.25);
        *transform = Transform::from_translation(eye).with_rotation(rotation);
    }
}
