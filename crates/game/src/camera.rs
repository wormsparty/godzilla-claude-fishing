use bevy::{camera::RenderTarget, prelude::*};
use render_ink::{InkComposite, ink_camera};

use crate::{
    GameState,
    input::LocalPlayer,
    options::Options,
    scene::{self, Obstacles, VIEWS},
    shot::ShotTarget,
    simulation::View,
};

/// Height of the point the camera looks at, above the player's feet.
const EYE_HEIGHT: f32 = 1.5;
const DISTANCE: f32 = 4.2;
/// Aboard, the whole boat must be seen.
const DISTANCE_ABOARD: f32 = 7.5;
/// Kept between the camera and walls, ground or water.
const MARGIN: f32 = 0.3;

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct CameraSystems;

/// Movements softened from one image to the next.
#[derive(Default)]
struct Smooth {
    started: bool,
    distance: f32,
    height: f32,
}

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(GameState::Playing), spawn)
            .add_systems(
                Update,
                place
                    .in_set(CameraSystems)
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

#[allow(clippy::too_many_arguments)]
fn place(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    options: Res<Options>,
    view: Res<View>,
    local: Res<LocalPlayer>,
    obstacles: Res<Obstacles>,
    mut smooth: Local<Smooth>,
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
    let fraction = fixed.overstep_fraction();
    let Some(player) = view.player(usize::from(local.id.0), fraction) else {
        return;
    };
    let aboard = player.aboard.is_some();
    let wanted = if aboard { DISTANCE_ABOARD } else { DISTANCE };
    if !smooth.started {
        *smooth = Smooth {
            started: true,
            distance: wanted,
            height: player.position.y,
        };
    }
    // Steps and small waves do not shake the view.
    let dt = time.delta_secs();
    let rate = if aboard { 2.5 } else { 12.0 };
    smooth.height += (player.position.y - smooth.height) * (rate * dt).min(1.0);

    let rotation = Quat::from_euler(
        EulerRot::YXZ,
        local.command.yaw,
        local.command.pitch - if aboard { 0.14 } else { 0.08 },
        0.0,
    );
    let center = player.position.with_y(smooth.height) + Vec3::Y * EYE_HEIGHT;
    let shoulder = rotation * Vec3::X * if aboard { 0.0 } else { 0.5 };
    let focus = center + shoulder * free_share(&obstacles.0, center, shoulder);
    let back = rotation * Vec3::Z * wanted;
    let free = wanted * free_share(&obstacles.0, focus, back);
    // Comes closer at once, goes back slowly.
    let eased = smooth.distance + (free - smooth.distance) * (4.0 * dt).min(1.0);
    smooth.distance = eased.min(free);

    let mut eye = focus + rotation * Vec3::Z * smooth.distance;
    let floor = obstacles
        .0
        .terrain(eye.xz())
        .max(view.sea(fraction).height(eye.xz()));
    eye.y = eye.y.max(floor + MARGIN);
    *transform = Transform::from_translation(eye).with_rotation(rotation);
}

/// How much of `path` can be travelled before hitting a wall, 0 to 1.
fn free_share(bay: &sim::Bay, from: Vec3, path: Vec3) -> f32 {
    const STEP: f32 = 0.12;
    let length = path.length();
    let steps = (length / STEP).ceil().max(1.0) as u32;
    let reach = path.normalize_or_zero() * (length + MARGIN);
    (1..=steps)
        .map(|i| i as f32 / steps as f32)
        .find(|share| {
            let at = from + reach * *share;
            // The ground itself only lifts the camera.
            at.y > bay.terrain(at.xz()) && bay.is_solid(at)
        })
        .map_or(1.0, |share| {
            ((share * (length + MARGIN) - MARGIN - STEP) / length).clamp(0.0, 1.0)
        })
}
