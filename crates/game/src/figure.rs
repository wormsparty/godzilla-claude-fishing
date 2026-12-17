//! The people of the bay: what their body does, from the state of the simulation. Few gestures.

use bevy::{mesh::MeshTag, prelude::*};
use render_ink::{InkMaterial, InkStrokes};
use sim::{Buttons, Cable, Lure, Mood, PlayerState, Rod, SimEvent};
use std::f32::consts::{PI, TAU};

use crate::{
    angler::{Angler, Foot, Hand, Posture},
    boat::{TILLER, steering},
    furniture,
    input::LocalPlayer,
    rigged::{Models, Workshop},
    simulation::{Happened, View, heading},
    tackle::{Tackle, crank},
    winch,
};

/// Outline tags of the first player; the others follow.
const TAG: u32 = 9100;
/// Height of the seat above the feet: bench of the pier, then those of the boat.
const SEATS: (f32, f32) = (0.42, 0.35);
/// Joint of the pelvis when standing, and how high it stays above a seat.
const PELVIS: f32 = 0.92;
const CUSHION: f32 = 0.115;
/// Shoulders, for hands that reach.
const SHOULDER: Vec3 = Vec3::new(0.17, 1.35, 0.0);

/// What a hand is busy with. Going from one to another takes a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Task {
    Hang,
    Rod,
    Reel,
    Lap,
    Cup,
    Fish,
    Tiller,
    Winch,
}

/// Figure of the player at this index of the snapshots.
#[derive(Component)]
pub struct Figure {
    pub index: usize,
    /// Movement of the shoulders, that the rod follows.
    pub sway: Vec3,
    /// Position in the walk cycle, in turns.
    phase: f32,
    /// 0 standing, 1 seated.
    seated: f32,
    /// Velocity around the body, softened.
    pace: Vec3,
    /// The same, late: what the cloth still believes.
    drag: Vec3,
    /// Turn and pitch of the look.
    gaze: Vec2,
    /// Feet apart, against what pulls or pushes: 0 to 1.
    braced: f32,
    /// What is left of a shock, 1 to 0.
    jolt: f32,
    /// Seconds since a cast.
    since_cast: f32,
    was_charging: bool,
    hands: [Busy; 2],
}

struct Busy {
    task: Task,
    shown: Hand,
    /// What remains of the gesture before.
    left: Hand,
}

/// Cup of coffee in the left hand of this player.
#[derive(Component)]
pub struct Cup(usize);

const NOTHING: Hand = Hand {
    wrist: Vec3::ZERO,
    elbow: Vec3::ZERO,
    along: Vec3::ZERO,
    thumb: Vec3::ZERO,
    grip: 0.0,
};

impl Hand {
    fn plus(&self, other: &Hand, share: f32) -> Hand {
        Hand {
            wrist: self.wrist + other.wrist * share,
            elbow: self.elbow + other.elbow * share,
            along: self.along + other.along * share,
            thumb: self.thumb + other.thumb * share,
            grip: (self.grip + other.grip * share).clamp(-1.0, 1.0),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn(
    mut commands: Commands,
    view: Res<View>,
    models: Res<Models>,
    workshop: Workshop,
    strokes: Res<InkStrokes>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<InkMaterial>>,
) {
    let metal = materials.add(strokes.solid(0.8, 0.8));
    for index in 0..view.current.players.len() {
        let tag = TAG + 20 * index as u32;
        let figure = Figure {
            index,
            sway: Vec3::ZERO,
            phase: 0.0,
            seated: 0.0,
            pace: Vec3::ZERO,
            drag: Vec3::ZERO,
            gaze: Vec2::ZERO,
            braced: 0.0,
            jolt: 0.0,
            since_cast: 10.0,
            was_charging: false,
            hands: [-1.0, 1.0].map(|side| Busy {
                task: Task::Hang,
                shown: hanging(side),
                left: NOTHING,
            }),
        };
        let body = Angler::spawn(
            &mut commands,
            &models,
            &workshop,
            &strokes,
            &mut materials,
            tag,
        );
        // Without its model, a player is still there for the rod and the camera.
        let body = body.unwrap_or_else(|| commands.spawn_empty().id());
        (commands.entity(body)).insert((figure, Transform::default(), Visibility::default()));
        commands.spawn((
            Cup(index),
            Mesh3d(meshes.add(furniture::cup())),
            MeshMaterial3d(metal.clone()),
            MeshTag::new(tag + 19),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
}

/// A hand closed around a bar that goes through `at`. `along` is where the fingers come from.
pub fn fist(at: Vec3, bar: Vec3, along: Vec3, side: f32) -> Hand {
    let along = (along - bar * along.dot(bar)).normalize_or(bar.any_orthonormal_vector());
    // Out of the palm.
    let inner = along.cross(bar) * -side;
    Hand {
        wrist: at - along * 0.078 - inner * 0.030,
        elbow: Vec3::new(side * 0.5, -0.6, 0.6),
        along,
        thumb: bar,
        grip: 1.0,
    }
}

/// The same, coming from the shoulder by the side of the bar.
fn reach(at: Vec3, bar: Vec3, down: Vec3, side: f32) -> Hand {
    let shoulder = SHOULDER * Vec3::new(side, 1.0, 1.0) + down;
    let from = (at - shoulder).normalize_or(Vec3::NEG_Z);
    let across = Vec3::new(-side * 0.8, -0.1, -0.35);
    fist(at, bar.normalize_or(Vec3::Y), from * 0.55 + across, side)
}

fn hanging(side: f32) -> Hand {
    Hand {
        wrist: Vec3::new(side * 0.262, 0.855, -0.005),
        elbow: Vec3::new(side * 0.35, 0.0, 1.0),
        along: Vec3::new(side * 0.02, -1.0, -0.12),
        thumb: Vec3::new(-side * 0.35, 0.0, -1.0),
        grip: 0.2,
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One foot at this moment of the cycle: place ahead and height of the ankle, pitch of the sole.
/// `span` is what the ground travels under a foot that stays in place.
fn step(turn: f32, down: f32, span: f32, run: f32) -> (f32, f32, f32) {
    let u = turn.rem_euclid(1.0);
    // How far the heel is up when the foot leaves.
    let push = 0.75 + 0.25 * run;
    let heel = |pitch: f32| 0.135 * pitch.max(0.0).sin();
    if u < down {
        let t = u / down;
        let strike = (0.30 - 0.22 * run) * (1.0 - t / 0.18).clamp(0.0, 1.0);
        let lift = push * smooth((t - 0.62) / 0.38);
        return ((0.5 - t) * span, heel(lift) + 0.05 * strike, strike - lift);
    }
    let t = (u - down) / (1.0 - down);
    let strike = (0.30 - 0.22 * run) * smooth(t * 1.6 - 0.6);
    let height = heel(push) * (1.0 - smooth(t * 1.6))
        + (0.055 + 0.20 * run) * (PI * t).sin()
        + 0.05 * strike;
    let pitch = -push * (1.0 + 0.4 * run * smooth(t * 5.0)) * (1.0 - smooth(t * 1.35)) + strike;
    ((smooth(t) - 0.5) * span, height, pitch)
}

impl Figure {
    /// Everything that changes with time, whatever the pose.
    fn live(&mut self, player: &PlayerState, dt: f32, seated: bool, local: Vec3) {
        let share = |rate: f32| 1.0 - (-rate * dt).exp();
        self.seated += (f32::from(u8::from(seated)) - self.seated) * share(7.0);
        self.pace = follow(self.pace, local, share(11.0));
        self.drag += (self.pace - self.drag) * share(4.0);
        let speed = self.pace.length();
        // Longer strides when running, not only faster ones. Same law in `audio.rs`.
        self.phase = (self.phase + speed * dt * cadence(speed) / TAU).rem_euclid(1.0);
        let charging = matches!(player.rod, Rod::Charging { .. });
        if self.was_charging && !charging {
            self.since_cast = 0.0;
        }
        self.was_charging = charging;
        self.since_cast += dt;
        self.jolt *= (-1.6 * dt).exp();
    }

    /// Goes to what the hand does now, without a jump.
    fn give(&mut self, side: usize, task: Task, hand: Hand, dt: f32) -> Hand {
        let busy = &mut self.hands[side];
        if busy.task != task {
            busy.left = busy.shown.plus(&hand, -1.0);
            busy.task = task;
        }
        busy.left = NOTHING.plus(&busy.left, (-8.0 * dt).exp());
        busy.shown = hand.plus(&busy.left, 1.0);
        busy.shown.plus(&NOTHING, 0.0)
    }
}

/// Softens a velocity. Its length apart from its direction, so that a turn is not a slowdown:
/// legs would go from running to walking and back.
fn follow(pace: Vec3, local: Vec3, share: f32) -> Vec3 {
    let (now, then) = (pace.length(), local.length());
    if now < 0.5 || then < 0.1 {
        return pace.lerp(local, share);
    }
    let angle = pace.xz().angle_to(local.xz()) * share;
    let way = Vec2::from_angle(angle).rotate(pace.xz()) / now * (now + (then - now) * share);
    Vec3::new(way.x, 0.0, way.y)
}

/// Radians of the cycle for each metre.
fn cadence(speed: f32) -> f32 {
    4.4 - 0.35 * speed.min(5.0)
}

/// Legs, pelvis and back of someone who walks, runs, stands or sits.
fn stance(figure: &Figure, seconds: f32, seat: f32) -> Posture {
    let speed = figure.pace.with_y(0.0).length();
    let moving = smooth(speed / 0.9);
    let run = smooth((speed - 2.2) / 2.0);
    let still = 1.0 - moving;
    let sit = figure.seated;
    let ahead = figure.pace.with_y(0.0).normalize_or(Vec3::NEG_Z);
    let down = 0.58 - 0.24 * run;
    let span = speed * down * TAU / cadence(speed) / speed.max(0.1) * speed.min(1.0);
    let turn = figure.phase * TAU;

    // Weight goes from one leg to the other, slowly.
    let rest = (seconds * 0.23).sin() * (seconds * 0.091 + 1.0).sin();
    let breath = (seconds * 1.35).sin();
    let dip = -0.045 - 0.020 * (2.0 * turn).cos();
    let bounce = -0.045 - 0.040 * (2.0 * (turn - 1.07)).cos();
    let mut hips = Vec3::new(
        0.022 * rest * still - 0.018 * moving * (1.0 - run) * turn.sin(),
        -0.012 * still + moving * (dip + (bounce - dip) * run) - 0.07 * figure.braced,
        0.0,
    );
    hips = hips.lerp(Vec3::new(0.0, seat + CUSHION - PELVIS, 0.04), sit);

    let yaw = 0.13 * turn.cos() * moving * (1.0 + 0.4 * run);
    let lean = -0.035 * moving - 0.20 * run;
    let up = 1.0 - sit;
    let mut posture = Posture {
        hips,
        pelvis: Quat::from_rotation_y(-yaw * up)
            * Quat::from_rotation_z(0.03 * rest * still * up + 0.03 * moving * turn.sin())
            * Quat::from_rotation_x(0.10 * sit + 0.35 * lean * up),
        spine: Quat::from_rotation_x(0.65 * lean * up - 0.20 * sit)
            * Quat::from_rotation_z(-0.035 * rest * still * up),
        chest: Quat::from_rotation_y(1.9 * yaw * up)
            * Quat::from_rotation_x(-0.04 - 0.08 * sit + 0.010 * breath),
        head: Quat::IDENTITY,
        hands: [hanging(-1.0), hanging(1.0)],
        feet: [-1.0f32, 1.0].map(|side| {
            let offset = if side < 0.0 { 0.0 } else { 0.5 };
            let (way, height, pitch) = step(figure.phase + offset, down, span, run);
            let apart = 0.125 - 0.025 * moving + 0.07 * figure.braced * still;
            let slant = figure.braced * still * 0.16 * side;
            let resting = Vec3::new(side * apart, 0.09, 0.005 + 0.045 * side + slant);
            let walking = Vec3::new(side * apart, 0.09 + height, 0.02) + ahead * way;
            let seated = Vec3::new(side * 0.165, 0.09, -0.43 - 0.05 * side);
            let standing = resting.lerp(walking, moving);
            let out = 0.2 - 0.07 * side;
            Foot {
                ankle: standing.lerp(seated, sit),
                knee: Vec3::new(side * (0.12 + 0.14 * sit), 0.4 * sit, -1.0),
                turn: Quat::from_rotation_y(-side * out * (still.max(sit)))
                    * Quat::from_rotation_x(pitch * moving * up),
                toes: (-pitch).max(0.0) * 0.8 * moving * up,
            }
        }),
        gathered: sit,
        cloth: [[Vec2::ZERO; 3]; 2],
    };
    // Cloth stays behind, and never hangs quite still by the sea.
    let gust = 0.5 + 0.5 * (seconds * 0.37).sin() * (seconds * 0.61 + 2.0).sin();
    for (side, panels) in posture.cloth.iter_mut().enumerate() {
        for (part, panel) in panels.iter_mut().enumerate() {
            let late = side as f32 * 1.9 + part as f32 * 1.3;
            let flap = (seconds * (3.1 + 1.4 * gust) - late).sin();
            let drag = figure.drag * 0.075 * (1.0 + 0.25 * flap);
            let wind = Vec2::new(0.05, 0.03) * gust * (1.0 + flap);
            *panel = (Vec2::new(drag.x, drag.z) * -1.0 + wind).clamp_length_max(0.6) * up;
        }
    }
    for (side, hand) in [-1.0f32, 1.0].into_iter().zip(&mut posture.hands) {
        // Opposite to the leg.
        let swing = turn.cos() * side * moving;
        hand.wrist.y += hips.y * 0.6;
        hand.wrist.z += swing * (0.17 + 0.03 * run);
        hand.wrist.y += 0.05 * swing.abs();
        let running = Vec3::new(side * 0.20, 1.07 - 0.10 * swing, -0.20 + 0.20 * swing);
        hand.wrist = hand.wrist.lerp(running, run);
        hand.along = hand.along.lerp(Vec3::new(-side * 0.25, 0.25, -1.0), run);
        hand.thumb = hand.thumb.lerp(Vec3::new(0.0, 1.0, 0.25), run);
        hand.grip += 0.6 * run;
    }
    posture
}

/// Where one looks, in the frame of the body.
fn interest(view: &View, player: &PlayerState, eyes: Vec3, seconds: f32) -> Option<Vec3> {
    // What burns behind is not worth a look.
    if view.current.story.burn_tick.is_some() {
        return None;
    }
    if let Some(creature) = &view.current.creature {
        let sunk = creature.sunk(view.current.tick as f64);
        let height = (112.0 - sunk).max(4.0);
        // One ends up looking elsewhere, sometimes.
        let held = creature.mood != Mood::Walking || (seconds * 0.21).sin() > -0.6;
        return held.then(|| Vec3::new(creature.position.x, height, creature.position.y) - eyes);
    }
    if view.current.act.act == sim::Act::Omens && view.act_seconds() < 15.0 {
        // The birds.
        return Some(Vec3::new(-0.5, 0.45, 0.35 - 0.06 * view.act_seconds()) * 60.0);
    }
    let at = player.rod.float()?;
    Some(Vec3::new(at.x, 0.2, at.y) - eyes)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn animate(
    time: Res<Time>,
    fixed: Res<Time<Fixed>>,
    view: Res<View>,
    local: Res<LocalPlayer>,
    mut events: MessageReader<Happened>,
    tackles: Query<&Tackle>,
    mut figures: Query<(&mut Figure, &mut Transform, Option<&Angler>)>,
    mut cups: Query<(&Cup, &mut Transform, &mut Visibility), Without<Figure>>,
    mut joints: Query<&mut Transform, (Without<Figure>, Without<Cup>)>,
) {
    let fraction = fixed.overstep_fraction();
    let (dt, seconds) = (time.delta_secs(), time.elapsed_secs());
    let sea = view.sea(fraction);
    let snapped: Vec<_> = (events.read())
        .filter_map(|Happened(event)| match event {
            SimEvent::LineTaken(id) => Some(usize::from(id.0)),
            _ => None,
        })
        .collect();
    for (mut figure, mut root, angler) in &mut figures {
        let figure = &mut *figure;
        let index = figure.index;
        let Some(player) = view.player(index, fraction) else {
            continue;
        };
        if snapped.contains(&index) {
            figure.jolt = 1.0;
        }
        // One stands up to show a catch.
        let showing = matches!(player.rod, Rod::Showing { .. });
        let on_seat = player.aboard.is_some() || player.seat.is_some();
        root.translation = player.position;
        root.rotation = Quat::from_rotation_y(player.yaw);
        let boat = (player.aboard).and_then(|aboard| view.boat(aboard.boat, fraction));
        if let Some(boat) = boat {
            let turn = player.yaw - heading(boat.rotation);
            root.rotation = boat.rotation * Quat::from_rotation_y(turn);
        }
        let inverse = root.rotation.inverse();
        let velocity = if on_seat {
            Vec3::ZERO
        } else {
            inverse * player.velocity.with_y(0.0)
        };
        figure.live(&player, dt, on_seat && !showing, velocity);
        let seat = if boat.is_some() { SEATS.1 } else { SEATS.0 };

        // Feet apart against a wave on the pier, or against what is at the end of the line.
        let flooded = boat.is_none() && sea.height(player.position.xz()) > player.position.y + 0.04;
        let served = (player.post).map(|post| view.current.riposte.winches[usize::from(post)]);
        let (strain, side) = match player.rod {
            _ if let Some(Cable::Hooked { tension, .. }) = served.map(|winch| winch.cable) => {
                (0.3 + 0.8 * tension, 0.0)
            }
            _ if served.is_some() => (0.25, 0.0),
            Rod::Fighting(fight) => (0.35 + 0.65 * fight.tension.min(1.1), fight.lean),
            Rod::Snagged { tension, .. } => (0.5 + 0.9 * tension, 0.0),
            _ => (0.0, 0.0),
        };
        let braced = f32::from(u8::from(flooded)).max(strain.min(1.0));
        figure.braced += (braced - figure.braced) * (1.0 - (-5.0 * dt).exp());

        let mut posture = stance(figure, seconds, seat);
        let upright = 1.0 - figure.seated;
        if boat.is_some() {
            // The back stays nearly upright when the hull leans.
            let up = inverse * Vec3::Y;
            posture.spine *= Quat::IDENTITY.slerp(Quat::from_rotation_arc(Vec3::Y, up), 0.6);
        }
        // The whole body pulls; then nothing holds it any more.
        let tremble = 0.006 * (strain - 0.8).max(0.0) * (seconds * 61.0).sin();
        let back =
            0.09 * strain.min(1.1) + 0.22 * figure.jolt * smooth(figure.jolt * 1.4) + tremble;
        posture.hips.z += (0.03 * strain + 0.10 * figure.jolt) * upright;
        posture.spine *= Quat::from_rotation_x(back);
        posture.chest = Quat::from_rotation_y(0.35 * side * strain.min(1.0)) * posture.chest;
        if let Rod::Charging { power } = player.rod {
            posture.chest =
                Quat::from_rotation_y(-0.45 * power) * Quat::from_rotation_x(0.10 * power);
        } else if figure.since_cast < 1.2 {
            // Follow-through.
            let t = figure.since_cast;
            let push = smooth(t / 0.16) * (1.0 - smooth((t - 0.35) / 0.85));
            posture.chest *=
                Quat::from_rotation_y(0.30 * push) * Quat::from_rotation_x(-0.16 * push);
            posture.hips.z -= 0.05 * push * upright;
        }

        // The look goes first, the shoulders follow a little.
        let eyes = root.transform_point(Vec3::new(0.0, 1.6, 0.0) + posture.hips);
        let idle = Vec2::new(
            0.35 * smooth(((seconds * 0.17).sin() - 0.55) * 4.0)
                - 0.35 * smooth(((seconds * 0.13 + 2.0).sin() - 0.6) * 4.0),
            -0.04,
        );
        let wanted = if showing {
            // At the fish, then at whoever looks.
            Vec2::new(0.0, -0.45 * (0.5 + 0.5 * (seconds * 0.9).sin()))
        } else {
            interest(&view, &player, eyes, seconds).map_or(idle, |to| {
                let to = (inverse * to).normalize_or(Vec3::NEG_Z);
                let yaw = f32::atan2(-to.x, -to.z);
                // What is behind is not looked at all the time.
                if yaw.abs() > 2.3 {
                    idle
                } else {
                    Vec2::new(yaw.clamp(-1.15, 1.15), to.y.asin().clamp(-0.5, 0.36))
                }
            })
        };
        figure.gaze += (wanted - figure.gaze) * (1.0 - (-2.6 * dt).exp());
        let gaze = figure.gaze;
        posture.chest = Quat::from_rotation_y(0.25 * gaze.x) * posture.chest;
        posture.head = Quat::from_rotation_y(gaze.x) * Quat::from_rotation_x(gaze.y);

        // Hands.
        let lowered = posture.hips.with_x(0.0);
        let at_tiller = boat.is_some()
            && player.aboard.is_some_and(|aboard| aboard.seat == 0)
            && player.rod.is_idle();
        figure.sway = Vec3::Y * posture.hips.y * if showing { 1.0 } else { upright * 0.8 };
        let tackle = tackles.iter().find(|tackle| tackle.index == index);
        let rod = tackle.map(|tackle| (tackle.grip + figure.sway, tackle.direction));
        let [free_left, free_right] = &posture.hands;
        let lap = |side: f32| Hand {
            wrist: Vec3::new(side * 0.155, seat + 0.235, -0.24),
            elbow: Vec3::new(side * 0.8, -0.2, 0.6),
            along: Vec3::new(-side * 0.15, -0.12, -1.0),
            thumb: Vec3::new(-side, 0.0, -0.15),
            grip: 0.15,
        };
        let idle = |side: f32, free: &Hand| {
            let hand = free.plus(&free.plus(&lap(side), -1.0), -figure.seated);
            let task = if on_seat { Task::Lap } else { Task::Hang };
            (task, hand)
        };
        let carried = |side: f32| Hand {
            wrist: Vec3::new(side * 0.17, 1.13, -0.37) + lowered.with_z(0.0),
            elbow: Vec3::new(side * 0.6, -0.8, 0.3),
            along: Vec3::new(-side * 0.35, 0.05, -1.0),
            thumb: Vec3::new(side, 0.0, -0.3),
            grip: 0.35,
        };
        let held = |pitch: f32, side: f32| {
            let (at, bar) = winch::handle(pitch, side);
            (Task::Winch, reach(at, bar, lowered, side))
        };
        let right = match (boat, rod) {
            _ if showing => (Task::Fish, carried(1.0)),
            _ if let Some(winch) = served => held(winch.pitch, 1.0),
            (Some(boat), _) if at_tiller => {
                let at = boat.position + boat.rotation * tiller(&boat);
                let bar = boat.rotation * Quat::from_rotation_y(steering(&boat)) * Vec3::NEG_Z;
                let at = inverse * (at - root.translation);
                let along = Vec3::new(0.2, -0.7, 0.6);
                let mut hand = fist(at, inverse * bar, along, 1.0);
                hand.elbow = Vec3::new(1.0, -0.2, 0.2);
                (Task::Tiller, hand)
            }
            (_, Some((grip, direction))) => (Task::Rod, reach(grip, direction, lowered, 1.0)),
            _ => idle(1.0, free_right),
        };
        let reeling = match player.rod {
            Rod::Waiting { reeling, .. } => reeling,
            Rod::Fighting(_) => {
                index == usize::from(local.id.0) && local.command.buttons.contains(Buttons::PRIMARY)
            }
            _ => false,
        };
        let on_reel = reeling
            || match player.rod {
                Rod::Fighting(_) | Rod::Flying { .. } => true,
                Rod::Waiting { lure, .. } => !on_seat || !matches!(lure, Lure::Quiet { .. }),
                _ => false,
            };
        let mut cup = None;
        let left = match rod {
            _ if showing => (Task::Fish, carried(-1.0)),
            _ if let Some(winch) = served => held(winch.pitch, -1.0),
            _ if player.sip > 0.0 => {
                let sip = (player.sip * 1.5).sin().max(0.0).sqrt();
                let chest = Vec3::new(-0.12, 1.12, -0.30);
                let mouth = posture.head * Vec3::new(-0.01, 0.06, -0.175) + Vec3::Y * 1.49;
                let at = chest.lerp(mouth, smooth(sip)) + lowered;
                let up = Vec3::new(0.0, 1.0, 1.1 * smooth(sip * 2.0 - 1.0)).normalize();
                cup = Some((at, up));
                let mut hand = fist(at, up, Vec3::new(0.75, 0.0, -0.65), -1.0);
                // Around something wide.
                hand.grip = 0.75;
                hand.elbow = Vec3::new(-0.8, -0.8, 0.2);
                (Task::Cup, hand)
            }
            Some((grip, direction)) if on_reel => {
                let (at, axle) = crank(grip, direction, if reeling { seconds } else { 0.0 });
                let mut hand = fist(at, axle, direction - Vec3::Y * 0.6, -1.0);
                hand.elbow = Vec3::new(-0.8, -0.6, 0.4);
                (Task::Reel, hand)
            }
            Some((grip, direction))
                if matches!(player.rod, Rod::Charging { .. } | Rod::Snagged { .. }) =>
            {
                // At the very end of the handle.
                (
                    Task::Rod,
                    reach(grip - direction * 0.20, direction, lowered, -1.0),
                )
            }
            _ => idle(-1.0, free_left),
        };
        posture.hands = [
            figure.give(0, left.0, left.1, dt),
            figure.give(1, right.0, right.1, dt),
        ];
        for (Cup(owner), mut transform, mut visibility) in &mut cups {
            if *owner != index {
                continue;
            }
            visibility.set_if_neq(if cup.is_some() {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            if let Some((_, up)) = cup {
                // In the fist, wherever it is on its way.
                let hand = &posture.hands[0];
                let along = hand.along.normalize_or(Vec3::NEG_Z);
                let inner = along.cross(hand.thumb).normalize_or(Vec3::X);
                let at = hand.wrist + along * 0.078 + inner * 0.030 - up * 0.04;
                *transform = Transform::from_translation(root.transform_point(at))
                    .with_rotation(root.rotation * Quat::from_rotation_arc(Vec3::Y, up));
            }
        }
        if let Some(angler) = angler {
            angler.pose(*root, &posture, &mut joints);
        }
    }
}

/// Where the hand holds the tiller, in the frame of the boat.
fn tiller(boat: &sim::BoatState) -> Vec3 {
    TILLER.0 + Quat::from_rotation_y(steering(boat)) * TILLER.1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A foot on the ground goes back as fast as the body goes ahead: it does not slip.
    #[test]
    fn feet_do_not_slip() {
        for speed in [1.7f32, 4.6] {
            let run = smooth((speed - 2.2) / 2.0);
            let down = 0.58 - 0.24 * run;
            let span = down * TAU / cadence(speed);
            let (a, b) = (0.2 * down, 0.5 * down);
            let way = step(a, down, span, run).0 - step(b, down, span, run).0;
            let travelled = (b - a) * TAU / cadence(speed);
            assert!((way - travelled).abs() < 1e-3, "{speed} m/s");
        }
    }

    #[test]
    fn turning_around_is_still_running() {
        let mut pace = Vec3::NEG_Z * 4.6;
        for _ in 0..60 {
            pace = follow(pace, Vec3::Z * 4.6, 0.17);
            assert!((pace.length() - 4.6).abs() < 1e-3, "{pace}");
        }
        assert!(pace.z > 4.5);
    }

    #[test]
    fn steps_have_no_jump() {
        for run in [0.0, 1.0] {
            let at = |u: f32| step(u, 0.5, 0.9, run);
            for i in 0..500 {
                let (a, b) = (at(i as f32 / 500.0), at((i + 1) as f32 / 500.0));
                assert!((a.0 - b.0).abs() < 0.01, "{i} {a:?} {b:?}");
                assert!((a.1 - b.1).abs() < 0.01, "{i} {a:?} {b:?}");
                assert!((a.2 - b.2).abs() < 0.05, "{i} {a:?} {b:?}");
            }
        }
    }
}
