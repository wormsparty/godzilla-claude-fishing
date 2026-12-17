use bevy::{camera::RenderTarget, prelude::*};
use render_ink::{InkComposite, ink_camera};
use sim::Rod;

use crate::{
    GameState, board,
    creature::Tremor,
    input::{LocalPlayer, Zoom},
    options::Options,
    scene::{self, Obstacles, VIEWS},
    shot::ShotTarget,
    simulation::View,
};

/// Height of the point the camera turns around, above the player's feet, and more for each metre of
/// distance. Low enough to show the whole player, from head to feet; the camera itself is a little
/// higher, over the head, so that nobody hides the horizon.
const EYE_HEIGHT: (f32, f32) = (1.4, 0.05);
/// The same to look at a catch, or behind a harpoon winch.
const EYE_HEIGHT_SHOWING: f32 = 1.5;
const EYE_HEIGHT_POST: f32 = 2.45;
const DISTANCE: f32 = 4.6;
/// Aboard, the whole boat must be seen.
const DISTANCE_ABOARD: f32 = 7.5;
/// To look at a catch.
const DISTANCE_SHOWING: f32 = 2.5;
/// Vertical field of view, in degrees, and when the eyes are on the float.
const FIELD: f32 = 50.0;
const FIELD_FLOAT: f32 = 34.0;
/// Behind a harpoon winch: distance, field.
const POST: (f32, f32) = (3.1, 46.0);
/// Height added while aiming, so that nobody hides the target.
const AIM_HEIGHT: f32 = 1.65;
/// Taken away for someone seated on the bench, whose head is lower.
const SEATED: f32 = 0.45;
/// Last shot: in front of the one who leaves, low; then it rises and moves away.
/// Distance, height, shift aside, at the beginning and at the end.
const LEAVING: [Vec3; 2] = [Vec3::new(0.95, 0.62, 2.7), Vec3::new(9.0, 19.0, 58.0)];
/// When it begins to rise, and for how long, in seconds.
const RISE: (f32, f32) = (8.5, 17.0);
/// What burns, seen from there.
const FIRE: Vec3 = Vec3::new(112.0, 34.0, 90.0);
/// Kept between the camera and walls, ground or water.
const MARGIN: f32 = 0.3;

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct CameraSystems;

/// Movements softened from one image to the next.
#[derive(Default)]
struct Smooth {
    started: bool,
    distance: f32,
    /// Distance without obstacles.
    wanted: f32,
    height: f32,
    /// Of the point looked at, above the feet.
    above: f32,
    field: f32,
    /// 1 while aiming.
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
    zoom: Res<Zoom>,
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
    if let Some(burn) = view.current.story.burn_tick {
        let now = view.current.tick as f64 + f64::from(fraction) - 1.0;
        let t = (now - burn as f64).max(0.0) as f32 * sim::TICK_SECONDS;
        let (shot, field) = leaving(&player, aboard, t, &view, fraction, &obstacles.0);
        let shaken = shiver(tremor.level * 0.6, time.elapsed_secs());
        *transform = shot.with_rotation(shot.rotation * shaken);
        if let Projection::Perspective(perspective) = &mut *projection {
            perspective.fov = field.to_radians();
        }
        return;
    }
    let serving = player.post.is_some();
    let showing = matches!(player.rod, Rod::Showing { .. });
    let wanted = match (showing, aboard) {
        _ if serving => POST.0,
        (true, _) => DISTANCE_SHOWING,
        (_, true) => DISTANCE_ABOARD * zoom.0,
        _ => DISTANCE * zoom.0,
    };
    let above = match showing {
        _ if serving => EYE_HEIGHT_POST,
        true => EYE_HEIGHT_SHOWING,
        _ if player.seat.is_some() => EYE_HEIGHT.0 - SEATED + EYE_HEIGHT.1 * wanted,
        _ => EYE_HEIGHT.0 + EYE_HEIGHT.1 * wanted,
    };
    if !smooth.started {
        *smooth = Smooth {
            started: true,
            distance: wanted,
            wanted,
            height: player.position.y,
            above,
            field: FIELD,
            aim: 0.0,
        };
    }
    // Steps and small waves do not shake the view.
    let dt = time.delta_secs();
    let rate = if aboard { 2.5 } else { 12.0 };
    smooth.height += (player.position.y - smooth.height) * (rate * dt).min(1.0);

    let ease = 1.0 - (-9.0 * dt).exp();
    smooth.wanted += (wanted - smooth.wanted) * ease;
    smooth.above += (above - smooth.above) * ease;

    let aim = match player.rod {
        Rod::Charging { .. } | Rod::Flying { .. } => 1.0,
        Rod::Waiting { .. } | Rod::Fighting(_) | Rod::Snagged { .. } => 0.5,
        _ => 0.0,
    };
    smooth.aim += (aim - smooth.aim) * (5.0 * dt).min(1.0);

    let rotation = Quat::from_euler(
        EulerRot::YXZ,
        local.command.yaw,
        local.command.pitch
            - match (serving, aboard) {
                // What is in the middle of the image is what one aims at.
                (true, _) => 0.0,
                (_, true) => 0.14,
                _ => 0.08,
            },
        0.0,
    );
    let above = smooth.above + AIM_HEIGHT * smooth.aim;
    let focus = player.position.with_y(smooth.height) + Vec3::Y * above;
    let back = rotation * Vec3::Z * smooth.wanted;
    let free = smooth.wanted * free_share(&obstacles.0, focus, back);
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
    *transform = Transform::from_translation(eye).with_rotation(rotation * shiver(shake, t));

    // Looking at the float brings it closer, as attention does.
    let attention = player.rod.float().map_or(0.0, |at| {
        let towards = (Vec3::new(at.x, 0.0, at.y) - eye).normalize_or_zero();
        ((towards.dot(rotation * Vec3::NEG_Z) - 0.90) / 0.07).clamp(0.0, 1.0)
    });
    let attention = if showing { 1.0 } else { attention };
    let field = if serving {
        POST.1
    } else {
        FIELD + (FIELD_FLOAT - FIELD) * attention
    };
    smooth.field += (field - smooth.field) * (1.6 * dt).min(1.0);
    if let Projection::Perspective(perspective) = &mut *projection {
        perspective.fov = smooth.field.to_radians();
    }
}

fn shiver(strength: f32, t: f32) -> Quat {
    Quat::from_euler(
        EulerRot::YXZ,
        strength * 0.5 * (t * 41.0).sin(),
        strength * (t * 53.0).sin(),
        strength * 0.4 * (t * 37.0).sin(),
    )
}

/// Last shot of the game: someone walks towards us, everything burns behind them. The game goes on
/// as before under it: only the eye is elsewhere.
fn leaving(
    player: &sim::PlayerState,
    aboard: bool,
    t: f32,
    view: &View,
    fraction: f32,
    bay: &sim::Bay,
) -> (Transform, f32) {
    let away = (player.position - FIRE)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    let aside = Vec3::Y.cross(away);
    let rise = ((t - RISE.0) / RISE.1).clamp(0.0, 1.0);
    let rise = rise * rise * (3.0 - 2.0 * rise);
    let offset = LEAVING[0].lerp(LEAVING[1], rise);
    let near = if aboard { 2.4 } else { 1.0 };
    let offset = offset * Vec3::new(near, 1.0, near).lerp(Vec3::ONE, rise);
    let from = player.position + Vec3::Y * 1.3;
    let path = aside * offset.x + away * (offset.z + 0.12 * t * (1.0 - rise));
    let mut eye = from + path * free_share(bay, from, path);
    eye.y = player.position.y + offset.y;
    let floor = bay
        .terrain(eye.xz())
        .max(view.sea(fraction).height(eye.xz()));
    eye.y = eye.y.max(floor + 0.45);
    // Over the shoulder first, then down to the one who is left alone in the bay.
    let fire = eye + (FIRE - eye).normalize() * 40.0;
    let alone = player.position - away * 34.0 + Vec3::Y * 2.0;
    let target = fire.lerp(alone, rise);
    let shot = Transform::from_translation(eye).looking_at(target, Vec3::Y);
    (shot, 46.0 - 4.0 * rise)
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
