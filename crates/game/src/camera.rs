use bevy::{camera::RenderTarget, prelude::*};
use render_ink::{InkComposite, ink_camera};
use sim::Rod;

use crate::{
    GameState, board,
    creature::Tremor,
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
/// To look at a catch.
const DISTANCE_SHOWING: f32 = 2.5;
/// Vertical field of view, in degrees, and when the eyes are on the float.
const FIELD: f32 = 50.0;
const FIELD_FLOAT: f32 = 34.0;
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
    field: f32,
    /// 1 while aiming: higher and further aside, so that nobody hides the target.
    aim: f32,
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
        // Captures draw to an image, which is not the default target of the interface.
        IsDefaultUiCamera,
        ink_camera(),
        Projection::from(PerspectiveProjection {
            fov: FIELD.to_radians(),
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
    tremor: Res<Tremor>,
    mut smooth: Local<Smooth>,
    mut camera: Query<(&mut Transform, &mut Projection), With<InkComposite>>,
) {
    let Ok((mut transform, mut projection)) = camera.single_mut() else {
        return;
    };
    if let Some(board) = options.board {
        let field;
        (*transform, field) = board::framing(board);
        if let Projection::Perspective(perspective) = &mut *projection {
            perspective.fov = field;
        }
        return;
    }
    if let Some((eye, target)) = options.eye {
        *transform = Transform::from_translation(eye).looking_at(target, Vec3::Y);
        return;
    }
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
    if let Some(degrees) = options.near {
        let target = player.position + Vec3::Y * 0.95;
        let turn = Quat::from_rotation_y(player.yaw + degrees.to_radians());
        *transform = Transform::from_translation(target + turn * Vec3::new(0.0, 0.35, -2.9))
            .looking_at(target, Vec3::Y);
        return;
    }
    let aboard = player.aboard.is_some();
    let showing = matches!(player.rod, Rod::Showing { .. });
    let wanted = match (showing, aboard) {
        (true, _) => DISTANCE_SHOWING,
        (_, true) => DISTANCE_ABOARD,
        _ => DISTANCE,
    };
    if !smooth.started {
        *smooth = Smooth {
            started: true,
            distance: wanted,
            height: player.position.y,
            field: FIELD,
            aim: 0.0,
        };
    }
    // Steps and small waves do not shake the view.
    let dt = time.delta_secs();
    let rate = if aboard { 2.5 } else { 12.0 };
    smooth.height += (player.position.y - smooth.height) * (rate * dt).min(1.0);

    let aim = match player.rod {
        Rod::Charging { .. } | Rod::Flying { .. } => 1.0,
        Rod::Waiting { .. } | Rod::Fighting(_) | Rod::Snagged { .. } => 0.6,
        _ => 0.0,
    };
    smooth.aim += (aim - smooth.aim) * (5.0 * dt).min(1.0);

    let rotation = Quat::from_euler(
        EulerRot::YXZ,
        local.command.yaw,
        local.command.pitch - if aboard { 0.14 } else { 0.08 },
        0.0,
    );
    let center = player.position.with_y(smooth.height) + Vec3::Y * (EYE_HEIGHT + 0.8 * smooth.aim);
    let aside = match (showing, aboard) {
        (true, _) => 0.3,
        (_, true) => 0.0,
        _ => 0.5,
    } + 0.55 * smooth.aim;
    let shoulder = rotation * Vec3::X * aside;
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
    // The ground trembles under a step of the creature; aboard, the water softens it.
    let t = time.elapsed_secs();
    let shake = tremor.level * if aboard { 0.4 } else { 1.0 };
    let shaken = Quat::from_euler(
        EulerRot::YXZ,
        shake * 0.5 * (t * 41.0).sin(),
        shake * (t * 53.0).sin(),
        shake * 0.4 * (t * 37.0).sin(),
    );
    *transform = Transform::from_translation(eye).with_rotation(rotation * shaken);

    // Looking at the float brings it closer, as attention does.
    let attention = player.rod.float().map_or(0.0, |at| {
        let towards = (Vec3::new(at.x, 0.0, at.y) - eye).normalize_or_zero();
        ((towards.dot(rotation * Vec3::NEG_Z) - 0.90) / 0.07).clamp(0.0, 1.0)
    });
    let attention = if showing { 1.0 } else { attention };
    let field = FIELD + (FIELD_FLOAT - FIELD) * attention;
    smooth.field += (field - smooth.field) * (1.6 * dt).min(1.0);
    if let Projection::Perspective(perspective) = &mut *projection {
        perspective.fov = smooth.field.to_radians();
    }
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
