//! Everything that is heard. Files are composed by `tools/music`.

use std::{collections::HashMap, time::Duration};

use bevy::prelude::*;
use bevy_kira_audio::prelude::{Audio, AudioSource, *};
use sim::{Rod, SimEvent, SimRng, bay::SolidKind};

use crate::{
    GameState,
    camera::CameraSystems,
    config::{AudioConfig, Config},
    input::LocalPlayer,
    scene::Obstacles,
    simulation::{Happened, View},
    ui::Page,
};

/// Sounds that never stop: only their volume changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Loop {
    Guitar,
    Piano,
    Warmth,
    Waltz,
    Evening,
    Coast,
    Sea,
    Wind,
    Glow,
    Motor,
    Reel,
    Drag,
    Creak,
    Breath,
}

const LOOPS: [(Loop, &str); 14] = [
    (Loop::Guitar, "calm_guitar"),
    (Loop::Piano, "calm_piano"),
    (Loop::Warmth, "calm_warmth"),
    (Loop::Waltz, "radio_waltz"),
    (Loop::Evening, "radio_evening"),
    (Loop::Coast, "radio_coast"),
    (Loop::Sea, "sea"),
    (Loop::Wind, "wind"),
    (Loop::Glow, "glow"),
    (Loop::Motor, "motor"),
    (Loop::Reel, "reel"),
    (Loop::Drag, "drag"),
    (Loop::Creak, "creak"),
    (Loop::Breath, "giant_breath"),
];

const SHOTS: [&str; 23] = [
    "radio_tuning",
    "gull_1",
    "gull_2",
    "gull_3",
    "cast",
    "plop",
    "nibble",
    "bite",
    "splash",
    "snap",
    "caught",
    "coffee",
    "page",
    "giant_step_1",
    "giant_step_2",
    "giant_cry",
    "step_wood_1",
    "step_wood_2",
    "step_wood_3",
    "step_wood_4",
    "step_ground_1",
    "step_ground_2",
    "step_ground_3",
];

/// Below this, nothing is heard.
const SILENCE: f32 = -60.0;
/// m/s. What is far is seen before it is heard.
const SPEED_OF_SOUND: f32 = 343.0;

/// A sound on its way to the camera.
struct Coming {
    name: &'static str,
    /// Seconds before it arrives.
    late: f32,
    gain: f32,
    from: Vec3,
    /// Distance at which it has lost half of its strength.
    near: f32,
}

struct Playing {
    name: Loop,
    instance: Handle<AudioInstance>,
    /// 0 to 1, as asked last.
    gain: f32,
    rate: f64,
}

#[derive(Resource)]
struct Sounds {
    files: HashMap<&'static str, Handle<AudioSource>>,
    /// Empty until every file has been read: the layers of the music start together.
    loops: Vec<Playing>,
    random: SimRng,
    /// Distance walked since the last step, in metres.
    walked: f32,
    /// Seconds before a gull calls.
    until_gull: f32,
    /// Seconds of the cycle of music and silence.
    music: f32,
    page_open: bool,
    coming: Vec<Coming>,
}

pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(AudioPlugin)
            .add_systems(OnEnter(GameState::Playing), load)
            .add_systems(
                Update,
                (begin, react, arrive, wander, mix)
                    .chain()
                    .after(CameraSystems)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

fn load(mut commands: Commands, assets: Res<AssetServer>) {
    let names = LOOPS.iter().map(|(_, name)| *name).chain(SHOTS);
    commands.insert_resource(Sounds {
        files: names
            .map(|name| (name, assets.load(format!("audio/{name}.ogg"))))
            .collect(),
        loops: Vec::new(),
        random: SimRng::new(99),
        walked: 0.0,
        until_gull: 6.0,
        music: 0.0,
        page_open: false,
        coming: Vec::new(),
    });
}

/// Volumes are easier to think of from 0 to 1; loudness is heard in decibels.
fn decibels(gain: f32) -> f32 {
    if gain > 0.001 {
        (20.0 * gain.log10()).max(SILENCE)
    } else {
        SILENCE
    }
}

impl Sounds {
    fn play(&mut self, audio: &Audio, name: &str, gain: f32, pan: f32) {
        let Some(file) = self.files.get(name) else {
            return;
        };
        if gain < 0.01 {
            return;
        }
        // Never twice exactly the same.
        let rate = f64::from(self.random.range(0.95, 1.05));
        audio
            .play(file.clone())
            .with_volume(decibels(gain))
            .with_panning(pan.clamp(-1.0, 1.0))
            .with_playback_rate(rate);
    }
}

fn begin(
    assets: Res<AssetServer>,
    audio: Res<Audio>,
    mut sounds: ResMut<Sounds>,
    mut warned: Local<bool>,
) {
    if !sounds.loops.is_empty() {
        return;
    }
    let files: Vec<_> = LOOPS
        .iter()
        .filter_map(|(name, file)| Some((*name, sounds.files.get(file)?.clone())))
        .collect();
    if files
        .iter()
        .any(|(_, file)| assets.load_state(file).is_failed())
    {
        if !*warned {
            error!("assets/audio is incomplete: run `cargo run --release -p music`");
            *warned = true;
        }
        return;
    }
    if !files.iter().all(|(_, file)| assets.is_loaded(file)) {
        return;
    }
    sounds.loops = files
        .into_iter()
        .map(|(name, file)| Playing {
            name,
            instance: audio.play(file).looped().with_volume(SILENCE).handle(),
            gain: 0.0,
            rate: 1.0,
        })
        .collect();
}

/// How loud and from which side something is heard by the camera.
struct Ear {
    at: Vec3,
    right: Vec3,
}

impl Ear {
    /// `near`: distance at which the sound has lost half of its strength.
    fn hear(&self, from: Vec3, near: f32) -> (f32, f32) {
        let d = from - self.at;
        let distance = d.length();
        let gain = 1.0 / (1.0 + (distance / near).powi(2));
        (gain, d.normalize_or_zero().dot(self.right) * 0.7)
    }
}

fn ear(camera: &Query<&Transform, With<Camera3d>>) -> Ear {
    camera.single().map_or(
        Ear {
            at: Vec3::ZERO,
            right: Vec3::X,
        },
        |camera| Ear {
            at: camera.translation,
            right: camera.right().as_vec3(),
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn react(
    config: Res<Config>,
    audio: Res<Audio>,
    view: Res<View>,
    obstacles: Res<Obstacles>,
    page: Res<Page>,
    camera: Query<&Transform, With<Camera3d>>,
    mut events: MessageReader<Happened>,
    mut sounds: ResMut<Sounds>,
) {
    let ear = ear(&camera);
    let volume = config.audio.master * config.audio.effects;
    let body = |id: &sim::PlayerId| {
        (view.current.players.get(usize::from(id.0))).map_or(Vec3::ZERO, |player| player.position)
    };
    // The float is heard almost as if one were leaning over it.
    let float = |id: &sim::PlayerId| {
        (view.current.players.get(usize::from(id.0)))
            .and_then(|player| player.rod.float())
            .map_or_else(|| body(id), |at| Vec3::new(at.x, 0.0, at.y))
    };
    for Happened(event) in events.read() {
        let giant = match event {
            SimEvent::FootFell { foot, at } => Some(match foot {
                0 => ("giant_step_1", 1.0, *at, 420.0),
                1 => ("giant_step_2", 1.0, *at, 420.0),
                _ => ("giant_step_2", 0.5, *at, 300.0),
            }),
            SimEvent::CriedOut(at) => Some(("giant_cry", 1.0, *at, 900.0)),
            _ => None,
        };
        if let Some((name, gain, from, near)) = giant {
            let late = from.distance(ear.at) / SPEED_OF_SOUND;
            sounds.coming.push(Coming {
                name,
                late,
                gain,
                from,
                near,
            });
            continue;
        }
        let (name, gain, from, near) = match event {
            SimEvent::Cast(id) => ("cast", 0.7, body(id), 14.0),
            SimEvent::FloatLanded(id) => ("plop", 0.7, float(id), 26.0),
            SimEvent::Tugged(id) => ("nibble", 0.35, float(id), 26.0),
            SimEvent::Nibbled(id) => ("nibble", 0.8, float(id), 40.0),
            SimEvent::Bit(id) => ("bite", 1.0, float(id), 60.0),
            SimEvent::Hooked(id) => ("splash", 0.8, float(id), 32.0),
            SimEvent::Spooked(id) => ("splash", 0.25, float(id), 26.0),
            SimEvent::LineBroke(id) => ("snap", 1.0, body(id), 20.0),
            SimEvent::Caught { player, .. } => {
                sounds.play(&audio, "splash", 0.5 * volume, 0.0);
                ("caught", 0.8, body(player), 20.0)
            }
            SimEvent::Sipped(id) => ("coffee", 0.7, body(id), 10.0),
            SimEvent::RadioTuned(..) => ("radio_tuning", 0.6, obstacles.0.comforts.radio, 8.0),
            SimEvent::Sat(id) | SimEvent::Stood(id) => ("step_wood_1", 0.5, body(id), 10.0),
            SimEvent::Boarded(id, _) | SimEvent::Landed(id, _) => {
                ("step_wood_2", 1.0, body(id), 12.0)
            }
            _ => continue,
        };
        let (heard, pan) = ear.hear(from, near);
        sounds.play(&audio, name, gain * heard * volume, pan);
    }
    if page.open != sounds.page_open {
        sounds.page_open = page.open;
        sounds.play(&audio, "page", 0.8 * volume, 0.0);
    }
}

/// Plays the sounds that have crossed the bay.
fn arrive(
    time: Res<Time>,
    config: Res<Config>,
    audio: Res<Audio>,
    camera: Query<&Transform, With<Camera3d>>,
    mut sounds: ResMut<Sounds>,
) {
    let dt = time.delta_secs();
    let ear = ear(&camera);
    let volume = config.audio.master * config.audio.effects;
    for coming in &mut sounds.coming {
        coming.late -= dt;
    }
    while let Some(index) = sounds.coming.iter().position(|sound| sound.late <= 0.0) {
        let sound = sounds.coming.swap_remove(index);
        let (heard, pan) = ear.hear(sound.from, sound.near);
        sounds.play(&audio, sound.name, sound.gain * heard * volume, pan);
    }
}

/// Steps and gulls.
fn wander(
    time: Res<Time>,
    config: Res<Config>,
    audio: Res<Audio>,
    view: Res<View>,
    local: Res<LocalPlayer>,
    obstacles: Res<Obstacles>,
    mut sounds: ResMut<Sounds>,
) {
    let dt = time.delta_secs();
    let volume = config.audio.master;
    if let Some(player) = view.current.players.get(usize::from(local.id.0)) {
        let speed = player.velocity.xz().length();
        if player.aboard.is_none() && player.seat.is_none() && speed > 0.3 {
            sounds.walked += speed * dt;
            // Same stride as the legs.
            let stride = std::f32::consts::PI / (4.4 - 0.35 * speed.min(5.0));
            if sounds.walked > stride {
                sounds.walked = 0.0;
                let at = player.position.xz();
                let wood = obstacles
                    .0
                    .solids
                    .iter()
                    .any(|solid| solid.kind == SolidKind::Pier && solid.contains(at));
                let (kind, count) = if wood {
                    ("wood", 4.99)
                } else {
                    ("ground", 3.99)
                };
                let name = format!("step_{kind}_{}", sounds.random.range(1.0, count) as u32);
                let gain = (0.22 + 0.06 * speed) * config.audio.effects * volume;
                sounds.play(&audio, &name, gain, 0.0);
            }
        }
    }
    sounds.until_gull -= dt;
    if sounds.until_gull < 0.0 {
        sounds.until_gull = sounds.random.range(9.0, 32.0);
        let name = format!("gull_{}", sounds.random.range(1.0, 3.99) as u32);
        let gain = sounds.random.range(0.08, 0.35) * config.audio.ambience * volume;
        let pan = sounds.random.range(-0.8, 0.8);
        sounds.play(&audio, &name, gain, pan);
    }
}

/// Volume of each loop, from what the player is doing.
#[allow(clippy::too_many_arguments)]
fn mix(
    time: Res<Time<Real>>,
    clock: Res<Time<Virtual>>,
    config: Res<Config>,
    view: Res<View>,
    local: Res<LocalPlayer>,
    obstacles: Res<Obstacles>,
    camera: Query<&Transform, With<Camera3d>>,
    mut sounds: ResMut<Sounds>,
    mut instances: ResMut<Assets<AudioInstance>>,
) {
    let Some(player) = view.current.players.get(usize::from(local.id.0)) else {
        return;
    };
    let dt = time.delta_secs();
    let AudioConfig {
        master,
        music,
        ambience,
        effects,
        radio,
        music_plays,
        music_rests,
    } = config.audio;
    let ear = ear(&camera);
    let playing = !clock.is_paused();
    if playing {
        sounds.music = (sounds.music + dt) % (music_plays + music_rests).max(1.0);
    }

    let (radio_gain, _) = ear.hear(obstacles.0.comforts.radio, 7.0);
    // The radio of the pier replaces the theme nearby.
    let covered = if view.current.radio > 0 {
        1.0 - (radio_gain * 2.0).min(1.0)
    } else {
        1.0
    };
    let calm = view.current.act.act == sim::Act::Calm;
    let resting = sounds.music > music_plays;
    let theme = if calm && !resting {
        music * covered
    } else {
        0.0
    };
    let fishing = player.rod.float().is_some() || player.seat.is_some();
    let boat = player.aboard.and_then(|aboard| {
        view.current
            .boats
            .iter()
            .find(|boat| boat.id == aboard.boat)
    });
    let sailing = boat.is_some_and(|boat| boat.velocity.length() > 2.0);
    let fight = match player.rod {
        Rod::Fighting(fight) => Some(fight),
        _ => None,
    };
    let held = local.command.buttons.contains(sim::Buttons::PRIMARY);
    let reeling = match player.rod {
        Rod::Waiting { reeling, .. } => reeling,
        Rod::Fighting(_) => held,
        _ => false,
    };
    // Louder at sea than between the houses.
    let shore = smooth(40.0, -60.0, -sim::bay::inland(ear.at.xz()));
    let open = smooth(-60.0, -260.0, ear.at.z);
    let (glow, _) = ear.hear(
        {
            let at = sim::glow(view.current.tick as f64);
            Vec3::new(at.x, 0.0, at.y)
        },
        9.0,
    );
    let motor = view.current.boats.iter().find(|boat| {
        // It only runs with someone at the tiller.
        (view.current.players.iter()).any(|p| {
            p.aboard
                .is_some_and(|aboard| aboard.boat == boat.id && aboard.seat == 0)
        })
    });

    for index in 0..sounds.loops.len() {
        let name = sounds.loops[index].name;
        let on = |condition: bool| f32::from(u8::from(condition));
        // Gain, speed of the sound, seconds to get there.
        let (gain, rate, ease) = match name {
            Loop::Guitar => (theme * 0.9, 1.0, 3.0),
            Loop::Piano => (theme * on(fishing), 1.0, 4.0),
            Loop::Warmth => (
                theme * 0.8 * on(sailing || fight.is_some() || player.calm > 0.7),
                1.0,
                5.0,
            ),
            Loop::Waltz | Loop::Evening | Loop::Coast => {
                let station = match name {
                    Loop::Waltz => 1,
                    Loop::Evening => 2,
                    _ => 3,
                };
                (
                    radio * radio_gain * on(view.current.radio == station),
                    1.0,
                    0.4,
                )
            }
            Loop::Sea => (ambience * (0.15 + 0.85 * shore), 1.0, 1.0),
            Loop::Wind => (ambience * (0.12 + 0.6 * open), 1.0, 2.0),
            Loop::Glow => (ambience * 0.5 * glow * on(calm), 1.0, 1.0),
            Loop::Motor => motor.map_or((0.0, 0.8, 0.5), |boat| {
                let push = boat.throttle.abs();
                let (heard, _) = ear.hear(boat.position, 22.0);
                (
                    effects * heard * (0.25 + 0.45 * push),
                    f64::from(0.75 + 0.9 * push),
                    0.2,
                )
            }),
            Loop::Reel => (
                effects * 0.8 * on(reeling),
                1.0 + 0.5 * f64::from(on(fight.is_some())),
                0.06,
            ),
            Loop::Drag => {
                let pulled = fight.filter(|fight| fight.running && !held);
                let rate = pulled.map_or(1.0, |fight| 0.7 + 0.7 * fight.tension);
                (effects * 0.6 * on(pulled.is_some()), f64::from(rate), 0.1)
            }
            Loop::Breath => {
                let heard = view.current.creature.as_ref().map_or(0.0, |creature| {
                    let head = Vec3::new(creature.position.x, 80.0, creature.position.y);
                    ear.hear(head, 190.0).0
                });
                (ambience * heard, 1.0, 1.0)
            }
            Loop::Creak => {
                let tension = fight.map_or(0.0, |fight| fight.tension);
                let danger = ((tension - 0.62) / 0.4).clamp(0.0, 1.0);
                (effects * danger, 0.8 + 0.5 * f64::from(danger), 0.08)
            }
        };
        let gain = gain * master * on(playing);
        let ease = if playing { ease } else { 0.3 };
        let playing = &mut sounds.loops[index];
        let next = playing.gain + (gain - playing.gain) * (dt / ease).min(1.0);
        playing.gain = if next.abs() < 1e-4 { 0.0 } else { next };
        let gain = playing.gain;
        let Some(mut instance) = instances.get_mut(&playing.instance) else {
            continue;
        };
        let tween = AudioTween::linear(Duration::from_millis(40));
        instance.set_decibels(decibels(gain), tween);
        if (rate - playing.rate).abs() > 0.01 {
            playing.rate = rate;
            instance.set_playback_rate(rate, tween);
        }
    }
}

/// 0 at `from`, 1 at `to`.
fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_exists() {
        for name in LOOPS.iter().map(|(_, name)| *name).chain(SHOTS) {
            let root = env!("CARGO_MANIFEST_DIR");
            let path = format!("{root}/../../assets/audio/{name}.ogg");
            assert!(std::path::Path::new(&path).exists(), "{path}");
        }
    }
}
